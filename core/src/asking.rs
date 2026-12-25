//! When to ask which server for the time. The caller asks one server at a time, for as long as [`Asking::check`] says so.
//!
//! - The clock is not set: at once, one server after another, then less and less often
//! - The clock is set: twice a day. If no server answers, once an hour. The clock itself is off by less than a second a day
//! - After an ordinary restart the clock goes on. All devices of a time zone restart at 3:00, so each waits for a different
//!   while: those who run the servers ask not to come all at once, nor at a set time of day
//!
//! A server that does not answer, or says that we should not ask, is not asked again until all the others were.

/// How long to wait for an answer (including the delay of up to 5 seconds before it asks). ESP-IDF would repeat the
/// question about 30 seconds after the first
pub const WAIT_S: u32 = 20;
/// While the clock is not set: this many tries without a pause. After that the internet is probably down
const QUICK_TRIES: u32 = 6;
const SLOW_S: u32 = 150;
/// After this long without an answer, even less often
const LONG_S: u32 = 3600;
const RARE_S: u32 = 900;
/// Between answers
pub const EVERY_S: u32 = 12 * 3600;
/// The clock is set, but no server has answered
const AGAIN_S: u32 = 3600;
/// After a restart with the clock still set: at least, and up to this much longer
const FIRST_S: u32 = 300;
const SPREAD_S: u32 = 3300;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Do {
    /// Nothing changes: the question under way goes on
    Nothing,
    /// Begin to ask this one (its place in the list)
    Ask(usize),
    /// No question is under way any more
    Stop,
}

/// All times are seconds since boot
#[derive(Debug)]
pub struct Asking {
    servers: u32,
    /// Which one is next
    server: u32,
    /// Since when the one before that has been asked. None: none is
    asked: Option<u32>,
    next: u32,
    /// How many in a row did not answer, and since when
    failed: u32,
    since: u32,
}

impl Asking {
    /// `keeps_time`: the clock is set, and was carried over a restart properly. `random`: any number
    pub fn new(servers: usize, now: u32, keeps_time: bool, random: u32) -> Self {
        let next = if keeps_time { now + FIRST_S + random % SPREAD_S } else { now };
        Self { servers: (servers as u32).max(1), server: 0, asked: None, next, failed: 0, since: next }
    }

    /// Every few seconds while connected. `set`: the clock is set. `answered`: the server being asked has set it
    pub fn check(&mut self, now: u32, set: bool, answered: bool) -> Do {
        if let Some(at) = self.asked {
            if answered && set {
                // Stays with the one that answers
                self.server = (self.server + self.servers - 1) % self.servers;
                (self.asked, self.failed, self.next, self.since) = (None, 0, now + EVERY_S, now + EVERY_S);
                return Do::Stop;
            }
            if now.saturating_sub(at) < WAIT_S {
                return Do::Nothing;
            }
            self.asked = None;
            self.failed += 1;
            self.next = at + self.pause(now, set);
            if now < self.next {
                return Do::Stop;
            }
        }
        if now < self.next {
            return Do::Nothing;
        }
        let server = self.server;
        self.server = (server + 1) % self.servers;
        self.asked = Some(now);
        Do::Ask(server as usize)
    }

