//! Where the time comes from, as chosen on the page. Whoever names a server of their own, or none, does not want any other to be
//! asked: there is no way back to ours but choosing it.
use crate::asking::State;

/// Longest name of a server
pub const NAME_MAX: usize = 63;
/// The setting that means [`Source::Nobody`]
const OFF: &str = "off";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Source<'a> {
    /// The servers that come with this program
    Ours,
    /// Name or address of one that people chose
    Theirs(&'a str),
    /// Nobody is asked: the clock is set on the page
    Nobody,
}

impl<'a> Source<'a> {
    /// The stored setting. Empty is [`Source::Ours`]. None if it is none of these
    pub fn parse(s: &'a str) -> Option<Self> {
        match s {
            "" => Some(Self::Ours),
            OFF => Some(Self::Nobody),
            _ => server_ok(s).then_some(Self::Theirs(s)),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Ours => "auto",
            Self::Theirs(_) => "own",
            Self::Nobody => "off",
        }
    }

    /// Whether the page may set the clock: not while a server says what time it is, or is about to
    pub fn settable(self, state: State) -> bool {
        self == Self::Nobody || matches!(state, State::Unknown | State::Unconfirmed)
    }
}

/// A name or an IPv4 address, without a port or anything else. Computers at home may have a `_` in theirs
fn server_ok(s: &str) -> bool {
    if s.len() > NAME_MAX {
        return false;
    }
    let label = |l: &str| {
        !l.is_empty() && !l.starts_with('-') && !l.ends_with('-') && l.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    };
    // lwIP would understand "1.2" and "127.0x1" as addresses, too
    let number = |l: &str| l.starts_with("0x") || l.starts_with("0X") || l.bytes().all(|b| b.is_ascii_digit());
    if s.rsplit('.').next().is_some_and(number) {
        return crate::address::parse(s).is_some();
    }
    s.split('.').all(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_can_be_chosen() {
        assert_eq!(Source::parse(""), Some(Source::Ours));
        assert_eq!(Source::parse("off"), Some(Source::Nobody));
        for ok in ["192.168.1.1", "10.0.0.5", "ntp.nict.jp", "nas.local", "Router", "3nas", "MY_PC.local", "ntp1.example.com", "a-b.c", &"a".repeat(63)] {
            assert_eq!(Source::parse(ok), Some(Source::Theirs(ok)), "{ok}");
        }
        for bad in [
            " ", "a b", "http://a.jp", "a.jp:123", "a.jp/", "192.168.1", "192.168.1.256", "1", "127.0x1", "0x7f000001", "::1", "[::1]", "fe80::1", "a..b", ".a", "a.",
            "-a", "a-", "a.-b", "居間", "0.0.0.0", "127.0.0.1", "224.0.1.1", "255.255.255.255", "ntp.1", &"a".repeat(64),
        ] {
            assert_eq!(Source::parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn when_the_page_may_set_the_clock() {
        for state in [State::Unknown, State::Kept, State::Confirmed, State::Unconfirmed] {
            assert!(Source::Nobody.settable(state));
            let trouble = matches!(state, State::Unknown | State::Unconfirmed);
            assert_eq!((Source::Ours.settable(state), Source::Theirs("a").settable(state)), (trouble, trouble));
        }
    }
}
