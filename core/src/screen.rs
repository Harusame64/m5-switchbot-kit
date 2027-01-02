//! What a display (on devices which have one) shows. How it is drawn is in the crate `sbl-screen`

/// The name of the device's own Wi-Fi in setup mode
pub const SETUP_SSID: &str = "m5-switchbot-kit";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scene<'a> {
    /// Setup mode: how to join our own Wi-Fi. The password
    Setup(&'a str),
    /// Where the pages are. The IP address
    Address(&'a str),
    Offline,
    /// The button is being held: in so many seconds setup mode begins. 0: now
    Holding(u8),
    /// The idle picture of the app, as on the 25 LEDs
    Picture(&'a crate::art::Picture),
    /// A picture made for the display
    View(View),
    /// A picture of the user
    Own(Own),
    /// What the button operates, while the device is being handled
    Card(Card),
    /// Nothing for a while, so the light behind the display goes off. Not the same as a black picture:
    /// some of the pictures blink
    Off,
}

/// See [`Own::dots`]
pub type ReadDots = fn(u8, usize, &mut [u8]) -> bool;

/// A picture that somebody sent to the device, and what is drawn over it
#[derive(Debug, Clone, Copy)]
pub struct Own {
    /// Reads from picture number `which`, from this byte on; false if it cannot. It has 128x128 dots of two bytes
    /// (5-6-5, the high one first), line by line. None: there is no picture yet
    pub dots: Option<ReadDots>,
    pub which: u8,
    /// Another number for another picture, also if it took the place of one
    pub stamp: u32,
    /// Darker, because the plug is OFF and there is only a picture for ON
    pub dim: bool,
    /// Whether the temperature is shown
    pub number: bool,
    pub deci_c: Option<i16>,
    pub on: bool,
    /// As in [`View`]
    pub since: u32,
}

impl Own {
    /// By the number, without reading the dots
    fn key(&self) -> (bool, u32, bool, bool, Option<i16>, bool, u32) {
        (self.dots.is_some(), self.stamp, self.dim, self.number, self.deci_c, self.on, self.since)
    }
}

impl PartialEq for Own {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

impl Eq for Own {}

impl core::hash::Hash for Own {
    fn hash<H: core::hash::Hasher>(&self, to: &mut H) {
        self.key().hash(to);
    }
}

/// See [`crate::art::card`], which shows the same on LEDs
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Card {
    pub bot: bool,
    pub look: crate::art::Look,
    /// Which one it is, of how many
    pub i: u8,
    pub of: u8,
    pub deci_w: u16,
    /// Since it was picked (ms)
    pub age: u32,
}

/// The pictures made for the display
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Look {
    Room = 0,
    Game = 1,
    Anime = 2,
    // 3 to 6 were the seasons of the room once, and may still be stored
    Tank = 7,
    Train = 8,
    Rabbits = 9,
}

impl Look {
    pub const ALL: [Look; 6] = [Look::Room, Look::Game, Look::Anime, Look::Tank, Look::Train, Look::Rabbits];
    pub fn name(self) -> &'static str {
        match self {
            Look::Room => "room",
            Look::Game => "game",
            Look::Anime => "anime",
            Look::Tank => "tank",
            Look::Train => "train",
            Look::Rabbits => "rabbits",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == s)
    }
    pub fn from_code(c: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|l| *l as u8 == c)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Season {
    Spring = 1,
    Summer = 2,
    Autumn = 3,
    Winter = 4,
}

impl Season {
    pub const ALL: [Season; 4] = [Season::Spring, Season::Summer, Season::Autumn, Season::Winter];

    pub fn name(self) -> &'static str {
        match self {
            Season::Spring => "spring",
            Season::Summer => "summer",
            Season::Autumn => "autumn",
            Season::Winter => "winter",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.name() == s)
    }
    pub fn from_code(c: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|x| *x as u8 == c)
    }

    /// In Japan, by the month and the day. Spring if not known yet
    pub fn of(date: Option<(u8, u8)>) -> Self {
        match date.map(|d| d.0) {
            Some(6..=8) => Season::Summer,
            Some(9..=11) => Season::Autumn,
            Some(12 | 1 | 2) => Season::Winter,
            _ => Season::Spring,
        }
    }
}

/// Who is in the room, in the train and in the game
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum Pet {
    Cat = 0,
    White = 1,
    Brown = 2,
    Lop = 3,
    Panda = 4,
}

impl Pet {
    pub const ALL: [Pet; 5] = [Pet::Cat, Pet::White, Pet::Brown, Pet::Lop, Pet::Panda];

    pub fn name(self) -> &'static str {
        match self {
            Pet::Cat => "cat",
            Pet::White => "white",
            Pet::Brown => "brown",
            Pet::Lop => "lop",
            Pet::Panda => "panda",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|x| x.name() == s)
    }
    pub fn from_code(c: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|x| *x as u8 == c)
    }
}

