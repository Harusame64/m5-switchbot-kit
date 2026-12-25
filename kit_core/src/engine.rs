//! What to do about each row now. Follows the plug, so that a person always wins:
//!
//! - A plug that a person turned ON is left alone. After a person turned it OFF, the row waits until its answer has been
//!   "no" once. This is stored, or the restart at night would turn it ON again
//! - After an ON of ours the row rests, also if a condition for turning OFF ended it
//! - It turns the plug ON only so often in an hour ([`Row::per_hour`])
//! - A condition for turning OFF ends our ON at once, and nothing is turned ON while it applies. What a person turned ON
//!   it ends only if the row says so, and only when it begins to apply. Then the row waits as after a person's OFF
//! - A set time counts once. It is stored as settled before the ON is sent
//! - Light is asked only for turning ON, as our own lamp changes it
//! - "Cannot tell" neither turns ON nor ends a wait
//!
//! The exception is a row that turns a plug ON to stay so ([`Row::no_end`]): the base only sends that ON. That it is ours is
//! stored here before it is sent, so that the row can still end it after a restart. If the row is changed, deleted or no
//! longer used, it is turned OFF. If a set time should end it, it also ends when that time passed while the power was out,
//! or when the clock stays unknown.
//!
//! A Bot can only be pressed, and we never learn what that did. So its row presses once when the answer turns from "no"
//! to "yes", see [`Runs::press`].
//!
//! Every ON of ours has a time limit in the base (`Pulses`), also one that goes on through a whole span: it is extended
//! again and again. So the base remembers to turn it OFF, whatever happens to us.

use sbl_core::Mac;

use crate::row::{Ask, Mode, Reading, Row, Rows, LATE_MIN, MAX_ROWS};
use crate::time::Moment;

/// The clock never goes back further than this when summer time ends
const BACK_MIN: u32 = 120;

/// After [`Row::cap_h`] hours in a row it rests for at least this long
const CAP_REST_S: u32 = 600;
/// How far ahead an ON through a whole span is kept
const AHEAD_S: u16 = 3600;
/// The clock may be set back a little: do not begin the span that just ended again
const SPAN_REST_S: u32 = 60;
/// After the plug did not answer. Longer each time: every try is stored, and calling a plug that is not there is no use
const GAVE_UP_REST_S: [u32; 4] = [60, 120, 300, 600];
/// Extend only this often. The base ignores advertisements right after it, so doing it every time would hide that a
/// person turned the plug OFF
const EXTEND_EVERY_S: u32 = 30;
/// What a set time should end is ended after the clock was not set for this long: that time may never come. Usually the clock is
/// set again within a minute after a power cut
const BLIND_S: u32 = 3600;
/// After a person turned a lamp OFF, the sensor goes on saying "bright" for a moment
const DARKER_S: u32 = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Idle,
    Starting,
    On,
    Stopping,
}

/// What the base knows about the plug
#[derive(Debug, Clone, Copy)]
pub struct Plug {
    pub phase: Phase,
    /// Seconds left of a timed ON
    pub left: Option<u32>,
    /// What it advertises. None if that is old, or from before the last thing we sent
    pub on: Option<bool>,
    /// A person asked for the OFF that is under way
    pub asked_off: bool,
    /// The last timed ON ended because someone turned the plug OFF by hand or in the app
    pub ended_by_person: bool,
    /// It said "done" to the last ON
    pub answered: bool,
    /// The base can take an order for it
    pub room: bool,
    /// How often the app turned it ON in the last hour
    pub ons: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    Nothing,
    /// ON for this many seconds. If the base refuses, call [`Runs::refused`]
    Start(u16),
    /// ON without a time limit. If the base refuses, call [`Runs::refused`]
    Stay,
    /// Keep it ON for at least this many more seconds
    Extend(u16),
    /// The span is over
    Off,
    /// A condition for turning OFF applies
    OffByRule,
    /// The row was changed or is no longer used
    Drop,
}

/// What the row is doing, for the page
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Ready,
    /// We have it ON
    On,
    /// ON, and about to end because of [`Row::cap_h`]
    Capped,
    /// A person has it ON
    Person,
    /// For this many more seconds
    Rest(u32),
    /// Until the answer has been "no"
    Wait(Cause),
    /// It should be ON (or be pressed), but was too often in the last hour
    Limited,
    /// A Bot that is not pressed for a "yes" that was there already. Until the answer has been "no"
    Past,
}

/// What the base knows about a Bot
#[derive(Debug, Clone, Copy)]
pub struct Bot {
    /// It can be heard, and no other press is under way
    pub ready: bool,
    /// When it was last pressed, by whomever (seconds since boot)
    pub pressed: Option<u32>,
    /// How often the app pressed it in the last hour
    pub autos: u8,
}

/// Who turned it OFF
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cause {
    Person,
    Rule,
}

#[derive(Debug, Clone, Copy)]
struct On {
    mine: bool,
    since: u32,
    /// The plug has said "done"
    reached: bool,
    /// When the base will end it
    end: Option<u32>,
    capped: bool,
    /// The base does not turn it OFF
    no_end: bool,
}

impl On {
    fn new(mine: bool, now: u32) -> Self {
        Self { mine, since: now, reached: false, end: None, capped: false, no_end: false }
    }
}

#[derive(Debug, Clone, Copy)]
struct Run {
    plug: Mac,
    bot: bool,
    on: Option<On>,
    /// We are ending it, and rest this long
    ending: Option<u32>,
    rest_until: u32,
    /// The rest is only because we do not know what was before the restart
    rest_boot: bool,
    /// The row was changed: end the ON of the old one first
    changed: bool,
    /// A condition for turning OFF applied. Said again until the base has begun with it
    must_off: bool,
    /// The plug or Bot was not ours to operate for a while
    away: bool,
    wait: Option<Cause>,
    /// Since when (seconds since boot)
    wait_from: u32,
    /// No condition for turning OFF (for a Bot: for pressing) applied lately, so when one begins to, it counts
    armed: bool,
    /// The Bot should have been pressed since then, but is not ready
    late: Option<u32>,
    /// See [`State::Limited`]
    limited: bool,
    /// How many times in a row the plug did not answer
    failed: u8,
    /// The clock has not been set since then
    blind: Option<u32>,
    /// Set times up to here are settled. None: up to the moment the clock is known
    done: Option<Moment>,
    /// What only a set time ends: times after this one end it. Not `done`, which must not go back, or a set time would turn it ON
    /// twice. Not stored: after a restart it is `done`
    end_from: Option<Moment>,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Runs([Option<Run>; MAX_ROWS]);

/// Bytes stored per row
const RUN: usize = 11;
pub const BYTES: usize = RUN * MAX_ROWS;
const UNKNOWN: u32 = u32::MAX;
/// Stored instead of what it waits for: an ON of ours that the base does not turn OFF
const OURS: u8 = 3;
/// The same, and a condition for turning OFF has applied
const OURS_OFF: u8 = 4;
/// An ON of ours, but its row was changed since
const OURS_CHANGED: u8 = 5;

impl Runs {
    /// After a restart. `stored`: None if there is nothing. If it cannot be understood, everything waits
    pub fn new(rows: &Rows, stored: Option<&[u8]>, now: u32) -> Self {
        let good = stored.is_none_or(|b| b.len().is_multiple_of(RUN) && b.chunks_exact(RUN).all(|b| b[6] <= OURS_CHANGED));
        let mut runs = Self::default();
        for (slot, row) in runs.0.iter_mut().zip(rows.iter()) {
            let known = stored.unwrap_or_default().chunks_exact(RUN).find(|b| good && b[..6] == row.plug);
            let ours = known.is_some_and(|b| b[6] >= OURS);
            let must_off = known.is_some_and(|b| b[6] == OURS_OFF) && row.no_end();
            let stamp = known.map_or(UNKNOWN, |b| u32::from_le_bytes([b[7], b[8], b[9], b[10]]));
            let rest = row.rest_s();
            *slot = Some(Run {
                plug: row.plug,
                bot: row.mode() == Mode::Press,
                on: ours.then(|| On { reached: true, no_end: true, ..On::new(true, now) }),
                ending: must_off.then_some(rest),
                rest_until: now + rest,
                rest_boot: true,
                changed: ours && (!row.no_end() || known.is_some_and(|b| b[6] == OURS_CHANGED)),
                must_off,
                away: false,
                wait: match known.map_or(u8::from(!good), |b| b[6]) {
                    OURS_OFF if must_off => Some(Cause::Rule),
                    0 | OURS.. => None,
                    2 => Some(Cause::Rule),
                    _ => Some(Cause::Person),
                },
                wait_from: now,
                armed: false,
                late: None,
                limited: false,
                failed: 0,
                blind: None,
                end_from: None,
                done: (stamp != UNKNOWN).then_some(Moment::from_stamp(stamp)),
            });
        }
        runs
    }

    /// The clock is in another time zone now. When set times were last settled means nothing there: settle them anew
    pub fn other_zone(&mut self) {
        for run in self.0.iter_mut().flatten() {
            (run.done, run.end_from) = (None, None);
        }
    }

    /// The plugs that a row had turned ON to stay so, but the row is gone. Turn them OFF after a restart
    pub fn left_on<'a>(rows: &'a Rows, stored: &'a [u8]) -> impl Iterator<Item = Mac> + 'a {
        let ours = stored.chunks_exact(RUN).filter(|b| b[6] >= OURS).filter_map(|b| Mac::try_from(&b[..6]).ok());
        ours.filter(|&m| rows.get(m).is_none())
    }

    /// How such a plug is stored while its OFF has not begun yet
    pub fn left_bytes(plug: Mac) -> [u8; RUN] {
        let mut b = [0xFF; RUN];
        b[..6].copy_from_slice(&plug);
        b[6] = OURS;
        b
    }

    /// What has to survive a restart. Store it when it changes, before doing what `step` said
    pub fn to_bytes(&self) -> ([u8; BYTES], usize) {
        let (mut b, mut len) = ([0; BYTES], 0);
        for r in self.0.iter().flatten() {
            let out = &mut b[len..len + RUN];
            out[..6].copy_from_slice(&r.plug);
            let ours = r.on.is_some_and(|o| o.mine && o.no_end);
            out[6] = match r.wait {
                _ if ours && r.changed => OURS_CHANGED,
                Some(Cause::Rule) if ours => OURS_OFF,
                _ if ours => OURS,
                None => 0,
                Some(Cause::Person) => 1,
                Some(Cause::Rule) => 2,
            };
            out[7..].copy_from_slice(&r.done.map_or(UNKNOWN, Moment::stamp).to_le_bytes());
            len += RUN;
        }
        (b, len)
    }

