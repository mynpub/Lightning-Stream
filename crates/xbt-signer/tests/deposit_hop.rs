//! The first deposit's hop, through the signer: the box's deposit address, the coins found there, and the
//! forwarding transaction the owner signs for.
#[path = "common/mod.rs"]
mod common;

use common::*;
use serde_json::json;
use xbt_signer::approval::deposit_forward_message;

const TO: &str = "bcrt1qw508d6qejxtdg4y5r3zarvary0c5xw7kygt080";

/// A deposit at the box's address is found by a scan and sent on, whole, to the address the owner signed for:
/// once, with every signature in the signer's log, and never on a signature made for another address.
#[test]
fn a_deposit_is_found_and_forwarded_once_on_the_owner_s_signature() {
    let _e = ENV.lock().unwrap_or_else(|p| p.into_inner());
    let rig = Rig::new(json!({}), false);
    let st = rig.call("deposit_status", json!({}));
    let (addr, script) = (st["address"].as_str().unwrap().to_string(), st["script"].as_str().unwrap().to_string());
    assert!(st["ok"] == true && st["scanned"] == false && (addr.starts_with('m') || addr.starts_with('n')), "{st}");
    assert!(script.starts_with("76a914") && script.ends_with("88ac"), "a pay-to-public-key-hash script: {script}");
    assert_ne!(script, rig.hot_spk(), "not the hot wallet's own script");

    let exp = xbt_signer::pyjson::now_f64() as i64 + 600;
    let sig = sign_human(&deposit_forward_message(&addr, TO, exp));
    // nothing has arrived: nothing to forward, and the signature is not used up
    let r = rig.call("deposit_forward", json!({"to": TO, "expiry": exp, "signature": sig}));
    assert!(r["ok"] == false && r["reason"].as_str().unwrap().contains("no confirmed deposit"), "{r}");

    rig.chain.credit(&hex::encode([0x51; 32]), 0, 250_000, &script, true);
    let st = rig.call("deposit_status", json!({"scan": true}));
    assert_eq!((st["scanned"].as_bool(), st["confirmed_sats"].as_i64(), st["coins"].as_array().map(Vec::len)), (Some(true), Some(250_000), Some(1)), "{st}");

    // a signature for one address does not send to another, and no signature sends nothing
    let other = "bcrt1qmine";
    let r = rig.call("deposit_forward", json!({"to": other, "expiry": exp, "signature": sig}));
    assert!(r["ok"] == false && r["reason"].as_str().unwrap().contains("human signature"), "{r}");
    let r = rig.call("deposit_forward", json!({"to": TO, "expiry": exp, "signature": ""}));
    assert_eq!(r["ok"], false, "{r}");
    // an expired signature is refused
    let old = exp - 10_000;
    let r = rig.call("deposit_forward", json!({"to": TO, "expiry": old, "signature": sign_human(&deposit_forward_message(&addr, TO, old))}));
    assert!(r["ok"] == false && r["reason"].as_str().unwrap().contains("expired"), "{r}");

    let r = rig.call("deposit_forward", json!({"to": TO, "expiry": exp, "signature": sig}));
    assert_eq!(r["ok"], true, "{r}");
    let fee = st["fee_sats"].as_i64().unwrap();
    assert_eq!((r["sats"].as_i64(), r["fee_sats"].as_i64(), r["inputs"].as_i64()), (Some(250_000 - fee), Some(fee), Some(1)), "{r}");
    let sigs = rig.sigs();
    let last = sigs.last().unwrap();
    assert_eq!((last["kind"].as_str(), last["rule"].as_str()), (Some("deposit_forward"), Some("human:deposit_forward_signature")), "{last}");
    assert_eq!(last["txid"], r["txid"], "{last}");
    let hist = rig.call("history", json!({"limit": 50})).to_string();
    assert!(hist.contains("deposit_forward"), "in the wallet's history: {hist}");

    // the same signature again sends nothing
    rig.chain.credit(&hex::encode([0x52; 32]), 0, 100_000, &script, true);
    let again = rig.call("deposit_forward", json!({"to": TO, "expiry": exp, "signature": sig}));
    assert_eq!(again["ok"], false, "one signature forwards once: {again}");
}

/// The node behind the open key, in memory: what it was asked, in order.
#[derive(Default)]
struct FakeOpen {
    calls: std::sync::Mutex<Vec<String>>,
    unreachable: std::sync::atomic::AtomicBool,
    back: std::sync::Mutex<Vec<serde_json::Value>>,
}

