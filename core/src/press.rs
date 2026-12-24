//! Pressing a Bot once. A press cannot be taken back or checked, and pressing twice may undo it.
//! So it is sent again only while the command has certainly not gone out, and never late.
//! Kept in memory only: after a restart nothing is pressed.

use crate::limit::{Hour, GAP_S, MAX_PER_HOUR};
use crate::Mac;

/// A press that a person asked for and that could not be sent for this long is given up
pub const TRY_FOR_S: u32 = 10;
/// The same for one of the app's own. Nobody stands there and wonders, and nobody would ask again
pub const TRY_AUTO_S: u32 = 60;

/// What a Bot with a password wants instead of the password: its CRC-32. It opens the Bot just as well, so never show it
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Key(pub [u8; 4]);

impl Key {
    /// None unless it is 1 to 20 visible ASCII characters
    pub fn new(password: &str) -> Option<Self> {
        let ok = (1..=20).contains(&password.len()) && password.bytes().all(|b| b.is_ascii_graphic());
        ok.then(|| {
            let crc = password.bytes().fold(!0u32, |crc, b| {
                (0..8).fold(crc ^ u32::from(b), |c, _| if c & 1 == 1 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 })
            });
            Self((!crc).to_be_bytes())
        })
    }
}

/// The command for one press, and its length
pub fn command(key: Option<Key>) -> ([u8; 7], usize) {
    match key {
        None => ([0x57, 0x01, 0x00, 0, 0, 0, 0], 3),
        Some(Key([a, b, c, d])) => ([0x57, 0x11, a, b, c, d, 0x00], 7),
    }
}

/// How one attempt to send ended
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sent {
    /// The Bot said it did it
    Done,
    /// Failed before the command was written
    NotSent,
    /// Written, but no answer came
    Unknown,
    /// The Bot refused, with this code
    Refused(u8),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Waiting,
    Done,
    /// It may or may not have pressed
    Unsure,
    Failed,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Done => "done",
            Self::Unsure => "unsure",
            Self::Failed => "failed",
        }
    }
}

/// The current or last press. One at a time
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Press {
    pub bot: Mac,
    pub state: State,
    /// When it was asked for, or when it ended (seconds since boot)
    pub at: u32,
    /// The code the Bot refused with (7 = it has a password, 9 = wrong password), or 0
    pub why: u8,
}

#[derive(Debug, Default)]
pub struct Presser {
    last: Option<Press>,
    /// How long to try
    for_s: u32,
    /// Each Bot, when it was last pressed or may have been, and the app's own presses. If there are more Bots, the one
    /// pressed the longest ago is forgotten
    pressed: [Option<(Mac, u32, Hour)>; COUNTED],
    /// The press under way is the app's own
    auto: bool,
}

const COUNTED: usize = 4;

impl Presser {
    pub const fn new() -> Self {
        Self { last: None, for_s: TRY_FOR_S, pressed: [None; COUNTED], auto: false }
    }

    pub fn last(&self) -> Option<Press> {
        self.last
    }

    pub fn is_idle(&self) -> bool {
        !self.last.is_some_and(|p| p.state == State::Waiting)
    }

    /// When this Bot was last pressed or may have been, as far as we remember. Not while a press is still to come
    pub fn pressed(&self, bot: Mac) -> Option<u32> {
        let waiting = self.last.is_some_and(|p| p.bot == bot && p.state == State::Waiting);
        self.pressed.iter().flatten().find(|p| p.0 == bot && !waiting).map(|p| p.1)
    }

    /// Asks for one press, to be tried for `for_s` seconds. False while another is waiting
    pub fn ask(&mut self, bot: Mac, for_s: u32, now: u32) -> bool {
        let free = self.is_idle();
        if free {
            (self.for_s, self.auto) = (for_s, false);
            self.last = Some(Press { bot, state: State::Waiting, at: now, why: 0 });
        }
        free
    }

    /// [`Presser::ask`], not asked for by a person. Within the limits of [`crate::limit`]
    pub fn ask_auto(&mut self, bot: Mac, now: u32) -> bool {
        let done = self.rested(bot, now) && self.autos(bot, now) < MAX_PER_HOUR && self.ask(bot, TRY_AUTO_S, now);
        self.auto |= done;
        done
    }

    /// How often the app pressed it in the last hour
    pub fn autos(&self, bot: Mac, now: u32) -> u8 {
        self.pressed.iter().flatten().find(|a| a.0 == bot).map_or(0, |a| a.2.count(now))
    }

    /// Whether the last press is over for long enough
    pub fn rested(&self, bot: Mac, now: u32) -> bool {
        self.pressed(bot).is_none_or(|at| now >= at + GAP_S)
    }

    /// Gives up on a press of this Bot that has not gone out yet
    pub fn cancel(&mut self, bot: Mac) {
        if self.last.is_some_and(|p| p.bot == bot) {
            self.for_s = 0;
        }
    }

    /// The Bot to press now. Gives up on a press that has waited too long
    pub fn due(&mut self, now: u32) -> Option<Mac> {
        let p = self.last.as_mut().filter(|p| p.state == State::Waiting)?;
        if now.saturating_sub(p.at) >= self.for_s {
            (p.state, p.at) = (State::Failed, now);
            return None;
        }
        Some(p.bot)
    }

