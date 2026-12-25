//! Heater: AWS (the main Lambda) decides. Once a minute this sends the room temperature and plug state, and operates
//! the plug as the reply says. The second app on the base (sbl_base).
//!
//! Safety is left to the base: an ON without a length is leased for 15 minutes and extended whenever AWS replies.
//! If we lose AWS we stop extending, so the base times it out.
mod aws;
mod state;

use std::sync::OnceLock;
use std::time::Duration;

use heater_core::follow::{Cmd, Follower};
use heater_core::wire::{Meter, PlugNow};
use log::{info, warn};
use sbl_base::{art, cloud, App, Reply, Setting, Store, Task, Why, MAX_DEVICES};
use sbl_core::adv::Kind;
use sbl_core::pulse::Seen;
use sbl_core::table::Table;
use sbl_core::{parse_mac, Mac};

static APP: App = App {
    // Read all settings here (on main's large stack), before ui gets to them
    init: |store: &Store| {
        art::load(store, Some("dots"));
        cloud::load(&SERVER);
        let _ = config();
    },
    decide: |_: &Table<MAX_DEVICES>, _: &mut sbl_base::Plugs, _: u32| {},
    status: state::status,
    page: include_bytes!(concat!(env!("OUT_DIR"), "/heater/page.html.gz")),
    scripts: &[
        ("/app.js", include_bytes!(concat!(env!("OUT_DIR"), "/heater/app.js.gz"))),
        ("/led.js", include_bytes!(concat!(env!("OUT_DIR"), "/heater/led.js.gz"))),
    ],
    routes: state::routes,
    handlers: state::HANDLERS,
    task: Some(Task { run, stack: 12 * 1024 }),
    settings: &SETTINGS,
    idle: Some(sbl_base::Idle { every_ms: 60, paint: state::picture, view: None }),
    button: Some(state::button),
    moved: Some(state::moved),
    choose: None,
    keeps: |m| CONFIG.get().is_some_and(|c| [c.meter, c.plug].contains(&Some(m))),
};

/// Under these keys the devices in use have them stored
const SERVER: cloud::Keys = cloud::Keys { url: "url", token: "token", legacy: true };

/// Can be changed on the page (/settings). Without a stored value, the build-time one (SBL_HEATER_* in local.env)
static SETTINGS: [Setting; 6] = [
    cloud::url_setting(
        &SERVER,
        option_env!("SBL_HEATER_URL"),
        "https:// で始まり /reading で終わる。変更するときは認証トークンも入れ直す",
        check_url,
    ),
    cloud::token_setting(&SERVER, option_env!("SBL_HEATER_TOKEN")),
    Setting {
        key: "meter",
        label: "温度計",
        hint: "見つけた温度計から選ぶ",
        secret: false,
        guards: None,
        max: 12,
        default: option_env!("SBL_HEATER_METER"),
        check: |v| parse_mac(v).map(|_| ()).ok_or("温度計の MAC の形が正しくありません"),
        legacy: Some("mac"),
        pick: Some(Kind::Meter),
    },
    Setting {
        key: "plug",
        label: "暖房のプラグ",
        hint: "ビルドのときに操作してよいと決めたプラグだけ選べる",
        secret: false,
        guards: None,
        max: 12,
        default: option_env!("SBL_HEATER_PLUG"),
        check: check_plug,
        legacy: Some("plug"),
        pick: Some(Kind::PlugMini),
    },
    cloud::ddns_setting(option_env!("SBL_HEATER_DDNS")),
    cloud::ddns_token_setting(option_env!("SBL_HEATER_DDNS_TOKEN")),
];

fn check_url(v: &str) -> Reply {
    if !v.ends_with("/reading") || !cloud::url_ok(v) {
        return Err("接続先URLは https://…/reading の形式で入力してください（空白や ? # は使えません）");
    }
    Ok(())
}

fn check_plug(v: &str) -> Reply {
    let mac = parse_mac(v).ok_or("プラグの MAC の形が正しくありません")?;
    if !sbl_base::allowed(mac) {
        return Err("このプラグは操作を許可されていません");
    }
    Ok(())
}

/// Values read from the settings at boot (a change restarts us)
pub struct Config {
    pub meter: Option<Mac>,
    pub plug: Option<Mac>,
}

static CONFIG: OnceLock<Config> = OnceLock::new();

