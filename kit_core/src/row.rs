//! One automation, and how it is written on the page (a form) and stored (bytes).

use sbl_core::adv::Climate;
use sbl_core::limit::MAX_PER_HOUR;
use sbl_core::{parse_mac, Mac};

use crate::time::{Days, Moment, Span, DAY};

pub const MAX_CONDS: usize = 3;
/// For turning OFF
pub const MAX_OFF: usize = 2;
pub const MAX_TIMES: usize = 4;
/// One per plug or Bot
pub const MAX_ROWS: usize = 4;
/// Never act on a temperature older than this (seconds)
pub const MAX_AGE_S: u32 = 120;
/// The same for a door, motion or light. Those change faster
pub const SENSOR_AGE_S: u32 = 60;
/// A set time that was missed (power cut, clock not set yet) still counts for this many minutes
pub const LATE_MIN: u32 = 5;

/// Yes, no, or None for "cannot tell"
pub type Answer = Option<bool>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cond {
    /// Temperature (0.1 °C) or humidity (%) above or below a limit
    /// Once it applies, it goes on doing so until the value is past the limit by `margin`, or it would come and go
    /// all the time near the limit. Not where it turns a plug OFF: there the rest does that
    Climate { meter: Mac, humidity: bool, above: bool, limit: i16, margin: u8 },
    /// Once at each of these times
    At { times: Times, days: Days },
    /// What a contact or motion sensor sees
    Sensor { sensor: Mac, is: Sees },
}

/// The numbers are minutes
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sees {
    /// Something moved within this time
    Moved(u8),
    /// Nothing has moved for this time
    Still(u8),
    /// The door is open, for at least this time
    Open(u8),
    Closed(u8),
    /// Only for turning ON: our own lamp makes it bright
    Dark,
    Bright,
}

impl Sees {
    fn is_light(self) -> bool {
        matches!(self, Self::Dark | Self::Bright)
    }
    fn code(self) -> (u8, u8) {
        match self {
            Self::Moved(m) => (0, m),
            Self::Still(m) => (1, m),
            Self::Open(m) => (2, m),
            Self::Closed(m) => (3, m),
            Self::Dark => (4, 0),
            Self::Bright => (5, 0),
        }
    }
    fn from_code(code: u8, min: u8) -> Option<Self> {
        let is = [Self::Moved(min), Self::Still(min), Self::Open(min), Self::Closed(min), Self::Dark, Self::Bright];
        is.get(usize::from(code)).copied().filter(|s| s.code() == (code, min))
    }
    /// As on the page, and the minutes if it has any
    pub fn name(self) -> (&'static str, Option<u8>) {
        let (code, min) = self.code();
        (SEES[usize::from(code)], (!self.is_light()).then_some(min))
    }
}

const SEES: [&str; 6] = ["moved", "still", "open", "closed", "dark", "bright"];

/// What a device last told, and how many seconds ago
#[derive(Debug, Clone, Copy, Default)]
pub struct Reading {
    pub age: u32,
    pub climate: Option<Climate>,
    pub sensor: Option<Sensor>,
}

/// The seconds are as of the advertisement
#[derive(Debug, Clone, Copy)]
pub struct Sensor {
    pub moved_s: u32,
    pub open: bool,
    pub door_s: u32,
    pub bright: bool,
}

/// What the answer is for
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ask {
    /// Whether to turn it ON
    Start,
    /// Whether to keep it ON. Conditions about light are skipped, and the margin of temperature and humidity counts
    Keep,
    /// Whether what made it turn ON is over. Counts only light told less than this many seconds ago, and motion for
    /// [`JITTER_S`] longer: "no" and then "yes" again, only because the seconds of the sensor are not exact, would turn
    /// a lamp ON that a person had turned OFF
    Over(u32),
    /// The same after a person turned OFF what goes on up to the margin. Short of that, our ON would soon be back
    OverMargin(u32),
    /// Whether it is over, so that a Bot may be pressed the next time. Like `Over`, and the margin counts
    Again,
}

const JITTER_S: u32 = 10;
/// 0.1 °C: unless told otherwise, and the most
const MARGIN_C: (u8, u8) = (5, 50);
/// The same in %
const MARGIN_H: (u8, u8) = (3, 20);
/// Hours of being ON in a row: unless told otherwise, and the most
const CAP_H: (u8, u8) = (2, 12);

fn margin_of(humidity: bool) -> (u8, u8) {
    if humidity { MARGIN_H } else { MARGIN_C }
}

/// 1 to [`MAX_TIMES`] times of day (minutes since 0:00)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Times {
    minutes: [u16; MAX_TIMES],
    len: u8,
}

impl Times {
    pub fn new(it: impl Iterator<Item = u16>) -> Option<Self> {
        let mut t = Self { minutes: [0; MAX_TIMES], len: 0 };
        for m in it {
            *t.minutes.get_mut(usize::from(t.len)).filter(|_| m < DAY)? = m;
            t.len += 1;
        }
        (t.len > 0).then_some(t)
    }
    pub fn iter(&self) -> impl Iterator<Item = u16> + '_ {
        self.minutes[..usize::from(self.len)].iter().copied()
    }
}

