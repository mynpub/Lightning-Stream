//! Opening the first channel: the Lightning node's second key, for the funding step only.
//!
//! The key the wallet pays with ([`crate::macaroon::NEEDED_OPS`]) cannot move coins on chain, and stays
//! that narrow. Opening a channel needs more (a new address, a peer to connect to, coins to spend), so
//! it has a key of its own, [`OPEN_OPS`], read from `B2_LN_OPEN_MACAROON` and used for exactly three
//! calls: a new address of the node (where the deposit is forwarded to, [`crate::deposit`]), a
//! connection to the peer the owner chose, and one channel to that peer, funded from the forwarded
//! deposit alone. An LND macaroon cannot be limited to one peer or one coin, so the signer is what
//! limits it: an address is only asked for, never given; a channel opens only on the owner's signature
//! over the peer and the coin, and only from a coin this signer forwarded itself.
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};

use crate::ln::LndRest;
use crate::{err, Result};

/// What the open key holds: the calls above, and reading what they did.
pub const OPEN_OPS: [&str; 6] = ["address:write", "offchain:read", "offchain:write", "onchain:read", "onchain:write", "peers:write"];
pub const ENV_MACAROON: &str = "B2_LN_OPEN_MACAROON";
/// The most forwarded deposits and node addresses remembered.
const KEPT: usize = 200;

/// The node, as the funding step uses it.
pub trait OpenBackend: Send + Sync {
    /// A new on-chain address of the node (`GET /v1/newaddress`, native segwit).
    fn new_address(&self) -> Result<String>;
    /// Connect to `pubkey@host` (`POST /v1/peers`). Already connected is no error.
    fn connect(&self, pubkey: &str, host: &str) -> Result<()>;
    /// One private channel to `pubkey`, funded with everything in `txid:vout` and nothing else
    /// (`POST /v1/channels`, `fund_max` over that one outpoint): the funding transaction's id. The funding
    /// transaction pays `sat_per_vbyte` ([`open_fee_rate`]).
    fn open(&self, pubkey: &str, txid: &str, vout: u32, sat_per_vbyte: u64) -> Result<String>;
    /// `GET /v1/channels/pending`: the channels still opening.
    fn pending(&self) -> Result<Vec<Value>>;
    /// The channels that are closing ([`closing_of`]); a node that is not asked: none.
    fn closing(&self) -> Result<Value> {
        Ok(json!({"count": 0, "sats": 0, "blocks": 0}))
    }
    /// The node's confirmed coins that came back from closed channels ([`returned_of`]); a node that is not asked: none.
    fn returned(&self) -> Result<Vec<Value>> {
        Ok(vec![])
    }
}

/// The coins that came back from closed channels: every confirmed coin of the node (`GET /v1/utxos`) made by the
/// closing transaction of a closed channel (`GET /v1/channels/closed`) or by a sweep of what that close left
/// locked. Each as `{channel_txid, peer, txid, vout, sats, confirmations}`, `channel_txid` being the closed
/// channel's funding transaction.
pub fn returned_of(closed: &Value, utxos: &Value) -> Vec<Value> {
    let n = |v: &Value| v.as_str().and_then(|s| s.parse::<i64>().ok()).or(v.as_i64()).unwrap_or(0);
    let mut from: std::collections::HashMap<String, (String, String)> = Default::default();
    for c in closed.get("channels").and_then(Value::as_array).into_iter().flatten() {
        let Some(funding) = c["channel_point"].as_str().and_then(|p| p.split(':').next()).filter(|t| t.len() == 64) else { continue };
        let of = (funding.to_string(), c["remote_pubkey"].as_str().unwrap_or("").to_ascii_lowercase());
        let sweeps = c["resolutions"].as_array().into_iter().flatten().filter_map(|r| r["sweep_txid"].as_str());
        for t in c["closing_tx_hash"].as_str().into_iter().chain(sweeps).filter(|t| t.len() == 64) {
            from.insert(t.to_ascii_lowercase(), of.clone());
        }
    }
    utxos.get("utxos").and_then(Value::as_array).into_iter().flatten().filter_map(|u| {
        // the outpoint as the node's REST gives it (an object), or as one "txid:n" string
        let o = &u["outpoint"];
        let (txid, vout) = match o.as_str().and_then(|s| s.split_once(':')) {
            Some((t, i)) => (t.to_string(), i.parse::<i64>().ok()?),
            None => (o["txid_str"].as_str()?.to_string(), n(&o["output_index"])),
        };
        let (channel, peer) = from.get(&txid.to_ascii_lowercase())?;
        Some(json!({"channel_txid": channel, "peer": peer, "txid": txid.to_ascii_lowercase(), "vout": vout, "sats": n(&u["amount_sat"]), "confirmations": n(&u["confirmations"])}))
    }).collect()
}

