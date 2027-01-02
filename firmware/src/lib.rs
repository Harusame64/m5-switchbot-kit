//! The base: reads SwitchBot devices over BLE, turns plugs ON for a set time, and provides Wi-Fi, pages and LEDs.
//! What to turn on and when is decided by the app on top (the KIT etc.) through [`App`].
//!
//! What the base takes care of (apps need not worry about it):
//! - Every ON has a time limit and the base turns it OFF. After a restart during an ON, it is turned off first
//!   (the exception is [`switch_on`]: it only sends, in place of a person, and takes no responsibility)
//! - Only plugs in the build-time `SBL_PLUGS`, and chosen on the page if the app has a choice, may be operated.
//!   The base refuses others, whatever the app asks
//! - Apps cannot touch the state of the base directly. They act through [`Plugs`] (inside `decide`) and
//!   [`start`], [`extend`], [`off`], [`stop`] (from the app's thread or pages), and read with [`view`] and [`device`]
//! - BLE and plugs keep working while Wi-Fi is down
//! - The clock is set by NTP once Wi-Fi is up. It runs in UTC, and the settings hold the time zone (Japan if none is chosen). Read it with [`clock`]
//! - Precautionary restarts (1 minute of low memory, daily at 3:00, 26 hours). The rules are in `sbl_core::restart`
pub mod art;
mod board;
mod choose;
mod clock;
pub mod cloud;
mod control;
mod i2c;
mod lcd;
mod motion;
mod net;
pub mod pictures;
mod settings;
mod switch;
mod sys;
mod ui;
mod web;

use std::convert::Infallible;
use std::time::Duration;

use esp_idf_svc::http::server::EspHttpServer;
use esp_idf_svc::nvs::EspDefaultNvsPartition;
use log::{info, warn};
use sbl_core::history::{History, What};
use sbl_core::limit::MAX_PER_HOUR;
use sbl_core::press::Presser;
use sbl_core::pulse::OnTime;
use sbl_core::pulses::Pulses;
use sbl_core::Mac;
use sbl_core::table::Table;

pub use control::{Store, MAX_DEVICES, PLUGS};
pub use settings::{Setting, DEFAULT_ZONE, ZONE_KEY};
pub use ui::{covered, pressed_at, show_address, stay_awake, Picture, MAX_BRIGHTNESS};
pub use sbl_core::pulse::Phase;
pub use sbl_core::screen::Scene;
pub use sbl_core::table::Device;
pub use choose::{allowed, bot_allowed, chosen};
pub use sbl_core::choice::Chosen;
pub use sbl_core::history::Why;
pub use sys::{boot_id, feed, uptime_ms, uptime_s, watch_this_task};
pub use web::{change, change_told, change_sized, give_json, hex, Reply};

