//! Receives BLE, lets the app decide, and operates plugs. Keeps going while Wi-Fi is down.
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use anyhow::Context as _;
use esp32_nimble::{utilities::BleUuid, BLEAddressType, BLEDevice, BLEScan};
use esp_idf_svc::hal::task::block_on;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs, NvsDefault};
use log::{info, warn};
use sbl_core::adv;
use sbl_core::choice::{self, Choice};
use sbl_core::history::{History, What, Why};
use sbl_core::names::{self, Names};
use sbl_core::press::{Key, Presser, Sent, TRY_FOR_S};
use sbl_core::pulse::{Act, Seen, SETTLE_S};
use sbl_core::pulses::{self, Pulses};
use sbl_core::restart;
use sbl_core::table::{Advert, Rank, Table};
use sbl_core::Mac;

use crate::{choose, switch, sys, App, Plugs};

pub const MAX_DEVICES: usize = 16;
/// How many plugs can be operated at the same time
pub const PLUGS: usize = 3;
pub type Held = pulses::Held<PLUGS>;
pub const NS: &str = "sbl";
const KEY_NAMES: &str = "names";
/// The plugs we are responsible for turning off. Written before sending ON, removed once confirmed off
const KEY_HELD: &str = "held";
/// What may be operated, chosen on the page
const KEY_CHOICE: &str = "choice";
/// The Bot with a password: its MAC and `Key`
const KEY_BOT: &str = "botkey";
/// There if the button asked for setup mode before the restart
const SETUP_KEY: &str = "setup";
/// Keys used by the base. Apps cannot read or write them ("wifi" in net.rs too; keys starting with `s.` are settings)
const RESERVED: [&str; 6] = [KEY_NAMES, KEY_HELD, KEY_CHOICE, KEY_BOT, SETUP_KEY, "wifi"];

fn reserved(key: &str) -> bool {
    RESERVED.contains(&key) || key.starts_with("s.")
}

pub(crate) struct Control {
    pub devices: Table<MAX_DEVICES>,
    pub names: Names,
    pub pulses: Pulses<PLUGS>,
    pub presser: Presser,
    pub history: History,
    /// The stored list of plugs to turn off could not be read at boot. One of them may still be on
    pub held_unreadable: bool,
    pub ok: u32,
    pub failed: u32,
}

/// Notes changes of the plugs that may be operated or that we still have to turn off
fn watch(history: &mut History, held: impl Iterator<Item = Mac>) {
    let chosen = choose::chosen().filter(|c| !c.bot).map(|c| c.mac);
    let mut all: Vec<Mac> = chosen.collect();
    held.for_each(|m| if !all.contains(&m) { all.push(m) });
    history.watch(all.into_iter());
}

pub(crate) fn seen(devices: &Table<MAX_DEVICES>, plug: Mac) -> Option<Seen> {
    let d = devices.get(plug)?;
    d.plug.map(|p| Seen { on: p.on, at: d.value_s })
}

static CONTROL: Mutex<Option<Control>> = Mutex::new(None);
/// Something to send is ready. Cuts the 2-second scan short and sends it right away
static WAKE: AtomicBool = AtomicBool::new(false);

/// Call after changing what a plug should do (so that buttons and pages do not have to wait)
pub(crate) fn wake() {
    WAKE.store(true, Ordering::Relaxed);
}

/// Keep it short (contended on every BLE advertisement). None before `start`
pub(crate) fn with<R>(f: impl FnOnce(&mut Control) -> R) -> Option<R> {
    CONTROL.lock().unwrap_or_else(PoisonError::into_inner).as_mut().map(f)
}

#[derive(Clone)]
pub struct Store(Arc<EspNvs<NvsDefault>>);

