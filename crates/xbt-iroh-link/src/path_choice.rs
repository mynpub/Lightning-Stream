//! Which path a link sends on: iroh's own rule, except that a direct path which loses packets is
//! left for the relay.
//!
//! iroh takes a direct path whenever one exists and keeps the relay as a backup. A direct path
//! (UDP) that loses a few packets in a hundred carries far less than the relay (TCP to it, whose
//! losses never reach QUIC): on one real link, 2% loss at 77 ms held a film to 115 KB/s over the
//! direct path where the relay carried 5 MB/s. So each direct path's losses are counted over its
//! own sends, and one that loses [`LOSSY_PER_MILLE`] or more of a window of [`WINDOW_PACKETS`] is
//! avoided for [`AVOID_FOR`] while a relay path is there. Then it is tried again.
//!
//! Otherwise the rule is iroh's default (`BiasedRttPathSelector`): direct before relay, IPv6 given
//! 3 ms over IPv4, and a path kept until another on the same tier is 5 ms quicker.
//!
//! iroh asks the selector on path events and, with the workspace's patch (vendor/iroh's
//! XBT-PATCH.md), every few seconds, so a path that turns lossy during a long answer is left then.

use std::collections::HashMap;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use iroh::endpoint::transports::{AddrKind, FourTuple, PathSelection, PathSelectionContext, PathSelectionData, PathSelector};

/// The packets a direct path sends between two judgements of its losses.
pub const WINDOW_PACKETS: u64 = 400;
/// Losses, per thousand packets sent, from which a direct path is avoided. A clean path filled by
/// its congestion control loses far fewer.
pub const LOSSY_PER_MILLE: u64 = 10;
/// How long a lossy direct path is avoided before it is tried again.
pub const AVOID_FOR: Duration = Duration::from_secs(600);
/// IPv6 is preferred over IPv4 by this much round trip, as iroh does.
const IPV6_ADVANTAGE: Duration = Duration::from_millis(3);
/// A path is kept until another on its tier is quicker by this much, as iroh does.
const SWITCH_MIN: Duration = Duration::from_millis(5);
/// Paths whose counts are kept at most; past it the oldest go.
const MAX_TRACKED: usize = 4096;

/// What one path's losses were last judged on.
#[derive(Debug, Clone, Copy)]
struct Window {
    sent: u64,
    lost: u64,
    seen: Instant,
}

#[derive(Debug, Default)]
struct State {
    windows: HashMap<FourTuple, Window>,
    avoided: HashMap<FourTuple, Instant>,
}

/// The link's path selector ([`crate::Link`] gives it to iroh).
#[derive(Debug, Default)]
pub struct LossAware {
    state: Mutex<State>,
}

/// One candidate as the rule sees it.
#[derive(Debug, Clone, Copy)]
pub struct Candidate {
    pub relay: bool,
    pub ipv6: bool,
    pub rtt: Duration,
    /// Left for the relay: a direct path found lossy.
    pub avoided: bool,
    pub current: bool,
}

/// The candidate to send on, by index, or `None` to keep the current choice.
pub fn choose(c: &[Candidate]) -> Option<usize> {
    let has_relay = c.iter().any(|p| p.relay);
    // a lossy direct path stays out while a relay is there; with no relay it is better than none
    let usable = |p: &Candidate| !(p.avoided && has_relay);
    let key = |p: &Candidate| {
        let rtt = p.rtt.as_nanos() as i128 - if p.ipv6 && !p.relay { IPV6_ADVANTAGE.as_nanos() as i128 } else { 0 };
        (p.relay, rtt)
    };
    let best = c.iter().enumerate().filter(|(_, p)| usable(p)).min_by_key(|(_, p)| key(p))?;
    let current = c.iter().filter(|p| p.current && usable(p)).map(key).min();
    match current {
        None => Some(best.0),
        Some((cur_relay, cur_rtt)) => {
            let (b_relay, b_rtt) = key(best.1);
            if b_relay != cur_relay || b_rtt + SWITCH_MIN.as_nanos() as i128 <= cur_rtt {
                Some(best.0)
            } else {
                None
            }
        }
    }
}

