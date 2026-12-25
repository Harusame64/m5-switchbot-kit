//! Local time. The clock runs in UTC; this turns it into the time on the wall, with summer time where there is one.
//!
//! As text: `Asia/Tokyo 540`, or `America/New_York -300 -240 3.2.0.120 11.1.0.120`. That is the name (only shown), the minutes ahead
//! of UTC, and with summer time also the minutes ahead of UTC in summer and when it begins and ends. A change is
//! `month.week.weekday.minute`: week 5 is the last one, weekday 0 is Sunday, and the minute is on the clock before the change (below 0
//! or past 1440 for the day before or after). The web page works all this out from what the browser knows (`kit/zone.js`).

const DAY: i64 = 1440;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Change {
    month: u8,
    week: u8,
    weekday: u8,
    minute: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Summer {
    offset: i16,
    begins: Change,
    ends: Change,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Zone {
    offset: i16,
    summer: Option<Summer>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Local {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    /// 0 is Sunday
    pub weekday: u8,
}

/// Days since 1970-01-01 (proleptic Gregorian)
fn days(year: i64, month: i64, day: i64) -> i64 {
    // Counting years from March
    let y = if month <= 2 { year - 1 } else { year };
    365 * y + y.div_euclid(4) - y.div_euclid(100) + y.div_euclid(400) + (153 * ((month + 9) % 12) + 2) / 5 + day - 1 - 719_468
}

/// Year, month and day
fn date(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, doy - (153 * mp + 2) / 5 + 1)
}

impl Change {
    fn parse(v: &str) -> Option<Self> {
        let mut p = v.split('.');
        let c = Self {
            month: p.next()?.parse().ok()?,
            week: p.next()?.parse().ok()?,
            weekday: p.next()?.parse().ok()?,
            minute: p.next()?.parse().ok()?,
        };
        let ok = (1..=12).contains(&c.month) && (1..=5).contains(&c.week) && c.weekday <= 6 && (-2880..=4320).contains(&c.minute);
        (ok && p.next().is_none()).then_some(c)
    }

    /// Minutes since 1970 on the clock before the change
    fn at(self, year: i64) -> i64 {
        let month = i64::from(self.month);
        let first = days(year, month, 1);
        let next = if month == 12 { days(year + 1, 1, 1) } else { days(year, month + 1, 1) };
        // 1970-01-01 was a Thursday
        let mut day = first + (i64::from(self.weekday) - (first + 4)).rem_euclid(7) + 7 * (i64::from(self.week) - 1);
        if day >= next {
            day -= 7;
        }
        day * DAY + i64::from(self.minute)
    }
}

impl Zone {
    pub const JAPAN: Self = Self { offset: 540, summer: None };

    pub fn parse(v: &str) -> Option<Self> {
        let mut p = v.split(' ');
        let name = p.next()?;
        if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b"/_+-".contains(&b)) {
            return None;
        }
        let offset = |v: &str| v.parse::<i16>().ok().filter(|o| (-1080..=1080).contains(o));
        let standard = offset(p.next()?)?;
        let summer = match p.next() {
            None => None,
            Some(s) => {
                let s = Summer { offset: offset(s)?, begins: Change::parse(p.next()?)?, ends: Change::parse(p.next()?)? };
                (s.offset > standard && s.begins.month != s.ends.month).then_some(Some(s))?
            }
        };
        p.next().is_none().then_some(Self { offset: standard, summer })
    }

    /// Minutes since 1970 on the wall
    fn wall(&self, utc_min: i64) -> i64 {
        let standard = utc_min + i64::from(self.offset);
        let Some(s) = self.summer else { return standard };
        let year = date(standard.div_euclid(DAY)).0;
        let begins = s.begins.at(year) - i64::from(self.offset);
        let ends = s.ends.at(year) - i64::from(s.offset);
        // South of the equator, summer goes on over New Year
        let summer = if begins < ends { (begins..ends).contains(&utc_min) } else { !(ends..begins).contains(&utc_min) };
        utc_min + i64::from(if summer { s.offset } else { self.offset })
    }

    /// From seconds since 1970 in UTC. None before 2025, as long as the clock is not set
    pub fn local(&self, utc_s: i64) -> Option<Local> {
        let wall = self.wall(utc_s.div_euclid(60));
        let day = wall.div_euclid(DAY);
        let (year, month, dom) = date(day);
        let minute = wall.rem_euclid(DAY);
        Some(Local {
            year: u16::try_from(year).ok().filter(|y| *y >= 2025)?,
            month: month as u8,
            day: dom as u8,
            hour: (minute / 60) as u8,
            minute: (minute % 60) as u8,
            weekday: (day + 4).rem_euclid(7) as u8,
        })
    }

    /// How many minutes the clock on the wall jumped ahead within the last `within` minutes: what was due then has not come
    pub fn skipped(&self, utc_s: i64, within: u16) -> u16 {
        let (now, within) = (utc_s.div_euclid(60), i64::from(within));
        u16::try_from(self.wall(now) - self.wall(now - within) - within).unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Israel: summer time begins on the Friday before the last Sunday in March
    #[test]
    fn two_days_before() {
        let z = Zone::parse("Asia/Jerusalem 120 180 3.5.0.-2760 10.5.0.120").unwrap();
        let hour = |month, day, h, m| z.local(utc(2027, month, day, h, m)).unwrap().hour;
        assert_eq!([hour(3, 25, 23, 59), hour(3, 26, 0, 0)], [1, 3]);
        assert_eq!([hour(10, 30, 22, 59), hour(10, 30, 23, 0)], [1, 1]);
        assert_eq!(Zone::parse("X 60 0 3.5.0.120 10.5.0.120"), None);
    }

    const NEW_YORK: &str = "America/New_York -300 -240 3.2.0.120 11.1.0.120";

    fn utc(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> i64 {
        (days(y, mo, d) * DAY + h * 60 + mi) * 60
    }
    fn at(zone: &str, t: i64) -> String {
        let l = Zone::parse(zone).unwrap().local(t).unwrap();
        format!("{}-{:02}-{:02} {:02}:{:02} {}", l.year, l.month, l.day, l.hour, l.minute, l.weekday)
    }

    #[test]
    fn dates_and_back() {
        for d in -1000..60_000 {
            let (y, m, dom) = date(d);
            assert_eq!(days(y, m, dom), d);
        }
        assert_eq!(date(0), (1970, 1, 1));
        assert_eq!(date(days(2028, 2, 29) + 1), (2028, 3, 1));
    }

    #[test]
    fn japan() {
        assert_eq!(Zone::parse("Asia/Tokyo 540"), Some(Zone::JAPAN));
        assert_eq!(at("Asia/Tokyo 540", utc(2026, 12, 31, 15, 0) + 59), "2027-01-01 00:00 5");
        assert_eq!(Zone::JAPAN.local(100), None, "not set yet");
        assert_eq!(Zone::JAPAN.skipped(utc(2026, 3, 8, 7, 0), 5), 0);
    }

    #[test]
    fn summer_time() {
        assert_eq!(at(NEW_YORK, utc(2026, 3, 8, 6, 59)), "2026-03-08 01:59 0");
        assert_eq!(at(NEW_YORK, utc(2026, 3, 8, 7, 0)), "2026-03-08 03:00 0");
        assert_eq!(at(NEW_YORK, utc(2026, 11, 1, 5, 59)), "2026-11-01 01:59 0");
        assert_eq!(at(NEW_YORK, utc(2026, 11, 1, 6, 0)), "2026-11-01 01:00 0");
        // The last Sunday, and summer over New Year
        assert_eq!(at("Europe/Paris 60 120 3.5.0.120 10.5.0.180", utc(2026, 3, 29, 1, 0)), "2026-03-29 03:00 0");
        let sydney = "Australia/Sydney 600 660 10.1.0.120 4.1.0.180";
        assert_eq!(at(sydney, utc(2026, 12, 31, 13, 0)), "2027-01-01 00:00 5");
        assert_eq!(at(sydney, utc(2026, 7, 1, 0, 0)), "2026-07-01 10:00 3");
        // On the evening before the last Sunday
        assert_eq!(at("America/Nuuk -120 -60 3.5.0.-60 10.5.0.0", utc(2026, 3, 29, 1, 0)), "2026-03-29 00:00 0");
    }

    #[test]
    fn what_the_jump_left_out() {
        let z = Zone::parse(NEW_YORK).unwrap();
        let jump = utc(2026, 3, 8, 7, 0);
        assert_eq!([-60, 0, 240, 299, 300].map(|s| z.skipped(jump + s, 5)), [0, 60, 60, 60, 0]);
        assert_eq!(z.skipped(utc(2026, 11, 1, 6, 0), 5), 0);
    }

    #[test]
    fn nonsense() {
        for bad in [
            "", "Asia/Tokyo", "540", " 540", "Asia/Tokyo 540 ", "Asia/Tokyo 5400", "Asia/<b> 540", "X 0 60", "X 0 60 3.5.0.60",
            "X 0 60 3.5.0.60 3.5.0.60", "X 0 60 13.5.0.60 10.5.0.60", "X 0 60 3.0.0.60 10.5.0.60", "X 0 60 3.5.7.60 10.5.0.60",
            "X 0 60 3.5.0.9999 10.5.0.60", "X 0 60 3.5.0 10.5.0.60", "X 0 0 3.5.0.60 10.5.0.60", "X 0 60 3.5.0.60 10.5.0.60 1",
        ] {
            assert_eq!(Zone::parse(bad), None, "{bad}");
        }
    }
}
