//! The automations: one row per plug or Bot, set on the page. What a row says and when to act on it is in kit_core.
//! This is storage, page handlers, and the link to the base.
use std::fmt::Write as _;
use std::sync::{Mutex, MutexGuard, PoisonError};

use esp_idf_svc::http::server::EspHttpServer;
use esp_idf_svc::http::Method;
use kit_core::engine::{self, Bot, Cause, Do, Runs, State};
use kit_core::row::{Cond, Mode, Reading, Row, Rows, Sensor};
use kit_core::time::Moment;
use log::{info, warn};
use sbl_base::art::{self, Now};
use sbl_base::{change_sized, hex, Phase, Plugs, Reply, Store, Why, MAX_DEVICES};
use sbl_core::adv::Door;
use sbl_core::art::Scene;
use sbl_core::nearest::Nearest;
use sbl_core::pulse::OnTime;
use sbl_core::rule::{self, Rule};
use sbl_core::table::Table;
use sbl_core::{parse_mac, Mac};

/// NVS keys. `rule` is the single rule that came before; it is taken over once
const KEY_RULE: &str = "rule";
const KEY_ROWS: &str = "rows";
/// What has to survive a restart: which rows wait, which set times are settled
const KEY_RUNS: &str = "runs";
/// The time zone in which they were settled
const KEY_ZONE: &str = "runszone";
/// Number of extra page handlers
pub const HANDLERS: usize = 1;

struct Kit {
    rows: Rows,
    runs: Runs,
    /// The stored rows were not understood (written by a newer version?)
    unreadable: bool,
    store: Option<Store>,
    /// What is stored under KEY_RUNS
    stored: Vec<u8>,
    /// What rows that are gone had turned ON. Stored, too
    left: Vec<Left>,
}

struct Left {
    plug: Mac,
    why: Why,
    /// The base has begun to turn it OFF. Kept until the next time, when the base has stored that
    begun: bool,
}

impl Left {
    fn new(plug: Mac, why: Why) -> Self {
        Self { plug, why, begun: false }
    }
}

/// Taken while holding the state of the base (`decide`), so never call the base while holding this
static KIT: Mutex<Option<Kit>> = Mutex::new(None);

fn kit() -> MutexGuard<'static, Option<Kit>> {
    KIT.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Whether what this row operates is still chosen, and is what the row takes it for
fn usable(row: &Row) -> bool {
    if row.mode() == Mode::Press { sbl_base::bot_allowed(row.plug) } else { sbl_base::allowed(row.plug) }
}

fn rows() -> Rows {
    kit().as_ref().map_or(Rows::NONE, |k| k.rows)
}

impl Kit {
    /// Stores the runs if they changed
    fn save_runs(&mut self) -> bool {
        let (b, len) = self.runs.to_bytes();
        let left = self.left.iter().flat_map(|l| Runs::left_bytes(l.plug));
        let new: Vec<u8> = b[..len].iter().copied().chain(left).collect();
        if new == self.stored {
            return true;
        }
        let Some(store) = &self.store else { return false };
        match store.save_blob(KEY_RUNS, &new) {
            Ok(()) => self.stored = new,
            Err(e) => {
                warn!("cannot store the state of the automations: {e}");
                return false;
            }
        }
        true
    }
}

fn save_rows(store: &Store, rows: &Rows) -> anyhow::Result<()> {
    let (b, len) = rows.to_bytes();
    store.save_blob(KEY_ROWS, &b[..len])
}

/// The rule of the version before this one
fn old_rule(store: &Store) -> Option<Row> {
    let mut buf = [0; rule::BYTES];
    let r = Rule::from_bytes(store.blob(KEY_RULE, &mut buf)?)?;
    let cold = Cond::Climate { meter: r.meter(), humidity: false, above: false, limit: r.below_deci_c(), margin: 5 };
    let row = Row::new(r.enabled(), r.plug(), false, [Some(cold), None, None], Mode::For, r.on_min(), r.rest_min(), None, [None; 2], false)?;
    let mut rows = Rows::NONE;
    rows.set(row);
    // Off for the older version, or it would come back to life there after being deleted here
    let off = Rule::new(false, r.meter(), r.plug(), r.below_deci_c(), r.on_min(), r.rest_min())?;
    if let Err(e) = save_rows(store, &rows).and_then(|()| store.save_blob(KEY_RULE, &off.to_bytes())) {
        warn!("cannot take over the old rule: {e}");
    }
    Some(row)
}

