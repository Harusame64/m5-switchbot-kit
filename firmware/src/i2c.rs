//! The internal I2C, by way of `sbl_core::i2c` (why not a driver of ESP-IDF is written there)
use esp_idf_svc::hal::delay::Ets;
use esp_idf_svc::hal::gpio::{AnyIOPin, InputOutput, PinDriver, Pull};
use esp_idf_svc::sys::EspError;
use sbl_core::i2c::{self, Error};

pub struct I2c(i2c::I2c<Pins>);

struct Pins {
    data: PinDriver<'static, InputOutput>,
    clock: PinDriver<'static, InputOutput>,
}

impl I2c {
    pub fn new(data: AnyIOPin<'static>, clock: AnyIOPin<'static>) -> Result<Self, EspError> {
        let [mut data, mut clock] = [PinDriver::input_output_od(data, Pull::Up)?, PinDriver::input_output_od(clock, Pull::Up)?];
        clock.set_high()?;
        data.set_high()?;
        Ok(Self(i2c::I2c::new(Pins { data, clock })))
    }

    /// See `sbl_core::i2c`
    pub fn afresh(&mut self) {
        self.0.afresh();
    }

    /// Six bytes take about half a millisecond
    pub fn read(&mut self, device: u8, register: u8, to: &mut [u8]) -> Result<(), Error> {
        self.0.read(device, register, to)
    }

    /// The register first
    pub fn write(&mut self, device: u8, bytes: &[u8]) -> Result<(), Error> {
        self.0.write(device, bytes)
    }
}

impl i2c::Lines for Pins {
    // Setting a pin fails only if there is no such pin, and then `new` has failed
    fn data(&mut self, high: bool) {
        let _ = self.data.set_level(high.into());
    }
    fn clock(&mut self, high: bool) {
        let _ = self.clock.set_level(high.into());
    }
    fn data_is_high(&self) -> bool {
        self.data.is_high()
    }
    fn clock_is_high(&self) -> bool {
        self.clock.is_high()
    }
    /// The devices want at least 1.3 µs
    fn pause(&mut self) {
        Ets::delay_us(2);
    }
}
