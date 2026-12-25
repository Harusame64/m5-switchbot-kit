//! Settings: items of the base (the device name) and of the app. The app only lists its items; the base stores, reads and shows them (/settings).
//!
//! - Values are stored in NVS as strings under `s.key`. Without a stored value, the item's `default` (e.g. from the build)
//! - Tokens (`secret`) are never shown. Saving them empty keeps the old value
//! - A few seconds after saving we restart with the new values (so the app only needs to read them at boot)
//! - The plugs that may be operated cannot be changed here (they stay as in the build-time `SBL_PLUGS`)
use std::fmt::Write as _;
use std::sync::OnceLock;

use esp_idf_svc::http::server::{EspHttpConnection, EspHttpServer, Request};
use esp_idf_svc::http::Method;
use esp_idf_svc::io::Write as _;
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs};
use log::{info, warn};
use sbl_core::adv::Kind;
use sbl_core::change::{self, Step};
use sbl_core::text::{host_name_ok, host_name_settable, json_str, parse_setting_line, parse_window, HOST_NAME_MAX};
use sbl_core::time_source::Source;

use crate::control::Store;
use crate::web::{change_sized, Reply};
use crate::{sys, App};

/// One setting
pub struct Setting {
    /// Up to 13 lowercase letters, digits or `_`
    pub key: &'static str,
    pub label: &'static str,
    /// Explanation shown under the item (may be empty)
    pub hint: &'static str,
    /// A secret. Its value is never shown
    pub secret: bool,
    /// Changing this value requires re-entering the named secret in the same save.
    /// For the address a token is sent to, so that nobody can redirect the token without knowing it
    pub guards: Option<&'static str>,
    /// Maximum length (bytes)
    pub max: usize,
    /// Value when nothing is stored
    pub default: Option<&'static str>,
    /// Checks a value (not called for empty ones). The Err text is shown on the page
    pub check: fn(&str) -> Reply,
    /// Key under which an earlier Arduino version stored this value. When replacing it with the Rust
    /// version, copied only into items with nothing stored (only with SBL_BORROW_ARDUINO at build time)
    pub legacy: Option<&'static str>,
    /// If the value is a device's MAC, its kind. The page then offers the devices found
    pub pick: Option<Kind>,
}

impl Setting {
    fn item(&self) -> change::Item<'static> {
        // An empty one, as from an empty variable at build time, is none
        let default = self.default.is_some_and(|d| !d.is_empty());
        change::Item { key: self.key, secret: self.secret, guards: self.guards, default }
    }
}

/// Number of settings handlers (/settings, GET and POST /api/settings)
pub const HANDLERS: usize = 3;
/// Delay between saving and restarting (to finish sending the reply)
const RESTART_AFTER_S: u32 = 3;
/// Body limit (all items are sent at once)
const MAX_BODY: usize = 1024;
/// Value limit. NVS strings are never longer than this
const MAX_VALUE: usize = 256;

/// Key and default of the device name. http://switchbot.local/
pub const HOST_KEY: &str = "host";
/// Default name. SBL_HOST changes it at build time (production is heater, keeping the Arduino version's http://heater.local/)
pub const DEFAULT_HOST: &str = match option_env!("SBL_HOST") {
    Some(h) if !h.is_empty() => h,
    _ => "switchbot",
};

/// Key of the address that this device should always have. Without one, the router decides
pub const ADDRESS_KEY: &str = "ip";

/// Key of the time zone, as in `sbl_core::zone`
pub const ZONE_KEY: &str = "zone";
/// The time zone before anybody chooses one
pub const DEFAULT_ZONE: &str = "Asia/Tokyo 540";
/// Key of where the time comes from, as in `sbl_core::time_source`
pub const TIME_KEY: &str = "ntp";
/// Key of the hours during which the LEDs are off
pub const NIGHT_KEY: &str = "night";
/// Key of the minutes without a touch after which the display goes off (only on devices which have one)
pub const SCREEN_KEY: &str = "screen";