impl xbt_signer::ln_open::OpenBackend for FakeOpen {
    fn new_address(&self) -> xbt402::Result<String> {
        let mut c = self.calls.lock().unwrap();
        c.push("address".into());
        Ok(TO.to_string())
    }
    fn connect(&self, pubkey: &str, host: &str) -> xbt402::Result<()> {
        if host.starts_with("192.0.2.") {
            return Err(xbt_signer::err("ln_backend", "dial tcp: no route"));
        }
        if self.unreachable.load(std::sync::atomic::Ordering::SeqCst) {
            return Err(xbt_signer::err("ln_backend", "dial tcp: i/o timeout"));
        }
        self.calls.lock().unwrap().push(format!("connect {pubkey}@{host}"));
        Ok(())
    }
    fn open(&self, pubkey: &str, txid: &str, vout: u32, _sat_per_vbyte: u64) -> xbt402::Result<String> {
        self.calls.lock().unwrap().push(format!("open {pubkey} {txid}:{vout}"));
        Ok("ff".repeat(32))
    }
    fn pending(&self) -> xbt402::Result<Vec<serde_json::Value>> {
        Ok(vec![])
    }
    fn returned(&self) -> xbt402::Result<Vec<serde_json::Value>> {
        Ok(self.back.lock().unwrap().clone())
    }
}

/// With the open key: the deposit goes only to an address the node gave, and one channel opens, to the peer the
/// owner signed for, from that forwarded deposit alone, once it has a confirmation.
#[test]
fn with_the_open_key_the_deposit_goes_to_the_node_and_one_channel_opens_from_it() {
    use xbt_signer::approval::channel_open_message;
    let _e = ENV.lock().unwrap_or_else(|p| p.into_inner());
    let dir = tempfile::tempdir().unwrap();
    env_for(dir.path());
    let chain = FakeChain::new("regtest", 6_720);
    let root = root_with(dir.path(), &runbook_policy(json!({})));
    let node = std::sync::Arc::new(FakeOpen::default());
    let s = xbt_signer::signer::Signer::new(&root, xbt_signer::signer::SignerOptions { node: Some(chain.clone()), ln_open: Some(node.clone()), ..Default::default() }).unwrap();
    let st = call(&s, "deposit_status", json!({}));
    let (addr, script) = (st["address"].as_str().unwrap().to_string(), st["script"].as_str().unwrap().to_string());
    chain.credit(&hex::encode([0x71; 32]), 0, 250_000, &script, true);
    let exp = xbt_signer::pyjson::now_f64() as i64 + 600;

    // an address the node did not give is refused, even signed for
    let r = call(&s, "deposit_forward", json!({"to": TO, "expiry": exp, "signature": sign_human(&deposit_forward_message(&addr, TO, exp))}));
    assert!(r["ok"] == false && r["reason"].as_str().unwrap().contains("not an address your Lightning node gave"), "{r}");
    let a = call(&s, "funding_address", json!({}));
    assert_eq!((a["ok"].as_bool(), a["address"].as_str()), (Some(true), Some(TO)), "{a}");
    let exp2 = exp + 1;
    let f = call(&s, "deposit_forward", json!({"to": TO, "expiry": exp2, "signature": sign_human(&deposit_forward_message(&addr, TO, exp2))}));
    assert_eq!(f["ok"], true, "{f}");
    let fwd = f["txid"].as_str().unwrap().to_string();

    let peer = format!("02{}", "ab".repeat(32));
    let host = "203.0.113.7:9735";
    let open = |txid: &str, peer: &str, exp: i64| call(&s, "channel_open", json!({"peer": peer, "host": host, "forward_txid": txid, "expiry": exp,
        "signature": sign_human(&channel_open_message(peer, host, txid, exp))}));
    // not before the forwarded deposit confirms
    let r = open(&fwd, &peer, exp);
    assert!(r["ok"] == false && r["wait"] == true, "{r}");
    chain.mine(1);
    let st = call(&s, "funding_status", json!({}));
    assert!(st["open_key"] == true && st["forwards"][0]["txid"] == fwd.as_str() && st["forwards"][0]["confirmations"] == 1, "{st}");
    // never from a coin the signer did not forward; never on a signature for another peer
    let r = open(&hex::encode([0x71; 32]), &peer, exp);
    assert!(r["ok"] == false && r["reason"].as_str().unwrap().contains("not a deposit this app forwarded"), "{r}");
    let other = format!("03{}", "cd".repeat(32));
    let r = call(&s, "channel_open", json!({"peer": other, "host": host, "forward_txid": fwd, "expiry": exp,
        "signature": sign_human(&channel_open_message(&peer, host, &fwd, exp))}));
    assert!(r["ok"] == false && r["reason"].as_str().unwrap().contains("human signature"), "{r}");
    // two addresses, the first unreachable: the second is tried, with no second approval
    // (covered below by `the_peers_second_address_is_tried_when_the_first_cannot_be_reached`)
    // a peer that cannot be reached: nothing opened, and the same signature works once it can
    node.unreachable.store(true, std::sync::atomic::Ordering::SeqCst);
    let r = open(&fwd, &peer, exp);
    assert!(r["ok"] == false && r["retry"] == true, "{r}");
    node.unreachable.store(false, std::sync::atomic::Ordering::SeqCst);
    let r = open(&fwd, &peer, exp);
    assert_eq!((r["ok"].as_bool(), r["funding_txid"].as_str()), (Some(true), Some("ff".repeat(32).as_str())), "{r}");
    assert_eq!(*node.calls.lock().unwrap(), vec!["address".to_string(), format!("connect {peer}@{host}"), format!("open {peer} {fwd}:0")]);
    // once: not with the same signature, not with a new one
    assert_eq!(open(&fwd, &peer, exp)["ok"], false);
    let r = open(&fwd, &peer, exp + 5);
    assert!(r["ok"] == false && r["reason"].as_str().unwrap().contains("already opened"), "{r}");
    assert!(call(&s, "history", json!({"limit": 50})).to_string().contains("channel_open"));
    let st = call(&s, "funding_status", json!({}));
    assert_eq!(st["forwards"][0]["channel"]["funding_txid"].as_str(), Some("ff".repeat(32).as_str()), "{st}");
}

