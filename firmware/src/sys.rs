//! Direct calls into ESP-IDF. `unsafe` appears only in this file.
#![allow(unsafe_code)]

use std::ffi::{c_char, c_void, CStr, CString};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::OnceLock;

use anyhow::Context as _;
use esp_idf_svc::handle::RawHandle as _;
use esp_idf_svc::nvs::{EspNvs, NvsDefault};
use esp_idf_svc::sys;
use log::warn;
use sbl_core::zone::Zone;

pub struct Heap {
    pub free: usize,
    pub min: usize,
    pub largest: usize,
}

pub fn heap() -> Heap {
    const CAPS: u32 = sys::MALLOC_CAP_8BIT | sys::MALLOC_CAP_INTERNAL;
    // SAFETY: these only return values and may be called from any task
    unsafe {
        Heap {
            free: sys::heap_caps_get_free_size(CAPS),
            min: sys::heap_caps_get_minimum_free_size(CAPS),
            largest: sys::heap_caps_get_largest_free_block(CAPS),
        }
    }
}

/// The part of the flash for pictures. None on a device without one, and at every call after the first
pub fn picture_partition() -> Option<esp_idf_svc::partition::EspPartition> {
    static TAKEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    if TAKEN.swap(true, Ordering::Relaxed) {
        return None;
    }
    // SAFETY: only one at a time is allowed, and this gets here only once
    unsafe { esp_idf_svc::partition::EspPartition::new("pictures") }.ok().flatten()
}

/// A pin to use for a while before its real use
#[cfg(esp32s3)]
pub fn lend<'a>(pin: &'a mut esp_idf_svc::hal::gpio::AnyIOPin<'static>) -> esp_idf_svc::hal::gpio::AnyIOPin<'a> {
    // SAFETY: the owner cannot use it meanwhile
    unsafe { pin.reborrow() }
}

/// Memory outside the chip: free and in all. All is 0 on a device (or in a build) without it
pub fn psram() -> (usize, usize) {
    // SAFETY: only returns values
    unsafe { (sys::heap_caps_get_free_size(sys::MALLOC_CAP_SPIRAM), sys::heap_caps_get_total_size(sys::MALLOC_CAP_SPIRAM)) }
}

/// Stores a value. `EspNvs` erases the old one first, so after a power failure in between there would be none: a plug left ON
/// would be forgotten, or a default would apply. ESP-IDF itself writes the new one first. If it fails, the old one is still there
pub fn nvs_set_blob(nvs: &EspNvs<NvsDefault>, key: &str, data: &[u8]) -> anyhow::Result<()> {
    let key = CString::new(key).context("key")?;
    // SAFETY: the handle is open as long as `nvs` lives; key and data live until the calls return, which copy them
    unsafe {
        sys::esp!(sys::nvs_set_blob(nvs.handle(), key.as_ptr(), data.as_ptr().cast(), data.len()))?;
        sys::esp!(sys::nvs_commit(nvs.handle()))?;
    }
    Ok(())
}

/// The same for text
pub fn nvs_set_str(nvs: &EspNvs<NvsDefault>, key: &str, value: &str) -> anyhow::Result<()> {
    let (key, value) = (CString::new(key).context("key")?, CString::new(value).context("value")?);
    // SAFETY: as above
    unsafe {
        sys::esp!(sys::nvs_set_str(nvs.handle(), key.as_ptr(), value.as_ptr()))?;
        sys::esp!(sys::nvs_commit(nvs.handle()))?;
    }
    Ok(())
}

/// Milliseconds since boot (wraps after about 49 days)
pub fn uptime_ms() -> u32 {
    // SAFETY: only returns a value
    (unsafe { sys::esp_timer_get_time() } / 1000) as u32
}

pub fn uptime_s() -> u32 {
    // SAFETY: only returns a value
    (unsafe { sys::esp_timer_get_time() } / 1_000_000) as u32
}

