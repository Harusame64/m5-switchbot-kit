//! Turns orders from AWS into requests to the base (ON, extend, stop, OFF).
//!
//! - Each order, identified by its number, is carried out once. `done_id` reports the number back to AWS
//! - For an ON without a length, ask the base for `LEASE_S` of ON and extend it whenever AWS replies.
//!   If we lose AWS we stop extending, so the base times it out (the Arduino version's "OFF after 15 minutes of silence")
//! - An ON with a length lasts exactly that long and is never extended
//! - If a person turns it off afterwards, do not turn it back on until the next order (only extend while still ON)
//! - Never act on old orders. An ON with a length is not started late (it would overlap the next order)
use sbl_core::pulse::{OnTime, Phase, Seen};
use sbl_core::Mac;

use crate::wire::Order;

/// How long to lease an ON without a length at a time
pub const LEASE_S: u16 = 15 * 60;
/// Never act on an order older than this
pub const MAX_AGE_S: u32 = 600;
/// Do not start an ON with a length if it is later than this
pub const PULSE_LATE_S: u32 = 120;
/// Do not trust advertisements older than this
const SEEN_S: u32 = 30;

/// A request to the base. All but `Extend` (extending the same order) may be refused, so report back with `accepted`.
/// `Extend` is refused only on timeout or when a person turned it off, so do not turn it on again
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cmd {
    Start(OnTime),
    Extend(OnTime),
    /// Make the time left on the ON exactly this from now (a new ON order arrived during a running ON)
    Set(OnTime),
    Stop,
    Off,
}

#[derive(Debug, Clone, Copy)]
struct Current {
    on: bool,
    id: i64,
    on_for: Option<OnTime>,
    /// How old the order was when the reply arrived, and when that was (seconds since boot).
    /// Not converted to an issue time, because after boot there are orders issued before we booted
    age_s: u32,
    got_at: u32,
    acted: bool,
    /// Saw the base carry out the ON on this plug / sending or confirming it
    saw_on: bool,
    saw_busy: bool,
    /// The same order arrived from AWS again (may extend)
    renew: bool,
}

pub struct Follower {
    plug: Mac,
    cur: Option<Current>,
    done_id: i64,
}

impl Follower {
    pub fn new(plug: Mac) -> Self {
        Self { plug, cur: None, done_id: 0 }
    }

    /// Number of the last order carried out. 0 if none
    pub fn done_id(&self) -> i64 {
        self.done_id
    }

    /// A reply came from AWS. Pass None if there is no order or it is for another plug
    pub fn reply(&mut self, order: Option<&Order>, now: u32) {
        let Some(o) = order.filter(|o| o.plug == self.plug) else {
            // No order (forced stop etc.). We do not extend, so an ON ends when its lease runs out
            self.cur = None;
            return;
        };
        if o.id < self.done_id {
            return; // older than the one carried out (numbers are issue times, so they only grow)
        }
        if let Some(c) = &mut self.cur {
            if o.id < c.id {
                return; // an old order arrived out of sequence
            }
            if o.id == c.id {
                // The same order again. AWS recomputes its age for every reply
                (c.age_s, c.got_at, c.renew) = (o.age_s, now, true);
                return;
            }
        }
        let on_for = if o.on && o.on_for_s > 0 {
            // An ON shorter than 10 seconds cannot be made. Use 10 seconds
            OnTime::from_secs(u16::try_from(o.on_for_s.max(10)).unwrap_or(u16::MAX))
        } else {
            None
        };
        self.cur = Some(Current {
            on: o.on,
            id: o.id,
            on_for,
            age_s: o.age_s,
            got_at: now,
            acted: o.id == self.done_id, // withdrawn once, then the same order reappeared
            saw_on: false,
            saw_busy: false,
            renew: false,
        });
    }

