//! Cash out: what a box earned over Lightning, sent to an ordinary address.
//!
//! The box's money sits in its connection, and taking it out by closing the connection would end the shop. The
//! seller of room (`XBT_UI_LEASE_SHOP`, scripts/lease/cashout_server.py) has coins on-chain: the box pays it the
//! amount and a fee over Lightning, and it sends the amount to the address. The payment is a hold invoice: the
//! seller takes it only once its transaction is made, and cancels it otherwise, so a cash-out that is not sent
//! costs nothing.
//!
//! The seller's pages are free and are asked through the signer, as the lease's are; the payment is one `ln_pay`
//! for this one invoice, approved by the owner (the same approval a lease's fee has: this invoice, its most, until
//! the offer runs out), so it does not count against the limits set for shopping.
use std::collections::HashMap;

use serde_json::{json, Value};

use crate::app::{ok_of, reason_of, App, Ctx};
use crate::html::esc;
use crate::server::Resp;

/// The cash-out in hand, in the app's data directory.
pub const FILE: &str = "cashout.json";
/// The invoice's description, word for word the seller's.
const MEMO: &str = "Cash out";
/// A sent cash-out stays on the page this long.
const SHOWN_SENT_S: i64 = 7 * 86_400;
/// No fee above this share of the amount (5%), or above [`FEE_FLOOR_MOST`] for a small one, is ever shown as an offer.
const FEE_SHARE_MOST: i64 = 20;
const FEE_FLOOR_MOST: i64 = 10_000;

/// How long the seller's terms are kept before they are asked for again.
const TERMS_KEPT_S: i64 = 3_600;
static TERMS: std::sync::Mutex<Option<(i64, Value)>> = std::sync::Mutex::new(None);

/// The seller's terms in words, for the form: the range of one cash-out and the fee. Nothing where they make no sense.
pub fn terms_words(t: &Value) -> String {
    let n = |k: &str| t[k].as_i64().unwrap_or(0);
    let (min, max, ppm, least) = (n("min_sats"), n("max_sats"), n("fee_ppm"), n("fee_min_sats"));
    if min < 1 || max < min || !(0..=50_000).contains(&ppm) || least < 0 {
        return String::new();
    }
    let share = if ppm % 10_000 == 0 { format!("{}%", ppm / 10_000) } else { format!("{}%", ppm as f64 / 10_000.0) };
    format!("From {} to {} sats at a time. The fee is {share} of the amount, and at least {} sats.", sats(min), sats(max), sats(least))
}

/// Why `amount` cannot be cashed out under the terms `t`, in words; `None` when it can (or the terms are not known).
pub fn outside_terms(t: &Value, amount: i64) -> Option<String> {
    let (min, max) = (t["min_sats"].as_i64()?, t["max_sats"].as_i64()?);
    (min >= 1 && max >= min && !(min..=max).contains(&amount)).then(|| format!("One cash-out is from {} to {} sats: type an amount in that range.", sats(min), sats(max)))
}

fn sats(n: i64) -> String {
    crate::html::group3(n.max(0) as u64)
}

/// An address as typed, when it can be one: the chain's usual kinds by their letters (the seller's node checks the
/// rest before anything is paid).
pub fn typed_address(v: &str) -> Option<String> {
    let a = v.trim();
    let bech = a.len() >= 14 && a.len() <= 74 && a.starts_with("bc1") && a[3..].bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit());
    let base58 = (26..=35).contains(&a.len()) && (a.starts_with('1') || a.starts_with('3')) && a.bytes().all(|b| b.is_ascii_alphanumeric());
    (bech || base58).then(|| a.to_string())
}

