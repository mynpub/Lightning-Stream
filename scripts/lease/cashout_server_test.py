#!/usr/bin/env python3
"""Tests of cashout_server.py against a node in memory: python3 scripts/lease/cashout_server_test.py"""
import hashlib
import json
import os
import sys
import tempfile
import threading
import unittest
import urllib.error
import urllib.request
from http.server import ThreadingHTTPServer

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import cashout_server as cs  # noqa: E402

ADDR = "bc1q" + "q" * 38
MIL = 1_000_000


class FakeLnd:
    """A node that holds invoices and sends coins in memory."""

    def __init__(self):
        self.invoices, self.amounts = {}, {}
        self.coins = 100 * MIL
        self.sent = []  # (address, sats, label, txid)
        self.fail_send = None
        self.lose_answer = False  # the send is made and its answer never arrives
        self.fail_settle = False
        self.settled, self.cancelled = [], []

    def add_hold_invoice(self, payment_hash, sats, memo, expiry):
        assert memo == "Cash out"
        self.invoices[payment_hash], self.amounts[payment_hash] = "OPEN", sats
        return f"lnxbt{sats}n1{payment_hash[:16]}"

    def invoice_state(self, payment_hash):
        return self.invoices[payment_hash]

    def settle(self, preimage):
        if self.fail_settle:
            raise RuntimeError("lnd 500: try later")
        h = hashlib.sha256(bytes.fromhex(preimage)).hexdigest()
        assert self.invoices[h] == "ACCEPTED", "only a held payment is settled"
        self.invoices[h] = "SETTLED"
        self.settled.append(h)

    def cancel(self, payment_hash):
        assert self.invoices[payment_hash] != "SETTLED"
        self.invoices[payment_hash] = "CANCELED"
        self.cancelled.append(payment_hash)

    def confirmed_sats(self):
        return self.coins

    def send_coins(self, address, sats, label):
        if self.fail_send:
            raise RuntimeError(self.fail_send)
        assert all(l != label for _, _, l, _ in self.sent), "never two sends for one payment"
        txid = hashlib.sha256(label.encode()).hexdigest()
        self.sent.append((address, sats, label, txid))
        self.coins -= sats + 300
        if self.lose_answer:
            raise RuntimeError("lnd: connection reset")
        return txid

    def sent_with(self, label):
        return next((t for _, _, l, t in self.sent if l == label), "")


class Clock:
    def __init__(self):
        self.t = 20_000 * 86400 + 100

    def __call__(self):
        return self.t