    fn get(&mut self, plug: Mac) -> Option<&mut Run> {
        self.0.iter_mut().flatten().find(|r| r.plug == plug)
    }

    /// The row of this plug is new or was changed (the others stay as they are). Set times before now do not count.
    /// Drops what belongs to no row
    pub fn changed(&mut self, rows: &Rows, plug: Mac, now: u32, clock: Option<Moment>) {
        self.0.iter_mut().for_each(|r| *r = r.filter(|r| rows.get(r.plug).is_some()));
        let Some(row) = rows.get(plug) else { return };
        // An OFF of ours may be under way. Without `ending` it would be taken for a person's
        let (on, ending) = self.get(plug).map_or((None, None), |r| (r.on, r.ending));
        let new = Run {
            plug,
            bot: row.mode() == Mode::Press,
            on,
            ending,
            rest_until: now,
            rest_boot: false,
            changed: on.is_some_and(|o| o.mine),
            must_off: false,
            away: false,
            wait: None,
            wait_from: now,
            armed: false,
            late: None,
            limited: false,
            failed: 0,
            blind: None,
            done: clock,
            end_from: None,
        };
        let own = self.0.iter().position(|r| r.is_some_and(|r| r.plug == plug));
        if let Some(i) = own.or_else(|| self.0.iter().position(Option::is_none)) {
            self.0[i] = Some(new);
        }
    }

    /// The row is new, but the ON of one that was deleted before is not over yet. Ends it first
    pub fn take_over(&mut self, plug: Mac, now: u32) {
        if let Some(r) = self.get(plug) {
            r.on = Some(On { reached: true, no_end: true, ..On::new(true, now) });
            r.changed = true;
        }
    }

    /// Whether the row of this plug has it ON
    pub fn is_mine(&self, plug: Mac) -> bool {
        self.0.iter().flatten().any(|r| r.plug == plug && r.on.is_some_and(|o| o.mine))
    }

    /// The plug or Bot may no longer be operated. Whether to turn it OFF, as the base would not.
    /// If it may be again one day, what happened meanwhile does not count
    pub fn let_go(&mut self, plug: Mac) -> bool {
        let Some(run) = self.get(plug) else { return false };
        (run.away, run.armed, run.late, run.must_off) = (true, false, None, false);
        run.on.take().is_some_and(|o| o.mine && o.no_end)
    }

    /// Stops waiting after a person turned it OFF
    pub fn again(&mut self, plug: Mac) {
        if let Some(r) = self.get(plug) {
            r.wait = None;
        }
    }

    /// The base did not take the `Start`
    pub fn refused(&mut self, plug: Mac) {
        if let Some(r) = self.get(plug) {
            r.on = None;
        }
    }

    pub fn state(&self, plug: Mac, now: u32) -> State {
        let Some(r) = self.0.iter().flatten().find(|r| r.plug == plug) else { return State::Ready };
        match r.on {
            Some(On { mine: true, capped: true, .. }) => State::Capped,
            Some(On { mine: true, .. }) => State::On,
            Some(_) => State::Person,
            None => match r.wait {
                Some(cause) => State::Wait(cause),
                None if now < r.rest_until => State::Rest(r.rest_until - now),
                None if r.limited => State::Limited,
                None if r.bot && !r.armed => State::Past,
                None => State::Ready,
            },
        }
    }

    /// Call every few seconds for each row
    pub fn step(
        &mut self,
        row: &Row,
        plug: Plug,
        read: impl Fn(Mac) -> Option<Reading>,
        now: u32,
        clock: Option<Moment>,
    ) -> Do {
        let Some(run) = self.get(row.plug) else { return Do::Nothing };
        run.follow(row, plug, now);
        run.check_clock(clock);
        run.blind = if clock.is_some() { None } else { run.blind.or(Some(now)) };
        run.limited = false;
        let mine = run.on.filter(|o| o.mine);
        if !row.enabled || run.changed {
            if mine.is_none() {
                run.changed = false;
            } else if matches!(plug.phase, Phase::Starting | Phase::On)
                || plug.phase == Phase::Idle && mine.is_some_and(|o| o.no_end)
            {
                run.ending = Some(0);
                return Do::Drop;
            }
            return Do::Nothing;
        }
        let off = row.off_answer(&read);
        if run.off_applies(row, plug, off, clock) || run.end_missed(row, clock, now) || run.must_off {
            (run.wait, run.wait_from, run.ending, run.must_off) = (Some(Cause::Rule), now, Some(row.rest_s()), true);
            return Do::OffByRule;
        }
        let done = run.done.unwrap_or(Moment::from_stamp(UNKNOWN));
        let ask = |why| row.answer(&read, clock, done, why);
        let answer = ask(Ask::Start);
        let came = row.time_came(clock, done);
        // Settled by a definite answer, or because there is nothing to turn ON now
        let settle = |run: &mut Run| if came { run.done = clock };
        if answer == Some(false) {
            settle(run);
        }
        // Only what the sensor said some time after the OFF tells whether it is dark without the lamp
        let since = now.saturating_sub(run.wait_from + DARKER_S);
        // Not after a condition for turning OFF: that may well end it short of the margin, each time
        let by_person = run.wait == Some(Cause::Person) && row.mode() == Mode::While;
        let over = if by_person { Ask::OverMargin(since) } else { Ask::Over(since) };
        if run.wait.is_some() && ask(over) == Some(false) {
            run.wait = None;
        }
        if let Some(on) = run.on {
            settle(run);
            return if on.mine { run.keep(row, plug, ask(Ask::Keep), row.inside(clock), now) } else { Do::Nothing };
        }
        // Without a clock nobody can tell when it would end
        let endless = row.no_end() && row.off_at() && clock.is_none();
        if answer != Some(true) || plug.phase != Phase::Idle || endless {
            return Do::Nothing;
        }
        let resting = now < run.rest_until && !(came && run.rest_boot);
        if run.wait.is_some() || resting || off == Some(true) {
            settle(run);
            return Do::Nothing;
        }
        run.limited = plug.on == Some(false) && plug.ons >= row.per_hour();
        if plug.on != Some(false) || !plug.room || run.limited {
            return Do::Nothing; // a set time has a few minutes for this
        }
        settle(run);
        if row.no_end() && clock.is_some() {
            (run.done, run.end_from) = (clock, None); // only times after this one end it, see `end_missed`
        }
        let to_the_end = row.whole_span() || row.mode() == Mode::Stay;
        let secs = if to_the_end { AHEAD_S } else { u16::from(row.on_min()) * 60 };
        run.on = Some(On { no_end: row.no_end(), ..On::new(true, now) });
        run.ending = None;
        if row.no_end() { Do::Stay } else { Do::Start(secs) }
    }

    /// The same for a row with a Bot. Whether to press it now. True only once for each time the answer turns from "no" to
    /// "yes", and for each set time. What we cannot tell changes nothing, so neither a restart nor a sensor that was
    /// silent for a while presses it. A "yes" while it rests, or while it was pressed too often, is lost
    pub fn press(
        &mut self,
        row: &Row,
        bot: Bot,
        read: impl Fn(Mac) -> Option<Reading>,
        now: u32,
        clock: Option<Moment>,
    ) -> bool {
        let Some(run) = self.get(row.plug).filter(|_| row.enabled) else { return false };
        run.check_clock(clock);
        let often = bot.autos >= row.per_hour();
        run.limited &= often;
        let rest = u32::from(row.rest_min()) * 60;
        if let Some(until) = bot.pressed.map(|at| at + rest).filter(|&u| u > run.rest_until) {
            (run.rest_until, run.rest_boot) = (until, false); // a person's, too: ours would undo it
        }
        let done = run.done.unwrap_or(Moment::from_stamp(UNKNOWN));
        let came = row.time_came(clock, done);
        run.armed |= row.answer(&read, clock, done, Ask::Again) == Some(false);
        let answer = row.answer(&read, clock, done, Ask::Start);
        if answer == Some(true) && (came || run.armed) {
            let resting = now < run.rest_until && !(came && run.rest_boot);
            if !resting && !often && !bot.ready && now - *run.late.get_or_insert(now) < LATE_MIN * 60 {
                return false;
            }
            let go = !resting && !often && bot.ready;
            run.limited = !resting && often;
            (run.armed, run.late) = (false, None);
            if came {
                run.done = clock;
            }
            if go {
                (run.rest_until, run.rest_boot) = (now + rest, false);
            }
            return go;
        }
        if answer == Some(false) {
            run.late = None;
            if came {
                run.done = clock;
            }
        }
        false
    }
}

impl Run {
    fn check_clock(&mut self, clock: Option<Moment>) {
        let Some(clock) = clock else { return };
        if core::mem::take(&mut self.away) {
            (self.done, self.end_from) = (Some(clock), None);
        }
        // Also if the clock had been far ahead, or no set time would count for all that time. When summer time ends, it goes back by
        // an hour: what is settled stays so
        if self.done.is_none_or(|d| d.stamp() > clock.stamp() + BACK_MIN) {
            self.done = Some(clock);
        }
        // It must not miss its end because the clock had been ahead
        let endless = self.on.is_some_and(|o| o.mine && o.no_end);
        self.end_from = if endless { self.end_from.or(self.done).min(Some(clock)) } else { None };
    }

    /// Finds out who turned the plug ON or OFF
    fn follow(&mut self, row: &Row, plug: Plug, now: u32) {
        if plug.answered {
            self.failed = 0;
        }
        self.find_out(row, plug, now);
        // Over, has begun to end, or a person took it over
        self.must_off &= self.on.is_some() && self.ending.is_some();
    }

