//! The button and LEDs of the device. Normally dark (or the app's idle picture if it has one).
//! - Blue digits (one at a time; the dots at both edges tell which one it is): the Wi-Fi password in setup mode
//! - Pressing the button: shows the page's address once in green (a red dot if not connected).
//!   If the app uses the button (App.button), a short press goes to the app and a long press (1 s) shows the address.
//!   Holding it for 6 seconds restarts into setup mode (not with devkit)
//!   While the address (or the red dot) shows, a press or a shake only ends it. In setup mode they do nothing
//! - A display (ATOMS3R) shows the same at the same time, as words and a QR code. See `sbl_core::screen`
//! - A display goes off after a while without a touch (setting `screen`), as the same picture for long may burn in.
//!   Pressing, lifting or shaking brings it back. The LEDs stay on
//! - At night (setting `night`) the idle picture is off. Pressing the button shows it for 10 seconds
use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use esp_idf_svc::hal::gpio::{AnyOutputPin, Input, PinDriver};
use esp_idf_svc::hal::rmt::config::{MemoryAccess, TransmitConfig, TxChannelConfig};
use esp_idf_svc::hal::rmt::encoder::{BytesEncoder, BytesEncoderConfig};
use esp_idf_svc::hal::rmt::{PinState, Symbol, TxChannelDriver};
use esp_idf_svc::hal::units::FromValueType;
use log::warn;
use sbl_core::led;
use sbl_core::screen::{parse_rest, Scene};
use sbl_core::shake::{Lift, Shake};
use sbl_core::text::{in_window, parse_window};

use crate::lcd::Lcd;
use crate::motion::{Motion, LIFTS, SHAKES};
use crate::{sys, Idle, Move};

struct Shown {
    password: Option<String>,
    address: Option<String>,
    repeat: bool,
    /// The app wants the address shown once
    asked: bool,
    /// The app shows something that must be seen at night too
    awake: bool,
}
static SHOWN: Mutex<Shown> = Mutex::new(Shown { password: None, address: None, repeat: false, asked: false, awake: false });

/// When the last press for the app began (ms), and how often a text or the red dot has come up over the app's picture
static PRESSED: AtomicU32 = AtomicU32::new(0);
static COVERED: AtomicU32 = AtomicU32::new(0);

/// What the LEDs were last sent (25 in GRB order). For checking (`led` in /api/status)
static SENT: Mutex<Bytes> = Mutex::new(BLANK);

/// The colors on the LEDs now, from the top left, "rrggbb" each
pub fn write_sent(out: &mut String) -> std::fmt::Result {
    use std::fmt::Write as _;
    let sent = *SENT.lock().unwrap_or_else(PoisonError::into_inner);
    for (i, px) in sent.chunks(3).enumerate() {
        if i > 0 {
            out.push(',');
        }
        write!(out, "{:02x}{:02x}{:02x}", px[1], px[0], px[2])?;
    }
    Ok(())
}

fn shown() -> MutexGuard<'static, Shown> {
    SHOWN.lock().unwrap_or_else(PoisonError::into_inner)
}
pub fn set_password(p: String) {
    shown().password = Some(p);
}
/// Setup succeeded: stop the password and keep showing the address in green
pub fn show_result(address: String) {
    let mut s = shown();
    s.password = None;
    s.address = Some(address);
    s.repeat = true;
}
/// Shows the address once, like a long press (a red dot if not connected). Shaking or pressing ends it
pub fn show_address() {
    shown().asked = true;
}
/// When the press began that `App::button` is called for (ms since boot). It is called when the button is let go, and what
/// showed at the start may be gone by then
pub fn pressed_at() -> u32 {
    PRESSED.load(Relaxed)
}
/// Changes each time the address, the red dot or the setup shows over the app's picture. What the app showed before is over
pub fn covered() -> u32 {
    COVERED.load(Relaxed)
}
/// The idle picture that is being painted must be seen at night too, for as long as this is called with every one
pub fn stay_awake() {
    shown().awake = true;
}
/// Some when connected, None when disconnected
pub fn set_address(a: Option<String>) {
    shown().address = a;
}

// Too bright means hot (the Matrix allows up to 20 with all LEDs on)
type Rgb = [u8; 3];
const BLUE: Rgb = [0, 0, 20];
const GREEN: Rgb = [0, 14, 0];
const MARK: Rgb = [4, 4, 4];
const RED: Rgb = [16, 0, 0];

