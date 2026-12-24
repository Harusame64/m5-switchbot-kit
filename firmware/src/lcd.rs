//! The display of the ATOMS3R: 128x128. The controller is an ST7735S (as in ours) or a GC9107, so we ask it. With the
//! start-up of the wrong one, the colors, the position and up and down are all wrong.
//! Pins, numbers and the start-up sequences are from https://github.com/m5stack/M5GFX (MIT)
/// What the display said it is and which one we took it for (for checking)
pub static FOUND: std::sync::OnceLock<(u32, &str)> = std::sync::OnceLock::new();

/// Whether the light behind the display is on (for checking)
pub static LIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How long the last picture took to draw and send, in microseconds (for checking)
pub static TOOK_US: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

#[cfg(esp32)]
pub enum Lcd {}

#[cfg(esp32)]
impl Lcd {
    pub fn show(&mut self, _: &sbl_core::screen::Scene) {
        match *self {}
    }
}

#[cfg(esp32s3)]
pub use real::{Lcd, Pins};

#[cfg(esp32s3)]
mod real {
    use std::hash::{DefaultHasher, Hash, Hasher};
    use std::time::Duration;

    use anyhow::anyhow;
    use esp_idf_svc::hal::delay::Ets;
    use esp_idf_svc::hal::gpio::{AnyIOPin, Output, PinDriver, Pull};
    use esp_idf_svc::hal::spi::config::{Config, DriverConfig};
    use esp_idf_svc::hal::spi::{Dma, SpiDeviceDriver, SpiDriver, SPI3};
    use esp_idf_svc::hal::units::FromValueType;
    use log::warn;
    use sbl_core::screen::Scene;
    use sbl_screen::BAND_BYTES;

    use crate::board::{set, Bus};
    use crate::sys::{lend, uptime_ms};

    /// An LP5562, which feeds the light behind the display
    const LIGHT: u8 = 0x30;
    const LIGHT_LEVEL: u8 = 0x0E;
    const BRIGHT: u8 = 128;
    const RETRY_MS: u32 = 3_000;