    /// From one question without an answer to the next question
    fn pause(&self, now: u32, set: bool) -> u32 {
        if set {
            return if self.failed.is_multiple_of(self.servers) { AGAIN_S } else { WAIT_S };
        }
        match () {
            _ if self.failed < QUICK_TRIES => WAIT_S,
            _ if now.saturating_sub(self.since) < LONG_S => SLOW_S,
            _ => RARE_S,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs for so long, looking every 5 seconds. `answers`: whether a server answers at a time. It takes 6 seconds.
    /// Returns when which server was asked
    fn run(a: &mut Asking, from: u32, to: u32, mut set: bool, answers: impl Fn(usize, u32) -> bool) -> Vec<(u32, usize)> {
        let (mut asked, mut open) = (Vec::new(), None::<(usize, u32)>);
        for now in (from..to).step_by(5) {
            let answered = open.is_some_and(|(s, at)| now >= at + 6 && answers(s, now));
            set |= answered;
            match a.check(now, set, answered) {
                Do::Nothing => {}
                Do::Stop => open = None,
                Do::Ask(s) => {
                    open = Some((s, now));
                    asked.push((now, s));
                }
            }
        }
        asked
    }

    const HOUR: u32 = 3600;

    #[test]
    fn at_once_after_the_power_came_back() {
        let mut a = Asking::new(2, 10, false, 1234);
        assert_eq!(run(&mut a, 10, 30 * HOUR, false, |_, _| true), [(10, 0), (20 + EVERY_S, 0), (30 + 2 * EVERY_S, 0)]);
    }

    #[test]
    fn some_time_after_a_restart() {
        for random in [0, 1, 1000, SPREAD_S - 1, u32::MAX] {
            let mut a = Asking::new(2, 10, true, random);
            let asked = run(&mut a, 10, 2 * HOUR, true, |_, _| true);
            assert_eq!(asked.len(), 1);
            assert!((FIRST_S + 10..=HOUR + 15).contains(&asked[0].0), "{asked:?}");
        }
        let first = |random| run(&mut Asking::new(2, 0, true, random), 0, 2 * HOUR, true, |_, _| true)[0].0;
        assert_ne!(first(100), first(2000));
    }

    #[test]
    fn the_other_one_if_the_first_does_not_answer() {
        // Also after a restart, when the clock is set already
        for set in [false, true] {
            let mut a = Asking::new(2, 0, set, 0);
            let asked = run(&mut a, 0, 14 * HOUR, set, |s, _| s == 1);
            let from = if set { FIRST_S } else { 0 };
            assert_eq!(asked[..2], [(from, 0), (from + WAIT_S, 1)]);
            assert_eq!(asked[2].1, 1, "stays with the one that answers");
            assert_eq!(asked.len(), 3);
        }
    }

    #[test]
    fn it_falls_silent_after_days() {
        let mut a = Asking::new(2, 0, false, 0);
        let asked = run(&mut a, 0, 20 * HOUR, false, |s, now| s == 1 || now < HOUR);
        assert_eq!(asked.iter().map(|a| a.1).collect::<Vec<_>>(), [0, 0, 1]);
        assert_eq!(asked[2].0 - asked[1].0, WAIT_S);
    }

    #[test]
    fn never_too_often() {
        // NICT: 20 an hour on average. While the clock is set, half an hour apart (NTP Pool, for anybody)
        for servers in [1, 2, 3] {
            let asked = run(&mut Asking::new(servers, 0, false, 0), 0, 48 * HOUR, false, |_, _| false);
            for s in 0..servers {
                let of = |from| asked.iter().filter(|a| a.1 == s && (from..from + HOUR).contains(&a.0)).count();
                assert!((0..47 * HOUR).step_by(60).all(|t| of(t) <= if servers == 1 { 30 } else { 16 }), "{servers} {s}");
                assert!((HOUR + SLOW_S..47 * HOUR).step_by(60).all(|t| of(t) <= 5));
            }
            let asked = run(&mut Asking::new(servers, 0, true, 0), 0, 48 * HOUR, true, |_, _| false);
            for s in 0..servers {
                let mine: Vec<u32> = asked.iter().filter(|a| a.1 == s).map(|a| a.0).collect();
                assert!(mine.len() > 40 && mine.windows(2).all(|w| w[1] - w[0] >= 1800), "{servers} {s}");
            }
        }
    }

    #[test]
    fn a_nonsense_answer_does_not_count() {
        let mut a = Asking::new(2, 0, false, 0);
        assert_eq!(a.check(0, false, false), Do::Ask(0));
        assert_eq!(a.check(5, false, true), Do::Nothing);
        assert_eq!(a.check(20, false, false), Do::Ask(1));
    }
}
