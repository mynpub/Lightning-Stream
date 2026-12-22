//! Transactions behind a channel's funding that the signer's node no longer has, handed over with a proof of
//! their block and checked here, so that a pruned node can still prove a funding ([`crate::ln_funding`]).
//!
//! **Why.** A seller of room to be paid opens a channel to this box from its own coins, whose history may reach
//! back thousands of blocks. A pruned node has the funding's block (the channel is new) and none of those behind
//! it, so [`crate::ln_funding::check`] could not find what pins the funding to XBT and the wallet paid nothing
//! through the channel (the first live lease: a coin whose history reached a block 6,800 back).
//!
//! **What is taken on whose word.** Nothing on the sender's. A transaction is kept only when:
//! - it parses, and is not 64 bytes long without its witness (a 64-byte transaction can be passed off as an inner
//!   node of a block's merkle tree);
//! - the proof beside it (the node's `gettxoutproof` format) is accepted by **the signer's own node**
//!   (`verifytxoutproof`), which checks the merkle branch against a block header on its best chain, and the
//!   transaction's txid is among those the proof commits to. A pruned node keeps every header, so it can;
//! - the header the proof carries is, byte for byte, the header of our node's best-chain block at the height the
//!   sender names (the node's own header for that height is read and compared: nothing here hashes a header, whose
//!   form and hash are the chain's own).
//!
//! What the funding proof then reads of such a transaction is only what its txid commits to: its inputs'
//! outpoints and scriptSigs, its outputs, whether it is a coinbase, and the height of its block. Its witnesses,
//! which a txid does not commit to, come from the sender and prove nothing; the funding proof asks nothing of an
//! ancestor's witness (a pin is a scriptSig signature or a coinbase), and reads the funding's own inputs from
//! the node's block as before.
//!
//! **How it is used.** [`WithExtra`] is the signer's node with these transactions behind it: it answers
//! `getrawtransaction` from them only where the node itself gave nothing, in the node's own shape, with each
//! input's `prevout` where the coin's transaction is kept too. The funding proof is unchanged and reads through it.
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde_json::{json, Value};
use xbt_primitives::tx::Tx;

use crate::node::{self, Node};
use crate::{err, Result};

/// The file in the signer's run directory that keeps them.
pub const FILE: &str = "ln_funding_extra.json";
/// The most transactions kept, and the most taken in one call: a funding's proof looks up at most
/// [`crate::ln_funding::ANCESTRY_LOOKUPS`] of them.
pub const MAX_KEPT: usize = 1_024;
pub const MAX_CALL: usize = 300;
/// The largest transaction and proof taken, in bytes.
pub const MAX_RAW: usize = 400_000;
pub const MAX_PROOF: usize = 20_000;

/// One transaction of our node's best chain, as checked: its bytes, its block and that block's height.
#[derive(Debug, Clone, PartialEq)]
pub struct Item {
    pub raw: String,
    pub block: String,
    pub height: i64,
}

/// `raw` (hex) with its `proof` (hex, the node's `gettxoutproof`) and the `height` of its block, checked on `node`:
/// the txid and what is kept.
pub fn verify(node: &dyn Node, raw: &str, proof: &str, height: i64) -> Result<(String, Item)> {
    let bad = |m: &str| err("funding_proof", m.to_string());
    if raw.len() > MAX_RAW * 2 || proof.len() > MAX_PROOF * 2 {
        return Err(bad("a transaction or proof too large to be one"));
    }
    let tx = Tx::parse_hex(raw).map_err(|_| bad("not a transaction"))?;
    if tx.serialize_with(false).len() == 64 {
        return Err(bad("a 64-byte transaction proves nothing: it can be an inner node of the merkle tree"));
    }
    let txid = tx.txid();
    let proof = proof.to_ascii_lowercase();
    // our node's block at that height, and its header as the node serializes it: the proof must begin with it
    let block = u64::try_from(height).ok().and_then(|h| node::block_hash(node, h).ok()).ok_or_else(|| bad("our node has no block at that height"))?;
    let header = node.call("getblockheader", json!([block, false])).ok().and_then(|h| h.as_str().map(str::to_ascii_lowercase)).filter(|h| h.len() >= 160)
        .ok_or_else(|| bad("our node gave no header for that block"))?;
    if !proof.starts_with(&header) || proof.len() == header.len() {
        return Err(bad("the proof is not of our node's block at that height"));
    }
    let said = node.call("verifytxoutproof", json!([&proof])).map_err(|e| bad(&format!("our node does not accept the proof: {}", e.msg)))?;
    if !said.as_array().is_some_and(|a| a.iter().any(|t| t.as_str() == Some(txid.as_str()))) {
        return Err(bad("the proof is not of this transaction"));
    }
    Ok((txid, Item { raw: raw.to_ascii_lowercase(), block, height }))
}

