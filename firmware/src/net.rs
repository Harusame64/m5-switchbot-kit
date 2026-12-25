//! Wi-Fi. Normally stays connected to the home Wi-Fi.
//! Setup mode, when there are no settings or the button is held at power-on (devkit: just after it): the M5 opens its own Wi-Fi and
//! saves what was entered only **after confirming that it really connects** (a typo leaves the old settings intact).
use std::convert::Infallible;
use std::net::{Ipv4Addr, UdpSocket};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use esp_idf_svc::eventloop::EspSystemEventLoop;
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::ipv4::{self, RouterConfiguration};
use esp_idf_svc::mdns::EspMdns;
use esp_idf_svc::netif::{EspNetif, NetifConfiguration};
use esp_idf_svc::nvs::{EspDefaultNvsPartition, EspNvs};
use esp_idf_svc::sys::EspError;
use esp_idf_svc::wifi::{
    AccessPointConfiguration, AuthMethod, BlockingWifi, ClientConfiguration, Configuration, EspWifi,
};
use esp_idf_svc::ping::{self, EspPing};
use log::{info, warn};
use sbl_core::address::{How, Lease};
use sbl_core::asking::{Asking, Clock, Got};
use sbl_core::dns;
use sbl_core::sntp::{self, Reply};
use sbl_core::text::{host_name_ok, next_host_name, parse_wifi};

use crate::control::{Store, NS};
use crate::settings::{self, ADDRESS_KEY, DEFAULT_HOST, HOST_KEY};
use crate::{heap_line, sys, ui, web, App};

/// Same as the component's default
pub const SETUP_IP: Ipv4Addr = Ipv4Addr::new(192, 168, 71, 1);
use sbl_core::screen::SETUP_SSID;
const SETUP_IDLE_S: u32 = 600;
/// How many times to ask whether a name is taken before claiming it, and how long to wait
const NAME_TRIES: usize = 9;
const NAME_QUERY: Duration = Duration::from_millis(2000);
/// If the component renames us within this time of claiming (another device claimed it at once), remember the new name.
/// If renamed later (a newer device took it), use the new name only until the next restart
const RENAME_KEEP_S: u32 = 60;
const KEY_WIFI: &str = "wifi";

type Wifi = BlockingWifi<EspWifi<'static>>;

pub enum Trial {
    Idle,
    Asked(String, String),
    Trying,
    Failed,
    Ok(String),
}

pub struct Setup {
    /// Wi-Fi networks nearby and their channels, strongest first
    pub ssids: Vec<(String, u8)>,
    pub trial: Trial,
    /// Which trial this is, so that the page does not take an earlier result for the current one
    pub count: u32,
    pub touched: u32,
}
static SETUP: Mutex<Setup> = Mutex::new(Setup { ssids: Vec::new(), trial: Trial::Idle, count: 0, touched: 0 });

/// Whether this build borrows the Arduino version's settings (only with SBL_BORROW_ARDUINO=1, not 0 or empty)
pub const BORROW_ARDUINO: bool = matches!(option_env!("SBL_BORROW_ARDUINO"), Some(v) if v.len() == 1 && v.as_bytes()[0] == b'1');

pub fn setup<R>(f: impl FnOnce(&mut Setup) -> R) -> R {
    f(&mut SETUP.lock().unwrap_or_else(PoisonError::into_inner))
}

/// Asked in turn until one of them answers. Those who run them allow products to use them by default (see their FAQs).
/// Do not add pool.ntp.org: that takes a name of its own for each product (https://www.ntppool.org/vendors.html)
const TIME_SERVERS: [&str; 2] = ["time.google.com", "ntp.nict.jp"];

/// How long to wait for an answer
const TIME_ANSWER: Duration = Duration::from_secs(5);

type TimeAsking = Asking<{ TIME_SERVERS.len() }>;
/// For the page. None until Wi-Fi is up
static TIME: Mutex<Option<TimeAsking>> = Mutex::new(None);

