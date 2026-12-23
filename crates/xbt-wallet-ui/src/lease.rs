//! Room to be paid: a box that sells needs a channel with coins on the far side, and a new box has
//! none. The lease shop (`XBT_UI_LEASE_SHOP`, scripts/lease) is a node with coins that opens one
//! back to this box's node for a fee. The fee is a hold invoice: the seller takes it only once the
//! channel's funding transaction is out, and cancels it otherwise, so a lease that does not open
//! costs nothing.
//!
//! The shop's pages are free and are asked through the signer (`xbt402_pay` with a limit of 0), as
//! any shop is reached; the fee is one `ln_pay` capped at the quoted fee, under the owner's rules.
use std::collections::HashMap;

use serde_json::{json, Value};

use crate::app::{ok_of, reason_of, App, Ctx};
use crate::html::esc;
use crate::server::Resp;

/// The lease in hand, in the app's data directory.
pub const FILE: &str = "lease.json";
/// No fee above this is ever shown as an offer: a seller's mistake, or not a lease shop.
const MAX_FEE_SATS: i64 = 100_000;
/// The most transactions of a funding's proof asked of a seller (the wallet looks up at most 256).
const PROOF_MOST: usize = 250;
/// The most pieces one of them comes in (8,000 hex characters each: the wallet takes transactions up to 400,000 bytes).
const PROOF_PARTS_MOST: u64 = 100;
/// How long before a proof that could not be fetched or kept is asked for again.
const PROOF_RETRY_S: i64 = 1_800;
/// A paid lease is shown as opening for this long at most; one whose funding proof is still to be fetched is kept
/// (and asked for) up to [`PROOF_WAIT_S`].
const SHOWN_PAID_S: i64 = 2 * 86_400;
const PROOF_WAIT_S: i64 = 14 * 86_400;