impl Store {
    pub fn open(part: EspDefaultNvsPartition) -> anyhow::Result<Self> {
        Ok(Self(Arc::new(EspNvs::new(part, NS, true)?)))
    }
    /// A value stored by the app. None if missing, unreadable, or a key of the base
    pub fn blob<'a>(&self, key: &str, buf: &'a mut [u8]) -> Option<&'a [u8]> {
        if reserved(key) {
            return None;
        }
        self.0.get_blob(key, buf).ok()?
    }
    /// Stores a value for the app. Refuses keys of the base
    pub fn save_blob(&self, key: &str, data: &[u8]) -> anyhow::Result<()> {
        anyhow::ensure!(!reserved(key), "key {key} is reserved for the base");
        sys::nvs_set_blob(&self.0, key, data)
    }
    pub(crate) fn get_str<'a>(&self, key: &str, buf: &'a mut [u8]) -> Option<&'a str> {
        self.0.get_str(key, buf).ok()?
    }
    /// Tells "nothing stored" from "cannot read it"
    pub(crate) fn try_str<'a>(&self, key: &str, buf: &'a mut [u8]) -> anyhow::Result<Option<&'a str>> {
        Ok(self.0.get_str(key, buf)?)
    }
    pub(crate) fn set_str(&self, key: &str, value: &str) -> anyhow::Result<()> {
        sys::nvs_set_str(&self.0, key, value)
    }
    pub(crate) fn remove(&self, key: &str) -> anyhow::Result<()> {
        self.0.remove(key)?;
        Ok(())
    }
    /// Whether the button asked for setup mode before this start. Only once: the next start is a usual one
    pub(crate) fn take_setup(&self) -> bool {
        // If it can not be removed, every start would be one into setup mode
        let asked = self.get_str(SETUP_KEY, &mut [0; 4]).is_some();
        asked && self.remove(SETUP_KEY).inspect_err(|e| warn!("setup mode: {e:#}")).is_ok()
    }
    fn names(&self) -> Names {
        let mut buf = [0; names::BYTES];
        self.0.get_blob(KEY_NAMES, &mut buf).ok().flatten().map(Names::from_bytes).unwrap_or_default()
    }
    pub(crate) fn save_names(&self, n: &Names) -> anyhow::Result<()> {
        sys::nvs_set_blob(&self.0, KEY_NAMES, &n.to_bytes())
    }
    /// Tells "nothing stored" from "cannot read it"
    pub(crate) fn choice(&self) -> anyhow::Result<Option<Choice>> {
        let mut buf = [0; choice::BYTES];
        let stored = self.0.get_blob(KEY_CHOICE, &mut buf)?;
        stored.map(|b| Choice::from_bytes(b).context("not a choice")).transpose()
    }
    pub(crate) fn bot_key(&self) -> Option<(Mac, Key)> {
        let mut buf = [0; 10];
        let (mac, key) = self.0.get_blob(KEY_BOT, &mut buf).ok()??.split_at_checked(6)?;
        Some((mac.try_into().ok()?, Key(key.try_into().ok()?)))
    }
    pub(crate) fn save_bot_key(&self, new: Option<(Mac, Key)>) -> anyhow::Result<()> {
        let Some((mac, key)) = new else {
            self.0.remove(KEY_BOT)?;
            return Ok(());
        };
        let mut b = [0; 10];
        b[..6].copy_from_slice(&mac);
        b[6..].copy_from_slice(&key.0);
        sys::nvs_set_blob(&self.0, KEY_BOT, &b)
    }
    pub(crate) fn save_choice(&self, c: &Choice) -> anyhow::Result<()> {
        let (b, len) = c.to_bytes();
        sys::nvs_set_blob(&self.0, KEY_CHOICE, &b[..len])
    }
    /// Tells "nothing stored" from "cannot read it"
    fn held(&self) -> anyhow::Result<Held> {
        let mut buf = [0; 6 * PLUGS];
        match self.0.get_blob(KEY_HELD, &mut buf)? {
            None => Ok(Held::NONE),
            Some(b) => Held::from_bytes(b).context("not a list of plugs"),
        }
    }
    fn set_held(&self, plugs: &Held) -> anyhow::Result<()> {
        if plugs.is_empty() {
            self.0.remove(KEY_HELD)?;
        } else {
            sys::nvs_set_blob(&self.0, KEY_HELD, plugs.as_bytes())?;
        }
        Ok(())
    }
}

pub fn start(store: Store, app: &'static App) -> anyhow::Result<()> {
    let stored = store.held();
    if let Err(e) = &stored {
        warn!("cannot read which plugs to turn off: {e:#}");
    }
    let held_unreadable = stored.is_err();
    let stored = stored.unwrap_or(Held::NONE);
    // We cannot even send OFF to a plug that was removed from the allowed ones. Holding on to it would block us forever
    let held: Held = stored.iter().filter(|&m| switch::permitted(m)).collect();
    if held != stored {
        warn!("a plug was ON but is no longer allowed; giving up on turning it off");
    }
    if !held.is_empty() {
        warn!("stopped during an ON; turning it off first");
    }
    let mut history = History::new();
    watch(&mut history, held.iter());
    held.iter().for_each(|m| history.because(m, What::Off, Why::Restart));
    let control = Control {
        devices: Table::new(),
        names: store.names(),
        pulses: Pulses::new(&held, sys::uptime_s()),
        presser: Presser::new(),
        history,
        held_unreadable,
        ok: 0,
        failed: 0,
    };
    *CONTROL.lock().unwrap_or_else(PoisonError::into_inner) = Some(control);
    std::thread::Builder::new().name("ble".into()).stack_size(7168).spawn(move || run(&store, stored, app))?;
    Ok(())
}

