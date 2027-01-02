//! Pages for the home network. Anyone may read. Changing requests need a custom header, so other sites cannot make them.
use std::fmt::Write as _;
use std::sync::atomic::Ordering::Relaxed;

use esp_idf_svc::http::server::{Configuration, EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::Write as _;
use log::warn;
use sbl_core::adv::Door;
use sbl_core::history::{Entry, Why};
use sbl_core::names::{Name, Refused};
use sbl_core::pulse::{OnTime, Phase};
use sbl_core::table::Device;
use sbl_core::text::{host_ok, json_str, parse_wifi};
use sbl_core::{parse_mac, Mac};

use crate::control::{self, Store, MAX_DEVICES};
use crate::net::{self, Trial};
use crate::{choose, switch, sys, App};

/// Answer of a page handler. The Err text is shown on the page as is
pub type Reply = Result<(), &'static str>;
const MAX_BODY: usize = 128;
const PAGE_TYPE: (&str, &str) = ("Content-Type", "text/html; charset=utf-8");

/// Number of handlers of the base (/, status, name, on, off, giveup, press, choose, botkey, log, clock). Settings handlers are extra
const BASE_HANDLERS: usize = 11;

fn server(page: &'static [u8], sockets: usize, handlers: usize, wildcard: bool) -> anyhow::Result<EspHttpServer<'static>> {
    let mut server = EspHttpServer::new(&Configuration {
        stack_size: 7168,
        max_sessions: 2,
        max_open_sockets: sockets,
        uri_match_wildcard: wildcard,
        max_uri_handlers: handlers,
        ..Default::default()
    })?;
    server.fn_handler("/", Method::Get, move |req| -> anyhow::Result<()> {
        let zipped = page.starts_with(&[0x1F, 0x8B]);
        // Always asked for again: it names the versions of the scripts
        let fresh = ("Cache-Control", "no-cache");
        let head: &[_] = if zipped { &[("Content-Encoding", "gzip"), PAGE_TYPE, fresh] } else { &[PAGE_TYPE, fresh] };
        req.into_response(200, None, head)?.write_all(page)?;
        Ok(())
    })?;
    Ok(server)
}

/// The page of setup mode
pub fn serve_setup() -> anyhow::Result<EspHttpServer<'static>> {
    let mut server = server(include_bytes!("setup.html"), 4, 6, true)?;
    server.fn_handler("/api/wifi", Method::Get, wifi_state)?;
    server.fn_handler("/api/wifi", Method::Post, |req| change(req, try_wifi))?;
    // Everything else leads here too, including the addresses phones use to check for internet access
    server.fn_handler("/*", Method::Get, |req| -> anyhow::Result<()> {
        let to = format!("http://{}/", net::SETUP_IP);
        req.into_response(302, None, &[("Location", &to), ("Cache-Control", "no-store")])?;
        Ok(())
    })?;
    Ok(server)
}

fn try_wifi(body: &str) -> Reply {
    let (ssid, pass) = parse_wifi(body).ok_or("名前かパスワードの形が正しくありません")?;
    net::setup(|s| {
        if !matches!(s.trial, Trial::Idle | Trial::Failed) {
            return Err("試しているところです");
        }
        s.trial = Trial::Asked(ssid.into(), pass.into());
        s.count += 1;
        s.touched = sys::uptime_s();
        Ok(())
    })
}

fn wifi_state(req: Request<&mut EspHttpConnection>) -> anyhow::Result<()> {
    let mut line = String::with_capacity(512);
    net::setup(|s| -> std::fmt::Result {
        line.push_str(r#"{"ssids":["#);
        for (i, (ssid, _)) in s.ssids.iter().enumerate() {
            if i > 0 {
                line.push(',');
            }
            json_str(&mut line, ssid)?;
        }
        let (state, ip) = match &s.trial {
            Trial::Idle => ("idle", ""),
            Trial::Asked(..) | Trial::Trying => ("trying", ""),
            Trial::Failed => ("failed", ""),
            Trial::Ok(ip) => ("ok", ip.as_str()),
        };
        let h = sys::heap();
        write!(line, r#"],"state":"{state}","n":{},"ip":"{ip}","heap":{},"heapMin":{},"maxBlock":{},"stack":{:?},"host":"#,
            s.count, h.free, h.min, h.largest, sys::stacks())
    })?;
    let host = crate::setting(crate::settings::HOST_KEY).unwrap_or_else(|| crate::settings::DEFAULT_HOST.into());
    json_str(&mut line, &host)?;
    let [.., a, b] = sys::own_mac();
    write!(line, r#","board":"{}","id":"{a:02X}:{b:02X}"}}"#, crate::board::MODEL)?;
    let head = [("Content-Type", "application/json"), ("Cache-Control", "no-store")];
    req.into_response(200, None, &head)?.write_all(line.as_bytes())?;
    Ok(())
}

pub fn serve(store: Store, app: &'static App) -> anyhow::Result<EspHttpServer<'static>> {
    // Handlers of the base first. Those of the app are exact matches only, so they cannot take over /api/off etc.
    let handlers = BASE_HANDLERS + crate::settings::HANDLERS + app.handlers + app.scripts.len();
    let mut server = server(app.page, 3, handlers, false)?;
    for (path, gz) in app.scripts {
        server.fn_handler(path, Method::Get, move |req| -> anyhow::Result<()> {
            let head = [
                ("Content-Type", "text/javascript; charset=utf-8"),
                ("Content-Encoding", "gzip"),
                ("Cache-Control", "max-age=31536000, immutable"),
            ];
            req.into_response(200, None, &head)?.write_all(gz)?;
            Ok(())
        })?;
    }
    let names = store.clone();
    server.fn_handler("/api/status", Method::Get, move |req| status(req, app))?;
    server.fn_handler("/api/name", Method::Post, move |req| change(req, |b| set_name(&names, b)))?;
    server.fn_handler("/api/on", Method::Post, |req| change(req, turn_on))?;
    server.fn_handler("/api/off", Method::Post, |req| {
        change(req, turn_off)
    })?;
    server.fn_handler("/api/giveup", Method::Post, |req| change(req, give_up))?;
    let choice = store.clone();
    server.fn_handler("/api/choose", Method::Post, move |req| change(req, |b| choose::set(&choice, b)))?;
    let keys = store.clone();
    server.fn_handler("/api/botkey", Method::Post, move |req| change(req, |b| choose::set_key(&keys, b)))?;
    server.fn_handler("/api/log", Method::Get, log)?;
    server.fn_handler("/api/press", Method::Post, |req| change(req, press))?;
    server.fn_handler("/api/clock", Method::Post, |req| change(req, crate::clock::set))?;
    crate::settings::routes(&mut server)?;
    (app.routes)(&mut server, &store)?;
    Ok(server)
}

/// A changing request. Checks the X-SBL header, passes the body (up to 128 bytes) to f, and returns its answer
pub fn change(req: Request<&mut EspHttpConnection>, f: impl FnOnce(&str) -> Reply) -> anyhow::Result<()> {
    change_sized::<MAX_BODY>(req, f)
}

/// Checks the name used to open a reading request (Host). Stops other names being pointed at us to read (DNS rebinding).
/// If refused, answers with 403 and returns None
pub(crate) fn read_allowed<'a, 'b>(
    req: Request<&'a mut EspHttpConnection<'b>>,
) -> anyhow::Result<Option<Request<&'a mut EspHttpConnection<'b>>>> {
    if req.header("Host").is_some_and(host_ok) {
        return Ok(Some(req));
    }
    req.into_status_response(403)?.write_all("アドレスか ○○.local で開いてください".as_bytes())?;
    Ok(None)
}

/// A changing request whose body `f` reads itself
pub fn change_raw(mut req: Request<&mut EspHttpConnection>, f: impl FnOnce(&mut Request<&mut EspHttpConnection>) -> Reply) -> anyhow::Result<()> {
    let result = may_change(&req).and_then(|()| f(&mut req));
    answer(req, result.map(|()| "ok"))
}

/// A changing request without a body, answered with the text that `f` gives
pub fn change_told(req: Request<&mut EspHttpConnection>, f: impl FnOnce() -> Result<String, &'static str>) -> anyhow::Result<()> {
    let result = may_change(&req).and_then(|()| f());
    answer(req, result.as_deref().map_err(|e| *e))
}

/// Only from our own page: others cannot add the header without asking us first
fn may_change(req: &Request<&mut EspHttpConnection>) -> Reply {
    if req.header("X-SBL") != Some("1") {
        Err("X-SBL ヘッダーがありません")
    } else if !req.header("Host").is_some_and(host_ok) {
        Err("アドレスか ○○.local で開いてください")
    } else {
        Ok(())
    }
}

fn answer(req: Request<&mut EspHttpConnection>, result: Result<&str, &'static str>) -> anyhow::Result<()> {
    sys::note_stack(sys::HTTP);
    let (code, text) = result.map_or_else(|e| (400, e), |t| (200, t));
    req.into_response(code, None, &[("Content-Type", "text/plain; charset=utf-8")])?.write_all(text.as_bytes())?;
    Ok(())
}

/// `change` with a chosen body limit (that much is taken from the stack, which is 7 KB for pages)
pub fn change_sized<const N: usize>(
    mut req: Request<&mut EspHttpConnection>,
    f: impl FnOnce(&str) -> Reply,
) -> anyhow::Result<()> {
    let mut buf = [0; N];
    let mut len = 0;
    let allowed = may_change(&req);
    let result = if allowed.is_err() {
        allowed
    } else {
        loop {
            if len == buf.len() {
                break Err("長すぎます");
            }
            match req.read(&mut buf[len..])? {
                0 => break std::str::from_utf8(&buf[..len]).map_err(|_| "読めません").and_then(f),
                n => len += n,
            }
        }
    };
    answer(req, result.map(|()| "ok"))
}

/// `mac=...&name=...` (the name as plain text; empty removes it)
fn set_name(store: &Store, body: &str) -> Reply {
    let parse = || {
        let (mac, name) = body.strip_prefix("mac=")?.split_once("&name=")?;
        Some((parse_mac(mac)?, name))
    };
    let (mac, name) = parse().ok_or("入力内容が正しくありません")?;
    let mut names = control::with(|c| c.names).ok_or("準備中です")?;
    names.set(mac, name).map_err(|e| match e {
        Refused::BadName => "名前が長すぎます（全角10文字まで）",
        Refused::Full => "名前を付けられるのは16台までです",
    })?;
    store.save_names(&names).map_err(|e| {
        warn!("cannot store the name: {e}");
        "保存できませんでした"
    })?;
    control::with(|c| c.names = names).ok_or("準備中です")
}

/// `plug=<mac>` for one plug, or nothing for all that we have to turn off
fn turn_off(body: &str) -> Reply {
    if body.is_empty() {
        return crate::stop(Why::Page).then_some(()).ok_or("準備中です");
    }
    let plug = body.strip_prefix("plug=").and_then(parse_mac).ok_or("入力内容が正しくありません")?;
    let held = control::with(|c| c.pulses.holds().contains(plug)).ok_or("準備中です")?;
    if !held && !choose::allowed(plug) {
        return Err("このプラグは操作できません");
    }
    crate::off(plug, Why::Page).then_some(()).ok_or("現在は操作できません")
}

/// `plug=<mac>&secs=<seconds>`; 0 = until someone turns it off (then we take no responsibility for it)
fn turn_on(body: &str) -> Reply {
    let parse = || {
        let (plug, secs) = body.strip_prefix("plug=")?.split_once("&secs=")?;
        let time = match secs {
            "0" => None,
            s => Some(OnTime::from_secs(s.parse().ok()?)?),
        };
        Some((parse_mac(plug)?, time))
    };
    let (plug, time) = parse().ok_or("入力内容が正しくありません")?;
    if !choose::allowed(plug) {
        return Err("このプラグは操作できません");
    }
    let started = match time {
        Some(t) => crate::start(plug, t, Why::Page),
        None => crate::switch_on(plug, Why::Page),
    };
    started.then_some(()).ok_or("動作中です")
}

/// What happened, the newest first
fn log(req: Request<&mut EspHttpConnection>) -> anyhow::Result<()> {
    let Some(req) = read_allowed(req)? else { return Ok(()) };
    let mut out = String::with_capacity(1536);
    out.push_str(r#"{"log":["#);
    let now = sys::uptime_s();
    control::with(|c| -> std::fmt::Result {
        for (i, e) in c.history.iter().enumerate() {
            out.push_str(if i > 0 { r#",{"mac":""# } else { r#"{"mac":""# });
            hex(&mut out, e.mac)?;
            write!(out, r#"","what":"{}","why":"{}","ago":{}}}"#, e.what.name(), e.why.name(), now.saturating_sub(e.at))?;
        }
        Ok(())
    })
    .transpose()?;
    out.push_str("]}");
    let head = [("Content-Type", "application/json"), ("Cache-Control", "no-store")];
    req.into_response(200, None, &head)?.write_all(out.as_bytes())?;
    sys::note_stack(sys::HTTP);
    Ok(())
}

/// Answers a reading request with the JSON that `make` gives
pub fn give_json(req: Request<&mut EspHttpConnection>, make: impl FnOnce() -> anyhow::Result<String>) -> anyhow::Result<()> {
    let Some(req) = read_allowed(req)? else { return Ok(()) };
    let out = make()?;
    let head = [("Content-Type", "application/json"), ("Cache-Control", "no-store")];
    req.into_response(200, None, &head)?.write_all(out.as_bytes())?;
    sys::note_stack(sys::HTTP);
    Ok(())
}

/// `plug=<mac>`: it was put away. Stops trying to turn it off
fn give_up(body: &str) -> Reply {
    let plug = body.strip_prefix("plug=").and_then(parse_mac).ok_or("入力内容が正しくありません")?;
    crate::give_up(plug).then_some(()).ok_or("現在は操作できません")
}

/// `bot=<mac>`: presses it once
fn press(body: &str) -> Reply {
    let bot = body.strip_prefix("bot=").and_then(parse_mac).ok_or("入力内容が正しくありません")?;
    control::press(bot, Why::Page)
}

fn status(req: Request<&mut EspHttpConnection>, app: &App) -> anyhow::Result<()> {
    let Some(req) = read_allowed(req)? else { return Ok(()) };
    let head = [("Content-Type", "application/json"), ("Cache-Control", "no-store")];
    let mut res = req.into_response(200, None, &head)?;
    let (h, now) = (sys::heap(), sys::uptime_s());
    let mut line = String::with_capacity(512);
    write!(
        line,
        r#"{{"uptime":{now},"reset":{},"heap":{},"heapMin":{},"maxBlock":{}"#,
        sys::reset_reason(),
        h.free,
        h.min,
        h.largest
    )?;
    if let Some(c) = sys::crash() {
        line.push_str(r#","crash":{"task":"#);
        json_str(&mut line, &c.task)?;
        line.push_str(r#","why":"#);
        json_str(&mut line, &c.why)?;
        line.push_str(r#","elf":"#);
        json_str(&mut line, &c.elf)?;
        write!(line, r#","cause":{},"address":"{:x}","damaged":{},"trace":["#, c.cause, c.address, c.damaged)?;
        for (i, at) in c.trace.iter().enumerate() {
            write!(line, r#"{}"{at:x}""#, if i > 0 { "," } else { "" })?;
        }
        line.push_str("]}");
    }
    if let (free, all @ 1..) = sys::psram() {
        write!(line, r#","psram":[{free},{all}]"#)?;
    }
    if let Some((id, name)) = crate::lcd::FOUND.get() {
        let lit = crate::lcd::LIT.load(std::sync::atomic::Ordering::Relaxed);
        write!(line, r#","display":"{name} {id:08x}","displayOn":{lit},"drawUs":{}"#, crate::lcd::TOOK_US.load(std::sync::atomic::Ordering::Relaxed))?;
    }
    if let Some(t) = sys::local_time() {
        write!(line, r#","time":"{t}""#)?;
    }
    crate::clock::status(&mut line)?;
    // Copy first, then write, so as not to hold the state while sending
    let mut list = [None; MAX_DEVICES];
    if let Some((refused, ok, failed, holds, unreadable, press)) = control::with(|c| {
        c.devices.iter().zip(&mut list).for_each(|(d, out)| {
            *out = Some((*d, c.names.get(d.mac), c.pulses.phase(d.mac), c.pulses.remaining(d.mac, now), c.history.last(d.mac).copied()));
        });
        (c.devices.refused, c.ok, c.failed, c.pulses.holds(), c.held_unreadable, c.presser.last())
    }) {
        write!(line, r#","refused":{refused},"ok":{ok},"failed":{failed}"#)?;
        (app.status)(&mut line)?;
        // The plugs we have to turn off. One that has not been heard is not among the devices
        line.push_str(r#","holds":["#);
        for (i, m) in holds.iter().enumerate() {
            if i > 0 {
                line.push(',');
            }
            line.push('"');
            hex(&mut line, m)?;
            line.push('"');
        }
        write!(line, r#"],"heldUnreadable":{unreadable}"#)?;
        if let Some(p) = press {
            line.push_str(r#","press":{"bot":""#);
            hex(&mut line, p.bot)?;
            write!(line, r#"","state":"{}","why":{},"ago":{}}}"#, p.state.name(), p.why, now.saturating_sub(p.at))?;
        }
    }
    choose::status(&mut line)?;
    line.push_str(r#","host":"#);
    json_str(&mut line, &crate::net::host())?;
    line.push_str(r#","mac":""#);
    hex(&mut line, sys::own_mac())?;
    write!(line, r#"","board":"{}","boot":{}"#, crate::board::MODEL, sys::boot_id())?;
    if let Some((lease, ip, how)) = crate::net::address() {
        write!(line, r#","ip":"{ip}","ipBy":"{}","ipAuto":"{}""#, how.name(), lease.ip)?;
    }
    line.push_str(r#","led":""#);
    crate::ui::write_sent(&mut line)?;
    line.push('"');
    write!(line, r#","stack":{:?}"#, sys::stacks())?;
    let (sensor, shakes, most) = (&crate::motion::STATE, &crate::motion::SHAKES, &crate::motion::MOST);
    write!(line, r#","motionSensor":{},"lifts":{},"shakes":{},"swings":{},"swingMg":{}"#, sensor.load(Relaxed), crate::motion::LIFTS.load(Relaxed), shakes.load(Relaxed), most[0].load(Relaxed), most[1].load(Relaxed))?;
    line.push_str(r#","devices":["#);
    for (i, (d, name, phase, left, last)) in list.iter().flatten().enumerate() {
        if i > 0 {
            line.push(',');
        }
        device_json(&mut line, d, name.as_ref(), now)?;
        let doing = match phase {
            Phase::Idle => None,
            Phase::Starting(_) => Some("starting"),
            Phase::On(_) => Some("on"),
            Phase::Stopping(_) => Some("stopping"),
        };
        if let Some(what) = doing {
            write!(line, r#","doing":"{what}""#)?;
        }
        if let Some(s) = left {
            write!(line, r#","left":{s}"#)?;
        }
        if let Some(Entry { at, what, why, .. }) = last {
            write!(line, r#","last":["{}","{}",{}]"#, what.name(), why.name(), now.saturating_sub(*at))?;
        }
        line.push('}');
        res.write_all(line.as_bytes())?;
        line.clear();
    }
    line.push_str("]}");
    res.write_all(line.as_bytes())?;
    sys::note_stack(sys::HTTP);
    Ok(())
}

/// Lowercase hex without separators
pub fn hex(out: &mut String, mac: Mac) -> std::fmt::Result {
    mac.iter().try_for_each(|b| write!(out, "{b:02x}"))
}

/// Leaves the object open
fn device_json(out: &mut String, d: &Device, name: Option<&Name>, now: u32) -> std::fmt::Result {
    out.push_str(r#"{"mac":""#);
    hex(out, d.mac)?;
    write!(out, r#"","model":"{}","rssi":{},"age":{}"#, d.model.label(), d.rssi, now.saturating_sub(d.value_s))?;
    if let Some(n) = name {
        out.push_str(r#","name":"#);
        json_str(out, n.as_str())?;
    }
    if let Some(b) = d.battery {
        write!(out, r#","battery":{b}"#)?;
    }
    if let Some(c) = d.climate {
        write!(out, r#","temp":{:.1},"hum":{}"#, f32::from(c.deci_c) / 10.0, c.humidity)?;
    }
    if let Some(p) = d.plug {
        let w = f32::from(p.deci_w) / 10.0;
        write!(out, r#","on":{},"watts":{w:.1},"ctl":{},"can":{}"#, p.on, choose::allowed(d.mac), switch::permitted(d.mac))?;
    }
    if let Some(b) = d.bot {
        let key = choose::key(d.mac).is_some();
        let mode = if b.switch_mode { "switch" } else { "press" };
        write!(out, r#","mode":"{mode}","locked":{},"hasKey":{key},"canPress":{},"can":{}"#, b.locked, b.pressable(key) && choose::bot_allowed(d.mac), !b.switch_mode && switch::bot_permitted(d.mac))?;
    }
    if let (Some(c), Some(moved), Some(door_s)) = (d.contact, d.moved_ago(now), d.door_ago(now)) {
        write!(out, r#","open":{},"doorS":{door_s},"moving":{},"movedS":{moved}"#, c.door != Door::Closed, c.moving)?;
        write!(out, r#","bright":{},"presses":{}"#, c.bright, c.presses)?;
    }
    Ok(())
}
