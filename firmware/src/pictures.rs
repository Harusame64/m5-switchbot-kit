//! Pictures of the user, for the display. The page (or tools/send-pictures.py) makes them fit and sends them one by one.
//! They are in a part of the flash of their own, and are read from there band by band while drawing: they take no memory
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use esp_idf_svc::http::server::{EspHttpConnection, Request};
use esp_idf_svc::io::Write as _;
use esp_idf_svc::partition::EspPartition;
use esp_idf_svc::sys::EspError;
use log::warn;
use sbl_core::order;

use crate::web::read_allowed;
use crate::{sys, Store};

/// Two bytes for each of 128x128 dots
const BYTES: usize = 128 * 128 * 2;
/// The flash is erased in blocks of this size
const BLOCK: usize = 4096;
/// Where one begins after the other. The dots, and then `MARK` if they are all there
const EACH: usize = 0x1_0000;
const MARK: [u8; 4] = *b"PIC1";
/// For while the plug is ON, and as many for OFF (these come first)
const MANY: usize = 32;

const BAD: &str = "画像の形が正しくありません";
pub const NO_PLACE: &str = "この本体には画像を保存できません";
const FAILED: &str = "保存できませんでした";
const CHANGED: &str = "画像の一覧が変わっていました。確認して、もう一度操作してください";
const FULL: &str = "もう画像が入りません。先にどれかを消してください";

/// Set once, when starting. Not there on a device without the partition
static PLACE: OnceLock<Mutex<EspPartition>> = OnceLock::new();
/// Which places the pictures for OFF and for ON are in, in the order in which they are shown
static LISTS: Mutex<[Vec<u8>; 2]> = Mutex::new([Vec::new(), Vec::new()]);
/// Each goes up with a change of its list, so that it is drawn and fetched anew. From a random number on: a page that is still
/// open after a restart must not take a new list for the one it knows
static CHANGES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
/// The `id` that came with the last new picture: the page sends it again if the answer was lost
static LAST: AtomicU32 = AtomicU32::new(0);
/// Of which list the last one shown was
static SHOWN: AtomicU8 = AtomicU8::new(0);
const KEYS: [&str; 2] = ["pics-off", "pics-on"];
/// Before the places in what is stored, because an empty value might be taken for none
const FORM: u8 = 1;

fn with<T>(f: impl FnOnce(&mut EspPartition) -> Result<T, EspError>) -> Result<T, &'static str> {
    let mut place = PLACE.get().ok_or(NO_PLACE)?.lock().unwrap_or_else(PoisonError::into_inner);
    f(&mut place).map_err(|e| {
        warn!("pictures: {e}");
        FAILED
    })
}

fn list(on: bool) -> Vec<u8> {
    LISTS.lock().unwrap_or_else(PoisonError::into_inner)[usize::from(on)].clone()
}

fn show_list(on: bool, list: Vec<u8>) {
    LISTS.lock().unwrap_or_else(PoisonError::into_inner)[usize::from(on)] = list;
    CHANGES[usize::from(on)].fetch_add(1, Relaxed);
}

fn start_of(on: bool, place: u8) -> usize {
    (usize::from(on) * MANY + usize::from(place)) * EACH
}

fn is_there(on: bool, place: u8) -> bool {
    let mut mark = [0; MARK.len()];
    with(|p| p.read(start_of(on, place) + BYTES, &mut mark)).is_ok() && mark == MARK
}

pub fn load(store: &Store) {
    let Some(place) = sys::picture_partition().filter(|p| p.size() >= 2 * MANY * EACH) else { return };
    let _ = PLACE.set(Mutex::new(place));
    for on in [false, true] {
        CHANGES[usize::from(on)].store(sys::random() >> 2, Relaxed);
        let there: Vec<u8> = (0..MANY as u8).filter(|p| is_there(on, *p)).collect();
        let mut buf = [0; 1 + MANY];
        if let Some([FORM, places @ ..]) = store.blob(KEYS[usize::from(on)], &mut buf) {
            let list: Vec<u8> = places.iter().copied().filter(|p| there.contains(p)).collect();
            // The power went off between storing a list and this
            forget(on, there.into_iter().filter(|p| !list.contains(p)));
            show_list(on, list);
        } else if !there.is_empty() {
            // Stored by an older version, or the settings were erased
            show_list(on, there.clone());
            let _ = change(store, on, there);
        }
    }
}