/// The channels that are closing, from the node's `GET /v1/channels/pending`: how many, the sats of ours still held in
/// them, and the most blocks until the last of it is ours to spend again (0: only confirmations to wait for).
pub fn closing_of(pending: &Value) -> Value {
    let n = |v: &Value| v.as_str().and_then(|s| s.parse::<i64>().ok()).or(v.as_i64()).unwrap_or(0);
    let list = |k: &str| pending.get(k).and_then(Value::as_array).cloned().unwrap_or_default();
    let (waiting, forced) = (list("waiting_close_channels"), list("pending_force_closing_channels"));
    let sats: i64 = waiting.iter().chain(forced.iter()).map(|c| n(&c["limbo_balance"]).max(0)).sum();
    let blocks = forced.iter().map(|c| n(&c["blocks_til_maturity"])).max().unwrap_or(0).max(0);
    json!({"count": waiting.len() + forced.len(), "sats": sats, "blocks": blocks})
}

/// Why a macaroon is not an open key, if it is not: a permission missing, or (as `strict`, on mainnet)
/// one beyond [`OPEN_OPS`].
pub fn not_an_open_key(ops: &[String], readable: bool, strict: bool) -> Option<String> {
    let need = OPEN_OPS.join(" ");
    if !readable {
        return Some(format!("the open key's permissions cannot be read: bake one with only {need}"));
    }
    let missing: Vec<&str> = ["address:write", "offchain:write", "onchain:write", "peers:write"].into_iter().filter(|o| !ops.iter().any(|x| x == o)).collect();
    if !missing.is_empty() {
        return Some(format!("the open key lacks {}: bake one with {need}", missing.join(", ")));
    }
    let excess: Vec<&str> = ops.iter().map(String::as_str).filter(|o| !OPEN_OPS.contains(o)).collect();
    (strict && !excess.is_empty()).then(|| format!("the open key grants {}: bake one with only {need}", excess.join(", ")))
}

/// LND over REST with the open key. `strict`: refuse a key with more than [`OPEN_OPS`] (mainnet).
pub struct LndOpen {
    rest: LndRest,
}

impl LndOpen {
    pub fn new(base: &str, macaroon: &Path, tls_cert: Option<&Path>, strict: bool) -> Result<Self> {
        let bytes = std::fs::read(macaroon).map_err(|e| err("ln_config", format!("open key {}: {e}", macaroon.display())))?;
        let m = crate::macaroon::parse(&bytes).map_err(|e| err("ln_config", format!("open key: {e}")))?;
        if let Some(why) = not_an_open_key(&m.ops, m.readable(), strict) {
            return Err(err("ln_config", why));
        }
        Ok(Self { rest: LndRest::new(base, macaroon, tls_cert)? })
    }

    /// From `B2_LN_REST`, [`ENV_MACAROON`], `B2_LN_TLS_CERT`; `None` where there is no open key.
    pub fn from_env(strict: bool) -> Result<Option<Self>> {
        let (Ok(base), Ok(mac)) = (std::env::var("B2_LN_REST"), std::env::var(ENV_MACAROON)) else { return Ok(None) };
        if base.trim().is_empty() || mac.trim().is_empty() || !Path::new(&mac).is_file() {
            return Ok(None);
        }
        let cert = std::env::var("B2_LN_TLS_CERT").ok().map(PathBuf::from);
        Self::new(&base, Path::new(&mac), cert.as_deref(), strict).map(Some)
    }
}

/// A node public key: 33 bytes in hex, compressed.
pub fn valid_pubkey(pk: &str) -> bool {
    pk.len() == 66 && pk.bytes().all(|c| c.is_ascii_hexdigit()) && (pk.starts_with("02") || pk.starts_with("03"))
}