/// Without the open key nothing opens, and the owner is told why.
#[test]
fn without_the_open_key_no_address_is_given_and_no_channel_opens() {
    let _e = ENV.lock().unwrap_or_else(|p| p.into_inner());
    let rig = Rig::new(json!({}), false);
    let a = rig.call("funding_address", json!({}));
    assert!(a["ok"] == false && a["open_key"] == false, "{a}");
    assert_eq!(rig.call("funding_status", json!({}))["open_key"], false);
    let exp = xbt_signer::pyjson::now_f64() as i64 + 600;
    let peer = format!("02{}", "ab".repeat(32));
    let r = rig.call("channel_open", json!({"peer": peer, "host": "203.0.113.7:9735", "forward_txid": "00".repeat(32), "expiry": exp,
        "signature": sign_human(&xbt_signer::approval::channel_open_message(&peer, "203.0.113.7:9735", &"00".repeat(32), exp))}));
    assert!(r["ok"] == false && r["reason"].as_str().unwrap().contains("no key to open channels"), "{r}");
}

/// A node with two addresses: where the first cannot be reached the second is tried, on the one approval that names both.
#[test]
fn the_peers_second_address_is_tried_when_the_first_cannot_be_reached() {
    use xbt_signer::approval::channel_open_message;
    let _e = ENV.lock().unwrap_or_else(|p| p.into_inner());
    let dir = tempfile::tempdir().unwrap();
    env_for(dir.path());
    let chain = FakeChain::new("regtest", 6_720);
    let root = root_with(dir.path(), &runbook_policy(json!({})));
    let node = std::sync::Arc::new(FakeOpen::default());
    let s = xbt_signer::signer::Signer::new(&root, xbt_signer::signer::SignerOptions { node: Some(chain.clone()), ln_open: Some(node.clone()), ..Default::default() }).unwrap();
    let st = call(&s, "deposit_status", json!({}));
    chain.credit(&hex::encode([0x72; 32]), 0, 250_000, st["script"].as_str().unwrap(), true);
    let exp = xbt_signer::pyjson::now_f64() as i64 + 600;
    call(&s, "funding_address", json!({}));
    let f = call(&s, "deposit_forward", json!({"to": TO, "expiry": exp, "signature": sign_human(&deposit_forward_message(st["address"].as_str().unwrap(), TO, exp))}));
    chain.mine(1);
    let (peer, fwd) = (format!("02{}", "ab".repeat(32)), f["txid"].as_str().unwrap().to_string());
    let open = |host: &str| call(&s, "channel_open", json!({"peer": peer, "host": host, "forward_txid": fwd, "expiry": exp,
        "signature": sign_human(&channel_open_message(&peer, host, &fwd, exp))}));
    let r = open("192.0.2.1:9735");
    assert!(r["ok"] == false && r["retry"] == true && r["reason"].as_str().unwrap().contains("could not reach that node at 192.0.2.1:9735"), "{r}");
    let r = open("192.0.2.1:9735, node.onion:9735");
    assert_eq!((r["ok"].as_bool(), r["reached_at"].as_str()), (Some(true), Some("node.onion:9735")), "{r}");
    assert_eq!(node.calls.lock().unwrap().last().unwrap(), &format!("open {peer} {fwd}:0"));
    assert_eq!(open("192.0.2.1:9735,not an address")["ok"], false);
}

