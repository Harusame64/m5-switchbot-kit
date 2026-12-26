//! What the KIT tells the user's server, as JSON. Only sent if the user has set an address.
//!
//! `{"v":1,"host":"switchbot","uptime_s":600,"seq":3,"devices":[...],"log":[...]}`. Times are ages in seconds, so that
//! the server needs no clock of ours. A log entry is sent once: with the first message that gets through after it.
//! One of a device that is no longer used by then is left out, except how that ended.
use core::fmt::{self, Write};

use sbl_core::adv::Door;
use sbl_core::history::Entry;
use sbl_core::table::Device;
use sbl_core::text::json_str;
use sbl_core::Mac;

/// First message this long after the start: Wi-Fi is not up at once, and the devices are not heard yet
pub const FIRST_S: u32 = 30;
pub const EVERY_S: u32 = 60;

pub fn head(out: &mut impl Write, host: &str, uptime_s: u32, seq: u32) -> fmt::Result {
    out.write_str(r#"{"v":1,"host":"#)?;
    json_str(out, host)?;
    write!(out, r#","uptime_s":{uptime_s},"seq":{seq}"#)
}

fn mac(out: &mut impl Write, m: Mac) -> fmt::Result {
    out.write_str(r#"{"mac":""#)?;
    m.iter().try_for_each(|b| write!(out, "{b:02x}"))?;
    out.write_char('"')
}

pub fn device(out: &mut impl Write, d: &Device, name: Option<&str>, now: u32) -> fmt::Result {
    mac(out, d.mac)?;
    if let Some(n) = name {
        out.write_str(r#","name":"#)?;
        json_str(out, n)?;
    }
    write!(out, r#","age_s":{},"rssi":{}"#, now.saturating_sub(d.value_s), d.rssi)?;
    if let Some(b) = d.battery.filter(|b| *b <= 100) {
        write!(out, r#","battery":{b}"#)?;
    }
    if let Some(c) = d.climate {
        let (sign, t) = (if c.deci_c < 0 { "-" } else { "" }, c.deci_c.unsigned_abs());
        write!(out, r#","temp":{sign}{}.{},"hum":{}"#, t / 10, t % 10, c.humidity)?;
    }
    if let Some(p) = d.plug {
        write!(out, r#","on":{},"watts":{}.{}"#, p.on, p.deci_w / 10, p.deci_w % 10)?;
    }
    if let Some(c) = d.contact {
        write!(out, r#","open":{}"#, c.door != Door::Closed)?;
        if let Some(s) = d.moved_ago(now) {
            write!(out, r#","moved_s":{s}"#)?;
        }
    }
    out.write_char('}')
}

pub fn event(out: &mut impl Write, e: &Entry, now: u32) -> fmt::Result {
    mac(out, e.mac)?;
    write!(out, r#","what":"{}","why":"{}","ago_s":{}}}"#, e.what.name(), e.why.name(), now.saturating_sub(e.at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sbl_core::adv::{Climate, Model, Plug};
    use sbl_core::history::{What, Why};

    fn dev() -> Device {
        Device {
            mac: [0xAB, 0xCD, 0, 0, 0, 1],
            random_addr: false,
            model: Model::PlugMiniUs,
            battery: None,
            climate: None,
            plug: None,
            contact: None,
            door_turned_s: None,
            bot: None,
            rssi: -60,
            seen_s: 95,
            value_s: 90,
        }
    }
    fn text(f: impl FnOnce(&mut String) -> fmt::Result) -> String {
        let mut s = String::new();
        f(&mut s).unwrap();
        s
    }

    #[test]
    fn devices() {
        let plug = Device { plug: Some(Plug { on: true, deci_w: 76 }), ..dev() };
        assert_eq!(
            text(|o| device(o, &plug, Some("間接\"照明\\"), 100)),
            r#"{"mac":"abcd00000001","name":"間接\"照明\\","age_s":10,"rssi":-60,"on":true,"watts":7.6}"#
        );
        let cold = Climate { deci_c: -5, humidity: 40 };
        let meter = Device { climate: Some(cold), battery: Some(127), ..dev() }; // 127 = unknown
        assert_eq!(text(|o| device(o, &meter, None, 100)), r#"{"mac":"abcd00000001","age_s":10,"rssi":-60,"temp":-0.5,"hum":40}"#);
        assert_eq!(text(|o| head(o, "switchbot", 600, 3)), r#"{"v":1,"host":"switchbot","uptime_s":600,"seq":3"#);
    }

    #[test]
    fn events() {
        let e = Entry { at: 40, mac: [1; 6], what: What::On, why: Why::Page };
        assert_eq!(text(|o| event(o, &e, 100)), r#"{"mac":"010101010101","what":"on","why":"page","ago_s":60}"#);
    }
}
