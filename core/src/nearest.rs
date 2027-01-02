//! Which thermometer to show while nobody has said which: the one whose signal is the strongest, as that is most likely the
//! one in this room. The strength of one device jumps about by 15 dB, so what is shown changes only for a good reason.

use crate::Mac;

/// Another one has to be this much stronger (dB)
const STRONGER: i16 = 10;
/// and stay so for this long (seconds)
const FOR_S: u32 = 30;
/// Right after boot it does not have to: whichever was heard first is there by chance (seconds since boot)
const SETTLING_S: u32 = 60;

/// Tell it all that are heard now with `hear`, then ask with `pick`
#[derive(Debug, Default)]
pub struct Nearest {
    shown: Option<Mac>,
    /// Much stronger than the one shown, and since when
    rival: Option<(Mac, u32)>,
    /// From `hear`, until `pick`
    shown_rssi: Option<i8>,
    best: Option<(Mac, i8)>,
}

impl Nearest {
    pub const fn new() -> Self {
        Self { shown: None, rival: None, shown_rssi: None, best: None }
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
        let shown_rssi = self.shown_rssi.take();
        let Some((best, rssi)) = self.best.take() else {
            (self.shown, self.rival) = (None, None);
            return None;
        };
        let change = match shown_rssi {
            // Nothing shown yet, or it is not heard any more
            None => true,
            Some(s) if i16::from(rssi) < i16::from(s) + STRONGER => {
                self.rival = None;
                false
            }
            Some(_) => {
                let since = match self.rival {
                    Some((mac, since)) if mac == best => since,
                    _ => now_s,
                };
                self.rival = Some((best, since));
                now_s < SETTLING_S || now_s.saturating_sub(since) >= FOR_S
            }
        };
        if change {
            (self.shown, self.rival) = (Some(best), None);
        }
        self.shown
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROOM: Mac = [1; 6];
    const FAR: Mac = [2; 6];

    fn pick(n: &mut Nearest, now_s: u32, heard: &[(Mac, i8)]) -> Option<Mac> {
        heard.iter().for_each(|&(mac, rssi)| n.hear(mac, rssi));
        n.pick(now_s)
    }

    #[test]
    fn the_first_one_heard_after_boot_gives_way_to_the_one_in_the_room() {
        let mut n = Nearest::new();
        assert_eq!(pick(&mut n, 1, &[]), None);
        assert_eq!(pick(&mut n, 2, &[(FAR, -85)]), Some(FAR));
        assert_eq!(pick(&mut n, 3, &[(FAR, -85), (ROOM, -50)]), Some(ROOM));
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
        assert_eq!(pick(&mut n, 5, &[(ROOM, -60), (FAR, -62)]), Some(ROOM));
        for s in 6..600 {
            let (a, b) = if s % 2 == 0 { (-65, -56) } else { (-56, -65) };
            assert_eq!(pick(&mut n, s, &[(ROOM, a), (FAR, b)]), Some(ROOM));
        }
    }

    #[test]
    fn a_much_stronger_one_has_to_stay_so() {
        let mut n = Nearest::new();
        pick(&mut n, 100, &[(ROOM, -60)]);
        assert_eq!(pick(&mut n, 110, &[(ROOM, -80), (FAR, -60)]), Some(ROOM));
        // Once back, it counts anew
        assert_eq!(pick(&mut n, 130, &[(ROOM, -60), (FAR, -60)]), Some(ROOM));
        assert_eq!(pick(&mut n, 145, &[(ROOM, -80), (FAR, -60)]), Some(ROOM));
        assert_eq!(pick(&mut n, 174, &[(ROOM, -80), (FAR, -60)]), Some(ROOM));
        assert_eq!(pick(&mut n, 175, &[(ROOM, -80), (FAR, -60)]), Some(FAR));
    }

    #[test]
    fn one_not_heard_any_more_is_replaced_at_once_and_comes_back() {
        let mut n = Nearest::new();
        pick(&mut n, 100, &[(ROOM, -50), (FAR, -90)]);
        assert_eq!(pick(&mut n, 500, &[(FAR, -90)]), Some(FAR));
        assert_eq!(pick(&mut n, 510, &[(ROOM, -50), (FAR, -90)]), Some(FAR));
        assert_eq!(pick(&mut n, 540, &[(ROOM, -50), (FAR, -90)]), Some(ROOM));
        assert_eq!(pick(&mut n, 900, &[]), None);
    }
}
