//! Days and times of day.

/// Minutes in a day
pub const DAY: u16 = 1440;

/// A local date and time, to the minute
#[derive(Debug, Clone, Copy)]
pub struct Moment(u32, u16);

impl PartialEq for Moment {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl Eq for Moment {}
impl PartialOrd for Moment {
    fn partial_cmp(&self, other: &Self) -> Option<core::cmp::Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Moment {
    fn cmp(&self, other: &Self) -> core::cmp::Ordering {
        self.0.cmp(&other.0)
    }
}

impl Moment {
    /// From a date (proleptic Gregorian, 1970 or later) and the minutes since 0:00
    pub fn new(year: u16, month: u8, day: u8, minute: u16) -> Self {
        // Days since 1970-01-01, counting years from March
        let (y, m, d) = (u32::from(year), u32::from(month), u32::from(day));
        let y = if m <= 2 { y - 1 } else { y };
        let days = 365 * y + y / 4 - y / 100 + y / 400 + (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
        Self(days.saturating_sub(719_468) * u32::from(DAY) + u32::from(minute), 0)
    }
    /// Minutes since 1970, for storing
    pub fn stamp(self) -> u32 {
        self.0
    }
    pub fn from_stamp(stamp: u32) -> Self {
        Self(stamp, 0)
    }
    /// Summer time has just begun, and the clock left out so many minutes: what was set for then is due now
    pub fn after_skipping(self, minutes: u16) -> Self {
        Self(self.0, minutes)
    }
    pub fn skipped(self) -> u32 {
        self.1.into()
    }
    pub fn minute(self) -> u16 {
        (self.0 % u32::from(DAY)) as u16
    }
    /// 0 is Sunday
    pub fn weekday(self) -> u8 {
        ((self.0 / u32::from(DAY) + 4) % 7) as u8
    }
    pub fn minus(self, minutes: u32) -> Self {
        Self(self.0.saturating_sub(minutes), 0)
    }
}

/// Days of the week. Bit 0 is Sunday. Never empty
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Days(u8);

impl Days {
    pub fn from_bits(b: u8) -> Option<Self> {
        (1..=127).contains(&b).then_some(Self(b))
    }
    pub fn bits(self) -> u8 {
        self.0
    }
    pub fn has(self, weekday: u8) -> bool {
        self.0 >> weekday & 1 == 1
    }
}

/// From a time up to another (not including it), on some days. Past midnight it belongs to the day it began
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Span {
    from: u16,
    to: u16,
    days: Days,
}

impl Span {
    /// None if it would never end
    pub fn new(from: u16, to: u16, days: Days) -> Option<Self> {
        (from < DAY && to < DAY && from != to).then_some(Self { from, to, days })
    }
    pub fn from(&self) -> u16 {
        self.from
    }
    pub fn to(&self) -> u16 {
        self.to
    }
    pub fn days(&self) -> Days {
        self.days
    }
    pub fn contains(&self, now: Moment) -> bool {
        let (m, today, yesterday) = (now.minute(), now.weekday(), now.minus(DAY.into()).weekday());
        if self.from < self.to {
            self.days.has(today) && (self.from..self.to).contains(&m)
        } else {
            self.days.has(today) && m >= self.from || self.days.has(yesterday) && m < self.to
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates() {
        assert_eq!(Moment::new(1970, 1, 1, 0).stamp(), 0);
        assert_eq!(Moment::new(2026, 12, 22, 61).stamp(), 20809 * 1440 + 61);
        for (y, m, d, w) in [(2026, 12, 22, 2), (2026, 12, 27, 0), (2028, 2, 29, 2), (2028, 3, 1, 3), (2027, 1, 1, 5)] {
            assert_eq!(Moment::new(y, m, d, 5).weekday(), w, "{y}-{m}-{d}");
        }
        assert_eq!(Moment::new(2027, 1, 1, 0).minus(1), Moment::new(2026, 12, 31, 1439));
    }

    #[test]
    fn spans() {
        let tue = |m| Moment::new(2026, 12, 22, m);
        let wed = |m| Moment::new(2026, 12, 23, m);
        let days = Days::from_bits(1 << 2).unwrap(); // Tuesday
        let day = Span::new(480, 600, days).unwrap();
        assert!(!day.contains(tue(479)) && day.contains(tue(480)) && day.contains(tue(599)) && !day.contains(tue(600)));
        assert!(!day.contains(wed(500)));
        let night = Span::new(1320, 420, days).unwrap();
        assert!(!night.contains(tue(100)), "Monday's night");
        assert!(night.contains(tue(1320)) && night.contains(wed(419)) && !night.contains(wed(420)) && !night.contains(wed(1330)));
        assert!(Span::new(5, 5, days).is_none() && Span::new(5, 1440, days).is_none() && Days::from_bits(0).is_none());
    }
}