/// An app on top of the base. Just functions (allocates nothing)
pub struct App {
    /// Once at boot, before BLE, Wi-Fi and pages. For loading stored settings etc.
    pub init: fn(&Store),
    /// After every BLE scan (about every 2 seconds), also while plugs are being operated. Turn on with `plugs.start`.
    /// Called while holding the state of the base, so keep it short, and never call [`stop`] in it (deadlock)
    pub decide: fn(&Table<MAX_DEVICES>, &mut Plugs, u32),
    /// Given if people choose on the page what may be operated: the plug that was in use before there was a choice.
    /// None if the build alone decides
    pub choose: Option<fn() -> Option<Mac>>,
    /// Whether the app uses this device (a meter, for example). Those always keep their place in the table.
    /// Called while holding the state of the base, like `decide`
    pub keeps: fn(Mac) -> bool,
    /// Extra fields for `/api/status`, written as `,"name":value`
    pub status: fn(&mut String) -> std::fmt::Result,
    /// The page served at `/`
    pub page: &'static [u8],
    /// Scripts of the page: address and gzip. Browsers keep them, so the page must ask for each with its version
    /// (`/app.js?v=...`, put there by build.rs)
    pub scripts: &'static [(&'static str, &'static [u8])],
    /// Extra page handlers; put their number in `handlers`. Registered after those of the base (`/`, `/api/status`,
    /// `/api/name`, `/api/on`, `/api/off`). Exact matches only (no `*`)
    pub routes: fn(&mut EspHttpServer<'static>, &Store) -> anyhow::Result<()>,
    pub handlers: usize,
    /// Work the app runs in its own thread, or None. Starts after BLE and plugs but before Wi-Fi
    /// (so Wi-Fi is not necessarily up)
    pub task: Option<Task>,
    /// Settings that can be changed on the page (/settings), or empty. Read them with [`setting`].
    /// The key `host` (device name) belongs to the base. Reusing it disables all of the app's settings
    pub settings: &'static [Setting],
    /// The idle LED picture, shown while the button is not showing something. Dark if None.
    /// The base turns it off at night (setting `night`)
    pub idle: Option<Idle>,
    /// A short press of the button (called from the button thread; its stack is small, so keep it light).
    /// If given, the address is shown by a long press (1 second) instead; if not, by any press
    pub button: Option<fn()>,
    /// The device was moved (called like `button`). If None, the acceleration sensor is not used
    pub moved: Option<fn(Move)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Move {
    /// Three times to and fro
    Shaken,
    /// Lifted or turned after lying still
    Lifted,
}

#[derive(Clone, Copy)]
pub struct Idle {
    /// How often to redraw, in ms (rounded to about 30 ms)
    pub every_ms: u32,
    /// Called from the LED thread; its stack is small, so keep it light. The argument is milliseconds since boot
    pub paint: fn(u32) -> Picture,
    /// What a display (on devices which have one) shows instead, asked more often than `paint`.
    /// None: the same as the LEDs
    pub view: Option<fn(u32) -> Option<Scene<'static>>>,
}

pub struct Task {
    /// Must not return. To be watched, call [`watch_this_task`] and keep calling [`feed`]
    pub run: fn(),
    pub stack: usize,
}

/// Handle for operating plugs and Bots, passed to `decide`
pub struct Plugs<'a> {
    pulses: &'a mut Pulses<PLUGS>,
    presser: &'a mut Presser,
    devices: &'a Table<MAX_DEVICES>,
    history: &'a mut History,
}

impl<'a> Plugs<'a> {
    pub(crate) fn new(
        pulses: &'a mut Pulses<PLUGS>,
        presser: &'a mut Presser,
        devices: &'a Table<MAX_DEVICES>,
        history: &'a mut History,
    ) -> Self {
        Self { pulses, presser, devices, history }
    }
    /// Turns ON for a set time. False if the plug is not allowed, busy, or not known to be OFF right now, or if that
    /// was too soon or too often (see [`sbl_core::limit`])
    pub fn start(&mut self, plug: Mac, on: OnTime, now: u32) -> bool {
        let done = allowed(plug) && self.pulses.start_auto(plug, on, control::seen(self.devices, plug), now);
        if done {
            self.history.because(plug, What::On, Why::Rule);
        } else if self.autos(plug, now) >= MAX_PER_HOUR {
            self.limited(plug, now);
        }
        done
    }
    /// Like [`switch_on`]: no time limit, and the base will not turn it off. Refuses like `start`
    pub fn switch_on(&mut self, plug: Mac, now: u32) -> bool {
        let done = allowed(plug) && self.pulses.switch_on_auto(plug, control::seen(self.devices, plug), now);
        if done {
            self.history.because(plug, What::On, Why::Rule);
        } else if self.autos(plug, now) >= MAX_PER_HOUR {
            self.limited(plug, now);
        }
        done
    }
    /// How often `start` and `switch_on` turned it ON in the last hour. The base refuses more than [`MAX_PER_HOUR`]
    pub fn autos(&self, plug: Mac, now: u32) -> u8 {
        self.pulses.autos(plug, now)
    }
    /// Whether it is OFF for long enough for `start` and `switch_on`
    pub fn rested(&self, plug: Mac, now: u32) -> bool {
        self.pulses.rested(plug, now)
    }
    /// Notes in the history that a plug or Bot is left alone because the limit is reached
    pub fn limited(&mut self, mac: Mac, now: u32) {
        self.history.limited(mac, now);
    }
    /// False while the base is busy with as many other plugs as it can handle
    pub fn has_room(&self, plug: Mac) -> bool {
        self.pulses.has_room(plug)
    }
    /// Whether the plug said "done" to the last ON
    pub fn answered(&self, plug: Mac) -> bool {
        self.pulses.answered(plug)
    }
    pub fn view(&self, plug: Mac, now: u32) -> View {
        View { phase: self.pulses.phase(plug), left: self.pulses.remaining(plug, now) }
    }
    /// Whether the plug says it is ON. None if that is old, or may be from before the last thing we sent
    pub fn is_on(&self, plug: Mac, now: u32) -> Option<bool> {
        let settled = self.pulses.ended_at(plug) + sbl_core::pulse::SETTLE_S;
        let seen = control::seen(self.devices, plug)?;
        (seen.at >= settled && now.saturating_sub(seen.at) <= sbl_core::pulses::FRESH_S).then_some(seen.on)
    }
    /// Whether the last ON for a set time ended because the plug was turned off by hand or in the app
    pub fn ended_by_person(&self, plug: Mac) -> bool {
        self.pulses.ended_by_person(plug)
    }
    /// Whether a person asked for the OFF that is under way
    pub fn asked_off(&self, plug: Mac) -> bool {
        self.history.asked_off(plug)
    }
    /// See [`extend`]
    pub fn extend(&mut self, plug: Mac, on: OnTime, now: u32) -> bool {
        self.pulses.extend(plug, on, now)
    }
    /// See [`off`]
    pub fn off(&mut self, plug: Mac, why: Why, now: u32) -> bool {
        let done = self.pulses.off(plug, now);
        if done {
            self.history.because(plug, What::Off, why);
        }
        done
    }
    /// Whether this Bot can be pressed now: allowed, heard lately, not just pressed, and no other press is under way
    pub fn bot_ready(&self, bot: Mac, now: u32) -> bool {
        let heard = self.devices.get(bot).filter(|d| now.saturating_sub(d.value_s) <= BOT_FRESH_S).and_then(|d| d.bot);
        choose::bot_allowed(bot)
            && self.presser.is_idle()
            && self.presser.rested(bot, now)
            && heard.is_some_and(|b| b.pressable(choose::key(bot).is_some()))
    }
    /// When this Bot was last pressed, by whomever (seconds since boot)
    pub fn bot_pressed(&self, bot: Mac) -> Option<u32> {
        self.presser.pressed(bot)
    }
    /// How often `press` pressed it in the last hour. The base refuses more than [`MAX_PER_HOUR`]
    pub fn bot_autos(&self, bot: Mac, now: u32) -> u8 {
        self.presser.autos(bot, now)
    }
    /// Presses it once. False if it is not ready, or was pressed too often
    pub fn press(&mut self, bot: Mac, now: u32) -> bool {
        let done = self.bot_ready(bot, now) && self.presser.ask_auto(bot, now);
        if done {
            self.history.because(bot, What::Pressed, Why::Rule);
        } else if self.bot_autos(bot, now) >= MAX_PER_HOUR {
            self.limited(bot, now);
        }
        done
    }
}

/// A Bot not heard for this long is probably out of range
const BOT_FRESH_S: u32 = 60;

// Do not call anything below from inside `decide` (it would lock the state of the base again and deadlock)

/// Turns every plug being operated OFF right now. False if the base has not started yet
pub fn stop(why: Why) -> bool {
    let done = control::with(|c| {
        c.pulses.holds().iter().for_each(|m| c.history.because(m, What::Off, why));
        c.pulses.stop_all(uptime_s());
    })
    .is_some();
    control::wake();
    done
}

/// Does it, and notes why
fn act(plug: Mac, what: What, why: Why, f: impl FnOnce(&mut control::Control) -> bool) -> bool {
    let run = |c: &mut control::Control| {
        let done = f(c);
        if done {
            c.history.because(plug, what, why);
        }
        done
    };
    control::with(run).unwrap_or(false)
}

fn turn_on(plug: Mac, why: Why, f: impl FnOnce(&mut control::Control, u32) -> bool) -> bool {
    let now = uptime_s();
    act(plug, What::On, why, |c| {
        let done = f(c, now);
        if !done && why == Why::Rule && c.pulses.autos(plug, now) >= MAX_PER_HOUR {
            c.history.limited(plug, now);
        }
        done
    })
}

/// Has `decide` called right away instead of after the current scan (up to 2 seconds)
pub fn wake() {
    control::wake();
}

/// When the previous ON of this plug ended (seconds since boot; booting counts as an end)
pub fn ended_at(plug: Mac) -> u32 {
    control::with(|c| c.pulses.ended_at(plug)).unwrap_or(0)
}

/// Turns ON for a set time. False if the plug is not allowed, something is in progress, or the base has not started.
/// With [`Why::Rule`] also if that was too soon or too often (see [`sbl_core::limit`])
pub fn start(plug: Mac, on: OnTime, why: Why) -> bool {
    let done = allowed(plug) && turn_on(plug, why, |c, now| match why {
        Why::Rule => c.pulses.start_by_app(plug, on, now),
        _ => c.pulses.start(plug, on, now),
    });
    control::wake();
    done
}

/// An ON that is only sent (like a person pressing the button). No time limit; the base will not turn it off.
/// Refuses like [`start`]
pub fn switch_on(plug: Mac, why: Why) -> bool {
    let done = allowed(plug) && turn_on(plug, why, |c, now| match why {
        Why::Rule => c.pulses.switch_on_by_app(plug, now),
        _ => c.pulses.switch_on(plug, now),
    });
    control::wake();
    done
}

/// Extends the time left on the same plug's ON to `on` from now (never shorter). False if not ON
/// (extending after a person turned it off does not turn it back on)
pub fn extend(plug: Mac, on: OnTime) -> bool {
    control::with(|c| c.pulses.extend(plug, on, uptime_s())).unwrap_or(false)
}

/// Makes the time left on the same plug's ON exactly `on` from now (may shorten). False if not ON
pub fn set_left(plug: Mac, on: OnTime) -> bool {
    control::with(|c| c.pulses.set_left(plug, on, uptime_s())).unwrap_or(false)
}

/// Turns OFF, even a plug we did not turn on. The base keeps going until it is confirmed off.
/// False if the plug is not allowed or another plug is in progress
pub fn off(plug: Mac, why: Why) -> bool {
    // One we still have to turn off may be turned off even if it is no longer chosen
    let may = |c: &control::Control| allowed(plug) || c.pulses.holds().contains(plug);
    let done = act(plug, What::Off, why, |c| may(c) && c.pulses.off(plug, uptime_s()));
    control::wake();
    done
}

/// Stops trying to turn OFF a plug that is not there any more. False if it is still heard, or is not being turned off
pub fn give_up(plug: Mac) -> bool {
    let now = uptime_s();
    let done = control::with(|c| {
        let done = c.pulses.give_up(plug, control::seen(&c.devices, plug), now);
        if done {
            c.history.gave_up(plug, now);
        }
        done
    });
    control::wake(); // stores it
    done.unwrap_or(false)
}

/// Presses a Bot once. False if it is not allowed, not heard, cannot be pressed, or another press is waiting
pub fn press(bot: Mac, why: Why) -> bool {
    control::press(bot, why).is_ok()
}

/// Gives up on a press of this Bot that has not gone out yet
pub fn cancel_press(bot: Mac) {
    control::with(|c| c.presser.cancel(bot));
}

/// Whether a press of this Bot is waiting or under way
pub fn pressing(bot: Mac) -> bool {
    control::with(|c| !c.presser.is_idle() && c.presser.last().is_some_and(|p| p.bot == bot)).unwrap_or(false)
}

/// What a plug is doing
#[derive(Debug, Clone, Copy)]
pub struct View {
    pub phase: Phase,
    /// Seconds left of a timed ON
    pub left: Option<u32>,
}

pub fn view(plug: Mac) -> Option<View> {
    control::with(|c| View { phase: c.pulses.phase(plug), left: c.pulses.remaining(plug, uptime_s()) })
}

/// A copy of one entry in the device table. `value_s` is when its value arrived (seconds since boot)
pub fn device(mac: Mac) -> Option<Device> {
    control::with(|c| c.devices.get(mac).copied()).flatten()
}

/// Looks at every device heard. Holds the state of the base meanwhile, so keep `f` short
pub fn each_device(mut f: impl FnMut(&Device)) {
    control::with(|c| c.devices.iter().for_each(&mut f));
}

/// Like [`each_device`], with the name a person gave it
pub fn each_named(mut f: impl FnMut(&Device, Option<&str>)) {
    control::with(|c| c.devices.iter().for_each(|d| f(d, c.names.get(d.mac).as_ref().map(|n| n.as_str()))));
}

/// What happened lately, the newest first, each with its number (see `History::numbered`), and whether a person gave
/// the device a name. Holds the state of the base meanwhile, so keep `f` short
pub fn each_event(mut f: impl FnMut(u32, &sbl_core::history::Entry, bool)) {
    control::with(|c| c.history.numbered().for_each(|(n, e)| f(n, e, c.names.get(e.mac).is_some())));
}

/// Name of this device on the network (without `.local`)
pub fn host() -> String {
    net::host()
}

/// Whether we are in setup mode (not joined to the home Wi-Fi, so sending out is pointless)
pub fn in_setup() -> bool {
    net::in_setup()
}

/// A setting (the stored value, or the item's `default`). None for unknown keys and empty values
pub fn setting(key: &str) -> Option<String> {
    settings::get(key)
}

/// Local time, in the time zone of the settings. `weekday` 0 is Sunday
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub weekday: u8,
}