/// Days with something more in the picture
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Feast {
    Christmas,
    NewYear,
}

impl Feast {
    /// By the month and the day
    pub fn of(date: Option<(u8, u8)>) -> Option<Self> {
        match date? {
            (12, 24 | 25) => Some(Feast::Christmas),
            (1, 1..=7) => Some(Feast::NewYear),
            _ => None,
        }
    }
}

/// What a [`Look`] shows at one moment
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct View {
    pub look: Look,
    /// Goes on all the time (ms), for what moves
    pub ms: u32,
    pub on: bool,
    /// How long it has been ON or OFF (ms), up to [`SETTLED_MS`]. That long if it was so from the start
    pub since: u32,
    /// How far the runner of the game or the train has come (dots)
    pub far: u32,
    /// 0.1 degrees. None: not known
    pub deci_c: Option<i16>,
    /// Of the day. None: not known
    pub minute: Option<u16>,
    pub season: Season,
    /// Only in winter
    pub feast: Option<Feast>,
    pub pet: Pet,
}

pub const SETTLED_MS: u32 = 1_000;

/// Keeps what a [`View`] needs from one to the next
#[derive(Debug)]
pub struct Stage {
    on: Option<bool>,
    /// When it was last turned ON or OFF (ms)
    turned: Option<u32>,
    last: u32,
    /// In 1/1000 dots
    far: u64,
}

impl Stage {
    /// Dots a second
    const WALK: u32 = 42;
    const RUN: u32 = 76;
    const TRAIN: u32 = 90;

    #[allow(clippy::new_without_default)]
    pub const fn new() -> Self {
        Self { on: None, turned: None, last: 0, far: 0 }
    }

    /// `season`: always this one. None: by the date
    #[allow(clippy::too_many_arguments)]
    pub fn view(&mut self, look: Look, pet: Pet, season: Option<Season>, ms: u32, on: bool, deci_c: Option<i16>, minute: Option<u16>, date: Option<(u8, u8)>) -> View {
        let gap = ms.wrapping_sub(self.last);
        if self.on.is_some_and(|was| was != on) {
            // While it was not shown (at night) is not just now
            self.turned = (gap < SETTLED_MS).then_some(ms);
        }
        self.on = Some(on);
        // After it was not shown for a while the runner goes on from where it was
        let step = gap.min(100);
        self.last = ms;
        let since = self.turned.map_or(SETTLED_MS, |at| ms.wrapping_sub(at).min(SETTLED_MS));
        self.far += u64::from(step * match (look, on) {
            // It takes a moment to go and to stop
            (Look::Train, true) => Self::TRAIN * since / SETTLED_MS,
            (Look::Train, false) => Self::TRAIN * (SETTLED_MS - since) / SETTLED_MS,
            (_, true) => Self::RUN,
            (_, false) => Self::WALK,
        });
        if since == SETTLED_MS {
            self.turned = None; // or it would come round again after 49 days
        }
        // Where nothing moves fast, fewer pictures do, and leave more time for the rest of the device
        let every = match look {
            _ if since < SETTLED_MS => 1,
            Look::Game => 1,
            Look::Rabbits if on => 33,
            Look::Train if on => 1,
            Look::Anime if on => 1,
            _ => 66,
        };
        let ms = ms % 14_400_000 / every * every;
        let season = season.unwrap_or(Season::of(date));
        let feast = Feast::of(date).filter(|_| season == Season::Winter);
        // Starts anew after 3 hours or more: what is far away is drawn with less exact numbers
        View { look, ms, on, since, far: if matches!(look, Look::Game | Look::Train) { (self.far / 1000 % 1_000_000) as u32 } else { 0 }, deci_c, minute, season, feast, pet }
    }
}

/// The setting `screen`: the minutes (1-60) without a touch after which the display goes off, in ms.
/// `off`: never, Some(None). Anything else is malformed: None
#[allow(clippy::option_option)]
pub fn parse_rest(s: &str) -> Option<Option<u32>> {
    if s == "off" {
        return Some(None);
    }
    let ok = !s.is_empty() && !s.starts_with('0') && s.bytes().all(|b| b.is_ascii_digit());
    let minutes = s.parse().ok().filter(|m| ok && (1..=60u32).contains(m))?;
    Some(Some(minutes * 60_000))
}

#[cfg(test)]
mod tests {
    use super::{parse_rest, Feast, Look, Pet, Season, Stage, SETTLED_MS};

    #[test]
    fn minutes_until_the_display_rests() {
        assert_eq!(parse_rest("off"), Some(None));
        assert_eq!(parse_rest("1"), Some(Some(60_000)));
        assert_eq!(parse_rest("5"), Some(Some(300_000)));
        assert_eq!(parse_rest("60"), Some(Some(3_600_000)));
        for bad in ["", "0", "61", "05", "+5", "-5", "5 ", "5m", "Off", "99999999999"] {
            assert_eq!(parse_rest(bad), None, "{bad}");
        }
    }