/// One approval for the first deposit and its channel (the owner sends the deposit and leaves): the watcher finds
/// the deposit, forwards it to the signed address and opens the signed peer's channel once it confirms, trying
/// again while the other node is not ready. Nothing but what was signed, and nothing after a cancel or the expiry.
#[test]
fn one_approval_orders_the_deposit_forwarded_and_its_channel_opened_by_the_watcher() {
    use xbt_signer::approval::funding_order_message;
    let _e = ENV.lock().unwrap_or_else(|p| p.into_inner());
    let dir = tempfile::tempdir().unwrap();
    env_for(dir.path());
    let chain = FakeChain::new("regtest", 6_720);
    let root = root_with(dir.path(), &runbook_policy(json!({})));
    let node = std::sync::Arc::new(FakeOpen::default());
    let s = xbt_signer::signer::Signer::new(&root, xbt_signer::signer::SignerOptions { node: Some(chain.clone()), ln_open: Some(node.clone()), ..Default::default() }).unwrap();
    let st = call(&s, "deposit_status", json!({}));
    let (addr, script) = (st["address"].as_str().unwrap().to_string(), st["script"].as_str().unwrap().to_string());
    let peer = format!("02{}", "ab".repeat(32));
    let host = "203.0.113.7:9735";
    let now = xbt_signer::pyjson::now_f64() as i64;
    let exp = now + 3 * 86_400;
    let order = |to: &str, peer: &str, exp: i64, signed_to: &str| call(&s, "funding_order_set", json!({"to": to, "peer": peer, "host": host, "expiry": exp,
        "signature": sign_human(&funding_order_message(&addr, signed_to, peer, host, exp))}));
    // only to an address the node gave, only as signed, and not further ahead than a week
    assert!(order(TO, &peer, exp, TO)["reason"].as_str().unwrap().contains("not an address your Lightning node gave"));
    assert_eq!(call(&s, "funding_address", json!({}))["address"], TO);
    assert_eq!(order(TO, &peer, exp, "bcrt1qother")["rule"], "human_sig");
    assert!(order(TO, &peer, now + 30 * 86_400, TO)["reason"].as_str().unwrap().contains("7 days"));
    let r = order(TO, &peer, exp, TO);
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(call(&s, "funding_status", json!({}))["order"]["state"], "waiting");

    // nothing has arrived: the watcher does nothing, and does not scan again until a block comes
    assert!(s.funding_order_step_for_test().is_none());
    chain.credit(&hex::encode([0x81; 32]), 0, 250_000, &script, true);
    assert!(s.funding_order_step_for_test().is_none(), "no new block since the last look");
    chain.mine(1);
    age_order(&root, "last_scan");
    let a = s.funding_order_step_for_test().expect("the deposit is forwarded");
    let fwd = a["funding_order"]["forwarded"].as_str().expect("forwarded").to_string();
    let last = sigs_of(&s).pop().unwrap();
    assert_eq!((last["kind"].as_str(), last["rule"].as_str()), (Some("deposit_forward"), Some("human:funding_order")), "{last}");
    assert_eq!(call(&s, "funding_status", json!({}))["order"]["state"], "forwarded");

    // not before the forwarded deposit confirms; then a node that is not ready is tried again
    assert!(s.funding_order_step_for_test().is_none());
    chain.mine(1);
    node.unreachable.store(true, std::sync::atomic::Ordering::SeqCst);
    let a = s.funding_order_step_for_test().unwrap();
    assert!(a["funding_order"]["open_waits"].is_string(), "{a}");
    assert!(s.funding_order_step_for_test().is_none(), "not again within the wait");
    node.unreachable.store(false, std::sync::atomic::Ordering::SeqCst);
    age_order(&root, "last_try");
    let a = s.funding_order_step_for_test().unwrap();
    assert_eq!(a["funding_order"]["opened"].as_str(), Some("ff".repeat(32).as_str()), "{a}");
    assert!(node.calls.lock().unwrap().contains(&format!("open {peer} {fwd}:0")));
    let st = call(&s, "funding_status", json!({}));
    assert_eq!((st["order"]["state"].as_str(), st["forwards"][0]["channel"]["funding_txid"].as_str()), (Some("done"), Some("ff".repeat(32).as_str())), "{st}");
    // done: a second deposit is not touched by the same approval
    chain.credit(&hex::encode([0x82; 32]), 0, 300_000, &script, true);
    chain.mine(1);
    assert!(s.funding_order_step_for_test().is_none());
    let hist = call(&s, "history", json!({"limit": 50})).to_string();
    assert!(hist.contains("funding_order") && hist.contains("deposit_forward") && hist.contains("channel_open"), "{hist}");

    // a cancelled order does nothing; an expired one ends itself
    let exp2 = exp + 1;
    assert_eq!(call(&s, "funding_address", json!({}))["ok"], true);
    let to2 = call(&s, "funding_address", json!({}))["address"].as_str().unwrap().to_string();
    let r = call(&s, "funding_order_set", json!({"to": to2, "peer": peer, "host": host, "expiry": exp2,
        "signature": sign_human(&funding_order_message(&addr, &to2, &peer, host, exp2))}));
    assert_eq!(r["ok"], true, "{r}");
    assert_eq!(call(&s, "funding_order_cancel", json!({}))["cancelled"], true);
    chain.mine(1);
    assert!(s.funding_order_step_for_test().is_none() && call(&s, "funding_status", json!({}))["order"].is_null());
}

