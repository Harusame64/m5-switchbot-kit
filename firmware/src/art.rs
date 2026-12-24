//! The LED picture: which one is chosen, and drawing it from what the app tells. The app may have one of its own, too.
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU8, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, PoisonError};

use esp_idf_svc::http::server::EspHttpServer;
use esp_idf_svc::http::Method;
use log::warn;
use sbl_core::adv::Climate;
use sbl_core::art::{Art, Painter, Picture, Scene, Signal};
use sbl_core::screen::{self, Look, Own, Pet, Season, Stage};
use sbl_core::Mac;

use crate::web::{change, change_raw, Reply};
use crate::{pictures, Phase, Store};

/// How many [`routes`] adds
pub const HANDLERS: usize = if cfg!(esp32s3) { 3 } else { 1 };

const KEY: &str = "art";
/// The picture of a display, by its code. [`OWN`]: the same as the LEDs
const LOOK_KEY: &str = "look";
/// The season it is always in, by its code. 0: it goes with the date
const SEASON_KEY: &str = "season";
const PET_KEY: &str = "pet";
const PACE_KEY: &str = "pace";
const NUMBER_KEY: &str = "number";
/// Stands for the picture of the app itself. Not a code of [`Art`]
const OWN: u8 = u8::MAX;
/// How often to look at the plug and the meter (the picture itself is drawn more often)
const LOOK_MS: u32 = 240;

/// Motion after this long without any counts as someone passing (seconds). Or it would be surprised again and again
const QUIET_S: u32 = 30;

static CHOSEN: AtomicU8 = AtomicU8::new(Art::Face as u8);
static LOOK: AtomicU8 = AtomicU8::new(Look::Room as u8);
static SEASON: AtomicU8 = AtomicU8::new(0);
/// The code of the user's own pictures, in place of a [`Look`]
const MINE: u8 = 100;
/// How often they change (ms), by the setting `pace`
const PACES: [(&str, u32); 4] = [("slow", 60_000), ("normal", 5_000), ("fast", 1_000), ("movie", 120)];
static PACE: AtomicU8 = AtomicU8::new(1);
/// Whether the temperature is written on them
static NUMBER: AtomicU8 = AtomicU8::new(1);
/// Who is in the room, the train and the game
static PET: AtomicU8 = AtomicU8::new(Pet::Cat as u8);
static STAGE: Mutex<Stage> = Mutex::new(Stage::new());
/// Name of the app's own picture on the page
static OWN_NAME: OnceLock<&str> = OnceLock::new();

/// What the pictures show
pub struct Now {
    pub on: bool,
    /// Seconds left if the ON has a time limit
    pub left: Option<u32>,
    pub deci_w: u16,
    /// The meter that matters most
    pub room: Option<Climate>,
    /// That meter has stopped arriving
    pub lost: bool,
    /// Two more values for the equalizer: as a temperature (0.1 °C) and in %
    pub other: Option<(i16, u8)>,
    pub devices: u8,
    /// Seconds since any sensor saw something move
    pub moved_s: Option<u32>,
}

/// Whether a plug is ON, the seconds left if it has a time limit, and its power (0.1 W)
pub fn plug(plug: Option<Mac>) -> (bool, Option<u32>, u16) {
    let state = plug.and_then(crate::device).and_then(|d| d.plug);
    let told = state.is_some_and(|p| p.on);
    let view = plug.and_then(crate::view);
    let (on, left) = match view.map(|v| v.phase) {
        Some(Phase::On(p)) if Some(p) == plug => (true, view.and_then(|v| v.left)),
        Some(Phase::Starting(p)) if Some(p) == plug => (told, view.and_then(|v| v.left)),
        // Told to turn off but not confirmed yet: time is up, not "no time limit"
        Some(Phase::Stopping(p)) if Some(p) == plug => (told, Some(0)),
        _ => (told, None),
    };
    (on, left, state.map_or(0, |p| p.deci_w))
}

struct Seen {
    /// Seconds since the last motion, at the last look
    moved_s: Option<u32>,
    painter: Painter,
    scene: Scene,
    at: Option<u32>,
    /// What to show over the picture, and since when (ms)
    signal: Option<(Signal, u32)>,
    /// The longest time left seen during this ON (seconds)
    total: u32,
}
static SEEN: Mutex<Seen> = Mutex::new(Seen {
    moved_s: None,
    painter: Painter::new(),
    scene: Scene {
        on: false,
        left: None,
        deci_w: 0,
        deci_c: None,
        hum: None,
        other: None,
        devices: 0,
        lost: false,
        minute: None,
    },
    at: None,
    signal: None,
    total: 0,
});

