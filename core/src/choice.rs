//! The plugs and Bots a person has chosen to be operated, in order. The first plug is the one the button operates.

use crate::Mac;

pub const PLUGS: usize = 3;
pub const BOTS: usize = 1;
const MAX: usize = PLUGS + BOTS;
const ENTRY: usize = 7;
pub const BYTES: usize = 1 + ENTRY * MAX;
const VERSION: u8 = 1;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Chosen {
    pub mac: Mac,
    pub bot: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Choice([Option<Chosen>; MAX]);

impl Choice {
    pub const NONE: Self = Self([None; MAX]);

    pub fn iter(&self) -> impl Iterator<Item = Chosen> + '_ {
        self.0.iter().flatten().copied()
    }

    pub fn contains(&self, mac: Mac) -> bool {
        self.iter().any(|c| c.mac == mac)
    }

    /// Adds at the end. False if there are enough of that kind already
    pub fn add(&mut self, new: Chosen) -> bool {
        if self.contains(new.mac) {
            return true;
        }
        let most = if new.bot { BOTS } else { PLUGS };
        if self.iter().filter(|c| c.bot == new.bot).count() >= most {
            return false;
        }
        let free = self.0.iter_mut().find(|e| e.is_none());
        free.map(|e| *e = Some(new)).is_some()
    }

    pub fn remove(&mut self, mac: Mac) {
        *self = Self::collect(self.iter().filter(|c| c.mac != mac));
    }

    /// Moves it to the front. False if it is not chosen
    pub fn first(&mut self, mac: Mac) -> bool {
        let Some(it) = self.iter().find(|c| c.mac == mac) else { return false };
        *self = Self::collect(core::iter::once(it).chain(self.iter().filter(|c| c.mac != mac)));
        true
    }

    fn collect(all: impl Iterator<Item = Chosen>) -> Self {
        let mut new = Self::NONE;
        all.for_each(|c| {
            new.add(c);
        });
        new
    }

    /// What to store, and how many bytes of it
    pub fn to_bytes(&self) -> ([u8; BYTES], usize) {
        let mut out = [0; BYTES];
        out[0] = VERSION;
        let mut len = 1;
        for c in self.iter() {
            out[len] = c.bot.into();
            out[len + 1..len + ENTRY].copy_from_slice(&c.mac);
            len += ENTRY;
        }
        (out, len)
    }

    /// None if this is not a choice: then nothing may be operated
    pub fn from_bytes(b: &[u8]) -> Option<Self> {
        let (&VERSION, rest) = b.split_first()? else { return None };
        let mut new = Self::NONE;
        for e in rest.chunks(ENTRY) {
            let (&kind @ 0..=1, mac) = e.split_first()? else { return None };
            if !new.add(Chosen { mac: mac.try_into().ok()?, bot: kind == 1 }) {
                return None;
            }
        }
        Some(new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plug(n: u8) -> Chosen {
        Chosen { mac: [n; 6], bot: false }
    }
    const BOT: Chosen = Chosen { mac: [9; 6], bot: true };

    fn macs(c: &Choice) -> Vec<u8> {
        c.iter().map(|c| c.mac[0]).collect()
    }

    #[test]
    fn keeps_the_order_and_the_limits() {
        let mut c = Choice::NONE;
        assert!(c.add(plug(1)) && c.add(BOT) && c.add(plug(2)) && c.add(plug(3)));
        assert!(!c.add(plug(4)) && !c.add(Chosen { mac: [8; 6], bot: true }));
        assert!(c.add(plug(1))); // again is fine
        assert_eq!(macs(&c), [1, 9, 2, 3]);
        assert!(c.first(plug(2).mac) && !c.first(plug(4).mac));
        assert_eq!(macs(&c), [2, 1, 9, 3]);
        c.remove(plug(1).mac);
        assert_eq!(macs(&c), [2, 9, 3]);
        assert!(c.add(plug(4)));
        assert_eq!(macs(&c), [2, 9, 3, 4]);
    }

    #[test]
    fn stores_and_refuses_what_is_broken() {
        let mut c = Choice::NONE;
        for n in 0..5 {
            let (b, len) = c.to_bytes();
            assert_eq!(Choice::from_bytes(&b[..len]), Some(c));
            for cut in (0..len).filter(|cut| cut % ENTRY != 1) {
                assert_eq!(Choice::from_bytes(&b[..cut]), None);
            }
            c.add(if n == 1 { BOT } else { plug(n) });
        }
        assert_eq!(Choice::from_bytes(&[2]), None); // another version
        assert_eq!(Choice::from_bytes(&[1, 2, 0, 0, 0, 0, 0, 1]), None); // another kind
        assert_eq!(Choice::from_bytes(&[0xFF; 60]), None);
    }
}
