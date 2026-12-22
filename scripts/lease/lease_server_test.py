#!/usr/bin/env python3
"""Tests of lease_server.py against a node in memory: python3 scripts/lease/lease_server_test.py"""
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
import lease_server as ls  # noqa: E402

HOST = "02" + "ab" * 32
OTHER = "03" + "cd" * 32


class FakeLnd:
    """A node that holds invoices and opens channels in memory."""

    def __init__(self):
        self.invoices = {}  # hash -> state
        self.theirs = {HOST: 1, OTHER: 1}  # channels each host opened to us
        self.points = set()
        self.fail_open = None
        self.fail_settle = False
        self.opened, self.settled, self.cancelled = [], [], []

    def channels_with(self, node):
        return [(f"their{i}:0", False, 250_000) for i in range(self.theirs.get(node, 0))] + \
               [(p, True, 500_000) for p in self.points if p.startswith(node[:8])]

    def live_points(self):
        return set(self.points)

    def add_hold_invoice(self, payment_hash, sats, memo, expiry):
        self.invoices[payment_hash] = "OPEN"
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

    def open_channel(self, node, sats):
        if self.fail_open:
            raise RuntimeError(self.fail_open)
        p = f"{node[:8]}{len(self.opened):02d}:0"
        self.points.add(p)
        self.opened.append((node, sats))
        return p