/// The clock runs in UTC; this is where we are
static ZONE: OnceLock<Zone> = OnceLock::new();

/// Once, at boot
pub fn set_zone(v: Option<&str>) {
    let zone = v.and_then(Zone::parse).unwrap_or_else(|| {
        warn!("cannot read the time zone {v:?}; using Japan");
        Zone::JAPAN
    });
    let _ = ZONE.set(zone);
}

fn zone() -> Zone {
    ZONE.get().copied().unwrap_or(Zone::JAPAN)
}

/// Seconds since 1970 (UTC). Small until the clock is set
pub fn utc() -> i64 {
    // SAFETY: only returns a value
    unsafe { sys::time(core::ptr::null_mut()) }.into()
}

/// `utc`: microseconds since 1970. If the clock is nearly right it is only made to run faster or slower for a while. If it jumped
/// back over a full minute, what has just begun would end again
pub fn set_clock(utc: i64) {
    const NEARLY_S: u64 = 10;
    let (secs, micros) = (utc.div_euclid(1_000_000), utc.rem_euclid(1_000_000));
    let near = secs.abs_diff(self::utc()) < NEARLY_S;
    let mut now = sys::timeval { tv_sec: secs, tv_usec: micros as _ };
    // SAFETY: only reads the struct, which outlives the call
    unsafe {
        sys::sntp_set_sync_mode(if near { sys::sntp_sync_mode_t_SNTP_SYNC_MODE_SMOOTH } else { sys::sntp_sync_mode_t_SNTP_SYNC_MODE_IMMED });
        sys::sntp_sync_time(&mut now);
    }
}

/// At boot. Only an orderly restart carries the clock over properly. After a crash it can be off by minutes, and what is
/// set for a time of day would come at a wrong one, or twice
pub fn forget_doubtful_clock() {
    if !restarted_by_us() {
        let none = sys::timeval { tv_sec: 0, tv_usec: 0 };
        // SAFETY: only reads the struct, which outlives the call
        unsafe { sys::settimeofday(&none, core::ptr::null()) };
    }
}

/// Local time. None until the clock is set
pub fn local_time() -> Option<crate::Clock> {
    local_time_skipped(0).map(|t| t.0)
}

/// With the minutes that this clock left out within the last `within` minutes. Both belong to the same moment
pub fn local_time_skipped(within: u16) -> Option<(crate::Clock, u16)> {
    let (zone, utc) = (zone(), utc());
    let t = zone.local(utc)?;
    let clock = crate::Clock { year: t.year, month: t.month, day: t.day, hour: t.hour, minute: t.minute, weekday: t.weekday };
    Some((clock, zone.skipped(utc, within)))
}

pub fn reset_reason() -> u32 {
    // SAFETY: only returns a value
    unsafe { sys::esp_reset_reason() }
}

/// Whether we restarted in an orderly way ourselves
fn restarted_by_us() -> bool {
    reset_reason() == sys::esp_reset_reason_t_ESP_RST_SW
}

/// Neither that nor the power was switched on: we crashed, hung, or the power is too weak
pub fn crashed() -> bool {
    !restarted_by_us() && reset_reason() != sys::esp_reset_reason_t_ESP_RST_POWERON
}

/// The last crash, as kept in the flash. Stays there until the next one, also without power
pub struct Crash {
    pub task: String,
    /// What the system says about it. Empty for a plain exception
    pub why: String,
    pub cause: u32,
    pub address: u32,
    /// Where the program was, the innermost first. Read with addr2line and the ELF that `elf` names
    pub trace: Vec<u32>,
    /// The stack was damaged: the trace may be cut short or wrong
    pub damaged: bool,
    /// The first digits of the SHA-256 of the ELF that crashed
    pub elf: String,
}

static CRASH: OnceLock<Option<Crash>> = OnceLock::new();

