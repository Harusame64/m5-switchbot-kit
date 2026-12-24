//! Turns Plug Minis ON/OFF and presses Bots over BLE. When to send is decided by sbl_core::pulse and sbl_core::press.
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use anyhow::ensure;
use esp32_nimble::{utilities::BleUuid, uuid128, BLEAddress, BLEAddressType, BLEClient, BLEDevice};
use esp_idf_svc::hal::task::block_on;
use esp_idf_svc::timer::EspTaskTimerService;
use log::warn;
use sbl_core::press::{command, Sent};
use sbl_core::{parse_mac, Mac};

use crate::{choose, sys};

const SERVICE: BleUuid = uuid128!("cba20d00-224d-11e6-9fb8-0002a5d5c51b");
const WRITE: BleUuid = uuid128!("cba20002-224d-11e6-9fb8-0002a5d5c51b");
const NOTIFY: BleUuid = uuid128!("cba20003-224d-11e6-9fb8-0002a5d5c51b");

/// The first two bytes of the reply, with bit 16 set (bit 17 if there was only one byte). 0 means "not yet"
static REPLY: AtomicU32 = AtomicU32::new(0);
const TWO: u32 = 1 << 16;
const ONE: u32 = 1 << 17;

/// Whether this plug may ever be operated. Decided at build time by SBL_PLUGS; without it, none may.
/// If the build names a device (SBL_DEVICE_MAC), none may be operated on any other device
/// (production firmware flashed to the bench device by mistake cannot operate the real heater)
pub fn permitted(mac: Mac) -> bool {
    listed(option_env!("SBL_PLUGS"), mac)
}

/// The same for pressing a Bot, decided by SBL_BOTS
pub fn bot_permitted(mac: Mac) -> bool {
    listed(option_env!("SBL_BOTS"), mac)
}

/// The plugs and Bots named one by one at build time (none for "any": that would include the neighbours')
pub fn named_plugs() -> impl Iterator<Item = Mac> {
    named(option_env!("SBL_PLUGS"))
}
pub fn named_bots() -> impl Iterator<Item = Mac> {
    named(option_env!("SBL_BOTS"))
}

fn named(list: Option<&'static str>) -> impl Iterator<Item = Mac> {
    list.filter(|_| on_intended_device()).unwrap_or("").split(',').filter_map(parse_mac)
}

fn listed(list: Option<&str>, mac: Mac) -> bool {
    on_intended_device()
        && match list {
            Some("any") => true,
            Some(list) => list.split(',').any(|s| parse_mac(s) == Some(mac)),
            None => false,
        }
}

/// Whether we run on the device named at build time (always true if none was named)
pub fn on_intended_device() -> bool {
    option_env!("SBL_DEVICE_MAC").is_none_or(|want| parse_mac(want) == Some(sys::own_mac()))
}

/// No new attempt starts after this long
const RETRY_FOR: Duration = Duration::from_secs(4);
/// A whole `send`, retries included, is cut off here. The library has no limit of its own once connected
const DEADLINE: Duration = Duration::from_secs(8);
/// How long a link may take to go down. Longer than the supervision timeout (about 2.6 s)
const CLOSE_WITHIN: Duration = Duration::from_secs(5);

/// How long a plug may take to answer
const PLUG_ANSWER: Duration = Duration::from_secs(1);
/// A Bot answers once the arm has moved
const BOT_ANSWER: Duration = Duration::from_secs(4);

/// Turns a plug ON or OFF. The same command twice does no harm, so whatever fails is tried again.
/// Call only while not scanning.
pub fn send(ble: &BLEDevice, mac: Mac, random_addr: bool, on: bool) -> anyhow::Result<()> {
    ensure!(if on { choose::allowed(mac) } else { permitted(mac) }, "plug is not allowed");
    let command = [0x57, 0x0F, 0x50, 0x01, 0x01, if on { 0x80 } else { 0x00 }];
    let want = TWO | if on { 0x0180 } else { 0x0100 };
    let mut wrote = false;
    let got = talk(ble, mac, random_addr, &command, PLUG_ANSWER, &mut wrote, |r, _| !matches!(r, Ok(got) if *got == want))?;
    ensure!(got == want, "reply {got:#07x}");
    Ok(())
}

