//! The time of day: asks a server for it, or lets the page set it. Which server and when is decided in `sbl_core`.
use std::fmt::Write as _;
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::{Duration, Instant};

use log::{info, warn};
use sbl_core::asking::{Asking, Clock, Got, SoFar};
use sbl_core::sntp::{self, Reply};
use sbl_core::time_source::Source;

use crate::{settings, sys, web};

/// Asked in turn until one of them answers. Those who run them allow products to use them by default (see their FAQs).
/// Do not add pool.ntp.org: that takes a name of its own for each product (https://www.ntppool.org/vendors.html)
const TIME_SERVERS: [&str; 2] = ["time.google.com", "ntp.nict.jp"];

/// How long to wait for an answer
const TIME_ANSWER: Duration = Duration::from_secs(5);

/// For the page. Also locked while the clock is set, so that a server and the page do not do that at once
static SO_FAR: Mutex<SoFar> = Mutex::new(SoFar { asked: 0, answered_at: None, failed: 0, servers: 0 });
/// The clock was set on the page, and no server has answered since
static BY_HAND: AtomicBool = AtomicBool::new(false);

/// As stored at boot: a change restarts us. If it cannot be read or makes no sense, nobody is asked, or it might be one that is
/// not wanted
fn source() -> Source<'static> {
    static CHOSEN: OnceLock<Option<String>> = OnceLock::new();
    let chosen = CHOSEN.get_or_init(settings::time_source).as_deref();
    chosen.and_then(Source::parse).unwrap_or(Source::Nobody)
}

fn so_far() -> MutexGuard<'static, SoFar> {
    SO_FAR.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Asks for the time while Wi-Fi is connected
pub enum Asker {
    Ours(Asking<{ TIME_SERVERS.len() }>),
    Theirs(Asking<1>, &'static str),
    Nobody,
}

impl Asker {
    #[inline(never)] // its buffers would stay on the stack of the caller, which never returns
    pub fn new() -> Self {
        let chosen = settings::time_source_changed();
        let clock = match sys::local_time() {
            Some(_) if chosen => Clock::Chosen,
            Some(_) => Clock::Kept,
            None if sys::crashed() => Clock::Crashed,
            None => Clock::Lost,
        };
        let (now, random) = (sys::uptime_s(), sys::random());
        match source() {
            Source::Ours => Self::Ours(Asking::new(now, clock, random)),
            Source::Theirs(server) => Self::Theirs(Asking::new(now, clock, random), server),
            Source::Nobody => Self::Nobody,
        }
    }

    /// Call every few seconds. Asks if it is time to
    #[inline(never)]
    pub fn check(&mut self) {
        match self {
            Self::Ours(asking) => check(asking, &TIME_SERVERS),
            Self::Theirs(asking, server) => check(asking, &[server]),
            Self::Nobody => {}
        }
    }
}

/// No mutex is held while waiting
fn check<const N: usize>(asking: &mut Asking<N>, servers: &[&str; N]) {
    let Some(i) = asking.due(sys::uptime_s()) else { return };
    let server = servers[i];
    info!("asking {server} for the time");
    let answer = ask(server);
    let mut sofar = so_far();
    let got = match answer {
        Ok(Reply::Time(utc)) => {
            sys::set_clock(utc);
            BY_HAND.store(false, Relaxed);
            Got::Time
        }
        Ok(Reply::Refused) => {
            warn!("{server} does not want to be asked");
            Got::Refused
        }
        Ok(Reply::Useless) => Got::Nothing,
        Err(e) => {
            warn!("no time from {server}: {e}");
            Got::Nothing
        }
    };
    // Finding the name can take a while, too. The next question counts from here
    asking.got(sys::uptime_s(), sys::local_time().is_some(), got);
    *sofar = asking.so_far;
}

/// One packet there and one back. What is not an answer to it does not end the wait
fn ask(server: &str) -> std::io::Result<Reply> {
    let socket = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0))?;
    socket.connect((server, sntp::PORT))?;
    let mark = u64::from(sys::random()) << 32 | u64::from(sys::random());
    socket.send(&sntp::question(mark))?;
    let (sent, mut buf) = (Instant::now(), [0; 128]);
    loop {
        let left = TIME_ANSWER.saturating_sub(sent.elapsed());
        if left < Duration::from_millis(10) {
            return Ok(Reply::Useless);
        }
        socket.set_read_timeout(Some(left))?;
        let n = socket.recv(&mut buf)?;
        match sntp::reply(&buf[..n], mark) {
            Reply::Useless => {}
            Reply::Refused => return Ok(Reply::Refused),
            Reply::Time(utc) => return Ok(Reply::Time(utc + sent.elapsed().as_micros() as i64 / 2)),
        }
    }
}

/// `utc=<seconds since 1970>`: sets the clock by that of the browser. Nothing is stored
pub fn set(body: &str) -> web::Reply {
    let utc = body.strip_prefix("utc=").and_then(|v| v.parse().ok()).filter(|&v| sntp::possible(v)).ok_or("時刻が正しくありません")?;
    let sofar = so_far();
    if !source().settable(sofar.state(sys::local_time().is_some())) {
        return Err("時刻は、時刻サーバーに合わせています");
    }
    info!("the clock is set on the page");
    sys::set_clock(utc * 1_000_000);
    BY_HAND.store(true, Relaxed);
    Ok(())
}

/// `clock` in /api/status
pub fn status(out: &mut String) -> std::fmt::Result {
    let (set, sofar) = (sys::local_time().is_some(), *so_far());
    let (from, state) = (source(), sofar.state(set));
    write!(out, r#","clock":{{"from":"{}","state":"{}","asked":{},"failed":{}"#, from.name(), state.name(), sofar.asked, sofar.failed)?;
    if set {
        write!(out, r#","utc":{}"#, sys::utc())?;
    }
    if let Some(at) = sofar.answered_at {
        write!(out, r#","age":{}"#, sys::uptime_s().saturating_sub(at))?;
    }
    write!(out, r#","byHand":{},"settable":{}}}"#, BY_HAND.load(Relaxed), from.settable(state))
}
