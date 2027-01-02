//! Connection to a server of the user's own (AWS) over HTTPS: sending, how it went, and telling DuckDNS our address.
//! An app that wants it lists the settings below as its own, calls [`load`] at boot, and sends from its task (one thread
//! only; a request can take a while). What is sent, and what an answer means, is up to the app. Without an address
//! and a token nothing is ever sent.
use std::fmt::Write as _;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use anyhow::{bail, ensure, Context as _};
use esp_idf_svc::http::client::{Configuration, EspHttpConnection, FollowRedirectsPolicy};
use esp_idf_svc::handle::RawHandle;
use esp_idf_svc::http::Method;
use esp_idf_svc::timer::{EspTaskTimerService, EspTimer};
use esp_idf_svc::tls::X509;
use log::warn;
use sbl_core::ddns;

use crate::web::Reply;
use crate::{feed, setting, uptime_s, Setting};

const CA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/heater_ca.pem"));
/// Certificates for DuckDNS. For the real one, Amazon Root CA 1 and ISRG Root X1 (bench: root.pem of the fake AWS)
const DDNS_CA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/ddns_ca.pem"));
/// DuckDNS update address. The bench uses the fake server on the PC (SBL_HEATER_DDNS_URL at build time).
/// The real one works with Amazon Root CA 1, like AWS (confirmed with the Arduino version)
const DDNS_URL: &str = match option_env!("SBL_HEATER_DDNS_URL") {
    Some(u) => u,
    None => "https://www.duckdns.org/update",
};

/// From when the message is sent, the server has this long for its whole answer. Then only what is there already is still read.
/// With the 15 seconds that a read may be waiting at that moment, this ends well before the watchdog (60 seconds) does
const ANSWER_WITHIN: Duration = Duration::from_secs(25);

/// A reply is normally about 300 bytes
const MAX_REPLY: usize = 1024;

/// Under which keys an app keeps its address and token. Each app has its own: flashed over another one, it must not start
/// sending to the server of that one
pub struct Keys {
    pub url: &'static str,
    pub token: &'static str,
    /// Take them over from the Arduino version, which was a heater
    pub legacy: bool,
}

/// The settings. `default` is the value from the build; an app for everybody gives None
pub const fn token_setting(keys: &Keys, default: Option<&'static str>) -> Setting {
    Setting {
        key: keys.token,
        label: "認証トークン（X-Device-Token）",
        hint: "",
        secret: true,
        guards: None,
        max: 128,
        default,
        check: check_token,
        legacy: if keys.legacy { Some("token") } else { None },
        pick: None,
    }
}

/// `check`: what the app asks of an address, on top of [`check_url`]
pub const fn url_setting(keys: &Keys, default: Option<&'static str>, hint: &'static str, check: fn(&str) -> Reply) -> Setting {
    Setting {
        key: keys.url,
        label: "接続先URL（AWS）",
        hint,
        secret: false,
        guards: Some(keys.token),
        max: 200,
        default,
        check,
        legacy: if keys.legacy { Some("url") } else { None },
        pick: None,
    }
}

pub const fn ddns_setting(default: Option<&'static str>) -> Setting {
    Setting {
        key: "ddns",
        label: "DuckDNSのドメイン名",
        hint: ".duckdns.org の前だけ。AWS はこの名前が指す IP からの送信だけ受け付ける。空なら知らせない",
        secret: false,
        guards: None,
        max: ddns::DOMAIN_MAX,
        default,
        check: |v| if ddns::domain_ok(v) { Ok(()) } else { Err("DuckDNSのドメイン名は半角英小文字・数字・- だけで入力してください（.duckdns.org は不要です）") },
        legacy: Some("ddns"),
        pick: None,
    }
}

pub const fn ddns_token_setting(default: Option<&'static str>) -> Setting {
    Setting {
        key: "ddns_token",
        label: "DuckDNS のトークン",
        hint: "",
        secret: true,
        guards: None,
        max: ddns::TOKEN_MAX,
        default,
        check: |v| if ddns::token_ok(v) { Ok(()) } else { Err("DuckDNSのトークンは半角英数字と - だけで入力してください") },
        legacy: Some("ddns_t"),
        pick: None,
    }
}

/// `https://`, a host, and nothing that could turn it into another address. The Err text of the app is shown instead
pub fn url_ok(v: &str) -> bool {
    let host = v.strip_prefix("https://").and_then(|r| r.split('/').next()).unwrap_or("");
    !host.is_empty() && v.bytes().all(|b| b.is_ascii_graphic() && !b"?#\\".contains(&b))
}

fn check_token(v: &str) -> Reply {
    if !v.bytes().all(|b| b.is_ascii_graphic()) {
        return Err("認証トークンは半角英数字と記号だけで入力してください");
    }
    Ok(())
}

/// Read once at boot (a change of the settings restarts us)
struct Config {
    url: Option<String>,
    token: Option<String>,
    /// DuckDNS name and token. Reported only if both are set
    ddns: Option<(String, String)>,
}
static CONFIG: OnceLock<Config> = OnceLock::new();