const TICK_MS: u64 = 30;
/// Drawing on a display needs more
const STACK: usize = if cfg!(esp32s3) { 12 * 1024 } else { 4096 };
/// How long the idle picture stays on after a press at night
const WAKE_MS: u32 = 10_000;
/// A picture that is black for longer than this is none (some blink for 2 s): the light of a display goes off
const BLACK_MS: u32 = 5_000;
/// Rounds that the button must be down to count. On common boards the USB chip can pull the same line low for a moment
const STEADY: u32 = if cfg!(devkit) { 4 } else { 1 };
/// Held longer than this is a long press (shows the address)
const LONG_MS: u32 = 1_000;
/// Held for this long: setup mode, to choose another Wi-Fi. The countdown shows from `COUNT_MS` on, after the address
const SETUP_MS: u32 = 6_000;
const COUNT_MS: u32 = 3_000;
/// A press that begins this soon after the countdown was let go is none: the finger slipped for a moment
const SLIP_MS: u32 = 300;

/// Upper limit of the values sent to the LEDs (the Matrix allows up to 20 with all on; brighter gets hot)
pub const MAX_BRIGHTNESS: u8 = sbl_core::art::MAX;
/// The idle picture. Values are capped at MAX_BRIGHTNESS
pub use sbl_core::art::Picture;

pub fn start(
    button: PinDriver<'static, Input>,
    led: Option<AnyOutputPin<'static>>,
    lcd: Option<Lcd>,
    idle: Option<Idle>,
    on_press: Option<fn()>,
    moved: Option<(Motion, fn(Move))>,
) -> anyhow::Result<()> {
    // The caller reads the setting at boot (the ui stack is too small to read NVS; a change restarts us anyway)
    let night = crate::setting(crate::settings::NIGHT_KEY).as_deref().and_then(parse_window);
    let rest = crate::setting(crate::settings::SCREEN_KEY).as_deref().and_then(parse_rest).flatten();
    std::thread::Builder::new().name("ui".into()).stack_size(STACK).spawn(move || match Leds::new(led, lcd) {
        Ok(mut leds) => run(&button, &mut leds, idle, night, rest, on_press, moved),
        Err(e) => warn!("LEDs are unavailable: {e:#}"),
    })?;
    Ok(())
}

/// The text showing belongs to the setup and must stay
fn fixed() -> bool {
    let s = shown();
    s.password.is_some() || s.repeat || crate::net::in_setup() // looking for networks first, it has no password to show yet
}