/// Once, at boot: it reads the flash, which is too slow and needs too much stack for each request
pub fn read_crash() {
    let _ = CRASH.set(crash_kept());
}

pub fn crash() -> Option<&'static Crash> {
    CRASH.get()?.as_ref()
}

fn crash_kept() -> Option<Crash> {
    let mut s = Box::new(sys::esp_core_dump_summary_t::default());
    let mut why = [0 as c_char; 200]; // a watchdog needs 100 before it comes to the names
    // SAFETY: the first only reads the flash, the others only write to what they are given, within its size
    let whys = unsafe {
        // The others follow whatever is there. If the power went off half way, that leads anywhere
        sys::esp!(sys::esp_core_dump_image_check()).ok()?;
        sys::esp!(sys::esp_core_dump_get_summary(&mut *s)).ok()?;
        sys::esp_core_dump_get_panic_reason(why.as_mut_ptr(), why.len()) == sys::ESP_OK
    };
    let bt = &s.exc_bt_info;
    let depth = usize::try_from(bt.depth).unwrap_or(0).min(bt.bt.len());
    // It begins with exc_pc
    let trace = if depth > 0 { bt.bt[..depth].to_vec() } else { vec![s.exc_pc] };
    Some(Crash {
        task: text(s.exc_task.iter().map(|&c| c as u8)),
        why: if whys { text(why.iter().map(|&c| c as u8)) } else { String::new() },
        cause: s.ex_info.exc_cause,
        address: s.ex_info.exc_vaddr,
        trace,
        damaged: bt.corrupted,
        elf: text(s.app_elf_sha256.iter().copied()),
    })
}

/// Up to the first zero. The flash may hold anything
fn text(bytes: impl Iterator<Item = u8>) -> String {
    bytes.take_while(|&b| b != 0).map(|b| if (b' '..=b'~').contains(&b) { char::from(b) } else { '?' }).collect()
}

/// Has the current task watched. Restarts if `feed` stops being called (the timeout is TASK_WDT in sdkconfig)
pub fn watch_this_task() {
    // SAFETY: NULL means "current task". On failure it is merely not watched
    unsafe { sys::esp_task_wdt_add(core::ptr::null_mut()) };
}

pub fn feed() {
    // SAFETY: calling from an unwatched task merely returns an error
    unsafe { sys::esp_task_wdt_reset() };
}

/// When to restart (seconds since boot). 0 means not requested
static RESTART_AT: AtomicU32 = AtomicU32::new(0);

/// Requests a restart a little later (to finish sending the page's reply). The BLE loop performs it
pub fn restart_after(secs: u32) {
    RESTART_AT.store(uptime_s().saturating_add(secs).max(1), Ordering::Release);
}

static SETUP_NEXT: AtomicBool = AtomicBool::new(false);

/// Restarts into setup mode, to choose another Wi-Fi
pub fn restart_into_setup() {
    SETUP_NEXT.store(true, Ordering::Relaxed);
    restart_after(0);
    crate::control::wake();
}

pub fn setup_next() -> bool {
    SETUP_NEXT.load(Ordering::Relaxed)
}

pub fn restart_pending() -> bool {
    RESTART_AT.load(Ordering::Relaxed) != 0
}

pub fn restart_due(now: u32) -> bool {
    // Whoever sees the request must also see `SETUP_NEXT`
    let at = RESTART_AT.load(Ordering::Acquire);
    at != 0 && now >= at
}

pub fn restart() -> ! {
    // SAFETY: does not return
    unsafe { sys::esp_restart() }
}

/// Cancels a BLE connection attempt in progress. Does nothing if there is none
pub fn cancel_connect() {
    // SAFETY: may be called from any task. The result reaches connect as a failure
    unsafe { sys::ble_gap_conn_cancel() };
}