/// A peer's address as LND dials it: `host:port`, no spaces, path or user part. An onion address is one.
pub fn valid_host(host: &str) -> bool {
    let Some((h, port)) = host.rsplit_once(':') else { return false };
    !h.is_empty() && host.len() <= 300 && port.parse::<u16>().is_ok_and(|p| p > 0)
        && h.bytes().all(|c| c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b'[' | b']' | b':'))
}

impl OpenBackend for LndOpen {
    fn new_address(&self) -> Result<String> {
        let v = self.rest.get("/v1/newaddress?type=WITNESS_PUBKEY_HASH")?;
        v.get("address").and_then(Value::as_str).filter(|a| !a.is_empty()).map(str::to_string).ok_or_else(|| err("ln_backend", "the node gave no address"))
    }

    fn connect(&self, pubkey: &str, host: &str) -> Result<()> {
        match self.rest.post("/v1/peers", &json!({"addr": {"pubkey": pubkey, "host": host}, "perm": false, "timeout": "20"}), 30) {
            Ok(_) => Ok(()),
            // the node's own words are carried apart from ours (`seller`): "already connected to peer: …" is no failure
            Err(e) if e.seller.as_deref().is_some_and(|m| m.contains("already connected")) => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn open(&self, pubkey: &str, txid: &str, vout: u32, sat_per_vbyte: u64) -> Result<String> {
        use base64::Engine;
        let b64 = base64::engine::general_purpose::STANDARD;
        let pk = hex::decode(pubkey).map_err(|_| err("ln_open", "the peer's key is not hex"))?;
        let v = self.rest.post("/v1/channels", &json!({"node_pubkey": b64.encode(pk), "private": true, "fund_max": true, "sat_per_vbyte": sat_per_vbyte.to_string(),
                                                       "outpoints": [{"txid_str": txid, "output_index": vout}]}), 60)?;
        if let Some(s) = v.get("funding_txid_str").and_then(Value::as_str).filter(|s| !s.is_empty()) {
            return Ok(s.to_string());
        }
        // the id as bytes: in the order of the transaction's hash, the reverse of how it is written
        let mut raw = v.get("funding_txid_bytes").and_then(Value::as_str).and_then(|s| b64.decode(s).ok()).filter(|b| b.len() == 32)
            .ok_or_else(|| err("ln_backend", "the node opened no channel it named"))?;
        raw.reverse();
        Ok(hex::encode(raw))
    }

    fn pending(&self) -> Result<Vec<Value>> {
        Ok(self.rest.get("/v1/channels/pending")?.get("pending_open_channels").and_then(Value::as_array).cloned().unwrap_or_default())
    }

    fn closing(&self) -> Result<Value> {
        Ok(closing_of(&self.rest.get("/v1/channels/pending")?))
    }

    fn returned(&self) -> Result<Vec<Value>> {
        let closed = self.rest.get("/v1/channels/closed")?;
        if closed.get("channels").and_then(Value::as_array).is_none_or(|c| c.is_empty()) {
            return Ok(vec![]);
        }
        Ok(returned_of(&closed, &self.rest.get("/v1/utxos?min_confs=1&max_confs=2147483647")?))
    }
}

/// What the funding step did, kept beside the signer's other records: the node's addresses it was given,
/// the deposits it forwarded to them, and the channels opened from those. No secret.
pub struct FundingLog {
    path: PathBuf,
    lock: Mutex<()>,
}

pub const LOG_FILE: &str = "funding.json";

impl FundingLog {
    pub fn open(path: &Path) -> Self {
        Self { path: path.into(), lock: Mutex::new(()) }
    }

    fn read(&self) -> Value {
        std::fs::read(&self.path).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok()).filter(Value::is_object)
            .unwrap_or_else(|| json!({"addresses": [], "forwards": []}))
    }

    fn write(&self, v: &Value) -> Result<()> {
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, format!("{v:#}\n")).and_then(|_| std::fs::rename(&tmp, &self.path)).map_err(|e| err("io", format!("funding record: {e}")))
    }