pub fn config() -> &'static Config {
    CONFIG.get_or_init(|| Config {
        meter: sbl_base::setting("meter").as_deref().and_then(parse_mac),
        plug: sbl_base::setting("plug").as_deref().and_then(parse_mac),
    })
}

fn main() -> anyhow::Result<()> {
    sbl_base::run(&APP)
}

const SEND_EVERY_S: u32 = 60;
/// Wi-Fi is not up right after boot. Wait a little before the first send
const FIRST_SEND_S: u32 = 20;
const TICK: Duration = Duration::from_secs(2);
/// Do not send advertisements older than this
const FRESH_S: u32 = 300;

pub fn meter_mac() -> Option<Mac> {
    config().meter
}

pub fn plug_mac() -> Option<Mac> {
    config().plug
}

fn run() {
    let (Some(meter), Some(plug)) = (meter_mac(), plug_mac()) else {
        warn!("heater: the meter or plug is not set; doing nothing (choose them at /settings)");
        return;
    };
    if !sbl_base::allowed(plug) {
        warn!("heater: the plug is not in SBL_PLUGS and cannot be operated");
    }
    sbl_base::watch_this_task();
    let mut follow = Follower::new(plug);
    let mut seq = 0u32;
    let started = sbl_base::uptime_s();
    let mut next_send = started + FIRST_SEND_S;
    loop {
        sbl_base::feed();
        let now = sbl_base::uptime_s();
        let online = !sbl_base::in_setup();
        if let Some(home) = online.then(state::take_home_request).flatten() {
            let result = aws::set_home(home);
            state::home_result(home, &result);
            if let Ok(status) = &result {
                follow.reply(status.order.as_ref(), sbl_base::uptime_s());
            }
        }
        if online && now >= next_send {
            next_send = now + SEND_EVERY_S;
            seq = seq.wrapping_add(1);
            let plug_now = plug_now(plug, follow.done_id(), now);
            let result = aws::send_reading(meter, meter_now(meter, now).as_ref(), plug_now.as_ref(), seq, now);
            match &result {
                Ok(status) => follow.reply(status.order.as_ref(), sbl_base::uptime_s()),
                Err(e) => warn!("cannot send to AWS: {e:#}"),
            }
            state::sent(&result, seq);
            sbl_base::heap_line("after sending");
        }
        if let Some(v) = sbl_base::view(plug) {
            let seen = sbl_base::device(plug)
                .and_then(|d| d.plug.map(|p| Seen { on: p.on, at: d.value_s }));
            if let Some(cmd) = follow.tick(v.phase, seen, sbl_base::uptime_s()) {
                carry_out(&mut follow, plug, cmd);
            }
        }
        // DuckDNS comes after the plug order (which must not wait)
        if online {
            cloud::tell_ddns(started);
        }
        state::set_done(follow.done_id());
        sbl_base::note_stack();
        std::thread::sleep(TICK);
    }
}

fn carry_out(follow: &mut Follower, plug: Mac, cmd: Cmd) {
    info!("carrying out: {cmd:?}");
    match cmd {
        Cmd::Start(t) => follow.accepted(sbl_base::start(plug, t, Why::Rule)),
        Cmd::Off => follow.accepted(sbl_base::off(plug, Why::Rule)),
        Cmd::Extend(t) => {
            sbl_base::extend(plug, t);
        }
        Cmd::Set(t) => follow.accepted(sbl_base::set_left(plug, t)),
        // Name the plug, so as not to stop a different one
        Cmd::Stop => follow.accepted(sbl_base::off(plug, Why::Rule)),
    }
}

fn meter_now(mac: Mac, now: u32) -> Option<Meter> {
    let d = sbl_base::device(mac)?;
    let c = d.climate?;
    let age_s = now.saturating_sub(d.value_s);
    (age_s <= FRESH_S).then_some(Meter {
        deci_c: c.deci_c,
        humidity: c.humidity,
        battery: d.battery,
        rssi: d.rssi,
        age_s,
    })
}

fn plug_now(mac: Mac, done: i64, now: u32) -> Option<PlugNow> {
    let d = sbl_base::device(mac)?;
    let p = d.plug?;
    let age_s = now.saturating_sub(d.value_s);
    (age_s <= FRESH_S).then_some(PlugNow { mac, on: p.on, deci_w: p.deci_w, age_s, done })
}
