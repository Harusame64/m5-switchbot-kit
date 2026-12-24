//! Names given to devices. Fixed size.

use crate::Mac;

pub const MAX_BYTES: usize = 30; // 10 kanji
const ENTRY: usize = 6 + 1 + MAX_BYTES;
const COUNT: usize = 16;
pub const BYTES: usize = ENTRY * COUNT;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Name {
    len: u8,
    buf: [u8; MAX_BYTES],
}

impl Name {
    /// Trims surrounding spaces. None if empty, too long, or containing control characters
    pub fn new(s: &str) -> Option<Self> {
        let s = s.trim();
        if s.is_empty() || s.len() > MAX_BYTES || s.chars().any(char::is_control) {
            return None;
        }
        let mut buf = [0; MAX_BYTES];
        buf[..s.len()].copy_from_slice(s.as_bytes());
        Some(Self { len: s.len() as u8, buf })
    }

    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.buf[..usize::from(self.len)]).unwrap_or("")
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Names([Option<(Mac, Name)>; COUNT]);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    BadName,
    Full,
}

impl Names {
    pub fn get(&self, mac: Mac) -> Option<Name> {
        self.0.iter().flatten().find(|e| e.0 == mac).map(|e| e.1)
    }

    /// An empty name removes the entry
    pub fn set(&mut self, mac: Mac, name: &str) -> Result<(), Refused> {
        let found = self.0.iter().position(|e| e.is_some_and(|e| e.0 == mac));
        if name.trim().is_empty() {
            if let Some(i) = found {
                self.0[i] = None;
            }
            return Ok(());
        }
        let name = Name::new(name).ok_or(Refused::BadName)?;
        let i = found.or_else(|| self.0.iter().position(Option::is_none)).ok_or(Refused::Full)?;
        self.0[i] = Some((mac, name));
        Ok(())
    }

    pub fn to_bytes(&self) -> [u8; BYTES] {
        let mut out = [0; BYTES];
        for (b, e) in out.chunks_mut(ENTRY).zip(self.0.iter().flatten()) {
            b[..6].copy_from_slice(&e.0);
            b[6] = e.1.len;
            b[7..].copy_from_slice(&e.1.buf);
        }
        out
    }

    /// Skips broken entries
    pub fn from_bytes(b: &[u8]) -> Self {
        let mut names = Self::default();
        for e in b.chunks(ENTRY).filter(|e| e.len() == ENTRY) {
            let mut mac = [0; 6];
            mac.copy_from_slice(&e[..6]);
            if let Some(Ok(s)) = e[7..].get(..usize::from(e[6])).map(core::str::from_utf8) {
                let _ = names.set(mac, s);
            }
        }
        names
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn set_get_delete() {
        let mut n = Names::default();
        n.set([1; 6], " 間接照明 ").unwrap();
        n.set([1; 6], "居間").unwrap();
        assert_eq!(n.get([1; 6]).unwrap().as_str(), "居間");
        n.set([1; 6], " ").unwrap();
        assert_eq!(n, Names::default());
    }

    #[test]
    fn limits() {
        let mut n = Names::default();
        assert!(n.set([1; 6], "あいうえおかきくけこ").is_ok());
        assert_eq!(n.set([1; 6], "あいうえおかきくけこさ"), Err(Refused::BadName));
        assert_eq!(n.set([1; 6], "a\nb"), Err(Refused::BadName));
        for i in 2..=16 {
            n.set([i; 6], "x").unwrap();
        }
        assert_eq!(n.set([99; 6], "x"), Err(Refused::Full));
        assert!(n.set([3; 6], "y").is_ok());
        assert_eq!(Names::from_bytes(&n.to_bytes()), n);
    }

    #[test]
    fn broken_bytes_are_skipped() {
        let mut n = Names::default();
        n.set([1; 6], "a").unwrap();
        n.set([2; 6], "b").unwrap();
        let mut b = n.to_bytes();
        b[6] = 200; // broken length
        let r = Names::from_bytes(&b);
        assert_eq!((r.get([1; 6]), r.get([2; 6]).unwrap().as_str()), (None, "b"));
        assert_eq!(Names::from_bytes(&[0xFF; BYTES]), Names::default());
        assert_eq!(Names::from_bytes(&[]), Names::default());
    }
}