    fn push(&self, list: &str, entry: Value) -> Result<()> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut v = self.read();
        let mut a = v[list].as_array().cloned().unwrap_or_default();
        a.push(entry);
        if a.len() > KEPT {
            a.drain(..a.len() - KEPT);
        }
        v[list] = Value::from(a);
        self.write(&v)
    }

    pub fn add_address(&self, address: &str) -> Result<()> {
        self.push("addresses", Value::from(address))
    }

    /// Is `address` one the node gave this signer?
    pub fn is_node_address(&self, address: &str) -> bool {
        self.read()["addresses"].as_array().is_some_and(|a| a.iter().any(|x| x.as_str() == Some(address)))
    }

    /// The newest address the node gave that no forwarded deposit has paid yet: asked for once, shown until used.
    pub fn unused_address(&self) -> Option<String> {
        let v = self.read();
        let last = v["addresses"].as_array()?.last()?.as_str()?.to_string();
        let used = v["forwards"].as_array().is_some_and(|f| f.iter().any(|x| x["to"].as_str() == Some(last.as_str())));
        (!used).then_some(last)
    }

    pub fn add_forward(&self, txid: &str, to: &str, sats: i64, ts: i64) -> Result<()> {
        self.push("forwards", json!({"txid": txid, "to": to, "sats": sats, "ts": ts}))
    }

    pub fn forwards(&self) -> Vec<Value> {
        self.read()["forwards"].as_array().cloned().unwrap_or_default()
    }

    /// The forwarded deposit `txid`, if this signer made it.
    pub fn forward(&self, txid: &str) -> Option<Value> {
        self.forwards().into_iter().find(|f| f["txid"].as_str() == Some(txid))
    }

    /// The owner's standing order for the first deposit (`funding_order_set`), with how far it has got.
    pub fn order(&self) -> Option<Value> {
        Some(self.read()["order"].clone()).filter(Value::is_object)
    }

    /// Replace the order (`None`: there is none any more).
    pub fn set_order(&self, order: Option<Value>) -> Result<()> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut v = self.read();
        v["order"] = order.unwrap_or(Value::Null);
        self.write(&v)
    }

    /// Set fields of the order, where there is one.
    pub fn patch_order(&self, fields: Value) -> Result<()> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut v = self.read();
        let (Some(o), Some(f)) = (v["order"].as_object_mut(), fields.as_object()) else { return Ok(()) };
        for (k, x) in f {
            o.insert(k.clone(), x.clone());
        }
        self.write(&v)
    }

    /// Note the channel opened from the forwarded deposit `txid`.
    pub fn set_channel(&self, txid: &str, peer: &str, host: &str, funding_txid: &str) -> Result<()> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut v = self.read();
        if let Some(f) = v["forwards"].as_array_mut().and_then(|a| a.iter_mut().find(|f| f["txid"].as_str() == Some(txid))) {
            f["channel"] = json!({"peer": peer, "host": host, "funding_txid": funding_txid});
        }
        self.write(&v)
    }

    /// The channels this signer opened, each as `(funding txid, peer, host)`: from the forwarded deposits, and from
    /// the coins that came back from those ([`Self::reopens`]). A channel noted before hosts were kept takes the
    /// order's host, where the order names the same peer.
    pub fn channels(&self) -> Vec<(String, String, String)> {
        let v = self.read();
        let s = |x: &Value| x.as_str().unwrap_or("").to_string();
        let order_host = |peer: &str| Some(&v["order"]).filter(|o| o["peer"].as_str() == Some(peer)).map(|o| s(&o["host"])).unwrap_or_default();
        let list = |k: &str| v[k].as_array().cloned().unwrap_or_default();
        list("forwards").iter().map(|f| &f["channel"]).chain(list("reopens").iter()).filter(|c| c["funding_txid"].is_string()).map(|c| {
            let (peer, host) = (s(&c["peer"]), s(&c["host"]));
            let host = if host.is_empty() { order_host(&peer) } else { host };
            (s(&c["funding_txid"]), peer, host)
        }).collect()
    }

    /// The channels opened from coins that came back from a closed channel: `{from, sats, peer, host, funding_txid, ts}`.
    pub fn reopens(&self) -> Vec<Value> {
        self.read()["reopens"].as_array().cloned().unwrap_or_default()
    }

    pub fn add_reopen(&self, entry: Value) -> Result<()> {
        self.push("reopens", entry)
    }

    /// When the returned coins were last looked for, and what stood in the way last (`{last_look, last_error}`).
    pub fn reopen_note(&self) -> Value {
        self.read()["reopen"].clone()
    }

    pub fn set_reopen_note(&self, note: Value) -> Result<()> {
        let _g = self.lock.lock().unwrap_or_else(|p| p.into_inner());
        let mut v = self.read();
        v["reopen"] = note;
        self.write(&v)
    }
}

