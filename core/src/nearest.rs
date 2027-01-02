//! Which thermometer to show while nobody has said which: the one whose signal is the strongest, as that is most likely the
//! one in this room. The strength of one device jumps about by 15 dB, so what is shown changes only for a good reason.

use crate::Mac;

/// Another one has to be this much stronger (dB)
const STRONGER: i16 = 10;
/// and stay so for this long (seconds)
const FOR_S: u32 = 30;
/// Right after boot, until SETTLING_S, this is enough: whichever was heard first is there by chance
const FOR_SETTLING_S: u32 = 3;
const SETTLING_S: u32 = 60;
/// Not asked for longer than this (the picture was off): what was before says nothing about the time between
const PAUSE_S: u32 = 5;

/// Tell it all that are heard now with `hear`, then ask with `pick`
#[derive(Debug, Default)]
pub struct Nearest {
    shown: Option<Mac>,
    /// Since when another one is much stronger. Not which: two that are about as strong take turns at being the best
    rival_since: Option<u32>,
    asked_s: u32,
    /// From `hear`, until `pick`
    shown_rssi: Option<i8>,
    best: Option<(Mac, i8)>,
}

impl Nearest {
    pub const fn new() -> Self {
        Self { shown: None, rival_since: None, asked_s: 0, shown_rssi: None, best: None }
    }

    /// Something else says which to show. Once it does not any more, the choice goes on from there
    pub fn follow(&mut self, mac: Mac) {
        (self.shown, self.rival_since) = (Some(mac), None);
    }

    pub fn hear(&mut self, mac: Mac, rssi: i8) {
        if self.shown == Some(mac) {
            self.shown_rssi = Some(rssi);
        }
        if self.best.is_none_or(|(_, b)| rssi > b) {
            self.best = Some((mac, rssi));
        }
    }

