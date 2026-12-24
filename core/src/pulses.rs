//! Several plugs at once: one [`Pulse`] per plug, and which one to send to next (BLE connects to one at a time).
//!
//! `holds()` lists the plugs we are responsible for turning off. The caller stores the list **before sending** and passes
//! it to [`Pulses::new`] after a restart.

use crate::limit::{Hour, GAP_S, MAX_PER_HOUR};
use crate::pulse::{Act, OnTime, Phase, Pulse, Seen, SETTLE_S};
use crate::Mac;

/// An advertisement older than this says nothing about now
pub const FRESH_S: u32 = 30;
/// A plug not heard for this long may be given up
pub const GONE_S: u32 = 60;
/// A plug that keeps failing to turn off is passed over at most this many times in a row
const MAX_PASSED: u8 = 3;

/// The plugs we have to turn off, in order (so equal lists are equal)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Held<const N: usize> {
    macs: [Mac; N],
    len: usize,
}

impl<const N: usize> Held<N> {
    pub const NONE: Self = Self { macs: [[0; 6]; N], len: 0 };

    /// `None` if this is not a list. One plug is stored the way it was when there was only one
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        if !b.len().is_multiple_of(6) || b.len() / 6 > N {
            return None;
        }
        Some(b.chunks_exact(6).filter_map(|m| Mac::try_from(m).ok()).collect())
    }
    pub fn as_bytes(&self) -> &[u8] {
        self.macs[..self.len].as_flattened()
    }
    pub fn iter(&self) -> impl Iterator<Item = Mac> + '_ {
        self.macs[..self.len].iter().copied()
    }
    pub fn contains(&self, mac: Mac) -> bool {
        self.macs[..self.len].contains(&mac)
    }
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }
}

impl<const N: usize> FromIterator<Mac> for Held<N> {
    /// Drops doubles, and anything beyond N
    fn from_iter<T: IntoIterator<Item = Mac>>(iter: T) -> Self {
        let mut h = Self::NONE;
        for m in iter {
            if h.len < N && !h.contains(m) {
                h.macs[h.len] = m;
                h.len += 1;
            }
        }
        h.macs[..h.len].sort_unstable();
        h
    }
}

struct Slot {
    mac: Mac,
    pulse: Pulse,
    /// When something was last sent to it
    sent_at: u32,
    /// How many times in a row something else was sent although this one was due
    passed: u8,
    /// The app's own ONs that the plug answered. The others hardly switched it, and a plug that is badly heard for a
    /// while must not be left OFF for the rest of the hour
    autos: Hour,
    /// The ON under way is the app's own
    auto: bool,
}

pub struct Pulses<const N: usize> {
    /// A slot stays after its ON has ended (it remembers when), until another plug needs it
    slots: [Option<Slot>; N],
    booted_at: u32,
}

impl<const N: usize> Pulses<N> {
    /// `held`: the plugs we had not confirmed off when we last stopped
    pub fn new(held: &Held<N>, now: u32) -> Self {
        let mut macs = held.iter();
        let slot = |mac| Slot { mac, pulse: Pulse::new(Some(mac), now), sent_at: now, passed: 0, autos: Hour::NONE, auto: false };
        Self { slots: core::array::from_fn(|_| macs.next().map(slot)), booted_at: now }
    }

    fn get(&self, mac: Mac) -> Option<&Pulse> {
        self.slots.iter().flatten().find(|s| s.mac == mac).map(|s| &s.pulse)
    }

    fn get_mut(&mut self, mac: Mac) -> Option<&mut Pulse> {
        self.slots.iter_mut().flatten().find(|s| s.mac == mac).map(|s| &mut s.pulse)
    }

