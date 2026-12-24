//! A single rule: "when the meter drops below X °C, turn the plug ON for N minutes, then rest for M minutes"

use crate::{adv::Climate, parse_mac, pulse::OnTime, Mac};

/// Never act on a temperature older than this
pub const MAX_AGE_S: u32 = 120;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    enabled: bool,
    meter: Mac,
    plug: Mac,
    below_deci_c: i16,
    on_min: u8,
    rest_min: u8,
}

const VERSION: u8 = 1;
pub const BYTES: usize = 18;

impl Rule {
    /// None if out of range
    pub fn new(enabled: bool, meter: Mac, plug: Mac, below_deci_c: i16, on_min: u8, rest_min: u8) -> Option<Self> {
        let ok = meter != plug
            && (-200..=500).contains(&below_deci_c)
            && (1..=60).contains(&on_min)
            && (1..=120).contains(&rest_min);
        ok.then_some(Self { enabled, meter, plug, below_deci_c, on_min, rest_min })
    }

    pub fn enabled(&self) -> bool {
        self.enabled
    }
    pub fn meter(&self) -> Mac {
        self.meter
    }
    pub fn plug(&self) -> Mac {
        self.plug
    }
    pub fn below_deci_c(&self) -> i16 {
        self.below_deci_c
    }
    pub fn on_min(&self) -> u8 {
        self.on_min
    }
    pub fn rest_min(&self) -> u8 {
        self.rest_min
    }

    pub fn on_time(&self) -> Option<OnTime> {
        OnTime::from_secs(u16::from(self.on_min) * 60)
    }

    /// Whether to turn ON now. `measured` is the temperature and its age (seconds)
    pub fn wants_on(&self, measured: Option<(Climate, u32)>, ended_at: u32, now: u32) -> bool {
        self.enabled
            && now.saturating_sub(ended_at) >= u32::from(self.rest_min) * 60
            && measured.is_some_and(|(c, age)| age <= MAX_AGE_S && c.deci_c < self.below_deci_c)
    }

    /// From the page: `enabled=1&meter=...&plug=...&below=215&on=3&rest=10`. `below` is in 0.1 °C.
    /// None for unknown, repeated or missing fields
    pub fn parse_form(s: &str) -> Option<Self> {
        let (mut en, mut meter, mut plug, mut below, mut on, mut rest) = (None, None, None, None, None, None);
        fn put<T>(slot: &mut Option<T>, v: Option<T>) -> Option<()> {
            if slot.is_some() {
                return None;
            }
            *slot = Some(v?);
            Some(())
        }
        for part in s.split('&') {
            let (k, v) = part.split_once('=')?;
            match k {
                "enabled" => put(&mut en, match v { "0" => Some(false), "1" => Some(true), _ => None })?,
                "meter" => put(&mut meter, parse_mac(v))?,
                "plug" => put(&mut plug, parse_mac(v))?,
                "below" => put(&mut below, v.parse().ok())?,
                "on" => put(&mut on, v.parse().ok())?,
                "rest" => put(&mut rest, v.parse().ok())?,
                _ => return None,
            }
        }
        Self::new(en?, meter?, plug?, below?, on?, rest?)
    }

    pub fn to_bytes(&self) -> [u8; BYTES] {
        let mut b = [0; BYTES];
        b[0] = VERSION;
        b[1] = self.enabled.into();
        b[2..8].copy_from_slice(&self.meter);
        b[8..14].copy_from_slice(&self.plug);
        b[14..16].copy_from_slice(&self.below_deci_c.to_le_bytes());
        b[16] = self.on_min;
        b[17] = self.rest_min;
        b
    }

    /// Stored values are range-checked again before use
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let b: &[u8; BYTES] = b.try_into().ok()?;
        if b[0] != VERSION || b[1] > 1 {
            return None;
        }
        let mac = |i: usize| [b[i], b[i + 1], b[i + 2], b[i + 3], b[i + 4], b[i + 5]];
        Self::new(b[1] == 1, mac(2), mac(8), i16::from_le_bytes([b[14], b[15]]), b[16], b[17])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const FORM: &str = "enabled=1&meter=010101010101&plug=020202020202&below=215&on=3&rest=10";

    fn at(deci_c: i16, age: u32) -> Option<(Climate, u32)> {
        Some((Climate { deci_c, humidity: 40 }, age))
    }

    #[test]
    fn form_and_bytes_round_trip() {
        let r = Rule::parse_form(FORM).unwrap();
        assert_eq!(r, Rule::new(true, [1; 6], [2; 6], 215, 3, 10).unwrap());
        assert_eq!(Rule::from_bytes(&r.to_bytes()), Some(r));
        let mut b = r.to_bytes();
        b[16] = 0;
        assert_eq!(Rule::from_bytes(&b), None);
        assert_eq!(Rule::from_bytes(&b[1..]), None);
    }

    #[test]
    fn bad_forms_are_refused() {
        for (from, to) in [
            ("on=3", "on=0"), ("on=3", "on=61"), ("on=3", "on=-1"), ("rest=10", "rest=0"), ("rest=10", "rest=121"),
            ("below=215", "below=501"), ("below=215", "below=21.5"), ("enabled=1", "enabled=2"),
            ("plug=020202020202", "plug=010101010101"), ("&rest=10", ""), ("rest=10", "rest=10&rest=10"),
            ("rest=10", "rest=10&x=1"), ("rest=10", "rest"),
        ] {
            let s = FORM.replace(from, to);
            assert_eq!(Rule::parse_form(&s), None, "{s}");
        }
        assert_eq!(Rule::parse_form(""), None);
    }

    #[test]
    fn every_valid_rule_has_an_on_time() {
        for on in 1..=60 {
            assert!(Rule::new(true, [1; 6], [2; 6], 200, on, 1).unwrap().on_time().is_some());
        }
    }

    #[test]
    fn when_to_turn_on() {
        let r = Rule::parse_form(FORM).unwrap();
        assert!(r.wants_on(at(214, 0), 0, 600));
        assert!(!r.wants_on(at(215, 0), 0, 600)); // not at exactly the threshold
        assert!(!r.wants_on(at(214, 121), 0, 600)); // too old
        assert!(!r.wants_on(None, 0, 600));
        assert!(!r.wants_on(at(214, 0), 0, 599)); // still resting (the same right after boot)
        let off = Rule::parse_form(&FORM.replace("enabled=1", "enabled=0")).unwrap();
        assert!(!off.wants_on(at(100, 0), 0, 9999));
    }
}