    /// Call repeatedly (every few seconds). `phase` is the base's state, `seen` the plug's advertisement
    pub fn tick(&mut self, phase: Phase, seen: Option<Seen>, now: u32) -> Option<Cmd> {
        let plug = self.plug;
        let c = self.cur.as_mut()?;
        match phase {
            Phase::On(p) if p == plug => c.saw_on = true,
            Phase::Starting(p) | Phase::Stopping(p) if p == plug => c.saw_busy = true,
            _ => {}
        }
        let seen = seen.filter(|s| now.saturating_sub(s.at) <= SEEN_S);
        let lease = OnTime::from_secs(LEASE_S)?;
        let age = c.age_s.saturating_add(now.saturating_sub(c.got_at));

        if c.acted {
            if self.done_id != c.id {
                let fulfilled = if c.on {
                    c.saw_on
                } else {
                    phase == Phase::Idle && (c.saw_busy || seen.is_some_and(|s| !s.on))
                };
                if fulfilled {
                    self.done_id = c.id;
                } else if c.on && phase == Phase::Idle && c.saw_busy {
                    // The base gave up on the ON and turned it off. Try again
                    (c.acted, c.saw_busy) = (false, false);
                }
            }
            if c.acted {
                let renew = core::mem::take(&mut c.renew);
                let lasting = c.on && c.on_for.is_none() && phase == Phase::On(plug);
                // Do not extend while the main Lambda is down and the gateway keeps returning an old order
                let fresh = age <= MAX_AGE_S;
                return (renew && lasting && fresh).then_some(Cmd::Extend(lease));
            }
        }

        if age > MAX_AGE_S || (c.on_for.is_some() && age > PULSE_LATE_S) {
            return None;
        }
        if c.on {
            let on = c.on_for.unwrap_or(lease);
            match phase {
                // The previous ON is still running. With a length, set the time left to it (may shorten)
                Phase::On(p) if p == plug => {
                    c.acted = true;
                    Some(Cmd::Set(on))
                }
                Phase::Idle => Some(Cmd::Start(on)),
                _ => None, // turning off, for instance; wait for it to finish
            }
        } else {
            match phase {
                Phase::On(p) | Phase::Starting(p) if p == plug => {
                    c.acted = true;
                    Some(Cmd::Stop)
                }
                Phase::Stopping(p) if p == plug => {
                    c.acted = true;
                    None
                }
                Phase::Idle if seen.is_some_and(|s| !s.on) => {
                    // Already off. Count it as done without sending
                    c.acted = true;
                    self.done_id = c.id;
                    None
                }
                Phase::Idle => Some(Cmd::Off),
                _ => None,
            }
        }
    }

