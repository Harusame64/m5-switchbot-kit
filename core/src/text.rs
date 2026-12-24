//! Text exchanged with the pages.

use core::fmt::{self, Write};

/// Writes a JSON string (including the surrounding quotes)
pub fn json_str(out: &mut impl Write, s: &str) -> fmt::Result {
    out.write_char('"')?;
    for c in s.chars() {
        match c {
            '"' | '\\' => {
                out.write_char('\\')?;
                out.write_char(c)?;
            }
            c if c < ' ' => write!(out, "\\u{:04x}", c as u32)?,
            c => out.write_char(c)?,
        }
    }
    out.write_char('"')
}

/// Wi-Fi settings. Line 1 is the name, line 2 the password (empty if none).
/// Spaces around the name are part of it, so they are not trimmed
pub fn parse_wifi(body: &str) -> Option<(&str, &str)> {
    let (ssid, pass) = body.split_once('\n')?;
    let hex64 = pass.len() == 64 && pass.bytes().all(|b| b.is_ascii_hexdigit());
    let text = (8..=63).contains(&pass.len()) && pass.bytes().all(|b| (b' '..=b'~').contains(&b));
    let ok = (1..=32).contains(&ssid.len())
        && !ssid.chars().any(char::is_control)
        && (pass.is_empty() || text || hex64);
    ok.then_some((ssid, pass))
}

/// Settings body, one `key=value` per line. Spaces around the value are part of it.
/// Keys are 1-13 lowercase letters, digits or `_`; values have no control characters. None if malformed
pub fn parse_setting_line(line: &str) -> Option<(&str, &str)> {
    let (key, value) = line.split_once('=')?;
    let key_ok = (1..=13).contains(&key.len())
        && key.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_');
    (key_ok && !value.chars().any(char::is_control)).then_some((key, value))
}

/// Whether to trust the Host header of a changing request. Only an IPv4 address or `name.local` (a port is allowed).
/// Refuses, by name, attempts to point another site's name at a device at home (DNS rebinding)
pub fn host_ok(host: &str) -> bool {
    let name = match host.rsplit_once(':') {
        Some((n, port)) if !port.is_empty() && port.bytes().all(|b| b.is_ascii_digit()) => n,
        Some(_) => return false,
        None => host,
    };
    let ip = name.split('.').count() == 4
        && name.split('.').all(|p| !p.is_empty() && p.len() <= 3 && p.bytes().all(|b| b.is_ascii_digit()));
    let local = name
        .strip_suffix(".local")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'));
    ip || local
}

/// Device name (the `name` in `name.local`). Up to 32 lowercase letters, digits or `-`, not starting or ending with `-`
pub fn host_name_ok(name: &str) -> bool {
    (1..=32).contains(&name.len())
        && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !name.starts_with('-')
        && !name.ends_with('-')
}

/// Longest name settable from the page, so that adding `-NNNN` still fits the 32 characters of [`host_name_ok`]
pub const HOST_NAME_MAX: usize = 27;