    pub fn sent(&mut self, how: Sent, now: u32) {
        let Some(p) = self.last.as_mut().filter(|p| p.state == State::Waiting) else { return };
        let state = match how {
            Sent::NotSent => return, // `due` decides whether there is time for another try
            Sent::Done => State::Done,
            Sent::Unknown => State::Unsure,
            Sent::Refused(_) => State::Failed,
        };
        if let Sent::Refused(code) = how {
            p.why = code;
        }
        (p.state, p.at) = (state, now);
        let bot = p.bot;
        if state != State::Failed {
            let own = self.pressed.iter().position(|a| a.is_some_and(|a| a.0 == bot));
            let oldest = || (0..COUNTED).min_by_key(|&i| self.pressed[i].map(|a| a.1));
            if let Some(slot) = own.or_else(oldest).and_then(|i| self.pressed.get_mut(i)) {
                let mut hour = slot.filter(|a| a.0 == bot).map_or(Hour::NONE, |a| a.2);
                if self.auto {
                    hour.add(now);
                }
                *slot = Some((bot, now, hour));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const A: Mac = [1; 6];
    const B: Mac = [2; 6];

    #[test]
    fn commands() {
        assert!(Key::new("123456789").unwrap().0 == [0xCB, 0xF4, 0x39, 0x26]); // the usual check value
        // A real Bot accepted this one
        assert_eq!(command(Key::new("test1")), ([0x57, 0x11, 0x8A, 0xB2, 0xDC, 0xE2, 0x00], 7));
        assert_eq!(command(None).0[..command(None).1], [0x57, 0x01, 0x00]);
        for bad in ["", "a b", "あ", "123456789012345678901"] {
            assert!(Key::new(bad).is_none());
        }
    }

    #[test]
    fn presses_once() {
        let mut p = Presser::new();
        assert_eq!(p.due(0), None);
        assert!(p.ask(A, TRY_FOR_S, 5));
        assert!(!p.ask(B, TRY_FOR_S, 5) && !p.ask(A, TRY_FOR_S, 5)); // a double tap is one press
        assert_eq!(p.due(5), Some(A));
        p.sent(Sent::Done, 7);
        assert_eq!((p.due(8), p.last().unwrap().state, p.last().unwrap().at), (None, State::Done, 7));
        assert!(p.ask(B, TRY_FOR_S, 9));
    }

    #[test]
    fn never_again_once_it_may_have_gone_out() {
        for (how, state) in
            [(Sent::Done, State::Done), (Sent::Unknown, State::Unsure), (Sent::Refused(3), State::Failed)]
        {
            let mut p = Presser::new();
            p.ask(A, TRY_FOR_S, 0);
            p.due(0);
            p.sent(how, 1);
            assert!((1..100).all(|t| p.due(t).is_none()));
            p.sent(Sent::Done, 50); // a stray report changes nothing
            assert_eq!(p.last().unwrap().state, state);
            assert_eq!(p.last().unwrap().why, if let Sent::Refused(c) = how { c } else { 0 });
        }
    }

    #[test]
    fn an_app_that_goes_wild_is_held_back_but_a_person_is_not() {
        let mut p = Presser::new();
        let mut n = 0;
        for now in 0..3600 {
            if p.ask_auto(A, now) {
                p.sent(Sent::Done, now);
                n += 1;
                assert!(!p.ask_auto(A, now + GAP_S - 1));
            }
        }
        assert_eq!((n, p.autos(A, 3600), p.autos(B, 3600)), (MAX_PER_HOUR, MAX_PER_HOUR, 0));
        assert!(!p.ask_auto(A, 3650) && p.ask(A, TRY_FOR_S, 3650));
        p.sent(Sent::Done, 3651);
        // Others do not make it forget, unless there are too many
        for (i, m) in [B, [3; 6], [4; 6]].into_iter().enumerate() {
            assert!(p.ask_auto(m, 3660 + i as u32));
            p.sent(Sent::Done, 3660 + i as u32);
        }
        assert!(!p.ask_auto(B, 3669), "another one was pressed in between");
        assert!(p.ask_auto(B, 3670));
        p.sent(Sent::Refused(3), 3670);
        assert_eq!((p.autos(A, 3670), p.autos(B, 3670)), (MAX_PER_HOUR, 1));
    }

    #[test]
    fn canceled() {
        let mut p = Presser::new();
        p.ask(A, TRY_AUTO_S, 0);
        p.cancel(B);
        assert_eq!((p.due(TRY_AUTO_S - 1), p.pressed(A)), (Some(A), None));
        p.cancel(A);
        assert_eq!((p.due(5), p.is_idle(), p.pressed(A)), (None, true, None));
        assert!(p.ask(B, TRY_FOR_S, 6));
        assert_eq!(p.due(7), Some(B));
        p.sent(Sent::Unknown, 8);
        assert_eq!((p.pressed(A), p.pressed(B)), (None, Some(8)));
    }

    #[test]
    fn retries_only_what_was_not_sent_and_never_late() {
        let mut p = Presser::new();
        p.ask(A, TRY_FOR_S, 100);
        for t in 100..100 + TRY_FOR_S {
            assert_eq!(p.due(t), Some(A));
            p.sent(Sent::NotSent, t);
        }
        assert_eq!(p.due(100 + TRY_FOR_S), None);
        assert_eq!(p.last().unwrap().state, State::Failed);
        assert!(p.is_idle());
    }
}
