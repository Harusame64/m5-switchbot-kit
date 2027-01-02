//! Hardware-independent parts. `no_std`, no allocation, no `unsafe`. Testable on a PC.
//! All times are seconds since boot.
#![cfg_attr(not(test), no_std)]

pub mod address;
pub mod adv;
pub mod art;
pub mod asking;
pub mod change;
pub mod choice;
pub mod ddns;
pub mod dns;
pub mod history;
pub mod i2c;
pub mod led;
pub mod limit;
pub mod names;
pub mod nearest;
pub mod press;
pub mod order;
pub mod pulse;
pub mod pulses;
pub mod restart;
pub mod rule;
pub mod screen;
pub mod shake;
pub mod sntp;
pub mod table;
pub mod text;
pub mod time_source;
pub mod zone;

pub type Mac = [u8; 6];

/// 12 hex digits without separators (e.g. 001122334455)
pub fn parse_mac(s: &str) -> Option<Mac> {
    let s = s.as_bytes();
    if s.len() != 12 {
        return None;
    }
    let hex = |b: u8| (b as char).to_digit(16).map(|d| d as u8);
    let mut mac = [0; 6];
    for (i, out) in mac.iter_mut().enumerate() {
        *out = hex(s[i * 2])? << 4 | hex(s[i * 2 + 1])?;
    }
    Some(mac)
}

#[cfg(test)]
mod tests {
    #[test]
    fn mac() {
        assert_eq!(super::parse_mac("00112233aAfF"), Some([0, 0x11, 0x22, 0x33, 0xAA, 0xFF]));
        for bad in ["", "00112233aaf", "00112233aaffa", "00112233aafg", "00:11:22:33:", "００11223344"] {
            assert_eq!(super::parse_mac(bad), None, "{bad}");
        }
    }
}
