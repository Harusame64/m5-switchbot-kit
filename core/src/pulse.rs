//! Turns a plug ON for a set time. Every ON that we are responsible for turning off has a time limit.
//!
//! - The exception is `switch_on`: it only sends ON, like a person pressing the button. We take no responsibility for it
//!   (not in `holds()`, not turned off by time; for lights and such that may stay on)
//!
//! - After an ON, sends OFF when the time is up and keeps going until the plug is confirmed off
//! - `holds()` returns the plug we are responsible for turning off. The caller stores it **before sending**
//!   and passes it to `Pulse::new` after a restart. Even if we restart midway, the first thing we do is turn it OFF
//! - If a person turns it off during the ON, we stop there. Once our ON is over, we leave a person's ON alone
//! - An ON can be extended (`extend`). If nobody keeps extending it, it times out: "turn off when we lose contact"
//! - A plug we did not turn on can be turned OFF too (`off`). Keeps going until it is confirmed off

use crate::Mac;

pub const MIN_ON_S: u16 = 10;
pub const MAX_ON_S: u16 = 3600;

/// How many seconds to stay ON. Cannot be made out of range
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct OnTime(u16);

impl OnTime {
    pub const fn from_secs(s: u16) -> Option<Self> {
        if s >= MIN_ON_S && s <= MAX_ON_S {
            Some(Self(s))
        } else {
            None
        }
    }
    pub fn secs(self) -> u16 {
        self.0
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Act {
    On(Mac),
    Off(Mac),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    /// Sending ON (the plug has not said "done" yet)
    Starting(Mac),
    /// ON (the plug said "done")
    On(Mac),
    /// Sending OFF and confirming that it is off
    Stopping(Mac),
}

/// Current state read from advertisements
#[derive(Debug, Clone, Copy)]
pub struct Seen {
    pub on: bool,
    pub at: u32,
}

const START_TRIES: u8 = 3;
const RETRY_S: u32 = 5;
const SLOW_RETRY_S: u32 = 20;
/// After this many failures, a plug that is not even heard (unplugged and put away?) is tried only every FAR_RETRY_S
const FAR_TRIES: u8 = 40;
const FAR_RETRY_S: u32 = 300;
/// An advertisement right after sending may still carry the old state
pub const SETTLE_S: u32 = 3;
/// If it said "off" but still advertises ON, wait this long before sending again
const CONFIRM_S: u32 = 10;
/// If no advertisement arrives, trust the plug's reply
const TRUST_S: u32 = 60;
/// If it keeps saying "off" yet is ON, a person is turning it back on. Do not fight
const MAX_OFF_ACKS: u8 = 3;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum State {
    Idle,
    Starting { plug: Mac, on: OnTime, tries: u8, retry_at: u32 },
    On { plug: Mac, since: u32, on: OnTime },
    Stopping { plug: Mac, tries: u8, acks: u8, acked_at: Option<u32>, retry_at: u32 },
    /// An ON that is only sent (`switch_on`). Over as soon as the plug says "done"
    Switching { plug: Mac, tries: u8, retry_at: u32 },
}

pub struct Pulse {
    state: State,
    ended_at: u32,
    ended_by_person: bool,
    answered: bool,
}

impl Pulse {
    /// `held`: the plug we had not confirmed off when we last stopped
    pub fn new(held: Option<Mac>, now: u32) -> Self {
        Self { state: held.map_or(State::Idle, |plug| Self::stopping(plug, now)), ended_at: now, ended_by_person: false, answered: false }
    }

    fn stopping(plug: Mac, now: u32) -> State {
        State::Stopping { plug, tries: 0, acks: 0, acked_at: None, retry_at: now }
    }

    pub fn is_idle(&self) -> bool {
        self.state == State::Idle
    }

    /// What we are doing now (for display, and for the app to see whether its order was carried out)
    pub fn phase(&self) -> Phase {
        match self.state {
            State::Idle => Phase::Idle,
            State::Starting { plug, .. } | State::Switching { plug, .. } => Phase::Starting(plug),
            State::On { plug, .. } => Phase::On(plug),
            State::Stopping { plug, .. } => Phase::Stopping(plug),
        }
    }

    /// Whether an OFF has been sent before
    pub fn is_retry(&self) -> bool {
        matches!(self.state, State::Stopping { tries, acks, .. } if tries > 0 || acks > 0)
    }

    /// When the last one ended (booting counts as "ended")
    pub fn ended_at(&self) -> u32 {
        self.ended_at
    }

    /// Whether the last one ended because the plug was turned off by hand or in the app
    pub fn ended_by_person(&self) -> bool {
        self.ended_by_person
    }

    /// Whether the plug said "done" to the last ON
    pub fn answered(&self) -> bool {
        self.answered
    }

    pub fn holds(&self) -> Option<Mac> {
        match self.state {
            State::Idle | State::Switching { .. } => None,
            State::Starting { plug, .. } | State::On { plug, .. } | State::Stopping { plug, .. } => Some(plug),
        }
    }

    /// Seconds left (only while ON)
    pub fn remaining(&self, now: u32) -> Option<u32> {
        match self.state {
            State::On { since, on, .. } => Some(u32::from(on.0).saturating_sub(now.saturating_sub(since))),
            _ => None,
        }
    }

    /// Refuses (false) while busy
    pub fn start(&mut self, plug: Mac, on: OnTime, now: u32) -> bool {
        let idle = self.is_idle();
        if idle {
            self.answered = false;
            self.state = State::Starting { plug, on, tries: 0, retry_at: now };
        }
        idle
    }

    /// An ON that is only sent (no time limit, no responsibility to turn it off). Takes over an ON for a set time, but
    /// refuses (false) while turning off or already switching. Gives up after a few unanswered tries (it may have turned on, but we treat that like a person's ON)
    pub fn switch_on(&mut self, plug: Mac, now: u32) -> bool {
        let free = match self.state {
            State::Idle => true,
            State::Starting { plug: p, .. } | State::On { plug: p, .. } => p == plug,
            State::Stopping { .. } | State::Switching { .. } => false,
        };
        if free {
            self.answered = false;
            self.state = State::Switching { plug, tries: 0, retry_at: now };
        }
        free
    }

    /// Makes the time left on the same plug's ON at least `on` from now (never shorter). False if not ON or another plug
    pub fn extend(&mut self, plug: Mac, on: OnTime, now: u32) -> bool {
        match &mut self.state {
            State::Starting { plug: p, on: o, .. } if *p == plug => {
                *o = (*o).max(on);
                true
            }
            State::On { plug: p, since, on: o } if *p == plug => {
                let left = u32::from(o.0).saturating_sub(now.saturating_sub(*since));
                if left == 0 {
                    return false; // time is already up; the next `due` turns it off
                }
                if u32::from(on.0) > left {
                    (*since, *o) = (now, on);
                }
                true
            }
            _ => false,
        }
    }

    /// Makes the time left on the same plug's ON exactly `on` from now (may shorten). False if not ON or another plug
    pub fn set_left(&mut self, plug: Mac, on: OnTime, now: u32) -> bool {
        match &mut self.state {
            State::Starting { plug: p, on: o, .. } if *p == plug => {
                *o = on;
                true
            }
            State::On { plug: p, since, on: o } if *p == plug => {
                if now.saturating_sub(*since) >= u32::from(o.0) {
                    return false; // time is already up; the next `due` turns it off
                }
                (*since, *o) = (now, on);
                true
            }
            _ => false,
        }
    }

    /// Turns this plug OFF, even if we did not turn it on. Keeps going until it is confirmed off.
    /// False while busy with another plug
    pub fn off(&mut self, plug: Mac, now: u32) -> bool {
        match self.state {
            State::Idle => {
                self.state = Self::stopping(plug, now);
                true
            }
            State::Starting { plug: p, .. } | State::On { plug: p, .. } | State::Switching { plug: p, .. }
                if p == plug =>
            {
                self.stop(now);
                true
            }
            State::Stopping { plug: p, .. } => p == plug,
            _ => false,
        }
    }

    /// End it right now
    pub fn stop(&mut self, now: u32) {
        if let State::Starting { plug, .. } | State::On { plug, .. } | State::Switching { plug, .. } = self.state {
            self.state = Self::stopping(plug, now);
        }
    }

    /// Stops trying to turn it OFF (it was put away). False if we are not turning it off
    pub fn give_up(&mut self, now: u32) -> bool {
        let stopping = matches!(self.state, State::Stopping { .. });
        if stopping {
            self.finish(now);
        }
        stopping
    }

    /// Cancels an ON that has never been sent (when the responsibility to turn it off could not be stored)
    pub fn abandon(&mut self, now: u32) {
        if matches!(self.state, State::Starting { tries: 0, .. }) {
            self.finish(now);
        }
    }

    fn finish(&mut self, now: u32) {
        self.state = State::Idle;
        self.ended_at = now;
        self.ended_by_person = false;
    }

    /// What to send now. If this returns Some, send it and call `sent`
    pub fn due(&mut self, seen: Option<Seen>, now: u32) -> Option<Act> {
        if let State::On { plug, since, on } = self.state {
            if now.saturating_sub(since) >= u32::from(on.0) {
                self.state = Self::stopping(plug, now);
            } else if seen.is_some_and(|s| !s.on && s.at >= since + SETTLE_S) {
                self.finish(now);
                self.ended_by_person = true;
            }
        }
        match self.state {
            State::Idle | State::On { .. } => None,
            State::Starting { plug, retry_at, .. } | State::Switching { plug, retry_at, .. } => {
                (now >= retry_at).then_some(Act::On(plug))
            }
            State::Stopping { plug, tries, acks, acked_at, retry_at } => {
                if let Some(at) = acked_at {
                    let after = seen.filter(|s| s.at >= at + SETTLE_S);
                    let off = match after {
                        Some(s) => !s.on || acks >= MAX_OFF_ACKS,
                        None => now >= at + TRUST_S,
                    };
                    if off {
                        self.finish(now);
                        return None;
                    }
                    return (after.is_some() && now >= at + CONFIRM_S).then_some(Act::Off(plug));
                }
                let far = tries >= FAR_TRIES && seen.is_none();
                let wait = if far { FAR_RETRY_S - SLOW_RETRY_S } else { 0 };
                (now >= retry_at + wait).then_some(Act::Off(plug))
            }
        }
    }

    /// Result of sending. `ok` means the plug said "done".
    /// `stop` may be called while sending, so a result whose `act` does not match the current state is dropped
    /// (counting a successful ON as "it is off" would leave the plug on)
    pub fn sent(&mut self, act: Act, ok: bool, now: u32) {
        match &mut self.state {
            State::Starting { .. } if !matches!(act, Act::On(_)) => {}
            State::Stopping { .. } if !matches!(act, Act::Off(_)) => {}
            State::Switching { .. } if !matches!(act, Act::On(_)) => {}
            State::Switching { tries, retry_at, .. } => {
                *tries += 1;
                *retry_at = now + RETRY_S;
                if ok || *tries >= START_TRIES {
                    self.answered = ok;
                    self.finish(now);
                }
            }
            State::Starting { plug, on, tries, retry_at } => {
                if ok {
                    self.answered = true;
                    self.state = State::On { plug: *plug, since: now, on: *on };
                    return;
                }
                *tries += 1;
                *retry_at = now + RETRY_S;
                if *tries >= START_TRIES {
                    // Perhaps only the reply was lost and it did turn on. Turn it off and finish
                    self.state = Self::stopping(*plug, now);
                }
            }
            State::Stopping { tries, acks, acked_at, retry_at, .. } => {
                if ok {
                    *acks = acks.saturating_add(1);
                    *acked_at = Some(now);
                } else {
                    *tries = tries.saturating_add(1);
                    *acked_at = None;
                    *retry_at = now + if *tries < 12 { RETRY_S } else { SLOW_RETRY_S };
                }
            }
            State::Idle | State::On { .. } => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: Mac = [7; 6];
    fn secs(s: u16) -> OnTime {
        OnTime::from_secs(s).unwrap()
    }
    fn seen(on: bool, at: u32) -> Option<Seen> {
        Some(Seen { on, at })
    }
    fn running(on: u16) -> Pulse {
        let mut p = Pulse::new(None, 0);
        assert!(p.start(P, secs(on), 0));
        assert_eq!(p.due(None, 0), Some(Act::On(P)));
        p.sent(Act::On(P), true, 0);
        p
    }

    #[test]
    fn on_time_is_bounded() {
        for bad in [0, 9, 3601, u16::MAX] {
            assert_eq!(OnTime::from_secs(bad), None);
        }
    }

    #[test]
    fn turns_off_by_itself_and_confirms() {
        let mut p = running(60);
        assert_eq!(p.due(seen(true, 59), 59), None);
        assert_eq!(p.remaining(59), Some(1));
        assert_eq!(p.due(seen(true, 60), 60), Some(Act::Off(P)));
        p.sent(Act::Off(P), true, 61);
        assert_eq!(p.due(seen(true, 62), 63), None); // stale advertisement right after
        assert_eq!(p.holds(), Some(P));
        assert_eq!(p.due(seen(false, 64), 64), None);
        assert_eq!((p.holds(), p.ended_at()), (None, 64));
        assert_eq!(p.due(seen(true, 100), 100), None); // leave a person's later ON alone
    }

    #[test]
    fn off_is_retried_for_ever() {
        let mut p = running(10);
        let mut sent = 0;
        for t in 10..5000 {
            if p.due(seen(true, t), t) == Some(Act::Off(P)) {
                p.sent(Act::Off(P), false, t);
                sent += 1;
            }
        }
        assert!(sent > 200, "{sent}");
        assert_eq!(p.holds(), Some(P));
    }

    #[test]
    fn failed_start_ends_with_off() {
        let mut p = Pulse::new(None, 0);
        p.start(P, secs(60), 0);
        for t in [0, 5, 10] {
            assert_eq!(p.due(None, t), Some(Act::On(P)));
            p.sent(Act::On(P), false, t);
        }
        assert_eq!(p.due(None, 10), Some(Act::Off(P)));
    }

    #[test]
    fn restart_turns_off_first() {
        let mut p = Pulse::new(Some(P), 0);
        assert!(!p.start(P, secs(60), 0));
        assert_eq!(p.due(None, 0), Some(Act::Off(P)));
    }

    #[test]
    fn person_turning_off_ends_it() {
        let mut p = running(600);
        assert_eq!(p.due(seen(false, 2), 2), None); // a stale advertisement right after does not end it
        assert_eq!(p.holds(), Some(P));
        assert_eq!(p.due(seen(false, 30), 30), None);
        assert!(p.is_idle());
    }

    #[test]
    fn does_not_fight_a_person() {
        let mut p = running(10);
        let mut offs = 0;
        for t in 10..500 {
            if p.due(seen(true, t), t) == Some(Act::Off(P)) {
                p.sent(Act::Off(P), true, t);
                offs += 1;
            }
        }
        assert_eq!(offs, u32::from(MAX_OFF_ACKS));
        assert!(p.is_idle());
    }

    #[test]
    fn silent_plug_is_trusted_after_a_while() {
        let mut p = running(10);
        assert_eq!(p.due(None, 10), Some(Act::Off(P)));
        p.sent(Act::Off(P), true, 10);
        assert_eq!(p.due(None, 69), None);
        assert!(!p.is_idle());
        p.due(None, 70);
        assert!(p.is_idle());
    }

    /// "Turn off now" while ON is being sent. A late success of the ON must not end it: OFF is still sent
    #[test]
    fn stop_while_sending_on() {
        for ok in [true, false] {
            let mut p = Pulse::new(None, 0);
            p.start(P, secs(60), 0);
            assert_eq!(p.due(None, 0), Some(Act::On(P)));
            p.stop(1);
            p.sent(Act::On(P), ok, 2);
            assert_eq!(p.due(None, 2), Some(Act::Off(P)));
            p.sent(Act::Off(P), true, 3);
            assert_eq!(p.due(seen(false, 7), 7), None);
            assert!(p.is_idle());
        }
    }

    #[test]
    fn stop_now() {
        let mut p = running(600);
        p.stop(5);
        assert_eq!(p.due(seen(true, 5), 5), Some(Act::Off(P)));
    }

    #[test]
    fn abandon_only_before_sending() {
        let mut p = Pulse::new(None, 0);
        p.start(P, secs(60), 0);
        p.abandon(1);
        assert!(p.is_idle());
        p.start(P, secs(60), 2);
        p.sent(Act::On(P), false, 2);
        p.abandon(3);
        assert_eq!(p.holds(), Some(P));
    }

    /// However sending and advertisements randomly fail, it always ends unless someone keeps asking for ON
    #[test]
    fn always_ends_whatever_happens() {
        let mut r = 1u32;
        let mut rnd = |n: u32| {
            r = r.wrapping_mul(1_103_515_245).wrapping_add(12345);
            (r >> 16) % n
        };
        for _ in 0..500 {
            let mut p = Pulse::new(None, 0);
            p.start(P, secs(60), 0);
            let (mut real, mut on_for, mut idle_at) = (false, 0, None);
            for t in 0..1000 {
                on_for += u32::from(real);
                let s = (rnd(3) > 0).then_some(Seen { on: real, at: t });
                if let Some(a) = p.due(s, t) {
                    let (does, replies) = (rnd(3) > 0, rnd(3) > 0);
                    if does {
                        real = a == Act::On(P);
                    }
                    if rnd(10) == 0 {
                        p.stop(t);
                    }
                    p.sent(a, does && replies, t);
                }
                if p.is_idle() {
                    idle_at = Some(t);
                    break;
                }
            }
            assert!(idle_at.is_some());
            assert!(!real, "ended while still ON");
            assert!(on_for <= 60 + 120, "{on_for}");
        }
    }

    #[test]
    fn extend_keeps_it_on_and_lapses_without_it() {
        let mut p = running(60);
        assert!(p.extend(P, secs(60), 50));
        assert_eq!(p.remaining(50), Some(60));
        assert_eq!(p.due(seen(true, 100), 100), None);
        assert!(p.extend(P, secs(20), 100)); // 10 left -> 20
        assert_eq!(p.remaining(100), Some(20));
        assert!(p.extend(P, secs(10), 101)); // never shorter
        assert_eq!(p.remaining(101), Some(19));
        assert!(!p.extend([8; 6], secs(60), 101)); // another plug
        assert_eq!(p.due(seen(true, 120), 120), Some(Act::Off(P))); // goes off unless extended
        assert!(!p.extend(P, secs(60), 120)); // cannot be extended once turning off
    }

    #[test]
    fn set_left_shortens_and_lengthens() {
        let mut p = running(900);
        assert!(p.set_left(P, secs(120), 50)); // 850 left -> 120
        assert_eq!(p.remaining(50), Some(120));
        assert!(p.set_left(P, secs(300), 60));
        assert_eq!(p.remaining(60), Some(300));
        assert!(!p.set_left([8; 6], secs(60), 61)); // another plug
        assert_eq!(p.due(seen(true, 360), 360), Some(Act::Off(P)));
        assert!(!p.set_left(P, secs(60), 360)); // cannot be changed once turning off
        let mut p = running(60);
        assert!(!p.set_left(P, secs(60), 60)); // time is up (before `due`)
        assert!(!p.extend(P, secs(60), 60));
    }

    #[test]
    fn extend_while_starting() {
        let mut p = Pulse::new(None, 0);
        assert!(p.start(P, secs(10), 0));
        assert!(p.extend(P, secs(30), 1));
        assert_eq!(p.due(None, 1), Some(Act::On(P)));
        p.sent(Act::On(P), true, 2);
        assert_eq!(p.remaining(2), Some(30));
    }

    #[test]
    fn off_a_plug_it_did_not_turn_on() {
        let mut p = Pulse::new(None, 0);
        assert!(p.off(P, 5));
        assert_eq!(p.holds(), Some(P));
        assert_eq!(p.due(seen(true, 5), 5), Some(Act::Off(P)));
        p.sent(Act::Off(P), true, 6);
        assert_eq!(p.due(seen(false, 10), 10), None);
        assert!(p.is_idle());
        // While busy: stops the same plug, refuses another one
        let mut p = running(60);
        assert!(!p.off([8; 6], 1));
        assert!(p.off(P, 1));
        assert_eq!(p.due(None, 1), Some(Act::Off(P)));
        assert!(p.off(P, 2));
    }

    #[test]
    fn switch_on_sends_once_and_holds_nothing() {
        let mut p = Pulse::new(None, 0);
        assert!(p.switch_on(P, 0));
        assert_eq!(p.holds(), None);
        assert_eq!(p.phase(), Phase::Starting(P));
        assert!(!p.start(P, secs(60), 0));
        assert_eq!(p.due(None, 0), Some(Act::On(P)));
        p.sent(Act::On(P), true, 1);
        assert!(p.is_idle());
        // Never turned off by time
        assert_eq!(p.due(seen(true, 5000), 5000), None);
    }

    #[test]
    fn switch_on_gives_up_without_off() {
        let mut p = Pulse::new(None, 0);
        assert!(p.switch_on(P, 0));
        let mut now = 0;
        for _ in 0..START_TRIES {
            assert_eq!(p.due(None, now), Some(Act::On(P)));
            p.sent(Act::On(P), false, now);
            now += RETRY_S;
        }
        assert!(p.is_idle());
        assert_eq!(p.due(None, now), None);
    }

    #[test]
    fn switch_on_can_be_cancelled_into_off() {
        let mut p = Pulse::new(None, 0);
        assert!(p.switch_on(P, 0));
        p.stop(1);
        assert_eq!(p.phase(), Phase::Stopping(P));
        assert_eq!(p.holds(), Some(P));
        assert_eq!(p.due(None, 1), Some(Act::Off(P)));
        // A success of the ON being sent is dropped if it was stopped meanwhile
        p.sent(Act::On(P), true, 2);
        assert_eq!(p.phase(), Phase::Stopping(P));
    }
}