/// Runs on the main thread, whose stack is nearly full while starting. So the buffers are on the heap, and it is not
/// made part of its caller
#[inline(never)]
pub fn load(store: &Store) {
    // Larger than needed, so that what a newer version wrote is seen as such
    let mut buf = vec![0; 512];
    let (mut rows, mut unreadable) = (Rows::NONE, false);
    match store.blob(KEY_ROWS, &mut buf).map(Rows::from_bytes) {
        Some(Some(r)) => rows = r,
        Some(None) => {
            warn!("cannot understand the stored automations");
            unreadable = true;
        }
        None => _ = old_rule(store).is_some_and(|r| rows.set(r)),
    }
    let mut buf = vec![0; 256];
    let stored = store.blob(KEY_RUNS, &mut buf);
    let mut runs = Runs::new(&rows, stored, sbl_base::uptime_s());
    let stored = stored.unwrap_or_default().to_vec();
    // If the rows cannot be read, we do not know that they are gone
    let left = Runs::left_on(&rows, &stored).filter(|_| !unreadable).map(|m| Left::new(m, Why::Restart)).collect();
    let zone = sbl_base::setting(sbl_base::ZONE_KEY).unwrap_or_default();
    let mut buf = vec![0; 96];
    // Older versions knew only Japan
    let other = store.blob(KEY_ZONE, &mut buf).unwrap_or(sbl_base::DEFAULT_ZONE.as_bytes()) != zone.as_bytes();
    if other {
        runs.other_zone();
    }
    let mut new = Kit { rows, runs, unreadable, store: Some(store.clone()), stored, left };
    // First what follows from it: if the power fails between the two, it is only done again
    if other && !unreadable && new.save_runs() {
        if let Err(e) = store.save_blob(KEY_ZONE, zone.as_bytes()) {
            warn!("cannot store the time zone of the automations: {e}");
        }
    }
    *kit() = Some(new);
}

fn moment() -> Option<Moment> {
    let now = sbl_base::clock_skipped(kit_core::row::LATE_MIN as u16);
    now.map(|(c, skipped)| Moment::new(c.year, c.month, c.day, c.minute_of_day()).after_skipping(skipped))
}

fn newly_limited(before: &Runs, runs: &Runs, mac: Mac, now: u32) -> bool {
    runs.state(mac, now) == State::Limited && before.state(mac, now) != State::Limited
}

