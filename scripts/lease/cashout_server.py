#!/usr/bin/env python3
"""Cash out: a host's Lightning earnings sent to an ordinary address, by a node that has coins on-chain.

A host that sells is paid over Lightning, and its earnings sit in its channel. A node with coins (the
default peer, "Genesis") runs this beside its lnd. A host's app names an address and an amount, pays
that amount and a fee over Lightning, and this node sends the amount to the address on-chain.

    POST /cashout/quote   {"address": "<where the coins go>", "sats": <how many arrive there>}
        200 {"invoice", "payment_hash", "sats", "fee_sats", "total_sats", "address", "expires"}
        400 the address or the amount cannot be used
        429 no room now (the day's cap is reached, or this node's own coins are low)
    GET  /cashout/status?hash=<payment hash>
        200 {"state": "waiting" | "sending" | "sent" | "cancelled", "txid"?, "reason"?}
    GET  /cashout/terms   200 {"fee_ppm", "fee_min_sats", "min_sats", "max_sats"}

The payment is a HOLD invoice for the amount and the fee: it is held by this node, not taken. Once it is
held the coins are sent; only when lnd has made the transaction is the payment settled. If the send
fails, or a cap was reached meanwhile, the payment is cancelled and the host pays nothing. An unpaid
quote is cancelled when it expires. The miner's fee is this node's, out of the fee it takes.

Each send carries the payment's hash as its label in lnd's wallet, and its row is written before the send:
after a crash the wallet is asked for that label, so nothing is sent twice and nothing held is forgotten.

Caps (the owner's): MAX_SATS a cash-out, DAY_SATS a UTC day in all, and KEEP_SATS that stay in this
node's wallet whatever is asked (its coins also open channels).

Serve it on loopback behind the shop's gateway as a free route (`/cashout/`), beside lease_server.py
(whose lnd client it uses).

    cashout_server.py --lnd https://127.0.0.1:8080 --macaroon admin.macaroon --tls-cert tls.cert \\
        --state /var/lib/lease/cashouts.json [--listen 127.0.0.1:29881]
        [--fee-ppm 10000] [--fee-min-sats 2000] [--min-sats 20000] [--max-sats 10000000]
        [--day-sats 50000000] [--keep-sats 30000000]
"""
import argparse
import hashlib
import json
import os
import re
import sys
import threading
import time
import urllib.parse
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from lease_server import HASH, Lnd, Refused  # noqa: E402

# The invoice's description, word for word what the app gives its wallet with the invoice.
MEMO = "Cash out"
QUOTE_S = 900  # how long a quote may be paid
MAX_OPEN_QUOTES = 20  # unpaid quotes at once: a free page must not fill the node with invoices
LABEL = "cashout "  # a send's label in lnd's wallet: this and the payment's hash
LOST_AFTER_S = 120  # a send the wallet shows no trace of this long after it was begun was never made
# an address of the chain's usual kinds, by its letters; lnd checks the rest when it sends
ADDRESS = re.compile(r"^(bc1[02-9ac-hj-np-z]{11,71}|[13][1-9A-HJ-NP-Za-km-z]{25,34})$")


class Wallet(Lnd):
    """lnd's on-chain wallet: what a cash-out needs beyond the invoices."""

    def confirmed_sats(self):
        return int(self.call("GET", "/v1/balance/blockchain").get("confirmed_balance", 0))

    def send_coins(self, address, sats, label):
        """`sats` to `address` in one transaction of confirmed coins; its txid once lnd has made it."""
        r = self.call("POST", "/v1/transactions", {"addr": address, "amount": str(sats), "target_conf": 6, "label": label,
                                                    "min_confs": 1, "spend_unconfirmed": False}, timeout=120)
        return r["txid"]

    def sent_with(self, label):
        """The txid of the wallet's transaction with this label, if there is one."""
        for t in self.call("GET", "/v1/transactions").get("transactions", []):
            if t.get("label") == label:
                return t.get("tx_hash", "")
        return ""


