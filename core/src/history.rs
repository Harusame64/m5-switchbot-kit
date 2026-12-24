//! What happened to the plugs and Bots, and why. In memory only.

use crate::Mac;

pub const KEPT: usize = 20;
/// How many plugs are watched for changes made by others: what may be operated (3), and what was taken out of that while it still had to be turned off (3)
const WATCHED: usize = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    On,
    Off,
    Pressed,
    /// No longer trying to turn it OFF
    GivenUp,
    /// The app wanted to turn it ON or press it, but had done so too often in the last hour
    Limited,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Why {
    /// The app's own decision
    Rule,
    Page,
    Button,
    /// Its time was up
    Time,
    /// We stopped while it was ON
    Restart,
    /// Taken out of what may be operated
    Removed,
    /// Not by us: by hand, the SwitchBot app, ...
    Elsewhere,
}

impl What {
    pub fn name(self) -> &'static str {
        match self {
            Self::On => "on",
            Self::Off => "off",
            Self::Pressed => "pressed",
            Self::GivenUp => "givenup",
            Self::Limited => "limited",
        }
    }
}

impl Why {
    pub fn name(self) -> &'static str {
        match self {
            Self::Rule => "rule",
            Self::Page => "page",
            Self::Button => "button",
            Self::Time => "time",
            Self::Restart => "restart",
            Self::Removed => "removed",
            Self::Elsewhere => "elsewhere",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Entry {
    /// Seconds since boot
    pub at: u32,
    pub mac: Mac,
    pub what: What,
    pub why: Why,
}

#[derive(Clone, Copy)]
struct Watch {
    mac: Mac,
    /// None = not known yet
    on: Option<bool>,
    /// Ignore advertisements up to here: they may be older than what we sent
    from: u32,
    /// Why the next ON / OFF of ours happens
    why_on: Option<Why>,
    why_off: Option<Why>,
}

pub struct History {
    /// The newest first
    entries: [Option<Entry>; KEPT],
    /// How many there ever were
    count: u32,
    watched: [Option<Watch>; WATCHED],
    why_press: Why,
}

impl Default for History {
    fn default() -> Self {
        Self::new()
    }
}

impl History {
    pub const fn new() -> Self {
        Self { entries: [None; KEPT], count: 0, watched: [None; WATCHED], why_press: Why::Page }
    }

    pub fn iter(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().flatten()
    }

    /// Each with its number, counted from 1. For telling them on: the time will not do, since a change made by others
    /// is entered a little later than it happened
    pub fn numbered(&self) -> impl Iterator<Item = (u32, &Entry)> {
        self.iter().zip(0..).map(|(e, i)| (self.count.wrapping_sub(i), e))
    }

    pub fn last(&self, mac: Mac) -> Option<&Entry> {
        self.iter().find(|e| e.mac == mac)
    }

    /// The plugs to watch. Forgets the others
    pub fn watch(&mut self, plugs: impl Iterator<Item = Mac>) {
        let old = self.watched;
        self.watched = [None; WATCHED];
        for (slot, mac) in self.watched.iter_mut().zip(plugs) {
            let known = old.iter().flatten().find(|w| w.mac == mac).copied();
            *slot = known.or(Some(Watch { mac, on: None, from: 0, why_on: None, why_off: None }));
        }
    }

    fn of(&mut self, mac: Mac) -> Option<&mut Watch> {
        self.watched.iter_mut().flatten().find(|w| w.mac == mac)
    }

    /// Why this plug is about to be turned ON or OFF by us. Call when asking for it
    pub fn because(&mut self, mac: Mac, what: What, why: Why) {
        if what == What::Pressed {
            self.why_press = why;
            return;
        }
        // One just taken into what may be operated is not watched yet. One just taken out is not any more, but the OFF that
        // follows belongs here. Until then its advertisements do not count: the last one may be from before we turned it ON
        if self.of(mac).is_none() {
            let from = if what == What::Off { u32::MAX } else { 0 };
            if let Some(free) = self.watched.iter_mut().find(|w| w.is_none()) {
                *free = Some(Watch { mac, on: None, from, why_on: None, why_off: None });
            }
        }
        if let Some(w) = self.of(mac) {
            if what == What::On {
                // The reason for an OFF that was already over does not belong to the next one
                (w.why_on, w.why_off) = (Some(why), None);
            } else {
                w.why_off = Some(why);
            }
        }
    }

    /// Whether a person asked us for the OFF that is under way
    pub fn asked_off(&self, mac: Mac) -> bool {
        let w = self.watched.iter().flatten().find(|w| w.mac == mac);
        w.is_some_and(|w| matches!(w.why_off, Some(Why::Page | Why::Button)))
    }

    /// We turned it ON or OFF, or pressed it. An OFF that was sent once more is not another event
    pub fn done(&mut self, mac: Mac, what: What, now: u32, settle: u32) {
        let why = if what == What::Pressed {
            self.why_press
        } else {
            let on = what == What::On;
            let Some(w) = self.of(mac) else { return };
            // An OFF without a reason is the end of a timed ON
            let why = if on { w.why_on.take().unwrap_or(Why::Rule) } else { w.why_off.take().unwrap_or(Why::Time) };
            if !on {
                w.why_on = None;
            }
            w.from = now + settle;
            if w.on.replace(on) == Some(on) {
                return;
            }
            why
        };
        self.add(Entry { at: now, mac, what, why });
    }

    /// A person had us stop turning it OFF. What it does from now on is not ours
    pub fn gave_up(&mut self, mac: Mac, now: u32) {
        if let Some(w) = self.of(mac) {
            (w.on, w.from, w.why_on, w.why_off) = (None, now, None, None);
        }
        self.add(Entry { at: now, mac, what: What::GivenUp, why: Why::Page });
    }

    /// The app was held back. Entered once, until something else happens with it
    pub fn limited(&mut self, mac: Mac, now: u32) {
        if self.last(mac).is_none_or(|e| e.what != What::Limited) {
            self.add(Entry { at: now, mac, what: What::Limited, why: Why::Rule });
        }
    }

    /// An advertisement of a plug, received at `at`. If it changed and we did not do it, someone else did
    pub fn seen(&mut self, mac: Mac, on: bool, at: u32) {
        let Some(w) = self.of(mac) else { return };
        if at < w.from {
            return;
        }
        let changed = w.on.replace(on).is_some_and(|was| was != on);
        if changed {
            self.add(Entry { at, mac, what: if on { What::On } else { What::Off }, why: Why::Elsewhere });
        }
    }

    fn add(&mut self, e: Entry) {
        self.entries.rotate_right(1);
        self.entries[0] = Some(e);
        self.count = self.count.wrapping_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Mac = [1; 6];
    const B: Mac = [2; 6];
    const SETTLE: u32 = 5;

    fn new() -> History {
        let mut h = History::new();
        h.watch([A, B].into_iter());
        h
    }
    fn all(h: &History) -> Vec<(u32, Mac, What, Why)> {
        h.iter().map(|e| (e.at, e.mac, e.what, e.why)).collect()
    }

    #[test]
    fn numbers_go_on_and_do_not_depend_on_the_time() {
        let mut h = new();
        h.seen(A, false, 1);
        h.done(B, What::On, 60, SETTLE);
        let told = h.numbered().next().unwrap().0;
        h.seen(A, true, 58); // happened before, noticed only now
        let new: Vec<_> = h.numbered().filter(|(n, _)| *n > told).map(|(n, e)| (n, e.mac, e.at)).collect();
        assert_eq!((told, new), (1, vec![(2, A, 58)]));
        for i in 0..KEPT as u32 {
            h.done(B, if i % 2 == 0 { What::Off } else { What::On }, 100 + i, SETTLE);
        }
        let all: Vec<_> = h.numbered().map(|(n, _)| n).collect();
        assert_eq!((all.len(), all[0], all[KEPT - 1]), (KEPT, 22, 3));
    }

    #[test]
    fn two_removed_and_others_chosen_before_they_are_off() {
        let mut h = History::new();
        let m = |n: u8| [n; 6];
        h.watch([m(1), m(2), m(3)].into_iter());
        for n in 1..=3 {
            h.done(m(n), What::On, 10, SETTLE);
        }
        (1..=3).for_each(|n| h.because(m(n), What::Off, Why::Removed));
        h.watch((4..=6).chain(1..=3).map(m));
        for n in 1..=3 {
            h.done(m(n), What::Off, 90, SETTLE);
            assert_eq!(all(&h)[0], (90, m(n), What::Off, Why::Removed));
        }
    }

    #[test]
    fn removed_before_its_on_was_heard() {
        let mut h = new();
        h.seen(A, false, 9);
        h.done(A, What::On, 10, SETTLE);
        h.watch([B].into_iter());
        h.because(A, What::Off, Why::Removed);
        h.watch([B, A].into_iter());
        h.seen(A, false, 9); // still the last one we have
        h.done(A, What::Off, 14, SETTLE);
        assert_eq!(all(&h)[0], (14, A, What::Off, Why::Removed));
        h.watch([B, A].into_iter());
        h.seen(A, true, 30); // watched again from here on
        assert_eq!(all(&h)[0], (30, A, What::On, Why::Elsewhere));
    }

    #[test]
    fn chosen_and_turned_on_at_once() {
        let mut h = History::new();
        h.watch([B].into_iter());
        h.because(A, What::On, Why::Page);
        h.watch([B, A].into_iter());
        h.done(A, What::On, 10, SETTLE);
        assert_eq!(all(&h), [(10, A, What::On, Why::Page)]);
    }

    #[test]
    fn removed_while_on() {
        let mut h = new();
        h.done(A, What::On, 10, SETTLE);
        h.watch([B].into_iter()); // no longer to be operated
        h.because(A, What::Off, Why::Removed);
        h.watch([B, A].into_iter()); // while it is being turned off
        h.seen(A, true, 21);
        h.done(A, What::Off, 22, SETTLE);
        h.watch([B].into_iter());
        assert_eq!(all(&h)[0], (22, A, What::Off, Why::Removed));
    }

    #[test]
    fn a_timed_on_from_the_page() {
        let mut h = new();
        h.seen(A, false, 1);
        h.because(A, What::On, Why::Page);
        h.done(A, What::On, 10, SETTLE);
        h.seen(A, false, 11); // still the old state
        h.seen(A, true, 16);
        h.done(A, What::Off, 70, SETTLE);
        h.done(A, What::Off, 75, SETTLE); // once more
        h.seen(A, false, 81);
        assert_eq!(all(&h), [(70, A, What::Off, Why::Time), (10, A, What::On, Why::Page)]);
        assert_eq!(h.last(B), None);
    }

    #[test]
    fn a_reason_is_given_up_with_its_plug() {
        let mut h = new();
        h.because(A, What::Off, Why::Page);
        h.gave_up(A, 100);
        assert!(!h.asked_off(A));
        h.seen(A, true, 200); // back again, as it was
        assert_eq!(all(&h), [(100, A, What::GivenUp, Why::Page)]);
        h.seen(A, false, 210);
        assert_eq!(all(&h)[0], (210, A, What::Off, Why::Elsewhere));
    }

    #[test]
    fn others_are_noticed() {
        let mut h = new();
        h.seen(A, true, 1); // how it is at boot is not an event
        h.seen(A, false, 2);
        h.because(B, What::On, Why::Rule);
        h.done(B, What::On, 3, SETTLE);
        h.seen(B, true, 9);
        h.seen(B, false, 20); // turned off by hand
        h.done(B, What::Off, 21, SETTLE); // we make sure
        assert_eq!(
            all(&h),
            [(20, B, What::Off, Why::Elsewhere), (3, B, What::On, Why::Rule), (2, A, What::Off, Why::Elsewhere)]
        );
    }

    #[test]
    fn a_reason_is_used_once() {
        let mut h = new();
        h.because(A, What::On, Why::Button); // that ON never got out
        h.because(A, What::Off, Why::Page);
        h.done(A, What::Off, 5, SETTLE);
        h.done(A, What::On, 20, SETTLE);
        h.done(A, What::Off, 30, SETTLE);
        assert_eq!(all(&h).iter().map(|e| e.3).collect::<Vec<_>>(), [Why::Time, Why::Rule, Why::Page]);
    }

    #[test]
    fn keeps_the_newest() {
        let mut h = new();
        h.because(B, What::Pressed, Why::Button);
        for t in 0..100 {
            h.done(B, What::Pressed, t, SETTLE);
        }
        assert_eq!((h.iter().count(), h.iter().next().unwrap().at), (KEPT, 99));
        assert_eq!(h.last(B).unwrap().why, Why::Button);
        h.watch([A].into_iter()); // forgetting the plug keeps what happened
        assert_eq!(h.iter().count(), KEPT);
    }

    /// "Off" pressed on a second phone, after the OFF had already gone out
    #[test]
    fn a_late_reason_is_not_kept_for_the_next_time() {
        let mut h = History::new();
        h.watch([[1; 6]].into_iter());
        h.because([1; 6], What::Off, Why::Page);
        h.because([1; 6], What::On, Why::Rule);
        assert!(!h.asked_off([1; 6]));
        h.done([1; 6], What::On, 10, 3);
        h.done([1; 6], What::Off, 70, 3);
        assert_eq!(h.last([1; 6]).map(|e| e.why), Some(Why::Time));
    }
}
