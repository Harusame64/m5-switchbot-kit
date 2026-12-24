//! Reads SwitchBot BLE advertisements.
//!
//! Service data (UUID 0xFD3D): [0] model code (bit 7 marks encryption) [1] status [2] battery %
//!   Meters continue with [3] decimal part [4] sign (1 = positive) + integer part [5] humidity % (absent on newer firmware)
//!   Contact sensors continue with [1] bit 6 = something is moving [3] bit 0 = bright, bits 1-2 = door,
//!   bit 7 / bit 6 = top bits of [4][5] seconds since the last motion / [6][7] seconds since the door last moved
//!   [8] low 4 bits = how often the button on the sensor was pressed
//!   Bots carry [1] bit 7 = the mode set in the app (0 = press, 1 = switch)
//! Manufacturer data (after removing company ID 0x0969): [0..6] MAC [6] sequence number
//!   Meters: [8] decimal part [9] sign + integer part [10] humidity %
//!   Plug Mini: [7] 0x80=ON / 0x00=OFF  [10] bits 0-6 and [11] are the power (in 0.1 W)
//!
//! Anything out of range is dropped as a broken advertisement.

pub const COMPANY_ID: u16 = 0x0969;
pub const SERVICE_UUID16: u16 = 0xFD3D;

/// Temperature is an integer in 0.1 °C (no floating point error)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Climate {
    pub deci_c: i16,
    pub humidity: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plug {
    pub on: bool,
    pub deci_w: u16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Door {
    Closed,
    Open,
    /// Has been open for long
    LeftOpen,
}

/// A contact sensor also sees motion and light. The seconds are as of the advertisement
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Contact {
    pub door: Door,
    pub door_s: u32,
    pub moving: bool,
    pub motion_s: u32,
    pub bright: bool,
    pub presses: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bot {
    /// Set in the SwitchBot app. True = has an ON side and an OFF side, false = presses and comes back
    pub switch_mode: bool,
    /// A password is set
    pub locked: bool,
}

impl Bot {
    /// Whether we can press it. `has_key`: we were told its password
    pub fn pressable(self, has_key: bool) -> bool {
        !self.switch_mode && (!self.locked || has_key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Bot,
    Contact,
    Meter,
    PlugMini,
}

/// Model. The value is the model code
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Model {
    Bot = 0x48,
    Contact = 0x64,
    Meter = 0x54,
    MeterPlus = 0x69,
    OutdoorMeter = 0x77,
    PlugMiniUs = 0x67,
    PlugMiniJp = 0x6A,
}

impl Model {
    pub fn from_code(code: u8) -> Option<Self> {
        [Self::Bot, Self::Contact, Self::Meter, Self::MeterPlus, Self::OutdoorMeter, Self::PlugMiniUs, Self::PlugMiniJp]
            .into_iter()
            .find(|&m| m as u8 == code & 0x7F)
    }

    pub fn kind(self) -> Kind {
        match self {
            Self::Meter | Self::MeterPlus | Self::OutdoorMeter => Kind::Meter,
            Self::Bot => Kind::Bot,
            Self::Contact => Kind::Contact,
            Self::PlugMiniUs | Self::PlugMiniJp => Kind::PlugMini,
        }
    }

    /// Name shown on screen (goes into JSON as is, so it must not contain `"` or `\`)
    pub fn label(self) -> &'static str {
        match self {
            Self::Bot => "ボット",
            Self::Contact => "開閉センサー",
            Self::Meter => "温湿度計",
            Self::MeterPlus => "温湿度計プラス",
            Self::OutdoorMeter => "防水温湿度計",
            Self::PlugMiniUs => "プラグミニ（米国版）",
            Self::PlugMiniJp => "プラグミニ",
        }
    }
}

/// What the service data tells us
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Service {
    pub model: Model,
    pub battery: Option<u8>,
    pub climate: Option<Climate>,
    pub contact: Option<Contact>,
    pub bot: Option<Bot>,
}

pub fn parse_service(d: &[u8]) -> Option<Service> {
    let model = Model::from_code(*d.first()?)?;
    let kind = model.kind();
    Some(Service {
        model,
        battery: d.get(2).map(|b| b & 0x7F).filter(|&b| b <= 100 && kind != Kind::PlugMini),
        climate: d.get(3..6).filter(|_| kind == Kind::Meter).and_then(climate),
        bot: d.get(1).filter(|_| kind == Kind::Bot).map(|b| Bot { switch_mode: b & 0x80 != 0, locked: d[0] & 0x80 != 0 }),
        contact: d.get(..9).filter(|_| kind == Kind::Contact).and_then(contact),
    })
}

fn contact(d: &[u8]) -> Option<Contact> {
    let door = match d[3] >> 1 & 3 {
        0 => Door::Closed,
        1 => Door::Open,
        2 => Door::LeftOpen,
        _ => return None,
    };
    let secs = |top: u8, at: usize| u32::from_be_bytes([0, top & 1, d[at], d[at + 1]]);
    Some(Contact {
        door,
        door_s: secs(d[3] >> 6, 6),
        moving: d[1] & 0x40 != 0,
        motion_s: secs(d[3] >> 7, 4),
        bright: d[3] & 1 != 0,
        presses: d[8] & 0x0F,
    })
}

/// Manufacturer data of a meter (without the company ID)
pub fn parse_meter(d: &[u8]) -> Option<Climate> {
    climate(d.get(8..11)?)
}

/// Manufacturer data of a Plug Mini (without the company ID)
pub fn parse_plug(d: &[u8]) -> Option<Plug> {
    let w = d.get(10..12)?;
    let on = match d[7] {
        0x80 => true,
        0x00 => false,
        _ => return None,
    };
    Some(Plug { on, deci_w: u16::from_be_bytes([w[0] & 0x7F, w[1]]) })
}

fn climate(d: &[u8]) -> Option<Climate> {
    let &[frac, int, hum] = d else { return None };
    let (frac, humidity) = (frac & 0x0F, hum & 0x7F);
    if frac > 9 || humidity > 100 {
        return None;
    }
    let abs = i16::from(int & 0x7F) * 10 + i16::from(frac);
    let deci_c = if int & 0x80 != 0 { abs } else { -abs };
    // 0.0 °C together with 0% is the device's "empty" reading
    (deci_c != 0 || humidity != 0).then_some(Climate { deci_c, humidity })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(deci_c: i16, humidity: u8) -> Option<Climate> {
        Some(Climate { deci_c, humidity })
    }

    #[test]
    fn real_meter_advert() {
        // Received from a real device, but for its address (22.2 °C, 46%, battery 61%)
        let s = parse_service(&[0x69, 0x00, 0x3D, 0x02, 0x96, 0x2E]).unwrap();
        assert_eq!((s.model, s.battery, s.climate), (Model::MeterPlus, Some(61), c(222, 46)));
        let m = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x2F, 0x03, 0x02, 0x96, 0x2E];
        assert_eq!(parse_meter(&m), c(222, 46));
    }

    #[test]
    fn real_plug_advert() {
        let off = [0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0x3F, 0x00, 0x10, 0x29, 0x00, 0x00];
        let on = [0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB, 0x4E, 0x80, 0x10, 0x29, 0x01, 0x84];
        assert_eq!(parse_plug(&off), Some(Plug { on: false, deci_w: 0 }));
        assert_eq!(parse_plug(&on), Some(Plug { on: true, deci_w: 388 }));
        let mut bad = on;
        bad[7] = 0x40;
        assert_eq!(parse_plug(&bad), None);
    }

    #[test]
    fn real_contact_advert() {
        let real = [0x64, 0x20, 0x28, 0x01, 0x01, 0x29, 0x0A, 0x9A, 0x8A];
        let s = parse_service(&real).unwrap();
        let c = Contact { door: Door::Closed, door_s: 2714, moving: false, motion_s: 297, bright: true, presses: 10 };
        assert_eq!((s.model, s.battery, s.climate, s.contact), (Model::Contact, Some(40), None, Some(c)));
        // Moving, dark, open, both seconds past 16 bits
        let s = parse_service(&[0x64, 0x40, 0x28, 0xC2, 0, 1, 0, 2, 0]).unwrap().contact.unwrap();
        assert_eq!((s.door, s.moving, s.bright, s.motion_s, s.door_s), (Door::Open, true, false, 65_537, 65_538));
        assert_eq!(parse_service(&[0x64, 0, 0x28, 0x06, 0, 0, 0, 0, 0]).unwrap().contact, None); // no such door
        assert_eq!(parse_service(&real[..8]).unwrap().contact, None);
    }

    #[test]
    fn real_bot_advert() {
        let s = parse_service(&[0x48, 0x00, 0x64, 0x00]).unwrap();
        let bot = Bot { switch_mode: false, locked: false };
        assert_eq!((s.model, s.battery, s.bot), (Model::Bot, Some(100), Some(bot)));
        assert!(bot.pressable(false));
        let switch = parse_service(&[0x48, 0x80, 50]).unwrap().bot.unwrap();
        assert!(!switch.pressable(false) && !switch.pressable(true));
        let locked = parse_service(&[0xC8, 0x00, 50]).unwrap().bot.unwrap();
        assert!(!locked.pressable(false) && locked.pressable(true));
        assert_eq!(parse_service(&[0x48]).unwrap().bot, None);
        assert_eq!(parse_service(&[0x69, 0x80, 0x3D]).unwrap().bot, None); // other models never have one
    }

    #[test]
    fn short_service_has_battery_only() {
        let s = parse_service(&[0x80 | 0x69, 0x00, 0x80 | 75]).unwrap();
        assert_eq!((s.battery, s.climate), (Some(75), None));
    }

    #[test]
    fn model_from_code() {
        for (code, model, kind) in [
            (0x48, Model::Bot, Kind::Bot),
            (0x64, Model::Contact, Kind::Contact),
            (0x54, Model::Meter, Kind::Meter),
            (0x69, Model::MeterPlus, Kind::Meter),
            (0x77, Model::OutdoorMeter, Kind::Meter),
            (0x67, Model::PlugMiniUs, Kind::PlugMini),
            (0x6A, Model::PlugMiniJp, Kind::PlugMini),
        ] {
            // The top bit marks encryption. It does not affect the model
            for c in [code, code | 0x80] {
                assert_eq!(Model::from_code(c).map(|m| (m, m.kind())), Some((model, kind)));
            }
            assert!(!model.label().contains(['"', '\\']));
        }
        assert_eq!(Model::from_code(0x6D), None);
    }

    #[test]
    fn negative_and_out_of_range() {
        assert_eq!(climate(&[3, 5, 60]), c(-53, 60));
        assert_eq!(climate(&[10, 0x80 | 20, 40]), None);
        assert_eq!(climate(&[1, 0x80 | 20, 101]), None);
        assert_eq!(climate(&[0, 0x80, 0]), None); // empty reading
        assert_eq!(climate(&[0, 0x80, 30]), c(0, 30)); // with humidity it is a real 0.0 °C
    }

    #[test]
    fn never_panics_on_any_length() {
        for fill in [0x00u8, 0x48, 0x54, 0x64, 0x69, 0x6A, 0x80, 0xFF] {
            let buf = [fill; 40];
            for n in 0..=buf.len() {
                let _ = (parse_service(&buf[..n]), parse_meter(&buf[..n]), parse_plug(&buf[..n]));
            }
        }
        assert_eq!(parse_service(&[0x6D, 0, 0]), None); // unknown model
    }
}
