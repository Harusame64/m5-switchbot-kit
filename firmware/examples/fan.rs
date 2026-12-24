//! An example of an app of your own, in one file: turns a fan ON while a room is too warm. See docs/customizing.md.
//!
//! The base does the rest: Wi-Fi, reading the meter, switching the plug and turning it OFF again, storing the settings
//! and the page for them (/settings).
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::OnceLock;

use sbl_base::{setting, App, Reply, Setting};
use sbl_core::adv::Kind;
use sbl_core::pulse::{OnTime, Phase};
use sbl_core::{parse_mac, Mac};

static APP: App = App {
    init: |_| _ = CONFIG.set(Config::read()),
    decide,
    status: |out| {
        // Read by fan.html
        use std::fmt::Write as _;
        let limit = CONFIG.get().and_then(Option::as_ref).map_or(0, |c| c.limit);
        write!(out, r#","limit":{limit}"#)
    },
    page: include_bytes!("fan.html"),
    scripts: &[],
    routes: |_, _| Ok(()),
    handlers: 0,
    settings: &SETTINGS,
    // These two keep their places in the table, however many devices there are around
    keeps: |mac| CONFIG.get().and_then(Option::as_ref).is_some_and(|c| c.meter == mac || c.plug == mac),
    task: None,
    choose: None,
    idle: None,
    button: None,
    moved: None,
};

fn main() -> anyhow::Result<()> {
    sbl_base::run(&APP)
}

/// Saving restarts the device, so reading them once is enough
static CONFIG: OnceLock<Option<Config>> = OnceLock::new();

struct Config {
    meter: Mac,
    plug: Mac,
    /// 0.1 °C
    limit: i16,
}

impl Config {
    /// None until the meter and the plug are chosen
    fn read() -> Option<Self> {
        let mac = |key| parse_mac(&setting(key)?);
        Some(Self { meter: mac("meter")?, plug: mac("plug")?, limit: setting("limit")?.parse::<i16>().ok()? * 10 })
    }
}

const NONE: Setting = Setting {
    key: "", label: "", hint: "", secret: false, guards: None, max: 12, default: None, check: |_| Ok(()), legacy: None, pick: None,
};

static SETTINGS: [Setting; 3] = [
    Setting { key: "meter", label: "Meter", check: check_mac, pick: Some(Kind::Meter), ..NONE },
    Setting { key: "plug", label: "Plug of the fan", check: check_plug, pick: Some(Kind::PlugMini), ..NONE },
    Setting { key: "limit", label: "On above (°C)", max: 2, default: Some("28"), check: check_limit, ..NONE },
];

fn check_mac(v: &str) -> Reply {
    parse_mac(v).map(|_| ()).ok_or("Not a MAC address")
}

fn check_plug(v: &str) -> Reply {
    // Only what SBL_PLUGS permits. The base would refuse any other
    parse_mac(v).filter(|&m| sbl_base::allowed(m)).map(|_| ()).ok_or("This plug may not be operated")
}

fn check_limit(v: &str) -> Reply {
    v.parse().is_ok_and(|t: i16| (10..=40).contains(&t)).then_some(()).ok_or("10 to 40")
}

/// Each ON is for ten minutes and extended while the room is warm. If this stops working, the fan goes OFF by itself
const TEN_MINUTES: Option<OnTime> = OnTime::from_secs(600);
/// Never act on a temperature older than this
const FRESH_S: u32 = 120;
/// Goes on until this much below the limit (0.1 °C). Without it the fan would go ON and OFF near the limit
const MARGIN: i16 = 5;

/// The ON under way is one of ours, not one that a person asked for on the page
static OURS: AtomicBool = AtomicBool::new(false);
/// A person switched the fan by hand, in the SwitchBot app or on the page. Then it is theirs until the room has been cool.
/// Not stored, so a restart forgets it. The KIT stores it: see `Runs` in kit_core/src/engine.rs
static HANDS_OFF: AtomicBool = AtomicBool::new(false);

/// Called about every two seconds. No waiting, no calls of `sbl_base::...` that change something: only `plugs`
fn decide(devices: &sbl_core::table::Table<{ sbl_base::MAX_DEVICES }>, plugs: &mut sbl_base::Plugs, now: u32) {
    let (Some(Some(c)), Some(time)) = (CONFIG.get(), TEN_MINUTES) else { return };
    let by_person = match plugs.view(c.plug, now).phase {
        // Our ON is over, or the fan is ON and it was not us
        Phase::Idle => {
            let ours = OURS.swap(false, Relaxed);
            ours && plugs.ended_by_person(c.plug) || plugs.is_on(c.plug, now) == Some(true)
        }
        // "Turn off" on the page, or the button
        Phase::Stopping(_) => plugs.asked_off(c.plug),
        // Under way, but not asked for by us: a person did, on the page
        _ => !OURS.load(Relaxed),
    };
    if by_person {
        HANDS_OFF.store(true, Relaxed);
    }

    let fresh = devices.get(c.meter).filter(|d| now.saturating_sub(d.value_s) <= FRESH_S);
    let Some(room) = fresh.and_then(|d| d.climate) else { return };
    if room.deci_c <= c.limit - MARGIN {
        HANDS_OFF.store(false, Relaxed);
    } else if OURS.load(Relaxed) {
        if plugs.view(c.plug, now).left.is_some_and(|s| s < 300) {
            plugs.extend(c.plug, time, now);
        }
    } else if room.deci_c > c.limit && !HANDS_OFF.load(Relaxed) && plugs.start(c.plug, time, now) {
        // `start` refuses unless the plug is known to be OFF
        OURS.store(true, Relaxed);
    }
}