/// None for the app's own picture
pub fn chosen() -> Option<Art> {
    Art::from_code(CHOSEN.load(Relaxed))
}

fn name() -> &'static str {
    chosen().map(Art::name).or_else(|| OWN_NAME.get().copied()).unwrap_or_default()
}

/// `own`: the name of the app's own picture, if it has one. It is shown until another one is chosen
pub fn load(store: &Store, own: Option<&'static str>) {
    pictures::load(store);
    if let Some(own) = own {
        let _ = OWN_NAME.set(own);
        CHOSEN.store(OWN, Relaxed);
    }
    let mut buf = [0; 1];
    if let Some(a) = store.blob(KEY, &mut buf).and_then(|b| Art::from_code(*b.first()?)) {
        CHOSEN.store(a as u8, Relaxed);
    }
    if let Some(&[code]) = store.blob(LOOK_KEY, &mut buf) {
        if code == OWN || code == MINE && pictures::can() || Look::from_code(code).is_some() {
            LOOK.store(code, Relaxed);
        }
    }
    if let Some(&[code]) = store.blob(SEASON_KEY, &mut buf) {
        SEASON.store(code, Relaxed); // unknown: as 0
    }
    if let Some(&[code]) = store.blob(PET_KEY, &mut buf) {
        PET.store(code, Relaxed); // unknown: as the cat
    }
    if let Some(&[code]) = store.blob(PACE_KEY, &mut buf).filter(|c| usize::from(c[0]) < PACES.len()) {
        PACE.store(code, Relaxed);
    }
    if let Some(&[code]) = store.blob(NUMBER_KEY, &mut buf) {
        NUMBER.store(code, Relaxed);
    }
}

/// What a display shows. None if the same as the LEDs. Looks at the plug itself: [`paint`] is not called at night, nor while
/// the LEDs show something else
pub fn view(ms: u32, now: fn() -> Now) -> Option<screen::Scene<'static>> {
    let code = LOOK.load(Relaxed);
    let mine = code == MINE;
    let look = if mine { Look::Game } else { Look::from_code(code)? };
    let (on, deci_c, minute) = {
        let mut s = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        refresh(&mut s, ms, now);
        (s.scene.on, s.scene.deci_c, s.scene.minute)
    };
    let date = crate::clock().map(|c| (c.month, c.day));
    let view = STAGE.lock().unwrap_or_else(PoisonError::into_inner).view(look, pet(), season(), ms, on, deci_c, minute, date);
    if !mine {
        return Some(screen::Scene::View(view));
    }
    let every = PACES[usize::from(PACE.load(Relaxed)) % PACES.len()].1;
    let (which, stamp, dim) = pictures::at(on, ms / every);
    let dots = which.map(|_| pictures::read as screen::ReadDots);
    Some(screen::Scene::Own(Own { dots, which: which.unwrap_or(0), stamp, dim, number: NUMBER.load(Relaxed) != 0, deci_c, on, since: view.since }))
}

/// Whether a display has a picture of its own
pub fn has_view() -> bool {
    LOOK.load(Relaxed) != OWN
}

fn pet() -> Pet {
    Pet::from_code(PET.load(Relaxed)).unwrap_or(Pet::Cat)
}

fn season() -> Option<Season> {
    Season::from_code(SEASON.load(Relaxed))
}