class Cashouts:
    """The quotes and sends, kept in one file; every change is written before it is relied on."""

    def __init__(self, lnd, path, fee_ppm=10_000, fee_min=2_000, min_sats=20_000, max_sats=10_000_000, day_sats=50_000_000,
                 keep_sats=30_000_000, now=time.time):
        self.lnd, self.path, self.now = lnd, path, now
        self.fee_ppm, self.fee_min, self.min_sats, self.max_sats, self.day_sats, self.keep_sats = fee_ppm, fee_min, min_sats, max_sats, day_sats, keep_sats
        self.lock = threading.Lock()
        self.rows = []
        if os.path.exists(path):
            with open(path) as f:
                self.rows = json.load(f)["cashouts"]

    def save(self):
        tmp = self.path + ".tmp"
        fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "w") as f:
            json.dump({"cashouts": self.rows}, f, indent=1)
        os.replace(tmp, self.path)

    def terms(self):
        return {"fee_ppm": self.fee_ppm, "fee_min_sats": self.fee_min, "min_sats": self.min_sats, "max_sats": self.max_sats}

    def fee(self, sats):
        return max(self.fee_min, -(-sats * self.fee_ppm // 1_000_000))

    def room(self, sats, but=None):
        """Raises `Refused` when sending `sats` now would pass a cap; sends under way count (`but`: not this row)."""
        today = int(self.now()) // 86400
        used = sum(r["sats"] for r in self.rows if r is not but and r["state"] in ("sending", "sent") and r.get("begun", r["ts"]) // 86400 == today)
        if used + sats > self.day_sats:
            raise Refused(429, "cap_day", "no more can be cashed out here today: try again tomorrow, or a smaller amount")
        under_way = sum(r["sats"] for r in self.rows if r is not but and r["state"] == "sending")
        if self.lnd.confirmed_sats() - under_way - sats < self.keep_sats:
            raise Refused(429, "low", "this node cannot send that much just now: try a smaller amount, or later")

    def quote(self, address, sats):
        address = str(address).strip()
        if not ADDRESS.match(address):
            raise Refused(400, "address", "that is not an address coins can be sent to: check it and try again")
        if isinstance(sats, bool) or not isinstance(sats, int):
            raise Refused(400, "sats", "sats must be a whole number")
        if not self.min_sats <= sats <= self.max_sats:
            raise Refused(400, "sats", "one cash-out is from {:,} to {:,} sats".format(self.min_sats, self.max_sats))
        with self.lock:
            now = self.now()
            if sum(1 for r in self.rows if r["state"] == "waiting") >= MAX_OPEN_QUOTES:
                raise Refused(429, "busy", "too many open quotes: try again in a few minutes")
            self.room(sats)
            fee = self.fee(sats)
            preimage = os.urandom(32).hex()
            payment_hash = hashlib.sha256(bytes.fromhex(preimage)).hexdigest()
            invoice = self.lnd.add_hold_invoice(payment_hash, sats + fee, MEMO, QUOTE_S)
            row = {"address": address, "sats": sats, "fee_sats": fee, "payment_hash": payment_hash, "preimage": preimage, "state": "waiting",
                   "ts": int(now), "expires": int(now) + QUOTE_S}
            self.rows.append(row)
            self.save()
            return {"invoice": invoice, "payment_hash": payment_hash, "sats": sats, "fee_sats": fee, "total_sats": sats + fee, "address": address,
                    "expires": row["expires"]}

    def status(self, payment_hash):
        with self.lock:
            for r in self.rows:
                if r["payment_hash"] == payment_hash:
                    out = {"state": r["state"]}
                    for k in ("txid", "reason"):
                        if r.get(k):
                            out[k] = r[k]
                    return out
        raise Refused(404, "unknown", "no such quote")

    def cancel(self, r, reason):
        try:
            self.lnd.cancel(r["payment_hash"])
        except RuntimeError as e:
            # still held: it stays as it is and is tried again, so a payment is never left held without an answer
            r["reason"] = f"cancel failed: {e}"[:200]
            self.save()
            return
        r.update(state="cancelled", reason=reason[:200])
        r.pop("preimage", None)
        self.save()

    def step(self):
        """One round over the open quotes: a paid one has its coins sent and is settled; an expired or refused one is cancelled."""
        with self.lock:
            now = self.now()
            for r in [r for r in self.rows if r["state"] in ("waiting", "sending")]:
                try:
                    if r["state"] == "sending":
                        self.resume(r)
                        continue
                    state = self.lnd.invoice_state(r["payment_hash"])
                    if state == "CANCELED" or (state == "OPEN" and now > r["expires"]):
                        self.cancel(r, "not paid in time")
                    elif state == "ACCEPTED":
                        self.send_for(r)
                except RuntimeError as e:
                    print(f"cashout: {r['payment_hash'][:12]}: {e}", file=sys.stderr)
            keep = [r for r in self.rows if r["state"] in ("waiting", "sending") or r["ts"] > now - 30 * 86400]
            if len(keep) != len(self.rows):
                self.rows = keep
                self.save()

    def send_for(self, r):
        try:
            self.room(r["sats"], but=r)
        except Refused as e:
            return self.cancel(r, e.reason)
        # written before the send: a crash here leaves "sending", and the wallet is asked what became of it
        r.update(state="sending", begun=int(self.now()))
        self.save()
        try:
            r["txid"] = self.lnd.send_coins(r["address"], r["sats"], LABEL + r["payment_hash"])
        except RuntimeError as e:
            # lnd said no (a bad address, no coins): nothing left the wallet unless it shows the label after all
            r["send_error"] = str(e)[:200]
            self.save()
            return self.resume(r)
        self.save()
        self.finish(r)

    def resume(self, r):
        """A send begun and not finished: taken when the wallet has its transaction, cancelled when it has none."""
        if not r.get("txid"):
            r["txid"] = self.lnd.sent_with(LABEL + r["payment_hash"])
        if r.get("txid"):
            return self.finish(r)
        # lnd's own refusal is final at once; a send cut short is given time to show in the wallet first
        if r.get("send_error") or self.now() - r.get("begun", 0) > LOST_AFTER_S:
            r.pop("txid", None)
            self.cancel(r, "the coins could not be sent: " + r.get("send_error", "the send was interrupted"))

    def finish(self, r):
        try:
            self.lnd.settle(r["preimage"])
        except RuntimeError as e:
            # the coins are sent and the payment is still held: tried again next round
            print(f"cashout: {r['payment_hash'][:12]} settle failed: {e}", file=sys.stderr)
            self.save()
            return
        r["state"] = "sent"
        r.pop("preimage", None)
        r.pop("send_error", None)
        self.save()
        print(f"cashout: sent {r['sats']} sats in {r['txid']}, {r['sats'] + r['fee_sats']} settled")


def handler_for(outs):
    class H(BaseHTTPRequestHandler):
        def log_message(self, *a):
            pass

        def answer(self, status, body):
            data = json.dumps(body).encode()
            self.send_response(status)
            self.send_header("Content-Type", "application/json")
            self.send_header("Content-Length", str(len(data)))
            self.send_header("Cache-Control", "no-store")
            self.end_headers()
            self.wfile.write(data)

        def run(self, f):
            try:
                self.answer(200, f())
            except Refused as e:
                self.answer(e.status, {"error": e.error, "reason": e.reason})
            except (RuntimeError, OSError, ValueError, KeyError) as e:
                print(f"cashout: {self.path}: {e}", file=sys.stderr)
                self.answer(503, {"error": "unavailable", "reason": "the cash-out service cannot reach its node just now: try again in a minute"})

        def do_GET(self):
            u = urllib.parse.urlparse(self.path)
            if u.path == "/cashout/terms":
                return self.answer(200, outs.terms())
            if u.path == "/cashout/status":
                h = urllib.parse.parse_qs(u.query).get("hash", [""])[0].lower()
                if not HASH.match(h):
                    return self.answer(400, {"error": "hash", "reason": "hash must be a payment hash: 64 hex characters"})
                return self.run(lambda: outs.status(h))
            self.answer(404, {"error": "not_found", "reason": "no such page"})

        def do_POST(self):
            if urllib.parse.urlparse(self.path).path != "/cashout/quote":
                return self.answer(404, {"error": "not_found", "reason": "no such page"})
            n = int(self.headers.get("Content-Length") or 0)
            if n > 4096:
                return self.answer(413, {"error": "too_large", "reason": "the request is too large"})
            try:
                body = json.loads(self.rfile.read(n) or b"{}")
            except ValueError:
                return self.answer(400, {"error": "json", "reason": "the request is not JSON"})
            body = body if isinstance(body, dict) else {}
            self.run(lambda: outs.quote(body.get("address", ""), body.get("sats")))

    return H


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--lnd", required=True)
    ap.add_argument("--macaroon", required=True)
    ap.add_argument("--tls-cert")
    ap.add_argument("--state", required=True)
    ap.add_argument("--listen", default="127.0.0.1:29881")
    ap.add_argument("--fee-ppm", type=int, default=10_000, help="the fee, in millionths of the amount (10000: 1%%)")
    ap.add_argument("--fee-min-sats", type=int, default=2_000)
    ap.add_argument("--min-sats", type=int, default=20_000)
    ap.add_argument("--max-sats", type=int, default=10_000_000, help="the most one cash-out sends")
    ap.add_argument("--day-sats", type=int, default=50_000_000, help="the most sent in one UTC day, in all")
    ap.add_argument("--keep-sats", type=int, default=30_000_000, help="confirmed coins that stay in the wallet whatever is asked")
    a = ap.parse_args()
    outs = Cashouts(Wallet(a.lnd, a.macaroon, a.tls_cert), a.state, a.fee_ppm, a.fee_min_sats, a.min_sats, a.max_sats, a.day_sats, a.keep_sats)
    host, port = a.listen.rsplit(":", 1)
    srv = ThreadingHTTPServer((host, int(port)), handler_for(outs))

    def loop():
        while True:
            try:
                outs.step()
            except Exception as e:  # the loop never ends on one bad round
                print(f"cashout: round failed: {e}", file=sys.stderr)
            time.sleep(3)

    threading.Thread(target=loop, daemon=True).start()
    print(f"cashout: serving on {a.listen}: {a.min_sats} to {a.max_sats} sats a time, {a.day_sats} a day, fee {a.fee_ppm} ppm (at least {a.fee_min_sats})", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
