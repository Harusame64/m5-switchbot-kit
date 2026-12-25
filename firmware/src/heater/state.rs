//! State shown on the page and the LEDs, and switching home mode from the page or by hand (see heater_core::hand).
use std::fmt::Write as _;
use std::sync::{Mutex, MutexGuard, PoisonError};

use esp_idf_svc::http::server::EspHttpServer;
use esp_idf_svc::http::Method;
use heater_core::hand::{house, Hand, Home, Press};
use heater_core::idle::{self, Tone, View};
use heater_core::wire::{Mode, Status};
use sbl_base::art::{self, Now};
use sbl_base::{change, cloud, uptime_ms, Move, Picture, Reply, Store};
use sbl_core::art::{Art, Scene};

pub const HANDLERS: usize = 1 + art::HANDLERS;

#[derive(Default)]
struct Shown {
    status: Option<Status>,
    seq: u32,
    done: i64,
    /// Home mode requested from the page or by the button. None once sent
    home_request: Option<bool>,
    /// Sending home mode to AWS
    home_sending: bool,
    home_error: bool,
}

static SHOWN: Mutex<Option<Shown>> = Mutex::new(None);

fn shown() -> MutexGuard<'static, Option<Shown>> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn with<R>(f: impl FnOnce(&mut Shown) -> R) -> R {
    f(shown().get_or_insert_with(Shown::default))
}

pub fn sent(result: &anyhow::Result<Status>, seq: u32) {
    cloud::note(result);
    with(|s| {
        s.seq = seq;
        if let Ok(st) = result {
            s.status = Some(*st);
        }
    });
}

/// The mutex is held only for a moment, and never together with SHOWN
static HAND: Mutex<Hand> = Mutex::new(Hand::new());

fn hand() -> MutexGuard<'static, Hand> {
    HAND.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn moved(what: Move) {
    if what == Move::Shaken && hand().shaken(uptime_ms()) {
        sbl_base::show_address();
    }
}

/// Without a shake before it, a press shows the address
pub fn button() {
    let press = hand().press(uptime_ms());
    match press {
        Press::Home => {}
        Press::Address => return sbl_base::show_address(),
        Press::Nothing => return,
    }
    with(|s| {
        let home = s.home();
        // While switching, or before AWS has told us the state, a press does nothing
        if let (Some(on), false) = (home.on, home.busy) {
            s.request(!on);
        }
    });
}

impl Shown {
    fn home(&self) -> Home {
        Home {
            on: self.status.as_ref().and_then(|s| s.home),
            busy: self.home_request.is_some() || self.home_sending,
            failed: self.home_error,
        }
    }

    fn request(&mut self, home: bool) {
        self.home_request = Some(home);
        self.home_error = false;
    }
}

/// How often to look at the state for the dots (ms)
const LOOK_MS: u32 = 210;
static DOTS: Mutex<Option<(u32, View)>> = Mutex::new(None);

/// The house after a shake, otherwise the chosen LED picture. When something is wrong, the health dot shows over any of them, unless they are off
pub fn picture(ms: u32) -> Picture {
    let mut home = with(|s| s.home());
    let card = hand().card(ms, home.busy);
    if let Some(card) = card {
        home.failed &= card.pressed;
        sbl_base::stay_awake(); // also at night, or a press would switch what nobody sees
        return house(home, card.age);
    }
    let v = {
        let mut dots = DOTS.lock().unwrap_or_else(PoisonError::into_inner);
        match *dots {
            Some((at, v)) if ms.wrapping_sub(at) < LOOK_MS => v,
            _ => dots.insert((ms, look())).1,
        }
    };
    let (art, health) = (art::chosen(), (ms / 1000).is_multiple_of(3));
    let mut p = match art {
        None => four_dots(&v),
        Some(art) => art::paint(art, ms, now),
    };
    // Lights up only once every 3 seconds
    if health && (art.is_none() || art != Some(Art::Off) && matches!(v.health, Tone::Yellow | Tone::Red)) {
        p[0][4] = rgb(v.health);
    }
    p
}