/// A count of sats with its thousands apart: `5,000`.
fn sats(n: i64) -> String {
    let d = n.max(0).to_string();
    let mut out = String::new();
    for (i, c) in d.chars().enumerate() {
        if i > 0 && (d.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

/// The most the wallet may spend on a lease whose fee is `fee` sats: the fee and room for the routing fee the wallet
/// allows itself (2%, at least 100 sats; its own limit is 0.5% and 10 sats unless the owner changed it). The wallet
/// counts the invoice and its routing-fee limit against this, so the fee alone as the ceiling refuses every lease
/// (the first live one: 5,000 + 35 against 5,000).
pub(crate) fn pay_ceiling(fee: i64) -> i64 {
    fee.saturating_add((fee / 50).max(100))
}

/// About how much the node can be paid now: what the far side holds in its active channels, less the 1% each side
/// keeps back. Every active channel counts, also one the wallet does not pay through (`usable` is the wallet's rule
/// for what leaves; a seller's channel to this box, as a lease opens, is for what comes in: the first live lease
/// went active and the card still said 2,408 sats).
pub fn inbound_sats(ln: &Value) -> i64 {
    ln.get("channels").and_then(Value::as_array).into_iter().flatten().filter(|c| c["active"] == true)
        .map(|c| (c["remote_sats"].as_i64().unwrap_or(0) - c["capacity_sats"].as_i64().unwrap_or(0) / 100).max(0)).sum()
}

/// A seller's quote, checked: what is kept of it.
pub fn quote_of(v: &Value, now: i64) -> Result<Value, String> {
    let invoice = v["invoice"].as_str().unwrap_or("").trim();
    let hash = v["payment_hash"].as_str().unwrap_or("").to_ascii_lowercase();
    let (fee, size, expires) = (v["fee_sats"].as_i64().unwrap_or(0), v["size_sats"].as_i64().unwrap_or(0), v["expires"].as_i64().unwrap_or(0));
    if !invoice.to_ascii_lowercase().starts_with("ln") || invoice.len() > 4096 || !invoice.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("The seller's answer has no payment request in it.".into());
    }
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("The seller's answer does not name its payment.".into());
    }
    if !(1..=MAX_FEE_SATS).contains(&fee) || size <= fee {
        return Err("The seller's price makes no sense, so nothing was asked of you.".into());
    }
    if expires <= now {
        return Err("The seller's offer has already run out: ask again.".into());
    }
    Ok(json!({"invoice": invoice, "payment_hash": hash, "fee_sats": fee, "size_sats": size, "expires": expires, "state": "quoted"}))
}

/// The card on the Sell page, for the lease `kept` (none: nothing asked yet).
/// `pay_form`: the form the owner approves the fee with, for a lease that is `quoted`.
pub fn card_html(csrf: &str, inbound: Option<i64>, kept: Option<&Value>, pay_form: &str) -> String {
    let form = |action: &str, button: &str, class: &str| format!("<form method=\"post\" action=\"./lease\" class=\"inline\">{csrf}\
        <input type=\"hidden\" name=\"action\" value=\"{action}\"><button{class}>{}</button></form>", esc(button));
    let mut b = String::from("<section class=\"card\" id=\"lease\"><h2>Room to be paid</h2>");
    match inbound {
        Some(n) => b.push_str(&format!("<p>Buyers pay you over Lightning, into your connection. Right now you can be paid about <strong>{} sats</strong> \
            before it is full.</p>", sats(n))),
        None => b.push_str("<p>Buyers pay you over Lightning, into your connection. It has room for what you spent from it, and no more.</p>"),
    }
    let n = |k: &str| kept.and_then(|l| l[k].as_i64()).unwrap_or(0);
    match kept.and_then(|l| l["state"].as_str()) {
        Some("quoted") => b.push_str(&format!("<p><strong>{} sats of room for a fee of {} sats.</strong> The seller opens a connection of that size to your box. \
            You pay only if it opens: if it does not, the fee comes back by itself. Your approval is for this one payment, of at most {} sats \
            with the network's own fee.</p>{pay_form}<p class=\"actions\">{}</p>",
            sats(n("size_sats")), sats(n("fee_sats")), sats(pay_ceiling(n("fee_sats"))), form("forget", "Not now", " class=\"secondary\""))),
        Some("approve") => b.push_str(&format!("<p>The fee of {} sats is waiting for your approval. <a href=\"./approvals\">Approve it</a>, then carry on here.</p>\
            <p class=\"actions\">{} {}</p>", sats(n("fee_sats")), form("pay", "I approved it: carry on", ""), form("forget", "Not now", " class=\"secondary\""))),
        Some("paying") => b.push_str(&format!("<p>The fee of {} sats is on its way. The seller takes it only once your room is opening.</p><p class=\"actions\">{}</p>",
            sats(n("fee_sats")), form("check", "Check now", ""))),
        Some("paid") if inbound.unwrap_or(0) >= n("size_sats") / 10 * 9 => b.push_str(&format!("<p class=\"ok\" id=\"lease-ready\">Your room for {} sats is ready: buyers can pay you now.</p>", sats(n("size_sats")))),
        Some("paid") => b.push_str(&format!("<p class=\"ok\">Paid {} sats. Room for {} sats is opening: it is ready in about an hour, with nothing more to do.</p>",
            sats(n("fee_sats")), sats(n("size_sats")))),
        _ => b.push_str(&format!("<p>To be paid more, buy room: a node with coins opens a connection to your box for a small fee.</p><p class=\"actions\">{}</p>",
            form("quote", "See the price", ""))),
    }
    b.push_str("</section>");
    b
}

impl App {
    fn lease_kept(&self) -> Option<Value> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(self.cfg.data_dir.join(FILE)).ok()?).ok()?;
        let now = crate::now();
        let gone = match v["state"].as_str()? {
            // an offer not taken ends with its payment request
            "quoted" | "approve" => v["expires"].as_i64().unwrap_or(0) <= now,
            "paid" => v["paid_ts"].as_i64().unwrap_or(0) + if v["proof"] == "kept" || v["proof"] == "none" { SHOWN_PAID_S } else { PROOF_WAIT_S } <= now,
            "paying" => false,
            _ => true,
        };
        (!gone).then_some(v)
    }

    fn lease_keep(&self, v: Option<&Value>) -> Result<(), String> {
        let path = self.cfg.data_dir.join(FILE);
        match v {
            None => match std::fs::remove_file(&path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(format!("{}: {e}", path.display())),
                _ => Ok(()),
            },
            Some(v) => {
                let tmp = path.with_extension("json.tmp");
                std::fs::write(&tmp, v.to_string()).and_then(|_| std::fs::rename(&tmp, &path)).map_err(|e| format!("{}: {e}", path.display()))
            }
        }
    }

    /// The lease shop's address, from its key or as given.
    fn lease_origin(&self) -> Option<String> {
        let s = self.cfg.lease_shop.as_deref()?;
        Some(xbt402::shop::parse(s).unwrap_or_else(|| s.to_string()))
    }

    /// One free page of the lease shop, asked through the signer: its JSON, or the seller's reason in words.
    pub(crate) fn lease_ask(&self, method: &str, path: &str, body: Option<Value>) -> Result<Value, String> {
        let origin = self.lease_origin().ok_or("No seller of room is set on this box.")?;
        let mut p = json!({"url": format!("{origin}{path}"), "method": method, "max_sats": 0});
        if let Some(b) = body {
            p["body"] = b.to_string().into();
            p["headers"] = json!([["content-type", "application/json"]]);
        }
        // a shop without a web address is reached by the links its key signed: kept when the shop is added
        if xbt402::shop::is_shop(&origin) {
            let mut shops = crate::shops::load(&self.cfg.shops_path())?;
            if !shops.contains_key(&origin) {
                let pk = xbt402::shop::key_of(&origin).ok_or("The seller of room set on this box is not a shop key.")?;
                let found = self.nostr.find_shop(&pk).map_err(|e| format!("The seller of room could not be found just now: {e}"))?;
                self.add_shop(found)?;
                shops = crate::shops::load(&self.cfg.shops_path())?;
            }
            let shop = shops.get(&origin).ok_or("The seller of room could not be added to your shops.")?;
            p["receipt_key"] = shop.receipt_key.clone().into();
            p["transport"] = shop.transport.clone().unwrap_or(Value::Null);
        }
        let r = self.call("xbt402_pay", p)?;
        if !ok_of(&r) {
            return Err(format!("The seller of room could not be reached: {}", reason_of(&r)));
        }
        let said: Value = serde_json::from_str(r["untrusted_provider_response"]["body"].as_str().unwrap_or("")).unwrap_or(Value::Null);
        if r["status"].as_i64() != Some(200) {
            // the seller's own words, cut short: shown as text, never as a page
            let why: String = said["reason"].as_str().unwrap_or("it gave no reason").chars().filter(|c| !c.is_control()).take(240).collect();
            return Err(format!("The seller said no: {why}"));
        }
        said.is_object().then_some(said).ok_or_else(|| "The seller's answer could not be read.".to_string())
    }

    /// The Sell page's card, when a seller of room is set.
    pub(crate) fn lease_card(&self, ctx: &Ctx) -> String {
        if self.cfg.lease_shop.is_none() {
            return String::new();
        }
        let ln = self.call("ln_status", json!({})).unwrap_or(Value::Null);
        let inbound = ln.get("channels").and_then(Value::as_array).filter(|c| !c.is_empty()).map(|_| inbound_sats(&ln));
        let kept = self.lease_kept();
        // the owner's approval of the fee: for this invoice and its most, good until the seller's offer runs out
        let pay_form = kept.as_ref().filter(|l| l["state"] == "quoted").map(|l| {
            let (hash, max, exp) = (l["payment_hash"].as_str().unwrap_or("").to_string(), pay_ceiling(l["fee_sats"].as_i64().unwrap_or(0)), l["expires"].as_i64().unwrap_or(0));
            self.signed_form(ctx, "./lease", "lease", &self.human_pub(),
                &[("action", "pay".to_string()), ("payment_hash", hash.clone()), ("max_sats", max.to_string()), ("expiry", exp.to_string())], "",
                &format!("Pay {} sats and open it", sats(l["fee_sats"].as_i64().unwrap_or(0))), crate::app::Ext::Bytes(crate::msg::lease(&hash, max, exp)))
        }).unwrap_or_default();
        card_html(&App::csrf_input(ctx), inbound, kept.as_ref(), &pay_form)
    }

    /// `POST /lease`: ask the price, pay the fee, look at a payment on its way, or drop the offer.
    pub(crate) fn lease_post(&self, ctx: &Ctx, f: &HashMap<String, String>) -> Resp {
        let back = Resp::redirect("./sell#lease");
        let kept = self.lease_kept();
        let said: Result<(bool, String), String> = match (f.get("action").map(String::as_str).unwrap_or(""), kept) {
            ("quote", _) => (|| {
                let ln = self.call("ln_status", json!({}))?;
                let node = ln["node"]["identity_pubkey"].as_str().filter(|k| k.len() == 66)
                    .ok_or("Your Lightning node is not answering just now, so the seller cannot be told where to open the connection.")?;
                let q = quote_of(&self.lease_ask("POST", "/lease/quote", Some(json!({"node": node})))?, crate::now())?;
                self.lease_keep(Some(&q))?;
                Ok((true, format!("The price is {} sats for {} sats of room. Nothing is paid until you say so.", sats(q["fee_sats"].as_i64().unwrap_or(0)),
                                  sats(q["size_sats"].as_i64().unwrap_or(0)))))
            })(),
            ("forget", Some(l)) if l["state"] != "paying" && l["state"] != "paid" => self.lease_keep(None).map(|_| (true, "Dropped. Nothing was paid.".into())),
            ("pay", Some(mut l)) if l["state"] == "quoted" || l["state"] == "approve" => {
                let r = self.call("ln_pay", json!({"invoice": l["invoice"], "max_sats": pay_ceiling(l["fee_sats"].as_i64().unwrap_or(0)), "description": "Room to be paid",
                    "lease": {"expiry": l["expires"], "signature": f.get("signature").cloned().unwrap_or_default()}}));
                match r {
                    Ok(r) if r["verdict"] == "needs_human" => {
                        l["state"] = "approve".into();
                        self.lease_keep(Some(&l)).map(|_| (true, "The fee needs your approval first: approve it on the Approvals page, then carry on here.".into()))
                    }
                    Ok(r) if ok_of(&r) => self.lease_paid(l),
                    Ok(r) => {
                        // refused or failed: the seller cancels a payment it will not open a channel for, and says why
                        let hash = l["payment_hash"].as_str().unwrap_or("").to_string();
                        match self.lease_ask("GET", &format!("/lease/status?hash={hash}"), None) {
                            Ok(s) if s["state"] == "cancelled" => {
                                let why: String = s["reason"].as_str().unwrap_or("it gave no reason").chars().filter(|c| !c.is_control()).take(240).collect();
                                self.lease_keep(None).and(Err(format!("Nothing was paid. The seller did not open the connection: {why}")))
                            }
                            // an approval is good once: the quote goes with it, and the next one is approved afresh
                            _ => self.lease_keep(None).and(Err(format!("Nothing was paid: {}. See the price again to try once more.", reason_of(&r)))),
                        }
                    }
                    // no answer in time: the payment may still be held by the seller while it opens the channel
                    Err(_) => {
                        l["state"] = "paying".into();
                        self.lease_keep(Some(&l)).map(|_| (true, "The fee is on its way. Press Check now in a minute.".into()))
                    }
                }
            }
            ("check", Some(l)) if l["state"] == "paying" => match self.call("ln_lookup", json!({"payment_hash": l["payment_hash"]})) {
                Ok(r) if r["state"] == "settled" => self.lease_paid(l),
                Ok(r) if r["state"] == "failed" || r["found"] == false => self.lease_keep(None).map(|_| (false, "Nothing was paid: the seller did not open the connection. You can ask again.".into())),
                Ok(_) => Ok((true, "Still on its way. The seller takes the fee only once your room is opening.".into())),
                Err(e) => Err(e),
            },
            _ => Ok((false, "That offer is no longer there: ask for the price again.".into())),
        };
        match said {
            Ok((ok, m)) => self.flash(ctx, ok, m),
            Err(e) => self.flash(ctx, false, e),
        }
        back
    }

    /// A paid lease's funding proof, fetched from the seller and handed to the wallet, once: the transactions behind
    /// the new connection's funding, which a box that prunes old blocks cannot read from its own node. The wallet
    /// checks each on that node before it keeps it, so nothing here rests on the seller's word. Without them the
    /// wallet can be paid through leased room and cannot pay through it (the first live lease). Called now and then
    /// while the app runs; a seller that cannot be reached is asked again next time.
    pub fn lease_proof_step(&self) {
        // "kept" or "none": dealt with. Anything else (nothing yet, or an older app's word) is asked for, at most every half hour
        let Some(l) = self.lease_kept().filter(|l| l["state"] == "paid" && l["proof"] != "kept" && l["proof"] != "none"
            && l["proof_tried"].as_i64().unwrap_or(0) + PROOF_RETRY_S <= crate::now()) else { return };
        let Some(hash) = l["payment_hash"].as_str().map(str::to_string) else { return };
        let (mut items, mut i, mut count) = (vec![], 0usize, 1usize);
        while i < count.min(PROOF_MOST) {
            // a large transaction comes in pieces of its hex; its proof with the first
            let (mut raw, mut proof, mut height, mut part, mut parts) = (String::new(), Value::Null, Value::Null, 0u64, 1u64);
            while part < parts.min(PROOF_PARTS_MOST) {
                match self.lease_ask("GET", &format!("/lease/proof?hash={hash}&i={i}&part={part}"), None) {
                    Ok(v) => {
                        count = v["count"].as_u64().unwrap_or(0) as usize;
                        parts = v["parts"].as_u64().unwrap_or(1);
                        raw.push_str(v["raw"].as_str().unwrap_or(""));
                        if part == 0 {
                            (proof, height) = (v["proof"].clone(), v["height"].clone());
                        }
                    }
                    // a seller that hands none over is not asked again
                    Err(e) if e.contains("hands over no funding proofs") => return self.lease_proof_mark(&hash, "none"),
                    Err(e) => return self.lease_proof_later(&hash, &format!("the seller could not be asked for item {i}: {e}")),
                }
                part += 1;
            }
            if !raw.is_empty() && proof.is_string() {
                items.push(json!({"raw": raw, "proof": proof, "height": height}));
            }
            i += 1;
        }
        if items.is_empty() {
            return if count == 0 { self.lease_proof_mark(&hash, "none") } else { self.lease_proof_later(&hash, "the seller's answers held no transaction") };
        }
        let asked = items.len();
        match self.call("ln_funding_proof", json!({"items": items})) {
            // every one checked on this box's node and kept
            Ok(r) if ok_of(&r) && r["checked"].as_u64() == Some(asked as u64) => {
                eprintln!("xbt-wallet-ui: room to be paid: {asked} transactions behind the new connection's funding were checked on your node and kept");
                self.lease_proof_mark(&hash, "kept")
            }
            Ok(r) => self.lease_proof_later(&hash, &format!("the wallet kept {} of {asked}: {}", r["checked"], r.get("refused").or(r.get("reason")).unwrap_or(&Value::Null))),
            Err(e) => self.lease_proof_later(&hash, &e),
        }
    }

    /// The proof could not be fetched or was not all kept: said in the log, and tried again in half an hour.
    fn lease_proof_later(&self, hash: &str, why: &str) {
        eprintln!("xbt-wallet-ui: room to be paid: the proof of the new connection's funding is not in yet ({}); trying again in half an hour",
                  why.chars().filter(|c| !c.is_control()).take(400).collect::<String>());
        if let Some(mut l) = self.lease_kept().filter(|l| l["state"] == "paid" && l["payment_hash"] == hash) {
            l["proof_tried"] = crate::now().into();
            let _ = self.lease_keep(Some(&l));
        }
    }

    /// Write down that the proof of the lease paid with `hash` is dealt with (the record as it is now: the owner may
    /// have acted meanwhile).
    fn lease_proof_mark(&self, hash: &str, how: &str) {
        if let Some(mut l) = self.lease_kept().filter(|l| l["state"] == "paid" && l["payment_hash"] == hash) {
            l["proof"] = how.into();
            let _ = self.lease_keep(Some(&l));
        }
    }

    fn lease_paid(&self, mut l: Value) -> Result<(bool, String), String> {
        l["state"] = "paid".into();
        l["paid_ts"] = crate::now().into();
        l["invoice"] = Value::Null;
        self.lease_keep(Some(&l))?;
        Ok((true, format!("Paid {} sats. Your room for {} sats is opening: ready in about an hour.", sats(l["fee_sats"].as_i64().unwrap_or(0)),
                          sats(l["size_sats"].as_i64().unwrap_or(0)))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wallets_ceiling_for_a_lease_leaves_room_for_the_routing_fee() {
        assert_eq!(super::pay_ceiling(5_000), 5_100);
        assert_eq!(super::pay_ceiling(50_000), 51_000);
    }

    #[test]
    fn what_can_be_received_is_the_far_side_of_the_active_channels_less_the_reserve() {
        let ln = json!({"channels": [{"usable": true, "active": true, "capacity_sats": 500_000, "remote_sats": 499_000},
                                     {"usable": false, "active": true, "capacity_sats": 500_000, "remote_sats": 400_000},
                                     {"usable": true, "active": false, "capacity_sats": 500_000, "remote_sats": 400_000},
                                     {"usable": true, "active": true, "capacity_sats": 250_000, "remote_sats": 1_000}]});
        assert_eq!(inbound_sats(&ln), 494_000 + 395_000);
        assert_eq!(inbound_sats(&json!({})), 0);
    }

    #[test]
    fn a_quote_is_kept_only_when_it_names_a_payment_a_sane_price_and_a_time_still_ahead() {
        let good = json!({"invoice": "lnbc50u1pexample", "payment_hash": "ab".repeat(32), "fee_sats": 5_000, "size_sats": 500_000, "expires": 2_000});
        let q = quote_of(&good, 1_000).unwrap();
        assert_eq!((q["state"].as_str(), q["fee_sats"].as_i64(), q["size_sats"].as_i64()), (Some("quoted"), Some(5_000), Some(500_000)));
        let with = |k: &str, v: Value| { let mut g = good.clone(); g[k] = v; g };
        for bad in [with("invoice", "<script>".into()), with("invoice", "".into()), with("payment_hash", "ab".into()), with("fee_sats", 0.into()),
                    with("fee_sats", 2_000_000.into()), with("size_sats", 4_000.into()), with("expires", 900.into())] {
            assert!(quote_of(&bad, 1_000).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_card_says_the_price_before_it_asks_for_it_and_never_offers_to_pay_twice() {
        let none = card_html("", Some(12_000), None, "");
        assert!(none.contains("about <strong>12,000 sats</strong>") && none.contains("See the price") && !none.contains("value=\"pay\""), "{none}");
        let quoted = json!({"state": "quoted", "fee_sats": 5_000, "size_sats": 500_000});
        let c = card_html("", None, Some(&quoted), "<form id=\"pay-form\"></form>");
        assert!(c.contains("500,000 sats of room for a fee of 5,000 sats") && c.contains("id=\"pay-form\"") && c.contains("at most 5,100 sats") && c.contains("You pay only if it opens"), "{c}");
        for state in ["paying", "paid"] {
            let l = json!({"state": state, "fee_sats": 5_000, "size_sats": 500_000});
            let c = card_html("", None, Some(&l), "<form id=\"pay-form\"></form>");
            assert!(!c.contains("pay-form"), "{state}: {c}");
            assert!(!c.contains("value=\"pay\"") && !c.contains("value=\"quote\""), "{state}: {c}");
        }
        // paid, and the room is there: said so
        let paid = json!({"state": "paid", "fee_sats": 5_000, "size_sats": 500_000});
        assert!(card_html("", Some(494_056), Some(&paid), "").contains("id=\"lease-ready\""));
        assert!(card_html("", Some(2_408), Some(&paid), "").contains("is opening"));
        // a seller's channel to this box counts as room whether or not the wallet pays through it
        let ln = json!({"channels": [{"active": true, "usable": false, "remote_sats": 499_056, "capacity_sats": 500_000},
                                     {"active": false, "usable": false, "remote_sats": 300_000, "capacity_sats": 500_000},
                                     {"active": true, "usable": true, "remote_sats": 7_000, "capacity_sats": 260_000}]});
        assert_eq!(inbound_sats(&ln), 494_056 + 4_400);
        let c = card_html("", None, Some(&json!({"state": "approve", "fee_sats": 5_000, "size_sats": 500_000})), "");
        assert!(c.contains("./approvals") && c.contains("I approved it: carry on"), "{c}");
    }
}