/// How asking for the time goes. None until Wi-Fi is up
pub fn time_asking() -> Option<TimeAsking> {
    *TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

fn new_asking() -> TimeAsking {
    let clock = match sys::local_time() {
        Some(_) => Clock::Kept,
        None if sys::crashed() => Clock::Crashed,
        None => Clock::Lost,
    };
    Asking::new(sys::uptime_s(), clock, sys::random())
}

/// Asks for the time if it is time to. The mutex is not held while waiting
#[inline(never)]
fn check_time(asking: &mut TimeAsking) {
    if let Some(i) = asking.due(sys::uptime_s()) {
        let server = TIME_SERVERS[i];
        info!("asking {server} for the time");
        let got = match ask_time(server) {
            Ok(Reply::Time(utc)) => {
                sys::set_clock(utc);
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
    }
    *TIME.lock().unwrap_or_else(PoisonError::into_inner) = Some(*asking);
}

/// One packet there and one back. What is not an answer to it does not end the wait
fn ask_time(server: &str) -> std::io::Result<Reply> {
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

static IN_SETUP: AtomicBool = AtomicBool::new(false);

/// What the router gave us, the address in use, and how that came about
static HOME: Mutex<Option<(Lease, Ipv4Addr, How)>> = Mutex::new(None);

/// The name we have claimed (before .local). Empty until then
static HOST: Mutex<String> = Mutex::new(String::new());
/// The new name when mDNS renamed us. The main loop remembers it (NVS is not written inside mDNS)
static RENAMED: Mutex<Option<String>> = Mutex::new(None);

pub fn host() -> String {
    HOST.lock().unwrap_or_else(PoisonError::into_inner).clone()
}

/// What the router gave us, the address in use, and how that came about. None while not connected
pub fn address() -> Option<(Lease, Ipv4Addr, How)> {
    *HOME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Before an address is stored: whether it could be used now. Err is for the page
pub fn check_address(wanted: Ipv4Addr) -> web::Reply {
    let (lease, ip, _) = address().ok_or("Wi-Fi につながっていません。少ししてから、もう一度保存してください")?;
    if wanted == ip {
        return Ok(());
    }
    // Compared with the address in use: the one that the router gave may belong to another device by now
    match (Lease { ip, ..lease }).decide(Some(wanted), taken) {
        How::Outside => Err("その IP アドレスは、この Wi-Fi では使えません。いまのアドレスの最後の数字だけを、別の数字に変えてください"),
        How::Failed => Err("その IP アドレスが空いているか、確かめられませんでした。もう一度保存してください"),
        How::Taken => Err("その IP アドレスは、ほかの機器が使っています"),
        _ => Ok(()),
    }
}

/// Asks the network whether another device has the address. Even one that ignores pings has to say where it is.
/// None if we could not ask
fn taken(ip: Ipv4Addr) -> Option<bool> {
    let wait = Duration::from_millis(700);
    let conf = ping::Configuration { count: 2, interval: wait, timeout: wait, ..Default::default() };
    let pings = EspPing::new(sys::station_index()?).ping(ip, &conf).map_err(|e| warn!("cannot ask for {ip}: {e}")).ok()?;
    if pings.transmitted == 0 {
        return None;
    }
    Some(pings.received > 0 || sys::answered_for(ip)?)
}

/// Whether we are in setup mode (not joined to the home Wi-Fi)
pub fn in_setup() -> bool {
    IN_SETUP.load(Ordering::Relaxed)
}

pub fn run(modem: Modem<'static>, nvs: EspDefaultNvsPartition, ask_setup: bool, app: &'static App) -> anyhow::Result<Infallible> {
    let events = EspSystemEventLoop::take()?;
    let saved = load(&nvs);
    let wifi = EspWifi::new(modem, events.clone(), Some(nvs.clone()))?;
    let wifi = BlockingWifi::wrap(wifi, events)?;
    match saved {
        Some(client) if !ask_setup => station(wifi, nvs, client, app),
        saved => setup_mode(wifi, &nvs, saved.is_some()),
    }
}

#[inline(never)]
fn station(
    mut wifi: Wifi,
    nvs: EspDefaultNvsPartition,
    client: ClientConfiguration,
    app: &'static App,
) -> anyhow::Result<Infallible> {
    wifi.set_configuration(&Configuration::Client(client))?;
    wifi.start()?;
    let _server = web::serve(Store::open(nvs.clone())?, app)?;
    let wanted = settings::get(ADDRESS_KEY).as_deref().and_then(sbl_core::address::parse);
    // Claim the name after Wi-Fi is up (first asking whether it is taken)
    let mut mdns = EspMdns::take().map_err(|e| warn!("the name will not work, but the address will: {e}")).ok();
    let mut named_at: Option<u32> = None;
    let mut time = new_asking();
    heap_line("everything started");

    // Never exit from here on. Reconnect when disconnected
    let mut tick = 0u32;
    loop {
        sys::note_stack(sys::MAIN);
        if !wifi.is_connected().unwrap_or(false) {
            ui::set_address(None);
            match join(&mut wifi, &nvs, wanted) {
                Ok(ip) => {
                    info!("Wi-Fi connected http://{ip}/");
                    if let (Some(m), None) = (mdns.as_mut(), named_at) {
                        if let Err(e) = announce(m, &ip) {
                            warn!("the name will not work, but the address will: {e}");
                        }
                        named_at = Some(sys::uptime_s());
                    }
                    ui::set_address(Some(ip));
                }
                Err(e) => warn!("cannot connect to Wi-Fi: {e}"),
            }
        }
        if wifi.is_connected().unwrap_or(false) {
            check_time(&mut time);
        }
        let renamed = RENAMED.lock().unwrap_or_else(PoisonError::into_inner).take();
        // Right after claiming, we may be notified with the same name (nothing changed)
        if let Some(name) = renamed.filter(|n| *n != host()) {
            *HOST.lock().unwrap_or_else(PoisonError::into_inner) = name.clone();
            if named_at.is_some_and(|t| sys::uptime_s().saturating_sub(t) < RENAME_KEEP_S) {
                warn!("another device claimed the same name at once; using and remembering http://{name}.local/");
                settings::remember_host(&name);
            } else {
                warn!("our name was taken; using http://{name}.local/ until the next restart");
            }
        }
        if tick.is_multiple_of(6) {
            heap_line("running");
        }
        tick = tick.wrapping_add(1);
        std::thread::sleep(Duration::from_secs(5));
    }
}

/// Joins the home Wi-Fi and sees to the address. The router always gives one first: so we know its network, a wrong address can
/// never lock anybody out, and after a change of the router we are still found
#[inline(never)]
fn join(wifi: &mut Wifi, nvs: &EspDefaultNvsPartition, wanted: Option<Ipv4Addr>) -> anyhow::Result<String> {
    *HOME.lock().unwrap_or_else(PoisonError::into_inner) = None;
    if let Some(ip) = wanted {
        // Where ESP-IDF (dhcp_state.c of 5.5) keeps the last address, which it asks for. If the router agrees, it also keeps
        // others from getting it
        let wish = sys::station_index().ok_or(anyhow::anyhow!("no interface")).and_then(|i| {
            Ok(EspNvs::new(nvs.clone(), "dhcp_state", true)?.set_u32(&(i - 1).to_string(), u32::from_ne_bytes(ip.octets()))?)
        });
        let _ = wish.map_err(|e| warn!("cannot ask the router for {ip}: {e}"));
    }
    // It may still be off since the last connection
    sys::free_address()?;
    connect(wifi)?;
    let home = settle(wifi, wanted).inspect_err(|_| {
        // Otherwise we would stay connected without an address, and never try again
        let _ = wifi.disconnect();
    })?;
    let (_, ip, how) = home;
    info!("address {ip} ({})", how.name());
    *HOME.lock().unwrap_or_else(PoisonError::into_inner) = Some(home);
    Ok(ip.to_string())
}

/// Connected, with an address from the router: takes the wanted one if possible
fn settle(wifi: &Wifi, wanted: Option<Ipv4Addr>) -> anyhow::Result<(Lease, Ipv4Addr, How)> {
    let given = lease(wifi)?;
    let how = given.decide(wanted, taken);
    match (how, wanted) {
        (How::Fixed, Some(w)) => {
            let Err(e) = sys::fix_address(w) else { return Ok((given, w, how)) };
            warn!("cannot use {w}: {e}; back to an address from the router");
            sys::free_address()?;
            wifi.wait_netif_up()?;
            let given = lease(wifi)?;
            return Ok((given, given.ip, How::Failed));
        }
        (How::Outside | How::Taken | How::Failed, Some(w)) => {
            warn!("{w} cannot be used here ({}); using {} from the router", how.name(), given.ip);
        }
        _ => {}
    }
    Ok((given, given.ip, how))
}

fn lease(wifi: &Wifi) -> anyhow::Result<Lease> {
    let info = wifi.wifi().sta_netif().get_ip_info()?;
    Ok(Lease { ip: info.ip, router: info.subnet.gateway, bits: info.subnet.mask.0 })
}

fn connect(wifi: &mut Wifi) -> anyhow::Result<String> {
    let result = wifi.connect().and_then(|()| wifi.wait_netif_up());
    if let Err(e) = result {
        let _ = wifi.disconnect();
        return Err(e.into());
    }
    Ok(wifi.wifi().sta_netif().get_ip_info()?.ip.to_string())
}

/// http://switchbot.local/ (the name can be changed in the settings). Ask before claiming; if taken, count up
/// the ending -2, -3 ... to find a free name and remember it. Never takes the name of a device that was there first.
/// (On a clash the component gives the name to the higher IP, so claiming without asking could rob the earlier device)
fn announce(mdns: &mut EspMdns, own_ip: &str) -> Result<(), EspError> {
    let saved = crate::setting(HOST_KEY).filter(|n| host_name_ok(n)).unwrap_or_else(|| DEFAULT_HOST.into());
    let own: Option<Ipv4Addr> = own_ip.parse().ok();
    // Claim only a name confirmed free. If none is found, claim nothing (the address still works)
    let mut name = saved.clone();
    let mut free = false;
    for _ in 0..NAME_TRIES {
        match mdns.query_a(&name, NAME_QUERY) {
            Ok(ip) if Some(ip) != own => {
                info!("{name}.local is used by {ip}");
                let Some((base, n)) = next_host_name(&name) else { break };
                name = format!("{base}-{n}");
            }
            _ => {
                free = true;
                break;
            }
        }
    }
    if !free {
        warn!("no free name found ({NAME_TRIES} tried from {saved}); the name will not work. Choose another in the settings");
        return Ok(());
    }
    // Register for notifications before claiming (so as not to miss a clash right after)
    if let Err(e) = sys::on_mdns_renamed(on_renamed) {
        warn!("cannot remember a changed name: {e}");
    }
    mdns.set_hostname(&name)?;
    mdns.add_service(None, "_http", "_tcp", 80, &[])?;
    info!("claiming http://{name}.local/");
    if name != saved {
        settings::remember_host(&name);
    }
    *HOST.lock().unwrap_or_else(PoisonError::into_inner) = name;
    Ok(())
}

/// Called inside the mDNS task. Do not call mDNS functions, and keep it light
fn on_renamed(name: String) {
    *RENAMED.lock().unwrap_or_else(PoisonError::into_inner) = Some(name);
}

#[inline(never)]
fn setup_mode(mut wifi: Wifi, nvs: &EspDefaultNvsPartition, has_saved: bool) -> anyhow::Result<Infallible> {
    IN_SETUP.store(true, Ordering::Relaxed);
    wifi.set_configuration(&Configuration::Client(ClientConfiguration::default()))?;
    wifi.start()?;
    let ssids = nearby(&mut wifi);
    // The radio is running, so the random numbers are real. Digits only, to be readable on the LEDs
    let password = format!("{:08}", sys::random() % 100_000_000);
    wifi.stop()?;
    // Joining the home Wi-Fi moves the M5's own network to the same channel, which disconnects the phone.
    // So start on the channel of the strongest Wi-Fi (probably the one at home)
    let channel = ssids.first().map_or(1, |s| s.1);
    setup(|s| {
        s.ssids = ssids;
        s.touched = sys::uptime_s();
    });

    let access_point = AccessPointConfiguration {
        ssid: SETUP_SSID.try_into().unwrap_or_default(),
        password: password.as_str().try_into().unwrap_or_default(),
        auth_method: AuthMethod::WPA2Personal,
        max_connections: 2,
        channel,
        ..Default::default()
    };
    let mixed = |c: ClientConfiguration| Configuration::Mixed(c, access_point.clone());
    // Make the M5 itself the phone's DNS (whatever is opened leads to the setup page)
    let router = RouterConfiguration { dns: Some(SETUP_IP), secondary_dns: None, ..Default::default() };
    wifi.wifi_mut().swap_netif_ap(EspNetif::new_with_conf(&NetifConfiguration {
        ip_configuration: Some(ipv4::Configuration::Router(router)),
        key: "SBL_SETUP".try_into().unwrap_or_default(), // the default name is still used by the one being replaced
        ..NetifConfiguration::wifi_default_router()
    })?)?;
    wifi.set_configuration(&mixed(ClientConfiguration::default()))?;
    wifi.start()?;
    let _server = web::serve_setup()?;
    std::thread::Builder::new().name("dns".into()).stack_size(4096).spawn(answer_dns)?;
    info!("setup mode: join Wi-Fi '{SETUP_SSID}' with password {password} and open http://{SETUP_IP}/");
    ui::set_password(password);
    heap_line("setup mode");

    loop {
        std::thread::sleep(Duration::from_millis(200));
        sys::note_stack(sys::MAIN);
        if let Some((ssid, pass)) = take_request() {
            info!("starting a trial");
            let result = client(&ssid, &pass).and_then(|mut c| {
                // Searching every channel would disconnect the phone meanwhile
                c.channel = setup(|s| s.ssids.iter().find(|s| s.0 == ssid).map(|s| s.1));
                wifi.set_configuration(&mixed(c))?;
                let ip = connect(&mut wifi)?;
                save(nvs, &ssid, &pass)?;
                // After the restart we take the fixed address, if this network has it free
                let fixed = settings::get(ADDRESS_KEY).as_deref().and_then(sbl_core::address::parse);
                Ok(fixed.filter(|f| lease(&wifi).is_ok_and(|l| l.decide(Some(*f), taken) == How::Fixed)).map_or(ip, |f| f.to_string()))
            });
            heap_line("after the trial");
            match result {
                Ok(ip) => {
                    info!("connected and saved. After the restart: http://{ip}/");
                    ui::show_result(ip.clone());
                    setup(|s| s.trial = Trial::Ok(ip));
                    std::thread::sleep(Duration::from_secs(20)); // time for the page to read the result
                    sys::restart();
                }
                Err(e) => {
                    warn!("cannot connect with these settings: {e}");
                    setup(|s| {
                        s.trial = Trial::Failed;
                        s.touched = sys::uptime_s();
                    });
                }
            }
        }
        if has_saved && sys::uptime_s().saturating_sub(setup(|s| s.touched)) > SETUP_IDLE_S {
            info!("setup mode unused for 10 minutes; going back to the saved settings");
            sys::restart();
        }
    }
}

fn answer_dns() {
    let Ok(socket) = UdpSocket::bind(("0.0.0.0", 53)) else {
        warn!("cannot start DNS; the setup page still opens by address");
        return;
    };
    let mut buf = [0; dns::MAX];
    loop {
        let Ok((len, from)) = socket.recv_from(&mut buf) else {
            std::thread::sleep(Duration::from_millis(100));
            continue;
        };
        if let Some(n) = dns::answer(&mut buf, len, SETUP_IP.octets()) {
            let _ = socket.send_to(&buf[..n], from);
        }
    }
}

#[inline(never)]
fn nearby(wifi: &mut Wifi) -> Vec<(String, u8)> {
    // scan_n is not used because it puts the results on the stack
    let mut found = wifi.scan().unwrap_or_else(|e| {
        warn!("cannot scan for Wi-Fi: {e}");
        Vec::new()
    });
    found.sort_by_key(|ap| std::cmp::Reverse(ap.signal_strength));
    let mut ssids: Vec<(String, u8)> = Vec::new();
    for ap in &found {
        if ssids.len() < 12 && !ap.ssid.is_empty() && !ssids.iter().any(|s| s.0 == ap.ssid.as_str()) {
            ssids.push((ap.ssid.as_str().into(), ap.channel));
        }
    }
    ssids
}

fn take_request() -> Option<(String, String)> {
    setup(|s| {
        if !matches!(s.trial, Trial::Asked(..)) {
            return None;
        }
        match std::mem::replace(&mut s.trial, Trial::Trying) {
            Trial::Asked(ssid, pass) => Some((ssid, pass)),
            _ => None,
        }
    })
}

fn client(ssid: &str, pass: &str) -> anyhow::Result<ClientConfiguration> {
    Ok(ClientConfiguration {
        ssid: ssid.try_into().ok().ok_or_else(|| anyhow::anyhow!("name too long"))?,
        password: pass.try_into().ok().ok_or_else(|| anyhow::anyhow!("password too long"))?,
        auth_method: if pass.is_empty() { AuthMethod::None } else { AuthMethod::WPA2Personal },
        ..Default::default()
    })
}

/// Both are written as one value, so a power cut cannot leave only one of them new (nor none: see `nvs_set_str`)
fn save(nvs: &EspDefaultNvsPartition, ssid: &str, pass: &str) -> anyhow::Result<()> {
    sys::nvs_set_str(&EspNvs::new(nvs.clone(), NS, true)?, KEY_WIFI, &format!("{ssid}\n{pass}"))
}

fn load(nvs: &EspDefaultNvsPartition) -> Option<ClientConfiguration> {
    let mut buf = [0; 100];
    let store = EspNvs::new(nvs.clone(), NS, true).ok()?;
    if let Some((ssid, pass)) = store.get_str(KEY_WIFI, &mut buf).ok().flatten().and_then(parse_wifi) {
        return client(ssid, pass).ok();
    }
    // Borrows the settings saved by the Arduino version (only with SBL_BORROW_ARDUINO at build time, when replacing it).
    // Also copies them to our own place (so a later build that does not borrow keeps the Wi-Fi). Only reads the original
    BORROW_ARDUINO.then_some(())?;
    ["gateway", "matrix"].into_iter().find_map(|ns| {
        let store = EspNvs::new(nvs.clone(), ns, false).ok()?;
        let (mut ssid, mut pass) = ([0; 33], [0; 65]);
        let ssid = store.get_str("ssid", &mut ssid).ok()?.filter(|s| !s.is_empty())?;
        // Do not copy if unreadable (copying an empty password would mean never borrowing again)
        let pass = store.get_str("pass", &mut pass).ok()?.unwrap_or("");
        let found = client(ssid, pass).ok()?;
        // Copy only what we can read back ourselves (otherwise a build that does not borrow could not connect)
        let ours = parse_wifi(&format!("{ssid}\n{pass}")).is_some();
        match if ours { save(nvs, ssid, pass) } else { Err(anyhow::anyhow!("malformed")) } {
            Ok(()) => info!("copied the Wi-Fi settings of the Arduino version"),
            Err(e) => warn!("cannot copy the Wi-Fi settings of the Arduino version (borrowing them): {e}"),
        }
        Some(found)
    })
}
