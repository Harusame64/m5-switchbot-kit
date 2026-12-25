//! When to ask which server for the time. One question is one packet: nothing here or below repeats it.
//!
//! - The clock is not set: at once, one server after another, then less and less often
//! - The clock is set: twice a day. If no server answers, once an hour. The clock itself is off by about a second a day at most
//! - After an ordinary restart the clock goes on. All devices of a time zone restart at 3:00, so each waits for a different
//!   while: those who run the servers ask not to come all at once, nor at a set time of day
//! - A server that says that we should not ask is left alone for a day, or until the next restart
//! - After a crash the clock is set anew. Not at once, or a device that crashes again and again would ask each time

/// From one question to the next while looking for a server that answers
pub const WAIT_S: u32 = 20;
/// While the clock is not set: this many tries like that. After that the internet is probably down
const QUICK_TRIES: u32 = 6;
const SLOW_S: u32 = 150;
/// After this long without an answer, even less often
const LONG_S: u32 = 3600;
const RARE_S: u32 = 900;
/// Between answers
pub const EVERY_S: u32 = 12 * 3600;
/// The clock is set, but no server has answered
const AGAIN_S: u32 = 3600;
/// The same server at the soonest, also when it is the only one left: while trying quickly, and after that
const SAME_QUICK_S: u32 = 2 * WAIT_S;
const SAME_S: u32 = 2 * SLOW_S;
const REFUSED_S: u32 = 24 * 3600;

/// How the clock came over the last restart
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clock {
    /// Not at all: the power was off
    Lost,
    /// Not at all: we crashed
    Crashed,
    Kept,
    /// Kept, but another server was just chosen: people want to see whether it answers
    Chosen,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Got {
    Time,
    /// Also if its name could not be found
    Nothing,
    Refused,
}

/// Whether there is a time, and whether anybody confirms it, are two things
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Unknown,
    /// From before the restart. Not confirmed since
    Kept,
    /// The last question was answered
    Confirmed,
    /// The clock goes on, but none of the servers answered
    Unconfirmed,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Unknown => "unknown",
            State::Kept => "kept",
            State::Confirmed => "confirmed",
            State::Unconfirmed => "unconfirmed",
        }
    }
}

/// How it went since the start. All times are seconds since boot
#[derive(Debug, Clone, Copy, Default)]
pub struct SoFar {
    /// How many questions there were (packets, unless the name was not found), and when the last answer came
    pub asked: u32,
    pub answered_at: Option<u32>,
    /// How many in a row were not answered, up to now
    pub failed: u32,
    /// How many servers there are
    pub servers: u32,
}

impl SoFar {
    /// `set`: the clock is set now
    pub fn state(&self, set: bool) -> State {
        match self.answered_at {
            _ if !set => State::Unknown,
            _ if self.failed > 0 && self.failed >= self.servers => State::Unconfirmed,
            None => State::Kept,
            Some(_) => State::Confirmed,
        }
    }
}

/// All times are seconds since boot
#[derive(Debug, Clone, Copy)]
pub struct Asking<const N: usize> {
    /// Which one is next
    server: usize,
    next: u32,
    /// Since when we have been trying
    since: u32,
    /// Leave each alone until then
    not_before: [u32; N],
    pub so_far: SoFar,
}

impl<const N: usize> Asking<N> {
    /// `random`: any number
    pub fn new(now: u32, clock: Clock, random: u32) -> Self {
        let next = now + match clock {
            Clock::Lost | Clock::Chosen => 0,
            Clock::Crashed => 60 + random % 120,
            Clock::Kept => 300 + random % 3300,
        };
        Self { server: 0, next, since: next, not_before: [0; N], so_far: SoFar { servers: N as u32, ..SoFar::default() } }
    }

    /// Every few seconds while connected. The place in the list of the server to ask now. Then tell [`Self::got`]
    pub fn due(&mut self, now: u32) -> Option<usize> {
        if now < self.next {
            return None;
        }
        let free = (0..N).map(|i| (self.server + i) % N).find(|&s| now >= self.not_before[s]);
        let Some(server) = free else {
            self.next = self.not_before.iter().copied().min().unwrap_or(now + REFUSED_S);
            return None;
        };
        self.server = server;
        self.so_far.asked += 1;
        Some(server)
    }

