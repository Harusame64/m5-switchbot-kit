//! What the button of the device operates. Normally the main plug. Lifting the device shows its state on
//! the LEDs; a display only comes back on, with its usual picture.
//! Shaking goes on to the next one; while that shows, the button operates it. After the last one comes the address of
//! the page. Moving alone never operates anything.
use std::fmt::Write as _;
use std::sync::{Mutex, PoisonError};

use sbl_base::{hex, uptime_ms, Chosen, Move, Phase, Picture};
use sbl_core::art::{self, Look};
use sbl_core::screen::Card;
use sbl_core::Mac;

use crate::condition;

/// How long it shows after the device was moved or the button pressed
const SHOW_MS: u32 = 10_000;

#[derive(Clone, Copy)]
struct Picked {
    /// Not its place in the order, which may change on the page meanwhile
    mac: Mac,
    /// When it came up (ms)
    since: u32,
    /// The last time the device was moved or pressed (ms)
    at: u32,
    /// See [`sbl_base::covered`]
    covered: u32,
    /// Only lifted so far: a shake starts with the first one, as it does if nothing shows
    lifted: bool,
}
/// The mutex is held only for a moment
static PICKED: Mutex<Option<Picked>> = Mutex::new(None);

/// The main plug first, then what else is chosen, in that order
fn all() -> impl Iterator<Item = Chosen> {
    let main = condition::main_plug();
    let rest = sbl_base::chosen().filter(move |c| Some(c.mac) != main);
    main.map(|mac| Chosen { mac, bot: false }).into_iter().chain(rest)
}

/// What showed at `now` (ms). Over once the address has shown
fn showed(now: u32) -> Option<Picked> {
    let p = (*PICKED.lock().unwrap_or_else(PoisonError::into_inner))?;
    // A press is short, so it may have been moved up to a second or so after `now`. Longer ago than that is long over: the
    // clock wraps around
    let shows = (-2_000..SHOW_MS as i32).contains(&(now.wrapping_sub(p.at) as i32));
    (shows && p.covered == sbl_base::covered()).then_some(p)
}

/// What shows now, and its place in the order. None too if it was removed on the page
fn picked() -> Option<(Picked, usize, Chosen)> {
    let p = showed(uptime_ms())?;
    all().enumerate().find(|(_, c)| c.mac == p.mac).map(|(i, c)| (p, i, c))
}

fn put(p: Option<Picked>) {
    *PICKED.lock().unwrap_or_else(PoisonError::into_inner) = p;
}

fn pick(mac: Mac, lifted: bool) {
    let at = uptime_ms();
    put(Some(Picked { mac, since: at, at, covered: sbl_base::covered(), lifted }));
}

/// Shows it for as long again
fn keep(p: Picked) {
    put(Some(Picked { at: uptime_ms(), covered: sbl_base::covered(), ..p }));
}

/// Lifting keeps what is showing. If nothing is, it shows the main plug on the LEDs. Not on a display, where it would hide
/// the usual picture, and not a Bot, which has no state to show. Shaking starts with the first one, goes on to the next
/// one, and after the last one to the address. The shake after that only ends the address (see the base)
pub fn moved(what: Move) {
    let now = picked();
    if what == Move::Lifted {
        if let Some((p, ..)) = now {
            keep(p);
        } else if let Some(c) = all().next().filter(|c| !cfg!(esp32s3) && !c.bot) {
            pick(c.mac, true);
        }
        return;
    }
    let next = now.filter(|(p, ..)| !p.lifted).map_or(0, |(_, i, _)| i + 1);
    if let Some(c) = all().nth(next) {
        pick(c.mac, false);
    } else {
        // Nothing stays picked: the next shake starts again at the main one
        put(None);
        sbl_base::show_address();
    }
}

/// Operates what showed when the press began: it may have gone by the time the button is let go
pub fn button() {
    let target = match showed(sbl_base::pressed_at()) {
        Some(p) => {
            let c = all().find(|c| c.mac == p.mac);
            match c {
                Some(_) => keep(p), // so that a second press means the same one
                None => put(None),  // removed meanwhile: this press operates nothing, rather than another one
            }
            c
        }
        None => all().next(),
    };
    match target {
        Some(Chosen { mac, bot: true }) => {
            if !sbl_base::press(mac, sbl_base::Why::Button) {
                log::warn!("button: cannot press the Bot now");
            }
        }
        Some(Chosen { mac, bot: false }) => condition::toggle(mac),
        None => log::warn!("button: nothing to operate"),
    }
}

/// The same as [`card`], for the LEDs
pub fn picture() -> Option<Picture> {
    card().map(|c| art::card(c.bot, c.look, c.i.into(), c.of.into(), c.age))
}

/// None if nothing is picked
pub fn card() -> Option<Card> {
    let (p, i, Chosen { mac, bot }) = picked()?;
    let device = sbl_base::device(mac);
    let on = device.and_then(|d| d.plug).map(|p| p.on);
    let look = match (sbl_base::view(mac).map(|v| v.phase), on) {
        _ if bot && sbl_base::pressing(mac) => Look::Busy,
        _ if bot => if device.is_some() { Look::Ready } else { Look::Lost },
        (Some(Phase::Starting(_) | Phase::Stopping(_)), _) => Look::Busy,
        (_, None) => Look::Lost,
        (_, Some(true)) => Look::On,
        (_, Some(false)) => Look::Ready,
    };
    let deci_w = device.and_then(|d| d.plug).map_or(0, |p| p.deci_w);
    let age = uptime_ms().wrapping_sub(p.since);
    // Once it has come in, fewer steps: a display draws anew for each
    let age = if age < 300 { age } else { age / 66 * 66 };
    // One more for the address
    Some(Card { bot, look, i: i as u8, of: all().count() as u8 + 1, deci_w, age })
}

/// In the order of picking
pub fn status(out: &mut String) -> std::fmt::Result {
    out.push_str(r#","targets":["#);
    for (i, c) in all().enumerate() {
        out.push_str(if i > 0 { ",\"" } else { "\"" });
        hex(out, c.mac)?;
        out.push('"');
    }
    out.push(']');
    if let Some((_, i, _)) = picked() {
        write!(out, r#","picked":{i}"#)?;
    }
    Ok(())
}