/// The addresses a peer is tried at, in order: `host` as one address, or up to [`MAX_HOSTS`] separated by commas (a
/// node's public address, then its onion one). `None` when any of them is not an address.
pub fn hosts(host: &str) -> Option<Vec<&str>> {
    let v: Vec<&str> = host.split(',').map(str::trim).collect();
    (!v.is_empty() && v.len() <= MAX_HOSTS && v.iter().all(|h| valid_host(h))).then_some(v)
}
pub const MAX_HOSTS: usize = 3;

/// The least a channel's funding transaction pays, sat/vB: at the relay floor of 1 an open can sit for hours
/// on a busy day while its owner looks at "Opening".
pub const OPEN_FEE_FLOOR: u64 = 2;
/// The most it pays by itself, whatever the node estimates.
pub const OPEN_FEE_CEILING: u64 = 100;

/// What a channel's funding transaction pays, sat/vB: the chain node's estimate for the next two blocks
/// (`estimatesmartfee 2`'s `feerate`, in coins per kvB) rounded up, held between the floor and the ceiling.
/// No estimate: the floor.
pub fn open_fee_rate(estimate: &Value) -> u64 {
    let per_kvb = estimate.get("feerate").and_then(Value::as_f64).filter(|f| f.is_finite() && *f > 0.0).unwrap_or(0.0);
    ((per_kvb * 100_000.0).ceil() as u64).clamp(OPEN_FEE_FLOOR, OPEN_FEE_CEILING)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Add money page is looked at many times before a deposit is moved: the node is asked for one
    /// address, and for a new one only after a deposit has gone to it.
    ///
    /// FAILS when every look asks the node: its wallet fills with addresses nothing was sent to.
    #[test]
    fn the_nodes_address_is_kept_until_a_deposit_has_gone_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let log = FundingLog::open(&dir.path().join(LOG_FILE));
        assert_eq!(log.unused_address(), None, "none asked for yet");
        log.add_address("addr1").unwrap();
        assert_eq!(log.unused_address().as_deref(), Some("addr1"));
        log.add_forward("aa", "addr1", 249_400, 1).unwrap();
        assert_eq!(log.unused_address(), None, "a deposit went there");
        log.add_address("addr2").unwrap();
        assert_eq!(log.unused_address().as_deref(), Some("addr2"));
    }

    #[test]
    fn an_open_key_has_what_opening_needs_and_on_mainnet_nothing_more() {
        let ops = |o: &[&str]| o.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(not_an_open_key(&ops(&OPEN_OPS), true, true), None);
        assert_eq!(not_an_open_key(&ops(&["address:write", "offchain:write", "onchain:write", "peers:write"]), true, true), None, "reading is optional");
        assert!(not_an_open_key(&ops(&crate::macaroon::NEEDED_OPS), true, false).unwrap().contains("lacks address:write, onchain:write, peers:write"));
        let more = ops(&["address:write", "offchain:write", "onchain:write", "peers:write", "macaroon:generate"]);
        assert!(not_an_open_key(&more, true, true).unwrap().contains("grants macaroon:generate"));
        assert_eq!(not_an_open_key(&more, true, false), None, "off mainnet a wider key is taken (a lab's admin key)");
        assert!(not_an_open_key(&ops(&OPEN_OPS), false, false).unwrap().contains("cannot be read"));
    }

    #[test]
    fn a_peer_is_a_key_and_a_host_with_a_port() {
        assert!(valid_pubkey(&format!("02{}", "ab".repeat(32))) && !valid_pubkey(&format!("04{}", "ab".repeat(32))) && !valid_pubkey("02ab"));
        for ok in ["203.0.113.7:9735", "node.example:9735", "abcdefghijklmnop234567abcdefghijklmnop234567abcdefghijkl.onion:9735", "[2001:db8::1]:9735"] {
            assert!(valid_host(ok), "{ok}");
        }
        for bad in ["node.example", "node.example:0", "node.example:99999", "user@node.example:9735", "node.example:9735/x", "a b:9735", ":9735"] {
            assert!(!valid_host(bad), "{bad}");
        }
    }

    #[test]
    fn a_peer_may_have_a_few_addresses_tried_in_order() {
        assert_eq!(hosts("203.0.113.7:9735"), Some(vec!["203.0.113.7:9735"]));
        assert_eq!(hosts("203.0.113.7:9735, abc.onion:9735"), Some(vec!["203.0.113.7:9735", "abc.onion:9735"]));
        assert_eq!(hosts("203.0.113.7:9735,nope"), None);
        assert_eq!(hosts(""), None);
        assert_eq!(hosts("a:1,b:1,c:1,d:1"), None, "no more than a few");
    }

    #[test]
    fn the_funding_record_keeps_addresses_forwards_and_their_channel() {
        let dir = tempfile::tempdir().unwrap();
        let log = FundingLog::open(&dir.path().join(LOG_FILE));
        assert!(!log.is_node_address("bcrt1qa") && log.forward("aa").is_none());
        log.add_address("bcrt1qa").unwrap();
        log.add_forward("aa", "bcrt1qa", 249_400, 100).unwrap();
        assert!(log.is_node_address("bcrt1qa") && !log.is_node_address("bcrt1qb"));
        log.set_channel("aa", &format!("02{}", "ab".repeat(32)), "h:1", "ff").unwrap();
        let f = FundingLog::open(&dir.path().join(LOG_FILE)).forward("aa").unwrap();
        assert_eq!((f["sats"].as_i64(), f["channel"]["funding_txid"].as_str()), (Some(249_400), Some("ff")), "{f}");
    }
}