impl Clock {
    /// Minutes since 0:00
    pub fn minute_of_day(&self) -> u16 {
        u16::from(self.hour) * 60 + u16::from(self.minute)
    }
}

impl std::fmt::Display for Clock {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}-{:02}-{:02} {:02}:{:02}", self.year, self.month, self.day, self.hour, self.minute)
    }
}

/// The current time. None from boot until a time server or the page sets the clock
pub fn clock() -> Option<Clock> {
    sys::local_time()
}

/// Like `clock`, with the minutes that it left out within the last `within` minutes because summer time began (otherwise 0)
pub fn clock_skipped(within: u16) -> Option<(Clock, u16)> {
    sys::local_time_skipped(within)
}

/// Records the spare stack of the app's thread (5th in `stack` of `/api/status`)
pub fn note_stack() {
    sys::note_stack(sys::APP);
}

/// Does not return
pub fn run(app: &'static App) -> anyhow::Result<()> {
    esp_idf_svc::sys::link_patches();
    esp_idf_svc::log::EspLogger::initialize_default();
    info!("boot reset={}", sys::reset_reason());
    sys::forget_doubtful_clock();
    if !switch::on_intended_device() {
        warn!("this firmware is for another device ({}); no plug will be operated", option_env!("SBL_DEVICE_MAC").unwrap_or(""));
    }
    heap_line("after boot");

    // Start the side that operates plugs first, so it can turn things off even if Wi-Fi, pages or LEDs fail
    let nvs = EspDefaultNvsPartition::take()?;
    let store = Store::open(nvs.clone())?;
    let setup = store.take_setup();
    settings::init(app, &store, &nvs);
    sys::set_zone(setting(settings::ZONE_KEY).as_deref());
    // The page that installs the kit reads this (web/install.js), to show which device it is about to write to
    info!("this is {}.local on {}", setting(settings::HOST_KEY).as_deref().unwrap_or(settings::DEFAULT_HOST), board::NAME);
    (app.init)(&store);
    choose::load(app, &store);
    control::start(store, app)?;
    sys::read_crash();
    if let Some(c) = sys::crash() {
        warn!("the last crash (elf {}): {} {} cause {} at {:#x}, {:x?}{}", c.elf, c.task, c.why, c.cause, c.address, c.trace, if c.damaged { " (stack damaged)" } else { "" });
    }
    if let Some(t) = &app.task {
        if let Err(e) = std::thread::Builder::new().name("app".into()).stack_size(t.stack).spawn(t.run) {
            warn!("cannot start the app's task: {e}");
        }
    }
    let Err(e) = rest(nvs, setup, app);
    warn!("pages are unavailable: {e:#}");
    loop {
        std::thread::sleep(Duration::from_secs(60));
    }
}

