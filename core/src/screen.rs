//! What a display (on devices which have one) shows. How it is drawn is in the crate `sbl-screen`

/// The name of the device's own Wi-Fi in setup mode
pub const SETUP_SSID: &str = "switchbot-local";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Scene<'a> {
    /// Setup mode: how to join our own Wi-Fi. The password
    Setup(&'a str),
    /// Where the pages are. The IP address
    Address(&'a str),
    Offline,
    /// The idle picture of the app, as on the 25 LEDs
    Picture(&'a crate::art::Picture),
    /// Nothing for a while, so the light behind the display goes off. Not the same as a black picture:
    /// some of the pictures blink
    Off,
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
    use super::parse_rest;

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
}
