//! The devices found. Fixed size. In a block of flats the neighbours' would fill it, so when it is full a device that
//! matters more takes the place of one that matters less. What is in use is never dropped.

use crate::adv::{self, Bot, Climate, Contact, Door, Kind, Model, Plug};
use crate::Mac;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Device {
    pub mac: Mac,
    /// BLE address type (needed to connect)
    pub random_addr: bool,
    pub model: Model,
    pub battery: Option<u8>,
    pub climate: Option<Climate>,
    pub plug: Option<Plug>,
    pub contact: Option<Contact>,
    /// When we saw the door of `contact` open or close
    pub door_turned_s: Option<u32>,
    pub bot: Option<Bot>,
    pub rssi: i8,
    /// Seconds since boot
    pub seen_s: u32,
    /// When a temperature or ON/OFF value itself arrived. An advertisement with only the model does not advance it.
    /// Use this for decisions (taking an old OFF for a new one means forgetting to turn the plug off)
    pub value_s: u32,
}

/// One received advertisement
#[derive(Debug, Clone, Copy, Default)]
pub struct Advert<'a> {
    pub mac: Mac,
    pub random_addr: bool,
    pub rssi: i8,
    pub service: Option<&'a [u8]>,
    pub manufacturer: Option<&'a [u8]>,
}

/// How much a device matters when the table is full
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Rank {
    Other,
    Named,
    /// Never dropped
    InUse,
}

/// A device not heard for this long makes room for any other (seconds)
const SILENT_S: u32 = 120;
/// Otherwise one of two unimportant devices stays unless the new one is this much stronger, or they would take turns
const STRONGER: i16 = 10;

pub struct Table<const N: usize> {
    slots: [Option<Device>; N],
    /// Number of advertisements refused because the table was full
    pub refused: u32,
}

impl<const N: usize> Default for Table<N> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const N: usize> Table<N> {
    pub const fn new() -> Self {
        Self { slots: [None; N], refused: 0 }
    }

    pub fn get(&self, mac: Mac) -> Option<&Device> {
        self.iter().find(|d| d.mac == mac)
    }

    pub fn iter(&self) -> impl Iterator<Item = &Device> {
        self.slots.iter().flatten()
    }

    /// Takes in one advertisement. Service data and manufacturer data may arrive separately.
    /// Only service data tells the model, so a device is not remembered until that has been seen.
    /// `rank` is asked only when the table is full
    pub fn observe(&mut self, ad: &Advert, now_s: u32, rank: impl Fn(Mac) -> Rank) {
        let service = ad.service.and_then(adv::parse_service);
        let Some(dev) = self.slot(ad, service.map(|s| s.model), now_s, rank) else { return };
        let mut seen = service.is_some();
        let mut value = false;
        if let Some(s) = service {
            dev.model = s.model;
            dev.battery = s.battery.or(dev.battery);
            dev.climate = s.climate.or(dev.climate);
            if let (Some(old), Some(new)) = (dev.contact, s.contact) {
                if (old.door == Door::Closed) != (new.door == Door::Closed) {
                    dev.door_turned_s = Some(now_s);
                }
            }
            dev.contact = s.contact.or(dev.contact);
            dev.bot = s.bot.or(dev.bot);
            value = s.climate.is_some() || s.contact.is_some() || s.bot.is_some();
        }
        if let Some(m) = ad.manufacturer {
            match dev.model.kind() {
                Kind::Meter => {
                    if let Some(c) = adv::parse_meter(m) {
                        dev.climate = Some(c);
                        (seen, value) = (true, true);
                    }
                }
                Kind::Bot | Kind::Contact => {}
                Kind::PlugMini => {
                    if let Some(p) = adv::parse_plug(m) {
                        dev.plug = Some(p);
                        (seen, value) = (true, true);
                    }
                }
            }
        }
        if seen {
            dev.rssi = ad.rssi;
            dev.random_addr = ad.random_addr;
            dev.seen_s = now_s;
            if value {
                dev.value_s = now_s;
            }
        }
    }