/// Give up on a peer: cancel a connection attempt in progress, or drop the link if it is already up.
/// Whatever is waiting on that link then ends with an error. Does nothing if there is neither.
pub fn drop_link(addr: sys::ble_addr_t) {
    let mut desc = sys::ble_gap_conn_desc::default();
    // SAFETY: callable from any task. Both pointers are to locals that outlive the calls
    unsafe {
        sys::ble_gap_conn_cancel();
        if sys::ble_gap_conn_find_by_addr(&addr, &mut desc) == 0 {
            sys::ble_gap_terminate(desc.conn_handle, sys::ble_error_codes_BLE_ERR_REM_USER_CONN_TERM as u8);
        }
    }
}

/// From now on this HTTP connection (an `esp_http_client_handle_t`) only reads what is there already. The caller sees to it that it lives
pub fn stop_waiting(client: usize) {
    // SAFETY: only sets a number, which each read looks at
    unsafe { sys::esp_http_client_set_timeout_ms(client as _, 0) };
}

/// Truly random while the radio is running
pub fn random() -> u32 {
    // SAFETY: only returns a value
    unsafe { sys::esp_random() }
}

/// Another number after each restart, so that a page notices one
pub fn boot_id() -> u32 {
    static ID: OnceLock<u32> = OnceLock::new();
    *ID.get_or_init(random)
}

// The least spare stack each thread has ever had (bytes). Overflow means a restart, so we keep an eye on it
pub const MAIN: usize = 0;
pub const BLE: usize = 1;
pub const HTTP: usize = 2;
pub const UI: usize = 3;
pub const APP: usize = 4;
static STACKS: [AtomicU32; 5] = [const { AtomicU32::new(0) }; 5];

/// Records it for the current thread
pub fn note_stack(i: usize) {
    // SAFETY: NULL means "current task". Only returns a value
    let left = unsafe { sys::uxTaskGetStackHighWaterMark(core::ptr::null_mut()) };
    STACKS[i].store(left, Ordering::Relaxed);
}

/// In the order main, BLE, pages, LEDs, app (0 if the app has no thread)
pub fn stacks() -> [u32; 5] {
    std::array::from_fn(|i| STACKS[i].load(Ordering::Relaxed))
}

static RENAMED: OnceLock<fn(String)> = OnceLock::new();

/// Calls `f` when mDNS renamed us (the name was taken). `f` runs inside the mDNS task, so it must not call
/// mDNS functions and must be light. Only one can be registered
pub fn on_mdns_renamed(f: fn(String)) -> Result<(), sys::EspError> {
    if RENAMED.set(f).is_err() {
        return Ok(());
    }
    // SAFETY: renamed is a 'static function and arg is unused. mDNS has been started
    sys::esp!(unsafe { sys::mdns_register_hostname_changed_callback(Some(renamed), std::ptr::null_mut()) })
}

unsafe extern "C" fn renamed(name: *const c_char, _arg: *mut c_void) {
    if name.is_null() {
        return;
    }
    // SAFETY: the component passes a C string valid for the duration of this call
    let name = unsafe { CStr::from_ptr(name) }.to_string_lossy().into_owned();
    if let Some(f) = RENAMED.get() {
        f(name);
    }
}

/// MAC of this device (burned in at the factory; the same as in espflash board-info)
pub fn own_mac() -> [u8; 6] {
    static MAC: OnceLock<[u8; 6]> = OnceLock::new();
    *MAC.get_or_init(|| {
        let mut mac = [0u8; 6];
        // SAFETY: passes room for 6 bytes
        if unsafe { sys::esp_efuse_mac_get_default(mac.as_mut_ptr()) } != sys::ESP_OK {
            mac = [0; 6];
        }
        mac
    })
}

/// The home Wi-Fi's side of the network. Null before Wi-Fi is there
fn station() -> *mut sys::esp_netif_t {
    // SAFETY: the name is a C string; it only looks the interface up
    unsafe { sys::esp_netif_get_handle_from_ifkey(c"WIFI_STA_DEF".as_ptr()) }
}