/// The checked transactions, in memory and in [`FILE`].
pub struct Extra {
    path: PathBuf,
    items: Mutex<HashMap<String, Item>>,
}

impl Extra {
    pub fn open(path: &Path) -> Self {
        let items = std::fs::read_to_string(path).ok().and_then(|t| serde_json::from_str::<Value>(&t).ok())
            .and_then(|v| v.get("items").and_then(Value::as_object).cloned()).unwrap_or_default().into_iter()
            .filter_map(|(k, v)| Some((k, Item { raw: v.get("raw")?.as_str()?.to_string(), block: v.get("block")?.as_str()?.to_string(),
                                               height: v.get("height")?.as_i64()? }))).collect();
        Self { path: path.into(), items: Mutex::new(items) }
    }

    pub fn get(&self, txid: &str) -> Option<Item> {
        self.items.lock().unwrap_or_else(|p| p.into_inner()).get(txid).cloned()
    }

    pub fn len(&self) -> usize {
        self.items.lock().unwrap_or_else(|p| p.into_inner()).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Keep these (each already checked by [`verify`]); `Ok`: how many are new. Full: the call is refused whole.
    pub fn keep(&self, new: Vec<(String, Item)>) -> Result<usize> {
        let mut items = self.items.lock().unwrap_or_else(|p| p.into_inner());
        let fresh: Vec<_> = new.into_iter().filter(|(k, _)| !items.contains_key(k)).collect();
        if items.len() + fresh.len() > MAX_KEPT {
            return Err(err("funding_proof", format!("no room for more transactions behind fundings ({MAX_KEPT} are kept)")));
        }
        let n = fresh.len();
        if n == 0 {
            return Ok(0);
        }
        let mut next = items.clone();
        next.extend(fresh);
        let doc = json!({"items": next.iter().map(|(k, i)| (k.clone(), json!({"raw": i.raw, "block": i.block, "height": i.height})))
                                      .collect::<serde_json::Map<String, Value>>()});
        let tmp = self.path.with_extension("json.tmp");
        std::fs::write(&tmp, doc.to_string()).and_then(|_| std::fs::rename(&tmp, &self.path))
            .map_err(|e| err("funding_proof", format!("{}: {e}", self.path.display())))?;
        *items = next;
        Ok(n)
    }

    /// The node's verbose answer for `getrawtransaction` with these `params`, from a kept transaction: `txid`,
    /// `hex`, `blockhash`, and `vin` with each input's `prevout` where the coin's transaction is kept too. `None`:
    /// not kept, or asked of another block than its own.
    fn answer(&self, params: &Value) -> Option<Value> {
        let txid = params.get(0)?.as_str()?;
        let items = self.items.lock().unwrap_or_else(|p| p.into_inner());
        let item = items.get(txid)?;
        if params.get(2).and_then(Value::as_str).is_some_and(|bh| bh != item.block) {
            return None;
        }
        let tx = Tx::parse_hex(&item.raw).ok()?;
        let vin: Vec<Value> = tx.inputs.iter().map(|i| {
            let (prev, vout) = (i.prevout.txid_hex(), i.prevout.vout);
            let mut e = json!({"txid": prev, "vout": vout});
            if let Some((p, coin)) = items.get(&prev).and_then(|p| Some((p, Tx::parse_hex(&p.raw).ok()?))) {
                if let Some(o) = coin.outputs.get(vout as usize) {
                    let coinbase = coin.inputs.len() == 1 && coin.inputs[0].prevout.txid == [0u8; 32] && coin.inputs[0].prevout.vout == 0xFFFF_FFFF;
                    e["prevout"] = json!({"generated": coinbase, "height": p.height, "scriptPubKey": {"hex": hex::encode(&o.script_pubkey)}});
                }
            }
            e
        }).collect();
        Some(json!({"txid": txid, "hex": item.raw, "blockhash": item.block, "vin": vin, "source": "handed over with a block proof"}))
    }
}

/// The signer's node, with the checked transactions behind it for what the node no longer has.
pub struct WithExtra<'a> {
    pub node: &'a dyn Node,
    pub extra: &'a Extra,
}

