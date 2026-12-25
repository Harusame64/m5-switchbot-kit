//! An address (IPv4) that people want this device to have. The router's own numbers come from its lease each time, so
//! only the address has to be entered, and one for another network is never used.
use core::net::Ipv4Addr;

/// What the router gave us
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lease {
    pub ip: Ipv4Addr,
    pub router: Ipv4Addr,
    /// Bits of the network part, such as 24
    pub bits: u8,
}

/// How the address in use came about
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    /// None was wanted: the router decides
    Auto,
    /// The router gave us the one we asked for
    Granted,
    /// The router gave us another one, but nobody uses the one we want: taken without the router
    Fixed,
    /// It does not belong to this network. The router's is in use
    Outside,
    /// Another device has it. The router's is in use
    Taken,
    /// It could not be set, or nobody can tell whether it is free. The router's is in use
    Failed,
}

impl How {
    pub fn name(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Granted => "granted",
            Self::Fixed => "fixed",
            Self::Outside => "outside",
            Self::Taken => "taken",
            Self::Failed => "failed",
        }
    }
}

/// An address that a device can have at all
pub fn parse(v: &str) -> Option<Ipv4Addr> {
    v.parse().ok().filter(|a: &Ipv4Addr| {
        !(a.octets()[0] == 0 || a.is_loopback() || a.is_multicast() || a.octets()[0] >= 240 || a.is_link_local())
    })
}

impl Lease {
    /// Whether a device in this network can have the address: not the router's, nor the first or last one of the network
    pub fn fits(&self, wanted: Ipv4Addr) -> bool {
        let (ip, wanted_bits) = (self.ip.to_bits(), wanted.to_bits());
        // With 31 or 32 there is no room for others
        if !(1..=30).contains(&self.bits) {
            return false;
        }
        let hosts = u32::MAX >> self.bits;
        ip & !hosts == wanted_bits & !hosts && wanted != self.router && ![0, hosts].contains(&(wanted_bits & hosts))
    }

    /// `taken` asks the network whether another device has the address: None if it cannot tell. Only asked if that matters
    pub fn decide(&self, wanted: Option<Ipv4Addr>, taken: impl FnOnce(Ipv4Addr) -> Option<bool>) -> How {
        match wanted {
            None => How::Auto,
            Some(w) if w == self.ip => How::Granted,
            Some(w) if !self.fits(w) => How::Outside,
            Some(w) => match taken(w) {
                Some(false) => How::Fixed,
                Some(true) => How::Taken,
                None => How::Failed,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn ip(a: u8, b: u8, c: u8, d: u8) -> Ipv4Addr {
        Ipv4Addr::new(a, b, c, d)
    }
    const HOME: Lease = Lease { ip: ip(192, 168, 1, 23), router: ip(192, 168, 1, 1), bits: 24 };

    #[test]
    fn reading() {
        assert_eq!(parse("192.168.1.50"), Some(ip(192, 168, 1, 50)));
        for bad in ["", "192.168.1", "192.168.1.256", "192.168.1.050", " 192.168.1.5", "192.168.1.5/24", "switchbot", "0.0.0.0", "127.0.0.1", "169.254.1.1", "224.0.0.1", "255.255.255.255"] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    #[test]
    fn only_in_this_network() {
        for ok in [2, 23, 50, 254] {
            assert!(HOME.fits(ip(192, 168, 1, ok)));
        }
        for bad in [ip(192, 168, 1, 0), ip(192, 168, 1, 255), HOME.router, ip(192, 168, 2, 50), ip(10, 0, 0, 5)] {
            assert!(!HOME.fits(bad), "{bad}");
        }
        // Networks of other sizes
        let small = Lease { ip: ip(10, 0, 0, 5), router: ip(10, 0, 0, 1), bits: 29 };
        assert!(small.fits(ip(10, 0, 0, 6)) && !small.fits(ip(10, 0, 0, 7)) && !small.fits(ip(10, 0, 0, 9)));
        let large = Lease { ip: ip(172, 16, 3, 5), router: ip(172, 16, 0, 1), bits: 22 };
        assert!(large.fits(ip(172, 16, 1, 255)) && !large.fits(ip(172, 16, 3, 255)) && !large.fits(ip(172, 16, 4, 1)));
        for bits in [0, 31, 32, 200] {
            assert!(!Lease { bits, ..HOME }.fits(ip(192, 168, 1, 22)));
        }
    }

    #[test]
    fn deciding() {
        let never = |_| -> Option<bool> { panic!("nobody needs to be asked") };
        assert_eq!(HOME.decide(None, never), How::Auto);
        assert_eq!(HOME.decide(Some(HOME.ip), never), How::Granted);
        assert_eq!(HOME.decide(Some(ip(192, 168, 0, 50)), never), How::Outside); // after a change of the router
        assert_eq!(HOME.decide(Some(ip(192, 168, 1, 50)), |_| Some(true)), How::Taken);
        assert_eq!(HOME.decide(Some(ip(192, 168, 1, 50)), |_| Some(false)), How::Fixed);
        assert_eq!(HOME.decide(Some(ip(192, 168, 1, 50)), |_| None), How::Failed);
    }
}
