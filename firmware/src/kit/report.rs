//! Tells the user's server (AWS) what the devices say and what happened, once a minute. Nothing comes back: the KIT decides.
//! Only devices that are chosen, named or used by an automation. The others may be the neighbours'.
use std::time::Duration;

use kit_core::report::{self, EVERY_S, FIRST_S};
use log::{info, warn};
use sbl_base::{cloud, Reply, Setting};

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

/// Ends at once if there is nowhere to send to, which gives its memory back (a change of the settings restarts us)
pub fn run() {
    let Ok(url) = cloud::url() else { return };
    info!("telling the server once a minute");
    sbl_base::watch_this_task();
    // `told`: number of the last log entry the server has
    let (mut next, mut seq, mut told) = (sbl_base::uptime_s() + FIRST_S, 0u32, 0);
    loop {
        sbl_base::feed();
        let now = sbl_base::uptime_s();
        if now >= next && !sbl_base::in_setup() {
            next = now + EVERY_S;
            seq = seq.wrapping_add(1);
            let result = message(seq, told, now)
                .and_then(|(body, last)| cloud::tell(url, &body).map(|()| last));
            match &result {
                Ok(last) => told = *last,
                Err(e) => warn!("cannot tell the server: {e:#}"),
            }
            cloud::note(&result);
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
    let chosen: Vec<_> = sbl_base::chosen().map(|c| c.mac).collect();
    sbl_base::each_named(|d, name| {
        if done.is_ok() && (name.is_some() || chosen.contains(&d.mac) || super::condition::keeps(d.mac)) {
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
        out.push_str(r#","cloud":{"on":true"#);
        cloud::status(out)?;
        out.push('}');
    }
    Ok(())
}