    /// The plug's own slot, a free one, or the one that ended the longest ago. None if all are busy
    fn slot(&mut self, mac: Mac) -> Option<&mut Pulse> {
        let own = self.slots.iter().position(|s| s.as_ref().is_some_and(|s| s.mac == mac));
        let i = own.or_else(|| self.slots.iter().position(Option::is_none)).or_else(|| {
            let idle = self.slots.iter().enumerate().filter_map(|(i, s)| Some((i, s.as_ref()?)));
            let idle = idle.filter(|(_, s)| s.pulse.is_idle());
            idle.min_by_key(|(_, s)| s.pulse.ended_at()).map(|(i, _)| i)
        })?;
        if own.is_none() {
            let pulse = Pulse::new(None, self.booted_at);
            self.slots[i] = Some(Slot { mac, pulse, sent_at: self.booted_at, passed: 0, autos: Hour::NONE, auto: false });
        }
        self.slots[i].as_mut().map(|s| &mut s.pulse)
    }

    /// Whether something can be done with this plug, or all slots are busy with others
    pub fn has_room(&self, mac: Mac) -> bool {
        self.slots.iter().any(|s| s.as_ref().is_none_or(|s| s.mac == mac || s.pulse.is_idle()))
    }

    pub fn is_idle(&self) -> bool {
        self.slots.iter().flatten().all(|s| s.pulse.is_idle())
    }

    pub fn phase(&self, mac: Mac) -> Phase {
        self.get(mac).map_or(Phase::Idle, Pulse::phase)
    }

    /// Seconds left (only while ON for a set time)
    pub fn remaining(&self, mac: Mac, now: u32) -> Option<u32> {
        self.get(mac)?.remaining(now)
    }

    /// When its last ON ended (booting counts as "ended")
    pub fn ended_at(&self, mac: Mac) -> u32 {
        self.get(mac).map_or(self.booted_at, Pulse::ended_at)
    }

    /// See [`Pulse::answered`]
    pub fn answered(&self, mac: Mac) -> bool {
        self.get(mac).is_some_and(Pulse::answered)
    }

    /// See [`Pulse::ended_by_person`]
    pub fn ended_by_person(&self, mac: Mac) -> bool {
        self.get(mac).is_some_and(Pulse::ended_by_person)
    }

    /// The plugs we are responsible for turning off
    pub fn holds(&self) -> Held<N> {
        self.slots.iter().flatten().filter_map(|s| s.pulse.holds()).collect()
    }

    /// ON for a set time, asked for by a person. False if this plug is busy or there is no room
    pub fn start(&mut self, mac: Mac, on: OnTime, now: u32) -> bool {
        self.slot(mac).is_some_and(|p| p.start(mac, on, now)) && self.set_auto(mac, false)
    }

    /// ON for a set time, not asked for by a person. Only if a fresh advertisement says the plug is OFF: one that
    /// arrived after whatever we last did, or an old OFF would turn a person's ON into one with a time limit
    pub fn start_auto(&mut self, mac: Mac, on: OnTime, seen: Option<Seen>, now: u32) -> bool {
        self.is_off(mac, seen, now) && self.start_by_app(mac, on, now)
    }

    /// The same for an app that has looked at the plug itself. Only the limits of [`crate::limit`] apply
    pub fn start_by_app(&mut self, mac: Mac, on: OnTime, now: u32) -> bool {
        self.may_auto(mac, now) && self.start(mac, on, now) && self.set_auto(mac, true)
    }

    /// [`Pulses::switch_on`], not asked for by a person. With the same condition
    pub fn switch_on_auto(&mut self, mac: Mac, seen: Option<Seen>, now: u32) -> bool {
        self.is_off(mac, seen, now) && self.switch_on_by_app(mac, now)
    }

    /// Like [`Pulses::start_by_app`]
    pub fn switch_on_by_app(&mut self, mac: Mac, now: u32) -> bool {
        self.may_auto(mac, now) && self.switch_on(mac, now) && self.set_auto(mac, true)
    }

    /// How often the app turned it ON in the last hour
    pub fn autos(&self, mac: Mac, now: u32) -> u8 {
        self.slots.iter().flatten().find(|s| s.mac == mac).map_or(0, |s| s.autos.count(now))
    }

    /// Whether the last ON is over for long enough. Booting counts as an end
    pub fn rested(&self, mac: Mac, now: u32) -> bool {
        now >= self.ended_at(mac) + GAP_S
    }

