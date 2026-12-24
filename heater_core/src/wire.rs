//! The body sent to AWS (POST /reading) and its reply. Same format as gateway_core in the Arduino version.
use core::fmt::{self, Write};

use sbl_core::Mac;

use crate::json::{as_bool, as_f32, as_i64, as_str, field};

/// The meter now (only with a fresh reading)
#[derive(Debug, Clone, Copy)]
pub struct Meter {
    pub deci_c: i16,
    pub humidity: u8,
    pub battery: Option<u8>,
    pub rssi: i8,
    pub age_s: u32,
}

/// The plug now (only while its advertisements are readable)
#[derive(Debug, Clone, Copy)]
pub struct PlugNow {
    pub mac: Mac,
    pub on: bool,
    pub deci_w: u16,
    pub age_s: u32,
    /// Number of the last order carried out. 0 if none
    pub done: i64,
}

/// `aa:bb:cc:dd:ee:ff` (lowercase)
pub fn write_mac(out: &mut impl Write, mac: Mac) -> fmt::Result {
    for (i, b) in mac.iter().enumerate() {
        if i > 0 {
            out.write_char(':')?;
        }
        write!(out, "{b:02x}")?;
    }
    Ok(())
}

/// `aa:bb:cc:dd:ee:ff` (uppercase also accepted)
pub fn parse_colon_mac(s: &str) -> Option<Mac> {
    let b = s.as_bytes();
    if b.len() != 17 {
        return None;
    }
    let hex = |c: u8| (c as char).to_digit(16).map(|d| d as u8);
    let mut mac = [0; 6];
    for (i, out) in mac.iter_mut().enumerate() {
        if i > 0 && b[i * 3 - 1] != b':' {
            return None;
        }
        *out = hex(b[i * 3])? << 4 | hex(b[i * 3 + 1])?;
    }
    Some(mac)
}

fn write_deci(out: &mut impl Write, deci: i32) -> fmt::Result {
    let sign = if deci < 0 { "-" } else { "" };
    let a = deci.unsigned_abs();
    write!(out, "{sign}{}.{}", a / 10, a % 10)
}

fn write_battery(out: &mut impl Write, b: Option<u8>) -> fmt::Result {
    match b.filter(|b| *b <= 100) {
        Some(b) => write!(out, "{b}"),
        None => out.write_str("null"),
    }
}