fn config() -> &'static Config {
    static NONE: Config = Config { url: None, token: None, ddns: None };
    CONFIG.get().unwrap_or(&NONE)
}

/// Reads the settings. Call it in `init` of the app (on main's large stack). Before that nothing is sent
pub fn load(keys: &Keys) {
    let _ = CONFIG.set(Config {
        url: setting(keys.url),
        token: setting(keys.token),
        ddns: setting("ddns")
            .filter(|d| ddns::domain_ok(d))
            .zip(setting("ddns_token").filter(|t| ddns::token_ok(t))),
    });
}

/// The address to send to
pub fn url() -> anyhow::Result<&'static str> {
    let url = config().url.as_deref().context("the address is not set")?;
    ensure!(url.starts_with("https://"), "the address does not start with https:// (never send the token in plain text)");
    Ok(url)
}

/// How sending goes
struct Link {
    /// When the server last accepted (seconds since boot)
    ok_at: Option<u32>,
    ok: u32,
    failed: u32,
    /// What went wrong last, as a code. The page has the words for it
    error: Option<&'static str>,
    /// What the server answered last (HTTP). None if there was no answer
    code: Option<u16>,
    /// When DuckDNS was last told, and when it last accepted
    ddns_at: Option<u32>,
    ddns_ok_at: Option<u32>,
    ddns_failed: bool,
}
static LINK: Mutex<Link> =
    Mutex::new(Link { ok_at: None, ok: 0, failed: 0, error: None, code: None, ddns_at: None, ddns_ok_at: None, ddns_failed: false });

fn link() -> MutexGuard<'static, Link> {
    LINK.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Counts a regular message. Call it after each one
pub fn note<T>(result: &anyhow::Result<T>) {
    let mut l = link();
    match result {
        Ok(_) => {
            l.ok_at = Some(uptime_s());
            l.ok = l.ok.wrapping_add(1);
            l.error = None;
            l.code = Some(200);
        }
        Err(e) => {
            l.failed = l.failed.wrapping_add(1);
            let text = e.to_string();
            l.code = text.strip_prefix("HTTP ").and_then(|c| c.parse().ok());
            l.error = Some(if text.starts_with("HTTP 403") {
                "refused"
            } else if text.contains("is not set") {
                "config"
            } else if text.starts_with("HTTP") {
                "http"
            } else {
                "net"
            });
        }
    }
}

/// What the server answered to the last message (HTTP), if it did
pub fn code() -> Option<u16> {
    link().code
}

/// How many regular messages there have been, whatever came of them
pub fn sent() -> u32 {
    let l = link();
    l.ok.wrapping_add(l.failed)
}

/// Seconds since the server last accepted, or since boot
pub fn silent_s() -> u32 {
    let at = link().ok_at;
    uptime_s().saturating_sub(at.unwrap_or(0))
}