    fn may_auto(&self, mac: Mac, now: u32) -> bool {
        self.rested(mac, now) && self.autos(mac, now) < MAX_PER_HOUR
    }

    fn set_auto(&mut self, mac: Mac, auto: bool) -> bool {
        self.slots.iter_mut().flatten().filter(|s| s.mac == mac).for_each(|s| s.auto = auto);
        true
    }

    fn is_off(&self, mac: Mac, seen: Option<Seen>, now: u32) -> bool {
        let settled = self.get(mac).map_or(0, |p| p.ended_at() + SETTLE_S);
        seen.is_some_and(|s| !s.on && now.saturating_sub(s.at) <= FRESH_S && s.at >= settled)
    }

    /// See [`Pulse::switch_on`]
    pub fn switch_on(&mut self, mac: Mac, now: u32) -> bool {
        self.slot(mac).is_some_and(|p| p.switch_on(mac, now)) && self.set_auto(mac, false)
    }

    /// See [`Pulse::extend`]
    pub fn extend(&mut self, mac: Mac, on: OnTime, now: u32) -> bool {
        self.get_mut(mac).is_some_and(|p| p.extend(mac, on, now))
    }

    /// See [`Pulse::set_left`]
    pub fn set_left(&mut self, mac: Mac, on: OnTime, now: u32) -> bool {
        self.get_mut(mac).is_some_and(|p| p.set_left(mac, on, now))
    }

    /// Turns this plug OFF, even if we did not turn it on. False if there is no room
    pub fn off(&mut self, mac: Mac, now: u32) -> bool {
        self.slot(mac).is_some_and(|p| p.off(mac, now))
    }

    /// A person says this plug is not there any more: stops turning it OFF, and frees its place.
    /// False if it is still heard, or if we are not turning it off
    pub fn give_up(&mut self, mac: Mac, seen: Option<Seen>, now: u32) -> bool {
        let gone = seen.is_none_or(|s| now.saturating_sub(s.at) > GONE_S);
        gone && self.get_mut(mac).is_some_and(|p| p.give_up(now))
    }

    /// Ends every ON right now
    pub fn stop_all(&mut self, now: u32) {
        self.slots.iter_mut().flatten().for_each(|s| s.pulse.stop(now));
    }

    /// Cancels the ONs that have never been sent and are not in `stored`
    pub fn abandon_unless(&mut self, stored: &Held<N>, now: u32) {
        let unsafe_ones = self.slots.iter_mut().flatten().filter(|s| !stored.contains(s.mac));
        unsafe_ones.for_each(|s| s.pulse.abandon(now));
    }

    /// The one thing to send now. If this returns Some, send it and call `sent`. In this order:
    /// a first OFF, an ON, an OFF that failed before. Among equals, the plug that has waited the longest.
    /// A failing OFF still gets its turn, or two busy plugs could keep a third one ON
    pub fn due(&mut self, seen: impl Fn(Mac) -> Option<Seen>, now: u32) -> Option<Act> {
        let mut best: Option<(u8, u32, usize, Act)> = None;
        for (i, s) in self.slots.iter_mut().enumerate().filter_map(|(i, s)| Some((i, s.as_mut()?))) {
            let fresh = seen(s.mac).filter(|x| now.saturating_sub(x.at) <= FRESH_S);
            let Some(act) = s.pulse.due(fresh, now) else {
                s.passed = 0;
                continue;
            };
            let rank = match act {
                Act::Off(_) if s.passed >= MAX_PASSED || !s.pulse.is_retry() => 0,
                Act::On(_) => 1,
                Act::Off(_) => 2,
            };
            if best.is_none_or(|(r, at, ..)| (rank, s.sent_at) < (r, at)) {
                best = Some((rank, s.sent_at, i, act));
            }
            s.passed = s.passed.saturating_add(1);
        }
        let (_, _, i, act) = best?;
        if let Some(s) = &mut self.slots[i] {
            s.passed = 0;
        }
        Some(act)
    }