/// Without its mark it is no picture, also after the settings were erased. If this fails, the next start tries again
fn forget(on: bool, places: impl Iterator<Item = u8>) {
    for p in places {
        let _ = with(|part| part.erase(start_of(on, p) + BYTES, BLOCK));
    }
}

/// Stores a new list and shows it. Only then the pictures that are no longer in it may go
fn change(store: &Store, on: bool, new: Vec<u8>) -> Result<(), &'static str> {
    let stored: Vec<u8> = std::iter::once(FORM).chain(new.iter().copied()).collect();
    store.save_blob(KEYS[usize::from(on)], &stored).map_err(|e| {
        warn!("pictures: cannot store the order: {e}");
        FAILED
    })?;
    let gone: Vec<u8> = list(on).into_iter().filter(|p| !new.contains(p)).collect();
    show_list(on, new);
    forget(on, gone.into_iter());
    Ok(())
}

/// Whether this device has a place for them
pub fn can() -> bool {
    PLACE.get().is_some()
}

/// The number of the picture to show, another number for each change of what is to be seen, and whether it was made for ON but
/// the plug is OFF
pub fn at(on: bool, turn: u32) -> (Option<u8>, u32, bool) {
    let lists = LISTS.lock().unwrap_or_else(PoisonError::into_inner);
    // If there are none for this, those of the other
    let from = on != lists[usize::from(on)].is_empty();
    let list = &lists[usize::from(from)];
    let changes = CHANGES.iter().fold(0u32, |sum, c| sum.wrapping_add(c.load(Relaxed))) << 8;
    if list.is_empty() {
        return (None, changes, false);
    }
    SHOWN.store(from.into(), Relaxed);
    let which = usize::from(from) * MANY + usize::from(list[turn as usize % list.len()]);
    (Some(which as u8), changes | which as u32, from && !on)
}

/// For drawing: part of the dots of the picture with this number
pub fn read(which: u8, from: usize, to: &mut [u8]) -> bool {
    from + to.len() <= BYTES && with(|p| p.read(usize::from(which) * EACH + from, to)).is_ok()
}

pub fn status(out: &mut String) -> std::fmt::Result {
    if !can() {
        return Ok(());
    }
    let ([off, on], [a, b]) = ([false, true].map(|on| list(on).len()), [0, 1].map(|i| CHANGES[i].load(Relaxed)));
    let now = ["off", "on"][usize::from(SHOWN.load(Relaxed)) & 1];
    write!(out, r#","pics":{{"off":{off},"on":{on},"most":{MANY},"rev":[{a},{b}],"now":"{now}"}}"#)
}

/// `on:2,0`: from now on only these, in this order, named by where they are now. Nothing after the colon: none.
/// `on@7:2,0`: only if the list is still the one with `rev` 7
pub fn arrange(store: &Store, text: &str) -> Result<(), &'static str> {
    if !can() {
        return Err(NO_PLACE);
    }
    let (of, order) = text.split_once(':').ok_or(BAD)?;
    let (of, rev) = of.split_once('@').map_or((of, None), |(of, rev)| (of, Some(rev)));
    let on = match of {
        "on" => true,
        "off" => false,
        _ => return Err(BAD),
    };
    if rev.is_some_and(|r| r.parse() != Ok(CHANGES[usize::from(on)].load(Relaxed))) {
        return Err(CHANGED);
    }
    let mut new = Vec::new();
    order::arranged(order, &list(on), |p| new.push(p)).ok_or(CHANGED)?;
    change(store, on, new)
}

/// What is meant by `?on=1&i=0&id=5&fix=0`: ON or OFF, which one, the id, and whether the colors were adjusted
fn asked(req: &Request<&mut EspHttpConnection>) -> Option<(bool, Option<usize>, u32, bool)> {
    let query = req.uri().split_once('?')?.1;
    let of = |key: &str| query.split('&').find_map(|p| p.strip_prefix(key));
    let on = match of("on=")? {
        "0" => false,
        "1" => true,
        _ => return None,
    };
    let i = match of("i=") {
        Some(i) => Some(i.parse().ok().filter(|i| *i < MANY)?),
        None => None,
    };
    Some((on, i, of("id=").map_or(Some(0), |id| id.parse().ok())?, of("fix=") != Some("0")))
}

