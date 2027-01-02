//! I2C by setting two lines high and low one after the other, for the few bytes we need. No hardware unit, no driver, no interrupt.
//!
//! With both drivers of ESP-IDF 5.5.5 the ATOM Matrix (ESP32) restarted when the bus was disturbed at a bad moment. The older one
//! can leave an interrupt that comes without end, until the watchdog restarts the device. The newer one crashed in its interrupt
//! handler after transfers that had failed.

/// The two lines. "High" means letting go: a resistor pulls the line up unless another device holds it low
pub trait Lines {
    fn data(&mut self, high: bool);
    fn clock(&mut self, high: bool);
    fn data_is_high(&self) -> bool;
    fn clock_is_high(&self) -> bool;
    /// Half a clock
    fn pause(&mut self);
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Somebody holds the clock low
    Clock,
    /// Somebody holds the data line low: even after being asked to go on to the end, or while it was ours
    Data,
    /// No device took the byte
    NoAnswer,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        f.write_str(match self {
            Self::Clock => "I2C: the clock line is stuck",
            Self::Data => "I2C: the data line is stuck",
            Self::NoAnswer => "I2C: no answer",
        })
    }
}

impl core::error::Error for Error {}

/// A device may hold the clock low while it is busy. For this many pauses at most, so every call ends
const PATIENCE: u16 = 500;

/// How many clocks may still be sent to make a device let go of the data line, if the last transfer ended while...
mod spare {
    /// ...it was sending, or doing nothing. It takes no harm, however many there are
    pub const ANY: u8 = u8::MAX;
    /// ...it was listening. It holds the line only to say yes to a byte, and lets go with the next clock
    pub const LISTENS: u8 = 1;
    /// ...it was listening, and the line was low against our will. Most likely somebody else holds it, and each clock would be a 0
    /// that the device takes for a part of a value to write
    pub const HELD: u8 = 0;
    /// ...it was being asked to send, and may do so already. Also after a restart of ours, when nobody knows. Enough to free a
    /// device that sends, and at most one value for one that listens
    pub const ASKED: u8 = 9;
}

/// With none to spare, one clock is sent after so many calls that found the line low. It may be the device after all, which is ahead
/// of us after a pulse on the clock that was too short to be seen: then it lets go. The sensor is read about 30 times a second, so
/// this is every 3 seconds, and a line that somebody holds must be low for more than 20 to add up to a value. Only the value that was
/// being written may be finished sooner, and wrong: that write has failed, so the caller does it again
const ROUNDS: u8 = 100;

pub struct I2c<L> {
    lines: L,
    /// See [`spare`]
    spare: u8,
    /// Calls that found the line low with none to spare
    waited: u8,
}

impl<L: Lines> I2c<L> {
    pub const fn new(lines: L) -> Self {
        Self { lines, spare: spare::ASKED, waited: 0 }
    }

    /// As after a restart: enough clocks at once to free any device. For a caller that tries only a few times and then sets the
    /// device up from the start, as a line held by somebody else may cost a value at each call of this
    pub fn afresh(&mut self) {
        (self.spare, self.waited) = (self.spare.max(spare::ASKED), 0);
    }

    /// The register first
    pub fn write(&mut self, device: u8, bytes: &[u8]) -> Result<(), Error> {
        self.transfer(|l, _| {
            send(l, device << 1)?;
            bytes.iter().try_for_each(|b| send(l, *b))
        })
    }

    /// If it fails, what is in `to` means nothing. A short disturbance may go unseen and spoil one reading: I2C has no checksum
    pub fn read(&mut self, device: u8, register: u8, to: &mut [u8]) -> Result<(), Error> {
        self.transfer(|l, spare| {
            send(l, device << 1)?;
            send(l, register)?;
            start(l)?;
            *spare = spare::ASKED;
            send(l, device << 1 | 1)?;
            *spare = spare::ANY;
            let last = to.len().wrapping_sub(1);
            for (i, b) in to.iter_mut().enumerate() {
                *b = receive(l, i == last)?;
            }
            Ok(())
        })
    }