/// What the pictures of the base show. For the equalizer also the target and how much it heats
fn now() -> Now {
    let (on, left, deci_w) = art::plug(crate::plug_mac());
    let now = sbl_base::uptime_s();
    let device = crate::meter_mac().and_then(sbl_base::device);
    let room = device.filter(|d| !Scene::too_old(now.saturating_sub(d.value_s))).and_then(|d| d.climate);
    let mut devices = 0u8;
    sbl_base::each_device(|_| devices = devices.saturating_add(1));
    let (target, duty) = with(|s| s.status.as_ref().map_or((None, None), |st| (st.target, st.duty)));
    Now {
        on,
        left,
        deci_w,
        room,
        // Right after boot nothing has arrived yet
        lost: crate::meter_mac().is_some() && room.is_none() && Scene::too_old(now),
        other: target.map(|t| ((t * 10.0) as i16, (duty.unwrap_or(0.0) * 100.0) as u8)),
        devices,
        moved_s: None,
    }
}

fn look() -> View {
    let now = sbl_base::uptime_s();
    // A reading older than 5 minutes counts as "none" (as in the Arduino version)
    let room_c = crate::meter_mac().and_then(|m| crate::meter_now(m, now)).map(|m| f32::from(m.deci_c) / 10.0);
    let silent_s = cloud::silent_s();
    let mut v = with(|s| idle::view(room_c, silent_s, s.status.as_ref()));
    // If the heater plug cannot be operated, health is red even when sending works
    if !crate::config().plug.is_some_and(sbl_base::allowed) {
        v.health = Tone::Red;
    }
    v
}

/// "4 dots", the heater's own picture (same as the Arduino version; heater_core::idle), but for the health
fn four_dots(v: &View) -> Picture {
    let mut p = Picture::default();
    p[0][0] = rgb(v.mode);
    p[2][2] = rgb(v.temp);
    for px in p[4].iter_mut().take(usize::from(v.duty_dots)) {
        *px = rgb(v.duty);
    }
    p
}

/// The Arduino version's colors multiplied by its brightness limit (20/255)
fn rgb(t: Tone) -> [u8; 3] {
    match t {
        Tone::Off => [0, 0, 0],
        Tone::Orange => [20, 7, 0],
        Tone::Green => [0, 20, 0],
        Tone::Yellow => [20, 14, 0],
        Tone::Red => [20, 0, 0],
        Tone::Blue => [0, 6, 20],
        Tone::DimWhite => [3, 3, 3],
    }
}

pub fn set_done(done: i64) {
    with(|s| s.done = done);
}

pub fn take_home_request() -> Option<bool> {
    with(|s| {
        let r = s.home_request.take();
        s.home_sending |= r.is_some();
        r
    })
}

pub fn home_result(_home: bool, result: &anyhow::Result<Status>) {
    with(|s| {
        s.home_sending = false;
        s.home_error = result.is_err();
        if let Ok(st) = result {
            s.status = Some(*st);
        }
    });
}

pub fn routes(server: &mut EspHttpServer<'static>, store: &Store) -> anyhow::Result<()> {
    server.fn_handler("/api/home", Method::Post, |req| change(req, set_home))?;
    art::routes(server, store)?;
    Ok(())
}

/// `value=1` / `value=0`
fn set_home(body: &str) -> Reply {
    let home = match body {
        "value=1" => true,
        "value=0" => false,
        _ => return Err("入力内容が正しくありません"),
    };
    with(|s| s.request(home));
    Ok(())
}

pub fn status(out: &mut String) -> std::fmt::Result {
    art::status(out)?;
    with(|s| {
        write!(out, r#","heater":{{"seq":{},"done":{}"#, s.seq, s.done)?;
        cloud::status(out)?;
        for (key, mac) in [("meter", crate::meter_mac()), ("plug", crate::plug_mac())] {
            if let Some(m) = mac {
                write!(out, r#","{key}":""#)?;
                sbl_base::hex(out, m)?;
                out.push('"');
            }
        }
        if s.home().busy {
            out.push_str(r#","homeBusy":true"#);
        }
        if s.home_error {
            out.push_str(r#","homeError":true"#);
        }
        if let Some(st) = &s.status {
            if let Some(h) = st.home {
                write!(out, r#","home":{h}"#)?;
            }
            if let Some(t) = st.target {
                write!(out, r#","target":{t:.2}"#)?;
            }
            if let Some(d) = st.duty {
                write!(out, r#","duty":{d:.2}"#)?;
            }
            if let Some(m) = st.mode {
                let m = match m {
                    Mode::Pid => "PID",
                    Mode::Idle => "Idle",
                    Mode::Other => "?",
                };
                write!(out, r#","mode":"{m}""#)?;
            }
            if let Some(o) = st.order {
                write!(out, r#","order":{{"on":{},"id":{},"onFor":{}}}"#, o.on, o.id, o.on_for_s)?;
            }
        }
        out.push('}');
        Ok(())
    })
}