    fn find_out(&mut self, row: &Row, plug: Plug, now: u32) {
        let person = On { reached: true, ..On::new(false, now) };
        match plug.phase {
            Phase::Starting | Phase::On => {
                // Theirs may fail to reach the plug, too
                let on = self.on.get_or_insert(On { reached: false, ..person });
                let sent = plug.phase == Phase::On;
                if on.reached && !sent {
                    on.mine = false; // a person took it over with an ON that has no limit
                    self.ending = None;
                }
                on.reached |= sent;
                on.end = plug.left.map(|l| now + l);
            }
            Phase::Idle if plug.on == Some(true) => match &mut self.on {
                Some(on) if on.mine && on.no_end => on.reached = true,
                on => *on = Some(On { since: on.map_or(now, |o| o.since), ..person }),
            },
            // Known at once, before the plug is heard again
            Phase::Idle if plug.ended_by_person && self.on.is_some_and(|o| o.end.is_some()) => {
                (self.on, self.ending) = (None, None);
                (self.wait, self.wait_from) = (Some(Cause::Person), now);
            }
            Phase::Idle if plug.on.is_none() => {}
            Phase::Idle | Phase::Stopping => {
                // After a change nothing of the old row counts
                let ending = self.ending.take();
                let ending = if self.changed { Some(0) } else { ending };
                let Some(on) = self.on.take() else { return };
                let rest = u32::from(row.rest_min()) * 60;
                let timed_out = on.end.is_some_and(|e| now + 2 >= e);
                let gave_up = !on.reached && !plug.answered;
                let rest = match ending {
                    Some(rest) => rest,
                    None if plug.asked_off => {
                        (self.wait, self.wait_from) = (Some(Cause::Person), now);
                        return;
                    }
                    None if timed_out && on.capped => rest.max(CAP_REST_S),
                    None if timed_out => rest,
                    // Not at once: it would go on calling a plug that is not there
                    None if gave_up => rest.max(GAVE_UP_REST_S[usize::from(self.failed.min(3))]),
                    // Nobody asked for this OFF since the restart, so it is the one we were at before
                    None if on.mine && on.no_end && plug.phase == Phase::Stopping => 0,
                    None => {
                        (self.wait, self.wait_from) = (Some(Cause::Person), now);
                        return;
                    }
                };
                if on.mine {
                    self.failed = self.failed.saturating_add(u8::from(gave_up));
                    self.rest_until = now + rest;
                    self.rest_boot = false;
                }
            }
        }
    }

    /// Whether to turn it OFF now because of a condition for that
    fn off_applies(&mut self, row: &Row, plug: Plug, off: Option<bool>, clock: Option<Moment>) -> bool {
        let came = row.off_time_came(clock, self.done.unwrap_or(Moment::from_stamp(UNKNOWN)));
        let begins = came || off == Some(true) && self.armed;
        if off == Some(false) {
            self.armed = true;
        }
        // An ON that nothing else ends is ended unheard: the base goes on trying
        if plug.phase == Phase::Idle && plug.on.is_none() && !self.on.is_some_and(|o| o.mine && o.no_end) {
            return false; // not heard lately: what begins now still counts when it is
        }
        if off == Some(true) {
            self.armed = false;
        }
        if came {
            (self.done, self.end_from) = (clock, None);
        }
        self.on.is_some_and(|on| if on.mine { came || off == Some(true) } else { row.off_all() && begins })
    }

    /// Our ON has no other end than a set time, and that has passed unnoticed or may never come
    fn end_missed(&self, row: &Row, clock: Option<Moment>, now: u32) -> bool {
        self.on.is_some_and(|o| o.mine && o.no_end)
            && row.off_at()
            && match (clock, self.end_from.or(self.done)) {
                (Some(clock), Some(from)) => row.off_time_since(clock, from),
                (Some(_), None) => false,
                (None, _) => self.blind.is_some_and(|b| now - b >= BLIND_S),
            }
    }