fn run(
    button: &PinDriver<'static, Input>,
    leds: &mut Leds,
    idle: Option<Idle>,
    night: Option<(u16, u16)>,
    rest: Option<u32>,
    on_press: Option<fn()>,
    mut moved: Option<(Motion, fn(Move))>,
) {
    let (mut shake, mut lift) = (Shake::new(), Lift::new());
    let mut text_on: Option<(String, Rgb, u32)> = None;
    let mut dot = 0u32; // how much longer to show the red dot
    let mut low = if button.is_low() { STEADY } else { 0 }; // for how many rounds the button has been down
    let mut was_down = low > 0;
    // When the press began, and whether its long press is already handled. A press held since boot (setup mode) is ignored
    let mut down_at: Option<(u32, bool)> = None;
    // Since when it has been held without a break, from any app. Not if held since boot, nor in setup mode
    let mut held: Option<u32> = None;
    // When the countdown was last let go
    let mut let_go: Option<u32> = None;
    // The restart into setup mode is on its way. Nothing else happens any more
    let mut leaving = false;
    let mut tick = 0u32;
    // When the button was last pressed or something was last shown (ms). At night the picture shows for WAKE_MS from here
    let mut woke: Option<u32> = None;
    let mut touched = sys::uptime_ms(); // the same, but the start counts too
    let mut lit = None; // when the idle picture was last not all black
    let mut picture = Picture::default(); // the idle picture sent last
    let mut spent = Duration::ZERO; // on the last round. Drawing a view takes about half a tick
    loop {
        // Always rests a little, so that others get their turn
        std::thread::sleep(Duration::from_millis(TICK_MS).saturating_sub(spent).max(Duration::from_millis(10)));
        let began = std::time::Instant::now();
        tick = tick.wrapping_add(1);
        if tick.is_multiple_of(64) {
            sys::note_stack(sys::UI);
        }
        low = if button.is_low() { low + 1 } else { 0 };
        let down = low >= STEADY;
        let pushed = down && !was_down;
        let released = !down && was_down;
        was_down = down;
        let ms = sys::uptime_ms();
        let covers = text_on.is_some() || dot > 0;
        let counts = held.is_some_and(|at| ms.wrapping_sub(at) >= COUNT_MS);
        if released && counts {
            let_go = Some(ms);
        }
        let slipped = let_go.is_some_and(|at| ms.wrapping_sub(at) < SLIP_MS);
        // Setup mode may begin just after the press. With devkit a serial monitor may hold the button down for as long as it is open
        held = if !down || cfg!(devkit) || crate::net::in_setup() { None } else if pushed { Some(ms) } else { held };
        // What triggers showing the address: a long press if the app uses the button, otherwise the moment it is pressed
        // In setup mode a press does nothing
        let mut pressed = pushed && !fixed() && !leaving && !slipped;
        if pressed && covers {
            (text_on, dot) = (None, 0);
            pressed = false; // this press operates nothing
        }
        let mut short = false; // a short press for the app has ended
        if on_press.is_some() {
            if pressed {
                down_at = Some((ms, false));
                PRESSED.store(ms, Relaxed);
            }
            pressed = false;
            if let Some((at, long)) = &mut down_at {
                if !*long && ms.wrapping_sub(*at) >= LONG_MS {
                    *long = true;
                    pressed = !fixed();
                }
                if released {
                    short = !*long && !fixed();
                    down_at = None;
                }
            }
        }
        if let Some((motion, f)) = &mut moved {
            let what = motion.read().and_then(|mg| {
                let lifted = lift.feed(mg, ms).then_some(Move::Lifted);
                shake.feed(mg, ms).then_some(Move::Shaken).or(lifted)
            });
            crate::motion::MOST[0].store(shake.most.0.into(), std::sync::atomic::Ordering::Relaxed);
            crate::motion::MOST[1].store(shake.most.1, std::sync::atomic::Ordering::Relaxed);
            // An address is read with the device in the hand, so lifting means nothing then. Nor while the button is down: what
            // the press is for must not change
            let still = !covers && !down && !released;
            if let Some(what) = what.filter(|&w| !fixed() && !leaving && (still || w == Move::Shaken)) {
                // Like a press, a shake while the address (or the red dot in its place) or the countdown shows only ends it
                let ends = what == Move::Shaken && (covers || counts);
                if ends {
                    (text_on, dot) = (None, 0);
                }
                if what == Move::Shaken {
                    (down_at, held, short, pressed) = (None, None, false, false); // the button was pressed by the hand that shook it
                }
                let count = if what == Move::Shaken { &SHAKES } else { &LIFTS };
                count.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                touched = ms;
                woke = Some(ms); // what it shows must be seen at night too
                if !ends {
                    f(what);
                }
            }
        }
        if let Some(f) = on_press.filter(|_| short) {
            f();
        }
        // After the motion, as a shake calls it off
        let held_ms = held.map_or(0, |at| ms.wrapping_sub(at));
        if held_ms >= SETUP_MS && !leaving {
            leaving = true;
            sys::restart_into_setup();
        }
        // `released` too: what the app shows from then on must not go dark before it is over
        if down || released || text_on.is_some() || dot > 0 {
            touched = ms;
            woke = Some(ms);
        }

        // Joined: go on to the address at once, there are only seconds until the restart
        if text_on.as_ref().is_some_and(|t| t.1 == BLUE) && shown().password.is_none() {
            text_on = None;
        }
        if text_on.is_none() {
            let mut s = shown();
            let asked = std::mem::take(&mut s.asked);
            if let Some(p) = &s.password {
                text_on = Some((p.clone(), BLUE, 0));
            } else if pressed || asked || s.repeat {
                match &s.address {
                    Some(a) => text_on = Some((a.clone(), GREEN, 0)),
                    None => dot = 4000 / TICK_MS as u32, // time to read what the display says
                }
            }
        }
        if !covers && (text_on.is_some() || dot > 0) {
            COVERED.fetch_add(1, Relaxed);
        }
        if leaving || held_ms >= COUNT_MS {
            text_on = None;
            dot = 0;
            let left = if leaving { 0 } else { SETUP_MS.saturating_sub(held_ms).div_ceil(1000) as u8 };
            // As many dots as seconds, then the whole row
            let dots = [0x1F, 0x04, 0x0A, 0x15][usize::from(left.min(3))];
            let text = std::array::from_fn(|column| if dots >> column & 1 == 1 { 0x04 } else { 0 });
            leds.show(led::Frame { text, ..Default::default() }, BLUE);
            leds.display(&Scene::Holding(left));
        } else if let Some((text, color, ms)) = &mut text_on {
            *ms += TICK_MS as u32;
            let frame = led::frame(text, *ms);
            leds.show(frame.unwrap_or_default(), *color);
            leds.display(&if *color == BLUE { Scene::Setup(crate::board::SETUP_SSID, text) } else { Scene::Address(text) });
            if frame.is_none() {
                text_on = None;
            }
        } else if dot > 0 {
            dot -= 1;
            let text = [0, 0, if dot > 0 { 0x04 } else { 0 }, 0, 0];
            leds.show(led::Frame { text, ..Default::default() }, RED);
            leds.display(&Scene::Offline);
        } else if let Some(idle) = idle {
            let dark = night.is_some_and(|(start, end)| {
                let awake = woke.is_some_and(|at| ms.wrapping_sub(at) < WAKE_MS);
                let minute = sys::local_time().map(|t| t.minute_of_day());
                !awake && minute.is_some_and(|m| in_window(m, start, end))
            });
            let resting = rest.is_some_and(|after| ms.wrapping_sub(touched) >= after);
            if tick.is_multiple_of((idle.every_ms / TICK_MS as u32).max(1)) {
                picture = if dark { Picture::default() } else { (idle.paint)(ms) };
                if std::mem::take(&mut shown().awake) {
                    (woke, touched) = (Some(ms), ms);
                }
                leds.show_picture(&picture);
                if picture != Picture::default() {
                    lit = Some(ms);
                }
            }
            let view = idle.view.filter(|_| leds.lcd.is_some() && !dark && !resting).and_then(|f| f(ms));
            leds.display(&match &view {
                _ if dark || resting => Scene::Off,
                Some(v) => *v,
                None if lit.is_none_or(|at| ms.wrapping_sub(at) > BLACK_MS) => Scene::Off,
                None => Scene::Picture(&picture),
            });
        } else if idle.is_none() {
            leds.show(led::Frame::default(), BLUE); // what was called off half way
            leds.display(&Scene::Off);
        }
        spent = began.elapsed();
    }
}