class LeaseTests(unittest.TestCase):
    def setUp(self):
        self.dir = tempfile.TemporaryDirectory()
        self.path = os.path.join(self.dir.name, "leases.json")
        self.lnd = FakeLnd()
        self.t = [1_800_000_000]
        self.leases = self.make()

    def tearDown(self):
        self.dir.cleanup()

    def make(self, total=5_000_000, per_day=2):
        return ls.Leases(self.lnd, self.path, 500_000, 5_000, total, per_day, now=lambda: self.t[0])

    def refused(self, node, leases=None):
        with self.assertRaises(ls.Refused) as c:
            (leases or self.leases).quote(node)
        return c.exception.error

    def test_a_paid_quote_gets_its_channel_and_only_then_is_the_fee_taken(self):
        q = self.leases.quote(HOST.upper())
        self.assertEqual((q["fee_sats"], q["size_sats"]), (5_000, 500_000))
        h = q["payment_hash"]
        self.assertEqual(self.leases.status(h)["state"], "waiting")
        self.leases.step()
        self.assertEqual(self.lnd.opened, [], "nothing opens before the fee is held")
        self.lnd.invoices[h] = "ACCEPTED"
        self.leases.step()
        self.assertEqual(self.lnd.opened, [(HOST, 500_000)])
        self.assertEqual(self.lnd.settled, [h])
        st = self.leases.status(h)
        self.assertEqual((st["state"], st["funding_txid"]), ("open", HOST[:8] + "00"))
        self.assertNotIn("preimage", json.load(open(self.path))["leases"][0], "a used preimage is not kept")
        self.assertEqual(os.stat(self.path).st_mode & 0o777, 0o600)
        self.assertEqual(self.refused(HOST), "already")

    def test_a_node_may_hold_as_many_leases_as_the_owner_set_each_counted_at_its_own_size(self):
        self.leases.per_host = 2
        h = self.leases.quote(HOST)["payment_hash"]
        self.lnd.invoices[h] = "ACCEPTED"
        self.leases.step()
        # the size changed since: the first stays what it was sold as, the second is the new size
        self.leases.size, self.leases.fee, self.leases.total = 2_000_000, 20_000, 2_500_000
        q = self.leases.quote(HOST)
        self.assertEqual((q["size_sats"], q["fee_sats"]), (2_000_000, 20_000))
        self.lnd.invoices[q["payment_hash"]] = "ACCEPTED"
        self.leases.step()
        self.assertEqual(self.lnd.opened, [(HOST, 500_000), (HOST, 2_000_000)])
        self.assertEqual(self.refused(HOST), "already")
        # the total counts 500,000 + 2,000,000, not two of the new size
        self.leases.per_host = 3
        self.assertEqual(self.refused(HOST), "cap")
        self.leases.total = 4_500_000
        self.assertEqual(self.refused(HOST), "cap_day")
        self.t[0] += 86_400
        self.assertIn("invoice", self.leases.quote(HOST))

    def test_an_open_that_fails_cancels_the_held_payment(self):
        h = self.leases.quote(HOST)["payment_hash"]
        self.lnd.invoices[h] = "ACCEPTED"
        self.lnd.fail_open = "lnd 500: not enough funds"
        self.leases.step()
        self.assertEqual((self.lnd.settled, self.lnd.cancelled), ([], [h]), "the host pays nothing")
        st = self.leases.status(h)
        self.assertEqual(st["state"], "cancelled")
        self.assertIn("could not be opened", st["reason"])
        self.lnd.fail_open = None
        self.assertTrue(self.leases.quote(HOST)["invoice"], "and may ask again")

    def test_only_a_host_with_its_own_channel_here_and_one_open_quote_each(self):
        self.assertEqual(self.refused("02" + "ee" * 32), "no_channel")
        self.assertEqual(self.refused("nonsense"), "node")
        first = self.leases.quote(HOST)["payment_hash"]
        # an unpaid quote is replaced by the next one: its invoice is cancelled, so it cannot be paid after all
        second = self.leases.quote(HOST)["payment_hash"]
        self.assertNotEqual(first, second)
        self.assertEqual(self.lnd.invoices[first], "CANCELED")
        self.assertEqual(self.leases.status(first)["state"], "cancelled")
        # one whose payment is held is not: the host waits for its channel
        self.lnd.invoices[second] = "ACCEPTED"
        self.assertEqual(self.refused(HOST), "quoted")

    def test_an_unpaid_quote_is_cancelled_when_it_expires(self):
        h = self.leases.quote(HOST)["payment_hash"]
        self.t[0] += ls.QUOTE_S + 1
        self.leases.step()
        self.assertEqual((self.leases.status(h)["state"], self.lnd.cancelled), ("cancelled", [h]))

    def test_the_caps_hold_also_for_a_quote_paid_after_the_room_went(self):
        small = self.make(total=500_000)
        a = small.quote(HOST)["payment_hash"]
        b = small.quote(OTHER)["payment_hash"]  # quoted while there was room
        self.lnd.invoices[a] = self.lnd.invoices[b] = "ACCEPTED"
        small.step()
        self.assertEqual(len(self.lnd.opened), 1, "one lease fits the total")
        self.assertEqual(sorted([small.status(a)["state"], small.status(b)["state"]]), ["cancelled", "open"])
        self.assertEqual(len(self.lnd.cancelled), 1, "the second host's held payment is given back")
        # a lease whose channel has closed makes room again
        self.lnd.points.clear()
        self.t[0] += 86_400
        self.assertTrue(small.quote(OTHER))

    def test_no_more_than_the_days_leases(self):
        one = self.make(per_day=1)
        h = one.quote(HOST)["payment_hash"]
        self.lnd.invoices[h] = "ACCEPTED"
        one.step()
        self.assertEqual(self.refused(OTHER, one), "cap_day")
        self.t[0] += 86_400
        self.assertTrue(one.quote(OTHER))

    def test_a_settle_that_fails_is_tried_again_and_the_state_survives_a_restart(self):
        h = self.leases.quote(HOST)["payment_hash"]
        self.lnd.invoices[h] = "ACCEPTED"
        self.lnd.fail_settle = True
        self.leases.step()
        self.assertEqual((len(self.lnd.opened), self.leases.status(h)["state"]), (1, "opening"))
        self.lnd.fail_settle = False
        again = self.make()  # a restart reads the file
        again.step()
        self.assertEqual((len(self.lnd.opened), again.status(h)["state"], self.lnd.settled), (1, "open", [h]), "no second channel")

    def test_the_transactions_behind_a_funding_are_listed_breadth_first_to_what_pins_it(self):
        F, A, C, B = "f1" * 32, "a1" * 32, "c1" * 32, "b1" * 32

        class Node:
            """funding <- a <- (coinbase c | b, pinned by itself); funding's second input is below the split."""
            txs = {
                F: {"vin": [{"txid": A, "prevout": {"height": 970_100, "scriptPubKey": {"type": "witness_v0_keyhash"}}, "txinwitness": ["00"]},
                            {"txid": "0d" * 32, "prevout": {"height": 900_000}}]},
                A: {"hex": "aa", "blockhash": "ba", "vin": [
                    {"txid": C, "prevout": {"height": 970_000, "generated": True}},
                    {"txid": B, "prevout": {"height": 970_050}}]},
                C: {"hex": "cc", "blockhash": "bc", "vin": [{"coinbase": "00"}]},
                B: {"hex": "bb", "blockhash": "bb", "vin": [
                    {"txid": "0e" * 32, "scriptSig": {"hex": "09" + "30" * 8 + "21" + "2102"}, "prevout": {"height": 969_000, "scriptPubKey": {"type": "pubkeyhash"}}}]},
            }

            def block(self, bh):
                return ["11" * 32, next(k for k, t in self.txs.items() if t.get("blockhash") == bh), "22" * 32]

            def call(self, method, *p):
                if method == "getrawtransaction":
                    return self.txs[p[0]]
                return "00" * 80 if method == "getblockheader" else {"tx": self.block(p[0]), "height": 970_000}

        node = Node()
        want = [{"raw": t["hex"], "height": 970_000, "proof": ls.merkle_proof("00" * 80, node.block(t["blockhash"]), k)} for k, t in ((A, node.txs[A]), (C, node.txs[C]), (B, node.txs[B]))]
        items = ls.funding_proof(node, F, 961_640)
        self.assertEqual(items, want)
        self.assertEqual(len(ls.funding_proof(node, F, 961_640, most=2)), 2)
        # served one at a time, for an open lease only
        self.leases.chain = node
        h = self.leases.quote(HOST)["payment_hash"]
        with self.assertRaises(ls.Refused):
            self.leases.proof(h, 0)
        self.lnd.invoices[h] = "ACCEPTED"
        self.leases.step()
        row = next(r for r in self.leases.rows if r["payment_hash"] == h)
        self.leases.proofs[row["channel_point"]] = items
        self.assertEqual(self.leases.proof(h, 1), dict(want[1], count=3, parts=1))
        with self.assertRaises(ls.Refused):
            self.leases.proof(h, 3)
        # a large transaction comes in pieces, its proof with the first
        big = "ab" * 9_000
        self.leases.proofs[row["channel_point"]] = [{"raw": big, "proof": "p", "height": 5}]
        got = [self.leases.proof(h, 0, k) for k in range(3)]
        self.assertEqual(([g["parts"] for g in got], "".join(g["raw"] for g in got), ["proof" in g for g in got]), ([3, 3, 3], big, [True, False, False]))
        with self.assertRaises(ls.Refused):
            self.leases.proof(h, 0, 3)

    def test_a_block_proof_is_the_nodes_merkle_block(self):
        # Bitcoin block 100000 (4 transactions): the proof of its second, as bitcoind's gettxoutproof gives it
        txids = ["8c14f0db3df150123e6f3dbbf30f8b955a8249b62ac1d1ff16284aefa3d06d87", "fff2525b8931402dd09222c50775608f75787bd2b87e56995a7bdd30f79702c4",
                 "6359f0868171b1d194cbee1af2f16ea598ae8fad666d9b012c8ed2b79a236ec4", "e9a66845e05d5abc0ad04ec80f774a7e585c6e8db975962d069a522137b80c1d"]
        proof = bytes.fromhex(ls.merkle_proof("00" * 80, txids, txids[1]))
        self.assertEqual(proof[80:84], (4).to_bytes(4, "little"))
        # three hashes (the first txid, the second, the right half's root) and the bits 1,1,0,1,0 = 0x0b
        self.assertEqual(proof[84], 3)
        self.assertEqual(proof[85:117], bytes.fromhex(txids[0])[::-1])
        self.assertEqual(proof[117:149], bytes.fromhex(txids[1])[::-1])
        right = ls.dsha(bytes.fromhex(txids[2])[::-1] + bytes.fromhex(txids[3])[::-1])
        self.assertEqual(proof[149:181], right)
        self.assertEqual(proof[181:], bytes([1, 0x0b]))
        root = ls.dsha(ls.dsha(proof[85:117] + proof[117:149]) + right)
        self.assertEqual(root[::-1].hex(), "f3e94742aca4b5ef85488dc37c06c3282295ffec960994b2c0d5ac2a25a95766")

    def test_over_http(self):
        srv = ThreadingHTTPServer(("127.0.0.1", 0), ls.handler_for(self.leases))
        threading.Thread(target=srv.serve_forever, daemon=True).start()
        base = f"http://127.0.0.1:{srv.server_address[1]}"

        def call(path, body=None):
            req = urllib.request.Request(base + path, data=None if body is None else json.dumps(body).encode(), method="POST" if body is not None else "GET")
            try:
                with urllib.request.urlopen(req, timeout=5) as r:
                    return r.status, json.loads(r.read())
            except urllib.error.HTTPError as e:
                return e.code, json.loads(e.read())

        try:
            self.assertEqual(call("/lease/terms"), (200, {"fee_sats": 5_000, "size_sats": 500_000}))
            s, q = call("/lease/quote", {"node": HOST})
            self.assertEqual(s, 200)
            self.assertEqual(call("/lease/status?hash=" + q["payment_hash"]), (200, {"state": "waiting"}))
            self.assertEqual(call("/lease/quote", {"node": "02" + "ee" * 32})[0], 403)
            # asked again unpaid: a new quote in its place; with the payment held: wait
            s, q2 = call("/lease/quote", {"node": HOST})
            self.assertEqual((s, q2["payment_hash"] != q["payment_hash"]), (200, True))
            self.lnd.invoices[q2["payment_hash"]] = "ACCEPTED"
            self.assertEqual(call("/lease/quote", {"node": HOST})[0], 409)
            self.assertEqual(call("/lease/status?hash=zz")[0], 400)
            self.assertEqual(call("/elsewhere")[0], 404)
        finally:
            srv.shutdown()
            srv.server_close()


if __name__ == "__main__":
    unittest.main()