/// How long it stays ON
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// For `on_min`
    For,
    /// While the answer is yes, and `on_min` more
    While,
    /// To the end of the span, even if the answer is no by then. Without a span until a condition for turning OFF or a
    /// person ends it. `on_min` means nothing and is 1
    Stay,
    /// `plug` is a Bot: press it once each time the answer becomes yes. `on_min` means nothing and is 1
    Press,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Row {
    pub enabled: bool,
    pub plug: Mac,
    /// One yes is enough (otherwise all must be yes)
    pub any: bool,
    conds: [Option<Cond>; MAX_CONDS],
    mode: Mode,
    on_min: u8,
    rest_min: u8,
    /// `While` goes on for at most this long
    cap_h: u8,
    /// Turn it ON (or press it) at most this often in an hour
    per_hour: u8,
    span: Option<Span>,
    /// Any one of these turns it OFF
    off: [Option<Cond>; MAX_OFF],
    /// Also what a person turned ON
    off_all: bool,
}

impl Row {
    /// None if it makes no sense or could switch back and forth all the time
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        enabled: bool,
        plug: Mac,
        any: bool,
        conds: [Option<Cond>; MAX_CONDS],
        mode: Mode,
        on_min: u8,
        rest_min: u8,
        span: Option<Span>,
        off: [Option<Cond>; MAX_OFF],
        off_all: bool,
    ) -> Option<Self> {
        // Whether a Bot turned something ON is not known, so nothing can end it
        if mode == Mode::Press && (conds[0].is_none() || off[0].is_some() || on_min != 1) {
            return None;
        }
        if mode == Mode::Stay && (conds[0].is_none() || on_min != 1) {
            return None;
        }
        let mut rest_needed = matches!(mode, Mode::For | Mode::Press);
        // No gaps
        let gap = |c: &[Option<Cond>]| c.windows(2).any(|w| w[0].is_none() && w[1].is_some());
        if gap(&conds) || gap(&off) {
            return None;
        }
        let mut none = true;
        for c in conds.iter().flatten() {
            none = false;
            rest_needed |= matches!(c, Cond::Climate { .. });
            // A moment does not last
            if !c.is_ok(plug) || mode == Mode::While && matches!(c, Cond::At { .. }) {
                return None;
            }
        }
        let light = |c: &Cond| matches!(c, Cond::Sensor { is, .. } if is.is_light());
        let mut lights = conds.iter().flatten().map(light);
        // Light cannot keep it ON. If light alone may turn it ON, it would go ON and OFF all night
        if mode == Mode::While && !none && if any { lights.any(|l| l) } else { lights.all(|l| l) } {
            return None;
        }
        // Nor may the lamp turn itself OFF
        if off.iter().flatten().any(|c| !c.is_ok(plug) || light(c)) || off_all && off[0].is_none() {
            return None;
        }
        let ok = (!none || span.is_some() || off[0].is_some())
            && (1..=60).contains(&on_min)
            && rest_min <= 120
            && (none || !rest_needed || rest_min >= 1);
        let (cap_h, per_hour) = (CAP_H.0, MAX_PER_HOUR);
        ok.then_some(Self { enabled, plug, any, conds, mode, on_min, rest_min, cap_h, per_hour, span, off, off_all })
    }

    /// With other limits than the usual ones. None if they are out of range
    pub fn with_limits(self, cap_h: u8, per_hour: u8) -> Option<Self> {
        let ok = (1..=CAP_H.1).contains(&cap_h) && (1..=MAX_PER_HOUR).contains(&per_hour);
        ok.then_some(Self { cap_h, per_hour, ..self })
    }

    pub fn conds(&self) -> impl Iterator<Item = &Cond> {
        self.conds.iter().flatten()
    }
    pub fn mode(&self) -> Mode {
        self.mode
    }
    pub fn on_min(&self) -> u8 {
        self.on_min
    }
    pub fn rest_min(&self) -> u8 {
        self.rest_min
    }
    pub fn rest_s(&self) -> u32 {
        if self.whole_span() { 0 } else { u32::from(self.rest_min) * 60 }
    }
    pub fn cap_h(&self) -> u8 {
        self.cap_h
    }
    pub fn per_hour(&self) -> u8 {
        self.per_hour
    }
    pub fn span(&self) -> Option<&Span> {
        self.span.as_ref()
    }
    pub fn off(&self) -> impl Iterator<Item = &Cond> {
        self.off.iter().flatten()
    }
    pub fn off_all(&self) -> bool {
        self.off_all
    }
    /// Nothing but a span: ON all through it
    pub fn whole_span(&self) -> bool {
        self.conds[0].is_none() && self.span.is_some()
    }
    /// No time ends it, so the base does not take care of turning it OFF
    pub fn no_end(&self) -> bool {
        self.mode == Mode::Stay && self.span.is_none()
    }
    pub fn uses(&self, mac: Mac) -> bool {
        self.conds().chain(self.off()).any(|c| match c {
            Cond::Climate { meter: m, .. } | Cond::Sensor { sensor: m, .. } => *m == mac,
            Cond::At { .. } => false,
        })
    }
    pub fn meters(&self) -> impl Iterator<Item = Mac> + '_ {
        self.conds().chain(self.off()).filter_map(|c| match c {
            Cond::Climate { meter, .. } => Some(*meter),
            Cond::At { .. } | Cond::Sensor { .. } => None,
        })
    }

    /// Whether we are in the span
    pub fn inside(&self, now: Option<Moment>) -> Answer {
        match &self.span {
            None => Some(true),
            Some(s) => now.map(|n| s.contains(n)),
        }
    }

    /// Whether a set time has come that is later than `done`
    pub fn time_came(&self, now: Option<Moment>, done: Moment) -> bool {
        self.conds().any(|c| at(c, now, done) == Some(true))
    }

    pub fn off_time_came(&self, now: Option<Moment>, done: Moment) -> bool {
        self.off().any(|c| at(c, now, done) == Some(true))
    }

    /// Whether a set time turns it OFF
    pub fn off_at(&self) -> bool {
        self.off().any(|c| matches!(c, Cond::At { .. }))
    }

    /// Whether a set time for turning OFF was after `done`, however long ago
    pub fn off_time_since(&self, now: Moment, done: Moment) -> bool {
        self.off().any(|c| {
            let Cond::At { times, days } = c else { return false };
            // The last eight days have every one of the week, today up to now
            (0..8).any(|day| {
                let midnight = now.minus(u32::from(now.minute()) + day * u32::from(DAY));
                days.has(midnight.weekday())
                    && times.iter().map(|t| midnight.stamp() + u32::from(t)).any(|t| t > done.stamp() && t <= now.stamp())
            })
        })
    }

    /// Whether a condition for turning OFF applies. Set times are left out
    pub fn off_answer(&self, read: impl Fn(Mac) -> Option<Reading>) -> Answer {
        let mut all = Some(false);
        for c in self.off().filter(|c| !matches!(c, Cond::At { .. })) {
            match test(c, &read, None, Moment::from_stamp(0), Ask::Start) {
                Some(true) => return Some(true),
                Some(false) => {}
                None => all = None,
            }
        }
        all
    }

    /// The whole answer. `done`: set times up to here are settled. None if nothing is left after skipping the light
    pub fn answer(
        &self,
        read: impl Fn(Mac) -> Option<Reading>,
        now: Option<Moment>,
        done: Moment,
        ask: Ask,
    ) -> Answer {
        let inside = self.inside(now);
        if inside != Some(true) || self.whole_span() {
            return inside;
        }
        if self.conds[0].is_none() {
            return Some(false); // only turns OFF
        }
        let (mut unknown, mut decided, mut asked) = (false, false, false);
        for c in self.conds() {
            if ask == Ask::Keep && matches!(c, Cond::Sensor { is, .. } if is.is_light()) {
                continue;
            }
            asked = true;
            match test(c, &read, now, done, ask) {
                None => unknown = true,
                Some(yes) => decided |= yes == self.any,
            }
        }
        if decided {
            Some(self.any)
        } else if unknown || !asked {
            None
        } else {
            Some(!self.any)
        }
    }
}