/// Only on devices with a display
pub fn view_status(out: &mut String) -> std::fmt::Result {
    if !cfg!(esp32s3) {
        return Ok(());
    }
    let code = LOOK.load(Relaxed);
    let look = if code == MINE { "mine" } else { Look::from_code(code).map_or("leds", Look::name) };
    pictures::status(out)?;
    write!(out, r#","pace":"{}","number":{}"#, PACES[usize::from(PACE.load(Relaxed)) % PACES.len()].0, NUMBER.load(Relaxed) != 0)?;
    write!(out, r#","look":"{look}","season":"{}","pet":"{}""#, season().map_or("auto", Season::name), pet().name())
}

pub fn status(out: &mut String) -> std::fmt::Result {
    write!(out, r#","art":"{}""#, name())
}

pub fn routes(server: &mut EspHttpServer<'static>, store: &Store) -> anyhow::Result<()> {
    let (store, store2) = (store.clone(), store.clone());
    server.fn_handler("/api/art", Method::Post, move |req| change(req, |b| set(&store, b)))?;
    if cfg!(esp32s3) {
        server.fn_handler("/api/picture", Method::Post, move |req| change_raw(req, |req| pictures::take(&store2, req)))?;
        server.fn_handler("/api/picture", Method::Get, pictures::give)?;
    }
    Ok(())
}

fn set(store: &Store, body: &str) -> Reply {
    if let Some(name) = body.strip_prefix("look=") {
        if name == "mine" && !pictures::can() {
            return Err(pictures::NO_PLACE);
        }
        let code = if name == "leds" { Some(OWN) } else if name == "mine" { Some(MINE) } else { Look::from_name(name).map(|l| l as u8) };
        return keep(store, LOOK_KEY, &LOOK, code.ok_or("入力内容が正しくありません")?);
    }
    if let Some(name) = body.strip_prefix("season=") {
        let code = if name == "auto" { Some(0) } else { Season::from_name(name).map(|s| s as u8) };
        return keep(store, SEASON_KEY, &SEASON, code.ok_or("入力内容が正しくありません")?);
    }
    if let Some(name) = body.strip_prefix("pace=") {
        let code = PACES.iter().position(|p| p.0 == name).ok_or("入力内容が正しくありません")?;
        return keep(store, PACE_KEY, &PACE, code as u8);
    }
    if let Some(which) = body.strip_prefix("number=") {
        let code = ["off", "on"].iter().position(|w| *w == which).ok_or("入力内容が正しくありません")?;
        return keep(store, NUMBER_KEY, &NUMBER, code as u8);
    }
    if let Some(order) = body.strip_prefix("pics=") {
        return pictures::arrange(store, order);
    }
    if let Some(name) = body.strip_prefix("pet=") {
        return keep(store, PET_KEY, &PET, Pet::from_name(name).ok_or("入力内容が正しくありません")? as u8);
    }
    let name = body.strip_prefix("art=").unwrap_or_default();
    let own = OWN_NAME.get().is_some_and(|o| *o == name).then_some(OWN);
    let code = own.or_else(|| Art::from_name(name).map(|a| a as u8)).ok_or("入力内容が正しくありません")?;
    keep(store, KEY, &CHOSEN, code)
}

fn keep(store: &Store, key: &str, now: &AtomicU8, code: u8) -> Reply {
    store.save_blob(key, &[code]).map_err(|e| {
        warn!("cannot store the picture: {e}");
        "保存できませんでした"
    })?;
    now.store(code, Relaxed);
    Ok(())
}

/// Looks at the plug and the meter if it is time to
fn refresh(s: &mut Seen, ms: u32, now: fn() -> Now) {
    if s.at.is_some_and(|at| ms.wrapping_sub(at) < LOOK_MS) {
        return;
    }
    let first = s.at.is_none();
    let Now { on, left, deci_w, room, lost, other, devices, moved_s } = now();
    if on != s.scene.on {
        s.signal = (!first).then_some((if on { Signal::On } else { Signal::Off }, ms));
        s.total = 0;
    }
    let passed = moved_s.zip(s.moved_s).is_some_and(|(new, old)| old >= QUIET_S && new < QUIET_S);
    s.moved_s = moved_s;
    if s.signal.is_none() && passed {
        s.signal = Some((Signal::Passed, ms));
    }
    s.total = s.total.max(left.unwrap_or(0));
    s.scene = Scene {
        on,
        left: left.map(|l| (l * 1000 / s.total.max(1)) as u16),
        deci_w,
        deci_c: room.map(|c| c.deci_c),
        hum: room.map(|c| c.humidity),
        other,
        devices,
        lost,
        minute: crate::clock().map(|c| c.minute_of_day()),
    };
    s.at = Some(ms);
}

/// Draws `art`. Called from the LED thread (its stack is small)
pub fn paint(art: Art, ms: u32, now: fn() -> Now) -> Picture {
    let mut s = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
    refresh(&mut s, ms, now);
    if s.signal.is_some_and(|(what, at)| ms.wrapping_sub(at) >= what.lasts_ms()) {
        s.signal = None;
    }
    let signal = s.signal.map(|(what, at)| (what, ms.wrapping_sub(at)));
    let s = &mut *s;
    s.painter.paint(art, &s.scene, ms, signal)
}