/// Fields for the page, each as `,"name":value`. The age of DuckDNS only once it was told: an app may have a name set and
/// yet not get that far, which is no reason to warn
pub fn status(out: &mut String) -> std::fmt::Result {
    let now = uptime_s();
    let l = link();
    write!(out, r#","ok":{},"failed":{}"#, l.ok, l.failed)?;
    if let Some(at) = l.ok_at {
        write!(out, r#","awsAge":{}"#, now.saturating_sub(at))?;
    }
    if let Some(e) = l.error {
        write!(out, r#","error":"{e}""#)?;
    }
    if let Some(c) = l.code {
        write!(out, r#","code":{c}"#)?;
    }
    if config().ddns.is_some() {
        write!(out, r#","ddnsOk":{}"#, l.ddns_ok_at.is_some() && !l.ddns_failed)?;
    }
    if l.ddns_at.is_some() {
        // Seconds since boot if nothing was ever accepted
        write!(out, r#","ddnsAge":{}"#, now.saturating_sub(l.ddns_ok_at.unwrap_or(0)))?;
    }
    Ok(())
}

/// Tells DuckDNS our address when it is time to. Sooner if the server refused us (our IP seems to have changed).
/// Call it often, while online. `started`: when the task began
pub fn tell_ddns(started: u32) {
    let Some((domain, token)) = config().ddns.as_ref() else { return };
    let now = uptime_s();
    {
        let mut l = link();
        if !ddns::due(l.ddns_at, started, now, l.error == Some("refused")) {
            return;
        }
        l.ddns_at = Some(now);
    }
    // The URL contains the token, so it is not logged
    let result = update_ddns(domain, token);
    match &result {
        Ok(true) => {}
        Ok(false) => warn!("DuckDNS refused (KO): wrong name or token"),
        Err(e) => warn!("cannot report to DuckDNS: {e:#}"),
    }
    let ok = matches!(result, Ok(true));
    let mut l = link();
    l.ddns_failed = !ok;
    if ok {
        l.ddns_ok_at = Some(uptime_s());
    }
}

/// Reports our home IP to DuckDNS. With ip= empty, DuckDNS uses the sender's IP.
/// True if DuckDNS accepted it, false if refused (KO). The URL contains the token, so it is kept out of errors
fn update_ddns(domain: &str, token: &str) -> anyhow::Result<bool> {
    feed();
    let mut url = String::with_capacity(DDNS_URL.len() + domain.len() + token.len() + 24);
    write!(url, "{DDNS_URL}?domains={domain}&token={token}&ip=")?;
    // Same thread as the plug orders, so give up early (5 seconds, like the Arduino version). Redirects are not followed
    anyhow::ensure!(DDNS_URL.starts_with("https://"), "the DuckDNS address is not https");
    let mut c = EspHttpConnection::new(&Configuration {
        server_certificate: Some(X509::pem_until_nul(DDNS_CA)),
        timeout: Some(Duration::from_secs(5)),
        follow_redirects_policy: FollowRedirectsPolicy::FollowNone,
        ..Default::default()
    })?;
    c.initiate_request(Method::Get, &url, &[])?;
    feed();
    c.initiate_response()?;
    feed();
    let code = c.status();
    if code != 200 {
        bail!("HTTP {code}");
    }
    let mut buf = [0u8; 64];
    let mut n = 0;
    while n < buf.len() {
        match c.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    Ok(ddns::reply_ok(&buf[..n]))
}

/// Sends JSON to `url` with the token. Ok if the server answered 200; what else it says does not matter and is not read
pub fn tell(url: &str, body: &str) -> anyhow::Result<()> {
    request(url, body).map(drop)
}

/// Sends JSON to `url` with the token, and has `read` make sense of the answer
pub fn post<T>(url: &str, body: &str, read: impl FnOnce(&str) -> Option<T>) -> anyhow::Result<T> {
    // Kept together: the parts of a tuple are dropped in order, but variables the other way round
    let mut both = request(url, body)?;
    let c = &mut both.1;
    let mut buf = [0u8; MAX_REPLY];
    let mut n = 0;
    loop {
        ensure!(n < buf.len(), "reply too long");
        match c.read(&mut buf[n..])? {
            0 => break,
            k => n += k,
        }
    }
    let text = std::str::from_utf8(&buf[..n]).context("unreadable reply")?;
    read(text).context("malformed reply")
}

/// The time limit of a single read does not help against a server that answers bit by bit. This ends such waiting. (Not if it even
/// sends a single TLS record bit by bit: those are read whole. Then the watchdog is left)
struct Hurry;
/// The connection that is waited for (see [`crate::sys::stop_waiting`]), or 0. One thread sends, so there is only one. It lives while
/// it is here and this is locked
static WAITING: Mutex<usize> = Mutex::new(0);
/// Made once and kept: one that is dropped while it goes off would take its own code away
static TIMER: Mutex<Option<EspTimer<'static>>> = Mutex::new(None);

fn waiting() -> MutexGuard<'static, usize> {
    WAITING.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Hurry {
    /// Without a timer (no memory for it) the message is sent all the same
    fn new(c: &EspHttpConnection) -> Self {
        let hurry = Self;
        if let Err(e) = Self::begin(c) {
            warn!("no time limit for the answer: {e:#}");
        }
        hurry
    }

    /// Apart from `new`, as dropping a `Hurry` locks the same
    fn begin(c: &EspHttpConnection) -> anyhow::Result<()> {
        let mut timer = TIMER.lock().unwrap_or_else(PoisonError::into_inner);
        if timer.is_none() {
            *timer = Some(EspTaskTimerService::new()?.timer(|| {
                let c = waiting();
                if *c != 0 {
                    crate::sys::stop_waiting(*c);
                }
            })?);
        }
        *waiting() = c.handle() as usize;
        if let Some(t) = &*timer {
            t.after(ANSWER_WITHIN)?;
        }
        Ok(())
    }
}

impl Drop for Hurry {
    fn drop(&mut self) {
        *waiting() = 0;
        if let Some(t) = &*TIMER.lock().unwrap_or_else(PoisonError::into_inner) {
            let _ = t.cancel();
        }
    }
}

/// Up to the 200 of the server. The first part must be dropped first: it points at the connection.
/// One request can take about 15 seconds per stage. Feeds the watchdog (60 seconds) at every stage
fn request(url: &str, body: &str) -> anyhow::Result<(Hurry, EspHttpConnection)> {
    feed();
    let token = config().token.as_deref().context("the token is not set")?;
    let mut c = EspHttpConnection::new(&Configuration {
        server_certificate: Some(X509::pem_until_nul(CA)),
        timeout: Some(Duration::from_secs(15)),
        ..Default::default()
    })?;
    let len = body.len().to_string();
    let head = [("Content-Type", "application/json"), ("X-Device-Token", token), ("Content-Length", &len)];
    c.initiate_request(Method::Post, url, &head)?;
    feed();
    let hurry = Hurry::new(&c);
    // Not `write_all`: it would try for ever if the line is dead and nothing can be written any more
    let mut rest = body.as_bytes();
    while !rest.is_empty() {
        match c.write(rest)? {
            0 => bail!("the server does not take the message"),
            n => rest = rest.get(n..).unwrap_or_default(),
        }
    }
    feed();
    c.initiate_response()?;
    feed();
    let code = c.status();
    if code != 200 {
        bail!("HTTP {code}");
    }
    Ok((hurry, c))
}