    fn transfer(&mut self, f: impl FnOnce(&mut L, &mut u8) -> Result<(), Error>) -> Result<(), Error> {
        self.free()?;
        let l = &mut self.lines;
        // Before this start went through, nothing has changed for the device
        let done = start(l).and_then(|()| {
            self.spare = spare::LISTENS;
            f(l, &mut self.spare)
        });
        // Also if no device answered. Otherwise a line is not ours to move: a stop would not get through, and the device may take
        // it for one more bit. Letting go is enough, as the next transfer begins with a start
        let done = if matches!(done, Ok(()) | Err(Error::NoAnswer)) { stop(l).and(done) } else { done };
        l.data(true);
        l.clock(true);
        l.pause();
        match done {
            Ok(()) | Err(Error::NoAnswer) => self.spare = spare::ANY,
            Err(Error::Data) if self.spare != spare::ANY => self.spare = spare::HELD,
            Err(_) => {}
        }
        done
    }

    /// A device that was interrupted while it was sending holds the data line until it has sent the rest of its byte
    fn free(&mut self) -> Result<(), Error> {
        let l = &mut self.lines;
        l.data(true);
        raise(l)?;
        if self.spare == 0 && !l.data_is_high() {
            self.waited += 1;
            if self.waited >= ROUNDS {
                (self.waited, self.spare) = (0, 1);
            }
        }
        for _ in 0..9 {
            if l.data_is_high() || self.spare == 0 {
                break;
            }
            if self.spare != spare::ANY {
                self.spare -= 1;
            }
            l.clock(false);
            let_go(l);
            raise(l)?;
        }
        if !l.data_is_high() {
            return Err(Error::Data);
        }
        self.waited = 0;
        Ok(())
    }
}

/// Lets the clock go up, waits until it is up, and for half a clock more
fn raise(l: &mut impl Lines) -> Result<(), Error> {
    l.clock(true);
    for _ in 0..PATIENCE {
        let up = l.clock_is_high();
        l.pause();
        if up {
            return Ok(());
        }
    }
    Err(Error::Clock)
}

/// Lets the data line go up, before the clock does: a device may let go late, and a weak resistor is slow. At least one pause
fn let_go(l: &mut impl Lines) {
    l.data(true);
    for _ in 0..5 {
        l.pause();
        if l.data_is_high() {
            break;
        }
    }
}

/// Data goes low while the clock is high. Ends with the clock low, like all below except `stop`
fn start(l: &mut impl Lines) -> Result<(), Error> {
    let_go(l);
    raise(l)?;
    // Unless both are high it is no start: the device would take the address that follows for a value to write
    if !l.data_is_high() {
        return Err(Error::Data);
    }
    if !l.clock_is_high() {
        return Err(Error::Clock);
    }
    l.data(false);
    l.pause();
    if !l.clock_is_high() {
        return Err(Error::Clock);
    }
    l.clock(false);
    Ok(())
}

/// Data goes high while the clock is high. Lets both lines go in any case
fn stop(l: &mut impl Lines) -> Result<(), Error> {
    l.clock(false);
    l.data(false);
    l.pause();
    let up = raise(l).and(if l.clock_is_high() { Ok(()) } else { Err(Error::Clock) });
    let_go(l);
    up?;
    if l.data_is_high() { Ok(()) } else { Err(Error::Data) }
}

/// One bit each way: what we send, and what is on the line (to listen, send a 1)
fn bit(l: &mut impl Lines, high: bool) -> Result<bool, Error> {
    l.data(high);
    l.pause();
    let seen = look(l)?;
    l.clock(false);
    Ok(seen)
}

/// What is on the data line. Leaves the clock high
fn look(l: &mut impl Lines) -> Result<bool, Error> {
    raise(l)?;
    let seen = l.data_is_high();
    // Pulled low by somebody else, it was a clock too many, and the device is ahead of us
    if !l.clock_is_high() {
        return Err(Error::Clock);
    }
    Ok(seen)
}

/// Sends a 1 where nobody else may hold the line. If somebody does, the clock stays high
fn one(l: &mut impl Lines) -> Result<(), Error> {
    let_go(l);
    if look(l)? {
        l.clock(false);
        Ok(())
    } else {
        Err(Error::Data)
    }
}

fn send(l: &mut impl Lines, byte: u8) -> Result<(), Error> {
    for i in (0..8).rev() {
        if byte >> i & 1 == 1 { one(l)? } else { bit(l, false).map(drop)? }
    }
    if bit(l, true)? { Err(Error::NoAnswer) } else { Ok(()) }
}