    /// The place to give to a new device when all are taken
    fn make_room(&self, ad: &Advert, now_s: u32, rank: impl Fn(Mac) -> Rank) -> Option<usize> {
        let new = rank(ad.mac);
        let silent = |d: &Device| now_s.saturating_sub(d.seen_s);
        let (i, old, d) = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(i, d)| d.as_ref().map(|d| (i, rank(d.mac), d)))
            .filter(|&(_, old, _)| old < Rank::InUse)
            // The least important first; among those one not heard for long, then the weakest
            .min_by_key(|&(_, old, d)| (old, silent(d) < SILENT_S, d.rssi))?;
        let better = old < new
            || old == new && silent(d) >= SILENT_S
            || old == new && old == Rank::Other && i16::from(ad.rssi) >= i16::from(d.rssi) + STRONGER;
        better.then_some(i)
    }

    fn slot(&mut self, ad: &Advert, model: Option<Model>, now_s: u32, rank: impl Fn(Mac) -> Rank) -> Option<&mut Device> {
        let mac = ad.mac;
        let i = match self.slots.iter().position(|s| s.is_some_and(|d| d.mac == mac)) {
            Some(i) => i,
            None => {
                let model = model?;
                let free = self.slots.iter().position(Option::is_none);
                let Some(i) = free.or_else(|| self.make_room(ad, now_s, rank)) else {
                    self.refused = self.refused.saturating_add(1);
                    return None;
                };
                self.slots[i] = Some(Device {
                    mac,
                    random_addr: false,
                    model,
                    battery: None,
                    climate: None,
                    plug: None,
                    contact: None,
                    door_turned_s: None,
                    bot: None,
                    rssi: 0,
                    seen_s: 0,
                    value_s: 0,
                });
                i
            }
        };
        self.slots[i].as_mut()
    }
}

impl Device {
    /// Seconds since the sensor last saw something move. Not `moving`: that stays set for over a minute after it
    pub fn moved_ago(&self, now_s: u32) -> Option<u32> {
        let c = self.contact?;
        Some(c.motion_s.saturating_add(now_s.saturating_sub(self.value_s)))
    }

