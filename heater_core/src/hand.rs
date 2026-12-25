//! What shaking the device and pressing its button mean. The first shake shows home mode (a house), the next one the
//! address of the page. While the house shows, the button switches home mode. Moving alone never switches anything.
use sbl_core::art::Picture;

/// How long the house shows after the last shake or press
pub const SHOW_MS: u32 = 10_000;
/// A press this soon after the house came up is still from shaking
const STILL_MS: u32 = 500;

#[derive(Debug, Clone, Copy)]
struct Shown {
    /// When it came up (ms)
    since: u32,
    /// The last shake or press (ms)
    at: u32,
    pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Card {
    /// How long it has been showing (ms)
    pub age: u32,
    /// Whether the button was pressed since it came up. What went wrong before that is old news
    pub pressed: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Press {
    /// Switch home mode
    Home,
    /// The house does not show, so the press is not for it
    Address,
    Nothing,
}

/// `now` is milliseconds since boot (may wrap around)
#[derive(Debug, Clone, Copy, Default)]
pub struct Hand(Option<Shown>);

impl Hand {
    pub const fn new() -> Self {
        Self(None)
    }

    /// None if the house does not show. `busy`: home mode is being switched, so it stays until the result is there
    pub fn card(&mut self, now: u32, busy: bool) -> Option<Card> {
        let s = self.0.as_mut()?;
        if busy && s.pressed {
            s.at = now;
        }
        // A shake or press from the other thread may be a little later than `now`
        if now.wrapping_sub(s.at) as i32 >= SHOW_MS as i32 {
            self.0 = None;
            return None;
        }
        Some(Card { age: (now.wrapping_sub(s.since) as i32).max(0) as u32, pressed: s.pressed })
    }

    /// True if the address is to be shown
    pub fn shaken(&mut self, now: u32) -> bool {
        let next = self.card(now, false).is_some();
        self.0 = (!next).then_some(Shown { since: now, at: now, pressed: false });
        next
    }

    pub fn press(&mut self, now: u32) -> Press {
        let Some(card) = self.card(now, false) else { return Press::Address };
        if card.age < STILL_MS {
            return Press::Nothing;
        }
        if let Some(s) = &mut self.0 {
            (s.at, s.pressed) = (now, true);
        }
        Press::Home
    }
}

/// Home mode as far as we know
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Home {
    /// None until AWS has told us
    pub on: Option<bool>,
    pub busy: bool,
    pub failed: bool,
}

/// A house: orange with a light inside in home mode, otherwise gray. It blinks while switching, and is red if home mode
/// is not known or could not be switched. The dots below, apart from it so that they do not look like a part of it: the
/// first of two things to go through by shaking
pub fn house(home: Home, age: u32) -> Picture {
    const HOUSE: [u8; 5] = [0b00100, 0b11111, 0b01010, 0, 0];
    let dark = home.busy && age % 600 >= 300;
    let (wall, door) = match home.on {
        _ if home.failed && !home.busy => ([16, 0, 0], [0; 3]),
        None => ([16, 0, 0], [0; 3]),
        Some(true) => ([20, 7, 0], [18, 16, 4]),
        Some(false) => ([6, 6, 7], [0; 3]),
    };
    core::array::from_fn(|y| {
        core::array::from_fn(|x| match (y, x) {
            (4, 1) => [9, 9, 9],
            (4, 3) => [2, 2, 2],
            _ if dark => [0; 3],
            (2, 2) => door,
            _ if HOUSE[y] >> (4 - x) & 1 == 1 => wall,
            _ => [0; 3],
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn home_mode_then_the_address_and_around_again() {
        let mut h = Hand::new();
        assert_eq!(h.press(0), Press::Address, "a press alone switches nothing");
        assert!(!h.shaken(1_000));
        assert_eq!(h.card(1_500, false), Some(Card { age: 500, pressed: false }));
        assert!(h.shaken(2_000));
        assert_eq!(h.card(2_000, false), None);
        assert_eq!(h.press(2_100), Press::Address);
        assert!(!h.shaken(3_000));
    }

    #[test]
    fn it_goes_away_by_itself() {
        let mut h = Hand::new();
        h.shaken(0);
        assert!(h.card(SHOW_MS - 1, false).is_some());
        assert_eq!(h.press(SHOW_MS), Press::Address, "too late: nobody sees the house any more");
        assert!(!h.shaken(SHOW_MS + 1), "starts again at home mode");
        assert_eq!(h.press(SHOW_MS + 100), Press::Nothing, "still shaking");
        assert_eq!(h.press(SHOW_MS + 5_000), Press::Home);
        assert!(h.card(2 * SHOW_MS + 4_000, false).is_some_and(|c| c.pressed), "a press keeps it");
        assert_eq!(h.card(2 * SHOW_MS + 5_000, false), None);
    }

    #[test]
    fn it_stays_until_the_result_is_there() {
        let mut h = Hand::new();
        h.shaken(0);
        assert_eq!(h.press(1_000), Press::Home);
        for t in (1_000..60_000).step_by(500) {
            assert!(h.card(t, true).is_some());
        }
        assert!(h.card(65_000, false).is_some());
        assert_eq!(h.card(70_000, false), None);
        // Switched on the page meanwhile: that does not keep it
        h.shaken(80_000);
        assert_eq!(h.card(80_000 + SHOW_MS, true), None);
    }

    #[test]
    fn the_clock_may_wrap_around_or_be_a_little_behind() {
        let mut h = Hand::new();
        h.shaken(u32::MAX - 100);
        assert_eq!(h.card(399, false).map(|c| c.age), Some(500));
        assert_eq!(h.press(1_000), Press::Home);
        assert!(h.card(990, false).is_some());
    }

    #[test]
    fn the_states_look_different() {
        let home = |on, busy, failed| house(Home { on, busy, failed }, 0);
        let all = [home(Some(true), false, false), home(Some(false), false, false), home(None, false, false)];
        assert!(all[0] != all[1] && all[1] != all[2] && all[0] != all[2]);
        assert_eq!(home(Some(true), false, true), all[2]);
        let busy = Home { on: Some(true), busy: true, failed: false };
        assert_eq!(house(busy, 0), all[0]);
        assert_eq!(house(busy, 300)[..4], Picture::default()[..4]);
        assert!(all.iter().flatten().flatten().flatten().all(|&v| v <= sbl_core::art::MAX));
    }
}