/// A seller's quote for `address` and `amount`, checked: what is kept of it.
pub fn quote_of(v: &Value, address: &str, amount: i64, now: i64) -> Result<Value, String> {
    let invoice = v["invoice"].as_str().unwrap_or("").trim();
    let hash = v["payment_hash"].as_str().unwrap_or("").to_ascii_lowercase();
    let (n, fee, total, expires) = (v["sats"].as_i64().unwrap_or(0), v["fee_sats"].as_i64().unwrap_or(-1), v["total_sats"].as_i64().unwrap_or(0), v["expires"].as_i64().unwrap_or(0));
    if !invoice.to_ascii_lowercase().starts_with("ln") || invoice.len() > 4096 || !invoice.bytes().all(|b| b.is_ascii_alphanumeric()) {
        return Err("The seller's answer has no payment request in it.".into());
    }
    if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err("The seller's answer does not name its payment.".into());
    }
    if n != amount || v["address"].as_str() != Some(address) {
        return Err("The seller's answer is for another amount or address than you typed, so nothing was asked of you.".into());
    }
    if fee < 0 || total != n.saturating_add(fee) || fee > (n / FEE_SHARE_MOST).max(FEE_FLOOR_MOST) {
        return Err("The seller's fee makes no sense, so nothing was asked of you.".into());
    }
    if expires <= now {
        return Err("The seller's offer has already run out: ask again.".into());
    }
    Ok(json!({"invoice": invoice, "payment_hash": hash, "sats": n, "fee_sats": fee, "total_sats": total, "address": address, "expires": expires, "state": "quoted"}))
}

/// The page's body. `can_send`: about what the box can pay now. `kept`: the cash-out in hand. `pay_form`: the form
/// the owner approves it with, for one that is `quoted`.
pub fn page_html(csrf: &str, can_send: Option<i64>, kept: Option<&Value>, pay_form: &str, terms: &str) -> String {
    let form = |action: &str, button: &str, class: &str| format!("<form method=\"post\" action=\"./cashout\" class=\"inline\">{csrf}\
        <input type=\"hidden\" name=\"action\" value=\"{action}\"><button{class}>{}</button></form>", esc(button));
    let n = |k: &str| kept.and_then(|l| l[k].as_i64()).unwrap_or(0);
    let address = esc(kept.and_then(|l| l["address"].as_str()).unwrap_or(""));
    let mut b = String::from("<p class=\"lead\">Send what this box holds to an ordinary XBT address: an exchange, or another wallet of yours. \
        Your shop and your connection stay as they are.</p>");
    let state = kept.and_then(|l| l["state"].as_str());
    match state {
        Some("quoted") => b.push_str(&format!("<section class=\"card\" id=\"cashout-offer\"><h2>Send <span class=\"money\">{} sats</span></h2>\
            <dl class=\"kv\"><dt>To</dt><dd><code class=\"wrap\">{address}</code></dd><dt>Arrives there</dt><dd>{} sats</dd><dt>Fee</dt><dd>{} sats</dd>\
            <dt>Leaves this box</dt><dd><strong>{} sats</strong></dd></dl>\
            <p>Check the address: coins sent to a wrong one cannot be brought back. You pay only if the coins are sent: if they are not, \
            the payment comes back by itself.</p>{pay_form}<p class=\"actions\">{}</p></section>",
            sats(n("sats")), sats(n("sats")), sats(n("fee_sats")), sats(n("total_sats")), form("forget", "Not now", " class=\"secondary\""))),
        Some("approve") => b.push_str(&format!("<section class=\"card\"><p>Sending {} sats is waiting for your approval. <a href=\"./approvals\">Approve it</a>, then carry on here.</p>\
            <p class=\"actions\">{} {}</p></section>", sats(n("sats")), form("pay", "I approved it: carry on", ""), form("forget", "Not now", " class=\"secondary\""))),
        Some("paying") => b.push_str(&format!("<section class=\"card\"><p>{} sats are on their way to the seller, who takes them only once your coins are sent.</p>\
            <p class=\"actions\">{}</p></section>", sats(n("total_sats")), form("check", "Check now", ""))),
        Some("paid") => {
            let txid = kept.and_then(|l| l["txid"].as_str()).filter(|t| t.len() == 64 && t.bytes().all(|c| c.is_ascii_hexdigit()));
            b.push_str(&format!("<section class=\"card\" id=\"cashout-sent\"><p class=\"ok\">Sent: {} sats are on their way to <code class=\"wrap\">{address}</code>. \
                They show there within about an hour.</p>{}</section>", sats(n("sats")),
                match txid {
                    Some(t) => format!("<p class=\"small\">Transaction: <code class=\"wrap\">{t}</code></p>"),
                    None => format!("<p class=\"actions\">{}</p>", form("check", "Show the transaction", " class=\"secondary\"")),
                }));
        }
        _ => {}
    }
    if !matches!(state, Some("quoted" | "approve" | "paying")) {
        b.push_str(&format!("<form method=\"post\" action=\"./cashout\" class=\"card\" id=\"cashout-new\">{csrf}<input type=\"hidden\" name=\"action\" value=\"quote\">\
            <h2>{}</h2>{}\
            <label>Address to send to <input name=\"address\" autocomplete=\"off\" autocapitalize=\"off\" spellcheck=\"false\" required placeholder=\"bc1q…\"></label>\
            <label>Amount in sats <input name=\"sats\" inputmode=\"numeric\" autocomplete=\"off\" required placeholder=\"1,000,000\"></label>\
            <button>See the fee</button><p class=\"small\">{} Nothing is sent until you have seen the fee and approved it.</p></form>",
            if state == Some("paid") { "Cash out again" } else { "Cash out" },
            match can_send {
                Some(c) => format!("<p>This box can send about <strong class=\"money\">{} sats</strong> now. The fee comes on top of the amount you type.</p>", sats(c)),
                None => String::new(),
            }, esc(terms)));
    }
    b
}