impl Cond {
    /// Whether the values are in range. A plug cannot be its own meter
    fn is_ok(&self, plug: Mac) -> bool {
        match self {
            Self::At { .. } => true,
            Self::Climate { meter, humidity, limit, margin, .. } => {
                let range = if *humidity { 1..=99 } else { -200..=500 };
                *meter != plug && range.contains(limit) && *margin <= margin_of(*humidity).1
            }
            Self::Sensor { sensor, is } => {
                *sensor != plug
                    && match is {
                        Sees::Moved(m) | Sees::Still(m) => (1..=60).contains(m),
                        Sees::Open(m) | Sees::Closed(m) => *m <= 60,
                        Sees::Dark | Sees::Bright => true,
                    }
            }
        }
    }
}

fn at(c: &Cond, now: Option<Moment>, done: Moment) -> Answer {
    let Cond::At { times, days } = c else { return Some(false) };
    let now = now?;
    let mut late = (0..LATE_MIN + now.skipped()).map(|k| now.minus(k)).take_while(|m| *m > done);
    Some(late.any(|m| days.has(m.weekday()) && times.iter().any(|t| t == m.minute())))
}

fn test(c: &Cond, read: impl Fn(Mac) -> Option<Reading>, now: Option<Moment>, done: Moment, ask: Ask) -> Answer {
    match *c {
        Cond::Climate { meter, humidity, above, limit, margin } => {
            let c = read(meter).filter(|r| r.age <= MAX_AGE_S)?.climate?;
            let v = if humidity { i16::from(c.humidity) } else { c.deci_c };
            let more = if matches!(ask, Ask::Keep | Ask::Again | Ask::OverMargin(_)) { i16::from(margin) } else { 0 };
            // The humidity never gets past 0 or 100 %
            let (least, most) = if humidity { (0, 100) } else { (i16::MIN, i16::MAX) };
            Some(if above { v > (limit - more).max(least) } else { v < (limit + more).min(most) })
        }
        Cond::At { .. } => at(c, now, done),
        Cond::Sensor { sensor, is } => {
            let r = read(sensor)?;
            let s = r.sensor?;
            let fresh = r.age <= SENSOR_AGE_S;
            let more = if matches!(ask, Ask::Over(_) | Ask::OverMargin(_) | Ask::Again) { JITTER_S } else { 0 };
            // Something may have moved while we heard nothing, so silence is never taken for stillness
            let lasted = |min: u8, s: u32| s >= u32::from(min) * 60;
            match is {
                Sees::Moved(m) if s.moved_s.saturating_add(r.age) <= u32::from(m) * 60 + more => Some(true),
                Sees::Moved(_) => fresh.then_some(false),
                Sees::Still(m) => fresh.then_some(lasted(m, s.moved_s)),
                Sees::Open(m) => fresh.then_some(s.open && lasted(m, s.door_s)),
                Sees::Closed(m) => fresh.then_some(!s.open && lasted(m, s.door_s)),
                Sees::Dark | Sees::Bright => {
                    let new = !matches!(ask, Ask::Over(limit) | Ask::OverMargin(limit) if r.age >= limit);
                    (fresh && new).then_some(s.bright == (is == Sees::Bright))
                }
            }
        }
    }
}

