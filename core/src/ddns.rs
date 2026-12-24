//! Reports our home IP to DuckDNS. A server may accept requests only from the IP that this name points to.
//! Same intervals as the Arduino version.

/// Right after boot, others are allocating memory they keep. Adding TLS then fragments it (measured on the Arduino version)
pub const FIRST_S: u32 = 30;
pub const EVERY_S: u32 = 5 * 60;
/// Sooner if AWS refused us with 403 (our IP seems to have changed)
pub const REFUSED_S: u32 = 60;
/// Maximum name length (only the part before .duckdns.org)
pub const DOMAIN_MAX: usize = 63;
pub const TOKEN_MAX: usize = 64;

/// Whether to update now. `last` is the previous attempt (seconds since boot, None if none), `started` the boot time
pub fn due(last: Option<u32>, started: u32, now: u32, refused: bool) -> bool {
    match last {
        None => now.saturating_sub(started) >= FIRST_S,
        Some(at) => now.saturating_sub(at) >= if refused { REFUSED_S } else { EVERY_S },
    }
}

/// Lowercase letters, digits and `-` only (without `.duckdns.org`)
pub fn domain_ok(s: &str) -> bool {
    (1..=DOMAIN_MAX).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// Letters, digits and `-` only
pub fn token_ok(s: &str) -> bool {
    (1..=TOKEN_MAX).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

/// DuckDNS's answer. Success and failure both return 200; the body is OK or KO
pub fn reply_ok(body: &[u8]) -> bool {
    body.starts_with(b"OK")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schedule() {
        assert!(!due(None, 0, 29, false));
        assert!(due(None, 0, 30, false));
        assert!(!due(Some(100), 0, 399, false));
        assert!(due(Some(100), 0, 400, false));
        assert!(!due(Some(100), 0, 159, true));
        assert!(due(Some(100), 0, 160, true));
    }

    #[test]
    fn names() {
        assert!(domain_ok("my-home"));
        assert!(!domain_ok("Home"));
        assert!(!domain_ok("a.duckdns.org"));
        assert!(!domain_ok(""));
        assert!(token_ok("a1b2-c3d4"));
        assert!(!token_ok("a&b"));
        assert!(!token_ok(&"a".repeat(65)));
        assert!(reply_ok(b"OK\n"));
        assert!(!reply_ok(b"KO"));
    }
}