/// The body to send. Without a fresh meter reading, temp is null (just a sign of life)
pub fn write_reading(
    out: &mut impl Write,
    meter_mac: Mac,
    meter: Option<&Meter>,
    plug: Option<&PlugNow>,
    seq: u32,
    uptime_s: u32,
) -> fmt::Result {
    out.write_str(r#"{"mac":""#)?;
    write_mac(out, meter_mac)?;
    match meter {
        Some(m) => {
            out.write_str(r#"","temp":"#)?;
            write_deci(out, i32::from(m.deci_c))?;
            write!(out, r#","hum":{},"battery":"#, m.humidity)?;
            write_battery(out, m.battery)?;
            write!(out, r#","rssi":{},"rx_age_s":{}"#, m.rssi, m.age_s)?;
        }
        None => out.write_str(r#"","temp":null,"battery":null"#)?,
    }
    write!(out, r#","seq":{seq},"uptime_s":{uptime_s}"#)?;
    if let Some(p) = plug {
        out.write_str(r#","plug":{"mac":""#)?;
        write_mac(out, p.mac)?;
        write!(out, r#"","on":{},"watts":"#, p.on)?;
        write_deci(out, i32::from(p.deci_w))?;
        write!(out, r#","rx_age_s":{},"done":{}}}"#, p.age_s, p.done.max(0))?;
    }
    out.write_char('}')
}

/// The current order for the plug (main Lambda v8.19 and later)
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Order {
    pub plug: Mac,
    pub on: bool,
    /// When the order was issued (UNIX seconds). Newer orders are larger
    pub id: i64,
    /// Age of the order (seconds) when AWS wrote the reply
    pub age_s: u32,
    /// How many seconds to stay ON. 0 means until the next order
    pub on_for_s: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Pid,
    Idle,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Status {
    /// Home mode
    pub home: Option<bool>,
    pub target: Option<f32>,
    /// 0〜1
    pub duty: Option<f32>,
    pub mode: Option<Mode>,
    /// The plug state as AWS knows it
    pub plug: Option<bool>,
    pub run_ts: Option<i64>,
    pub now: Option<i64>,
    pub recorded: bool,
    pub order: Option<Order>,
}

/// The reply body. None if it is not readable as an object. A malformed field counts as missing
/// (for the order, a single malformed field means "no order")
pub fn parse_status(body: &str) -> Option<Status> {
    let obj = body.trim();
    if !obj.starts_with('{') || !json_ok(obj) {
        return None;
    }
    let get = |k| field(obj, k);
    Some(Status {
        home: get("override").and_then(as_bool),
        target: get("target").and_then(as_f32),
        duty: get("duty").and_then(as_f32).map(|d| d.clamp(0.0, 1.0)),
        mode: get("mode").and_then(as_str).map(|m| match m {
            "PID" => Mode::Pid,
            "Idle" => Mode::Idle,
            _ => Mode::Other,
        }),
        plug: get("plug").and_then(as_str).and_then(|p| match p {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        }),
        run_ts: get("run_ts").and_then(as_i64),
        now: get("now").and_then(as_i64),
        recorded: get("recorded").and_then(as_bool).unwrap_or(false),
        order: get("order").and_then(parse_order),
    })
}

/// Whether brackets and strings are closed and it ends with the outermost object (never use half of a broken reply).
/// Opening bracket kinds are remembered up to depth 64 and matched with the closing ones. Anything deeper is refused
fn json_ok(obj: &str) -> bool {
    let b = obj.as_bytes();
    // 1 bit per level: 1 = '{', 0 = '['
    let (mut kinds, mut depth, mut i, mut in_str) = (0u64, 0u32, 0usize, false);
    while i < b.len() {
        match (in_str, b[i]) {
            (true, b'\\') => i += 1,
            (true, b'"') | (false, b'"') => in_str = !in_str,
            (false, c @ (b'{' | b'[')) => {
                if depth == 64 {
                    return false;
                }
                kinds = (kinds << 1) | u64::from(c == b'{');
                depth += 1;
            }
            (false, c @ (b'}' | b']')) => {
                if depth == 0 || (kinds & 1 == 1) != (c == b'}') {
                    return false;
                }
                kinds >>= 1;
                depth -= 1;
                if depth == 0 && i + 1 != b.len() {
                    return false;
                }
            }
            _ => {}
        }
        i += 1;
    }
    depth == 0 && !in_str
}

fn parse_order(v: &str) -> Option<Order> {
    if v == "null" {
        return None;
    }
    let on_for_s = match field(v, "on_for") {
        None | Some("null") => 0,
        Some(s) => u32::try_from(as_i64(s)?).ok().filter(|s| *s <= 600)?,
    };
    Some(Order {
        plug: parse_colon_mac(field(v, "mac").and_then(as_str)?)?,
        on: field(v, "on").and_then(as_bool)?,
        id: field(v, "id").and_then(as_i64)?,
        age_s: u32::try_from(field(v, "age").and_then(as_i64)?).ok()?,
        on_for_s,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Buf(String);
    impl Write for Buf {
        fn write_str(&mut self, s: &str) -> fmt::Result {
            self.0.push_str(s);
            Ok(())
        }
    }
    const METER: Mac = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55];
    const PLUG: Mac = [0x66, 0x77, 0x88, 0x99, 0xAA, 0xBB];

    #[test]
    fn reading_same_as_arduino() {
        let m = Meter { deci_c: 234, humidity: 41, battery: Some(88), rssi: -62, age_s: 12 };
        let p = PlugNow { mac: PLUG, on: true, deci_w: 388, age_s: 3, done: 1_800_000_000 };
        let mut b = Buf(String::new());
        write_reading(&mut b, METER, Some(&m), Some(&p), 1234, 5678).unwrap();
        assert_eq!(
            b.0,
            r#"{"mac":"00:11:22:33:44:55","temp":23.4,"hum":41,"battery":88,"rssi":-62,"rx_age_s":12,"seq":1234,"uptime_s":5678,"plug":{"mac":"66:77:88:99:aa:bb","on":true,"watts":38.8,"rx_age_s":3,"done":1800000000}}"#
        );
        let mut b = Buf(String::new());
        write_reading(&mut b, METER, None, None, 1, 2).unwrap();
        assert_eq!(b.0, r#"{"mac":"00:11:22:33:44:55","temp":null,"battery":null,"seq":1,"uptime_s":2}"#);
        let m = Meter { deci_c: -5, humidity: 0, battery: None, rssi: 0, age_s: 0 };
        let mut b = Buf(String::new());
        write_reading(&mut b, METER, Some(&m), None, 1, 2).unwrap();
        assert!(b.0.contains(r#""temp":-0.5,"hum":0,"battery":null"#), "{}", b.0);
    }

    #[test]
    fn mac_both_ways() {
        let mut b = Buf(String::new());
        write_mac(&mut b, PLUG).unwrap();
        assert_eq!(parse_colon_mac(&b.0), Some(PLUG));
        assert_eq!(parse_colon_mac("66:77:88:99:aa:bG"), None);
        assert_eq!(parse_colon_mac("66-77-88-99-aa-bb"), None);
        assert_eq!(parse_colon_mac("66778899aabb"), None);
    }

    #[test]
    fn status_from_lambda() {
        let s = parse_status(
            r#"{"override": false, "target": 24.0, "duty": 0.6037, "mode": "PID", "plug": "on", "run_ts": 1797804027, "now": 1797804100,
               "order": {"mac": "66:77:88:99:aa:bb", "on": true, "id": 1797804000, "age": 100, "on_for": 120}, "recorded": true, "plug_recorded": true}"#,
        )
        .unwrap();
        assert_eq!(s.home, Some(false));
        assert_eq!(s.target, Some(24.0));
        assert_eq!(s.mode, Some(Mode::Pid));
        assert_eq!(s.plug, Some(true));
        assert!(s.recorded);
        assert_eq!(
            s.order,
            Some(Order { plug: PLUG, on: true, id: 1_797_804_000, age_s: 100, on_for_s: 120 })
        );
    }

    #[test]
    fn nulls_and_bad_orders() {
        let s = parse_status(r#"{"override":null,"target":null,"duty":1.7,"mode":null,"plug":null,"order":null}"#).unwrap();
        assert_eq!((s.home, s.target, s.duty, s.mode, s.plug, s.order), (None, None, Some(1.0), None, None, None));
        for bad in [
            r#"{"mac":"66:77:88:99:aa:bb","on":"yes","id":1,"age":0}"#,
            r#"{"mac":"66:77:88:99:aa:bb","on":true,"id":1,"age":-1}"#,
            r#"{"mac":"66:77:88:99:aa:bb","on":true,"id":1,"age":0,"on_for":601}"#,
            r#"{"mac":"66:77:88:99:aa:bb","on":true,"id":1.5,"age":0}"#,
            r#"{"mac":"bad","on":true,"id":1,"age":0}"#,
            r#"{"on":true,"id":1,"age":0}"#,
        ] {
            let body = format!(r#"{{"order":{bad}}}"#);
            assert_eq!(parse_status(&body).unwrap().order, None, "{bad}");
        }
    }

    #[test]
    fn broken_bodies() {
        for bad in ["", "null", "[]", r#"{"a":1"#, r#"{"a":1}}"#, r#"{"a":"1}"#, "<html>",
            r#"{"order":{"on":true,"id":1]}"#, r#"{"a":[1}]}"#, "}{"] {
            assert_eq!(parse_status(bad), None, "{bad}");
        }
        let deep = "[".repeat(70) + &"]".repeat(70);
        assert!(!json_ok(&deep));
        assert!(json_ok(r#"{"a":[{"b":"]}"},[]]}"#));
    }
}