class CashoutTest(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.dir.name, "cashouts.json")
        self.lnd, self.clock = FakeLnd(), Clock()
        self.outs = self.new()

    def tearDown(self):
        self.dir.cleanup()

    def new(self, **kw):
        return cs.Cashouts(self.lnd, self.path, now=self.clock, **kw)

    def paid(self, sats=MIL, address=ADDR):
        q = self.outs.quote(address, sats)
        self.lnd.invoices[q["payment_hash"]] = "ACCEPTED"
        return q

    def test_the_price_is_one_percent_and_never_under_the_least_fee(self):
        q = self.outs.quote(ADDR, 5 * MIL)
        self.assertEqual((q["sats"], q["fee_sats"], q["total_sats"], q["address"]), (5 * MIL, 50_000, 5_050_000, ADDR))
        self.assertEqual(self.lnd.amounts[q["payment_hash"]], 5_050_000, "the invoice is the amount and the fee")
        self.assertEqual(self.outs.quote(ADDR, 20_000)["fee_sats"], 2_000)
        self.assertEqual(self.outs.quote(ADDR, 200_001)["fee_sats"], 2_001, "rounded up")
        self.assertEqual(self.outs.terms(), {"fee_ppm": 10_000, "fee_min_sats": 2_000, "min_sats": 20_000, "max_sats": 10 * MIL})

    def test_a_paid_quote_has_its_coins_sent_once_and_only_then_is_the_payment_taken(self):
        q = self.outs.quote(ADDR, MIL)
        self.outs.step()
        self.assertEqual((self.lnd.sent, self.outs.status(q["payment_hash"])), ([], {"state": "waiting"}), "nothing is sent for an unpaid quote")
        self.lnd.invoices[q["payment_hash"]] = "ACCEPTED"
        self.outs.step()
        self.outs.step()
        self.assertEqual([(a, s) for a, s, _, _ in self.lnd.sent], [(ADDR, MIL)])
        self.assertEqual(self.lnd.settled, [q["payment_hash"]])
        st = self.outs.status(q["payment_hash"])
        self.assertEqual((st["state"], st["txid"]), ("sent", self.lnd.sent[0][3]))
        self.assertNotIn("preimage", json.load(open(self.path))["cashouts"][0])
        self.assertEqual(os.stat(self.path).st_mode & 0o777, 0o600)

    def test_a_send_the_node_refuses_costs_the_host_nothing(self):
        self.lnd.fail_send = "lnd 500: invalid address checksum"
        q = self.paid()
        self.outs.step()
        st = self.outs.status(q["payment_hash"])
        self.assertEqual((st["state"], self.lnd.cancelled, self.lnd.settled, self.lnd.sent), ("cancelled", [q["payment_hash"]], [], []))
        self.assertIn("invalid address checksum", st["reason"])

    def test_a_send_whose_answer_was_lost_is_found_in_the_wallet_and_never_made_twice(self):
        self.lnd.lose_answer = True
        q = self.paid()
        self.outs.step()
        self.assertEqual((len(self.lnd.sent), self.lnd.settled, self.lnd.cancelled), (1, [q["payment_hash"]], []), "found by its label and taken")
        self.assertEqual(self.outs.status(q["payment_hash"])["state"], "sent")

    def test_a_crash_before_the_send_cancels_after_a_wait_and_one_after_it_settles(self):
        # the row says "sending" and the wallet has nothing: not cancelled at once (the send may still land), then cancelled
        q = self.paid()
        row = self.outs.rows[0]
        row.update(state="sending", begun=int(self.clock()))
        self.outs.save()
        again = self.new()
        again.step()
        self.assertEqual((again.status(q["payment_hash"])["state"], self.lnd.cancelled), ("sending", []))
        self.clock.t += cs.LOST_AFTER_S + 1
        again.step()
        self.assertEqual((again.status(q["payment_hash"])["state"], self.lnd.cancelled, self.lnd.sent), ("cancelled", [q["payment_hash"]], []))
        # the wallet has the send and the row has no txid (the crash came between them): settled, not sent again
        q2 = self.outs = self.new()
        q2 = self.paid()
        row = next(r for r in self.outs.rows if r["payment_hash"] == q2["payment_hash"])
        row.update(state="sending", begun=int(self.clock()))
        self.outs.save()
        self.lnd.sent.append((ADDR, MIL, cs.LABEL + q2["payment_hash"], "ab" * 32))
        after = self.new()
        after.step()
        self.assertEqual((after.status(q2["payment_hash"]), len(self.lnd.sent)), ({"state": "sent", "txid": "ab" * 32}, 1))

    def test_a_settle_that_fails_is_tried_again_and_the_coins_are_not_sent_again(self):
        q = self.paid()
        self.lnd.fail_settle = True
        self.outs.step()
        self.assertEqual((self.outs.status(q["payment_hash"])["state"], len(self.lnd.sent)), ("sending", 1))
        self.lnd.fail_settle = False
        self.outs.step()
        self.assertEqual((self.outs.status(q["payment_hash"])["state"], len(self.lnd.sent), self.lnd.settled), ("sent", 1, [q["payment_hash"]]))

    def test_the_days_cap_counts_what_was_sent_and_a_new_day_starts_again(self):
        self.outs = self.new(day_sats=3 * MIL)
        for _ in range(3):
            self.paid()
            self.outs.step()
        self.assertEqual(len(self.lnd.sent), 3)
        with self.assertRaises(cs.Refused) as e:
            self.outs.quote(ADDR, 20_000)
        self.assertEqual((e.exception.status, e.exception.error), (429, "cap_day"))
        self.clock.t += 86400
        self.outs.quote(ADDR, 20_000)

    def test_two_quotes_paid_at_once_cannot_pass_the_cap_together(self):
        self.outs = self.new(day_sats=3 * MIL)
        a, b = self.paid(2 * MIL), self.paid(2 * MIL)
        self.outs.step()
        self.assertEqual((self.outs.status(a["payment_hash"])["state"], self.outs.status(b["payment_hash"])["state"]), ("sent", "cancelled"))
        self.assertEqual((len(self.lnd.sent), self.lnd.cancelled), (1, [b["payment_hash"]]))

    def test_the_wallets_own_coins_are_kept(self):
        self.lnd.coins = 31 * MIL
        with self.assertRaises(cs.Refused) as e:
            self.outs.quote(ADDR, 2 * MIL)
        self.assertEqual(e.exception.error, "low")
        q = self.paid(MIL)
        self.lnd.coins = 30 * MIL  # spent elsewhere meanwhile (a channel opened)
        self.outs.step()
        self.assertEqual((self.outs.status(q["payment_hash"])["state"], self.lnd.sent), ("cancelled", []))

    def test_an_address_or_amount_that_cannot_be_used_is_refused_before_anything_is_asked(self):
        for address, sats in [("", MIL), ("bc1q", MIL), ("lnbc1" + "q" * 40, MIL), ("bc1q" + "q" * 38 + "<", MIL), (ADDR + "\n" + ADDR, MIL),
                              (ADDR, 19_999), (ADDR, 10 * MIL + 1), (ADDR, -5), (ADDR, "1000000"), (ADDR, None), (ADDR, True), (ADDR, 1.5)]:
            with self.assertRaises(cs.Refused, msg=(address, sats)) as e:
                self.outs.quote(address, sats)
            self.assertEqual(e.exception.status, 400)
        self.assertEqual(self.lnd.invoices, {})
        self.outs.quote("1" + "A" * 33, MIL)
        self.outs.quote(" " + ADDR + " ", 10 * MIL)

    def test_an_unpaid_quote_runs_out_and_too_many_at_once_are_refused(self):
        q = self.outs.quote(ADDR, MIL)
        self.clock.t += cs.QUOTE_S + 1
        self.outs.step()
        self.assertEqual((self.outs.status(q["payment_hash"])["state"], self.lnd.cancelled), ("cancelled", [q["payment_hash"]]))
        for _ in range(cs.MAX_OPEN_QUOTES):
            self.outs.quote(ADDR, MIL)
        with self.assertRaises(cs.Refused) as e:
            self.outs.quote(ADDR, MIL)
        self.assertEqual(e.exception.error, "busy")

    def test_over_http(self):
        srv = ThreadingHTTPServer(("127.0.0.1", 0), cs.handler_for(self.outs))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        base = "http://127.0.0.1:%d" % srv.server_address[1]

        def ask(path, body=None):
            req = urllib.request.Request(base + path, data=None if body is None else json.dumps(body).encode())
            try:
                with urllib.request.urlopen(req, timeout=5) as r:
                    return r.status, json.loads(r.read())
            except urllib.error.HTTPError as e:
                return e.code, json.loads(e.read())

        try:
            self.assertEqual(ask("/cashout/terms")[1]["max_sats"], 10 * MIL)
            code, q = ask("/cashout/quote", {"address": ADDR, "sats": MIL})
            self.assertEqual((code, q["total_sats"]), (200, 1_010_000))
            self.assertEqual(ask("/cashout/status?hash=" + q["payment_hash"]), (200, {"state": "waiting"}))
            self.assertEqual(ask("/cashout/quote", {"address": "nope", "sats": MIL})[0], 400)
            self.assertEqual(ask("/cashout/quote", [1])[0], 400)
            self.assertEqual(ask("/cashout/status?hash=zz")[0], 400)
            self.assertEqual(ask("/cashout/status?hash=" + "00" * 32)[0], 404)
            self.assertEqual(ask("/lease/terms")[0], 404)
        finally:
            srv.shutdown()


if __name__ == "__main__":
    unittest.main()