/// `held`: the list as it is stored now
fn run(store: &Store, mut held: Held, app: &App) {
    sys::watch_this_task();
    let ble = BLEDevice::take();
    let service = BleUuid::from_uuid16(adv::SERVICE_UUID16);
    let mut errors = 0;
    let mut watch = restart::Watch::new();
    let mut next_check = 0;
    // Nothing to turn off, for a whole step: the app has seen how the last ON ended, and stored it
    let mut clear = false;
    loop {
        sys::feed();
        let now = sys::uptime_s();
        if sys::restart_due(now) {
            warn!("restarting as requested");
            restart(store, &held);
        }
        if now >= next_check {
            next_check = now + restart::CHECK_EVERY_S;
            check_restart(store, &held, &mut watch, now, clear);
        }
        let mut scan = BLEScan::new();
        // The radio is shared with Wi-Fi, so receive for 60 ms out of every 100 ms
        scan.active_scan(true).filter_duplicates(false).interval(100).window(60);
        let result = block_on(scan.start(ble, 2000, |dev, data| {
            let svc = data.service_data().filter(|s| s.uuid == service);
            let mfr = data.manufacture_data().filter(|m| m.company_identifier == adv::COMPANY_ID);
            if svc.is_some() || mfr.is_some() {
                let addr = dev.addr();
                let ad = Advert {
                    mac: addr.as_be_bytes(),
                    random_addr: addr.addr_type() != BLEAddressType::Public,
                    rssi: dev.rssi(),
                    service: svc.map(|s| s.service_data),
                    manufacturer: mfr.map(|m| m.payload),
                };
                with(|c| {
                    let Control { devices, names, pulses, .. } = c;
                    devices.observe(&ad, sys::uptime_s(), |m| {
                        if choose::is_chosen(m) || (app.keeps)(m) || pulses.holds().contains(m) {
                            Rank::InUse
                        } else if names.get(m).is_some() {
                            Rank::Named
                        } else {
                            Rank::Other
                        }
                    })
                });
            }
            // Advertisements arrive constantly, so checking here causes no delay
            WAKE.swap(false, Ordering::Relaxed).then_some(())
        }));
        match result {
            Ok(_) => errors = 0,
            Err(e) => {
                errors += 1;
                warn!("scan failed ({errors} in a row): {e:?}");
                if errors >= 30 {
                    restart(store, &held);
                }
                std::thread::sleep(Duration::from_secs(1));
            }
        }
        // The button may have asked for it during the scan: nothing else is operated any more
        if sys::restart_due(sys::uptime_s()) {
            continue;
        }
        let was_empty = held.is_empty();
        step(store, ble, &mut held, app);
        clear = was_empty && held.is_empty();
        sys::note_stack(sys::BLE);
    }
}

/// Precautionary restart. A plug that was ON is turned off first thing after the restart
/// `clear`: nothing to turn off is stored. If we restarted with an old list, we would turn off a plug that a person
/// has turned on since
fn check_restart(store: &Store, held: &Held, watch: &mut restart::Watch, now: u32, clear: bool) {
    let h = sys::heap();
    let free = u32::try_from(h.free).unwrap_or(u32::MAX);
    let largest = u32::try_from(h.largest).unwrap_or(u32::MAX);
    // Not right after summer time began: what was set for the hour that is left out comes now
    let now_local = sys::local_time_skipped(restart::DAILY_WINDOW_MIN).filter(|t| t.1 == 0);
    let minute = now_local.map(|t| t.0.minute_of_day());
    let idle = clear && with(|c| c.pulses.is_idle() && c.presser.is_idle()).unwrap_or(true);
    if let Some(why) = watch.check(now, free, largest, minute, idle) {
        warn!("restarting ({}): up {now} s, free {free}, largest {largest}", why.name());
        restart(store, held);
    }
}