/// Whether the packets of a window, `sent` and `lost` since it began, make the path lossy; `None`
/// while the window is not full.
pub fn judge(sent: u64, lost: u64) -> Option<bool> {
    (sent >= WINDOW_PACKETS).then(|| lost.saturating_mul(1000) >= sent.saturating_mul(LOSSY_PER_MILLE))
}

impl LossAware {
    /// Counts one direct path's sends and losses; true when it is avoided now.
    fn avoided(&self, path: &FourTuple, sent: u64, lost: u64, now: Instant) -> bool {
        let mut s = self.state.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(until) = s.avoided.get(path).copied() {
            if now < until {
                return true;
            }
            s.avoided.remove(path);
            // tried again from here: a new window
            s.windows.insert(path.clone(), Window { sent, lost, seen: now });
            return false;
        }
        if s.windows.len() >= MAX_TRACKED && !s.windows.contains_key(path) {
            let old = s.windows.iter().min_by_key(|(_, w)| w.seen).map(|(k, _)| k.clone());
            if let Some(k) = old {
                s.windows.remove(&k);
            }
            s.avoided.retain(|_, until| *until > now);
        }
        let w = s.windows.entry(path.clone()).or_insert(Window { sent, lost, seen: now });
        // counts that went back belong to a new path on the same addresses: a new window
        if sent < w.sent || lost < w.lost {
            *w = Window { sent, lost, seen: now };
            return false;
        }
        w.seen = now;
        let (ws, wl) = (sent - w.sent, lost - w.lost);
        match judge(ws, wl) {
            None => false,
            Some(lossy) => {
                *w = Window { sent, lost, seen: now };
                if lossy {
                    s.avoided.insert(path.clone(), now + AVOID_FOR);
                    eprintln!("link: a direct path lost {:.1}% of its packets: the relay for {} min",
                              wl as f64 * 100.0 / ws as f64, AVOID_FOR.as_secs() / 60);
                }
                lossy
            }
        }
    }
}

impl PathSelector for LossAware {
    fn select(&self, ctx: &PathSelectionContext<'_>) -> PathSelection {
        let now = Instant::now();
        let current = ctx.current();
        let mut data: Vec<PathSelectionData<'_>> = Vec::new();
        let mut cands: Vec<Candidate> = Vec::new();
        for psd in ctx.paths() {
            let Some(stats) = psd.stats() else { continue };
            let path = psd.network_path();
            let kind = path.addr_kind();
            let relay = matches!(kind, AddrKind::Relay);
            let avoided = !relay && self.avoided(path, stats.sent_packets, stats.lost_packets, now);
            cands.push(Candidate { relay, ipv6: matches!(kind, AddrKind::IpV6), rtt: stats.rtt, avoided, current: Some(path) == current });
            data.push(psd);
        }
        let mut sel = PathSelection::none();
        if let Some(i) = choose(&cands) {
            sel.set(&data[i]);
        }
        sel
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(relay: bool, rtt_ms: u64, avoided: bool, current: bool) -> Candidate {
        Candidate { relay, ipv6: false, rtt: Duration::from_millis(rtt_ms), avoided, current }
    }

    #[test]
    fn direct_is_taken_before_the_relay_however_slow_its_round_trip() {
        assert_eq!(choose(&[c(true, 20, false, true), c(false, 80, false, false)]), Some(1));
    }

    #[test]
    fn a_lossy_direct_path_is_left_for_the_relay_and_used_when_there_is_no_relay() {
        assert_eq!(choose(&[c(false, 77, true, true), c(true, 57, false, false)]), Some(1));
        assert_eq!(choose(&[c(false, 77, true, true)]), None, "kept: the only path");
        assert_eq!(choose(&[c(false, 77, true, false)]), Some(0));
    }

    #[test]
    fn a_path_is_kept_until_another_on_its_tier_is_five_ms_quicker() {
        assert_eq!(choose(&[c(false, 50, false, true), c(false, 47, false, false)]), None);
        assert_eq!(choose(&[c(false, 50, false, true), c(false, 45, false, false)]), Some(1));
    }

    #[test]
    fn a_window_is_judged_only_once_full_and_lossy_from_one_percent() {
        assert_eq!(judge(399, 50), None);
        assert_eq!(judge(400, 3), Some(false));
        assert_eq!(judge(400, 4), Some(true));
        assert_eq!(judge(10_000, 99), Some(false));
    }
}
