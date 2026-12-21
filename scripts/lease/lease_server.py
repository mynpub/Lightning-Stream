#!/usr/bin/env python3
"""Inbound capacity for a new host, sold by a node that has the coins: a channel back, for a fee.

A box funded by one deposit can pay but cannot be paid: all the money of its one channel is on its own
side. A node that sells capacity (the default peer, "Genesis") runs this beside its lnd. A host's app
asks for a quote, pays the fee, and gets a channel opened to it.

    POST /lease/quote   {"node": "<the host's node key, 66 hex>"}
        200 {"invoice", "payment_hash", "fee_sats", "size_sats", "expires"}
        403 the host has no channel to this node (it must have funded one first)
        409 the host already has a lease, or a quote that is still open
        429 no room today (the total or the day's cap is reached)
    GET  /lease/status?hash=<payment hash>
        200 {"state": "waiting" | "opening" | "open" | "cancelled", "funding_txid"?, "reason"?}
    GET  /lease/terms    200 {"fee_sats", "size_sats"}

The fee is a HOLD invoice: the host's payment is held by this node, not taken. Once it is held, the
channel is opened; only when lnd has accepted the open is the payment settled. If the open fails, or a cap
was reached meanwhile, the payment is cancelled and the host pays nothing. An unpaid quote is cancelled
when it expires.

Caps (the owner's): TOTAL_SATS of leased channels open at once, PER_DAY new leases a UTC day, PER_HOST (one, unless set) per
host. A host must already have a channel to this node, so a lease cannot be bought for a stranger's node.

Serve it on loopback and put it behind the shop's gateway as a free route (`/lease/`): nothing is charged
there; the fee is the invoice. No secret is in this file's arguments: the macaroon and the certificate are
files, and the preimages of open quotes are kept in the state file (mode 0600) until they are used.

    lease_server.py --lnd https://127.0.0.1:8080 --macaroon admin.macaroon --tls-cert tls.cert \\
        --state /var/lib/lease/leases.json [--listen 127.0.0.1:29880]
        [--size-sats 500000] [--fee-sats 5000] [--total-sats 5000000] [--per-day 2]
"""
import argparse
import base64
import hashlib
import json
import os
import re
import ssl
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

# The invoice's description, word for word what the app gives its wallet with the invoice: the wallet refuses an invoice
# that says anything else.
MEMO = "Room to be paid"
QUOTE_S = 900  # how long a quote may be paid
PROOF_MOST = 250  # transactions behind a funding handed to a buyer: its wallet looks up at most 256
PROOF_PART = 8_000  # hex characters of a transaction in one answer: a buyer's wallet reads at most 12,000 bytes of one
MAX_OPEN_QUOTES = 20  # unpaid quotes at once: a free page must not fill the node with invoices
NODE_KEY = re.compile(r"^0[23][0-9a-f]{64}$")
HASH = re.compile(r"^[0-9a-f]{64}$")


class Refused(Exception):
    def __init__(self, status, error, reason):
        super().__init__(reason)
        self.status, self.error, self.reason = status, error, reason