type Bytes = [u8; 75];
const BLANK: Bytes = [0; 75];

struct Leds {
    /// None on a device without them. What they would show is still kept for /api/status
    tx: Option<(TxChannelDriver<'static>, BytesEncoder)>,
    last: Bytes,
    lcd: Option<Lcd>,
}

impl Leds {
    fn new(pin: Option<AnyOutputPin<'static>>, lcd: Option<Lcd>) -> anyhow::Result<Self> {
        let Some(pin) = pin else { return Ok(Self { tx: None, last: BLANK, lcd }) };
        let hz = 10.MHz().into();
        let tx = TxChannelDriver::new(pin, &TxChannelConfig {
            resolution: hz,
            // The default of 64 holds only about 2.7 LEDs. When Wi-Fi or BLE interrupts delayed the refill, the colors after
            // that point were garbled. Only the LEDs use this memory, so take all of it (512)
            memory_access: MemoryAccess::Indirect { memory_block_symbols: 512 },
            ..Default::default()
        })?;
        let bit = |high, low| {
            let ns = Duration::from_nanos;
            Symbol::new_with(hz, PinState::High, ns(high), PinState::Low, ns(low))
        };
        let config = BytesEncoderConfig {
            bit0: bit(300, 900)?,
            bit1: bit(800, 400)?,
            msb_first: true,
            ..Default::default()
        };
        let mut leds = Self { tx: Some((tx, BytesEncoder::with_config(&config)?)), last: BLANK, lcd };
        leds.send(BLANK)?; // the previous picture may still be showing
        Ok(leds)
    }

    fn display(&mut self, scene: &Scene) {
        if let Some(lcd) = &mut self.lcd {
            lcd.show(scene);
        }
    }

    fn show(&mut self, frame: led::Frame, color: Rgb) {
        let mut out = BLANK;
        for (i, px) in out.chunks_mut(3).enumerate() {
            let lit = |cols: [u8; 5]| (cols[i % 5] >> (i / 5)) & 1 == 1;
            let [r, g, b] = match () {
                _ if lit(frame.text) => color,
                _ if lit(frame.marks) => MARK,
                _ => continue,
            };
            px.copy_from_slice(&[g, r, b]);
        }
        if out != self.last {
            if let Err(e) = self.send(out) {
                warn!("LED: {e}");
            }
        }
    }

    fn show_picture(&mut self, picture: &Picture) {
        let mut out = BLANK;
        for (i, px) in out.chunks_mut(3).enumerate() {
            let [r, g, b] = picture[i / 5][i % 5].map(|v| v.min(MAX_BRIGHTNESS));
            px.copy_from_slice(&[g, r, b]);
        }
        if out != self.last {
            if let Err(e) = self.send(out) {
                warn!("LED: {e}");
            }
        }
    }

    fn send(&mut self, out: Bytes) -> anyhow::Result<()> {
        if let Some((tx, encoder)) = &mut self.tx {
            tx.send_and_wait(encoder, &out, &TransmitConfig::default())?;
        }
        self.last = out;
        *SENT.lock().unwrap_or_else(PoisonError::into_inner) = out;
        Ok(())
    }
}