    /// `asked_at`: when the question was over. `set`: the clock is set now
    pub fn got(&mut self, asked_at: u32, set: bool, got: Got) {
        if got == Got::Time && set {
            // Stays with the one that answers
            (self.so_far.failed, self.so_far.answered_at) = (0, Some(asked_at));
            (self.next, self.since) = (asked_at + EVERY_S, asked_at + EVERY_S);
            return;
        }
        self.so_far.failed += 1;
        self.not_before[self.server] = asked_at + match () {
            _ if got == Got::Refused => REFUSED_S,
            _ if set => AGAIN_S,
            _ if self.so_far.failed < QUICK_TRIES => SAME_QUICK_S,
            _ => SAME_S,
        };
        self.server = (self.server + 1) % N;
        self.next = asked_at + match () {
            _ if set || self.so_far.failed < QUICK_TRIES => WAIT_S,
            _ if asked_at.saturating_sub(self.since) < LONG_S => SLOW_S,
            _ => RARE_S,
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: u32 = 3600;

    /// Runs for so long, looking every 5 seconds. Returns when which server was asked
    fn run<const N: usize>(a: &mut Asking<N>, from: u32, to: u32, mut set: bool, answer: impl Fn(usize, u32) -> Got) -> Vec<(u32, usize)> {
        let (mut asked, before) = (Vec::new(), a.so_far.asked);
        for now in (from..to).step_by(5) {
            if let Some(s) = a.due(now) {
                asked.push((now, s));
                let got = answer(s, now);
                set |= got == Got::Time;
                a.got(now, set, got);
            }
        }
        assert_eq!((a.so_far.asked - before) as usize, asked.len());
        asked
    }

    #[test]
    fn at_once_after_the_power_came_back() {
        let mut a = Asking::<2>::new(10, Clock::Lost, 1234);
        assert_eq!(a.so_far.state(false), State::Unknown);
        assert_eq!(run(&mut a, 10, 30 * HOUR, false, |_, _| Got::Time), [(10, 0), (10 + EVERY_S, 0), (10 + 2 * EVERY_S, 0)]);
        assert_eq!(a.so_far.state(true), State::Confirmed);
    }

    #[test]
    fn some_time_after_a_restart() {
        let first = |clock, random| {
            let mut a = Asking::<2>::new(10, clock, random);
            assert_eq!(a.so_far.state(clock == Clock::Kept), if clock == Clock::Kept { State::Kept } else { State::Unknown });
            let asked = run(&mut a, 10, 2 * HOUR, clock == Clock::Kept, |_, _| Got::Time);
            assert_eq!(asked.len(), 1);
            asked[0].0
        };
        for random in [0, 1, 1000, 3299, u32::MAX] {
            assert!((310..=HOUR + 15).contains(&first(Clock::Kept, random)));
            assert!((70..=195).contains(&first(Clock::Crashed, random)));
        }
        assert_ne!(first(Clock::Kept, 100), first(Clock::Kept, 2000));
    }

    #[test]
    fn the_other_one_if_the_first_does_not_answer() {
        for clock in [Clock::Lost, Clock::Kept] {
            let mut a = Asking::<2>::new(0, clock, 0);
            let asked = run(&mut a, 0, 14 * HOUR, clock == Clock::Kept, |s, _| if s == 1 { Got::Time } else { Got::Nothing });
            let from = if clock == Clock::Kept { 300 } else { 0 };
            // Stays with the one that answers
            assert_eq!(asked, [(from, 0), (from + WAIT_S, 1), (from + WAIT_S + EVERY_S, 1)]);
        }
    }

    #[test]
    fn another_one_was_chosen() {
        let mut a = Asking::<1>::new(5, Clock::Chosen, 1234);
        assert_eq!(run(&mut a, 5, 60, true, |_, _| Got::Nothing), [(5, 0)]);
        assert_eq!(a.so_far.state(true), State::Unconfirmed);
    }

    #[test]
    fn one_silent_server_is_not_all() {
        let mut a = Asking::<2>::new(0, Clock::Chosen, 0);
        run(&mut a, 0, WAIT_S - 1, true, |_, _| Got::Nothing);
        assert_eq!((a.so_far.failed, a.so_far.state(true)), (1, State::Kept));
        run(&mut a, WAIT_S - 1, 2 * WAIT_S - 1, true, |_, _| Got::Nothing);
        assert_eq!((a.so_far.failed, a.so_far.state(true)), (2, State::Unconfirmed));
    }

    #[test]
    fn it_falls_silent_later() {
        let mut a = Asking::<2>::new(0, Clock::Lost, 0);
        let asked = run(&mut a, 0, 13 * HOUR, false, |s, now| if s == 1 || now < HOUR { Got::Time } else { Got::Nothing });
        assert_eq!(asked, [(0, 0), (EVERY_S, 0), (EVERY_S + WAIT_S, 1)]);
        run(&mut a, 13 * HOUR, 26 * HOUR, true, |_, _| Got::Nothing);
        assert_eq!(a.so_far.state(true), State::Unconfirmed);
    }

    /// The most questions to one server within any hour
    fn most(asked: &[(u32, usize)], server: usize, from: u32) -> usize {
        let mine: Vec<u32> = asked.iter().filter(|a| a.1 == server && a.0 >= from).map(|a| a.0).collect();
        mine.iter().map(|t| mine.iter().filter(|u| (*t..t + HOUR).contains(u)).count()).max().unwrap_or(0)
    }

    #[test]
    fn never_too_often() {
        // NICT: 20 an hour on average
        let asked = run(&mut Asking::<2>::new(0, Clock::Lost, 0), 0, 48 * HOUR, false, |_, _| Got::Nothing);
        for s in 0..2 {
            assert!(most(&asked, s, 0) <= 15 && most(&asked, s, 2 * HOUR) <= 2, "{s}");
        }
        let asked = run(&mut Asking::<2>::new(0, Clock::Kept, 0), 0, 48 * HOUR, true, |_, _| Got::Nothing);
        for s in 0..2 {
            assert_eq!(most(&asked, s, 0), 1);
        }
    }

    #[test]
    fn a_server_that_refuses_is_left_alone() {
        for clock in [Clock::Lost, Clock::Kept] {
            let set = clock == Clock::Kept;
            // Only one of them: the other one has to do
            let mut a = Asking::<2>::new(0, clock, 0);
            let asked = run(&mut a, 0, 23 * HOUR, set, |s, _| if s == 0 { Got::Refused } else { Got::Nothing });
            assert_eq!(asked.iter().filter(|a| a.1 == 0).count(), 1);
            assert!(asked.len() > 20);
            // NICT: 20 an hour. Nor twice in a row while the clock is set
            assert!(most(&asked, 1, 0) <= if set { 1 } else { 18 }, "{asked:?}");
            // Both
            let asked = run(&mut Asking::<2>::new(0, clock, 0), 0, 47 * HOUR, set, |_, _| Got::Refused);
            assert_eq!(asked.len(), 4, "each once a day: {asked:?}");
        }
    }

    #[test]
    fn with_a_single_server() {
        let mut a = Asking::<1>::new(0, Clock::Lost, 0);
        let asked = run(&mut a, 0, 48 * HOUR, false, |_, _| Got::Nothing);
        assert_eq!(asked[..4], [(0, 0), (40, 0), (80, 0), (120, 0)]);
        assert!(most(&asked, 0, 0) <= 18 && most(&asked, 0, 2 * HOUR) <= 4);
        assert_eq!((a.so_far.state(false), a.so_far.failed as usize), (State::Unknown, asked.len()));
        let mut a = Asking::<1>::new(0, Clock::Lost, 0);
        let asked = run(&mut a, 0, 15 * HOUR, false, |_, now| if now < HOUR { Got::Time } else { Got::Nothing });
        assert_eq!(asked.iter().map(|a| a.0).collect::<Vec<_>>(), [0, 12 * HOUR, 13 * HOUR, 14 * HOUR]);
    }

    #[test]
    fn restarting_again_and_again() {
        // Every 50 seconds. Nobody is asked, unless the clock is lost each time
        for (clock, most) in [(Clock::Kept, 0), (Clock::Crashed, 0), (Clock::Lost, 3)] {
            for random in [0, 7, u32::MAX] {
                let asked = run(&mut Asking::<2>::new(5, clock, random), 5, 50, clock == Clock::Kept, |_, _| Got::Nothing);
                assert!(asked.len() <= most);
            }
        }
    }

    #[test]
    fn a_time_that_cannot_be_does_not_count() {
        let mut a = Asking::<2>::new(0, Clock::Lost, 0);
        assert_eq!(a.due(0), Some(0));
        a.got(0, false, Got::Time);
        assert_eq!((a.so_far.state(false), a.so_far.answered_at, a.due(19), a.due(20)), (State::Unknown, None, None, Some(1)));
    }
}