/// Items of the base, present with every app
static BASE: &[Setting] = &[Setting {
    key: HOST_KEY,
    label: "この機器の名前",
    hint: "http://名前.local/ で開く。英小文字・数字・- で 27 文字まで。\
           同じ名前の機器が家に居れば、名乗る前に末尾を -2、-3 … と数え上げて空いた名前を選び、それを覚える",
    secret: false,
    guards: None,
    max: HOST_NAME_MAX,
    default: Some(DEFAULT_HOST),
    check: check_host,
    legacy: None,
    pick: None,
}, Setting {
    key: ADDRESS_KEY,
    label: "IP アドレスを固定する",
    hint: "192.168.1.50 の形。空なら、ルーターが決める。ほかの機器と重なる番号や、この Wi-Fi で使えない番号のときは、\
           ルーターが決めた番号で動く",
    secret: false,
    guards: None,
    max: 15,
    default: None,
    check: |v| crate::net::check_address(sbl_core::address::parse(v).ok_or("IP アドレスは 192.168.1.50 の形で入力してください")?),
    legacy: None,
    pick: None,
}, Setting {
    key: ZONE_KEY,
    label: "時刻の地域",
    hint: "日本は Asia/Tokyo 540（UTC との差を分で）。夏時間のある地域は、夏の差と、始まり・終わりを「月.第何週.曜日.分」で続けて書く。例: America/New_York -300 -240 3.2.0.120 11.1.0.120",
    secret: false,
    guards: None,
    max: 80,
    default: Some(DEFAULT_ZONE),
    check: |v| sbl_core::zone::Zone::parse(v).map(|_| ()).ok_or("地域の値が正しくありません"),
    legacy: None,
    pick: None,
}, Setting {
    key: TIME_KEY,
    label: "時刻の合わせ方",
    hint: "空なら、標準の時刻サーバーに問い合わせる。NTP サーバーの名前か IP アドレスを入れると、そこだけに問い合わせる。off なら、どこにも問い合わせない",
    secret: false,
    guards: None,
    max: sbl_core::time_source::NAME_MAX,
    default: None,
    check: |v| Source::parse(v).map(|_| ()).ok_or("時刻サーバーは、名前か IP アドレスだけを入力してください（例: 192.168.1.1）"),
    legacy: None,
    pick: None,
}, Setting {
    key: NIGHT_KEY,
    label: "夜は LED を消す",
    hint: "22:00-07:00 の形。off なら消さない。ボタンを押すと 10 秒だけ出す（時刻が合うまでは消さない）",
    secret: false,
    guards: None,
    max: 11,
    default: Some("22:00-07:00"),
    check: |v| (v == "off" || parse_window(v).is_some()).then_some(()).ok_or("時刻が正しくありません"),
    legacy: None,
    pick: None,
}, #[cfg(esp32s3)] Setting {
    key: SCREEN_KEY,
    label: "操作が無いとき画面を消すまでの分",
    hint: "1〜60。off なら消さない。画面の焼き付きを防ぐ。ボタンを押すと、また出る",
    secret: false,
    guards: None,
    max: 3,
    default: Some("5"),
    check: |v| sbl_core::screen::parse_rest(v).map(|_| ()).ok_or("画面を消すまでの時間は1〜60分にしてください"),
    legacy: None,
    pick: None,
}];

fn check_host(v: &str) -> Reply {
    if host_name_settable(v) {
        Ok(())
    } else {
        Err("本体の名前は半角英小文字・数字・- で27文字以内にしてください（先頭と末尾に - は使えません。末尾の「-数字」は4桁までです）")
    }
}

