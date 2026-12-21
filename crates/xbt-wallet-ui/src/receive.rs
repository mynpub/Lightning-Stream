//! Being paid a plain amount, on a box that sells.
//!
//! The wallet's own key to the Lightning node cannot make an invoice, and stays that narrow. The shop's key can
//! (it is how every sale is charged), and the app already keeps that key's file for the shop. So a payment request
//! for a plain amount is asked of the node with the shop's key: nothing the wallet may do grows by it. What arrived
//! for such requests is read back the same way and shown, since the wallet's own records hold only what it paid.
use std::collections::HashMap;

use serde_json::Value;

use crate::app::{App, Ctx};
use crate::html::{esc, utc};
use crate::server::Resp;
use crate::setup::{GW_INFO, GW_INVOICES};

/// An amount with its thousands apart, the unit left to the sentence.
fn sats(n: i64) -> String {
    crate::html::group3(n.max(0) as u64)
}

/// The most one request may ask for, in sats (10 XBT: the most a connection holds).
pub const MOST_SATS: u64 = 1_000_000_000;
/// How long a request can be paid: a day.
const EXPIRY_S: u32 = 86_400;
/// How many of the node's newest invoices are looked through for payments that arrived.
const LOOK: u32 = 300;
const NOTE_MOST: usize = 80;

/// The amount typed: digits, with the separators people type (1,000 or 1 000) left out.
pub fn typed_sats(v: &str) -> Option<u64> {
    let d: String = v.chars().filter(|c| !matches!(c, ',' | ' ' | '_' | '\u{a0}')).collect();
    (!d.is_empty() && d.len() <= 12 && d.bytes().all(|b| b.is_ascii_digit())).then(|| d.parse().ok()).flatten().filter(|n| (1..=MOST_SATS).contains(n))
}

/// The note that goes into the request: the owner's, in one line and no longer than [`NOTE_MOST`]; with none, a plain one
/// (a request with no note at all could not be told from a sale's).
pub fn note_of(v: &str) -> String {
    let n: String = v.chars().filter(|c| !c.is_control()).take(NOTE_MOST).collect::<String>().trim().to_string();
    if n.is_empty() { "Payment over Lightning Stream".into() } else { n }
}

/// The rows of what arrived, newest first: nothing where nothing did.
pub fn received_html(rows: &[Value], most: usize) -> String {
    if rows.is_empty() {
        return String::new();
    }
    let mut b = String::from("<section class=\"card\" id=\"received\"><h2>Received</h2><div class=\"scroll\"><table><thead><tr><th>When</th><th>Amount</th><th>For</th></tr></thead><tbody>");
    for r in rows.iter().take(most) {
        b.push_str(&format!("<tr><td>{}</td><td><span class=\"pill good\">Received</span> <strong class=\"money\">{} sats</strong></td><td>{}</td></tr>",
                            utc(r["ts"].as_i64().unwrap_or(0)), sats(r["sats"].as_i64().unwrap_or(0)), esc(r["memo"].as_str().unwrap_or(""))));
    }
    b.push_str("</tbody></table></div></section>");
    b
}

impl App {
    /// Can this box make a payment request: it sells, and the shop's keys and its node's address are there.
    pub(crate) fn can_receive(&self) -> bool {
        let gw = &self.cfg.gw;
        self.cfg.sell && gw.node_rest.is_some() && gw.dir.join(GW_INVOICES).is_file() && gw.dir.join(GW_INFO).is_file()
    }

    fn shop_node(&self) -> Result<xbt_gateway::node::LndRest, String> {
        let gw = &self.cfg.gw;
        let rest = gw.node_rest.as_deref().ok_or("this box is not set up to sell yet, so it has no key to be paid with")?;
        let read = |name: &str| std::fs::read(gw.dir.join(name)).map_err(|_| "the shop's keys are not made yet: set up selling first".to_string());
        xbt_gateway::node::LndRest::new(rest, &read(GW_INVOICES)?, &read(GW_INFO)?, gw.node_tls_cert.as_deref()).map_err(|e| e.to_string())
    }

    /// The plain payments that arrived, newest first; none where the box cannot be asked.
    pub(crate) fn received(&self) -> Vec<Value> {
        if !self.can_receive() {
            return vec![];
        }
        self.shop_node().and_then(|n| n.plain_received(LOOK).map_err(|e| e.to_string())).unwrap_or_default()
    }

    /// `GET /receive`: an amount to ask for, and what arrived before.
    pub(crate) fn receive_page(&self, ctx: &Ctx) -> Resp {
        self.receive_view(ctx, None)
    }