/// `setup`: the button asked for setup mode before the restart
fn rest(nvs: EspDefaultNvsPartition, setup: bool, app: &'static App) -> anyhow::Result<Infallible> {
    let board::Board { button, held, leds, lcd, bus, modem } = board::Board::take(app.moved.is_some())?;
    let moved = app.moved.zip(bus).and_then(|(f, bus)| {
        // Tried up to three times, as a disturbance may spoil one: without the sensor, lifting and shaking would do nothing until the next restart
        let mut motion = motion::Motion::new(bus.clone());
        for _ in 0..2 {
            if motion.is_err() {
                std::thread::sleep(Duration::from_millis(200)); // it may have understood a reset or a start, and be busy with it
                board::afresh(&bus);
                motion = motion::Motion::new(bus.clone());
            }
        }
        motion.map(|m| (m, f)).map_err(|e| warn!("no acceleration sensor: {e:#}")).ok()
    });
    let setup = held || setup;
    net::expect_setup(setup);
    if let Err(e) = ui::start(button, leds, lcd, app.idle, app.button, moved) {
        warn!("LEDs and button are unavailable: {e:#}");
    }
    // If it cannot start, the button works again
    net::run(modem, nvs, setup, app).inspect_err(|_| net::expect_setup(false))
}

pub fn heap_line(at: &str) {
    let h = sys::heap();
    info!("{at}: free {} / min {} / largest {}", h.free, h.min, h.largest);
}