class Lnd:
    """The few calls of lnd's REST API a lease needs."""

    def __init__(self, base, macaroon_path, tls_cert):
        self.base = base.rstrip("/")
        with open(macaroon_path, "rb") as f:
            self.macaroon = f.read().hex()
        self.ctx = ssl.create_default_context(cafile=tls_cert) if tls_cert else None

    def call(self, method, path, body=None, timeout=60):
        req = urllib.request.Request(self.base + path, method=method, data=None if body is None else json.dumps(body).encode(),
                                     headers={"Grpc-Metadata-macaroon": self.macaroon, "Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=timeout, context=self.ctx) as r:
                return json.loads(r.read() or b"{}")
        except urllib.error.HTTPError as e:
            text = e.read().decode("utf-8", "replace")[:300]
            try:
                text = json.loads(text).get("message", text)
            except ValueError:
                pass
            raise RuntimeError(f"lnd {e.code}: {text}") from None

    @staticmethod
    def b64(hex_str):
        return base64.b64encode(bytes.fromhex(hex_str)).decode()

    @staticmethod
    def b64url(hex_str):
        return base64.urlsafe_b64encode(bytes.fromhex(hex_str)).decode()

    def channels_with(self, node):
        """Channels with `node`, open and still opening: (channel point, opened by us, capacity)."""
        out = []
        for c in self.call("GET", "/v1/channels?peer=" + urllib.parse.quote(self.b64url(node))).get("channels", []):
            out.append((c.get("channel_point", ""), bool(c.get("initiator")), int(c.get("capacity", 0))))
        for p in self.call("GET", "/v1/channels/pending").get("pending_open_channels", []):
            c = p.get("channel", {})
            if c.get("remote_node_pub") == node:
                out.append((c.get("channel_point", ""), c.get("initiator") == "INITIATOR_LOCAL", int(c.get("capacity", 0))))
        return out

    def live_points(self):
        pts = {c.get("channel_point", "") for c in self.call("GET", "/v1/channels").get("channels", [])}
        pts |= {p.get("channel", {}).get("channel_point", "") for p in self.call("GET", "/v1/channels/pending").get("pending_open_channels", [])}
        return pts

    def add_hold_invoice(self, payment_hash, sats, memo, expiry):
        r = self.call("POST", "/v2/invoices/hodl", {"hash": self.b64(payment_hash), "value": str(sats), "memo": memo, "expiry": str(expiry)})
        return r["payment_request"]

    def invoice_state(self, payment_hash):
        return self.call("GET", "/v2/invoices/lookup?payment_hash=" + urllib.parse.quote(self.b64url(payment_hash))).get("state", "")

    def settle(self, preimage):
        self.call("POST", "/v2/invoices/settle", {"preimage": self.b64(preimage)})

    def cancel(self, payment_hash):
        self.call("POST", "/v2/invoices/cancel", {"payment_hash": self.b64(payment_hash)})

    def open_channel(self, node, sats):
        """One private channel of `sats` to `node`; the channel point once lnd has accepted the open."""
        r = self.call("POST", "/v1/channels", {"node_pubkey": self.b64(node), "local_funding_amount": str(sats), "private": True, "target_conf": 2}, timeout=120)
        txid = bytes(reversed(base64.b64decode(r["funding_txid_bytes"]))).hex() if r.get("funding_txid_bytes") else r.get("funding_txid_str", "")
        return f"{txid}:{int(r.get('output_index', 0))}"


class Chain:
    """The seller's own chain node (JSON-RPC, with txindex): the transactions behind a funding, and their block proofs."""

    def __init__(self, url, auth_path):
        self.url = url
        with open(auth_path) as f:
            self.auth = base64.b64encode(f.read().strip().encode()).decode()

    def call(self, method, *params):
        req = urllib.request.Request(self.url, data=json.dumps({"method": method, "params": list(params), "id": 1}).encode(),
                                     headers={"Authorization": "Basic " + self.auth, "Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(req, timeout=30) as r:
                return json.loads(r.read())["result"]
        except urllib.error.HTTPError as e:
            raise RuntimeError(f"node {e.code}: {method}") from None


def dsha(b):
    return hashlib.sha256(hashlib.sha256(b).digest()).digest()


def varint(n):
    return bytes([n]) if n < 0xfd else b"\xfd" + n.to_bytes(2, "little") if n <= 0xffff else b"\xfe" + n.to_bytes(4, "little")


def merkle_proof(header_hex, txids, txid):
    """The proof that `txid` is in the block with this header and these txids (in block order), in the format of the
    node's `gettxoutproof` (a merkle block: the header and a partial merkle tree), built here so that the seller's
    node login needs no more than reading blocks."""
    n, at = len(txids), txids.index(txid)
    leaves = [bytes.fromhex(t)[::-1] for t in txids]

    def width(h):
        return (n + (1 << h) - 1) >> h

    def node(h, pos):
        if h == 0:
            return leaves[pos]
        left = node(h - 1, 2 * pos)
        right = node(h - 1, 2 * pos + 1) if 2 * pos + 1 < width(h - 1) else left
        return dsha(left + right)

    height = 0
    while width(height) > 1:
        height += 1
    bits, hashes = [], []

    def build(h, pos):
        parent = (pos << h) <= at < ((pos + 1) << h)
        bits.append(parent)
        if h == 0 or not parent:
            hashes.append(node(h, pos))
        else:
            build(h - 1, 2 * pos)
            if 2 * pos + 1 < width(h - 1):
                build(h - 1, 2 * pos + 1)

    build(height, 0)
    flags = bytearray((len(bits) + 7) // 8)
    for i, b in enumerate(bits):
        flags[i // 8] |= b << (i % 8)
    return (bytes.fromhex(header_hex) + n.to_bytes(4, "little") + varint(len(hashes)) + b"".join(hashes) + varint(len(flags)) + bytes(flags)).hex()


def pinned(vin):
    """An input that pins its transaction to this chain by itself: a P2PKH spend whose signature, in the scriptSig, ends 0x21."""
    script = bytes.fromhex(vin.get("scriptSig", {}).get("hex", ""))
    if vin.get("txinwitness") or vin.get("prevout", {}).get("scriptPubKey", {}).get("type") != "pubkeyhash" or not script:
        return False
    n = script[0]
    return 9 <= n <= 73 and len(script) > n and script[n] == 0x21


def funding_proof(chain, txid, split_height, most=PROOF_MOST):
    """The transactions behind the funding `txid` that a buyer's pruned node needs to prove it is of this chain alone:
    each as `{"raw", "proof", "height"}` (hex; the proof is in the form of the node's `gettxoutproof`; the height is its block's). Breadth first from the funding's
    inputs, as the buyer's wallet searches: a branch ends at a coinbase (given, since it is what pins), at an input
    that pins by itself, and below the split. The buyer checks every one on its own node; this list only saves it
    from needing the old blocks."""
    out, seen, queue = [], {txid}, [txid]
    while queue and len(out) < most:
        tx = chain.call("getrawtransaction", queue.pop(0), 2)
        for vin in tx.get("vin", []):
            prev = vin.get("txid")
            coin = vin.get("prevout", {})
            if not prev or prev in seen or pinned(vin) or coin.get("height", 0) < split_height:
                continue
            seen.add(prev)
            p = chain.call("getrawtransaction", prev, 1)
            block = p["blockhash"]
            blk = chain.call("getblock", block, 1)
            out.append({"raw": p["hex"], "height": blk["height"], "proof": merkle_proof(chain.call("getblockheader", block, False), blk["tx"], prev)})
            if not coin.get("generated"):
                queue.append(prev)
            if len(out) >= most:
                break
    return out


class Leases:
    """The quotes and leases, kept in one file; every change is written before it is relied on."""

    def __init__(self, lnd, path, size, fee, total, per_day, now=time.time, chain=None, split_height=961_640, per_host=1):
        self.lnd, self.path, self.size, self.fee, self.total, self.per_day, self.now = lnd, path, size, fee, total, per_day, now
        self.per_host = max(1, int(per_host))
        self.chain, self.split_height, self.proofs = chain, split_height, {}
        self.lock = threading.Lock()
        self.rows = []
        if os.path.exists(path):
            with open(path) as f:
                self.rows = json.load(f)["leases"]

    def save(self):
        tmp = self.path + ".tmp"
        fd = os.open(tmp, os.O_WRONLY | os.O_CREAT | os.O_TRUNC, 0o600)
        with os.fdopen(fd, "w") as f:
            json.dump({"leases": self.rows}, f, indent=1)
        os.replace(tmp, self.path)

    def day(self, ts):
        return int(ts) // 86400

    def open_leases(self):
        """Leases whose channel still exists (open or opening): what the total cap counts."""
        live = self.lnd.live_points()
        return [r for r in self.rows if r["state"] == "open" and r.get("channel_point") in live]

    def room(self, node):
        """Raises `Refused` when a lease to `node` would pass a cap; counts quotes being opened too."""
        opening = [r for r in self.rows if r["state"] == "opening"]
        held = self.open_leases() + opening
        if sum(1 for r in held if r["node"] == node) >= self.per_host:
            raise Refused(409, "already", "this node already has a lease from here" if self.per_host == 1 else
                          "this node already has %d leases from here, the most one node may hold" % self.per_host)
        # each lease at the size it was sold at (one sold before sizes were kept: the first size, 500,000)
        if sum(r.get("size_sats", 500_000) for r in held) + self.size > self.total:
            raise Refused(429, "cap", "no room for another lease now")
        today = self.day(self.now())
        if sum(1 for r in self.rows if r["state"] in ("open", "opening") and self.day(r.get("opened", r["ts"])) == today) >= self.per_day:
            raise Refused(429, "cap_day", "no room for another lease today: try again tomorrow")

    def quote(self, node):
        node = str(node).strip().lower()
        if not NODE_KEY.match(node):
            raise Refused(400, "node", "node must be a node key: 66 hex characters")
        with self.lock:
            now = self.now()
            # an open quote nobody is paying is replaced: a host that lost it, or cannot pay it, is not left to wait it out
            for r in [r for r in self.rows if r["node"] == node and r["state"] == "waiting"]:
                try:
                    unpaid = self.lnd.invoice_state(r["payment_hash"]) in ("OPEN", "CANCELED")
                except RuntimeError:
                    unpaid = False
                if unpaid:
                    self.cancel(r, "replaced by a new quote")
                if r["state"] == "waiting":
                    raise Refused(409, "quoted", "a payment for this node's quote is on its way: wait for it")
            if sum(1 for r in self.rows if r["state"] == "waiting") >= MAX_OPEN_QUOTES:
                raise Refused(429, "busy", "too many open quotes: try again in a few minutes")
            # a host that funded a channel here first: no lease for a stranger's node
            if not any(not ours for _, ours, _ in self.lnd.channels_with(node)):
                raise Refused(403, "no_channel", "this node has no channel to here yet: open one first (Add money)")
            self.room(node)
            preimage = os.urandom(32).hex()
            payment_hash = hashlib.sha256(bytes.fromhex(preimage)).hexdigest()
            invoice = self.lnd.add_hold_invoice(payment_hash, self.fee, MEMO, QUOTE_S)
            row = {"node": node, "payment_hash": payment_hash, "preimage": preimage, "invoice": invoice, "state": "waiting", "ts": int(now),
                   "expires": int(now) + QUOTE_S, "size_sats": self.size, "fee_sats": self.fee}
            self.rows.append(row)
            self.save()
            return {"invoice": invoice, "payment_hash": payment_hash, "fee_sats": self.fee, "size_sats": self.size, "expires": row["expires"]}

    def status(self, payment_hash):
        with self.lock:
            for r in self.rows:
                if r["payment_hash"] == payment_hash:
                    out = {"state": r["state"]}
                    for k in ("channel_point", "reason"):
                        if r.get(k):
                            out[k] = r[k]
                    if r.get("channel_point"):
                        out["funding_txid"] = r["channel_point"].split(":")[0]
                    return out
        raise Refused(404, "unknown", "no such quote")

    def proof(self, payment_hash, i, part=0):
        """Item `i` of the transactions behind the lease's funding, and how many there are: `{"count", "parts", "raw",
        "proof"}` (`count` 0: none are needed). A large transaction comes in `parts` pieces of its hex, asked for one
        by one (`part`); the proof comes with the first."""
        if self.chain is None:
            raise Refused(404, "no_proofs", "this seller hands over no funding proofs")
        with self.lock:
            point = next((r.get("channel_point") for r in self.rows if r["payment_hash"] == payment_hash and r["state"] == "open"), None)
            if not point:
                raise Refused(404, "unknown", "no such lease")
            items = self.proofs.get(point)
        if items is None:
            items = funding_proof(self.chain, point.split(":")[0], self.split_height)
            with self.lock:
                self.proofs[point] = items
        if not 0 <= i < max(len(items), 1):
            raise Refused(400, "i", "no such item")
        out = {"count": len(items)}
        if items:
            raw = items[i]["raw"]
            parts = max(1, -(-len(raw) // PROOF_PART))
            if not 0 <= part < parts:
                raise Refused(400, "part", "no such part")
            out.update(parts=parts, raw=raw[part * PROOF_PART:(part + 1) * PROOF_PART])
            if part == 0:
                out.update(proof=items[i]["proof"], height=items[i]["height"])
        return out

    def cancel(self, r, reason):
        try:
            self.lnd.cancel(r["payment_hash"])
        except RuntimeError as e:
            # still held: it stays "waiting" and is tried again, so a payment is never left held without an answer
            r["reason"] = f"cancel failed: {e}"[:200]
            self.save()
            return
        r.update(state="cancelled", reason=reason[:200])
        r.pop("preimage", None)
        self.save()

    def step(self):
        """One round over the open quotes: a paid one gets its channel and is settled; an expired or refused one is cancelled."""
        with self.lock:
            now = self.now()
            for r in [r for r in self.rows if r["state"] in ("waiting", "opening")]:
                try:
                    state = self.lnd.invoice_state(r["payment_hash"])
                except RuntimeError as e:
                    print(f"lease: {r['payment_hash'][:12]} lookup failed: {e}", file=sys.stderr)
                    continue
                if r["state"] == "opening":
                    # a crash between the open and the settle: the channel is there, so the payment is taken
                    if r.get("channel_point"):
                        self.finish(r)
                    else:
                        self.cancel(r, "the open was interrupted before the node accepted it")
                    continue
                if state == "CANCELED" or (state == "OPEN" and now > r["expires"]):
                    self.cancel(r, "not paid in time")
                elif state == "ACCEPTED":
                    self.open_for(r)
        # old rows that hold nothing go after a month
        with self.lock:
            keep = [r for r in self.rows if r["state"] in ("waiting", "opening", "open") or r["ts"] > self.now() - 30 * 86400]
            if len(keep) != len(self.rows):
                self.rows = keep
                self.save()

    def open_for(self, r):
        try:
            self.room(r["node"])
        except Refused as e:
            return self.cancel(r, e.reason)
        # written before the open: a crash here leaves "opening" with no channel, which is cancelled
        r.update(state="opening", opened=int(self.now()))
        self.save()
        try:
            r["channel_point"] = self.lnd.open_channel(r["node"], r.get("size_sats", self.size))
        except RuntimeError as e:
            r["state"] = "waiting"
            return self.cancel(r, f"the channel could not be opened: {e}")
        self.save()
        self.finish(r)

    def finish(self, r):
        try:
            self.lnd.settle(r["preimage"])
        except RuntimeError as e:
            # the channel is open and the fee is still held: tried again next round
            print(f"lease: {r['payment_hash'][:12]} settle failed: {e}", file=sys.stderr)
            self.save()
            return
        r["state"] = "open"
        r.pop("preimage", None)
        self.save()
        print(f"lease: opened {r['channel_point']} to {r['node'][:12]}, fee settled")


def handler_for(leases):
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
                print(f"lease: {self.path}: {e}", file=sys.stderr)
                self.answer(503, {"error": "unavailable", "reason": "the lease service cannot reach its node just now: try again in a minute"})

        def do_GET(self):
            u = urllib.parse.urlparse(self.path)
            if u.path == "/lease/terms":
                return self.answer(200, {"fee_sats": leases.fee, "size_sats": leases.size})
            if u.path == "/lease/status":
                h = urllib.parse.parse_qs(u.query).get("hash", [""])[0].lower()
                if not HASH.match(h):
                    return self.answer(400, {"error": "hash", "reason": "hash must be a payment hash: 64 hex characters"})
                return self.run(lambda: leases.status(h))
            if u.path == "/lease/proof":
                q = urllib.parse.parse_qs(u.query)
                h, i, part = q.get("hash", [""])[0].lower(), q.get("i", ["0"])[0], q.get("part", ["0"])[0]
                if not HASH.match(h) or not i.isdigit() or len(i) > 4 or not part.isdigit() or len(part) > 4:
                    return self.answer(400, {"error": "hash", "reason": "hash is a payment hash (64 hex characters), i and part numbers"})
                return self.run(lambda: leases.proof(h, int(i), int(part)))
            self.answer(404, {"error": "not_found", "reason": "no such page"})

        def do_POST(self):
            if urllib.parse.urlparse(self.path).path != "/lease/quote":
                return self.answer(404, {"error": "not_found", "reason": "no such page"})
            n = int(self.headers.get("Content-Length") or 0)
            if n > 4096:
                return self.answer(413, {"error": "too_large", "reason": "the request is too large"})
            try:
                body = json.loads(self.rfile.read(n) or b"{}")
            except ValueError:
                return self.answer(400, {"error": "json", "reason": "the request is not JSON"})
            self.run(lambda: leases.quote(body.get("node", "") if isinstance(body, dict) else ""))

    return H


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--lnd", required=True)
    ap.add_argument("--macaroon", required=True)
    ap.add_argument("--tls-cert")
    ap.add_argument("--state", required=True)
    ap.add_argument("--listen", default="127.0.0.1:29880")
    ap.add_argument("--size-sats", type=int, default=500_000)
    ap.add_argument("--fee-sats", type=int, default=5_000)
    ap.add_argument("--total-sats", type=int, default=5_000_000)
    ap.add_argument("--per-day", type=int, default=2)
    ap.add_argument("--per-host", type=int, default=1, help="the most leases one node may hold at once")
    ap.add_argument("--node-url", help="the seller's chain node (JSON-RPC, txindex=1): with it, a buyer is handed the funding's proof")
    ap.add_argument("--node-auth", help="a file holding that node's user:password")
    ap.add_argument("--split-height", type=int, default=961_640)
    a = ap.parse_args()
    chain = Chain(a.node_url, a.node_auth) if a.node_url and a.node_auth else None
    leases = Leases(Lnd(a.lnd, a.macaroon, a.tls_cert), a.state, a.size_sats, a.fee_sats, a.total_sats, a.per_day, chain=chain, split_height=a.split_height, per_host=a.per_host)
    host, port = a.listen.rsplit(":", 1)
    srv = ThreadingHTTPServer((host, int(port)), handler_for(leases))

    def loop():
        while True:
            try:
                leases.step()
            except Exception as e:  # the loop never ends on one bad round
                print(f"lease: round failed: {e}", file=sys.stderr)
            time.sleep(3)

    threading.Thread(target=loop, daemon=True).start()
    print(f"lease: serving on {a.listen}: {a.size_sats} sat channels for {a.fee_sats} sats, at most {a.total_sats} sats open and {a.per_day} a day", flush=True)
    srv.serve_forever()


if __name__ == "__main__":
    main()
