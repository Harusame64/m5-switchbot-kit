//! Asking for the time (RFC 4330), one packet each way. ESP-IDF has this too, but it repeats questions by itself, treats "do
//! not ask me" like silence, and takes an answer from anybody.

pub const LEN: usize = 48;
pub const PORT: u16 = 123;

/// From 1900 (NTP) to 1970
const TO_1970: i64 = 2_208_988_800;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reply {
    /// Seconds since 1970 (UTC)
    Time(i64),
    /// "Kiss of death": the server does not want to be asked, or not so often
    Refused,
    /// Not an answer to our question, or from a server that does not know the time itself
    Useless,
}

/// `mark`: any number. The answer repeats it. Servers do not need our time, so they do not get it
pub fn question(mark: u64) -> [u8; LEN] {
    let mut q = [0; LEN];
    q[0] = 4 << 3 | 3; // version 4, from a client
    q[40..].copy_from_slice(&mark.to_be_bytes());
    q
}

pub fn reply(r: &[u8], mark: u64) -> Reply {
    if r.len() < LEN || r[0] & 7 != 4 || r[24..32] != mark.to_be_bytes() {
        return Reply::Useless;
    }
    let (unsure, stratum) = (r[0] >> 6 == 3, r[1]);
    if stratum == 0 {
        return Reply::Refused;
    }
    let secs = u32::from_be_bytes([r[40], r[41], r[42], r[43]]);
    if unsure || stratum > 15 || secs == 0 {
        return Reply::Useless;
    }
    // The count starts anew in 2036. The upper half is before that, from 1968
    let era = if secs >> 31 == 1 { 0 } else { 1 << 32 };
    Reply::Time(i64::from(secs) + era - TO_1970)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MARK: u64 = 0x0123_4567_89ab_cdef;

    fn answer(first: u8, stratum: u8, secs: u32) -> [u8; LEN] {
        let mut r = [0; LEN];
        (r[0], r[1]) = (first, stratum);
        r[24..32].copy_from_slice(&question(MARK)[40..]);
        r[40..44].copy_from_slice(&secs.to_be_bytes());
        r
    }

    #[test]
    fn answers() {
        let secs = (1_798_156_800 + TO_1970) as u32;
        assert_eq!(reply(&answer(0x24, 1, secs), MARK), Reply::Time(1_798_156_800));
        assert_eq!(reply(&answer(0x24, 1, 0), MARK), Reply::Useless);
        // 2036-02-07 06:28:16 is 0, and a second later
        assert_eq!(reply(&answer(0x24, 1, 1), MARK), Reply::Time(2_085_978_497));
        assert_eq!(reply(&answer(0x24, 1, u32::MAX), MARK), Reply::Time(2_085_978_495));
    }

    #[test]
    fn what_is_no_answer() {
        let good = answer(0x24, 2, 4_000_000_000);
        assert!(matches!(reply(&good, MARK), Reply::Time(_)));
        assert_eq!(reply(&good, MARK + 1), Reply::Useless, "to another question");
        assert_eq!(reply(&good[..47], MARK), Reply::Useless);
        assert_eq!(reply(&[], MARK), Reply::Useless);
        assert_eq!(reply(&question(MARK), MARK), Reply::Useless, "our own question");
        assert_eq!(reply(&answer(0xe4, 2, 4_000_000_000), MARK), Reply::Useless, "its clock is not set");
        assert_eq!(reply(&answer(0x24, 16, 4_000_000_000), MARK), Reply::Useless);
        assert_eq!(reply(&answer(0xe4, 0, 0), MARK), Reply::Refused);
    }
}
