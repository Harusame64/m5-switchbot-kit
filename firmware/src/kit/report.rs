//! Tells the user's server (AWS) what the devices say and what happened, once a minute. Nothing comes back: the KIT decides.
//! Only devices that are chosen, named or used by an automation. The others may be the neighbours'.
use std::fmt::Write as _;
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use esp_idf_svc::http::server::EspHttpServer;
use esp_idf_svc::http::Method;
use kit_core::report::{self, EVERY_S, FIRST_S};
use log::{info, warn};
use sbl_base::{change_numbered, cloud, give_json, Reply, Setting};
use sbl_core::Mac;

/// Not the heater's: see [`cloud::Keys`]
pub const KEYS: cloud::Keys = cloud::Keys { url: "srv", token: "srv_token", legacy: false };

pub static SETTINGS: [Setting; 2] = [
    cloud::url_setting(&KEYS, None, "https:// で始まるURL。空なら何も送らない", check_url),
    cloud::token_setting(&KEYS, None),
];

fn check_url(v: &str) -> Reply {
    cloud::url_ok(v).then_some(()).ok_or("接続先URLは https:// で始まる形式で入力してください（空白や「?」「#」は使えません）")
}

const TICK: Duration = Duration::from_secs(2);

/// Number of the last message, and of the last log entry the server has
static SEQ: AtomicU32 = AtomicU32::new(0);
static TOLD: AtomicU32 = AtomicU32::new(0);
/// Number of the last time somebody wanted a message to be sent now
static WANTED: AtomicU32 = AtomicU32::new(0);
/// The last message sent for that. Kept apart from how it goes in general: a regular message may follow before anybody looks
struct Try {
    /// It was sent after this one had been asked for, so it answers all up to it
    number: u32,
    ms: u32,
    /// What the server answered (HTTP; 0 = nothing)
    code: u16,
}
static TRY: Mutex<Try> = Mutex::new(Try { number: 0, ms: 0, code: 0 });

fn last_try() -> MutexGuard<'static, Try> {
    TRY.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Number of extra page handlers
pub const HANDLERS: usize = 2;

pub fn routes(server: &mut EspHttpServer<'static>) -> anyhow::Result<()> {
    // What would be sent next, also before there is an address. The token is not part of the message
    server.fn_handler("/api/message", Method::Get, |req| {
        give_json(req, || Ok(message(SEQ.load(Relaxed).wrapping_add(1), TOLD.load(Relaxed), sbl_base::uptime_s())?.0))
    })?;
    server.fn_handler("/api/try", Method::Post, |req| change_numbered(req, try_now))?;
    Ok(())
}

/// The task sends it: a page has too little stack for TLS, and must not wait for a server. The number tells the page which result is its own
fn try_now() -> Result<u32, &'static str> {
    cloud::url().map_err(|_| "接続先URLが未設定です")?;
    Ok(WANTED.fetch_add(1, Relaxed) + 1)
}

/// Ends at once if there is nowhere to send to, which gives its memory back (a change of the settings restarts us)
pub fn run() {
    let Ok(url) = cloud::url() else { return };
    info!("telling the server once a minute");
    sbl_base::watch_this_task();
    let mut next = sbl_base::uptime_s() + FIRST_S;
    loop {
        sbl_base::feed();
        let now = sbl_base::uptime_s();
        // Before sending: who asks from now on gets a message of their own
        let wanted = WANTED.load(Relaxed);
        let asked = wanted != last_try().number;
        if (asked || now >= next) && !sbl_base::in_setup() {
            next = now + EVERY_S;
            let started = sbl_base::uptime_ms();
            let seq = SEQ.load(Relaxed).wrapping_add(1);
            SEQ.store(seq, Relaxed);
            let result = message(seq, TOLD.load(Relaxed), now)
                .and_then(|(body, last)| cloud::tell(url, &body).map(|()| last));
            match &result {
                Ok(last) => TOLD.store(*last, Relaxed),
                Err(e) => warn!("cannot tell the server: {e:#}"),
            }
            cloud::note(&result);
            if asked {
                *last_try() = Try { number: wanted, ms: sbl_base::uptime_ms().wrapping_sub(started), code: cloud::code().unwrap_or(0) };
            }
            sbl_base::heap_line("after sending");
        }
        sbl_base::note_stack();
        std::thread::sleep(TICK);
    }
}

/// The message, and the number of the last log entry in it
fn message(seq: u32, told: u32, now: u32) -> anyhow::Result<(String, u32)> {
    let mut out = String::with_capacity(1536);
    report::head(&mut out, &sbl_base::host(), now, seq)?;
    let (mut comma, mut done) = ("", Ok(()));
    out.push_str(r#","devices":["#);
    // Whose log entries are told, too. One that was removed in the meantime is no longer among them
    let mut ours: Vec<Mac> = sbl_base::chosen().map(|c| c.mac).collect();
    sbl_base::each_named(|d, name| {
        if done.is_ok() && (name.is_some() || ours.contains(&d.mac) || super::condition::keeps(d.mac)) {
            if !ours.contains(&d.mac) {
                ours.push(d.mac);
            }
            out.push_str(comma);
            comma = ",";
            done = report::device(&mut out, d, name, now);
        }
    });
    done?;
    out.push_str(r#"],"log":["#);
    (comma, done) = ("", Ok(()));
    let mut last = told;
    sbl_base::each_event(|n, e| {
        if done.is_ok() && n > told {
            last = last.max(n);
            if !ours.contains(&e.mac) {
                return;
            }
            out.push_str(comma);
            comma = ",";
            done = report::event(&mut out, e, now);
        }
    });
    done?;
    out.push_str("]}");
    Ok((out, last))
}

pub fn status(out: &mut String) -> std::fmt::Result {
    if cloud::url().is_ok() {
        let Try { number, ms, code } = *last_try();
        write!(out, r#","cloud":{{"on":true,"tries":{number},"tryMs":{ms},"tryCode":{code}"#)?;
        cloud::status(out)?;
        out.push('}');
    }
    Ok(())
}