impl App {
    /// Can this box cash out: it sells, and a seller of room (who also sends coins) is set.
    pub(crate) fn can_cash_out(&self) -> bool {
        self.cfg.sell && self.cfg.lease_shop.is_some()
    }

    fn cashout_kept(&self) -> Option<Value> {
        let v: Value = serde_json::from_str(&std::fs::read_to_string(self.cfg.data_dir.join(FILE)).ok()?).ok()?;
        let now = crate::now();
        let gone = match v["state"].as_str()? {
            "quoted" | "approve" => v["expires"].as_i64().unwrap_or(0) <= now,
            "paid" => v["paid_ts"].as_i64().unwrap_or(0) + SHOWN_SENT_S <= now,
            "paying" => false,
            _ => true,
        };
        (!gone).then_some(v)
    }

    fn cashout_keep(&self, v: Option<&Value>) -> Result<(), String> {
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

    /// The seller's terms, asked at most once an hour; `Null` while they cannot be asked.
    fn cashout_terms(&self) -> Value {
        let now = crate::now();
        if let Some((ts, t)) = TERMS.lock().unwrap_or_else(|p| p.into_inner()).as_ref().filter(|(ts, _)| ts + TERMS_KEPT_S > now) {
            let _ = ts;
            return t.clone();
        }
        match self.lease_ask("GET", "/cashout/terms", None) {
            Ok(t) => {
                *TERMS.lock().unwrap_or_else(|p| p.into_inner()) = Some((now, t.clone()));
                t
            }
            Err(_) => Value::Null,
        }
    }

    /// The seller's word on a cash-out's payment: its state, and the transaction once there is one.
    fn cashout_status(&self, hash: &str) -> Result<Value, String> {
        self.lease_ask("GET", &format!("/cashout/status?hash={hash}"), None)
    }

    /// `GET /cashout`.
    pub(crate) fn cashout_page(&self, ctx: &Ctx) -> Resp {
        if !self.can_cash_out() {
            return self.page("Cash out", ctx, "<section class=\"card\"><p>Cashing out is for a box that sells: what it earns over Lightning can be sent \
                to an ordinary address from here. What you added yourself is spent in shops.</p>\
                <p><a class=\"button-link primary\" href=\"./sell\">Open Sell</a></p></section>".into());
        }
        let can_send = self.call("ln_status", json!({})).ok().and_then(|ln| crate::pay_feedback::spendable_sats(&ln));
        let kept = self.cashout_kept();
        let pay_form = kept.as_ref().filter(|l| l["state"] == "quoted").map(|l| {
            let (hash, max, exp) = (l["payment_hash"].as_str().unwrap_or("").to_string(), crate::lease::pay_ceiling(l["total_sats"].as_i64().unwrap_or(0)), l["expires"].as_i64().unwrap_or(0));
            self.signed_form(ctx, "./cashout", "lease", &self.human_pub(),
                &[("action", "pay".to_string()), ("payment_hash", hash.clone()), ("max_sats", max.to_string()), ("expiry", exp.to_string())], "",
                &format!("Send {} sats", sats(l["sats"].as_i64().unwrap_or(0))), crate::app::Ext::Bytes(crate::msg::lease(&hash, max, exp)))
        }).unwrap_or_default();
        let terms = if matches!(kept.as_ref().and_then(|l| l["state"].as_str()), Some("quoted" | "approve" | "paying")) { String::new() } else { terms_words(&self.cashout_terms()) };
        self.page("Cash out", ctx, page_html(&App::csrf_input(ctx), can_send, kept.as_ref(), &pay_form, &terms))
    }

    /// `POST /cashout`: ask the fee, pay, look at a payment on its way, or drop the offer.
    pub(crate) fn cashout_post(&self, ctx: &Ctx, f: &HashMap<String, String>) -> Resp {
        let back = Resp::redirect("./cashout");
        if !self.can_cash_out() {
            return back;
        }
        let kept = self.cashout_kept();
        let said: Result<(bool, String), String> = match (f.get("action").map(String::as_str).unwrap_or(""), kept) {
            ("quote", k) if !k.as_ref().is_some_and(|l| l["state"] == "paying") => (|| {
                let address = typed_address(f.get("address").map(String::as_str).unwrap_or(""))
                    .ok_or("That does not look like an XBT address. It starts with bc1 (or 1 or 3): copy it whole from where the coins should go.")?;
                let n = f.get("sats").and_then(|v| crate::receive::typed_sats(v)).ok_or("Type the amount in sats, as a whole number.")? as i64;
                if let Some(why) = outside_terms(&self.cashout_terms(), n) {
                    return Err(why);
                }
                // the seller's refusal is about this cash-out (too much for today, an address its node will not send to)
                let said = self.lease_ask("POST", "/cashout/quote", Some(json!({"address": address, "sats": n})))
                    .map_err(|e| match e.strip_prefix("The seller said no: ") {
                        Some(why) => format!("That cannot be cashed out just now: {why}."),
                        None => e.replace("The seller of room", "The cash-out service"),
                    })?;
                let q = quote_of(&said, &address, n, crate::now())?;
                self.cashout_keep(Some(&q))?;
                Ok((true, format!("The fee is {} sats. Nothing is sent until you say so.", sats(q["fee_sats"].as_i64().unwrap_or(0)))))
            })(),
            ("forget", Some(l)) if l["state"] != "paying" && l["state"] != "paid" => self.cashout_keep(None).map(|_| (true, "Dropped. Nothing was sent.".into())),
            ("pay", Some(mut l)) if l["state"] == "quoted" || l["state"] == "approve" => {
                let r = self.call("ln_pay", json!({"invoice": l["invoice"], "max_sats": crate::lease::pay_ceiling(l["total_sats"].as_i64().unwrap_or(0)), "description": MEMO,
                    "lease": {"expiry": l["expires"], "signature": f.get("signature").cloned().unwrap_or_default()}}));
                match r {
                    Ok(r) if r["verdict"] == "needs_human" => {
                        l["state"] = "approve".into();
                        self.cashout_keep(Some(&l)).map(|_| (true, "This needs your approval first: approve it on the Approvals page, then carry on here.".into()))
                    }
                    Ok(r) if ok_of(&r) => self.cashout_paid(l),
                    Ok(r) => {
                        // refused or failed: the seller cancels a payment it sends no coins for, and says why
                        let hash = l["payment_hash"].as_str().unwrap_or("").to_string();
                        match self.cashout_status(&hash) {
                            Ok(s) if s["state"] == "cancelled" => {
                                let why: String = s["reason"].as_str().unwrap_or("it gave no reason").chars().filter(|c| !c.is_control()).take(240).collect();
                                self.cashout_keep(None).and(Err(format!("Nothing was paid and nothing was sent. The seller said: {why}")))
                            }
                            _ => self.cashout_keep(None).and(Err(format!("Nothing was paid and nothing was sent: {}. Ask for the fee again to try once more.", reason_of(&r)))),
                        }
                    }
                    // no answer in time: the payment may still be held by the seller while it sends the coins
                    Err(_) => {
                        l["state"] = "paying".into();
                        self.cashout_keep(Some(&l)).map(|_| (true, "The payment is on its way. Press Check now in a minute.".into()))
                    }
                }
            }
            ("check", Some(l)) if l["state"] == "paying" => match self.call("ln_lookup", json!({"payment_hash": l["payment_hash"]})) {
                Ok(r) if r["state"] == "settled" => self.cashout_paid(l),
                Ok(r) if r["state"] == "failed" || r["found"] == false => self.cashout_keep(None).map(|_| (false, "Nothing was paid: the coins were not sent. You can ask again.".into())),
                Ok(_) => Ok((true, "Still on its way. The seller takes the payment only once your coins are sent.".into())),
                Err(e) => Err(e),
            },
            ("check", Some(l)) if l["state"] == "paid" => self.cashout_paid(l),
            _ => Ok((false, "That offer is no longer there: ask for the fee again.".into())),
        };
        match said {
            Ok((ok, m)) => self.flash(ctx, ok, m),
            Err(e) => self.flash(ctx, false, e),
        }
        back
    }

    /// The payment is taken, so the coins are sent: kept with the seller's transaction, when it can be asked now.
    fn cashout_paid(&self, mut l: Value) -> Result<(bool, String), String> {
        if l["state"] != "paid" {
            l["state"] = "paid".into();
            l["paid_ts"] = crate::now().into();
            l["invoice"] = Value::Null;
        }
        if let Some(t) = l["payment_hash"].as_str().and_then(|h| self.cashout_status(h).ok()).and_then(|s| s["txid"].as_str().map(str::to_string)) {
            l["txid"] = t.into();
        }
        self.cashout_keep(Some(&l))?;
        Ok((true, format!("Sent. {} sats are on their way to your address; {} sats left this box with the fee.", sats(l["sats"].as_i64().unwrap_or(0)),
                          sats(l["total_sats"].as_i64().unwrap_or(0)))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDR: &str = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";

    #[test]
    fn an_address_is_one_of_the_chains_usual_kinds_by_its_letters() {
        assert_eq!(typed_address(&format!("  {ADDR}\n")), Some(ADDR.to_string()));
        assert!(typed_address("1BoatSLRHtKNngkdXEeobR76b53LETtpyT").is_some() && typed_address("3J98t1WpEZ73CNmQviecrnyiWrnqRhWNLy").is_some());
        for bad in ["", "bc1", "bc1q", "lnbc1pexample0000000000000000", "BC1QW508D6QEJXTDG4Y5R3ZARVARY0C5XW7KV8F3T4", "bc1q<script>aaaaaaaaaaaaaaaaaaaa", "hello there", "0x52908400098527886E0F7030069857D2E4169EE7"] {
            assert_eq!(typed_address(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_quote_is_kept_only_for_the_address_and_amount_typed_at_a_fee_that_makes_sense() {
        let good = json!({"invoice": "lnbc10100u1pexample", "payment_hash": "ab".repeat(32), "sats": 1_000_000, "fee_sats": 10_000, "total_sats": 1_010_000,
                          "address": ADDR, "expires": 2_000});
        let q = quote_of(&good, ADDR, 1_000_000, 1_000).unwrap();
        assert_eq!((q["state"].as_str(), q["total_sats"].as_i64(), q["address"].as_str()), (Some("quoted"), Some(1_010_000), Some(ADDR)));
        // a small amount's least fee
        let small = json!({"invoice": "lnbc1", "payment_hash": "ab".repeat(32), "sats": 20_000, "fee_sats": 2_000, "total_sats": 22_000, "address": ADDR, "expires": 2_000});
        assert!(quote_of(&small, ADDR, 20_000, 1_000).is_ok());
        let with = |k: &str, v: Value| { let mut g = good.clone(); g[k] = v; g };
        for bad in [with("invoice", "<script>".into()), with("payment_hash", "ab".into()), with("sats", 2_000_000.into()), with("address", "bc1qother".into()),
                    with("fee_sats", 60_000.into()), with("total_sats", 1_500_000.into()), with("fee_sats", (-1).into()), with("expires", 900.into())] {
            assert!(quote_of(&bad, ADDR, 1_000_000, 1_000).is_err(), "{bad}");
        }
        assert!(quote_of(&good, ADDR, 999_999, 1_000).is_err() && quote_of(&good, "bc1qother", 1_000_000, 1_000).is_err());
    }

    #[test]
    fn the_sellers_terms_are_said_up_front_and_an_amount_outside_them_is_stopped_here() {
        let t = json!({"fee_ppm": 10_000, "fee_min_sats": 2_000, "min_sats": 20_000, "max_sats": 10_000_000});
        assert_eq!(terms_words(&t), "From 20,000 to 10,000,000 sats at a time. The fee is 1% of the amount, and at least 2,000 sats.");
        assert!(terms_words(&json!({"fee_ppm": 2_500, "fee_min_sats": 0, "min_sats": 1, "max_sats": 5})).contains("0.25%"));
        assert_eq!((terms_words(&Value::Null), terms_words(&json!({"fee_ppm": 900_000, "min_sats": 1, "max_sats": 5}))), (String::new(), String::new()));
        assert_eq!(outside_terms(&t, 1_000).unwrap(), "One cash-out is from 20,000 to 10,000,000 sats: type an amount in that range.");
        assert!(outside_terms(&t, 10_000_001).is_some() && outside_terms(&t, 20_000).is_none() && outside_terms(&Value::Null, 5).is_none());
    }

    #[test]
    fn the_page_says_what_leaves_before_it_asks_and_never_offers_to_pay_twice() {
        let none = page_html("", Some(3_000_000), None, "", "From 20,000 to 10,000,000 sats at a time.");
        assert!(none.contains("From 20,000 to 10,000,000 sats at a time. Nothing is sent until"), "{none}");
        assert!(none.contains("about <strong class=\"money\">3,000,000 sats</strong>") && none.contains("See the fee") && !none.contains("value=\"pay\""), "{none}");
        let quoted = json!({"state": "quoted", "sats": 1_000_000, "fee_sats": 10_000, "total_sats": 1_010_000, "address": "bc1q<x>"});
        let c = page_html("", None, Some(&quoted), "<form id=\"pay-form\"></form>", "");
        assert!(c.contains("<dd>1,000,000 sats</dd>") && c.contains("<dd>10,000 sats</dd>") && c.contains("<strong>1,010,000 sats</strong>") && c.contains("id=\"pay-form\""), "{c}");
        assert!(c.contains("bc1q&lt;x&gt;") && !c.contains("See the fee") && c.contains("cannot be brought back"), "{c}");
        for state in ["approve", "paying"] {
            let c = page_html("", None, Some(&json!({"state": state, "sats": 5, "total_sats": 7})), "<form id=\"pay-form\"></form>", "");
            assert!(!c.contains("pay-form") && !c.contains("See the fee"), "{state}: {c}");
        }
        let sent = json!({"state": "paid", "sats": 1_000_000, "total_sats": 1_010_000, "address": ADDR, "txid": "cd".repeat(32)});
        let c = page_html("", None, Some(&sent), "", "");
        assert!(c.contains("id=\"cashout-sent\"") && c.contains(&"cd".repeat(32)) && c.contains("Cash out again"), "{c}");
        // a transaction id that is not one is never shown
        let odd = json!({"state": "paid", "sats": 1, "total_sats": 2, "address": ADDR, "txid": "<b>"});
        assert!(!page_html("", None, Some(&odd), "", "").contains("<b>"));
    }
}