    /// Commands and what follows each
    type Commands = &'static [(u8, &'static [u8])];

    /// Turned by 180 degrees, colors the other way round. It has 132x132 dots, of which 128x128 can be seen
    const ST7735S: Commands = &[
        (0xB1, &[0x01, 0x2C, 0x2D]), (0xB2, &[0x01, 0x2C, 0x2D]), (0xB3, &[0x01, 0x2C, 0x2D, 0x01, 0x2C, 0x2D]),
        (0xB4, &[0x07]), (0xC0, &[0xA2, 0x02, 0x84]), (0xC1, &[0xC5]), (0xC2, &[0x0A, 0x00]), (0xC3, &[0x8A, 0x2A]),
        (0xC4, &[0x8A, 0xEE]), (0xC5, &[0x0E]),
        (0xE0, &[0x02, 0x1C, 0x07, 0x12, 0x37, 0x32, 0x29, 0x2D, 0x29, 0x25, 0x2B, 0x39, 0x00, 0x01, 0x03, 0x10]),
        (0xE1, &[0x03, 0x1D, 0x07, 0x06, 0x2E, 0x2C, 0x29, 0x2D, 0x2E, 0x2E, 0x37, 0x3F, 0x00, 0x00, 0x02, 0x10]),
        (0x13, &[]),
        (0x36, &[0xC8]), // from the other corner; the dots are blue, green, red
        (0x21, &[]), // colors the other way round
        (0x3A, &[0x55]), // two bytes a dot
        (0x2A, &[0, 2, 0, 129]),
        (0x2B, &[0, 3, 0, 130]),
    ];

    /// It has 160 lines, of which the lower 128 can be seen
    const GC9107: Commands = &[
        (0xFE, &[]), (0xEF, &[]), // lets the commands below through
        (0xB0, &[0xC0]), (0xB2, &[0x2F]), (0xB3, &[0x03]), (0xB6, &[0x19]), (0xB7, &[0x01]), (0xAC, &[0xCB]),
        (0xAB, &[0x0E]), (0xB4, &[0x04]), (0xA8, &[0x19]), (0xB8, &[0x08]), (0xE8, &[0x24]), (0xE9, &[0x48]),
        (0xEA, &[0x22]), (0xC6, &[0x30]), (0xC7, &[0x18]),
        (0xF0, &[0x01, 0x2B, 0x23, 0x3C, 0xB7, 0x12, 0x17, 0x60, 0x00, 0x06, 0x0C, 0x17, 0x12, 0x1F]),
        (0xF1, &[0x05, 0x2E, 0x2D, 0x44, 0xD6, 0x15, 0x17, 0xA0, 0x02, 0x0D, 0x0D, 0x1A, 0x18, 0x1F]),
        (0x36, &[0x08]),
        (0x3A, &[0x55]),
        (0x2A, &[0, 0, 0, 127]),
        (0x2B, &[0, 32, 0, 159]),
    ];

    pub struct Lcd {
        spi: SpiDeviceDriver<'static, SpiDriver<'static>>,
        /// Low for a command, high for what follows it
        data: PinDriver<'static, Output>,
        _reset: PinDriver<'static, Output>,
        bus: Bus,
        band: Box<[u8; BAND_BYTES]>,
        /// What is shown now, as a hash
        last: Option<u64>,
        /// How bright the light is. None: not known, start it anew
        level: Option<u8>,
        /// When drawing failed (ms). Setup shows the same scene for minutes, so the next try must not wait for another one
        failed: Option<u32>,
    }

    pub struct Pins {
        pub spi: SPI3<'static>,
        pub clock: AnyIOPin<'static>,
        pub out: AnyIOPin<'static>,
        pub select: AnyIOPin<'static>,
        pub data: AnyIOPin<'static>,
        pub reset: AnyIOPin<'static>,
    }

    impl Lcd {
        pub fn new(mut p: Pins, bus: Bus) -> anyhow::Result<Self> {
            let mut reset = PinDriver::output(p.reset)?;
            reset.set_low()?;
            sleep(10);
            reset.set_high()?;
            sleep(120);
            let id = identity([&mut p.clock, &mut p.out, &mut p.select, &mut p.data])?;
            // It says 00 91 07, or 7C 89 (or 83 76), perhaps after an empty bit
            let gc9107 = [8, 7].iter().any(|n| id >> n & 0xFF_FFFF == 0x00_9107);
            let (name, start) = if gc9107 { ("GC9107", GC9107) } else { ("ST7735S", ST7735S) };
            // Not by way of the stack of the main thread, which has only about 2 KB to spare
            let band = vec![0; BAND_BYTES].into_boxed_slice().try_into().map_err(|_| anyhow!("size"))?;
            let config = Config::new().baudrate(40.MHz().into()).write_only(true);
            let driver = DriverConfig::new().dma(Dma::Auto(BAND_BYTES));
            let spi = SpiDeviceDriver::new_single(p.spi, p.clock, p.out, None::<AnyIOPin>, Some(p.select), &driver, &config)?;
            let mut lcd = Self {
                spi,
                data: PinDriver::output(p.data)?,
                _reset: reset,
                bus,
                band,
                last: None,
                level: None,
                failed: None,
            };
            lcd.send(0x11, &[])?; // wake up
            sleep(120);
            for (command, with) in start {
                lcd.send(*command, with)?;
            }
            let _ = super::FOUND.set((id, name));
            Ok(lcd)
        }

        fn send(&mut self, command: u8, with: &[u8]) -> anyhow::Result<()> {
            self.data.set_low()?;
            self.spi.write(&[command])?;
            self.data.set_high()?;
            if !with.is_empty() {
                self.spi.write(with)?;
            }
            Ok(())
        }

        fn light(&mut self, level: u8) -> anyhow::Result<()> {
            if self.level == Some(level) {
                return Ok(());
            }
            if self.level.take().is_none() {
                for (r, v) in [(0x00, 0x40), (0x08, 0x01), (0x70, 0x00)] {
                    set(&self.bus, LIGHT, r, v)?;
                    sleep(1);
                }
            }
            set(&self.bus, LIGHT, LIGHT_LEVEL, level)?;
            self.level = Some(level);
            super::LIT.store(level > 0, std::sync::atomic::Ordering::Relaxed);
            Ok(())
        }

        /// Draws the scene unless it is the one shown already
        pub fn show(&mut self, scene: &Scene) {
            let mut hash = DefaultHasher::new();
            scene.hash(&mut hash);
            let hash = Some(hash.finish());
            let now = uptime_ms();
            if hash == self.last || self.failed.is_some_and(|at| now.wrapping_sub(at) < RETRY_MS) {
                return;
            }
            let began = std::time::Instant::now();
            let done = self.draw(scene).map_err(|e| warn!("display: {e:#}")).is_ok();
            super::TOOK_US.store(began.elapsed().as_micros() as u32, std::sync::atomic::Ordering::Relaxed);
            (self.last, self.failed) = if done { (hash, None) } else { (None, Some(now)) };
        }

        fn draw(&mut self, scene: &Scene) -> anyhow::Result<()> {
            self.send(0x2C, &[])?; // from the top left on
            let Self { spi, band, .. } = self;
            sbl_screen::draw(scene, band, |b| spi.write(b))?;
            self.send(0x29, &[])?; // on, at the first time: what it holds after a start is noise
            self.light(if matches!(scene, Scene::Off) { 0 } else { BRIGHT })
        }
    }

    /// Asks the display what it is. It answers on the wire we send on, which the SPI driver cannot do: done by hand
    fn identity([clock, out, select, data]: [&mut AnyIOPin<'static>; 4]) -> anyhow::Result<u32> {
        let mut clock = PinDriver::output(lend(clock))?;
        let mut data = PinDriver::output(lend(data))?;
        let mut select = PinDriver::output(lend(select))?;
        clock.set_low()?;
        data.set_low()?;
        select.set_low()?;
        let mut tick = || {
            clock.set_high()?;
            Ets::delay_us(1);
            clock.set_low()?;
            Ets::delay_us(1);
            Ok::<_, anyhow::Error>(())
        };
        let mut ask = PinDriver::output(lend(out))?;
        for i in (0..8).rev() {
            ask.set_level((0x04 >> i & 1 == 1).into())?;
            Ets::delay_us(1);
            tick()?;
        }
        drop(ask);
        data.set_high()?;
        let answer = PinDriver::input(lend(out), Pull::Floating)?;
        let mut bits = 0u32;
        for _ in 0..32 {
            bits = bits << 1 | u32::from(answer.is_high());
            tick()?;
        }
        select.set_high()?;
        Ok(bits)
    }

    fn sleep(ms: u64) {
        std::thread::sleep(Duration::from_millis(ms));
    }
}