#[cfg(test)]
mod fee_tests {
    #[test]
    fn closing_channels_are_counted_with_what_they_hold_and_the_longest_wait() {
        let p = serde_json::json!({"pending_open_channels": [{}],
            "waiting_close_channels": [{"limbo_balance": "1200"}],
            "pending_force_closing_channels": [{"limbo_balance": "250000", "blocks_til_maturity": 131}, {"limbo_balance": "10", "blocks_til_maturity": -3}]});
        assert_eq!(super::closing_of(&p), serde_json::json!({"count": 3, "sats": 251_210, "blocks": 131}));
        assert_eq!(super::closing_of(&serde_json::json!({})), serde_json::json!({"count": 0, "sats": 0, "blocks": 0}));
    }

    use super::*;

    #[test]
    fn a_coin_from_a_channels_close_or_its_sweep_is_one_that_came_back() {
        let (f, c, sw, other) = ("a1".repeat(32), "c2".repeat(32), "d3".repeat(32), "e4".repeat(32));
        let closed = json!({"channels": [
            {"channel_point": format!("{f}:0"), "closing_tx_hash": c, "remote_pubkey": "02AB", "resolutions": [{"sweep_txid": sw}, {"sweep_txid": ""}]}]});
        let utxos = json!({"utxos": [
            {"amount_sat": "240000", "confirmations": "3", "outpoint": {"txid_str": c, "output_index": 1}},
            {"amount_sat": 5000, "confirmations": 1, "outpoint": format!("{sw}:0")},
            {"amount_sat": "900000", "confirmations": "9", "outpoint": {"txid_str": other, "output_index": 0}}]});
        let back = returned_of(&closed, &utxos);
        assert_eq!(back, vec![json!({"channel_txid": f, "peer": "02ab", "txid": c, "vout": 1, "sats": 240_000, "confirmations": 3}),
                              json!({"channel_txid": f, "peer": "02ab", "txid": sw, "vout": 0, "sats": 5_000, "confirmations": 1})]);
        assert!(returned_of(&json!({}), &utxos).is_empty() && returned_of(&closed, &json!({})).is_empty());
    }

    #[test]
    fn an_open_pays_the_two_block_estimate_never_under_the_floor_or_over_the_ceiling() {
        assert_eq!(open_fee_rate(&json!({"feerate": 0.000021})), 3);
        assert_eq!(open_fee_rate(&json!({"feerate": 0.00001})), OPEN_FEE_FLOOR);
        assert_eq!(open_fee_rate(&json!({"feerate": 0.00012})), 12);
        assert_eq!(open_fee_rate(&json!({"feerate": 0.5})), OPEN_FEE_CEILING);
        assert_eq!(open_fee_rate(&json!({"errors": ["Insufficient data"]})), OPEN_FEE_FLOOR);
        assert_eq!(open_fee_rate(&Value::Null), OPEN_FEE_FLOOR);
    }
}