/// Number of the interface, for a ping, and the key under which ESP-IDF remembers its last address
/// (`CONFIG_LWIP_DHCP_RESTORE_LAST_IP`: it asks the router for that one first)
pub fn station_index() -> Option<u32> {
    // SAFETY: null gives -1
    u32::try_from(unsafe { sys::esp_netif_get_netif_impl_index(station()) }).ok().filter(|i| *i > 0)
}

/// Whether some device has answered for this address (after a ping: also one that ignores pings)
/// None if lwIP cannot be asked
pub fn answered_for(ip: std::net::Ipv4Addr) -> Option<bool> {
    extern "C" {
        // lwIP (etharp.h); not among the generated bindings
        fn etharp_find_addr(netif: *mut c_void, ip: *const u32, mac: *mut *mut c_void, found: *mut *const u32) -> isize;
    }
    struct Question {
        netif: *mut c_void,
        ip: u32,
        yes: bool,
    }
    unsafe extern "C" fn ask(q: *mut c_void) -> sys::esp_err_t {
        // SAFETY: the Question below, which waits for us
        let q = unsafe { &mut *q.cast::<Question>() };
        let (mut mac, mut found) = (std::ptr::null_mut(), std::ptr::null());
        // SAFETY: runs in the task of lwIP, as this function needs. An ip4_addr_t is one u32 in network order
        q.yes = unsafe { etharp_find_addr(q.netif, &q.ip, &mut mac, &mut found) } >= 0;
        sys::ESP_OK
    }
    let esp = station();
    if esp.is_null() {
        return None;
    }
    // SAFETY: the interface lives as long as the program; tcpip_exec returns only after `ask` has run
    unsafe {
        let mut q = Question { netif: sys::esp_netif_get_netif_impl(esp), ip: u32::from_ne_bytes(ip.octets()), yes: false };
        if q.netif.is_null() || sys::esp_netif_tcpip_exec(Some(ask), std::ptr::from_mut(&mut q).cast()) != sys::ESP_OK {
            return None;
        }
        Some(q.yes)
    }
}

/// Leaves the address that the router gave and uses this one, with the router and the name servers of the lease
pub fn fix_address(ip: std::net::Ipv4Addr) -> Result<(), sys::EspError> {
    let esp = station();
    let mut info = sys::esp_netif_ip_info_t::default();
    let mut dns = [sys::esp_netif_dns_info_t::default(); 2];
    let kinds = [sys::esp_netif_dns_type_t_ESP_NETIF_DNS_MAIN, sys::esp_netif_dns_type_t_ESP_NETIF_DNS_BACKUP];
    // SAFETY: the interface lives as long as the program (null is refused); the calls copy what they are given
    unsafe {
        sys::esp!(sys::esp_netif_get_ip_info(esp, &mut info))?;
        for (kind, d) in kinds.iter().zip(&mut dns) {
            sys::esp!(sys::esp_netif_get_dns_info(esp, *kind, d))?;
        }
        info.ip.addr = u32::from_ne_bytes(ip.octets());
        sys::esp!(sys::esp_netif_dhcpc_stop(esp))?;
        sys::esp!(sys::esp_netif_set_ip_info(esp, &info))?;
        // Setting the address forgets the name servers
        for (kind, d) in kinds.iter().zip(&mut dns) {
            if d.ip.u_addr.ip4.addr != 0 {
                sys::esp!(sys::esp_netif_set_dns_info(esp, *kind, d))?;
            }
        }
    }
    Ok(())
}

/// Back to the address that the router gives
pub fn free_address() -> Result<(), sys::EspError> {
    // SAFETY: as above
    match unsafe { sys::esp_netif_dhcpc_start(station()) } {
        sys::ESP_ERR_ESP_NETIF_DHCP_ALREADY_STARTED => Ok(()),
        e => sys::esp!(e),
    }
}