fn receive(l: &mut impl Lines, last: bool) -> Result<u8, Error> {
    let mut byte = 0;
    for _ in 0..8 {
        byte = byte << 1 | u8::from(bit(l, true)?);
    }
    // To the last byte we do not say yes, so the device lets go
    if last { one(l)? } else { bit(l, false).map(drop)? }
    Ok(byte)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ADDR: u8 = 0x68;

    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Now {
        Idle,
        /// Bits so far, and how many. The first byte is the address
        Hears { byte: u8, bits: u8, first: bool },
        /// It says yes to a byte; then it goes on with this
        SaysYes { sends: bool },
        Sends { bits: u8 },
        HearsYes,
    }

    /// A device with 256 registers, which only sees the edges on the lines
    struct Device {
        ours: [bool; 2], // data, clock
        holds: bool,
        now: Now,
        register: u8,
        /// The next byte that comes is the register, not a value
        asks: bool,
        memory: [u8; 256],
        log: Vec<&'static str>,
        /// Held low by something else, for this many pauses
        stuck: [u32; 2],
        pauses: u32,
    }

    impl Device {
        fn new() -> Self {
            let memory = std::array::from_fn(|i| (i as u8).wrapping_mul(37) ^ 0x5A);
            Self { ours: [true; 2], holds: false, now: Now::Idle, register: 0, asks: false, memory, log: vec![], stuck: [0; 2], pauses: 0 }
        }
        fn lines(&self) -> [bool; 2] {
            [self.ours[0] && !self.holds && self.stuck[0] == 0, self.ours[1] && self.stuck[1] == 0]
        }
        fn byte(&self) -> u8 {
            self.memory[usize::from(self.register)]
        }
        fn change(&mut self, f: impl FnOnce(&mut Self)) {
            let [data, clock] = self.lines();
            f(self);
            let [data_now, clock_now] = self.lines();
            if clock && clock_now && data != data_now {
                self.holds = false;
                self.log.push(if data_now { "stop" } else { "start" });
                self.now = if data_now { Now::Idle } else { Now::Hears { byte: 0, bits: 0, first: true } };
            } else if !clock && clock_now {
                match &mut self.now {
                    Now::Hears { byte, bits, .. } => (*byte, *bits) = (*byte << 1 | u8::from(data_now), *bits + 1),
                    Now::HearsYes if data_now => self.now = Now::Idle,
                    _ => {}
                }
            } else if clock && !clock_now {
                self.fell();
            }
        }
        /// The clock went low: time to change the data line
        fn fell(&mut self) {
            match self.now {
                Now::Hears { byte, bits: 8, first } => {
                    let ours = !first || byte >> 1 == ADDR;
                    self.now = if ours { Now::SaysYes { sends: first && byte & 1 == 1 } } else { Now::Idle };
                    self.holds = ours;
                    if first {
                        self.asks = true;
                    } else if std::mem::take(&mut self.asks) {
                        self.register = byte;
                    } else {
                        self.memory[usize::from(self.register)] = byte;
                        self.register = self.register.wrapping_add(1);
                    }
                }
                Now::SaysYes { sends: false } => (self.holds, self.now) = (false, Now::Hears { byte: 0, bits: 0, first: false }),
                Now::SaysYes { sends: true } | Now::HearsYes => {
                    self.now = Now::Sends { bits: 1 };
                    self.holds = self.byte() >> 7 & 1 == 0;
                }
                Now::Sends { bits: 8 } => {
                    self.register = self.register.wrapping_add(1);
                    (self.holds, self.now) = (false, Now::HearsYes);
                }
                Now::Sends { bits } => {
                    self.holds = self.byte() >> (7 - bits) & 1 == 0;
                    self.now = Now::Sends { bits: bits + 1 };
                }
                _ => {}
            }
        }
    }

    impl<L: Lines> Lines for &mut L {
        fn data(&mut self, high: bool) {
            (**self).data(high);
        }
        fn clock(&mut self, high: bool) {
            (**self).clock(high);
        }
        fn data_is_high(&self) -> bool {
            (**self).data_is_high()
        }
        fn clock_is_high(&self) -> bool {
            (**self).clock_is_high()
        }
        fn pause(&mut self) {
            (**self).pause();
        }
    }

    impl Lines for Device {
        fn data(&mut self, high: bool) {
            self.change(|d| d.ours[0] = high);
        }
        fn clock(&mut self, high: bool) {
            self.change(|d| d.ours[1] = high);
        }
        fn data_is_high(&self) -> bool {
            self.lines()[0]
        }
        fn clock_is_high(&self) -> bool {
            self.lines()[1]
        }
        fn pause(&mut self) {
            self.pauses += 1;
            self.change(|d| d.stuck = d.stuck.map(|n| n.saturating_sub(1)));
        }
    }

    fn read(d: &mut Device, device: u8, register: u8, to: &mut [u8]) -> Result<(), Error> {
        I2c::new(d).read(device, register, to)
    }
    fn write(d: &mut Device, device: u8, bytes: &[u8]) -> Result<(), Error> {
        I2c::new(d).write(device, bytes)
    }

    #[test]
    fn reads_and_writes() {
        let mut d = Device::new();
        let mut got = [0; 6];
        assert_eq!(read(&mut d, ADDR, 0x3B, &mut got), Ok(()));
        assert_eq!(got, d.memory[0x3B..0x41]);
        assert_eq!(d.log, ["start", "start", "stop"]);
        assert_eq!((d.lines(), d.holds), ([true; 2], false));

        let before = d.memory;
        assert_eq!(write(&mut d, ADDR, &[0x10, 0xA5, 0x00, 0xFF]), Ok(()));
        assert_eq!(d.memory[0x10..0x13], [0xA5, 0x00, 0xFF]);
        assert_eq!((&d.memory[..0x10], &d.memory[0x13..]), (&before[..0x10], &before[0x13..]));
        for value in 0..=255 {
            write(&mut d, ADDR, &[0x20, value]).unwrap();
            let mut one = [0];
            read(&mut d, ADDR, 0x20, &mut one).unwrap();
            assert_eq!(one, [value]);
        }
    }

    #[test]
    fn nobody_there() {
        let mut d = Device::new();
        assert_eq!(read(&mut d, 0x30, 0, &mut [0]), Err(Error::NoAnswer));
        assert_eq!(write(&mut d, 0x30, &[0, 0]), Err(Error::NoAnswer));
        assert_eq!(d.log, ["start", "stop", "start", "stop"]);
        assert_eq!(d.lines(), [true; 2]);
    }

    #[test]
    fn a_busy_device_may_hold_the_clock() {
        let mut d = Device::new();
        d.stuck[1] = 100;
        let mut got = [0; 2];
        assert_eq!(read(&mut d, ADDR, 5, &mut got), Ok(()));
        assert_eq!(got, d.memory[5..7]);
    }

    #[test]
    fn a_stuck_line_ends_in_an_error_soon() {
        for (line, error) in [(0, Error::Data), (1, Error::Clock)] {
            let mut d = Device::new();
            d.stuck[line] = u32::MAX;
            assert_eq!(read(&mut d, ADDR, 0, &mut [0]), Err(error));
            assert_eq!(write(&mut d, ADDR, &[0, 0]), Err(error));
            assert_eq!(d.ours, [true; 2], "lets go");
            assert!(d.pauses < 4 * u32::from(PATIENCE), "{}", d.pauses);
        }
    }

    /// Holds a line low from one pause on, for a number of pauses
    struct Disturbed {
        d: Device,
        line: usize,
        at: u32,
        long: u32,
    }
    impl Lines for Disturbed {
        fn data(&mut self, high: bool) {
            self.d.data(high);
        }
        fn clock(&mut self, high: bool) {
            self.d.clock(high);
        }
        fn data_is_high(&self) -> bool {
            self.d.data_is_high()
        }
        fn clock_is_high(&self) -> bool {
            self.d.clock_is_high()
        }
        fn pause(&mut self) {
            self.d.pause();
            if self.d.pauses == self.at {
                let (line, long) = (self.line, self.long);
                self.d.change(|d| d.stuck[line] = long.max(1));
                if long == 0 {
                    self.d.change(|d| d.stuck[line] = 0); // over before anybody looks
                }
            }
        }
    }

    /// `f` with each line held low, from each pause on, for so long. Then `check`, with what `f` returned
    /// `writes`: the registers that `f` writes
    fn disturb<T>(writes: core::ops::Range<usize>, f: impl Fn(&mut I2c<Disturbed>) -> T, check: impl Fn(&mut Disturbed, T, bool, &str)) {
        let new = |line, at, long| I2c::new(Disturbed { d: Device::new(), line, at, long });
        let mut whole = new(0, 0, 0);
        f(&mut whole);
        let whole = whole.lines;
        for line in 0..2 {
            for at in 1..=whole.d.pauses {
                for long in [0, 1, 2, 3, 10, 40, 700, 100_000] {
                    let mut bus = new(line, at, long);
                    let result = f(&mut bus);
                    let what = format!("line {line} from {at} for {long}");
                    assert_eq!(bus.lines.d.ours, [true; 2], "lets go: {what}");
                    let stopped = bus.lines.d.log.contains(&"stop");
                    // The caller goes on asking, and more may go wrong as long as the line is held
                    // For 20 seconds, if it is the data line and held for good
                    for _ in 0..if line == 0 && long == 100_000 { 6 * u32::from(ROUNDS) } else { 40 } {
                        let _ = bus.read(ADDR, 0x3B, &mut [0; 6]);
                    }
                    check(&mut bus.lines, result, stopped, &what);
                    while bus.lines.d.stuck != [0; 2] {
                        bus.lines.d.pause();
                    }
                    let mut got = [0; 6];
                    // At once, or after some rounds if the device is out of step or the line was held for many of them
                    let again = (0..=9 * u32::from(ROUNDS)).position(|_| bus.read(ADDR, 0x3B, &mut got).is_ok());
                    assert!(again.is_some_and(|n| n == 0 || long == 0 || long == 100_000), "works again: {what}: {again:?}");
                    assert_eq!(got, bus.lines.d.memory[0x3B..0x41], "{what}");
                    let (now, before) = (bus.lines.d.memory, Device::new().memory);
                    assert!((0..256).all(|i| now[i] == before[i] || writes.contains(&i)), "nothing else written: {what}");
                    if long == 0 {
                        let mut bus = new(line, at, long);
                        f(&mut bus);
                        bus.afresh();
                        assert_eq!(bus.read(ADDR, 0x3B, &mut got), Ok(()), "at once: {what}");
                        let now = bus.lines.d.memory;
                        assert!((0..256).all(|i| now[i] == before[i] || writes.contains(&i)), "nothing else written: {what}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_disturbed_read_writes_nothing_and_works_again() {
        disturbed_read(0x3B);
    }

    /// The value is 0, so a device that is cut off holds the line for a whole byte
    #[test]
    fn a_disturbed_read_of_a_zero() {
        assert_eq!(Device::new().memory[0xD2], 0);
        disturbed_read(0xD2);
    }

    fn disturbed_read(register: u8) {
        let there = usize::from(register)..usize::from(register) + 6;
        let before = Device::new().memory;
        let waited = std::cell::Cell::new(0);
        disturb(
            0..0,
            |bus| {
                let mut got = [0; 6];
                bus.read(ADDR, register, &mut got).map(|()| got)
            },
            |d, result, stopped, what| {
                assert_eq!(d.d.memory, before, "{what}");
                assert!(result.is_err() || stopped, "{what}");
                // The clock: late, but right. The data line: held to the end, it is noticed
                match result {
                    // A pulse too short to be seen may cost a bit of one reading
                    Ok(_) if d.long == 0 => {}
                    Ok(got) if d.line == 1 => {
                        assert_eq!(got, before[there.clone()], "{what}");
                        waited.set(waited.get() + 1);
                    }
                    Ok(got) => assert!(d.long < 700 || got == before[there.clone()], "{what}"),
                    Err(_) => {}
                }
            },
        );
        assert!(waited.get() > 100, "a clock that is held while it is low anyway only takes longer");
    }

    #[test]
    fn a_disturbed_write_changes_no_other_register() {
        let before = Device::new().memory;
        disturb(
            0x10..0x12,
            |bus| bus.write(ADDR, &[0x10, 0xA7, 0xFF]),
            |d, result, stopped, what| {
                let m = d.d.memory;
                assert_eq!((&m[..0x10], &m[0x12..]), (&before[..0x10], &before[0x12..]), "{what}");
                assert!(result.is_err() || stopped, "{what}");
                if result.is_ok() {
                    assert_eq!(m[0x10..0x12], [0xA7, 0xFF], "{what}");
                }
            },
        );
    }
}