/// Called while holding the state of the base
pub fn decide(devices: &Table<MAX_DEVICES>, plugs: &mut Plugs, now: u32) {
    let mut kit = kit();
    let Some(kit) = kit.as_mut() else { return };
    let clock = moment();
    let read = |m| {
        let d = devices.get(m)?;
        let age = now.saturating_sub(d.value_s);
        let sensor = d.contact.map(|c| Sensor {
            moved_s: c.motion_s,
            open: c.door != Door::Closed,
            door_s: d.door_ago(now).unwrap_or(0).saturating_sub(age),
            bright: c.bright,
        });
        Some(Reading { age, climate: d.climate, sensor })
    };
    let rows = kit.rows;
    for row in rows.iter() {
        let mac = row.plug;
        if !usable(row) {
            if kit.runs.let_go(mac) {
                kit.left.push(Left::new(mac, Why::Removed));
            }
            continue;
        }
        if row.mode() == Mode::Press {
            let bot = Bot { ready: plugs.bot_ready(mac, now), pressed: plugs.bot_pressed(mac), autos: plugs.bot_autos(mac, now) };
            let before = kit.runs;
            let go = kit.runs.press(row, bot, read, now, clock);
            // Stored before, as below. If that fails, the press is still to come
            let saved = kit.save_runs();
            if go && !saved {
                kit.runs = before;
            } else if go && plugs.press(mac, now) {
                info!("automation: press");
            } else if newly_limited(&before, &kit.runs, mac, now) {
                plugs.limited(mac, now);
            }
            continue;
        }
        let view = plugs.view(mac, now);
        let phase = match view.phase {
            Phase::Idle => engine::Phase::Idle,
            Phase::Starting(_) => engine::Phase::Starting,
            Phase::On(_) => engine::Phase::On,
            Phase::Stopping(_) => engine::Phase::Stopping,
        };
        let plug = engine::Plug {
            phase,
            left: view.left,
            on: plugs.is_on(mac, now),
            asked_off: plugs.asked_off(mac),
            ended_by_person: plugs.ended_by_person(mac),
            answered: plugs.answered(mac),
            room: plugs.has_room(mac) && plugs.rested(mac, now),
            ons: plugs.autos(mac, now),
        };
        let before = kit.runs;
        let what = kit.runs.step(row, plug, read, now, clock);
        // Before sending anything: a set time must not count twice if the power goes out now
        let saved = kit.save_runs();
        if !saved && matches!(what, Do::Start(_) | Do::Stay) {
            kit.runs = before; // still to come
            continue;
        }
        match what {
            Do::Nothing if newly_limited(&before, &kit.runs, mac, now) => plugs.limited(mac, now),
            Do::Nothing => {}
            Do::Start(secs) => {
                let on = OnTime::from_secs(secs);
                if on.is_some_and(|on| plugs.start(mac, on, now)) {
                    info!("automation: ON for {secs} s");
                } else {
                    kit.runs.refused(mac);
                }
            }
            Do::Stay => {
                if plugs.switch_on(mac, now) {
                    info!("automation: ON");
                } else {
                    kit.runs.refused(mac);
                }
            }
            Do::Extend(secs) => _ = OnTime::from_secs(secs).is_some_and(|on| plugs.extend(mac, on, now)),
            Do::Off => _ = plugs.off(mac, Why::Time, now),
            Do::OffByRule => {
                if plugs.off(mac, Why::Rule, now) {
                    info!("automation: OFF");
                }
            }
            Do::Drop => _ = plugs.off(mac, Why::Page, now),
        }
    }
    kit.left.retain(|l| !l.begun);
    kit.left.iter_mut().for_each(|l| l.begun = plugs.off(l.plug, l.why, now));
    if !kit.unreadable {
        kit.save_runs();
    }
}

