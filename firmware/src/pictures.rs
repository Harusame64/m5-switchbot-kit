//! Pictures of the user, for the display. The page (or tools/send-pictures.py) makes them fit and sends them one by one.
//! They are in a part of the flash of their own, and are read from there band by band while drawing: they take no memory
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use esp_idf_svc::http::server::{EspHttpConnection, Request};
use esp_idf_svc::partition::EspPartition;
use esp_idf_svc::sys::EspError;
use log::warn;

use crate::sys;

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

/// Set once, when starting. Not there on a device without the partition
static PLACE: OnceLock<Mutex<EspPartition>> = OnceLock::new();
/// How many there are for OFF and for ON
static COUNTS: [AtomicU8; 2] = [const { AtomicU8::new(0) }; 2];
/// Goes up with each change, so that it is drawn anew
static CHANGES: AtomicU32 = AtomicU32::new(0);

fn with<T>(f: impl FnOnce(&mut EspPartition) -> Result<T, EspError>) -> Result<T, &'static str> {
    let mut place = PLACE.get().ok_or(NO_PLACE)?.lock().unwrap_or_else(PoisonError::into_inner);
    f(&mut place).map_err(|e| {
        warn!("pictures: {e}");
        FAILED
    })
}

fn many(on: bool) -> usize {
    COUNTS[usize::from(on)].load(Relaxed).into()
}

fn set_many(on: bool, n: usize) {
    COUNTS[usize::from(on)].store(n as u8, Relaxed);
    CHANGES.fetch_add(1, Relaxed);
}

fn start_of(on: bool, i: usize) -> usize {
    (usize::from(on) * MANY + i) * EACH
}

fn is_there(on: bool, i: usize) -> bool {
    let mut mark = [0; MARK.len()];
    with(|p| p.read(start_of(on, i) + BYTES, &mut mark)).is_ok() && mark == MARK
}

pub fn load() {
    let Some(place) = sys::picture_partition().filter(|p| p.size() >= 2 * MANY * EACH) else { return };
    let _ = PLACE.set(Mutex::new(place));
    for on in [false, true] {
        // Those without a gap from the first on
        set_many(on, (0..MANY).take_while(|i| is_there(on, *i)).count());
    }
}

/// Whether this device has a place for them
pub fn can() -> bool {
    PLACE.get().is_some()
}

/// The number of the picture to show, another number for each change of what is to be seen, and whether it was made for ON but
/// the plug is OFF
pub fn at(on: bool, turn: u32) -> (Option<u8>, u32, bool) {
    // If there are none for this, those of the other
    let from = if many(on) > 0 { on } else { !on };
    let (n, changes) = (many(from), CHANGES.load(Relaxed) << 8);
    if n == 0 {
        return (None, changes, false);
    }
    let which = usize::from(from) * MANY + turn as usize % n;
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
    write!(out, r#","pics":{{"off":{},"on":{},"most":{MANY}}}"#, many(false), many(true))
}

/// Takes away all of the pictures for ON or for OFF
pub fn clear(on: bool) -> Result<(), &'static str> {
    if !can() {
        return Err(NO_PLACE);
    }
    // The mark is enough. From the last one on, so that no gap is left if the power fails
    for i in (0..many(on)).rev() {
        with(|p| p.erase(start_of(on, i) + BYTES, BLOCK))?;
        set_many(on, i);
    }
    Ok(())
}

/// `?on=1&i=0`, and the dots as the body
pub fn take(req: &mut Request<&mut EspHttpConnection>) -> Result<(), &'static str> {
    let query = req.uri().split_once('?').map_or("", |q| q.1);
    let of = |key: &str| query.split('&').find_map(|p| p.strip_prefix(key));
    let on = match of("on=") {
        Some("0") => false,
        Some("1") => true,
        _ => return Err(BAD),
    };
    let i = of("i=").and_then(|i| i.parse::<usize>().ok()).filter(|i| *i < MANY).ok_or(BAD)?;
    if req.header("Content-Length").and_then(|n| n.parse().ok()) != Some(BYTES) {
        return Err(BAD);
    }
    // There would be a gap
    if i > many(on) {
        return Err("ほかの画面から画像が変更されました。もう一度送ってください");
    }
    let start = start_of(on, i);
    // Not a picture until all of it is there. Those after it go, too: they belonged to the ones before
    for k in (i..many(on).max(i + 1)).rev() {
        with(|p| p.erase(start_of(on, k) + BYTES, BLOCK))?;
        set_many(on, k);
    }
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
    with(|p| p.write(start + BYTES, &MARK))?;
    set_many(on, i + 1);
    Ok(())
}