    #[test]
    fn names_and_codes_of_the_looks() {
        for l in Look::ALL {
            assert_eq!(Look::from_name(l.name()), Some(l));
            assert_eq!(Look::from_code(l as u8), Some(l));
        }
        assert_eq!(Look::from_name(""), None);
        assert_eq!([3, 4, 5, 6, 10].map(Look::from_code), [None; 5]);
        for p in Pet::ALL {
            assert_eq!((Pet::from_name(p.name()), Pet::from_code(p as u8)), (Some(p), Some(p)));
        }
        for s in Season::ALL {
            assert_eq!(Season::from_name(s.name()), Some(s));
            assert_eq!(Season::from_code(s as u8), Some(s));
        }
        assert_eq!((Season::from_name("auto"), Season::from_code(0)), (None, None));
    }

    #[test]
    fn what_changes_from_one_view_to_the_next() {
        let mut s = Stage::new();
        let mut at = |ms, on| s.view(Look::Game, Pet::Cat, None, ms, on, Some(215), None, None);
        // On from the start: nothing has just happened
        assert_eq!(at(5_000, true).since, SETTLED_MS);
        let far = at(5_100, true).far;
        assert_eq!(at(5_200, true).far, far + 7);
        let v = at(5_300, false);
        assert_eq!((v.on, v.since), (false, 0));
        assert_eq!(at(5_400, false).since, 100);
        assert_eq!(at(6_300, false).since, SETTLED_MS);
        // Turned while nothing was shown
        assert_eq!(at(15_300, true).since, SETTLED_MS);
        assert_eq!(at(15_350, false).since, 0);
        // The quiet ones stay the same for a moment
        let mut s = Stage::new();
        let quiet: Vec<_> = (0..100).map(|i| s.view(Look::Room, Pet::Cat, None, i * 10, true, None, None, None)).collect();
        assert_eq!(quiet.iter().zip(&quiet[1..]).filter(|(a, b)| a != b).count(), 15);
        // The character moves smoothly only while it is ON
        let many = |on| (0..99u32).map(|i| Stage::new().view(Look::Anime, Pet::Cat, None, i * 10, on, None, None, None).ms).collect::<std::collections::HashSet<_>>().len();
        assert_eq!((many(true), many(false)), (99, 15));
        let mut s = Stage::new();
        let mut at = |ms, on| s.view(Look::Game, Pet::Cat, None, ms, on, Some(215), None, None);
        at(15_300, false);
        // Not drawn for a long time: no leap, and it stays settled even when the clock comes round
        let far = at(15_400, false).far;
        assert!(at(900_000, false).far <= far + 5);
        assert_eq!(at(5_310, false).since, SETTLED_MS);
    }

    #[test]
    fn the_train_goes_only_while_on() {
        let mut s = Stage::new();
        let mut at = |ms, on| s.view(Look::Train, Pet::Cat, None, ms, on, None, None, None).far;
        let far = at(5_000, false);
        assert_eq!(at(5_100, false), far);
        for i in 0..11 {
            at(5_200 + i * 100, true);
        }
        let far = at(6_300, true);
        assert_eq!(at(6_400, true), far + 9);
        for i in 0..11 {
            at(6_500 + i * 100, false);
        }
        assert_eq!(at(7_600, false), at(7_700, false));
    }

    #[test]
    fn by_the_date_or_always_the_same() {
        let of = |season, month: Option<u8>| Stage::new().view(Look::Room, Pet::Cat, season, 0, true, None, None, month.map(|m| (m, 1))).season;
        for (month, season) in [(3, Season::Spring), (5, Season::Spring), (6, Season::Summer), (9, Season::Autumn), (11, Season::Autumn), (12, Season::Winter), (2, Season::Winter)] {
            assert_eq!(of(None, Some(month)), season);
            assert_eq!(of(Some(Season::Summer), Some(month)), Season::Summer);
        }
        let feast = |season, date| Stage::new().view(Look::Room, Pet::Cat, season, 0, true, None, None, date).feast;
        let (x, y) = (Some(Feast::Christmas), Some(Feast::NewYear));
        let days = [(12, 23), (12, 24), (12, 25), (12, 26), (11, 24), (12, 31), (1, 1), (1, 7), (1, 8), (2, 1)];
        assert_eq!(days.map(|d| feast(None, Some(d))), [None, x, x, None, None, None, y, y, None, None]);
        let new_year = Some((1, 1));
        assert_eq!((feast(None, None), feast(Some(Season::Summer), new_year), feast(Some(Season::Winter), new_year)), (None, None, y));
        assert_eq!(of(None, None), Season::Spring);
    }
}