/// After a close, the coins that came back go into a new channel to the same node with nobody asked: only a coin
/// from a channel this app opened, only to that channel's node, not a small one, not twice, and not without end.
#[test]
fn the_coins_a_closed_channel_gave_back_open_a_new_one_to_the_same_node() {
    use xbt_signer::approval::funding_order_message;
    let _e = ENV.lock().unwrap_or_else(|p| p.into_inner());
    let dir = tempfile::tempdir().unwrap();
    env_for(dir.path());
    let chain = FakeChain::new("regtest", 6_720);
    let root = root_with(dir.path(), &runbook_policy(json!({})));
    let node = std::sync::Arc::new(FakeOpen::default());
    let s = xbt_signer::signer::Signer::new(&root, xbt_signer::signer::SignerOptions { node: Some(chain.clone()), ln_open: Some(node.clone()), ..Default::default() }).unwrap();
    let st = call(&s, "deposit_status", json!({}));
    let (addr, script) = (st["address"].as_str().unwrap().to_string(), st["script"].as_str().unwrap().to_string());
    let peer = format!("02{}", "ab".repeat(32));
    let host = "203.0.113.7:9735";
    let exp = xbt_signer::pyjson::now_f64() as i64 + 86_400;
    let look_again = || {
        let p = root.join(".run/funding.json");
        let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
        v["reopen"] = serde_json::Value::Null;
        std::fs::write(&p, v.to_string()).unwrap();
    };
    let coin = |channel: &str, peer: &str, txid: &str, sats: i64, conf: i64| json!({"channel_txid": channel, "peer": peer, "txid": txid, "vout": 1, "sats": sats, "confirmations": conf});
    let opens = || node.calls.lock().unwrap().iter().filter(|c| c.starts_with("open ")).count();

    // no channel of this app yet: a coin from somebody's closed channel is nothing to it
    *node.back.lock().unwrap() = vec![coin(&"ff".repeat(32), &peer, &"c1".repeat(32), 240_000, 3)];
    assert!(s.reopen_step_for_test().is_none());

    assert_eq!(call(&s, "funding_address", json!({}))["address"], TO);
    let r = call(&s, "funding_order_set", json!({"to": TO, "peer": peer, "host": host, "expiry": exp, "signature": sign_human(&funding_order_message(&addr, TO, &peer, host, exp))}));
    assert_eq!(r["ok"], true, "{r}");
    chain.credit(&hex::encode([0x91; 32]), 0, 250_000, &script, true);
    chain.mine(1);
    assert!(s.funding_order_step_for_test().unwrap()["funding_order"]["forwarded"].is_string());
    chain.mine(1);
    assert_eq!(s.funding_order_step_for_test().unwrap()["funding_order"]["opened"].as_str(), Some("ff".repeat(32).as_str()));
    assert_eq!(opens(), 1);

    // not a coin from a channel with another node, a small one, or an unconfirmed one
    let other = format!("03{}", "cd".repeat(32));
    *node.back.lock().unwrap() = vec![coin(&"ee".repeat(32), &other, &"c2".repeat(32), 240_000, 3), coin(&"ff".repeat(32), &other, &"c3".repeat(32), 240_000, 3),
                                      coin(&"ff".repeat(32), &peer, &"c4".repeat(32), 19_999, 3), coin(&"ff".repeat(32), &peer, &"c5".repeat(32), 240_000, 0)];
    look_again();
    assert!(s.reopen_step_for_test().is_none());
    assert_eq!(opens(), 1);

    // the coin the close gave back: one channel, to the signed node at the signed address, from that coin alone
    let c1 = "c1".repeat(32);
    *node.back.lock().unwrap() = vec![coin(&"ff".repeat(32), &peer, &c1, 240_000, 3)];
    assert!(s.reopen_step_for_test().is_none(), "not looked for again within the wait");
    look_again();
    let a = s.reopen_step_for_test().expect("reopened");
    assert_eq!((a["reopen"]["opened"].as_str(), a["reopen"]["sats"].as_i64()), (Some("ff".repeat(32).as_str()), Some(240_000)), "{a}");
    {
        let calls = node.calls.lock().unwrap();
        assert_eq!(calls[calls.len() - 2..], [format!("connect {peer}@{host}"), format!("open {peer} {c1}:1")], "{calls:?}");
    }
    let st = call(&s, "funding_status", json!({}));
    assert_eq!((st["reopens"][0]["from"].as_str(), st["reopens"][0]["peer"].as_str()), (Some(format!("{c1}:1").as_str()), Some(peer.as_str())), "{st}");
    assert!(call(&s, "history", json!({"limit": 50})).to_string().contains("channel_reopen"));
    // the same coin never twice
    look_again();
    assert!(s.reopen_step_for_test().is_none());
    assert_eq!(opens(), 2);

    // a node that cannot be reached: said, and tried again later; then two more, and the fourth in a week is left
    node.unreachable.store(true, std::sync::atomic::Ordering::SeqCst);
    *node.back.lock().unwrap() = vec![coin(&"ff".repeat(32), &peer, &"d1".repeat(32), 230_000, 2)];
    look_again();
    assert!(s.reopen_step_for_test().unwrap()["reopen"]["waits"].is_string());
    node.unreachable.store(false, std::sync::atomic::Ordering::SeqCst);
    // the second from a channel that node opened to here (bought room): what the box earned through it
    for (ch, t) in [("ff", "d1"), ("ee", "d2")] {
        *node.back.lock().unwrap() = vec![coin(&ch.repeat(32), &peer, &t.repeat(32), 230_000, 2)];
        look_again();
        assert!(s.reopen_step_for_test().unwrap()["reopen"]["opened"].is_string());
    }
    *node.back.lock().unwrap() = vec![coin(&"ff".repeat(32), &peer, &"d3".repeat(32), 230_000, 2)];
    look_again();
    assert!(s.reopen_step_for_test().is_none());
    assert_eq!(opens(), 4);
    assert!(call(&s, "funding_status", json!({}))["reopen"]["last_error"].as_str().unwrap().contains("again and again"));
}

/// The order's `field` (a time) moved an hour back, as if that long had passed.
fn age_order(root: &std::path::Path, field: &str) {
    let p = root.join(".run/funding.json");
    let mut v: serde_json::Value = serde_json::from_slice(&std::fs::read(&p).unwrap()).unwrap();
    let t = v["order"][field].as_i64().unwrap_or(0) - 3_600;
    v["order"][field] = t.into();
    std::fs::write(&p, v.to_string()).unwrap();
}

fn sigs_of(s: &xbt_signer::signer::Signer) -> Vec<serde_json::Value> {
    call(s, "signatures", json!({"limit": 50}))["signatures"].as_array().cloned().unwrap_or_default()
}
