//! The acceleration sensor on the internal I2C. The ATOM Matrix comes with an MPU6886 or, in newer ones, a BMI270
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering::Relaxed};
use std::time::Duration;

use anyhow::{bail, ensure};

use crate::board::{self, Bus};

const ADDR: u8 = 0x68;
/// Both sensors, at a range of ±8 g
const PER_G: i32 = 4096;

/// Start-up data of the BMI270, without which it does not measure. From `bmi270_maximum_fifo.c` of
/// https://github.com/boschsensortec/BMI270_SensorAPI (its license is next to the file)
static BMI270_INIT: &[u8] = include_bytes!("bmi270/init.bin");

/// How many shakes and lifts were seen (for checking)
pub static LIFTS: AtomicU32 = AtomicU32::new(0);
pub static SHAKES: AtomicU32 = AtomicU32::new(0);
/// The most swings in a row and the strongest swing (1/1000 g) since boot. See `sbl_core::shake`
pub static MOST: [AtomicU16; 2] = [const { AtomicU16::new(0) }; 2];
/// The sensor was found
pub static STATE: AtomicBool = AtomicBool::new(false);

pub struct Motion {
    bus: Bus,
    /// Where the six bytes of a reading start
    data: u8,
    big_endian: bool,
}

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

impl Motion {
    pub fn new(bus: Bus) -> anyhow::Result<Self> {
        let (bmi, mpu) = (reg(&bus, 0x00)?, reg(&bus, 0x75)?);
        let new = match (bmi, mpu) {
            (0x24, _) => {
                start_bmi270(&bus)?;
                Self { bus, data: 0x0C, big_endian: false }
            }
            (_, 0x19) => {
                set(&bus, 0x6B, 0x80)?; // reset
                sleep(20);
                // Wake up; ±8 g; smooth out what is faster than a hand (21 Hz)
                for (r, v) in [(0x6B, 0x01), (0x1C, 0x10), (0x1D, 0x04)] {
                    set(&bus, r, v)?;
                }
                Self { bus, data: 0x3B, big_endian: true }
            }
            _ => bail!("unknown sensor {bmi:#04x} {mpu:#04x}"),
        };
        sleep(100); // the first readings are empty
        STATE.store(true, Relaxed);
        Ok(new)
    }

    /// 1/1000 g along each axis
    pub fn read(&mut self) -> Option<[i16; 3]> {
        let mut b = [0; 6];
        board::read(&self.bus, ADDR, self.data, &mut b).ok()?;
        let read = if self.big_endian { i16::from_be_bytes } else { i16::from_le_bytes };
        Some([0, 2, 4].map(|i| (i32::from(read([b[i], b[i + 1]])) * 1000 / PER_G) as i16))
    }
}

fn reg(bus: &Bus, r: u8) -> anyhow::Result<u8> {
    let mut v = [0];
    board::read(bus, ADDR, r, &mut v)?;
    Ok(v[0])
}

fn set(bus: &Bus, r: u8, v: u8) -> anyhow::Result<()> {
    board::set(bus, ADDR, r, v)
}

fn start_bmi270(bus: &Bus) -> anyhow::Result<()> {
    set(bus, 0x7E, 0xB6)?; // reset
    sleep(20);
    set(bus, 0x7C, 0x00)?; // no power saving while loading
    sleep(2);
    set(bus, 0x59, 0x00)?;
    const CHUNK: usize = 32;
    for (i, part) in BMI270_INIT.chunks(CHUNK).enumerate() {
        let word = (i * CHUNK / 2) as u16; // the address counts 16-bit words: low 4 bits, then the rest
        board::write(bus, ADDR, &[0x5B, (word & 0x0F) as u8, (word >> 4) as u8])?;
        let mut out = [0; CHUNK + 1];
        out[0] = 0x5E;
        out[1..=part.len()].copy_from_slice(part);
        board::write(bus, ADDR, &out[..=part.len()])?;
    }
    set(bus, 0x59, 0x01)?;
    sleep(150);
    let status = reg(bus, 0x21)?;
    ensure!(status & 0x0F == 1, "BMI270 did not start ({status:#04x})");
    // 50 readings a second (smooths out what is faster than a hand); ±8 g; only the acceleration part on
    for (r, v) in [(0x40, 0xA7), (0x41, 0x02), (0x7D, 0x04)] {
        set(bus, r, v)?;
    }
    Ok(())
}