/// `held`: the list as it is stored now
fn restart(store: &Store, held: &Held) -> ! {
    std::thread::sleep(Duration::from_millis(200)); // let the log drain
    // An OFF asked for since the last step is neither sent nor stored yet: it is sent after the restart
    if let Some(holds) = with(|c| c.pulses.holds()).filter(|h| h.iter().any(|m| !held.contains(m))) {
        store.set_held(&holds).unwrap_or_else(|e| warn!("cannot store: {e}"));
    }
    // Last, as the button may ask for it until now, whatever the restart is for
    if sys::setup_next() {
        store.set_str(SETUP_KEY, "1").unwrap_or_else(|e| warn!("cannot go to setup mode: {e:#}"));
    }
    sys::restart()
}

/// Asks for one press of a Bot. The Err text is shown on the page
pub(crate) fn press(bot: Mac, why: Why) -> Result<(), &'static str> {
    if !choose::bot_allowed(bot) {
        return Err("このボットは操作できません");
    }
    let asked = with(|c| match c.devices.get(bot).map(|d| d.bot) {
        None => Err("ボットの電波が届きません"),
        Some(Some(b)) if b.pressable(choose::key(bot).is_some()) => {
            let asked = c.presser.ask(bot, TRY_FOR_S, sys::uptime_s());
            if asked {
                c.history.because(bot, What::Pressed, why);
            }
            asked.then_some(()).ok_or("現在押しています")
        }
        Some(Some(b)) if !b.switch_mode => Err("ボットのパスワードを入力してください"),
        Some(_) => Err("「押すモード」のボットのみ操作できます"),
    });
    wake();
    asked.unwrap_or(Err("準備中です"))
}

fn press_due(ble: &BLEDevice, now: u32) {
    let due = with(|c| c.presser.due(now).map(|m| (m, c.devices.get(m).is_some_and(|d| d.random_addr)))).flatten();
    let Some((bot, random)) = due else { return };
    let how = switch::press(ble, bot, random);
    info!("bot {bot:02x?}: {how:?}");
    with(|c| {
        match how {
            Sent::Done => {
                c.ok = c.ok.wrapping_add(1);
                c.history.done(bot, What::Pressed, sys::uptime_s(), 0);
            }
            _ => c.failed = c.failed.wrapping_add(1),
        }
        c.presser.sent(how, sys::uptime_s());
    });
}

fn step(store: &Store, ble: &BLEDevice, held: &mut Held, app: &App) {
    let now = sys::uptime_s();
    let Some((act, holds)) = with(|c| {
        watch(&mut c.history, c.pulses.holds().iter());
        for d in c.devices.iter() {
            if let Some(p) = d.plug {
                c.history.seen(d.mac, p.on, d.value_s);
            }
        }
        (app.decide)(&c.devices, &mut Plugs::new(&mut c.pulses, &mut c.presser, &c.devices, &mut c.history), now);
        (c.pulses.due(|m| seen(&c.devices, m), now), c.pulses.holds())
    }) else {
        return;
    };
    if holds != *held {
        match store.set_held(&holds) {
            Ok(()) => *held = holds,
            Err(e) => {
                warn!("cannot store: {e}");
                // Do not turn on what we cannot remember to turn off. OFFs, and plugs already stored, go ahead
                with(|c| c.pulses.abandon_unless(held, now));
                if matches!(act, Some(Act::On(m)) if holds.contains(m) && !held.contains(m)) {
                    return;
                }
            }
        }
    }
    // Plugs come first: an OFF must not wait for a Bot
    let Some(act) = act else { return press_due(ble, now) };
    let (mac, on) = match act {
        Act::On(m) => (m, true),
        Act::Off(m) => (m, false),
    };
    let random = with(|c| c.devices.get(mac).is_some_and(|d| d.random_addr)).unwrap_or(false);
    let result = switch::send(ble, mac, random, on);
    match &result {
        Ok(()) => info!("plug {mac:02x?} {}", if on { "ON" } else { "OFF" }),
        Err(e) => warn!("plug {mac:02x?} {} failed: {e:#}", if on { "ON" } else { "OFF" }),
    }
    with(|c| {
        if result.is_ok() {
            c.ok = c.ok.wrapping_add(1);
            c.history.done(mac, if on { What::On } else { What::Off }, sys::uptime_s(), SETTLE_S);
        } else {
            c.failed = c.failed.wrapping_add(1);
        }
        c.pulses.sent(act, result.is_ok(), sys::uptime_s());
    });
}