/// Presses a Bot once. Pressing twice may undo the first, so nothing is tried again once the command was written.
/// Call only while not scanning.
pub fn press(ble: &BLEDevice, mac: Mac, random_addr: bool) -> Sent {
    if !choose::bot_allowed(mac) {
        return Sent::Refused(0);
    }
    let (command, len) = command(choose::key(mac));
    let mut wrote = false;
    match talk(ble, mac, random_addr, &command[..len], BOT_ANSWER, &mut wrote, |_, wrote| !wrote) {
        Ok(0) => Sent::Unknown,
        Ok(got) => match (got >> 8) as u8 {
            1 => Sent::Done,
            code => Sent::Refused(code),
        },
        Err(e) => {
            warn!("bot {mac:02x?}: {e:#}");
            if wrote { Sent::Unknown } else { Sent::NotSent }
        }
    }
}

/// Connect, get ready for the reply, write, wait for the reply, disconnect (so that the app is not locked out).
/// Returns the reply as in `REPLY` (0 = none came). `wrote` is set before the command goes out.
/// `again(result, wrote)`: whether another attempt may be made.
///
/// Every attempt uses a new client. A client remembers the services it found and never looks again:
/// if the link drops during discovery it remembers an empty list, and every later attempt would fail.
fn talk(
    ble: &BLEDevice,
    mac: Mac,
    random_addr: bool,
    command: &[u8],
    answer_within: Duration,
    wrote: &mut bool,
    again: impl Fn(&anyhow::Result<u32>, bool) -> bool,
) -> anyhow::Result<u32> {
    let addr = BLEAddress::from_be_bytes(mac, if random_addr { BLEAddressType::Random } else { BLEAddressType::Public });
    // Plugs sometimes do not answer a connection, so give up early and try again right away
    let start = Instant::now();
    // Lives until this function returns; dropping it stops the timer
    let deadline = EspTaskTimerService::new()?.timer(move || sys::drop_link(addr.into()))?;
    deadline.after(DEADLINE)?;
    loop {
        let mut client = ble.new_client();
        let result = block_on(once(&mut client, &addr, command, answer_within, wrote));
        close(client);
        if start.elapsed() > RETRY_FOR || !again(&result, *wrote) {
            return result;
        }
    }
}

/// Drop the client only once the link is down. The BLE stack keeps pointing at it until then
fn close(mut client: BLEClient) {
    let _ = client.disconnect();
    let end = Instant::now() + CLOSE_WITHIN;
    while client.connected() {
        if Instant::now() >= end {
            warn!("BLE link did not close; leaving its client allocated");
            std::mem::forget(client);
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

async fn once(
    client: &mut BLEClient,
    addr: &BLEAddress,
    command: &[u8],
    answer_within: Duration,
    wrote: &mut bool,
) -> anyhow::Result<u32> {
    // The library's 30-second timeout cannot be changed. Cancelling after 2 seconds makes connect fail
    let give_up = EspTaskTimerService::new()?.timer(sys::cancel_connect)?;
    give_up.after(Duration::from_secs(2))?;
    client.connect(addr).await?;
    give_up.cancel()?;
    let service = client.get_service(SERVICE).await?;
    REPLY.store(0, Ordering::Release);
    let notify = service.get_characteristic(NOTIFY).await?;
    notify.on_notify(|d| match *d {
        [a, b, ..] => REPLY.store(TWO | u32::from_be_bytes([0, 0, a, b]), Ordering::Release),
        [a] => REPLY.store(ONE | u32::from_be_bytes([0, 0, a, 0]), Ordering::Release),
        [] => {}
    });
    notify.subscribe_notify(true).await?;
    let write = service.get_characteristic(WRITE).await?;
    *wrote = true;
    write.write_value(command, false).await?;
    let end = Instant::now() + answer_within;
    while REPLY.load(Ordering::Acquire) == 0 && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(5));
    }
    Ok(REPLY.load(Ordering::Acquire))
}