    /// The one to show. None if none was heard
    pub fn pick(&mut self, now_s: u32) -> Option<Mac> {
        if now_s.saturating_sub(self.asked_s) > PAUSE_S {
            self.rival_since = None;
        }
        self.asked_s = now_s;
        let shown_rssi = self.shown_rssi.take();
        let Some((best, rssi)) = self.best.take() else {
            (self.shown, self.rival_since) = (None, None);
            return None;
        };
        let change = match shown_rssi {
            // Nothing shown yet, or it is not heard any more
            None => true,
            Some(s) if i16::from(rssi) < i16::from(s) + STRONGER => {
                self.rival_since = None;
                false
            }
            Some(_) => {
                let since = *self.rival_since.get_or_insert(now_s);
                let long = if now_s < SETTLING_S { FOR_SETTLING_S } else { FOR_S };
                now_s.saturating_sub(since) >= long
            }
        };
        if change {
            (self.shown, self.rival_since) = (Some(best), None);
        }
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Mac = [1; 6];
    const FAR: Mac = [2; 6];
    const ROOM2: Mac = [3; 6];

    fn pick(n: &mut Nearest, now_s: u32, heard: &[(Mac, i8)]) -> Option<Mac> {
        heard.iter().for_each(|&(mac, rssi)| n.hear(mac, rssi));
        n.pick(now_s)
    }

    /// Asks every second, as long as `heard` stays so. The second in which `want` was shown first
    fn until(n: &mut Nearest, from_s: u32, to_s: u32, heard: &[(Mac, i8)], want: Mac) -> Option<u32> {
        (from_s..=to_s).find(|&s| pick(n, s, heard) == Some(want))
    }

    #[test]
    fn the_first_one_heard_after_boot_gives_way_to_the_one_in_the_room() {
        let mut n = Nearest::new();
        assert_eq!(pick(&mut n, 1, &[]), None);
        assert_eq!(pick(&mut n, 2, &[(FAR, -85)]), Some(FAR));
        assert_eq!(until(&mut n, 3, 50, &[(FAR, -85), (ROOM, -50)], ROOM), Some(6));
    }

    #[test]
    fn the_order_does_not_matter() {
        for heard in [[(FAR, -95), (ROOM, -55)], [(ROOM, -55), (FAR, -95)]] {
            assert_eq!(pick(&mut Nearest::new(), 1000, &heard), Some(ROOM));
        }
    }

    #[test]
    fn two_about_as_strong_do_not_take_turns() {
        let mut n = Nearest::new();
        assert_eq!(pick(&mut n, 5, &[(ROOM, -60), (ROOM2, -62)]), Some(ROOM));
        for s in 6..600 {
            // Jumping by 15 dB, each two seconds long
            let (a, b) = if s / 2 % 2 == 0 { (-67, -52) } else { (-52, -67) };
            assert_eq!(pick(&mut n, s, &[(ROOM, a), (ROOM2, b)]), Some(ROOM), "{s}");
        }
    }

    #[test]
    fn a_much_stronger_one_has_to_stay_so() {
        let mut n = Nearest::new();
        let weaker = [(ROOM, -80), (FAR, -60)];
        pick(&mut n, 100, &[(ROOM, -60)]);
        assert_eq!(until(&mut n, 101, 130, &weaker, FAR), None);
        // Once back, it counts anew
        assert_eq!(pick(&mut n, 131, &[(ROOM, -60), (FAR, -60)]), Some(ROOM));
        assert_eq!(until(&mut n, 132, 200, &weaker, FAR), Some(162));
    }

    #[test]
    fn two_stronger_ones_that_take_turns_do_not_keep_a_weak_one_shown() {
        let mut n = Nearest::new();
        pick(&mut n, 100, &[(FAR, -90)]);
        let changed = (101..200).find(|&s| {
            let (a, b) = if s % 2 == 0 { (-55, -60) } else { (-60, -55) };
            pick(&mut n, s, &[(FAR, -90), (ROOM, a), (ROOM2, b)]) != Some(FAR)
        });
        assert_eq!(changed, Some(131));
    }

    #[test]
    fn ten_db_are_enough_and_nine_are_not() {
        for (rssi, want) in [(-71, None), (-70, Some(131))] {
            let mut n = Nearest::new();
            pick(&mut n, 100, &[(ROOM, -80)]);
            assert_eq!(until(&mut n, 101, 300, &[(ROOM, -80), (ROOM2, rssi)], ROOM2), want);
        }
    }

    #[test]
    fn goes_on_with_the_one_that_was_followed() {
        let mut n = Nearest::new();
        pick(&mut n, 100, &[(FAR, -63)]);
        n.follow(ROOM);
        let both = [(FAR, -63), (ROOM, -56)];
        assert_eq!(until(&mut n, 5000, 5100, &both, FAR), None);
        // One in another room gives way
        n.follow(FAR);
        assert_eq!(until(&mut n, 6000, 6100, &[(FAR, -90), (ROOM, -56)], ROOM), Some(6030));
    }

    #[test]
    fn time_in_which_nobody_asked_does_not_count() {
        let mut n = Nearest::new();
        let weaker = [(ROOM, -80), (FAR, -60)];
        pick(&mut n, 100, &[(ROOM, -60)]);
        assert_eq!(pick(&mut n, 101, &weaker), Some(ROOM));
        assert_eq!(until(&mut n, 30_000, 30_100, &weaker, FAR), Some(30_030));
    }

    #[test]
    fn one_not_heard_any_more_is_replaced_at_once_and_comes_back() {
        let mut n = Nearest::new();
        let both = [(ROOM, -50), (FAR, -90)];
        pick(&mut n, 100, &both);
        assert_eq!(pick(&mut n, 500, &[(FAR, -90)]), Some(FAR));
        assert_eq!(until(&mut n, 501, 600, &both, ROOM), Some(531));
        assert_eq!(pick(&mut n, 900, &[]), None);
    }
}