/// A name settable from the page. A trailing number (after `-`) has at most 4 digits, so that counting up cannot overflow
pub fn host_name_settable(name: &str) -> bool {
    let digits = name.rsplit_once('-').map_or("", |(_, d)| d);
    host_name_ok(name)
        && name.len() <= HOST_NAME_MAX
        && !(digits.len() > 4 && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// The next candidate when a name is taken, as `(base, number)`. The name is `base-number`.
/// `switchbot` -> `switchbot-2`, `switchbot-2` -> `switchbot-3`. A trailing number of up to 4 digits (2 or more, no
/// leading 0) is incremented; otherwise `-2` is added. None if longer than 32 characters
pub fn next_host_name(name: &str) -> Option<(&str, u16)> {
    let counted = name.rsplit_once('-').and_then(|(base, d)| {
        let ok = (1..=4).contains(&d.len()) && !d.starts_with('0') && d.bytes().all(|b| b.is_ascii_digit());
        let n: u16 = if ok { d.parse().ok()? } else { return None };
        (n >= 2).then_some((base, n + 1))
    });
    let (base, n) = counted.unwrap_or((name, 2));
    let digits = if n >= 10_000 { 5 } else if n >= 1000 { 4 } else if n >= 100 { 3 } else if n >= 10 { 2 } else { 1 };
    (base.len() + 1 + digits <= 32).then_some((base, n))
}

/// `HH:MM-HH:MM` -> a pair of minutes since 0:00. May cross midnight (`22:00-07:00`)
pub fn parse_window(s: &str) -> Option<(u16, u16)> {
    let hhmm = |t: &str| -> Option<u16> {
        let (h, m) = t.split_once(':')?;
        let ok = |d: &str| d.len() == 2 && d.bytes().all(|b| b.is_ascii_digit());
        if !ok(h) || !ok(m) {
            return None;
        }
        let (h, m): (u16, u16) = (h.parse().ok()?, m.parse().ok()?);
        (h < 24 && m < 60).then_some(h * 60 + m)
    };
    let (a, b) = s.split_once('-')?;
    Some((hhmm(a)?, hhmm(b)?))
}

/// Whether `minute` (since 0:00) is from `start` up to `end` (excluding `end`). If equal, always outside
pub fn in_window(minute: u16, start: u16, end: u16) -> bool {
    if start <= end {
        (start..end).contains(&minute)
    } else {
        minute >= start || minute < end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn json_escapes() {
        let mut s = String::new();
        json_str(&mut s, "居間 \"a\\b\"\n</script>").unwrap();
        assert_eq!(s, "\"居間 \\\"a\\\\b\\\"\\u000a</script>\"");
    }

    #[test]
    fn setting_lines() {
        assert_eq!(parse_setting_line("url=https://a/b?x=1"), Some(("url", "https://a/b?x=1")));
        assert_eq!(parse_setting_line("token="), Some(("token", "")));
        assert_eq!(parse_setting_line("plug_2= 居間 "), Some(("plug_2", " 居間 ")));
        for bad in ["", "url", "=x", "URL=x", "a-b=x", "abcdefghijklmn=x", "url=a\tb", "url=a\rb"] {
            assert_eq!(parse_setting_line(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn hosts() {
        for ok in ["192.168.0.122", "192.168.71.1:80", "switchbot.local", "switchbot-1234.local:80"] {
            assert!(host_ok(ok), "{ok}");
        }
        for bad in ["", "evil.example.com", "evil.com.local.example", "a.b.local", ".local", "1.2.3", "1.2.3.4:", "x:80:80"] {
            assert!(!host_ok(bad), "{bad}");
        }
    }

    #[test]
    fn host_names() {
        for ok in ["switchbot", "switchbot-2", "a", "heater-1f", &"a".repeat(32)] {
            assert!(host_name_ok(ok), "{ok}");
        }
        for bad in ["", "-a", "a-", "Switchbot", "a.b", "a b", "居間", "a_b", &"a".repeat(33)] {
            assert!(!host_name_ok(bad), "{bad}");
        }
    }

    #[test]
    fn settable_host_names() {
        assert!(host_name_settable("switchbot"));
        assert!(host_name_settable("kitchen-1234"));
        assert!(host_name_settable(&"a".repeat(27)));
        assert!(!host_name_settable(&"a".repeat(28)));
        assert!(!host_name_settable("a-12345"));
        assert!(!host_name_settable("Switchbot"));
    }

    #[test]
    fn next_host_names() {
        let next = |n: &str| next_host_name(n).map(|(b, i)| format!("{b}-{i}"));
        assert_eq!(next("switchbot").as_deref(), Some("switchbot-2"));
        assert_eq!(next("switchbot-2").as_deref(), Some("switchbot-3"));
        assert_eq!(next("switchbot-9").as_deref(), Some("switchbot-10"));
        assert_eq!(next("heater-1").as_deref(), Some("heater-1-2"));
        assert_eq!(next("heater-1f").as_deref(), Some("heater-1f-2"));
        assert_eq!(next("a-0099").as_deref(), Some("a-0099-2"));
        assert_eq!(next("a-9999").as_deref(), Some("a-10000"));
        assert_eq!(next("123").as_deref(), Some("123-2"));
        // Even the longest name settable from the page stays within 32 characters when counted up
        let long = "a".repeat(27);
        let mut n = long.clone();
        for _ in 0..20 {
            n = next(&n).unwrap();
        }
        assert_eq!(n, format!("{long}-21"));
        assert_eq!(next(&"a".repeat(31)), None);
    }

    #[test]
    fn windows() {
        assert_eq!(parse_window("22:00-07:00"), Some((1320, 420)));
        assert_eq!(parse_window("00:00-23:59"), Some((0, 1439)));
        for bad in ["", "22:00", "22:00-7:00", "24:00-07:00", "22:60-07:00", "22:00 - 07:00", "aa:bb-cc:dd"] {
            assert_eq!(parse_window(bad), None, "{bad}");
        }
        let (s, e) = (1320, 420);
        assert!(in_window(1320, s, e) && in_window(0, s, e) && in_window(419, s, e));
        assert!(!in_window(420, s, e) && !in_window(1319, s, e));
        assert!(in_window(60, 0, 120) && !in_window(120, 0, 120));
        assert!(!in_window(100, 100, 100));
    }

    #[test]
    fn wifi() {
        assert_eq!(parse_wifi("home\n12345678"), Some(("home", "12345678")));
        assert_eq!(parse_wifi(" 自宅 \n"), Some((" 自宅 ", "")));
        let (long, hex, not_hex) = ("a".repeat(33), "0aF".repeat(21) + "9", "z".repeat(64));
        assert!(parse_wifi(&format!("a\n{hex}")).is_some());
        for bad in ["", "home", "\n12345678", "home\n1234567", "home\n12345678\n", "home\n１２３４"] {
            assert_eq!(parse_wifi(bad), None, "{bad:?}");
        }
        assert_eq!(parse_wifi(&format!("{long}\n")), None);
        assert_eq!(parse_wifi(&format!("a\n{not_hex}")), None);
    }
}