// The page: `plug=MAC&en=1&any=0&mode=for&on=10&rest=10&win=22:00-07:00/62&c=temp:MAC:<:200:5&c=at:07:00,12:30/62&c=moved:MAC:3&c=dark:MAC`.
// The last number of temp and hum (the margin), `cap=` (hours) and `max=` (times an hour) may be left out.
// For a Bot: `plug=` its MAC, `mode=press&on=1`. For turning OFF: `&x=still:MAC:30&x=at:23:00/127&xall=1`

fn hhmm(s: &str) -> Option<u16> {
    let two = |d: &str| (d.len() == 2 && d.bytes().all(|b| b.is_ascii_digit())).then(|| d.parse::<u16>().ok())?;
    let (h, m) = s.split_once(':')?;
    let (h, m) = (two(h)?, two(m)?);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

fn cond(s: &str) -> Option<Cond> {
    let (kind, rest) = s.split_once(':')?;
    if kind == "at" {
        let (times, days) = rest.split_once('/')?;
        let mut ok = true;
        let times = Times::new(times.split(',').map_while(|t| {
            let m = hhmm(t);
            ok &= m.is_some();
            m
        }));
        return Some(Cond::At { times: times.filter(|_| ok)?, days: Days::from_bits(days.parse().ok()?)? });
    }
    if let Some(code) = SEES.iter().position(|s| *s == kind) {
        let (mac, min) = rest.split_once(':').unwrap_or((rest, "0"));
        let is = Sees::from_code(code as u8, min.parse().ok()?)?;
        return Some(Cond::Sensor { sensor: parse_mac(mac)?, is });
    }
    let humidity = match kind {
        "temp" => false,
        "hum" => true,
        _ => return None,
    };
    let (meter, rest) = rest.split_once(':')?;
    let (op, limit) = rest.split_once(':')?;
    let (limit, margin) = match limit.split_once(':') {
        Some((l, m)) => (l, m.parse().ok()?),
        None => (limit, margin_of(humidity).0),
    };
    let above = match op {
        ">" => true,
        "<" => false,
        _ => return None,
    };
    Some(Cond::Climate { meter: parse_mac(meter)?, humidity, above, limit: limit.parse().ok()?, margin })
}

fn flag(v: &str) -> Option<bool> {
    match v {
        "0" => Some(false),
        "1" => Some(true),
        _ => None,
    }
}

impl Row {
    /// None for unknown, repeated or missing fields, and for what [`Row::new`] refuses
    pub fn parse_form(s: &str) -> Option<Self> {
        fn put<T>(slot: &mut Option<T>, v: Option<T>) -> Option<()> {
            if slot.is_some() {
                return None;
            }
            *slot = Some(v?);
            Some(())
        }
        let (mut plug, mut en, mut any, mut mode, mut on, mut rest, mut span) = (None, None, None, None, None, None, None);
        let (mut conds, mut n) = ([None; MAX_CONDS], 0);
        let (mut cap, mut per_hour) = (None, None);
        let (mut off, mut off_n, mut off_all) = ([None; MAX_OFF], 0, None);
        for part in s.split('&') {
            let (k, v) = part.split_once('=')?;
            match k {
                "plug" => put(&mut plug, parse_mac(v))?,
                "en" => put(&mut en, flag(v))?,
                "any" => put(&mut any, flag(v))?,
                "mode" => put(&mut mode, match v { "for" => Some(Mode::For), "while" => Some(Mode::While), "press" => Some(Mode::Press), "stay" => Some(Mode::Stay), _ => None })?,
                "on" => put(&mut on, v.parse().ok())?,
                "rest" => put(&mut rest, v.parse().ok())?,
                "cap" => put(&mut cap, v.parse().ok())?,
                "max" => put(&mut per_hour, v.parse().ok())?,
                "win" => {
                    let (time, days) = v.split_once('/')?;
                    let (from, to) = time.split_once('-')?;
                    put(&mut span, Span::new(hhmm(from)?, hhmm(to)?, Days::from_bits(days.parse().ok()?)?))?;
                }
                "c" => {
                    *conds.get_mut(n)? = Some(cond(v)?);
                    n += 1;
                }
                "x" => {
                    *off.get_mut(off_n)? = Some(cond(v)?);
                    off_n += 1;
                }
                "xall" => put(&mut off_all, flag(v))?,
                _ => return None,
            }
        }
        Self::new(en?, plug?, any?, conds, mode?, on?, rest?, span, off, off_all.unwrap_or(false))?
            .with_limits(cap.unwrap_or(CAP_H.0), per_hour.unwrap_or(MAX_PER_HOUR))
    }
}

/// Bytes of one row. More than needed, for what is to come
const ROW: usize = 80;
const COND: usize = 11;
/// The rest of a `Stay` row, plus 1. In a byte of the first condition that no kind uses
const STAY_REST: usize = 14 + 10;
/// Where the two limits are: after the conditions
const LIMITS: usize = 14 + COND * (MAX_CONDS + MAX_OFF);
const VERSION: u8 = 2;
/// Version 1 is the same, but shorter
const ROW_1: usize = 64;
pub const BYTES: usize = 1 + ROW * MAX_ROWS;

impl Row {
    fn to_bytes(self) -> [u8; ROW] {
        let mut b = [0; ROW];
        b[0] = u8::from(self.enabled)
            | u8::from(self.any) << 1
            | u8::from(matches!(self.mode, Mode::While | Mode::Stay)) << 2
            | u8::from(self.span.is_some()) << 3
            | u8::from(self.off_all) << 4
            | u8::from(matches!(self.mode, Mode::Press | Mode::Stay)) << 5;
        b[1..7].copy_from_slice(&self.plug);
        (b[7], b[8]) = (self.on_min, self.rest_min);
        if let Some(s) = self.span {
            b[9..11].copy_from_slice(&s.from().to_le_bytes());
            b[11..13].copy_from_slice(&s.to().to_le_bytes());
            b[13] = s.days().bits();
        }
        if self.mode == Mode::Stay {
            // Versions before took only 1, which meant nothing
            (b[8], b[STAY_REST]) = (1, self.rest_min + 1);
        }
        for (c, b) in self.conds.iter().chain(&self.off).zip(b[14..].chunks_exact_mut(COND)) {
            let Some(c) = c else { continue };
            match *c {
                Cond::Climate { meter, humidity, above, limit, margin } => {
                    b[0] = 1 | u8::from(humidity) << 4 | u8::from(above) << 5;
                    b[1..7].copy_from_slice(&meter);
                    b[7..9].copy_from_slice(&limit.to_le_bytes());
                    b[9] = margin + 1; // 0: stored before there was one
                }
                Cond::At { times, days } => {
                    b[0] = 2;
                    b[1] = days.bits();
                    // The unused ones have the top bit set
                    for (i, b) in b[2..10].chunks_exact_mut(2).enumerate() {
                        let used = i < usize::from(times.len);
                        b.copy_from_slice(&(if used { times.minutes[i] } else { 0x8000 }).to_le_bytes());
                    }
                }
                Cond::Sensor { sensor, is } => {
                    let (code, min) = is.code();
                    b[0] = 3 | code << 4;
                    b[1..7].copy_from_slice(&sensor);
                    b[7] = min;
                }
            }
        }
        // The usual ones as 0, as before there were any. So a version from then can still read them
        if self.cap_h != CAP_H.0 {
            b[LIMITS] = self.cap_h;
        }
        if self.per_hour != MAX_PER_HOUR {
            b[LIMITS + 1] = self.per_hour;
        }
        b
    }

    /// Checked again like a new one
    fn from_bytes(b: &[u8; ROW]) -> Option<Self> {
        let u16_at = |b: &[u8], i: usize| u16::from_le_bytes([b[i], b[i + 1]]);
        let mac = |b: &[u8]| Mac::try_from(&b[1..7]).ok();
        let or = |b: u8, usual| if b == 0 { usual } else { b };
        if b[0] >> 6 != 0 || b[LIMITS + 2..].iter().any(|&x| x != 0) {
            return None;
        }
        let (mut conds, mut off) = ([None; MAX_CONDS], [None; MAX_OFF]);
        for (slot, b) in conds.iter_mut().chain(&mut off).zip(b[14..].chunks_exact(COND)) {
            *slot = match b[0] & 15 {
                0 => None,
                1 => Some(Cond::Climate {
                    meter: mac(b)?,
                    humidity: b[0] >> 4 & 1 == 1,
                    above: b[0] >> 5 & 1 == 1,
                    limit: u16_at(b, 7) as i16,
                    margin: b[9].checked_sub(1).unwrap_or(margin_of(b[0] >> 4 & 1 == 1).0),
                }),
                2 => {
                    let times = (0..MAX_TIMES).map(|i| u16_at(b, 2 + 2 * i)).take_while(|m| m >> 15 == 0);
                    Some(Cond::At { times: Times::new(times)?, days: Days::from_bits(b[1])? })
                }
                3 => Some(Cond::Sensor { sensor: mac(b)?, is: Sees::from_code(b[0] >> 4, b[7])? }),
                _ => return None,
            };
        }
        let span = match b[0] >> 3 & 1 {
            1 => Some(Span::new(u16_at(b, 9), u16_at(b, 11), Days::from_bits(b[13])?)?),
            _ => None,
        };
        let mode = match (b[0] >> 2 & 1, b[0] >> 5 & 1) {
            (0, 0) => Mode::For,
            (1, 0) => Mode::While,
            (0, _) => Mode::Press,
            _ => Mode::Stay,
        };
        let climate = conds.iter().flatten().any(|c| matches!(c, Cond::Climate { .. }));
        let rest = match (mode, b[STAY_REST]) {
            (Mode::Stay, 0) => if climate { 10 } else { 0 }, // as on the page for a new one
            (Mode::Stay, r) => r - 1,
            _ => b[8],
        };
        Self::new(b[0] & 1 == 1, mac(b)?, b[0] >> 1 & 1 == 1, conds, mode, b[7], rest, span, off, b[0] >> 4 & 1 == 1)?
            .with_limits(or(b[LIMITS], CAP_H.0), or(b[LIMITS + 1], MAX_PER_HOUR))
    }
}

/// All rows, at most one per plug or Bot
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rows([Option<Row>; MAX_ROWS]);

impl Rows {
    pub const NONE: Self = Self([None; MAX_ROWS]);

    pub fn iter(&self) -> impl Iterator<Item = &Row> {
        self.0.iter().flatten()
    }
    pub fn get(&self, plug: Mac) -> Option<&Row> {
        self.iter().find(|r| r.plug == plug)
    }
    /// Adds it, or replaces the row of the same plug. False if there is no room
    pub fn set(&mut self, row: Row) -> bool {
        let own = self.0.iter().position(|r| r.is_some_and(|r| r.plug == row.plug));
        let Some(i) = own.or_else(|| self.0.iter().position(Option::is_none)) else { return false };
        self.0[i] = Some(row);
        true
    }
    pub fn keep(&mut self, f: impl Fn(&Row) -> bool) {
        self.0.iter_mut().for_each(|r| *r = r.filter(&f));
    }

    pub fn to_bytes(&self) -> ([u8; BYTES], usize) {
        let (mut b, mut len) = ([0; BYTES], 1);
        b[0] = VERSION;
        for r in self.iter() {
            b[len..len + ROW].copy_from_slice(&r.to_bytes());
            len += ROW;
        }
        (b, len)
    }
    /// None if any of it is not understood
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let (version, b) = b.split_first()?;
        let len = match *version {
            VERSION => ROW,
            1 => ROW_1,
            _ => return None,
        };
        if !b.len().is_multiple_of(len) || b.len() / len > MAX_ROWS {
            return None;
        }
        let mut rows = Self::NONE;
        for b in b.chunks_exact(len) {
            let mut whole = [0; ROW];
            whole[..len].copy_from_slice(b);
            let row = Row::from_bytes(&whole)?;
            if rows.get(row.plug).is_some() || !rows.set(row) {
                return None;
            }
        }
        Some(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORM: &str = "plug=020202020202&en=1&any=0&mode=for&on=10&rest=5";
    const COLD: &str = "&c=temp:010101010101:<:200";
    const HUMID: &str = "&c=hum:010101010101:>:60";
    const SEVEN: &str = "&c=at:07:00,12:30/62";

    fn row(s: &str) -> Row {
        Row::parse_form(s).unwrap_or_else(|| panic!("{s}"))
    }

    #[test]
    fn stay() {
        let form = FORM.replace("for&on=10", "stay&on=1");
        for s in ["&c=dark:010101010101", COLD, SEVEN, "&c=dark:010101010101&win=17:00-06:00/127&x=at:23:00/127"] {
            let mut rows = Rows::NONE;
            let r = row(&(form.clone() + s));
            assert_eq!(r.no_end(), !s.contains("win"));
            rows.set(r);
            assert_eq!(Rows::from_bytes(&rows.to_bytes().0[..1 + ROW]), Some(rows));
        }
        // As the version before stored it, and what that can read
        for (s, rest, usual) in [("&c=moved:010101010101:3", 0, 0), (COLD, 30, 10)] {
            let mut rows = Rows::NONE;
            rows.set(row(&(form.replace("rest=5", &format!("rest={rest}")) + s)));
            let mut b = rows.to_bytes().0[..1 + ROW].to_vec();
            assert_eq!((b[1 + 8], Rows::from_bytes(&b)), (1, Some(rows)));
            b[1 + STAY_REST] = 0;
            assert_eq!(Rows::from_bytes(&b).unwrap().iter().next().unwrap().rest_min(), usual);
        }
        for s in ["", "&win=17:00-06:00/127", "&x=at:23:00/127"] {
            assert!(Row::parse_form(&(form.clone() + s)).is_none(), "{s}");
        }
    }

    #[test]
    fn form_and_bytes() {
        let mut rows = Rows::NONE;
        assert_eq!(Rows::from_bytes(&rows.to_bytes().0[..1]), Some(rows), "no rows is something to store too");
        for (i, s) in [
            format!("{FORM}{COLD}{HUMID}{SEVEN}&win=22:00-07:00/127"),
            FORM.replace("for", "while") + COLD + ":0&cap=12&max=1&c=closed:010101010101:60&c=bright:010101010101",
            format!("{FORM}&win=08:00-09:00/1&x=still:010101010101:30&x=at:23:00/127&xall=1").replace("rest=5", "rest=0"),
            FORM.replace("mode=for&on=10", "mode=press&on=1") + COLD + SEVEN + "&win=06:00-22:00/127",
        ].into_iter().enumerate() {
            assert!(rows.set(row(&s.replace("plug=02", &format!("plug=1{i}")))));
        }
        let (b, len) = rows.to_bytes();
        assert_eq!((len, Rows::from_bytes(&b)), (BYTES, Some(rows)));
        assert!(!rows.set(row(&(FORM.to_owned() + COLD))), "full");
        assert!(rows.set(Row { enabled: false, ..*rows.get([0x10, 2, 2, 2, 2, 2]).unwrap() }));
        for i in 0..b.len() {
            for x in [0, 1, 0x7F, 0xFF] {
                let mut c = b;
                c[i] = x;
                if let Some(r) = Rows::from_bytes(&c) {
                    let (d, n) = r.to_bytes();
                    assert_eq!(Rows::from_bytes(&d[..n]), Some(r));
                }
            }
        }
        assert_eq!(Rows::from_bytes(&b[..40]), None);
        assert_eq!(Rows::from_bytes(&[3]), None);
        // As the version before stored it
        let mut old = Rows::NONE;
        old.set(row(&format!("{FORM}{COLD}{HUMID}{SEVEN}")));
        let mut b = old.to_bytes().0[..1 + ROW_1].to_vec();
        b[0] = 1;
        assert_eq!(Rows::from_bytes(&b), Some(old));
        // Without margins and limits: the usual ones
        let (mut b, n) = old.to_bytes();
        assert_eq!((b[1 + 14 + 9], b[1 + 14 + COND + 9]), (6, 4));
        (b[1 + 14 + 9], b[1 + 14 + COND + 9]) = (0, 0);
        assert_eq!(Rows::from_bytes(&b[..n]), Some(old));
        assert!(b[1 + LIMITS..n].iter().all(|&x| x == 0), "an older version can read it");
    }

    #[test]
    fn margin() {
        let ask = |c: &str, deci_c, humidity, why| {
            let r = Reading { age: 0, climate: Some(Climate { deci_c, humidity }), sensor: None };
            row(&format!("{FORM}{c}")).answer(|_| Some(r), None, Moment::from_stamp(0), why).unwrap()
        };
        for why in [Ask::Keep, Ask::Again, Ask::OverMargin(0)] {
            assert!(ask(COLD, 204, 0, why) && !ask(COLD, 205, 0, why));
            assert!(ask(HUMID, 0, 58, why) && !ask(HUMID, 0, 57, why));
            assert!(ask(&format!("{COLD}:20"), 219, 0, why) && !ask(&format!("{COLD}:0"), 200, 0, why));
        }
        assert!(ask("&c=hum:010101010101:<:98", 0, 99, Ask::Keep) && !ask("&c=hum:010101010101:<:98", 0, 100, Ask::Keep));
        for why in [Ask::Start, Ask::Over(0)] {
            assert!(ask(COLD, 199, 0, why) && !ask(COLD, 200, 0, why));
        }
    }

    #[test]
    fn bad_forms_are_refused() {
        for bad in [
            FORM.into(), // no condition and no span
            format!("{FORM}{COLD}{COLD}{COLD}{COLD}"),
            format!("{FORM}{COLD}").replace("rest=5", "rest=0"),
            format!("{FORM}{COLD}").replace("on=10", "on=0"),
            format!("{FORM}{COLD}").replace("on=10", "on=61"),
            format!("{FORM}{COLD}").replace("rest=5", "rest=121"),
            format!("{FORM}{COLD}").replace("<:200", "<:501"),
            format!("{FORM}{COLD}").replace("<:200", "=:200"),
            format!("{FORM}{COLD}:51"),
            format!("{FORM}{COLD}:"),
            format!("{FORM}{HUMID}:21"),
            format!("{FORM}{COLD}&cap=0"),
            format!("{FORM}{COLD}&cap=13"),
            format!("{FORM}{COLD}&max=0"),
            format!("{FORM}{COLD}&max=31"),
            format!("{FORM}{COLD}&max=3&max=3"),
            format!("{FORM}{COLD}").replace("0101:<", "01:<"),
            format!("{FORM}{COLD}").replace("010101010101", "020202020202"),
            format!("{FORM}{HUMID}").replace(":60", ":0"),
            format!("{FORM}{SEVEN}").replace("for", "while"),
            format!("{FORM}{SEVEN}").replace("/62", "/0"),
            format!("{FORM}{SEVEN}").replace("/62", "/128"),
            format!("{FORM}{SEVEN}").replace("12:30", "24:00"),
            format!("{FORM}{SEVEN}").replace("12:30", "1:30"),
            format!("{FORM}{SEVEN}").replace("12:30", "1,2,3,4"),
            format!("{FORM}{SEVEN}").replace("12:30", "08:00,09:00,10:00,11:00"),
            format!("{FORM}&win=08:00-08:00/1"),
            format!("{FORM}{COLD}&en=1"),
            format!("{FORM}{COLD}&y=1"),
            format!("{FORM}{COLD}&xall=1"),
            format!("{FORM}{COLD}&x=bright:010101010101"),
            format!("{FORM}{COLD}&x=still:010101010101:0"),
            format!("{FORM}{COLD}&x=open:020202020202:0"),
            format!("{FORM}&x=at:23:00/1&x=at:23:00/1&x=at:23:00/1"),
            format!("{FORM}&c=moved:010101010101:0"),
            format!("{FORM}&c=still:010101010101:61"),
            format!("{FORM}&c=open:010101010101:61"),
            format!("{FORM}&c=moved:010101010101"),
            format!("{FORM}&c=dark:010101010101:1"),
            format!("{FORM}&c=dark:020202020202"),
            format!("{FORM}&c=dark:010101010101&c=bright:010101010101").replace("for", "while"),
            format!("{FORM}{COLD}&c=dark:010101010101").replace("for", "while").replace("any=0", "any=1"),
            format!("{FORM}{COLD}&"),
        ] {
            assert_eq!(Row::parse_form(&bad), None, "{bad}");
        }
    }

    #[test]
    fn answers() {
        let done = Moment::from_stamp(0);
        let tue = |m| Some(Moment::new(2026, 12, 22, m));
        let ask = |s: &str, t: i16, h: u8, age: u32, now| {
            let r = Reading { age, climate: Some(Climate { deci_c: t, humidity: h }), sensor: None };
            row(s).answer(|_| Some(r), now, done, Ask::Start)
        };
        let all = &format!("{FORM}{COLD}{HUMID}");
        let any = &all.replace("any=0", "any=1");
        assert_eq!((ask(all, 199, 61, 0, None), ask(all, 199, 60, 0, None), ask(all, 200, 61, 0, None)), (Some(true), Some(false), Some(false)));
        assert_eq!((ask(any, 199, 60, 0, None), ask(any, 200, 60, 0, None), ask(any, 199, 61, 121, None)), (Some(true), Some(false), None));
        // One that cannot be told, next to one that can
        let all = &format!("{FORM}{COLD}{SEVEN}");
        let any = &all.replace("any=0", "any=1");
        assert_eq!((ask(all, 200, 0, 0, None), ask(all, 199, 0, 0, None)), (Some(false), None));
        assert_eq!((ask(any, 200, 0, 0, None), ask(any, 199, 0, 0, None)), (None, Some(true)));
        // Outside the span the conditions do not matter, not even "any"
        let win = &format!("{any}&win=08:00-09:00/4");
        assert_eq!((ask(win, 199, 0, 0, tue(479)), ask(win, 199, 0, 0, tue(480)), ask(win, 199, 0, 0, None)), (Some(false), Some(true), None));
    }

    #[test]
    fn sensors() {
        let ask = |c: &str, moved_s, open, door_s, bright, age, why| {
            let sensor = Some(Sensor { moved_s, open, door_s, bright });
            let r = Reading { age, climate: None, sensor };
            row(&format!("{FORM}&c={}", c.replace('@', ":010101010101"))).answer(|_| Some(r), None, Moment::from_stamp(0), why)
        };
        let now = Ask::Start;
        for (c, moved_s, open, door_s, age, want) in [
            ("moved@:3", 180, false, 0, 0, Some(true)),
            ("moved@:3", 181, false, 0, 0, Some(false)),
            ("moved@:3", 170, false, 0, 11, Some(false)),
            ("moved@:3", 90, false, 0, 90, Some(true)), // still within, whatever happened since
            ("moved@:3", 90, false, 0, 91, None),
            ("still@:5", 300, false, 0, 60, Some(true)),
            ("still@:5", 299, false, 0, 60, Some(false)), // the time we heard nothing does not count
            ("still@:5", 900, false, 0, 61, None),
            ("open@:0", 0, true, 0, 0, Some(true)),
            ("open@:0", 0, false, 0, 0, Some(false)),
            ("open@:2", 0, true, 119, 0, Some(false)),
            ("open@:2", 0, true, 120, 0, Some(true)),
            ("closed@:2", 0, false, 120, 0, Some(true)),
            ("closed@:2", 0, true, 120, 0, Some(false)),
            ("closed@:0", 0, false, 9, 61, None),
        ] {
            assert_eq!(ask(c, moved_s, open, door_s, false, age, now), want, "{c} {moved_s} {open} {door_s} {age}");
        }
        assert_eq!((ask("dark@", 0, false, 0, false, 9, now), ask("dark@", 0, false, 0, true, 9, now)), (Some(true), Some(false)));
        assert_eq!((ask("bright@", 0, false, 0, true, 9, now), ask("bright@", 0, false, 0, true, 61, now)), (Some(true), None));
        assert_eq!(ask("dark@", 0, false, 0, false, 9, Ask::Over(9)), None, "too old for this question");
        assert_eq!(ask("dark@", 0, false, 0, false, 0, Ask::Keep), None, "nothing is left to ask");
        assert_eq!(ask("moved@:3&c=dark@", 0, false, 0, true, 0, Ask::Keep), Some(true));
        let over = |s| ask("moved@:3", s, false, 0, false, 0, Ask::Over(0));
        assert_eq!((over(190), over(191)), (Some(true), Some(false)));
        // A meter has no motion
        let r = Reading { age: 0, climate: Some(Climate { deci_c: 0, humidity: 0 }), sensor: None };
        assert_eq!(row(&format!("{FORM}&c=dark:010101010101")).answer(|_| Some(r), None, Moment::from_stamp(0), now), None);
    }

    #[test]
    fn set_times() {
        let r = row(&format!("{FORM}&c=at:23:58,07:00/4")); // Tuesday
        let came = |day, m, done| r.time_came(Some(Moment::new(2026, 12, day, m)), done);
        let long_ago = Moment::from_stamp(0);
        for (m, want) in [(419, false), (420, true), (424, true), (425, false)] {
            assert_eq!(came(22, m, long_ago), want, "{m}");
        }
        assert!(!came(23, 420, long_ago));
        assert!(came(23, 2, long_ago), "Tuesday's, two minutes past midnight");
        assert!(!came(23, 3, long_ago));
        assert!(!came(22, 422, Moment::new(2026, 12, 22, 420)), "already done");
        assert!(!r.time_came(None, long_ago));
    }
}