    /// Result of sending
    pub fn sent(&mut self, act: Act, ok: bool, now: u32) {
        let (Act::On(mac) | Act::Off(mac)) = act;
        if let Some(s) = self.slots.iter_mut().flatten().find(|s| s.mac == mac) {
            s.sent_at = now;
            if ok && matches!(act, Act::On(_)) && core::mem::take(&mut s.auto) {
                s.autos.add(now);
            }
            s.pulse.sent(act, ok, now);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Mac = [1; 6];
    const B: Mac = [2; 6];
    const C: Mac = [3; 6];
    const D: Mac = [4; 6];
    type P = Pulses<3>;

    fn secs(s: u16) -> OnTime {
        OnTime::from_secs(s).unwrap()
    }
    fn none(_: Mac) -> Option<Seen> {
        None
    }
    fn new() -> P {
        P::new(&Held::NONE, 0)
    }
    fn held(m: &[Mac]) -> Held<3> {
        m.iter().copied().collect()
    }

    #[test]
    fn held_bytes() {
        assert_eq!(Held::<3>::from_bytes(&A), Some(held(&[A]))); // as stored by the version with one plug
        assert_eq!(held(&[A]).as_bytes(), A);
        assert_eq!(held(&[B, A, B]), held(&[A, B]));
        for h in [Held::NONE, held(&[A]), held(&[C, A, B])] {
            assert_eq!(Held::from_bytes(h.as_bytes()), Some(h));
        }
        assert_eq!(Held::<3>::from_bytes(&[0; 7]), None);
        assert_eq!(Held::<3>::from_bytes(&[0; 24]), None);
    }

    #[test]
    fn a_plug_that_was_put_away_can_be_given_up() {
        let mut p = P::new(&held(&[A, B, C]), 0);
        assert!(!p.has_room(D));
        assert!(!p.give_up(A, Some(Seen { on: true, at: 40 }), 100)); // still there
        assert!(!p.give_up(D, None, 100)); // nothing to give up
        assert_eq!(p.due(none, 100), Some(Act::Off(A)));
        assert!(p.give_up(A, Some(Seen { on: true, at: 39 }), 100));
        p.sent(Act::Off(A), false, 102); // the one that was on its way
        assert_eq!((p.holds(), p.phase(A), p.has_room(D)), (held(&[B, C]), Phase::Idle, true));
        assert!(p.start(D, secs(60), 110));
        p.sent(Act::On(D), true, 110);
        assert!(!p.give_up(D, None, 120)); // its time is not up yet
        assert_eq!(p.holds(), held(&[B, C, D]));
    }

    #[test]
    fn plugs_do_not_disturb_each_other() {
        let mut p = new();
        assert!(p.start(A, secs(60), 0) && p.start(B, secs(100), 0) && !p.start(A, secs(60), 0));
        assert_eq!(p.holds(), held(&[A, B]));
        for m in [A, B] {
            assert_eq!(p.due(none, 0), Some(Act::On(m)));
            p.sent(Act::On(m), true, 0);
        }
        assert_eq!(p.due(none, 59), None);
        assert_eq!((p.remaining(A, 59), p.remaining(B, 59)), (Some(1), Some(41)));
        assert_eq!(p.due(none, 60), Some(Act::Off(A)));
        p.sent(Act::Off(A), true, 60);
        let off = |m| (m == A).then_some(Seen { on: false, at: 64 });
        assert_eq!(p.due(off, 64), None);
        assert_eq!((p.phase(A), p.phase(B)), (Phase::Idle, Phase::On(B)));
        assert_eq!((p.ended_at(A), p.holds()), (64, held(&[B])));
    }

    #[test]
    fn turns_off_everything_held_after_a_restart() {
        let mut p = P::new(&held(&[A, B, C]), 5);
        for m in [A, B, C] {
            assert_eq!(p.due(none, 5), Some(Act::Off(m)));
            p.sent(Act::Off(m), true, 5);
        }
        assert!(!p.start(D, secs(10), 5) && !p.off(D, 5)); // no room
        assert_eq!(p.due(none, 65), None);
        assert!(p.is_idle() && p.start(D, secs(10), 65));
    }

    #[test]
    fn first_off_goes_before_on_before_retries() {
        let mut p = P::new(&held(&[A]), 0);
        assert_eq!(p.due(none, 0), Some(Act::Off(A)));
        p.sent(Act::Off(A), false, 0);
        p.start(B, secs(10), 5);
        p.off(C, 5);
        assert_eq!(p.due(none, 5), Some(Act::Off(C)));
        p.sent(Act::Off(C), true, 5);
        assert_eq!(p.due(none, 5), Some(Act::On(B)));
        p.sent(Act::On(B), true, 5);
        assert_eq!(p.due(none, 5), Some(Act::Off(A)));
    }

    #[test]
    fn a_failing_off_is_not_starved() {
        let mut p = P::new(&held(&[A]), 0);
        p.sent(Act::Off(A), false, 0);
        let mut gap = 0;
        for now in (10..2_000).step_by(3) {
            // B is switched on again and again
            p.switch_on(B, now);
            let act = p.due(|_| Some(Seen { on: true, at: now }), now).unwrap();
            p.sent(act, act != Act::Off(A), now);
            gap = if act == Act::Off(A) { 0 } else { gap + 1 };
            assert!(gap < 12, "{now}");
        }
    }

    #[test]
    fn a_plug_that_is_gone_is_tried_less_often() {
        let tries = |heard: bool| {
            let mut p = P::new(&held(&[A]), 0);
            let seen = |now| move |_| heard.then_some(Seen { on: true, at: now });
            let due = |now: &u32| p.due(seen(*now), *now).map(|a| p.sent(a, false, *now)).is_some();
            (0..7_200).filter(due).count()
        };
        assert!((55..70).contains(&tries(false)), "{}", tries(false));
        assert!(tries(true) > 300);
    }

    #[test]
    fn a_person_takes_over() {
        let mut p = new();
        p.start(A, secs(10), 0);
        p.sent(Act::On(A), true, 0);
        assert!(p.switch_on(A, 5));
        assert!(p.holds().is_empty());
        assert_eq!(p.due(none, 5), Some(Act::On(A)));
        p.sent(Act::On(A), true, 5);
        assert_eq!((p.due(none, 500), p.is_idle()), (None, true)); // stays on
    }

    #[test]
    fn automatic_on_needs_a_fresh_off() {
        let seen = |on, at| Some(Seen { on, at });
        let mut p = new();
        for bad in [None, seen(true, 100), seen(false, 69)] {
            assert!(!p.start_auto(A, secs(10), bad, 100));
        }
        // A person turns it on; the last advertisement is from before that
        assert!(p.switch_on(A, 100));
        assert_eq!(p.due(none, 100), Some(Act::On(A)));
        p.sent(Act::On(A), true, 101);
        assert!(!p.start_auto(A, secs(10), seen(false, 100), 103));
        assert!(!p.start_auto(A, secs(10), seen(false, 103), 103));
        assert!(!p.start_auto(A, secs(10), seen(false, 104), 110)); // really off, but only just
        assert!(p.start_auto(A, secs(10), seen(false, 104), 111));
    }

    #[test]
    fn an_app_that_goes_wild_is_held_back_but_a_person_is_not() {
        let mut p = new();
        let (mut starts, mut last) = (0, 0);
        for now in 0..3600 {
            let off = |m| (m == A).then_some(Seen { on: false, at: now });
            if p.start_auto(A, secs(10), off(A), now) {
                assert!(now >= last + GAP_S);
                starts += 1;
            }
            if p.phase(A) != Phase::Idle {
                last = now;
            }
            if matches!(p.phase(A), Phase::On(_)) {
                p.off(A, now);
            }
            if let Some(act) = p.due(off, now) {
                p.sent(act, true, now);
            }
        }
        assert_eq!((starts, p.autos(A, 3600), p.autos(B, 3600)), (MAX_PER_HOUR, MAX_PER_HOUR, 0));
        let seen = |now| Some(Seen { on: false, at: now });
        assert!(!p.switch_on_auto(A, seen(3650), 3650));
        assert!(p.start_auto(B, secs(10), seen(3650), 3650), "another plug");
        assert!(p.start(A, secs(10), 3650), "a person");
        assert!(p.off(A, 3650));
        assert_eq!(p.autos(A, 3650), MAX_PER_HOUR, "a person's do not count");
        assert!(p.autos(A, 4300) < MAX_PER_HOUR);
        // What the plug never answered does not count
        assert!(p.start_auto(C, secs(10), Some(Seen { on: false, at: 4300 }), 4300));
        p.sent(Act::On(C), false, 4300);
        assert_eq!(p.autos(C, 4300), 0);
        p.sent(Act::On(C), true, 4305);
        assert_eq!(p.autos(C, 4305), 1);
    }

    #[test]
    fn what_could_not_be_stored_is_not_turned_on() {
        let mut p = new();
        p.start(A, secs(10), 0);
        p.sent(Act::On(A), true, 0);
        p.start(B, secs(10), 1);
        p.abandon_unless(&held(&[A]), 1);
        assert_eq!((p.phase(A), p.phase(B)), (Phase::On(A), Phase::Idle));
    }

    /// Plugs, radio, storage and power that fail at random. Whatever happens, an ON of ours is always stored,
    /// and once things work again everything we turned on goes off
    #[test]
    fn never_leaves_a_plug_on() {
        for seed in 1..400u32 {
            let mut r = seed;
            let mut rnd = |n: u32| {
                r ^= r << 13;
                r ^= r >> 17;
                r ^= r << 5;
                r % n
            };
            let macs = [A, B, C, D];
            // What the plug really is, and whether a person turned it on last
            let (mut on, mut by_hand) = ([false; 4], [false; 4]);
            let mut seen = [None::<Seen>; 4];
            let mut stored = Held::<3>::NONE;
            let (mut p, mut now) = (new(), 0);
            for step in 0..1_500 {
                let calm = step > 1_000;
                now += 2 + rnd(3);
                let i = rnd(4) as usize;
                if !calm {
                    match rnd(40) {
                        0..4 => drop(p.start_auto(macs[i], secs(10 + rnd(60) as u16), seen[i], now)),
                        4 => drop(p.start(macs[i], secs(10 + rnd(60) as u16), now)),
                        5 => drop(p.extend(macs[i], secs(10 + rnd(60) as u16), now)),
                        6 => drop(p.off(macs[i], now)),
                        7 => p.stop_all(now),
                        8 => (on[i], by_hand[i]) = (!on[i], !on[i]),
                        9 => (p, seen) = (P::new(&stored, now), [None; 4]), // power cut
                        10 if p.switch_on(macs[i], now) => by_hand[i] = on[i],
                        _ => {}
                    }
                }
                let j = rnd(4) as usize;
                if calm || rnd(3) > 0 {
                    seen[j] = Some(Seen { on: on[j], at: now });
                }
                let act = p.due(|m| seen[macs.iter().position(|&x| x == m).unwrap()], now);
                if p.holds() != stored {
                    if calm || rnd(5) > 0 {
                        stored = p.holds();
                    } else if matches!(act, Some(Act::On(m)) if !stored.contains(m)) {
                        p.abandon_unless(&stored, now);
                        continue;
                    }
                }
                if let Some(act) = act {
                    let (Act::On(m) | Act::Off(m)) = act;
                    let k = macs.iter().position(|&x| x == m).unwrap();
                    // It may arrive, or not; and the reply may be lost
                    let arrives = calm || rnd(3) > 0;
                    if arrives {
                        let want = matches!(act, Act::On(_));
                        // An ON that we do not hold is a person's (`switch_on`)
                        by_hand[k] = want && (on[k] && by_hand[k] || !p.holds().contains(m));
                        on[k] = want;
                    }
                    if !calm && rnd(60) == 0 {
                        (p, seen) = (P::new(&stored, now), [None; 4]); // power cut before the reply
                    } else {
                        p.sent(act, arrives && (calm || rnd(4) > 0), now);
                    }
                }
                for k in 0..4 {
                    assert!(!on[k] || by_hand[k] || stored.contains(macs[k]), "seed {seed} step {step} plug {k}");
                }
            }
            assert!(p.is_idle() && stored.is_empty(), "seed {seed}");
        }
    }
}