    /// Seconds since the door opened or closed. The first advertisement after that may still count from the time before,
    /// so what we saw ourselves goes first
    pub fn door_ago(&self, now_s: u32) -> Option<u32> {
        let told = self.contact?.door_s.saturating_add(now_s.saturating_sub(self.value_s));
        Some(self.door_turned_s.map_or(told, |t| told.min(now_s.saturating_sub(t))))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const METER: &[u8] = &[0x69, 0x00, 0x3D];
    const METER_M: &[u8] = &[0, 0, 0, 0, 0, 0, 0x2F, 0x03, 0x02, 0x96, 0x2E];

    fn ad<'a>(mac: Mac, rssi: i8, service: Option<&'a [u8]>, manufacturer: Option<&'a [u8]>) -> Advert<'a> {
        Advert { mac, rssi, service, manufacturer, ..Default::default() }
    }

    #[test]
    fn service_and_manufacturer_arrive_separately() {
        let mut t = Table::<2>::new();
        t.observe(&ad([1; 6], -50, None, Some(METER_M)), 1, |_| Rank::Other); // model not known yet
        assert_eq!(t.iter().count(), 0);
        t.observe(&ad([1; 6], -50, Some(METER), None), 2, |_| Rank::Other);
        t.observe(&ad([1; 6], -60, None, Some(METER_M)), 3, |_| Rank::Other);
        let d = t.iter().next().unwrap();
        assert_eq!((d.battery, d.climate.unwrap().deci_c), (Some(61), 222));
        assert_eq!((d.rssi, d.seen_s), (-60, 3));
    }

    #[test]
    fn motion_keeps_getting_older() {
        let mut t = Table::<2>::new();
        t.observe(&ad([1; 6], -50, Some(&[0x64, 0x00, 40, 0, 0, 7, 0, 9, 0]), None), 10, |_| Rank::Other);
        t.observe(&ad([1; 6], -50, None, Some(&[0; 12])), 14, |_| Rank::Other); // no seconds in this one
        assert_eq!(t.get([1; 6]).unwrap().moved_ago(15), Some(12));
        t.observe(&ad([1; 6], -50, Some(&[0x64, 0x40, 40, 0, 0, 2, 0, 9, 0]), None), 20, |_| Rank::Other);
        assert_eq!(t.get([1; 6]).unwrap().moved_ago(21), Some(3));
    }

    /// Seen on a real one: right after closing it still tells how long ago it was opened
    #[test]
    fn a_door_that_just_closed() {
        let mut t = Table::<2>::new();
        let mut at = |now, door: u8, secs: u8| {
            t.observe(&ad([1; 6], -50, Some(&[0x64, 0, 40, door << 1, 0, 0, 0, secs, 0]), None), now, |_| Rank::Other);
            t.get([1; 6]).unwrap().door_ago(now + 1).unwrap()
        };
        assert_eq!(at(500, 1, 200), 201);
        assert_eq!(at(510, 2, 210), 211, "still open");
        assert_eq!(at(520, 0, 220), 1);
        assert_eq!(at(524, 0, 224), 5);
        assert_eq!(at(530, 0, 9), 10);
    }

    /// An advertisement with only the model must not make an old ON/OFF look new
    #[test]
    fn kind_only_advert_does_not_refresh_the_value() {
        let mut t = Table::<2>::new();
        t.observe(&ad([1; 6], -50, Some(METER), Some(METER_M)), 2, |_| Rank::Other);
        t.observe(&ad([1; 6], -50, Some(METER), None), 99, |_| Rank::Other);
        let d = t.get([1; 6]).unwrap();
        assert_eq!((d.seen_s, d.value_s), (99, 2));
    }

    #[test]
    fn broken_advert_does_not_refresh() {
        let mut t = Table::<2>::new();
        t.observe(&ad([1; 6], -50, Some(METER), Some(METER_M)), 2, |_| Rank::Other);
        t.observe(&ad([1; 6], -50, None, Some(&[0xFF; 11])), 99, |_| Rank::Other);
        let d = t.iter().next().unwrap();
        assert_eq!((d.seen_s, d.climate.unwrap().deci_c), (2, 222));
    }

    #[test]
    fn what_matters_gets_a_place() {
        // 1 = in use, 2 = named, the rest are the neighbours'
        let rank = |m: Mac| match m[0] {
            1 => Rank::InUse,
            2 => Rank::Named,
            _ => Rank::Other,
        };
        let has = |t: &Table<2>, n: u8| t.get([n; 6]).is_some();
        let mut t = Table::<2>::new();
        t.observe(&ad([7; 6], -60, Some(METER), None), 0, rank);
        t.observe(&ad([8; 6], -90, Some(METER), None), 0, rank);
        t.observe(&ad([9; 6], -85, Some(METER), None), 1, rank); // a little stronger is not enough
        assert!(has(&t, 7) && has(&t, 8));
        t.observe(&ad([9; 6], -70, Some(METER), None), 1, rank);
        assert!(has(&t, 7) && has(&t, 9)); // the weakest went
        t.observe(&ad([2; 6], -99, Some(METER), None), 2, rank);
        t.observe(&ad([1; 6], -99, Some(METER), None), 3, rank);
        assert!(has(&t, 1) && has(&t, 2));
        t.observe(&ad([7; 6], -20, Some(METER), None), 9999, rank); // never at the cost of a named one
        assert!(has(&t, 1) && has(&t, 2));
        t.observe(&ad([1; 6], -99, None, Some(METER_M)), 9999, rank);
        assert_eq!(t.get([1; 6]).unwrap().seen_s, 9999);
    }

    #[test]
    fn a_silent_one_makes_room() {
        let mut t = Table::<2>::new();
        t.observe(&ad([1; 6], -40, Some(METER), None), 0, |_| Rank::Other);
        t.observe(&ad([2; 6], -80, Some(METER), None), 100, |_| Rank::Other);
        t.observe(&ad([3; 6], -85, Some(METER), None), 119, |_| Rank::Other);
        assert!(t.get([3; 6]).is_none());
        t.observe(&ad([3; 6], -85, Some(METER), None), 120, |_| Rank::Other);
        assert!(t.get([1; 6]).is_none() && t.get([2; 6]).is_some() && t.get([3; 6]).is_some());
    }

    #[test]
    fn full_table_refuses_but_keeps_known() {
        let mut t = Table::<2>::new();
        for i in 1..=3 {
            t.observe(&ad([i; 6], -50, Some(METER), None), i.into(), |_| Rank::Other);
        }
        assert_eq!((t.iter().count(), t.refused), (2, 1));
        t.observe(&ad([1; 6], -40, Some(METER), None), 50, |_| Rank::Other);
        assert_eq!(t.iter().next().unwrap().seen_s, 50);
    }
}