/// One at a time: the web server has one task for all requests. `?on=1`, and the dots as the body: one more at the end. With `&i=0` in place of that one, or at the end if `i` is the number of
/// those that are there. With `&fix=0` its colors were not adjusted for this display
pub fn take(store: &Store, req: &mut Request<&mut EspHttpConnection>) -> Result<(), &'static str> {
    let (on, i, id, fixed) = asked(req).ok_or(BAD)?;
    if req.header("Content-Length").and_then(|n| n.parse().ok()) != Some(BYTES) {
        return Err(BAD);
    }
    if !can() {
        return Err(NO_PLACE);
    }
    if id != 0 && id == LAST.load(Relaxed) {
        return Ok(());
    }
    let mut new = list(on);
    let i = i.unwrap_or(new.len());
    if i > new.len() {
        return Err(CHANGED);
    }
    let old = new.get(i).copied();
    // Beside the old one, which stays until all of the new one is there. If all places are taken, over it: then it leaves the
    // list first, because half of a picture must not be seen
    let place = match order::free(&new, MANY as u8) {
        Some(place) => place,
        None => {
            let place = old.ok_or(FULL)?;
            change(store, on, new.iter().copied().filter(|p| *p != place).collect())?;
            place
        }
    };
    let start = start_of(on, place);
    with(|p| p.erase(start + BYTES, BLOCK))?;
    let mut block = vec![0; BLOCK];
    for at in (start..start + BYTES).step_by(BLOCK) {
        let mut len = 0;
        while len < BLOCK {
            match req.read(&mut block[len..]) {
                Ok(n) if n > 0 => len += n,
                _ => return Err("途中で切れました"),
            }
        }
        with(|p| {
            p.erase(at, BLOCK)?;
            p.write(at, &block)
        })?;
    }
    let [a, b, c, d] = MARK;
    with(|p| p.write(start + BYTES, &[a, b, c, d, fixed.into(), 0xFF, 0xFF, 0xFF]))?;
    match new.get_mut(i) {
        Some(old) => *old = place,
        None => new.push(place),
    }
    change(store, on, new)?;
    LAST.store(id, Relaxed);
    Ok(())
}

/// One of them for the page, half as wide and high: 64x64 dots
pub fn give(req: Request<&mut EspHttpConnection>) -> anyhow::Result<()> {
    let Some(req) = read_allowed(req)? else { return Ok(()) };
    let found = asked(&req).and_then(|(on, i, ..)| Some(start_of(on, *list(on).get(i?)?)));
    let small = found.map(|start| {
        let (mut two, mut small, mut fixed) = ([0; 512], Vec::with_capacity(BYTES / 4), [0; 1]);
        with(|p| p.read(start + BYTES + MARK.len(), &mut fixed))?;
        for y in 0..64 {
            with(|p| p.read(start + y * two.len(), &mut two))?;
            for x in 0..64 {
                // The mean of four, or the pattern that hides the steps of the colors would show
                let four = [0, 2, 256, 258].map(|k| u32::from(u16::from_be_bytes([two[x * 4 + k], two[x * 4 + k + 1]])));
                let mean = |low: u32, all: u32| ((four.iter().map(|c| c >> low & all).sum::<u32>() + 2) / 4) << low;
                small.extend_from_slice(&((mean(11, 31) | mean(5, 63) | mean(0, 31)) as u16).to_be_bytes());
            }
        }
        Ok::<_, &str>((small, fixed != [0]))
    });
    sys::note_stack(sys::HTTP);
    let Some(Ok((small, fixed))) = small else {
        req.into_status_response(404)?;
        return Ok(());
    };
    let head = [("Content-Type", "application/octet-stream"), ("Cache-Control", "no-store"), ("X-Fix", if fixed { "1" } else { "0" })];
    req.into_response(200, None, &head)?.write_all(&small)?;
    Ok(())
}
