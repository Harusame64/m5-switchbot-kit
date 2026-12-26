//! What differs between the devices we run on: which pin is what. Chosen by the chip we are built for.
//! - ESP32: ATOM Matrix. 25 RGB LEDs; the acceleration sensor is an MPU6886 or a BMI270
//! - ESP32 with SBL_BOARD=devkit: any other board. Only the BOOT button; no LEDs and no sensor
//! - ESP32-S3: ATOMS3R. A display in place of the LEDs; the sensor is a BMI270
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use esp_idf_svc::hal::delay::TickType;
use esp_idf_svc::hal::gpio::{AnyIOPin, AnyOutputPin, Input, PinDriver, Pull};
use esp_idf_svc::hal::i2c::{I2cConfig, I2cDriver};
use esp_idf_svc::hal::modem::Modem;
use esp_idf_svc::hal::peripherals::Peripherals;
use esp_idf_svc::hal::units::FromValueType;
use log::warn;

use crate::lcd::Lcd;

/// The internal I2C: the sensor and, on the S3R, the light behind the display
pub type Bus = Arc<Mutex<I2cDriver<'static>>>;

pub struct Board {
    /// Low when pressed (pulled up on the board)
    pub button: PinDriver<'static, Input>,
    /// The button asks for setup mode: down at the start (read first: a display takes 0.3 s to start). With devkit: held within the
    /// first seconds, because a chip that starts with GPIO0 low waits for a new program and never gets here
    pub held: bool,
    pub leds: Option<AnyOutputPin<'static>>,
    pub lcd: Option<Lcd>,
    pub bus: Option<Bus>,
    pub modem: Modem<'static>,
}

/// As in the names of the files to install
pub const NAME: &str = if cfg!(esp32s3) { "atoms3r" } else if cfg!(devkit) { "esp32-devkit" } else { "atom-matrix" };
/// For people
pub const MODEL: &str = if cfg!(esp32s3) { "ATOMS3R" } else if cfg!(devkit) { "ESP32" } else { "ATOM Matrix" };
/// The device's own Wi-Fi in setup mode. Says which device it is, for those who set up several
pub const SETUP_SSID: &str =
    if cfg!(esp32s3) { "m5-switchbot-kit-atoms3r" } else if cfg!(devkit) { "m5-switchbot-kit-esp32" } else { "m5-switchbot-kit-matrix" };

impl Board {
    /// `sensor`: the app wants to know about movements. The bus is opened only if somebody uses it; without it we go on
    pub fn take(sensor: bool) -> anyhow::Result<Self> {
        let p = Peripherals::take()?;
        #[cfg(devkit)]
        let (button, leds, sda, scl): (_, _, AnyIOPin, AnyIOPin) = (p.pins.gpio0, None, p.pins.gpio25.into(), p.pins.gpio21.into());
        #[cfg(all(esp32, not(devkit)))]
        let (button, leds, sda, scl): (_, _, AnyIOPin, AnyIOPin) = (p.pins.gpio39, Some(p.pins.gpio27.into()), p.pins.gpio25.into(), p.pins.gpio21.into());
        #[cfg(esp32s3)]
        let (button, leds, sda, scl): (_, _, AnyIOPin, AnyIOPin) = (p.pins.gpio41, None, p.pins.gpio45.into(), p.pins.gpio0.into());
        // The ATOMs and most boards have a resistor there. Without one, a button of its own accord would switch plugs
        let button = PinDriver::input(button, if cfg!(devkit) { Pull::Up } else { Pull::Floating })?;
        let held = if cfg!(devkit) { held_soon(&button) } else { button.is_low() };
        let open = || I2cDriver::new(p.i2c0, sda, scl, &I2cConfig::new().baudrate(400.kHz().into()));
        let bus = (sensor && !cfg!(devkit) || cfg!(esp32s3)).then(open).transpose().unwrap_or_else(|e| {
            warn!("the internal I2C is unavailable: {e}");
            None
        });
        let bus = bus.map(|b| Arc::new(Mutex::new(b)));
        #[cfg(esp32)]
        let lcd = None;
        #[cfg(esp32s3)]
        let lcd = {
            let pins = crate::lcd::Pins {
                spi: p.spi3,
                clock: p.pins.gpio15.into(),
                out: p.pins.gpio21.into(),
                select: p.pins.gpio14.into(),
                data: p.pins.gpio42.into(),
                reset: p.pins.gpio48.into(),
            };
            bus.clone().and_then(|b| Lcd::new(pins, b).map_err(|e| warn!("no display: {e:#}")).ok())
        };
        Ok(Self { button, held, leds, lcd, bus, modem: p.modem })
    }
}

/// Whether the button is held for half a second within the first 4 seconds. Automations do not wait for this
fn held_soon(button: &PinDriver<'static, Input>) -> bool {
    let mut down = 0;
    for _ in 0..80 {
        std::thread::sleep(Duration::from_millis(50));
        down = if button.is_low() { down + 1 } else { 0 };
        if down >= 10 {
            return true;
        }
    }
    false
}

fn wait() -> u32 {
    TickType::from(Duration::from_millis(20)).ticks()
}

fn lock(bus: &Bus) -> MutexGuard<'_, I2cDriver<'static>> {
    bus.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn read(bus: &Bus, device: u8, register: u8, to: &mut [u8]) -> anyhow::Result<()> {
    Ok(lock(bus).write_read(device, &[register], to, wait())?)
}

pub fn set(bus: &Bus, device: u8, register: u8, value: u8) -> anyhow::Result<()> {
    write(bus, device, &[register, value])
}

/// The register first
pub fn write(bus: &Bus, device: u8, bytes: &[u8]) -> anyhow::Result<()> {
    Ok(lock(bus).write(device, bytes, wait())?)
}