    fn receive_view(&self, ctx: &Ctx, made: Option<(u64, String, String)>) -> Resp {
        if !self.can_receive() {
            return self.page("Get paid", ctx, "<section class=\"card\"><p>A box is paid over Lightning once it is set up to sell: that makes the key it is paid with, \
                and <a href=\"./sell\">Sell</a> shows how much room it has to be paid into.</p><p><a class=\"button-link primary\" href=\"./sell\">Open Sell</a></p></section>".into());
        }
        let mut b = String::from("<p class=\"lead\">Ask someone to pay this box a plain amount over Lightning. You get a payment request to show or send them.</p>");
        if let Some((n, invoice, note)) = &made {
            let qr = xbt_vpn::wg::qr_svg(&invoice.to_ascii_uppercase()).map(|q| format!("<div class=\"qr\">{q}</div>")).unwrap_or_default();
            b.push_str(&format!("<section class=\"card\" id=\"request\"><h2>Payment request for <span class=\"money\">{} sats</span></h2>\
                <p>For: {}. Anyone with a Lightning wallet can pay it within a day. It can be paid once.</p>{qr}\
                <textarea readonly rows=\"5\" class=\"signed-text\" id=\"request-text\">{}</textarea>\
                <p class=\"small\">Show the code, or copy the text and send it. When it is paid, it shows under Received here and in Activity, \
                and what you can send goes up by that much.</p></section>", sats(*n as i64), esc(note), esc(invoice)));
        }
        let room = self.call("ln_status", serde_json::json!({})).ok().filter(|l| l.get("channels").is_some()).map(|l| crate::lease::inbound_sats(&l).max(0));
        b.push_str(&format!("<form method=\"post\" action=\"./receive\" class=\"card\">{}<h2>{}</h2>\
            <label>Amount in sats <input name=\"sats\" inputmode=\"numeric\" autocomplete=\"off\" required placeholder=\"100,000\"></label>\
            <label>What it is for (they see this) <input name=\"note\" maxlength=\"{NOTE_MOST}\" autocomplete=\"off\" placeholder=\"optional\"></label>\
            <button>Make the payment request</button>{}</form>",
            Self::csrf_input(ctx), if made.is_some() { "Another request" } else { "New request" },
            match room {
                Some(r) => format!("<p class=\"small\">Right now this box can be paid about {} sats in all. For more, buy room on <a href=\"./sell\">Sell</a>.</p>", sats(r)),
                None => String::new(),
            }));
        b.push_str(&received_html(&self.received(), 20));
        self.page("Get paid", ctx, b)
    }

    /// `POST /receive`: the node's payment request for the amount, shown on the page it was asked from.
    pub(crate) fn receive_post(&self, ctx: &Ctx, f: &HashMap<String, String>) -> Resp {
        let Some(n) = f.get("sats").and_then(|v| typed_sats(v)) else {
            self.flash(ctx, false, format!("Type the amount in sats, as a whole number from 1 to {}.", sats(MOST_SATS as i64)));
            return Resp::redirect("./receive");
        };
        let note = note_of(f.get("note").map(String::as_str).unwrap_or(""));
        match self.shop_node().and_then(|node| node.plain_invoice(n, &note, EXPIRY_S).map_err(|e| e.to_string())) {
            Ok((invoice, _)) => self.receive_view(ctx, Some((n, invoice, note))),
            Err(e) => {
                self.flash(ctx, false, format!("No payment request was made: {e}"));
                Resp::redirect("./receive")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_amount_is_a_whole_number_of_sats_however_it_was_typed() {
        assert_eq!((typed_sats("100,000"), typed_sats(" 1 000 "), typed_sats("7")), (Some(100_000), Some(1_000), Some(7)));
        for bad in ["", "0", "1.5", "-4", "abc", "1e6", "1000000001", "9999999999999"] {
            assert_eq!(typed_sats(bad), None, "{bad}");
        }
    }

    #[test]
    fn a_request_always_has_a_note_of_one_line() {
        assert_eq!(note_of("  "), "Payment over Lightning Stream");
        assert_eq!(note_of("two\nlines"), "twolines");
        assert_eq!(note_of(&"x".repeat(200)).len(), NOTE_MOST);
    }

    #[test]
    fn what_arrived_is_listed_with_its_note_escaped_and_nothing_is_no_section() {
        assert_eq!(received_html(&[], 5), "");
        let h = received_html(&[json!({"sats": 100_000, "memo": "<b>rent</b>", "ts": 1_797_800_000}), json!({"sats": 5, "memo": "x", "ts": 1})], 1);
        assert!(h.contains("Received</span> <strong class=\"money\">100,000 sats") && h.contains("&lt;b&gt;rent&lt;/b&gt;") && h.matches("<tr><td>").count() == 1, "{h}");
    }
}