fn hhmm(out: &mut String, m: u16) -> std::fmt::Result {
    write!(out, r#""{:02}:{:02}""#, m / 60, m % 60)
}

fn write_cond(out: &mut String, c: &Cond) -> std::fmt::Result {
    match c {
        Cond::Climate { meter, humidity, above, limit, margin } => {
            write!(out, r#"{{"t":"{}","d":""#, if *humidity { "hum" } else { "temp" })?;
            hex(out, *meter)?;
            write!(out, r#"","op":"{}","v":{limit},"m":{margin}}}"#, if *above { '>' } else { '<' })
        }
        Cond::At { times, days } => {
            out.push_str(r#"{"t":"at","at":["#);
            for (i, m) in times.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                hhmm(out, m)?;
            }
            write!(out, r#"],"days":{}}}"#, days.bits())
        }
        Cond::Sensor { sensor, is } => {
            let (name, minutes) = is.name();
            write!(out, r#"{{"t":"{name}","d":""#)?;
            hex(out, *sensor)?;
            write!(out, r#"","v":{}}}"#, minutes.unwrap_or(0))
        }
    }
}

fn write_conds<'a>(out: &mut String, conds: impl Iterator<Item = &'a Cond>) -> std::fmt::Result {
    for (i, c) in conds.enumerate() {
        if i > 0 {
            out.push(',');
        }
        write_cond(out, c)?;
    }
    Ok(())
}

pub fn status(out: &mut String) -> std::fmt::Result {
    let now = sbl_base::uptime_s();
    let Some((rows, runs, unreadable)) = kit().as_ref().map(|k| (k.rows, k.runs, k.unreadable)) else { return Ok(()) };
    write!(out, r#","rowsUnreadable":{unreadable},"rows":["#)?;
    for (i, r) in rows.iter().enumerate() {
        out.push_str(if i > 0 { r#",{"plug":""# } else { r#"{"plug":""# });
        hex(out, r.plug)?;
        let mode = match r.mode() {
            Mode::For => "for",
            Mode::While => "while",
            Mode::Stay => "stay",
            Mode::Press => "press",
        };
        write!(out, r#"","en":{},"any":{},"mode":"{mode}","on":{},"rest":{},"cap":{},"max":{}"#, r.enabled, r.any, r.on_min(), r.rest_min(), r.cap_h(), r.per_hour())?;
        if let Some(s) = r.span() {
            out.push_str(r#","win":["#);
            hhmm(out, s.from())?;
            out.push(',');
            hhmm(out, s.to())?;
            write!(out, ",{}]", s.days().bits())?;
        }
        out.push_str(r#","conds":["#);
        write_conds(out, r.conds())?;
        out.push_str(r#"],"off":["#);
        write_conds(out, r.off())?;
        let (state, left) = match runs.state(r.plug, now) {
            State::Ready => ("ready", 0),
            State::On => ("on", 0),
            State::Capped => ("capped", 0),
            State::Person => ("person", 0),
            State::Rest(left) => ("rest", left),
            State::Wait(Cause::Person) => ("wait", 0),
            State::Wait(Cause::Rule) => ("waitoff", 0),
            State::Past => ("past", 0),
            State::Limited => ("limited", 0),
        };
        write!(out, r#"],"offAll":{},"st":"{state}","restLeft":{left}}}"#, r.off_all())?;
    }
    out.push(']');
    Ok(())
}

pub fn routes(server: &mut EspHttpServer<'static>) -> anyhow::Result<()> {
    server.fn_handler("/api/rule", Method::Post, |req| change_sized::<384>(req, change_rows))?;
    Ok(())
}

/// A whole row (see [`Row::parse_form`]), `del=<plug>`, or `again=<plug>` (do not wait any longer)
fn change_rows(body: &str) -> Reply {
    const BAD: &str = "設定内容が正しくありません";
    if let Some(mac) = body.strip_prefix("again=") {
        let mac = parse_mac(mac).ok_or(BAD)?;
        if let Some(k) = kit().as_mut() {
            k.runs.again(mac);
        }
        sbl_base::wake();
        return Ok(());
    }
    let (new, plug) = match body.strip_prefix("del=") {
        Some(mac) => (None, parse_mac(mac).ok_or(BAD)?),
        None => {
            let row = Row::parse_form(body).ok_or(BAD)?;
            (Some(row), row.plug)
        }
    };
    if new.is_some_and(|r| !usable(&r)) {
        return Err("この機器は操作できません");
    }
    let clock = moment();
    {
        let mut kit = kit();
        let k = kit.as_mut().ok_or("準備中です")?;
        let mut rows = k.rows;
        match new {
            None => rows.keep(|r| r.plug != plug),
            Some(row) if rows.set(row) => {}
            Some(row) => {
                // Make room: devices that were taken out since
                rows.keep(usable);
                rows.set(row).then_some(()).ok_or("自動化は4つまでです")?;
            }
        }
        let store = k.store.as_ref().ok_or("準備中です")?;
        save_rows(store, &rows).map_err(|e| {
            warn!("cannot store the automations: {e}");
            "保存できませんでした"
        })?;
        if k.unreadable {
            // Now they are gone
            k.left = Runs::left_on(&Rows::NONE, &k.stored).map(|m| Left::new(m, Why::Page)).collect();
        }
        // Nothing would be left to end the ONs of those that are gone
        for r in k.rows.iter().filter(|r| rows.get(r.plug).is_none() && k.runs.is_mine(r.plug)) {
            k.left.push(Left::new(r.plug, Why::Page));
        }
        (k.rows, k.unreadable) = (rows, false);
        let now = sbl_base::uptime_s();
        k.runs.changed(&rows, plug, now, clock);
        // Deleted just before: the new row ends that ON
        if new.is_some() && k.left.iter().any(|l| l.plug == plug && !l.begun) {
            k.left.retain(|l| l.plug != plug);
            k.runs.take_over(plug, now);
        }
        k.save_runs();
    }
    // Nor may a press of the old one still go out
    sbl_base::cancel_press(plug);
    sbl_base::wake();
    Ok(())
}

/// The plug to operate on the first start
pub fn first_plug() -> Option<Mac> {
    rows().iter().find(|r| r.mode() != Mode::Press).map(|r| r.plug)
}

/// Called while holding the state of the base
pub fn keeps(mac: Mac) -> bool {
    kit().as_ref().is_some_and(|k| k.rows.iter().any(|r| r.uses(mac)))
}

/// The meter the pictures show: the first one that an automation in use looks at
fn main_meter() -> Option<Mac> {
    rows().iter().filter(|r| r.enabled).find_map(|r| r.meters().next())
}

/// The one the button operates: the first chosen plug
pub fn main_plug() -> Option<Mac> {
    sbl_base::chosen().find(|c| !c.bot).map(|c| c.mac)
}

/// Only for `now`, which takes it before the state of the base
static NEAREST: Mutex<Nearest> = Mutex::new(Nearest::new());

/// The meter to show: `meter`, that of an automation, or without one the nearest
fn shown_meter(meter: Option<Mac>, now: u32) -> Option<Mac> {
    let mut nearest = NEAREST.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(m) = meter {
        nearest.follow(m);
        return meter;
    }
    sbl_base::each_device(|d| {
        if d.climate.is_some() && !Scene::too_old(now.saturating_sub(d.value_s)) {
            nearest.hear(d.mac, d.rssi);
        }
    });
    nearest.pick(now)
}

/// What the LED pictures show
pub fn now() -> Now {
    let meter = main_meter();
    let plug = main_plug();
    let now = sbl_base::uptime_s();
    let shown = shown_meter(meter, now);
    let (mut room, mut other, mut devices) = (None, None, 0u8);
    let mut moved_s = None::<u32>;
    sbl_base::each_device(|d| {
        if let Some(t) = d.moved_ago(now) {
            moved_s = Some(moved_s.map_or(t, |m| m.min(t)));
        }
        devices = devices.saturating_add(1);
        let Some(climate) = d.climate.filter(|_| !Scene::too_old(now.saturating_sub(d.value_s))) else { return };
        if shown == Some(d.mac) {
            room = Some(climate);
        } else if other.is_none() {
            other = Some((climate.deci_c, climate.humidity));
        }
    });
    let (on, left, deci_w) = art::plug(plug);
    Now {
        on,
        left,
        deci_w,
        room,
        // Right after boot nothing has arrived yet
        lost: meter.is_some() && room.is_none() && Scene::too_old(now),
        other,
        devices,
        moved_s,
    }
}

/// Toggles a plug, for a press of the button.
/// ON is only sent (never timed out; for lights and such that may stay on). Does nothing while turning off
pub fn toggle(plug: Mac) {
    let done = match sbl_base::view(plug).map(|v| v.phase) {
        Some(Phase::Starting(_) | Phase::On(_)) => {
            info!("button: OFF");
            sbl_base::off(plug, Why::Button)
        }
        Some(Phase::Idle) => {
            // Turn it off even if the app or a hand turned it on rather than the base
            if sbl_base::device(plug).and_then(|d| d.plug).is_some_and(|p| p.on) {
                info!("button: OFF (was turned on elsewhere)");
                sbl_base::off(plug, Why::Button)
            } else {
                info!("button: ON");
                sbl_base::switch_on(plug, Why::Button)
            }
        }
        Some(Phase::Stopping(_)) | None => false,
    };
    if !done {
        warn!("button: cannot operate now");
    }
}