static ITEMS: OnceLock<(Vec<&'static Setting>, Store)> = OnceLock::new();

/// If an app's item is defined wrongly, none of the app's items are used (panicking here would restart us over and
/// over before a plug left ON is turned off). The app gets no defaults either. Items of the base remain
pub fn init(app: &App, store: &Store, nvs: &EspDefaultNvsPartition) {
    let mut items: Vec<&'static Setting> = BASE.iter().collect();
    let bad = app.settings.iter().enumerate().find(|(i, s)| {
        parse_setting_line(&format!("{}=", s.key)).is_none()
            || s.max > MAX_VALUE
            || app.settings[..*i].iter().chain(BASE).any(|t| t.key == s.key)
            || s.guards.is_some_and(|k| !app.settings.iter().any(|t| t.key == k && t.secret))
    });
    match bad {
        Some((_, s)) => warn!("setting {} is defined wrongly (key, length, duplicate or guard); the app's settings are not used", s.key),
        None => items.extend(app.settings),
    }
    import_arduino(&items, store, nvs);
    let _ = ITEMS.set((items, store.clone()));
}

/// Copies values saved by the Arduino version into items with nothing stored. Only reads the original (so it can be flashed back).
/// Values are never logged (some are secrets)
fn import_arduino(items: &[&'static Setting], store: &Store, nvs: &EspDefaultNvsPartition) {
    // An app that takes nothing must not mark it as done: the next one may want it
    if !crate::net::BORROW_ARDUINO || items.iter().all(|s| s.legacy.is_none()) {
        return;
    }
    // Copy only once (so that an item later cleared on the page is not filled again)
    const DONE: &str = "s.-arduino";
    let (mut theirs, mut mine) = ([0u8; MAX_VALUE + 1], [0u8; MAX_VALUE + 1]);
    if store.get_str(DONE, &mut mine).is_some() {
        return;
    }
    let Ok(old) = EspNvs::new(nvs.clone(), "gateway", false) else { return };
    let saved = |key: &str, buf: &mut [u8]| store.get_str(&nvs_key(key), buf).is_some();
    // The address and its token are copied as a pair. If either is stored, copy neither (never send a token elsewhere)
    let pair_saved = |s: &Setting, buf: &mut [u8]| {
        let partner = s.guards.or_else(|| items.iter().find(|g| g.guards == Some(s.key)).map(|g| g.key));
        partner.is_some_and(|k| saved(k, buf))
    };
    // Read and check everything first (whether to copy is decided once the pairs are complete)
    let mut ready: Vec<(&Setting, String)> = Vec::new();
    for s in items {
        let Some(key) = s.legacy else { continue };
        if saved(s.key, &mut mine) || pair_saved(s, &mut mine) {
            continue;
        }
        let v = match old.get_str(key, &mut theirs) {
            Ok(Some(v)) if !v.is_empty() => v,
            Ok(_) => continue,
            Err(e) => {
                warn!("cannot read setting {key} of the Arduino version: {e}");
                continue;
            }
        };
        // The Arduino version stored MACs as aa:bb:cc:dd:ee:ff (secrets are left untouched)
        let mac_like = !s.secret && v.len() == 17 && v.bytes().filter(|&b| b == b':').count() == 5;
        let v = if mac_like { v.replace(':', "") } else { v.to_owned() };
        if v.len() > s.max || (s.check)(&v).is_err() {
            warn!("setting {key} of the Arduino version is malformed; not copied");
            continue;
        }
        ready.push((s, v));
    }
    // Copy the address and token only if both are there. Store the token first and the address second,
    // and remove the token if the address cannot be stored (never leave half a pair)
    let has = |ready: &[(&Setting, String)], key: &str| ready.iter().any(|(s, _)| s.key == key);
    let partner = |s: &Setting| s.guards.or_else(|| items.iter().find(|g| g.guards == Some(s.key)).map(|g| g.key));
    let pairs_ok: Vec<bool> = ready.iter().map(|(s, _)| partner(s).is_none_or(|k| has(&ready, k))).collect();
    for ((s, _), ok) in ready.iter().zip(&pairs_ok) {
        if !ok {
            warn!("setting {} of the Arduino version lacks its pair; not copied", s.key);
        }
    }
    let mut ready: Vec<(&Setting, String)> = ready.into_iter().zip(pairs_ok).filter(|(_, ok)| *ok).map(|(r, _)| r).collect();
    ready.sort_by_key(|(s, _)| s.guards.is_some()); // addresses (the side with guards) last
    let mut failed: Vec<&str> = Vec::new();
    for (s, v) in &ready {
        if s.guards.is_some_and(|k| failed.contains(&k)) {
            warn!("the token was not copied, so address {} is not copied either", s.key);
            continue;
        }
        match store.set_str(&nvs_key(s.key), v) {
            Ok(()) => info!("copied setting {} of the Arduino version to {}", s.legacy.unwrap_or(""), s.key),
            Err(e) => {
                warn!("cannot copy setting {} of the Arduino version: {e}", s.key);
                failed.push(s.key);
                if let Some(secret) = s.guards {
                    let _ = store.remove(&nvs_key(secret));
                    warn!("the address was not copied, so token {secret} was removed again");
                }
            }
        }
    }
    if let Err(e) = store.set_str(DONE, "1") {
        warn!("cannot mark the Arduino settings as copied (they will be copied again at the next boot): {e}");
    }
}

/// When we were renamed (the name was taken), remembers the new name for the next boot too.
/// Not while a restart is pending (so as not to overwrite a name the user just saved)
pub fn remember_host(name: &str) {
    let Some((_, store)) = ITEMS.get() else { return };
    if sys::restart_pending() || get(HOST_KEY).as_deref() == Some(name) {
        return;
    }
    if !host_name_ok(name) {
        warn!("cannot remember name {name} (malformed)");
        return;
    }
    match store.set_str(&nvs_key(HOST_KEY), name) {
        Ok(()) => info!("remembered name {name}"),
        Err(e) => warn!("cannot remember name {name}: {e}"),
    }
}

/// There while [`TIME_KEY`] was changed by the last save
const TIME_CHANGED: &str = "s.-ntp";

/// Whether the source of the time was changed just before this start. True only once
pub fn time_source_changed() -> bool {
    let Some((_, store)) = ITEMS.get() else { return false };
    store.get_str(TIME_CHANGED, &mut [0; 4]).is_some() && store.remove(TIME_CHANGED).is_ok()
}

/// [`TIME_KEY`] as stored, empty if it is not. None if that cannot be read
pub fn time_source() -> Option<String> {
    let mut buf = [0; MAX_VALUE + 1];
    ITEMS.get()?.1.try_str(&nvs_key(TIME_KEY), &mut buf).ok().map(|v| v.unwrap_or_default().to_owned())
}

fn nvs_key(key: &str) -> String {
    format!("s.{key}")
}

/// A setting: the stored value, or `default`. None for unknown keys and empty values
pub fn get(key: &str) -> Option<String> {
    let (items, store) = ITEMS.get()?;
    let item = items.iter().find(|s| s.key == key)?;
    let mut buf = [0u8; MAX_VALUE + 1];
    let saved = store.get_str(&nvs_key(key), &mut buf).map(str::to_owned);
    saved.or_else(|| item.default.map(str::to_owned)).filter(|v| !v.is_empty())
}

pub fn routes(server: &mut EspHttpServer<'static>) -> anyhow::Result<()> {
    server.fn_handler("/settings", Method::Get, |req| -> anyhow::Result<()> {
        req.into_ok_response()?.write_all(include_bytes!("settings.html"))?;
        Ok(())
    })?;
    server.fn_handler("/api/settings", Method::Get, list)?;
    server.fn_handler("/api/settings", Method::Post, |req| change_sized::<MAX_BODY>(req, save))?;
    Ok(())
}

fn list(req: Request<&mut EspHttpConnection>) -> anyhow::Result<()> {
    let Some(req) = crate::web::read_allowed(req)? else { return Ok(()) };
    let Some((items, _)) = ITEMS.get() else {
        req.into_status_response(503)?;
        return Ok(());
    };
    let head = [("Content-Type", "application/json"), ("Cache-Control", "no-store")];
    let mut res = req.into_response(200, None, &head)?;
    // Sent item by item: all of it at once would need several KB, perhaps while HTTPS needs them
    let mut out = String::with_capacity(768);
    out.push_str(r#"{"items":["#);
    for (i, s) in items.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        write!(out, r#"{{"key":"{}","max":{},"label":"#, s.key, s.max)?;
        json_str(&mut out, s.label)?;
        out.push_str(r#","hint":"#);
        json_str(&mut out, s.hint)?;
        if let Some(k) = s.pick {
            write!(out, r#","pick":"{}""#, match k {
                Kind::Bot => "bot",
                Kind::Contact => "contact",
                Kind::Meter => "meter",
                Kind::PlugMini => "plug",
            })?;
        }
        let value = get(s.key);
        if s.secret {
            write!(out, r#","secret":true,"set":{}}}"#, value.is_some())?;
        } else {
            if let Some(d) = s.default {
                out.push_str(r#","default":"#);
                json_str(&mut out, d)?;
            }
            out.push_str(r#","value":"#);
            json_str(&mut out, value.as_deref().unwrap_or(""))?;
            out.push('}');
        }
        res.write_all(out.as_bytes())?;
        out.clear();
    }
    res.write_all(b"]}")?;
    Ok(())
}

/// The body has one `key=value` per line. Everything is checked before storing (a refusal changes nothing)
fn save(body: &str) -> Reply {
    let (items, store) = ITEMS.get().ok_or("準備中です")?;
    if sys::restart_pending() {
        return Err("再起動を待っています。少ししてから開き直してください");
    }
    let mut lines: Vec<(&'static Setting, &str)> = Vec::with_capacity(items.len());
    for line in body.lines().filter(|l| !l.is_empty()) {
        let (key, value) = parse_setting_line(line).ok_or("入力形式が正しくありません")?;
        let item = *items.iter().find(|s| s.key == key).ok_or("知らない項目があります")?;
        if lines.iter().any(|(s, _)| s.key == key) {
            return Err("同じ項目が2つあります");
        }
        if value.len() > item.max {
            return Err("長すぎる値があります");
        }
        if !value.is_empty() {
            (item.check)(value)?;
        }
        lines.push((item, value));
    }
    if lines.is_empty() {
        return Err("変更はありません");
    }
    // Changing an item guarded by a secret requires that secret as well
    let unguarded = lines.iter().any(|(s, v)| {
        // An empty value means the default. What is stored can also be empty, after a save that was cut short
        let new = Some(*v).filter(|v| !v.is_empty()).or(s.default).filter(|v| !v.is_empty());
        let changed = get(s.key).as_deref() != new;
        // Taking the address away is fine, if that means sending nowhere
        s.guards.is_some_and(|k| changed && !change::nowhere(&s.item(), v) && !lines.iter().any(|(l, v)| l.key == k && !v.is_empty()))
    });
    if unguarded {
        return Err("接続先URLを変更するときは、認証トークンも入力し直してください");
    }
    // If storing fails midway, put back the old values (never keep running half changed)
    if lines.iter().all(|(s, v)| s.secret && v.is_empty()) {
        return Err("変更はありません");
    }
    let new_time = lines.iter().any(|(s, v)| s.key == TIME_KEY && get(TIME_KEY).as_deref().unwrap_or("") != *v);
    let mut buf = [0u8; MAX_VALUE + 1];
    let plan: Vec<_> = lines.iter().map(|(s, v)| (s.item(), *v)).collect();
    let mut steps = Vec::with_capacity(plan.len() + 2);
    change::steps(&plan, |s| steps.push(s));
    let pair = |key: &str| items.iter().any(|s| (s.secret || s.guards.is_some()) && nvs_key(s.key) == key);
    let mut done: Vec<(String, Option<String>)> = Vec::with_capacity(steps.len());
    for step in steps {
        let key = nvs_key(step.key());
        let before = store.get_str(&key, &mut buf).map(str::to_owned);
        let result = match step {
            Step::Store(_, v) => store.set_str(&key, v),
            Step::Remove(_) => store.remove(&key),
        };
        done.push((key, before)); // also if it failed: it may have been stored all the same
        if let Err(e) = result {
            warn!("cannot store setting {}: {e}; restoring the old values", step.key());
            let done = done.iter().rev().map(|(key, before)| (key.as_str(), before));
            let restored = change::undo(done, pair, |key, before| {
                let undo = match before {
                    Some(v) => store.set_str(key, v),
                    None => store.remove(key),
                };
                undo.map_err(|e| warn!("cannot restore {key}: {e}")).is_ok()
            });
            return Err(if restored { "保存できませんでした（変更前の値のままです）" } else { "保存できませんでした。設定を開き直して、値を確認してください" });
        }
    }
    if new_time {
        // If this fails, the new one is only asked later
        let _ = store.set_str(TIME_CHANGED, "1");
    }
    info!("settings stored; restarting in {RESTART_AFTER_S} s");
    sys::restart_after(RESTART_AFTER_S);
    Ok(())
}