    /// Whether the base accepted the request returned by `tick` (other than `Extend`).
    /// What was seen before the request does not count as proof. If refused, the next `tick` tries again
    pub fn accepted(&mut self, ok: bool) {
        if let Some(c) = &mut self.cur {
            (c.acted, c.saw_on, c.saw_busy) = (ok, false, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Mac = [7; 6];
    fn order(on: bool, id: i64, age_s: u32, on_for_s: u32) -> Order {
        Order { plug: P, on, id, age_s, on_for_s }
    }
    fn seen(on: bool, at: u32) -> Option<Seen> {
        Some(Seen { on, at })
    }
    fn secs(s: u16) -> OnTime {
        OnTime::from_secs(s).unwrap()
    }
    const LEASE: Cmd = Cmd::Extend(match OnTime::from_secs(LEASE_S) {
        Some(t) => t,
        None => panic!(),
    });

    #[test]
    fn on_is_leased_and_renewed_only_by_replies() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 5, 0)), 10);
        assert_eq!(f.tick(Phase::Idle, None, 10), Some(Cmd::Start(secs(LEASE_S))));
        f.accepted(true);
        assert_eq!(f.tick(Phase::Starting(P), None, 11), None);
        assert_eq!(f.done_id(), 0);
        assert_eq!(f.tick(Phase::On(P), seen(true, 12), 12), None);
        assert_eq!(f.done_id(), 100);
        // Extends once each time the same order arrives again
        f.reply(Some(&order(true, 100, 65, 0)), 70);
        assert_eq!(f.tick(Phase::On(P), None, 70), Some(LEASE));
        assert_eq!(f.tick(Phase::On(P), None, 72), None);
        // No reply, no extension (the base times it out)
        for t in 73..2000 {
            assert_eq!(f.tick(Phase::On(P), None, t), None);
        }
    }

    #[test]
    fn person_turned_it_off_is_not_fought() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 0, 0)), 0);
        assert!(f.tick(Phase::Idle, None, 0).is_some());
        f.accepted(true);
        f.tick(Phase::On(P), None, 5);
        assert_eq!(f.done_id(), 100);
        // A person turned it off: the base goes back to Idle. The same order must not turn it on again
        f.reply(Some(&order(true, 100, 60, 0)), 60);
        assert_eq!(f.tick(Phase::Idle, seen(false, 59), 60), None);
        // The next order is followed
        f.reply(Some(&order(true, 400, 0, 0)), 400);
        assert_eq!(f.tick(Phase::Idle, seen(false, 399), 400), Some(Cmd::Start(secs(LEASE_S))));
    }

    #[test]
    fn short_on_is_not_renewed() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 3, 120)), 3);
        assert_eq!(f.tick(Phase::Idle, None, 3), Some(Cmd::Start(secs(120))));
        f.accepted(true);
        f.tick(Phase::On(P), None, 5);
        assert_eq!(f.done_id(), 100);
        f.reply(Some(&order(true, 100, 63, 120)), 63);
        assert_eq!(f.tick(Phase::On(P), None, 63), None);
        assert_eq!(f.tick(Phase::Idle, seen(false, 130), 130), None); // timed out by the base
    }

    #[test]
    fn late_or_old_orders_do_nothing() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 121, 120)), 200);
        assert_eq!(f.tick(Phase::Idle, None, 200), None);
        f.reply(Some(&order(true, 200, 601, 0)), 900);
        assert_eq!(f.tick(Phase::Idle, None, 900), None);
        f.reply(Some(&order(false, 300, 601, 0)), 1000);
        assert_eq!(f.tick(Phase::Idle, seen(true, 1000), 1000), None);
    }

    #[test]
    fn off_order() {
        let mut f = Follower::new(P);
        // If the base turned it on, stop it
        f.reply(Some(&order(false, 100, 0, 0)), 0);
        assert_eq!(f.tick(Phase::On(P), None, 0), Some(Cmd::Stop));
        assert_eq!(f.tick(Phase::Stopping(P), None, 1), None);
        assert_eq!(f.tick(Phase::Idle, seen(false, 8), 8), None);
        assert_eq!(f.done_id(), 100);
        // We did not turn it on but it looks ON (a person, or before a restart): request OFF
        f.reply(Some(&order(false, 200, 0, 0)), 200);
        assert_eq!(f.tick(Phase::Idle, seen(true, 199), 200), Some(Cmd::Off));
        f.accepted(true);
        f.tick(Phase::Stopping(P), None, 201);
        f.tick(Phase::Idle, seen(false, 205), 205);
        assert_eq!(f.done_id(), 200);
        // Already off: nothing is sent
        f.reply(Some(&order(false, 300, 0, 0)), 300);
        assert_eq!(f.tick(Phase::Idle, seen(false, 299), 300), None);
        assert_eq!(f.done_id(), 300);
        // No advertisement: send to be safe
        f.reply(Some(&order(false, 400, 0, 0)), 400);
        assert_eq!(f.tick(Phase::Idle, None, 400), Some(Cmd::Off));
    }

    #[test]
    fn refused_is_retried_and_failed_on_is_retried() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 0, 0)), 0);
        assert!(f.tick(Phase::Idle, None, 0).is_some());
        f.accepted(false); // the base was busy with a manual ON
        assert_eq!(f.tick(Phase::On([8; 6]), None, 1), None);
        assert_eq!(f.tick(Phase::Idle, None, 2), Some(Cmd::Start(secs(LEASE_S))));
        f.accepted(true);
        // The base gave up on the ON and turned it off
        f.tick(Phase::Starting(P), None, 3);
        f.tick(Phase::Stopping(P), None, 20);
        assert_eq!(f.tick(Phase::Idle, None, 25), Some(Cmd::Start(secs(LEASE_S))));
        assert_eq!(f.done_id(), 0);
    }

    #[test]
    fn stale_or_foreign_orders() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 200, 0, 0)), 0);
        f.reply(Some(&order(false, 100, 0, 0)), 1); // old
        assert_eq!(f.tick(Phase::Idle, None, 1), Some(Cmd::Start(secs(LEASE_S))));
        let other = Order { plug: [8; 6], ..order(true, 300, 0, 0) };
        f.reply(Some(&other), 2); // another plug = no order
        assert_eq!(f.tick(Phase::Idle, None, 2), None);
    }

    #[test]
    fn order_older_than_done_is_ignored_after_a_gap() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 200, 0, 0)), 0);
        assert_eq!(f.tick(Phase::Idle, None, 0), Some(Cmd::Start(secs(LEASE_S))));
        f.accepted(true);
        f.tick(Phase::On(P), None, 1);
        assert_eq!(f.done_id(), 200);
        f.reply(None, 2); // a reply without an order in between
        f.reply(Some(&order(false, 100, 0, 0)), 3); // older than the one carried out
        assert_eq!(f.tick(Phase::On(P), None, 3), None);
    }

    #[test]
    fn new_on_while_on_extends() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 0, 0)), 0);
        f.tick(Phase::Idle, None, 0);
        f.accepted(true);
        f.tick(Phase::On(P), None, 5);
        f.reply(Some(&order(true, 400, 0, 0)), 300);
        assert_eq!(f.tick(Phase::On(P), None, 300), Some(Cmd::Set(secs(LEASE_S))));
        f.accepted(true);
        f.tick(Phase::On(P), None, 302);
        assert_eq!(f.done_id(), 400);
    }

    #[test]
    fn refused_set_is_retried_not_reported() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 0, 0)), 0);
        f.tick(Phase::Idle, None, 0);
        f.accepted(true);
        f.tick(Phase::On(P), None, 5);
        f.reply(Some(&order(true, 400, 0, 0)), 300);
        assert_eq!(f.tick(Phase::On(P), None, 300), Some(Cmd::Set(secs(LEASE_S))));
        f.accepted(false); // time ran out meanwhile and it is turning off
        assert_eq!(f.tick(Phase::Stopping(P), None, 301), None);
        assert_eq!(f.done_id(), 100);
        assert_eq!(f.tick(Phase::Idle, None, 305), Some(Cmd::Start(secs(LEASE_S))));
    }

    #[test]
    fn stale_repeated_order_is_not_renewed() {
        // The main Lambda is down and the gateway keeps returning the same order, only older
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 5, 0)), 1000);
        f.tick(Phase::Idle, None, 1000);
        f.accepted(true);
        f.tick(Phase::On(P), None, 1002);
        f.reply(Some(&order(true, 100, 300, 0)), 1300);
        assert_eq!(f.tick(Phase::On(P), None, 1300), Some(LEASE)); // still fresh
        f.reply(Some(&order(true, 100, 660, 0)), 1660);
        assert_eq!(f.tick(Phase::On(P), None, 1660), None); // too old, not extended
    }

    #[test]
    fn old_order_right_after_boot_does_nothing() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 3600, 0)), 25); // 25 seconds after boot, an order from an hour ago
        assert_eq!(f.tick(Phase::Idle, None, 25), None);
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 200, 120)), 25); // a 120-second ON from 200 seconds ago
        assert_eq!(f.tick(Phase::Idle, None, 25), None);
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 500, 0)), 25);
        assert_eq!(f.tick(Phase::Idle, None, 25), Some(Cmd::Start(secs(LEASE_S))));
        assert_eq!(f.tick(Phase::Idle, None, 130), None, "the age keeps growing after arrival");
    }

    #[test]
    fn short_on_during_lease_shortens_it() {
        let mut f = Follower::new(P);
        f.reply(Some(&order(true, 100, 0, 0)), 0);
        f.tick(Phase::Idle, None, 0);
        f.accepted(true);
        f.tick(Phase::On(P), None, 5);
        f.reply(Some(&order(true, 400, 0, 120)), 300);
        assert_eq!(f.tick(Phase::On(P), None, 300), Some(Cmd::Set(secs(120))));
    }
}