impl Node for WithExtra<'_> {
    fn call(&self, method: &str, params: Value) -> Result<Value> {
        if method != "getrawtransaction" {
            return self.node.call(method, params);
        }
        match self.node.call(method, params.clone()) {
            Ok(v) if !v.is_null() => Ok(v),
            own => self.extra.answer(&params).map(Ok).unwrap_or(own),
        }
    }

    fn call_long(&self, method: &str, params: Value) -> Result<Value> {
        self.node.call_long(method, params)
    }

    fn wallet(&self) -> String {
        self.node.wallet()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ln_funding::{self, Funding};
    use xbt_primitives::tx::{OutPoint, TxIn, TxOut};

    /// A node with headers for every block and the blocks themselves only at `have`.
    struct Pruned {
        /// height -> (80-byte header, txs in block order)
        blocks: HashMap<i64, (Vec<u8>, Vec<Tx>)>,
        have: Vec<i64>,
    }

    impl Pruned {
        /// The chain's own block hash: here, a number of the height (nothing in the signer derives it from a header).
        fn hash(&self, h: i64) -> String {
            format!("{:064x}", 0xb10c_0000_0000u64 + h as u64)
        }

        fn height(&self, bh: &str) -> Option<i64> {
            self.blocks.keys().copied().find(|h| self.hash(*h) == bh)
        }

        /// A proof as this node takes it: the header, then the block's txids.
        fn proof(&self, h: i64) -> String {
            hex::encode(&self.blocks[&h].0) + &self.blocks[&h].1.iter().map(|t| t.txid()).collect::<String>()
        }

        fn find(&self, txid: &str) -> Option<(i64, &Tx)> {
            self.blocks.iter().find_map(|(h, (_, txs))| txs.iter().find(|t| t.txid() == txid).map(|t| (*h, t)))
        }
    }

    impl Node for Pruned {
        fn call(&self, method: &str, p: Value) -> Result<Value> {
            let gone = || Err(err(node::REFUSED, r#"{"code":-1,"message":"Block not available"}"#.to_string()));
            match method {
                "getblockhash" => p[0].as_i64().filter(|h| self.blocks.contains_key(h)).map(|h| json!(self.hash(h))).ok_or_else(|| err(node::REFUSED, "no block".to_string())),
                "getblockheader" => self.height(p[0].as_str().unwrap_or(""))
                    .map(|h| if p.get(1) == Some(&json!(false)) { json!(hex::encode(&self.blocks[&h].0)) } else { json!({"height": h}) })
                    .ok_or_else(|| err(node::REFUSED, "no header".to_string())),
                "verifytxoutproof" => {
                    let raw = hex::decode(p[0].as_str().unwrap_or("")).unwrap_or_default();
                    let h = self.blocks.iter().find(|(_, (hd, _))| raw.starts_with(hd)).map(|(h, _)| *h).ok_or_else(|| err(node::REFUSED, "Block not found in chain".to_string()))?;
                    let ids: Vec<String> = self.blocks[&h].1.iter().map(|t| t.txid()).collect();
                    if hex::encode(&raw[80..]) != ids.concat() {
                        return Err(err(node::REFUSED, "bad proof".to_string()));
                    }
                    Ok(json!(ids))
                }
                "getblock" => {
                    let Some(h) = self.height(p[0].as_str().unwrap_or("")).filter(|h| self.have.contains(h)) else { return gone() };
                    Ok(json!({"height": h, "tx": self.blocks[&h].1.iter().map(|t| t.txid()).collect::<Vec<_>>()}))
                }
                "getrawtransaction" => {
                    let Some((h, tx)) = self.find(p[0].as_str().unwrap_or("")).filter(|(h, _)| self.have.contains(h)) else { return gone() };
                    if p.get(2).and_then(Value::as_str).is_some_and(|bh| bh != self.hash(h)) {
                        return gone();
                    }
                    // the undo data of a block the node has: each input's coin, whatever became of the coin's own block
                    let vin: Vec<Value> = tx.inputs.iter().map(|i| {
                        let mut e = json!({"txid": i.prevout.txid_hex(), "vout": i.prevout.vout});
                        if let Some((ph, prev)) = self.find(&i.prevout.txid_hex()) {
                            e["prevout"] = json!({"generated": prev.inputs[0].prevout.vout == 0xFFFF_FFFF, "height": ph,
                                                  "scriptPubKey": {"hex": hex::encode(&prev.outputs[i.prevout.vout as usize].script_pubkey)}});
                        }
                        e
                    }).collect();
                    Ok(json!({"txid": tx.txid(), "hex": tx.to_hex(), "blockhash": self.hash(h), "vin": vin}))
                }
                _ => Err(err("rpc_error", format!("not asked for: {method}"))),
            }
        }
    }

    fn der21() -> Vec<u8> {
        let mut d = vec![0x30, 0x44, 0x02, 0x20];
        d.extend([0x11; 32]);
        d.extend([0x02, 0x20]);
        d.extend([0x22; 32]);
        d.push(0x21);
        d
    }

    const SPLIT: i64 = 961_640;

    /// A coinbase at 970,000, spent at 979,000 by `mid`, spent at 986,000 by a channel's funding (segwit inputs,
    /// signed 0x21); the node has only the last block. `(node, channel point, scid)`.
    fn chain() -> (Pruned, String, u64) {
        let p2wpkh = [vec![0u8, 0x14], vec![0x42; 20]].concat();
        let wit = vec![der21(), vec![0x02; 33]];
        let coinbase = Tx::new(2, vec![TxIn::new(OutPoint::new([0u8; 32], 0xFFFF_FFFF), 7)], vec![TxOut::new(600_000, p2wpkh.clone())], 0);
        let mut mid = Tx::new(2, vec![TxIn::new(OutPoint::new(coinbase.txid_bytes(), 0), 1)], vec![TxOut::new(590_000, p2wpkh.clone())], 0);
        mid.inputs[0].witness = wit.clone();
        let mut funding = Tx::new(2, vec![TxIn::new(OutPoint::new(mid.txid_bytes(), 0), 2)],
                                  vec![TxOut::new(500_000, [vec![0u8, 0x20], vec![0x51; 32]].concat())], 0);
        funding.inputs[0].witness = wit;
        let other = Tx::new(2, vec![TxIn::new(OutPoint::new([9u8; 32], 0), 3)], vec![TxOut::new(1, p2wpkh)], 0);
        let cp = format!("{}:0", funding.txid());
        let blocks = HashMap::from([(970_000, (vec![1u8; 80], vec![coinbase])), (979_000, (vec![2u8; 80], vec![other.clone(), mid])),
                                    (986_000, (vec![3u8; 80], vec![other, funding]))]);
        (Pruned { blocks, have: vec![986_000] }, cp, (986_000u64 << 40) | (1 << 16))
    }

    #[test]
    fn a_pruned_node_proves_a_funding_once_the_transactions_behind_it_are_handed_over_and_checked() {
        let (node, cp, scid) = chain();
        let dir = tempfile::tempdir().unwrap();
        let extra = Extra::open(&dir.path().join(FILE));
        // by itself: the block behind the funding is gone, and nothing is concluded
        let alone = ln_funding::check(&WithExtra { node: &node, extra: &extra }, &cp, scid, 500_000, SPLIT);
        assert!(matches!(&alone, Funding::Unknown(why) if why.contains("could not return")), "{alone:?}");
        // the two transactions behind it, each with the proof of its block
        let raw = |h: i64, i: usize| node.blocks[&h].1[i].to_hex();
        let mid = verify(&node, &raw(979_000, 1), &node.proof(979_000), 979_000).unwrap();
        let coinbase = verify(&node, &raw(970_000, 0), &node.proof(970_000), 970_000).unwrap();
        assert_eq!((mid.1.height, coinbase.1.height), (979_000, 970_000));
        // the middle one alone: its coin's transaction is still missing
        assert_eq!(extra.keep(vec![mid.clone()]).unwrap(), 1);
        let half = ln_funding::check(&WithExtra { node: &node, extra: &extra }, &cp, scid, 500_000, SPLIT);
        assert!(matches!(half, Funding::Unknown(_)), "{half:?}");
        assert_eq!(extra.keep(vec![mid, coinbase]).unwrap(), 1, "one was kept already");
        let f = ln_funding::check(&WithExtra { node: &node, extra: &extra }, &cp, scid, 500_000, SPLIT);
        let Funding::Proven(ev) = f else { panic!("{f:?}") };
        assert_eq!(ev["xbt_only"]["pinned_by"], "a coinbase at or above the split", "{ev}");
        assert_eq!(ev["xbt_only"]["height"], 970_000);
        // kept over a restart
        let again = Extra::open(&dir.path().join(FILE));
        assert_eq!(again.len(), 2);
        assert!(matches!(ln_funding::check(&WithExtra { node: &node, extra: &again }, &cp, scid, 500_000, SPLIT), Funding::Proven(_)));
    }

    #[test]
    fn only_what_the_node_itself_accepts_is_kept() {
        let (node, _, _) = chain();
        let mid = node.blocks[&979_000].1[1].to_hex();
        // a proof of another block, a proof the node refuses, a transaction that is not in the proof's block
        assert!(verify(&node, &mid, &node.proof(970_000), 970_000).unwrap_err().msg.contains("not of this transaction"));
        // a proof of another block than the one at the height named, a height our node has no block at, a proof that is only a header
        assert!(verify(&node, &mid, &node.proof(979_000), 970_000).unwrap_err().msg.contains("not of our node's block at that height"));
        assert!(verify(&node, &mid, &node.proof(979_000), 555).unwrap_err().msg.contains("no block at that height"));
        assert!(verify(&node, &mid, &hex::encode([2u8; 80]), 979_000).unwrap_err().msg.contains("not of our node's block"));
        // a proof the node refuses (the header is right, the rest is not)
        assert!(verify(&node, &mid, &(hex::encode([2u8; 80]) + "0707"), 979_000).unwrap_err().msg.contains("does not accept"));
        assert!(verify(&node, "00", &node.proof(979_000), 979_000).unwrap_err().msg.contains("not a transaction"));
        let stranger = Tx::new(2, vec![TxIn::new(OutPoint::new([5u8; 32], 1), 0)], vec![TxOut::new(5, vec![0x51])], 0);
        assert!(verify(&node, &stranger.to_hex(), &node.proof(979_000), 979_000).is_err());
        // a transaction of 64 bytes is refused whatever its proof says
        let tiny = Tx::new(2, vec![TxIn::new(OutPoint::new([5u8; 32], 1), 0)], vec![TxOut::new(5, vec![0x51; 4])], 0);
        assert_eq!(tiny.serialize_with(false).len(), 64);
        assert!(verify(&node, &tiny.to_hex(), &node.proof(979_000), 979_000).unwrap_err().msg.contains("64-byte"));
        // the node's own answer comes first: a kept transaction answers only where the node gave nothing
        let dir = tempfile::tempdir().unwrap();
        let extra = Extra::open(&dir.path().join(FILE));
        let funding = &node.blocks[&986_000].1[1];
        let with = WithExtra { node: &node, extra: &extra };
        assert!(with.call("getrawtransaction", json!([funding.txid(), 2, node.hash(986_000)])).unwrap().get("source").is_none());
        extra.keep(vec![verify(&node, &mid, &node.proof(979_000), 979_000).unwrap()]).unwrap();
        let mid_id = node.blocks[&979_000].1[1].txid();
        let a = with.call("getrawtransaction", json!([mid_id, 2, node.hash(979_000)])).unwrap();
        assert_eq!(a["source"], "handed over with a block proof");
        assert!(a["vin"][0].get("prevout").is_none(), "its coin's transaction is not kept: {a}");
        assert!(with.call("getrawtransaction", json!([mid_id, 2, node.hash(970_000)])).is_err(), "asked of another block");
    }
}