    /// While our ON is under way
    fn keep(&mut self, row: &Row, plug: Plug, answer: Option<bool>, inside: Option<bool>, now: u32) -> Do {
        let Some(on) = &mut self.on else { return Do::Nothing };
        if inside == Some(false) {
            self.ending = Some(row.rest_s().max(SPAN_REST_S));
            return Do::Off;
        }
        if on.no_end {
            return Do::Nothing;
        }
        let extend = |secs: u32| match plug.left {
            Some(left) if left + EXTEND_EVERY_S <= secs => Do::Extend(secs as u16),
            _ => Do::Nothing,
        };
        if inside == Some(true) && (row.whole_span() || row.mode() == Mode::Stay) {
            return extend(AHEAD_S.into());
        }
        if answer != Some(true) {
            return Do::Nothing;
        }
        if row.mode() != Mode::While {
            return Do::Nothing;
        }
        let want = u32::from(row.on_min()) * 60;
        let most = (on.since + u32::from(row.cap_h()) * 3600).saturating_sub(now);
        on.capped = most < want;
        extend(want.min(most))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::row::Sensor;
    use sbl_core::adv::Climate;
    use sbl_core::limit::Hour;
    use sbl_core::pulse::{self, Act, OnTime, Seen, SETTLE_S};
    use sbl_core::pulses::{Held, Pulses, FRESH_S};

    const P: Mac = [2; 6];
    const COLD: &str = "&c=temp:010101010101:<:200";

    /// One row, its plug, the base, a meter, a clock, and whoever lives there
    struct World {
        rows: Rows,
        runs: Runs,
        pulses: Pulses<3>,
        now: u32,
        /// Seconds since 1970, or None if the clock is not set
        clock: Option<u64>,
        temp: Option<i16>,
        /// Someone is moving about. The plug is a lamp next to the sensor, which notices it some seconds late
        moving: bool,
        moved_at: Option<u32>,
        daylight: bool,
        /// Summer time began at this time (`now`)
        jumped: Option<u32>,
        open: bool,
        /// Its last advertisement, and when
        sensor: (Sensor, u32),
        /// The light it tells is that of the advertisement before
        was_bright: bool,
        plug_on: bool,
        /// Whether we can hear it and connect to it
        reach: bool,
        /// It is heard, but does not answer
        deaf: bool,
        asked_off: bool,
        heard: Option<Seen>,
        stored: Vec<u8>,
        held: Held<3>,
        ons: u32,
        /// How often what survives a restart was written
        writes: u32,
        /// The power goes out after that was written, and before the base has written its own
        cut: bool,
    }

    /// Tuesday 2026-12-22
    fn tuesday(minute: u16) -> u64 {
        u64::from(Moment::new(2026, 12, 22, minute).stamp()) * 60
    }

    impl World {
        fn new(form: &str, minute: u16) -> Self {
            let mut w = Self {
                rows: Rows::NONE,
                runs: Runs::default(),
                pulses: Pulses::new(&Held::NONE, 0),
                now: 10,
                clock: Some(tuesday(minute)),
                temp: Some(250),
                moving: false,
                moved_at: None,
                daylight: false,
                jumped: None,
                open: false,
                sensor: (Sensor { moved_s: 9999, open: false, door_s: 0, bright: false }, 0),
                was_bright: false,
                plug_on: false,
                reach: true,
                deaf: false,
                asked_off: false,
                heard: None,
                stored: vec![],
                held: Held::NONE,
                ons: 0,
                writes: 0,
                cut: false,
            };
            w.save(form);
            w.run(10);
            w
        }
        fn save(&mut self, form: &str) {
            let row = Row::parse_form(&format!("plug=020202020202&en=1&any=0&{form}")).unwrap_or_else(|| panic!("{form}"));
            assert!(self.rows.set(row));
            self.runs.changed(&self.rows, P, self.now, self.moment());
            self.store();
        }
        fn store(&mut self) {
            let (b, n) = self.runs.to_bytes();
            if self.stored != b[..n] {
                self.writes += 1;
            }
            self.stored = b[..n].to_vec();
        }
        fn moment(&self) -> Option<Moment> {
            let skipped = self.jumped.is_some_and(|j| self.now - j < LATE_MIN * 60);
            self.clock.map(|c| Moment::from_stamp((c / 60) as u32).after_skipping(if skipped { 60 } else { 0 }))
        }
        fn state(&self) -> State {
            self.runs.state(P, self.now)
        }
        /// Two seconds, in the order of the base: listen, decide, store, send
        fn step(&mut self) {
            self.now += 2;
            self.clock = self.clock.map(|c| c + 2);
            if self.reach {
                self.heard = Some(Seen { on: self.plug_on, at: self.now });
            }
            let now = self.now;
            let phase = match self.pulses.phase(P) {
                pulse::Phase::Idle => Phase::Idle,
                pulse::Phase::Starting(_) => Phase::Starting,
                pulse::Phase::On(_) => Phase::On,
                pulse::Phase::Stopping(_) => Phase::Stopping,
            };
            let settled = self.pulses.ended_at(P) + SETTLE_S;
            let fresh = self.heard.filter(|s| now - s.at <= FRESH_S && s.at >= settled);
            let plug = Plug { phase, left: self.pulses.remaining(P, now), on: fresh.map(|s| s.on), asked_off: self.asked_off, ended_by_person: self.pulses.ended_by_person(P), answered: self.pulses.answered(P), room: self.pulses.has_room(P) && self.pulses.rested(P, now), ons: self.pulses.autos(P, now) };
            let (temp, moment) = (self.temp, self.moment());
            if self.moving {
                self.moved_at = Some(now);
            }
            if now % 10 < 2 {
                // Its seconds are not exact
                let moved_s = self.moved_at.map_or(9999, |t| now - t + now / 10 % 3 * 2);
                self.sensor = (Sensor { moved_s, open: self.open, door_s: 0, bright: self.was_bright }, now);
                self.was_bright = self.daylight || self.plug_on;
            }
            let (sensor, told) = self.sensor;
            let read = |m: Mac| match m[0] {
                9 => Some(Reading { age: now - told, climate: None, sensor: Some(sensor) }),
                _ => temp.map(|deci_c| Reading { age: 0, climate: Some(Climate { deci_c, humidity: 50 }), sensor: None }),
            };
            let row = *self.rows.get(P).unwrap();
            let secs = |s| OnTime::from_secs(s).unwrap();
            let what = self.runs.step(&row, plug, read, now, moment);
            self.store();
            if self.cut && what != Do::Nothing {
                return self.power_cut(5);
            }
            match what {
                Do::Nothing => {}
                Do::Start(s) => {
                    if !self.pulses.start_auto(P, secs(s), self.heard, now) {
                        self.runs.refused(P);
                    }
                }
                Do::Stay => {
                    if !self.pulses.switch_on_auto(P, self.heard, now) {
                        self.runs.refused(P);
                    }
                }
                Do::Extend(s) => _ = self.pulses.extend(P, secs(s), now),
                Do::Off | Do::OffByRule | Do::Drop => _ = self.pulses.off(P, now),
            }
            self.store();
            let heard = self.heard;
            let act = self.pulses.due(|m| heard.filter(|_| m == P), now);
            self.held = self.pulses.holds();
            if let Some(act) = act.filter(|a| !matches!(a, Act::On(P) | Act::Off(P))) {
                self.pulses.sent(act, matches!(act, Act::On(_)), now); // the others never turn off
            } else if let Some(act) = act {
                let ok = self.reach && !self.deaf;
                if ok {
                    self.plug_on = matches!(act, Act::On(_));
                    self.ons += u32::from(self.plug_on);
                    self.asked_off &= self.plug_on;
                }
                self.pulses.sent(act, ok, now);
            }
            // The one promise that always holds: an ON of ours is one that the base will turn OFF, or stored as ours
            let safe = if row.no_end() { self.stored[6] >= OURS || !self.plug_on } else { self.pulses.phase(P) == pulse::Phase::Idle };
            assert!(!self.runs.is_mine(P) || safe || self.held.contains(P));
        }
        fn run(&mut self, secs: u32) {
            for _ in 0..secs / 2 {
                self.step();
            }
        }
        fn minutes(&mut self, m: u32) {
            self.run(m * 60);
        }
        fn page_off(&mut self) {
            self.asked_off = true;
            assert!(self.pulses.off(P, self.now));
        }
        fn page_on(&mut self, min: u16) {
            assert!(self.pulses.start(P, OnTime::from_secs(min * 60).unwrap(), self.now));
        }
        /// The power is out for a while. The clock may not be set afterwards
        fn power_cut(&mut self, secs: u64) {
            self.now = 0;
            self.cut = false;
            self.pulses = Pulses::new(&self.held, 0);
            self.runs = Runs::new(&self.rows, Some(&self.stored), 0);
            (self.heard, self.asked_off, self.moved_at) = (None, false, None);
            self.sensor.1 = 0;
            self.clock = self.clock.map(|c| c + secs);
        }
    }

    #[test]
    fn summer_time_begins() {
        for (set, times) in [("01:30", 1), ("01:58", 1), ("02:00", 1), ("02:30", 1), ("02:59", 1), ("03:00", 1), ("03:20", 1), ("01:30,02:30", 2)] {
            let mut w = World::new(&format!("mode=for&on=3&rest=1&c=at:{set}/127"), 60);
            w.minutes(60);
            w.clock = w.clock.map(|c| c + 3600);
            w.jumped = Some(w.now);
            w.minutes(90);
            assert_eq!((w.ons, w.plug_on), (times, false), "{set}");
        }
    }

    #[test]
    fn summer_time_ends() {
        // The hour from 1:00 comes twice
        for set in ["00:30", "00:59", "01:00", "01:30", "01:59", "02:00", "02:20"] {
            let mut w = World::new(&format!("mode=for&on=3&rest=1&c=at:{set}/127"), 10);
            w.minutes(110);
            w.clock = w.clock.map(|c| c - 3600);
            w.minutes(100);
            assert_eq!((w.ons, w.plug_on), (1, false), "{set}");
        }
    }

    #[test]
    fn to_another_time_zone() {
        for hours in [-14i64, -3, -2, -1, 1, 5, 14] {
            let mut w = World::new("mode=for&on=3&rest=1&c=at:12:00/127", 11 * 60 + 58);
            w.minutes(10);
            assert_eq!(w.ons, 1);
            w.power_cut(60);
            w.runs.other_zone();
            w.clock = w.clock.map(|c| c.saturating_add_signed(hours * 3600));
            // Going west, noon is still to come today; going east, it was
            let next = if hours < 0 { -hours * 60 } else { (24 - hours) * 60 };
            w.minutes(next as u32 - 30);
            assert_eq!(w.ons, 1, "{hours}");
            w.minutes(40);
            assert_eq!((w.ons, w.plug_on), (2, false), "{hours}");
        }
    }

    #[test]
    fn for_some_minutes_then_rest() {
        let mut w = World::new(&format!("mode=for&on=10&rest=5{COLD}"), 600);
        assert!(!w.plug_on);
        w.temp = Some(190);
        w.minutes(9);
        assert!(w.plug_on && w.state() == State::On);
        w.minutes(2);
        assert!(!w.plug_on && matches!(w.state(), State::Rest(_)));
        w.minutes(5);
        assert!(w.plug_on, "still cold");
        assert_eq!(w.ons, 2);
        w.temp = None;
        w.minutes(30);
        assert!(!w.plug_on, "cannot tell");
    }

    #[test]
    fn while_it_lasts_up_to_the_cap() {
        let mut w = World::new(&format!("mode=while&on=5&rest=1{COLD}"), 600);
        w.temp = Some(190);
        w.minutes(60);
        assert_eq!((w.plug_on, w.ons), (true, 1));
        w.temp = Some(210);
        w.minutes(4);
        assert!(w.plug_on);
        w.minutes(2);
        assert!(!w.plug_on);
        w.temp = Some(190);
        w.minutes(118);
        assert_eq!((w.plug_on, w.ons, w.state()), (true, 2, State::Capped));
        w.minutes(6);
        assert!(!w.plug_on);
        w.minutes(4);
        assert!(!w.plug_on, "a long rest after the cap");
        w.minutes(8);
        assert!(w.plug_on);
    }

    #[test]
    fn a_person_turns_it_off() {
        for by_hand in [true, false] {
            let mut w = World::new(&format!("mode=for&on=10&rest=1{COLD}"), 600);
            w.temp = Some(190);
            w.minutes(2);
            assert!(w.plug_on);
            if by_hand { w.plug_on = false } else { w.page_off() }
            w.minutes(30);
            assert_eq!((w.plug_on, w.state(), w.ons), (false, State::Wait(Cause::Person), 1));
            w.power_cut(60);
            w.minutes(30);
            assert!(!w.plug_on, "remembered over a restart");
            w.temp = None;
            w.minutes(5);
            w.temp = Some(190);
            w.minutes(5);
            assert!(!w.plug_on, "not known is not no");
            w.temp = Some(210);
            w.minutes(1);
            w.temp = Some(190);
            w.minutes(1);
            assert!(w.plug_on);
            w.plug_on = false;
            w.minutes(5);
            w.runs.again(P);
            w.minutes(1);
            assert!(w.plug_on);
        }
    }

    #[test]
    fn a_person_turns_it_on() {
        let mut w = World::new(&format!("mode=for&on=10&rest=1{COLD}"), 600);
        w.plug_on = true;
        w.minutes(1);
        w.temp = Some(190);
        w.minutes(300);
        assert_eq!((w.plug_on, w.state()), (true, State::Person), "left alone");
        w.plug_on = false;
        w.minutes(30);
        assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Person)));
        // For a set time from the page: the row goes on afterwards
        w.temp = Some(210);
        w.minutes(1);
        w.page_on(5);
        w.minutes(1);
        w.temp = Some(190);
        w.minutes(3);
        assert_eq!((w.state(), w.ons), (State::Person, 1));
        w.minutes(3);
        assert_eq!((w.state(), w.ons), (State::On, 2));
        // Taken over by an ON without a limit
        assert!(w.pulses.switch_on(P, w.now));
        w.minutes(300);
        assert_eq!((w.plug_on, w.state()), (true, State::Person));
    }

    #[test]
    fn a_person_cannot_turn_it_on() {
        for limit in [true, false] {
            let mut w = World::new(&format!("mode=for&on=5&rest=10{COLD}"), 600);
            w.temp = Some(190);
            w.minutes(7);
            assert!(matches!(w.state(), State::Rest(_)));
            w.reach = false;
            if limit { w.page_on(5) } else { assert!(w.pulses.switch_on(P, w.now)) }
            w.run(20);
            w.reach = true;
            w.minutes(15);
            assert_eq!(w.ons, 2, "nobody turned it off");
        }
    }

    #[test]
    fn a_person_turns_it_off_in_the_last_seconds() {
        for (before, page) in [(4, false), (6, false), (8, false), (10, false), (2, true), (4, true)] {
            let mut w = World::new(&format!("mode=for&on=5&rest=1{COLD}"), 600);
            w.temp = Some(190);
            while w.pulses.remaining(P, w.now).is_none_or(|l| l > before) {
                w.step();
            }
            if page { w.page_off() } else { w.plug_on = false }
            w.minutes(5);
            assert_eq!((w.state(), w.ons), (State::Wait(Cause::Person), 1), "{before} {page}");
        }
    }

    /// The base restarts at night only after a whole step with nothing to turn OFF
    #[test]
    fn a_restart_right_after_a_person_turned_it_off() {
        for later in 1..8 {
            let mut w = World::new("mode=for&on=10&rest=0&win=22:00-06:00/127", 1310);
            w.minutes(5 * 60 + 12);
            assert!(w.plug_on);
            w.plug_on = false;
            while !w.held.is_empty() {
                w.step();
            }
            for _ in 0..later {
                w.step();
            }
            w.power_cut(5);
            w.minutes(5);
            assert!(!w.plug_on, "{later}");
        }
    }

    #[test]
    fn it_does_not_answer() {
        let mut w = World::new(&format!("mode=for&on=10&rest=5{COLD}"), 600);
        w.temp = Some(190);
        w.reach = false;
        w.minutes(10);
        w.reach = true;
        w.minutes(20);
        assert!(w.ons > 0, "a failure is not a person");
        assert_ne!(w.state(), State::Wait(Cause::Person));
    }

    const PASSING: &str = "mode=while&on=1&rest=0&c=moved:090909090909:2&c=dark:090909090909";

    #[test]
    fn a_lamp_for_whoever_passes() {
        let mut w = World::new(PASSING, 1200);
        w.minutes(5);
        assert_eq!(w.ons, 0);
        w.moving = true;
        w.minutes(30);
        assert_eq!((w.plug_on, w.ons), (true, 1), "its own light does not end it");
        w.moving = false;
        w.minutes(2);
        assert!(w.plug_on);
        w.minutes(2);
        assert!(!w.plug_on);
        w.moving = true;
        w.minutes(1);
        assert!(w.plug_on, "back again: no rest");
        w.moving = false;
        w.minutes(10);
        w.daylight = true;
        w.minutes(1);
        w.moving = true;
        w.minutes(10);
        assert_eq!((w.plug_on, w.ons), (false, 2));
    }

    #[test]
    fn a_person_turns_the_lamp_off() {
        for by_hand in [true, false] {
            let mut w = World::new(PASSING, 1200);
            w.moving = true;
            w.minutes(3);
            assert!(w.plug_on && w.sensor.0.bright);
            if by_hand { w.plug_on = false } else { w.page_off() }
            w.minutes(30);
            assert_eq!((w.plug_on, w.state(), w.ons), (false, State::Wait(Cause::Person), 1), "the light of the lamp itself is no reason");
            w.moving = false;
            w.minutes(3);
            assert_eq!(w.state(), State::Ready);
            w.moving = true;
            w.minutes(1);
            assert!(w.plug_on);
        }
        // They turn it off and leave: whenever that is, it stays off
        for after in 0..60 {
            let mut w = World::new(PASSING, 1200);
            w.moving = true;
            w.minutes(2);
            w.plug_on = false;
            w.run(60 + 2 * after);
            w.moving = false;
            w.minutes(10);
            assert_eq!((w.ons, w.state()), (1, State::Ready), "{after}");
        }
        // By darkness alone: until it has been bright without the lamp
        let mut w = World::new("mode=for&on=60&rest=1&c=dark:090909090909", 1200);
        w.minutes(3);
        assert!(w.plug_on && w.sensor.0.bright);
        w.plug_on = false;
        w.minutes(300);
        assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Person)));
        w.daylight = true;
        w.minutes(1);
        w.daylight = false;
        w.minutes(1);
        assert!(w.plug_on);
    }

    /// A meter that goes back and forth around the limit
    #[test]
    fn does_not_waver_with_the_meter() {
        let off = "&x=temp:010101010101:>:200";
        for (form, off, want) in [
            ("mode=while&on=1&rest=1", "", 1),
            ("mode=for&on=10&rest=10", "", 3),
            ("mode=while&on=5&rest=10", off, 6),
            ("mode=for&on=10&rest=10", off, 6),
            ("mode=stay&on=1&rest=10", off, 6),
            ("mode=stay&on=1&rest=1&max=4", off, 4),
        ] {
            for every in [10, 30, 60] {
                let mut w = World::new(&format!("{form}{COLD}{off}"), 600);
                for i in 0..3600 / every {
                    w.temp = Some(if i % 2 == 0 { 199 } else { 201 });
                    w.run(every);
                }
                assert!((1..=want).contains(&w.ons), "{form}{off} every {every} s: {}", w.ons);
            }
        }
    }

    #[test]
    fn keeps_it_on_up_to_the_margin() {
        let mut w = World::new(&format!("mode=while&on=2&rest=1{COLD}:10"), 600);
        w.temp = Some(199);
        w.minutes(1);
        w.temp = Some(209);
        w.minutes(30);
        assert!(w.plug_on);
        w.temp = Some(210);
        w.minutes(3);
        assert!(!w.plug_on);
        w.temp = Some(200);
        w.minutes(30);
        assert_eq!((w.plug_on, w.ons), (false, 1), "turned ON only by the limit itself");
        w.temp = Some(199);
        w.minutes(1);
        assert!(w.plug_on);
    }

    #[test]
    fn turned_off_by_a_person_within_the_margin() {
        let mut w = World::new(&format!("mode=while&on=5&rest=1{COLD}"), 600);
        w.temp = Some(199);
        w.minutes(1);
        w.temp = Some(202);
        w.minutes(20);
        assert!(w.plug_on);
        w.page_off();
        w.minutes(1);
        w.temp = Some(199);
        w.minutes(30);
        assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Person)));
        w.temp = Some(205);
        w.minutes(1);
        w.temp = Some(199);
        w.minutes(1);
        assert!(w.plug_on);
    }

    #[test]
    fn other_hours_in_a_row() {
        let mut w = World::new(&format!("mode=while&on=5&rest=1&cap=3{COLD}"), 600);
        w.temp = Some(190);
        w.minutes(178);
        assert_eq!((w.ons, w.state()), (1, State::Capped));
        w.minutes(4);
        assert!(!w.plug_on);
    }

    #[test]
    fn only_so_often_in_an_hour() {
        let mut w = World::new("mode=stay&on=1&rest=0&max=3&c=open:090909090909:0&x=closed:090909090909:0", 600);
        for i in 1..=5 {
            w.open = true;
            w.minutes(1);
            assert_eq!((w.plug_on, w.state() == State::Limited), (i <= 3, i > 3), "{i}");
            w.open = false;
            w.minutes(1);
            assert!(!w.plug_on);
        }
        assert_eq!(w.state(), State::Ready);
        w.open = true;
        let writes = w.writes;
        w.minutes(30);
        assert_eq!((w.ons, w.writes), (3, writes), "nothing is stored while it waits");
        w.page_on(1);
        w.minutes(2);
        assert_eq!(w.ons, 4, "a person's do not count");
        w.minutes(35);
        assert!(w.plug_on, "after an hour");
        // A Bot
        let mut w = Presses::new(&format!("any=0&rest=1&max=3{DOOR}"), 600);
        w.run(4);
        let mut n = 0;
        for i in 1..=5 {
            w.open = Some(true);
            n += w.run(60);
            assert_eq!(w.state() == State::Limited, i > 3);
            w.open = Some(false);
            w.run(60);
        }
        assert_eq!(n, 3);
        w.run(4200);
        assert_eq!((w.state(), w.run(60)), (State::Ready, 0), "what was missed is not made up for");
        w.open = Some(true);
        assert_eq!(w.run(60), 1);
    }

    /// It is heard, but every connection to it fails
    #[test]
    fn a_plug_that_does_not_answer_is_called_less_and_less() {
        let mut w = World::new("mode=stay&on=1&rest=0&c=open:090909090909:0", 600);
        w.open = true;
        w.deaf = true;
        let writes = w.writes;
        w.minutes(60);
        assert!(!w.plug_on && w.writes - writes <= 20, "{}", w.writes - writes);
        w.deaf = false;
        w.minutes(12);
        assert!(w.plug_on);
        // It has answered since, whoever turned it OFF
        w.page_off();
        w.minutes(1);
        w.runs.again(P);
        w.deaf = true;
        w.run(40);
        w.deaf = false;
        w.minutes(2);
        assert!(w.plug_on);
    }

    #[test]
    fn the_light_comes_back_at_once() {
        let mut w = World::new("mode=stay&on=1&rest=0&c=open:090909090909:0&x=closed:090909090909:0", 600);
        for _ in 0..3 {
            w.open = true;
            w.run(30);
            assert!(w.plug_on);
            w.open = false;
            w.run(30);
            assert!(!w.plug_on);
        }
    }

    #[test]
    fn off_at_a_set_time() {
        let form = format!("mode=while&on=5&rest=1{COLD}&x=at:23:00/127");
        let mut w = World::new(&form, 1370);
        w.temp = Some(190);
        w.minutes(9);
        assert!(w.plug_on);
        w.minutes(2);
        assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Rule)));
        w.power_cut(10);
        w.minutes(60);
        assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Rule)), "remembered");
        w.temp = Some(210);
        w.minutes(1);
        w.temp = Some(190);
        w.minutes(1);
        assert!(w.plug_on);
        // What a person turned ON only if the row says so, and once
        for (all, want) in [("", true), ("&xall=1", false)] {
            let mut w = World::new(&format!("mode=for&on=5&rest=1&x=at:23:00/127{all}"), 1370);
            w.plug_on = true;
            w.minutes(9);
            assert!(w.plug_on);
            w.minutes(2);
            assert_eq!(w.plug_on, want);
            w.plug_on = true;
            w.minutes(600);
            assert_eq!((w.plug_on, w.ons), (true, 0), "turned ON again later");
        }
        // Out of reach at that moment, for a minute
        let mut w = World::new("mode=for&on=5&rest=1&x=at:23:00/127&xall=1", 1370);
        w.plug_on = true;
        w.minutes(9);
        w.reach = false;
        w.minutes(2);
        w.reach = true;
        w.minutes(1);
        assert!(!w.plug_on);
    }

    #[test]
    fn off_when_nobody_is_there() {
        let mut w = World::new("mode=for&on=5&rest=1&x=still:090909090909:30&xall=1", 600);
        w.plug_on = true;
        w.minutes(60);
        assert!(w.plug_on, "has been still all the time: it does not begin");
        w.moving = true;
        w.minutes(1);
        w.moving = false;
        w.minutes(29);
        assert!(w.plug_on);
        w.minutes(2);
        assert!(!w.plug_on);
        w.plug_on = true;
        w.minutes(5);
        w.power_cut(10);
        w.minutes(90);
        assert!(w.plug_on, "neither again, nor because of a restart");
    }

    #[test]
    fn off_goes_before_on() {
        let mut w = World::new(&format!("mode=while&on=5&rest=1{COLD}&x=open:090909090909:0"), 600);
        w.open = true;
        w.minutes(1);
        w.temp = Some(190);
        w.minutes(10);
        assert_eq!(w.ons, 0, "not while it is open");
        w.open = false;
        w.minutes(1);
        assert!(w.plug_on);
        w.open = true;
        w.minutes(1);
        assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Rule)));
        w.open = false;
        w.minutes(20);
        assert!(!w.plug_on, "waits until it has been warm");
        w.runs.again(P);
        w.minutes(1);
        assert!(w.plug_on);
    }

    #[test]
    fn a_set_time_counts_once() {
        let seven = "mode=for&on=3&rest=1&c=at:07:00/127";
        let mut w = World::new(seven, 418);
        w.minutes(30);
        assert_eq!(w.ons, 1);
        w.minutes(24 * 60);
        assert_eq!(w.ons, 2);
        // Saved just after: not for today
        let mut w = World::new(seven, 422);
        w.minutes(30);
        assert_eq!(w.ons, 0);
        // The power is out at seven, and the clock is set two minutes late
        for (gap, want) in [(180, 1), (600, 0)] {
            let mut w = World::new(&seven.replace("rest=1", "rest=30"), 419);
            let clock = w.clock.map(|c| c + gap);
            w.power_cut(gap);
            w.clock = None;
            w.minutes(1);
            assert_eq!(w.ons, 0);
            w.clock = clock;
            w.minutes(30);
            assert_eq!(w.ons, want, "{gap}");
            w.clock = clock;
            w.power_cut(0);
            w.minutes(30);
            assert_eq!(w.ons, want, "not twice, though the clock went back");
        }
        // Already ON, by a person
        let mut w = World::new(seven, 418);
        w.plug_on = true;
        w.minutes(3);
        w.plug_on = false;
        w.minutes(10);
        assert_eq!(w.ons, 0);
        w.minutes(24 * 60);
        assert_eq!(w.ons, 1, "the next day it does");
    }

    #[test]
    fn a_set_time_asks_the_other_conditions_once() {
        let form = format!("mode=for&on=3&rest=1&c=at:07:00/127{COLD}");
        let mut w = World::new(&form, 418);
        w.temp = Some(210);
        w.minutes(4);
        w.temp = Some(190);
        w.minutes(30);
        assert_eq!(w.ons, 0, "it was warm at seven");
        let mut w = World::new(&form, 418);
        w.temp = None;
        w.minutes(4);
        assert_eq!(w.ons, 0);
        w.temp = Some(190);
        w.minutes(30);
        assert_eq!(w.ons, 1, "known a little later");
        // Out of reach at seven, back at 7:03
        let mut w = World::new(&form, 418);
        w.temp = Some(190);
        w.reach = false;
        w.minutes(5);
        w.reach = true;
        w.minutes(1);
        assert_eq!(w.ons, 1);
    }

    #[test]
    fn a_whole_span() {
        // 22:00 to 6:00, on Mondays and Tuesdays
        let form = "mode=for&on=10&rest=10&win=22:00-06:00/6";
        let mut w = World::new(form, 1310);
        w.minutes(5);
        assert_eq!(w.ons, 0);
        w.minutes(7 * 60);
        assert_eq!((w.plug_on, w.ons, w.held.contains(P)), (true, 1, true), "without a break");
        w.minutes(60);
        assert_eq!((w.plug_on, w.ons), (true, 1));
        w.minutes(6);
        assert!(!w.plug_on);
        w.minutes(24 * 60);
        assert_eq!(w.ons, 1, "not on Wednesday");
        // Turned OFF by a person for tonight only; the restart at 3:00 does not matter
        let mut w = World::new(&form.replace("/6", "/127"), 1310);
        w.minutes(60);
        w.plug_on = false;
        w.minutes(60);
        w.power_cut(10);
        w.minutes(3 * 60);
        assert!(!w.plug_on);
        w.minutes(24 * 60);
        assert_eq!(w.ons, 2);
        // A person's ON outlives the span
        let mut w = World::new(&form.replace("/6", "/127"), 1310);
        w.minutes(60);
        assert!(w.pulses.switch_on(P, w.now));
        w.minutes(12 * 60);
        assert!(w.plug_on);
    }

    #[test]
    fn the_end_of_a_span_survives_a_power_cut() {
        let mut w = World::new("mode=for&on=10&rest=10&win=22:00-06:00/127", 1310);
        w.minutes(7 * 60 + 30);
        assert!(w.plug_on);
        w.reach = false;
        w.minutes(20);
        w.power_cut(60);
        w.clock = None;
        w.minutes(5);
        w.reach = true;
        w.minutes(15);
        assert!(!w.plug_on);
        // The clock is set back a little right at the end
        let mut w = World::new("mode=for&on=10&rest=10&win=10:00-11:00/127", 659);
        assert!(w.plug_on);
        while w.plug_on {
            w.step();
        }
        w.clock = w.clock.map(|c| c - 10);
        w.minutes(5);
        assert_eq!((w.plug_on, w.ons), (false, 1));
    }

    #[test]
    fn a_span_with_conditions() {
        let mut w = World::new(&format!("mode=while&on=5&rest=5{COLD}&win=10:00-11:00/127"), 590);
        w.temp = Some(190);
        w.minutes(9);
        assert!(!w.plug_on);
        w.minutes(3);
        assert!(w.plug_on);
        w.minutes(56);
        assert!(w.plug_on);
        w.minutes(3);
        assert!(!w.plug_on, "at the end, not five minutes later");
    }

    #[test]
    fn changing_a_row_ends_its_own_on() {
        let form = format!("mode=for&on=60&rest=1{COLD}");
        let mut w = World::new(&form, 600);
        w.temp = Some(190);
        w.minutes(2);
        assert!(w.plug_on);
        w.save(&form.replace(":200", ":150"));
        w.minutes(1);
        assert_eq!((w.plug_on, w.state()), (false, State::Ready));
        w.temp = Some(140);
        w.minutes(1);
        assert!(w.plug_on, "no wait and no rest");
        let mut row = *w.rows.get(P).unwrap();
        row.enabled = false;
        w.rows.set(row);
        w.minutes(1);
        assert!(!w.plug_on);
        // Changed again while the first change is still ending the ON
        for steps in 1..4 {
            let mut w = World::new(&form, 600);
            w.temp = Some(190);
            w.minutes(2);
            w.save(&form);
            for _ in 0..steps {
                w.step();
            }
            w.save(&form);
            w.minutes(1);
            assert_eq!((w.plug_on, w.state(), w.ons), (true, State::On, 2), "{steps}");
        }
        // A person's ON is left alone
        w.plug_on = true;
        w.minutes(1);
        w.save(&form);
        w.minutes(5);
        assert!(w.plug_on);
    }

    /// A row with a Bot, its meter (or door), and a clock. Two seconds per step
    struct Presses {
        rows: Rows,
        runs: Runs,
        now: u32,
        clock: Option<u64>,
        temp: Option<i16>,
        open: Option<bool>,
        ready: bool,
        pressed: Option<u32>,
        hour: Hour,
        n: u32,
    }

    impl Presses {
        fn new(form: &str, minute: u16) -> Self {
            let mut w = Self {
                rows: Rows::NONE, runs: Runs::default(), now: 100, clock: Some(tuesday(minute)),
                temp: Some(250), open: Some(false), ready: true, pressed: None, hour: Hour::NONE, n: 0,
            };
            w.save(form);
            w
        }
        fn save(&mut self, form: &str) {
            assert!(self.rows.set(Row::parse_form(&format!("plug=020202020202&en=1&mode=press&on=1&{form}")).unwrap()));
            self.runs.changed(&self.rows, P, self.now, self.clock.map(|c| Moment::from_stamp((c / 60) as u32)));
        }
        fn restart(&mut self) {
            let (b, n) = self.runs.to_bytes();
            (self.now, self.pressed, self.hour) = (0, None, Hour::NONE);
            self.runs = Runs::new(&self.rows, Some(&b[..n]), 0);
        }
        /// How often it was pressed meanwhile
        fn run(&mut self, secs: u32) -> u32 {
            let before = self.n;
            for _ in 0..secs / 2 {
                self.now += 2;
                self.clock = self.clock.map(|c| c + 2);
                let (temp, open) = (self.temp, self.open);
                let read = |m: Mac| match m[0] {
                    9 => open.map(|open| Sensor { moved_s: 9999, open, door_s: 0, bright: false }).map(|s| Reading {
                        age: 0, climate: None, sensor: Some(s),
                    }),
                    _ => temp.map(|deci_c| Reading { age: 0, climate: Some(Climate { deci_c, humidity: 50 }), sensor: None }),
                };
                let bot = Bot { ready: self.ready, pressed: self.pressed, autos: self.hour.count(self.now) };
                let row = *self.rows.get(P).unwrap();
                if self.runs.press(&row, bot, read, self.now, self.clock.map(|c| Moment::from_stamp((c / 60) as u32))) {
                    self.n += 1;
                    self.hour.add(self.now);
                    self.pressed = Some(self.now);
                }
            }
            self.n - before
        }
        fn state(&self) -> State {
            self.runs.state(P, self.now)
        }
    }
    const DOOR: &str = "&c=open:090909090909:0";

    #[test]
    fn a_bot_is_pressed_once_each_time() {
        let mut w = Presses::new(&format!("any=0&rest=5{COLD}"), 600);
        w.run(10);
        assert_eq!(w.state(), State::Ready);
        w.temp = Some(190);
        assert_eq!((w.run(4), matches!(w.state(), State::Rest(_)), w.run(7200)), (1, true, 0));
        assert_eq!(w.state(), State::Past);
        // About the limit is not over yet
        for t in [200, 199, 204, 199] {
            w.temp = Some(t);
            assert_eq!(w.run(60), 0, "{t}");
        }
        w.temp = Some(205);
        w.run(10);
        w.temp = Some(199);
        assert_eq!(w.run(60), 1);
        // While it rests, what begins is lost, also if it goes on
        w.temp = Some(250);
        w.run(10);
        w.temp = Some(190);
        assert_eq!(w.run(3600), 0);
    }

    #[test]
    fn a_bot_is_not_pressed_for_what_was_there_already() {
        let form = format!("any=0&rest=1{DOOR}");
        let mut w = Presses::new(&form, 600);
        w.open = Some(true);
        assert_eq!((w.run(600), w.state()), (0, State::Past), "when saved");
        w.open = Some(false);
        w.run(10);
        w.open = None;
        w.run(600);
        w.open = Some(true);
        assert_eq!(w.run(10), 1, "it opened while nothing was heard");
        w.open = None;
        w.run(600);
        w.open = Some(true);
        assert_eq!(w.run(600), 0, "only the signal came back");
        w.restart();
        assert_eq!(w.run(600), 0, "nor after a restart");
        w.save(&form);
        assert_eq!(w.run(600), 0, "saved again");
        w.open = Some(false);
        w.run(10);
        w.open = Some(true);
        assert_eq!(w.run(600), 1);
    }

    #[test]
    fn a_bot_at_a_set_time() {
        for any in [0, 1] {
            let mut w = Presses::new(&format!("any={any}&rest=5&c=at:07:00/127"), 6 * 60 + 58);
            assert_eq!((w.run(100), w.run(60), w.run(3600)), (0, 1, 0));
            // The power goes out just after it, and just before it
            w.clock = Some(tuesday(6 * 60 + 58) + 86400);
            assert_eq!(w.run(130), 1);
            w.restart();
            assert_eq!(w.run(600), 0, "not twice");
            w.clock = Some(tuesday(6 * 60 + 59) + 2 * 86400);
            w.run(10);
            w.restart();
            w.clock = w.clock.map(|c| c + 120);
            assert_eq!(w.run(60), 1, "a few minutes late");
            w.clock = Some(tuesday(6 * 60 + 59) + 3 * 86400);
            w.run(10);
            w.restart();
            w.clock = w.clock.map(|c| c + 900);
            assert_eq!(w.run(600), 0, "too late");
        }
        // Only if it is cold then
        let mut w = Presses::new(&format!("any=0&rest=5&c=at:07:00/127{COLD}"), 6 * 60 + 58);
        w.run(300);
        w.temp = Some(190);
        assert_eq!(w.run(3600), 0);
        w.clock = Some(tuesday(6 * 60 + 58) + 86400);
        assert_eq!(w.run(3600), 1, "cold all the time, but the time comes only once");
        // Cold, or at that time
        let mut w = Presses::new(&format!("any=1&rest=5&c=at:07:00/127{COLD}"), 6 * 60 + 40);
        w.run(10);
        w.temp = Some(190);
        assert_eq!((w.run(600), w.run(3600)), (1, 1));
    }

    #[test]
    fn a_bot_only_in_its_hours() {
        let mut w = Presses::new(&format!("any=0&rest=5&win=07:00-08:00/127{DOOR}"), 6 * 60 + 50);
        w.open = Some(true);
        assert_eq!((w.run(300), w.run(600), w.run(3000)), (0, 1, 0), "once when they begin");
        w.open = Some(false);
        w.run(1200);
        w.open = Some(true);
        assert_eq!(w.run(600), 0);
    }

    #[test]
    fn a_bot_that_is_not_ready() {
        for (minutes, presses) in [(3, 1), (6, 0)] {
            for form in [DOOR, "&c=at:10:01/127"] {
                let mut w = Presses::new(&format!("any=0&rest=1{form}"), 600);
                w.run(10);
                (w.ready, w.open) = (false, Some(true));
                assert_eq!(w.run(60 + minutes * 60), 0);
                w.ready = true;
                assert_eq!(w.run(3600), presses, "{form} {minutes}");
            }
        }
        // Over before it was ready
        let mut w = Presses::new(&format!("any=0&rest=1{DOOR}"), 600);
        w.run(10);
        (w.ready, w.open) = (false, Some(true));
        w.run(60);
        w.open = Some(false);
        w.run(60);
        w.ready = true;
        assert_eq!(w.run(600), 0);
    }

    #[test]
    fn a_person_pressed_the_bot() {
        let mut w = Presses::new(&format!("any=0&rest=10{DOOR}"), 600);
        w.run(10);
        w.pressed = Some(w.now);
        w.open = Some(true);
        assert_eq!((w.run(1200), w.state()), (0, State::Past), "ours would undo it");
        w.open = Some(false);
        w.run(10);
        w.open = Some(true);
        assert_eq!(w.run(60), 1);
    }

    const STAY: &str = "mode=stay&on=1&rest=1";

    #[test]
    fn stays_on_until_it_is_turned_off() {
        let form = format!("{STAY}{COLD}&x=temp:010101010101:>:230");
        let mut w = World::new(&form, 600);
        w.temp = Some(190);
        w.minutes(1);
        assert!(w.plug_on && w.held.is_empty());
        w.temp = Some(220);
        w.minutes(600);
        assert_eq!((w.plug_on, w.state(), w.ons), (true, State::On, 1), "past the restart at night, too");
        for _ in 0..2 {
            w.power_cut(60);
            w.minutes(60);
            assert_eq!((w.plug_on, w.state()), (true, State::On));
        }
        w.temp = None;
        w.minutes(60);
        assert!(w.plug_on, "cannot tell");
        w.temp = Some(240);
        w.minutes(1);
        assert!(!w.plug_on);
        w.temp = Some(190);
        w.minutes(1);
        assert_eq!((w.plug_on, w.ons), (true, 2), "it had been no since");
        // By a person
        for by_hand in [true, false] {
            if by_hand { w.plug_on = false } else { w.page_off() }
            w.minutes(1);
            w.power_cut(60);
            w.minutes(60);
            assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Person)));
            w.runs.again(P);
            w.minutes(1);
            assert!(w.plug_on);
        }
        // While we were not looking
        w.reach = false;
        w.plug_on = false;
        w.power_cut(600);
        w.minutes(5);
        w.reach = true;
        w.minutes(5);
        assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Person)));
    }

    #[test]
    fn stays_on_to_the_end_of_the_span() {
        let mut w = World::new(&format!("{STAY}{COLD}&win=17:00-23:00/127"), 16 * 60);
        w.temp = Some(190);
        w.minutes(59);
        assert!(!w.plug_on);
        w.minutes(2);
        w.temp = Some(250);
        w.minutes(350);
        assert_eq!((w.plug_on, w.ons, w.held.contains(P)), (true, 1, true));
        w.minutes(10);
        assert!(!w.plug_on);
        w.temp = Some(190);
        w.minutes(600);
        assert_eq!(w.ons, 1);
        w.minutes(480);
        assert!(w.plug_on);
        w.power_cut(60);
        w.run(20);
        assert!(!w.plug_on, "off first after a power cut");
    }

    #[test]
    fn what_stays_on_ends_with_its_row() {
        let form = format!("{STAY}{COLD}");
        let on = || {
            let mut w = World::new(&form, 600);
            w.temp = Some(190);
            w.minutes(2);
            assert!(w.plug_on);
            w.temp = Some(250);
            w
        };
        for cut in [false, true] {
            for reach in [false, true] {
                for new in [form.clone(), format!("mode=for&on=5&rest=1{COLD}"), format!("{STAY}{COLD}&win=09:00-20:00/127")] {
                    let mut w = on();
                    w.reach = reach;
                    w.save(&new);
                    if cut {
                        w.power_cut(5);
                    }
                    w.minutes(3);
                    assert!(reach || w.held.contains(P), "goes on trying");
                    w.reach = true;
                    w.minutes(3);
                    assert_eq!((w.plug_on, w.state()), (false, State::Ready), "{new} {cut} {reach}");
                    w.temp = Some(190);
                    w.minutes(2);
                    assert!(w.plug_on, "{new} {cut} {reach}");
                }
            }
            // No longer used
            let mut w = on();
            let mut row = *w.rows.get(P).unwrap();
            row.enabled = false;
            w.rows.set(row);
            if cut {
                w.power_cut(5);
            }
            w.minutes(1);
            assert!(!w.plug_on);
        }
        // Deleted, and the power goes out at once
        let mut w = on();
        assert_eq!(Runs::left_on(&w.rows, &w.stored).count(), 0);
        assert_eq!(Runs::left_on(&Rows::NONE, &w.stored).collect::<Vec<_>>(), [P]);
        assert!(w.runs.let_go(P) && !w.runs.let_go(P));
        // The power goes out while it is being turned OFF
        let mut w = on();
        w.save(&form);
        w.reach = false;
        w.step();
        w.temp = Some(190);
        w.power_cut(5);
        w.run(10);
        w.reach = true;
        w.minutes(2);
        assert_eq!((w.plug_on, w.ons), (true, 2), "nobody turned it off");
    }

    /// The base has room for three plugs, and all are taken
    fn fill(w: &mut World) {
        for i in 5..8 {
            assert!(w.pulses.start([i; 6], OnTime::from_secs(60).unwrap(), w.now));
        }
    }

    #[test]
    fn an_off_that_the_base_refuses_is_still_to_come() {
        for x in ["at:10:05/127", "open:090909090909:0"] {
            for cut in [false, true] {
                let mut w = World::new(&format!("{STAY}{COLD}&x={x}"), 600);
                w.temp = Some(190);
                w.minutes(3);
                assert!(w.plug_on);
                fill(&mut w);
                w.open = true;
                w.minutes(4);
                w.open = false;
                w.minutes(20);
                assert_eq!((w.plug_on, w.state()), (true, State::On), "no room yet");
                if cut {
                    w.power_cut(5); // the others are not ours to test: their OFFs fail, but there is room for none
                }
                w.pulses = Pulses::new(&Held::NONE, w.now);
                w.minutes(1);
                assert_eq!((w.plug_on, w.state()), (false, State::Wait(Cause::Rule)), "{x} {cut}");
            }
        }
    }

    #[test]
    fn deleted_and_added_again_at_once() {
        for heard in [true, false] {
            let mut w = World::new(&format!("{STAY}{COLD}"), 600);
            w.temp = Some(190);
            w.minutes(2);
            w.reach = heard;
            w.runs.changed(&Rows::NONE, P, w.now, None);
            w.save(&format!("{STAY}{COLD}"));
            w.runs.take_over(P, w.now);
            w.minutes(1);
            w.reach = true;
            w.minutes(6);
            assert_eq!((w.plug_on, w.state(), w.ons), (true, State::On, 2));
        }
    }

    #[test]
    fn what_happened_while_it_was_not_ours_does_not_count() {
        let mut w = Presses::new(&format!("any=1&rest=1&c=at:10:20/127{DOOR}"), 600);
        w.run(10);
        assert!(!w.runs.let_go(P));
        w.open = Some(true);
        (w.now, w.clock) = (w.now + 1260, w.clock.map(|c| c + 1260));
        assert_eq!(w.run(600), 0);
        w.open = Some(false);
        w.run(10);
        w.open = Some(true);
        assert_eq!(w.run(60), 1);
    }

    #[test]
    fn no_room_to_stay_on() {
        let mut w = World::new(&format!("{STAY}{COLD}"), 600);
        fill(&mut w);
        w.temp = Some(190);
        let before = w.writes;
        w.minutes(30);
        assert!(!w.plug_on && w.writes - before < 3, "{} writes", w.writes - before);
        w.pulses = Pulses::new(&Held::NONE, w.now);
        w.minutes(1);
        assert!(w.plug_on);
    }

    #[test]
    fn the_power_goes_out_just_before_the_off() {
        for new in [None, Some(format!("mode=for&on=5&rest=1{COLD}"))] {
            let mut w = World::new(&format!("{STAY}{COLD}&x=at:10:05/127"), 600);
            w.temp = Some(190);
            w.minutes(3);
            w.temp = Some(250);
            w.cut = true;
            if let Some(new) = &new {
                w.save(new);
            }
            w.minutes(60);
            assert!(!w.cut && !w.plug_on, "{new:?}");
        }
    }

    #[test]
    fn its_end_passes_while_the_power_is_out() {
        for (gap, on) in [(3, true), (6, false), (30, false), (4 * 60, false), (30 * 60, false), (3 * 24 * 60, false)] {
            // Cold since 10:00, OFF at 10:15. The power goes out at 10:10
            let mut w = World::new(&format!("{STAY}{COLD}&x=at:10:15/127"), 600);
            w.temp = Some(190);
            w.minutes(10);
            assert!(w.plug_on);
            w.power_cut(gap * 60);
            w.run(30);
            assert_eq!(w.plug_on, on, "{gap}");
            w.temp = Some(190);
            w.minutes(20);
            assert!(!w.plug_on, "{gap}");
        }
        // It did not pass: goes on, also over a day on which it does not count
        let mut w = World::new(&format!("{STAY}{COLD}&x=at:10:15/8"), 600); // Wednesday
        w.temp = Some(190);
        w.minutes(20);
        w.power_cut(60 * 60);
        w.minutes(60);
        assert!(w.plug_on);
        // Unheard so far: the time yesterday was before this ON
        w.power_cut(23 * 3600);
        w.minutes(5);
        assert!(!w.plug_on);
    }

    #[test]
    fn its_end_comes_after_the_clock_was_ahead() {
        for ahead in [5, 30, 60, 110, 130, 600] {
            // 10:00 is shown as 10:00 and more when it turns ON. OFF at 10:15
            let mut w = World::new(&format!("{STAY}{COLD}&x=at:10:15/127"), 600);
            w.clock = w.clock.map(|c| c + ahead * 60);
            w.temp = Some(190);
            w.minutes(3);
            assert_eq!((w.plug_on, w.ons), (true, 1), "{ahead}");
            w.clock = w.clock.map(|c| c - ahead * 60);
            w.minutes(8);
            assert!(w.plug_on, "{ahead}");
            w.minutes(6);
            assert!(!w.plug_on, "{ahead}");
        }
    }

    #[test]
    fn the_clock_goes_back_after_a_person_turned_it_off() {
        for end in ["", "&x=at:07:00/127"] {
            // ON at 1:30. At 2:00 it is 1:00 again
            let mut w = World::new(&format!("{STAY}&c=at:01:30/127{end}"), 85);
            w.minutes(35);
            assert_eq!((w.plug_on, w.ons), (true, 1));
            w.clock = w.clock.map(|c| c - 3600);
            w.minutes(5);
            assert!(w.plug_on);
            w.plug_on = false;
            w.minutes(60);
            assert_eq!((w.plug_on, w.ons), (false, 1), "{end}");
        }
    }

    #[test]
    fn without_a_clock_its_end_would_never_come() {
        for (end, over) in [("&x=at:23:00/127", true), ("&x=temp:010101010101:>:300&x=at:23:00/127", true), ("&x=temp:010101010101:>:300", false), ("", false)] {
            let mut w = World::new(&format!("{STAY}{COLD}{end}"), 600);
            w.temp = Some(190);
            w.minutes(10);
            let clock = w.clock;
            w.power_cut(60);
            w.clock = None;
            w.minutes(55);
            assert!(w.plug_on, "it may still come: {end}");
            w.minutes(10);
            assert_eq!(w.plug_on, !over, "{end}");
            // Nor is it turned ON again while nobody can tell when it would end
            w.temp = Some(250);
            w.minutes(5);
            w.temp = Some(190);
            w.minutes(300);
            assert_eq!(w.plug_on, !over, "{end}");
            w.clock = clock;
            w.temp = Some(250);
            w.minutes(5);
            w.temp = Some(190);
            w.minutes(5);
            assert!(w.plug_on, "as always again: {end}");
        }
        // The clock comes back in time
        let mut w = World::new(&format!("{STAY}{COLD}&x=at:23:00/127"), 600);
        w.temp = Some(190);
        w.minutes(10);
        for _ in 0..3 {
            let clock = w.clock.map(|c| c + 50 * 60);
            w.clock = None;
            w.minutes(50);
            w.clock = clock;
            w.minutes(2);
        }
        assert_eq!((w.plug_on, w.ons), (true, 1));
        // A person's is theirs
        let mut w = World::new(&format!("{STAY}{COLD}&x=at:23:00/127"), 600);
        w.plug_on = true;
        w.minutes(2);
        w.clock = None;
        w.minutes(300);
        assert_eq!((w.plug_on, w.state()), (true, State::Person));
    }

    #[test]
    fn the_clock_is_set_to_another_time() {
        // How often it turns ON or presses, however wrong the clock was (minutes)
        for jump in [180i64, -90, -300, 1440 * 3, -1440 * 3] {
            let mut w = World::new("mode=for&on=3&rest=1&c=at:12:00/127", 11 * 60 + 50);
            w.minutes(20);
            assert_eq!(w.ons, 1);
            w.clock = w.clock.map(|c| c.saturating_add_signed(jump * 60));
            w.minutes(3);
            assert_eq!((w.ons, w.plug_on), (1, false), "{jump}: not at once");
            // A timed ON ends after its time, whatever the clock says
            w.page_on(10);
            w.minutes(2);
            assert!(w.plug_on);
            w.clock = w.clock.map(|c| c.saturating_add_signed(-jump * 60));
            w.minutes(7);
            assert!(w.plug_on, "{jump}");
            w.minutes(2);
            assert!(!w.plug_on, "{jump}");
            // Tomorrow as always
            w.minutes(24 * 60);
            assert_eq!(w.ons - 1, 2, "{jump}");
        }
    }

    #[test]
    fn what_stays_on_ends_unheard() {
        let mut w = World::new(&format!("{STAY}{COLD}&x=at:10:05/127"), 600);
        w.temp = Some(190);
        w.minutes(3);
        w.reach = false;
        w.minutes(30);
        assert!(w.held.contains(P));
        w.reach = true;
        w.minutes(6);
        assert!(!w.plug_on);
    }

    #[test]
    fn a_person_and_what_stays_on() {
        // Theirs is left alone, also after a restart
        let mut w = World::new(&format!("{STAY}{COLD}&x=at:12:00/127"), 600);
        w.plug_on = true;
        w.temp = Some(190);
        w.minutes(10);
        w.power_cut(5);
        w.minutes(300);
        assert_eq!((w.plug_on, w.state()), (true, State::Person));
        // Ours, but they take it over: then the row does not end it
        let mut w = World::new(&format!("{STAY}{COLD}&x=at:12:00/127"), 600);
        w.temp = Some(190);
        w.minutes(10);
        assert!(w.pulses.switch_on(P, w.now));
        w.minutes(300);
        assert_eq!((w.plug_on, w.state()), (true, State::Person));
        // OFF again before the plug was heard ON
        let mut w = World::new(&format!("{STAY}{COLD}"), 600);
        w.temp = Some(190);
        while !w.plug_on {
            w.step();
        }
        w.plug_on = false;
        w.minutes(10);
        assert_eq!((w.ons, w.state()), (1, State::Wait(Cause::Person)));
        // It does not answer
        let mut w = World::new(&format!("{STAY}{COLD}"), 600);
        w.temp = Some(190);
        w.step();
        w.reach = false;
        w.minutes(5);
        w.reach = true;
        w.minutes(2);
        assert_eq!((w.plug_on, w.state()), (true, State::On));
    }

    #[test]
    fn what_is_stored() {
        let mut w = World::new(&format!("mode=for&on=10&rest=1{COLD}"), 600);
        w.temp = Some(190);
        w.minutes(1);
        w.plug_on = false;
        w.minutes(1);
        assert_eq!(w.state(), State::Wait(Cause::Person));
        let state = |b: Option<&[u8]>| Runs::new(&w.rows, b, 0).state(P, 9999);
        assert_eq!(state(Some(&w.stored)), State::Wait(Cause::Person));
        assert_eq!(state(None), State::Ready);
        assert_eq!(state(Some(&w.stored[1..])), State::Wait(Cause::Person), "unreadable: rather wait");
        let mut other = w.stored.clone();
        other[0] = 9;
        assert_eq!(state(Some(&other)), State::Ready);
    }

    /// Whatever happens: no panic, the promise in `step` holds, and once everyone leaves it alone our ON ends
    #[test]
    fn random_events() {
        let mut seed = 12345u32;
        let mut dice = |n: u32| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            seed % n
        };
        let mut worked = [0; 8];
        for round in 0..480 {
            let form = [
                format!("mode=for&on=3&rest=1{COLD}"),
                format!("mode=while&on=2&rest=1{COLD}&win=10:00-10:40/127"),
                "mode=for&on=2&rest=1&c=at:10:05,10:20,10:30/127".into(),
                "mode=for&on=1&rest=0&win=10:10-10:50/127".into(),
                PASSING.into(),
                format!("mode=while&on=2&rest=1{COLD}&x=open:090909090909:0&x=at:10:15,10:40/127&xall=1"),
                format!("{STAY}{COLD}&x=temp:010101010101:>:220&x=at:10:20/127"),
                format!("{STAY}{COLD}&win=10:00-10:40/127"),
            ][round % 8].clone();
            let mut w = World::new(&form, 595);
            let mut ours = false;
            for _ in 0..200 {
                match dice(15) {
                    0 => w.plug_on = !w.plug_on,
                    1 => w.page_off(),
                    2 => _ = w.pulses.start(P, OnTime::from_secs(60).unwrap(), w.now),
                    3 => _ = w.pulses.switch_on(P, w.now),
                    4 => w.power_cut(dice(200).into()),
                    5 => w.reach = !w.reach,
                    6 => w.temp = [None, Some(190), Some(210)][dice(3) as usize],
                    7 => w.save(&form),
                    8 => w.clock = w.clock.map(|c| c + 20 - u64::from(dice(40))),
                    9 => w.runs.again(P),
                    10 => w.moving = !w.moving,
                    12 => w.open = !w.open,
                    11 => w.daylight = !w.daylight,
                    _ => {}
                }
                w.run(2 + dice(120));
                ours |= w.runs.is_mine(P);
            }
            worked[round % 8] += u32::from(ours);
            w.reach = true;
            w.temp = Some(250);
            w.moving = false;
            let held = w.held.contains(P);
            w.clock = Some(tuesday(1200));
            w.minutes(200);
            assert!(!w.runs.is_mine(P));
            assert!(!held || !w.plug_on, "{form}");
        }
        assert!(worked.iter().all(|&n| n > 5), "{worked:?}");
    }
}
