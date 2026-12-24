//! Pictures for the 5x5 LEDs that follow what is going on at home. Integers only (no floating point functions in `no_std`).
use crate::rule::MAX_AGE_S;

/// `[y][x]` is `[red, green, blue]` (y=0 top, x=0 left)
pub type Picture = [[[u8; 3]; 5]; 5];
/// No value goes above this (brighter gets hot with all LEDs on)
pub const MAX: u8 = 20;

type Rgb = [u8; 3];
const YELLOW: Rgb = [20, 13, 1];
const CYAN: Rgb = [2, 16, 13];
const BLUE: Rgb = [1, 5, 20];
const RED: Rgb = [20, 2, 1];
const DIM: Rgb = [3, 3, 3];
const WHITE: Rgb = [16, 17, 18];
const BLACK: Rgb = [0; 3];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum Art {
    Off = 0,
    Face = 1,
    Fire = 2,
    Left = 3,
    Sky = 4,
    Wave = 5,
    Rain = 6,
    Heart = 7,
    Eq = 8,
    Digit = 9,
    Clock = 10,
    Snake = 11,
    Radar = 12,
    Life = 13,
    Works = 14,
    Rainbow = 15,
}

impl Art {
    pub const ALL: [Self; 16] = [
        Self::Off, Self::Face, Self::Fire, Self::Left, Self::Sky, Self::Wave, Self::Rain, Self::Heart,
        Self::Eq, Self::Digit, Self::Clock, Self::Snake, Self::Radar, Self::Life, Self::Works, Self::Rainbow,
    ];
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Face => "face",
            Self::Fire => "fire",
            Self::Left => "left",
            Self::Sky => "sky",
            Self::Wave => "wave",
            Self::Rain => "rain",
            Self::Heart => "heart",
            Self::Eq => "eq",
            Self::Digit => "digit",
            Self::Clock => "clock",
            Self::Snake => "snake",
            Self::Radar => "radar",
            Self::Life => "life",
            Self::Works => "works",
            Self::Rainbow => "rainbow",
        }
    }
    pub fn from_name(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|a| a.name() == s)
    }
    pub fn from_code(c: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|&a| a as u8 == c)
    }
}

/// What the pictures show
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Scene {
    /// The plug is ON
    pub on: bool,
    /// Time left of a timed ON, in 1/1000. None for an ON without a time limit
    pub left: Option<u16>,
    /// Power the plug uses, in 0.1 W
    pub deci_w: u16,
    /// Room temperature in 0.1 °C. None if unknown
    pub deci_c: Option<i16>,
    /// Room humidity in %
    pub hum: Option<u8>,
    /// Temperature (0.1 °C) and humidity (%) of one more meter
    pub other: Option<(i16, u8)>,
    /// Number of devices heard
    pub devices: u8,
    /// The meter in use has stopped arriving
    pub lost: bool,
    /// Local time in minutes since 0:00. None until the clock is set
    pub minute: Option<u16>,
}

impl Scene {
    /// Whether a reading this old (seconds) counts as "stopped arriving"
    pub fn too_old(age_s: u32) -> bool {
        age_s > MAX_AGE_S
    }
}

/// Drawn over the picture for a moment
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Signal {
    On,
    Off,
    Passed,
}

/// How long the light of a signal lasts
const LIGHT_MS: u32 = 900;

impl Signal {
    /// How long to keep passing the signal to [`Painter::paint`]. The face stays surprised for longer than the light
    pub fn lasts_ms(self) -> u32 {
        match self {
            Self::On | Self::Off => LIGHT_MS,
            Self::Passed => 3_000,
        }
    }
}

/// Draws the pictures. Only the game of life remembers anything between frames
pub struct Painter {
    life: Life,
}

impl Painter {
    pub const fn new() -> Self {
        Self { life: Life { now: 0, before: 0, step: 0 } }
    }

    /// The picture at `ms`. `signal`: what happened, and how long ago (ms)
    pub fn paint(&mut self, art: Art, s: &Scene, ms: u32, signal: Option<(Signal, u32)>) -> Picture {
        let mut p = Picture::default();
        if art == Art::Off {
            return p;
        }
        if art == Art::Life {
            self.life.advance(ms);
        }
        let text = Text::temperature(s.deci_c);
        let signal = signal.filter(|(what, t)| *t < what.lasts_ms());
        let wow = matches!(signal, Some((Signal::Passed, _)));
        for (y, row) in p.iter_mut().enumerate() {
            for (x, px) in row.iter_mut().enumerate() {
                let under = match art {
                    Art::Off => BLACK,
                    Art::Face => face(x, y, s, wow, ms),
                    Art::Fire => fire(x, y, s, ms),
                    Art::Left => left(x, y, s, ms),
                    Art::Sky => sky(x, y, s, ms),
                    Art::Wave => wave(x, y, s, ms),
                    Art::Rain => rain(x, y, s, ms),
                    Art::Heart => heart(x, y, s, ms),
                    Art::Eq => eq(x, y, s, ms),
                    Art::Digit => digit(x, y, s, &text, ms),
                    Art::Clock => clock(x, y, s, ms),
                    Art::Snake => snake(x, y, s, ms),
                    Art::Radar => radar(x, y, s, ms),
                    Art::Life => self.life.color(x, y),
                    Art::Works => works(x, y, ms),
                    Art::Rainbow => dim(hue((x + y) as u32 * 28 + turn(ms, 194) * 360 / 1024), 205),
                };
                *px = match signal.filter(|s| s.1 < LIGHT_MS) {
                    Some((Signal::On, t)) => ring(x, y, true, t).unwrap_or(under),
                    Some((Signal::Off, t)) => ring(x, y, false, t).unwrap_or(BLACK),
                    Some((Signal::Passed, t)) => sweep(x, t).unwrap_or(under),
                    None => under,
                };
            }
        }
        p
    }
}

impl Default for Painter {
    fn default() -> Self {
        Self::new()
    }
}

/// `c` at `k`/256 of its brightness
fn dim(c: Rgb, k: u32) -> Rgb {
    c.map(|v| (u32::from(v) * k.min(256)).div_ceil(256) as u8)
}

/// 0 to 256 and back once per `period` ms, slow at both ends
fn breath(ms: u32, period: u32) -> u32 {
    let t = (ms % period) * 512 / period;
    let t = if t > 256 { 512 - t } else { t };
    t * t * (768 - 2 * t) / (256 * 256)
}

/// A ring that opens on ON and closes on OFF
fn ring(x: usize, y: usize, on: bool, t: u32) -> Option<Rgb> {
    let d = far(x, y, 512, 512);
    let r = t * 1100 / 1000;
    let r = if on { r } else { 770u32.saturating_sub(r) };
    let near = u32::abs_diff(d, r);
    (near < 220).then(|| dim(YELLOW, (256 - near) * if on { 4 } else { 2 } / 4))
}

/// A light crossing from left to right
fn sweep(x: usize, t: u32) -> Option<Rgb> {
    let near = (x as u32 * 256 + 256).abs_diff(t * 7 * 256 / LIGHT_MS);
    (near < 256).then(|| dim(WHITE, 256 - near / 2))
}

/// Surprised when someone passes; smiles while ON, sleeps at night, red when the meter has stopped arriving
fn face(x: usize, y: usize, s: &Scene, wow: bool, ms: u32) -> Rgb {
    let asleep = !s.on && !s.lost && s.minute.is_some_and(|m| !(6 * 60..23 * 60).contains(&m));
    let color = match () {
        () if s.lost => RED,
        () if s.on => YELLOW,
        () if asleep => dim(BLUE, 60 + breath(ms, 4_000) / 2),
        () => CYAN,
    };
    let eye = y == 1 && (x == 1 || x == 3);
    if wow && !s.lost {
        // Tall white eyes and an open mouth. The empty row in between is what makes it look like a face
        return match (x, y) {
            (1 | 3, 0 | 1) => WHITE,
            (1..=3, 3 | 4) => [20, 5, 1],
            _ => BLACK,
        };
    }
    let open = asleep || ms % 4_000 >= 180;
    let middle = (1..4).contains(&x);
    let mouth = match () {
        () if asleep => y == 3 && x == 2,
        () if s.on => y == 3 && !middle || y == 4 && middle,
        () => y == 3 && middle,
    };
    if eye && open || mouth {
        color
    } else {
        BLACK
    }
}

/// Flames; higher when the room is warmer
fn fire(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    const STEP: u32 = 170;
    let x = x as u32;
    // Each column moves on its own: a random height every STEP ms, and a straight line in between
    let t = ms.wrapping_add(x * 61);
    let noise = |n: u32| {
        let h = (n.wrapping_mul(0x9E37_79B1) ^ x.wrapping_mul(0x85EB_CA6B)).wrapping_mul(0xC2B2_AE35);
        h >> 24
    };
    let (n, f) = (t / STEP, t % STEP);
    let wild = (noise(n) * (STEP - f) + noise(n + 1) * f) / STEP; // 0..=255
    // 12 °C or less: low, 30 °C or more: full height (in 1/256 rows)
    let warm = (i32::from(s.deci_c.unwrap_or(210)) - 120).clamp(0, 180) as u32;
    let tall = (400 + warm * 5) * (150 + wild * 106 / 255) / 256;
    let tall = tall * (256 - 34 * x.abs_diff(2)) / 256;
    let Some(v) = tall.checked_sub((4 - y as u32) * 256).filter(|&v| v > 0) else { return BLACK };
    // From the tip down: dark red, orange, yellow
    [(5 + v / 20).min(20) as u8, (v.saturating_sub(90) / 60).min(12) as u8, 0]
}

/// Time left as a bar that gets shorter; breathes if there is no time limit
fn left(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    if !(1..4).contains(&x) {
        return BLACK;
    }
    let up = 4 - y as u32;
    match s.left {
        _ if !s.on => if up == 0 && x == 2 { DIM } else { BLACK },
        None => dim(YELLOW, 90 + breath(ms.wrapping_add(up * 250), 3_000) * 166 / 256),
        Some(left) => {
            let rows = (u32::from(left.min(1000)) * 5).div_ceil(1000).max(1);
            match up + 1 {
                n if n < rows => YELLOW,
                n if n == rows => dim(YELLOW, 60 + breath(ms, 1_600) * 196 / 256),
                _ => BLACK,
            }
        }
    }
}

/// How far into a circle of 1024 we are at `ms`, going round `mhz` times per 1000 s
fn turn(ms: u32, mhz: u32) -> u32 {
    (u64::from(ms) * u64::from(mhz) * 1024 / 1_000_000 % 1024) as u32
}

/// Sine: a circle is 1024, the result -256..=256
fn sin(phase: u32) -> i32 {
    let q = (phase % 512) as i32;
    let v = q * (512 - q) / 256;
    if phase % 1024 < 512 { v } else { -v }
}

/// Distance from a pixel to a point, in 1/256 pixels
fn far(x: usize, y: usize, px: i32, py: i32) -> u32 {
    let (dx, dy) = ((x as i32 * 256 - px).unsigned_abs(), (y as i32 * 256 - py).unsigned_abs());
    (dx * dx + dy * dy).isqrt()
}

/// A full color for an angle in degrees (0 red, 120 green, 240 blue)
fn hue(deg: u32) -> Rgb {
    [0, 240, 120].map(|n| {
        let k = ((deg + n) % 360) as i32;
        let a = (k - 90).min(270 - k).clamp(-30, 30);
        ((30 - a) * 20 / 60) as u8
    })
}

/// Blue when cold (17 °C), red when hot (33 °C)
fn warmth(deci_c: i16) -> Rgb {
    hue(((330 - i32::from(deci_c)) * 14 / 10).clamp(0, 225) as u32)
}

/// The value it needs has not arrived yet: a slow dot in the middle
fn waiting(x: usize, y: usize, ms: u32) -> Rgb {
    if (x, y) == (2, 2) { dim(DIM, 100 + breath(ms, 3_000) * 156 / 256) } else { BLACK }
}

/// The sun by day and the moon by night, moving from left to right; stars at night
fn sky(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    let Some(m) = s.minute.map(|m| i32::from(m % 1440)) else { return waiting(x, y, ms) };
    let day = (360..1080).contains(&m);
    // How much of the day (or night) has passed, in 1/256
    let part = (m + 1080) % 1440 % 720 * 256 / 720;
    let near = 256u32.saturating_sub(far(x, y, part * 4, 819 - 3 * sin(part as u32 * 2)) * 10 / 13) as i32;
    let (body, back) = if day {
        // Orange near sunrise and sunset, blue at noon
        let noon = ((m - 360).min(1080 - m) * 256 / 120).min(256);
        (YELLOW, [7 * (256 - noon) / 256, 2 + 3 * noon / 256, 3 + 7 * noon / 256])
    } else {
        const STARS: [(usize, usize); 5] = [(4, 1), (0, 2), (3, 2), (1, 3), (3, 4)];
        let v = if STARS.contains(&(x, y)) { 4 + 4 * sin(turn(ms, 318) + (x * 490 + y * 163) as u32) / 256 } else { 0 };
        (WHITE, [v, v, v + 2])
    };
    // The light glows a little
    let body = dim(body, 190 + breath(ms, 5_000) * 66 / 256);
    [0, 1, 2].map(|i| ((back[i] * (256 - near) + i32::from(body[i]) * near) / 256).clamp(0, 20) as u8)
}

/// The color is the temperature; the more humid, the faster
fn wave(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    let Some(t) = s.deci_c else { return waiting(x, y, ms) };
    // In steps of 10 %, or the wave would jump each time the humidity changes a little
    let mhz = 95 + u32::from(s.hum.unwrap_or(50) / 10) * 53;
    let v = 128 + sin((x * 147 + y * 98) as u32 + 1024 - turn(ms, mhz)) / 2;
    dim(warmth(t), 31 + v as u32 * 205 / 256)
}

/// The more humid, the more drops
fn rain(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    let dry = 95u64.saturating_sub(u64::from(s.hum.unwrap_or(50)));
    let fallen = u64::from(ms) * [4, 7, 6, 5, 4][x] * 256 / 1000 + x as u64 * 947;
    let drop = (fallen % (1280 + dry * 43)) as u32;
    match drop.checked_sub(y as u32 * 256) {
        Some(d) if d < 512 => dim([5, 12, 20], 256 - d / 2),
        _ => [0, 0, 1],
    }
}

/// Beats faster while the plug is ON
fn heart(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    const SHAPE: [u8; 5] = [0b01010, 0b11111, 0b11111, 0b01110, 0b00100];
    if SHAPE[y] >> x & 1 == 0 {
        return BLACK;
    }
    let period = if s.on { 667 } else { 1250 };
    let part = ms % period * 256 / period;
    let beat = |f: u32| 256u32.saturating_sub(2 * f).pow(2) / 256;
    dim([20, 2, 4], 64 + (beat(part) + beat((part + 179) % 256) * 7 / 10).min(256) * 180 / 256)
}

/// From the left: temperature and humidity, the same of one more meter, power
fn eq(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    let warm = |t: Option<i16>| t.map_or(0, |t| (i32::from(t) - 100) * 1280 / 220);
    let damp = |h: Option<u8>| h.map_or(0, |h| i32::from(h) * 1280 / 100);
    let v = match x {
        0 => warm(s.deci_c),
        1 => damp(s.hum),
        2 => warm(s.other.map(|o| o.0)),
        3 => damp(s.other.map(|o| o.1)),
        _ => i32::from(s.deci_w) * 1280 / 500,
    };
    let x = x as u32;
    let bounce = sin(turn(ms, 796) + x * 310) * sin(turn(ms, 493) + x * 163) / 320;
    let up = 4 - y as i32;
    if up * 256 >= (v + bounce).max(154) {
        return BLACK;
    }
    match up {
        4 => [17, 2, 1],
        3 => [17, 12, 1],
        _ => [2, 16, 7],
    }
}

/// The temperature as text, e.g. "-5.2"
struct Text {
    chars: [u8; 6],
    len: usize,
}

impl Text {
    fn temperature(deci_c: Option<i16>) -> Self {
        let mut t = Self { chars: [0; 6], len: 0 };
        let Some(v) = deci_c else {
            t.push(b'-');
            t.push(b'-');
            return t;
        };
        if v < 0 {
            t.push(b'-');
        }
        // Meters report no more than 3 digits
        let v = v.unsigned_abs().min(999);
        if v >= 100 {
            t.push(b'0' + (v / 100) as u8);
        }
        t.push(b'0' + (v / 10 % 10) as u8);
        t.push(b'.');
        t.push(b'0' + (v % 10) as u8);
        t
    }
    fn push(&mut self, c: u8) {
        self.chars[self.len] = c;
        self.len += 1;
    }
}

/// The temperature, one character at a time
/// 3x5 digits, from the top left
const DIGITS: [u16; 10] = [31599, 11415, 29671, 29647, 23497, 31183, 31215, 29257, 31727, 31695];

/// How the thing on a [`card`] is doing
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Look {
    /// A plug that is OFF, or a Bot ready to press
    Ready,
    On,
    /// Turning ON or OFF, or pressing
    Busy,
    /// Not heard
    Lost,
}

/// What the button operates: a small plug or robot, and under it one dot per thing to choose from.
/// `age`: ms since it was picked (it slides in)
pub fn card(bot: bool, look: Look, i: usize, of: usize, age: u32) -> Picture {
    const PLUG: [u8; 4] = [0b01010, 0b01010, 0b11111, 0b01110];
    const ROBOT: [u8; 4] = [0b00100, 0b11111, 0b11111, 0b01110];
    let up_down = |low: u32, every: u32| {
        let (at, half) = (age % every, every / 2);
        (low + (20 - low) * if at < half { at } else { every - at } / half) as u8
    };
    let blink = age % 300 < 150;
    let shape = if bot { ROBOT } else { PLUG };
    let slide = 4u32.saturating_sub(age / 50) as usize;
    let first = (5 - of.min(5)) / 2;
    core::array::from_fn(|y| {
        core::array::from_fn(|x| {
            if y == 4 {
                let here = of > 1 && (first..first + of).contains(&x);
                return if !here { BLACK } else if x == first + i { [18, 18, 18] } else { [3, 3, 3] };
            }
            let Some(x) = x.checked_sub(slide) else { return BLACK };
            if shape[y] >> (4 - x) & 1 == 0 {
                return BLACK;
            }
            match (look, bot, y) {
                (Look::Lost, ..) => [8, 0, 0],
                // The antenna glows while pressing; the eyes shut now and then
                (_, true, 0) => if look == Look::Busy && !blink { BLACK } else { [20, 8, 0] },
                (_, true, 2) if x % 2 == 1 => if age % 2500 > 2350 { [0, 5, 14] } else { [18, 18, 18] },
                (_, true, _) => [0, 5, 14],
                // The pins show that something is going on
                (Look::Busy, false, 0 | 1) if !blink => BLACK,
                (Look::Busy, false, _) => [16, 8, 0],
                (Look::On, false, _) => [0, up_down(8, 1600), 2],
                (Look::Ready, false, _) => [7, 7, 8],
            }
        })
    })
}

fn digit(x: usize, y: usize, s: &Scene, text: &Text, ms: u32) -> Rgb {
    const EACH: u32 = 900;
    // One blank at the end tells where it starts
    let (i, into) = ((ms / EACH) as usize % (text.len + 1), ms % EACH);
    if i == text.len || into > EACH * 82 / 100 || !(1..4).contains(&x) {
        return BLACK;
    }
    // 3x5, from the top left
    let glyph: u16 = match text.chars[i] {
        b'.' => 0b000_000_000_000_010,
        b'-' => 0b000_000_111_000_000,
        c => DIGITS[usize::from(c - b'0') % 10],
    };
    if glyph >> (14 - y * 3 - (x - 1)) & 1 == 1 {
        s.deci_c.map_or(RED, warmth)
    } else {
        BLACK
    }
}

/// Binary clock: two columns for hours, two for minutes, 1-2-4-8 from the bottom
fn clock(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    let Some(m) = s.minute else { return waiting(x, y, ms) };
    let (h, m) = (m / 60, m % 60);
    let v = match x {
        0 => h / 10,
        1 => h % 10,
        3 => m / 10,
        4 => m % 10,
        _ => return if y % 2 == 1 && ms % 2_000 < 1_000 { [6, 6, 6] } else { BLACK },
    };
    match 4 - y {
        4 => BLACK,
        b if v >> b & 1 == 0 => [1, 1, 1],
        _ if x < 2 => YELLOW,
        _ => [4, 15, 18],
    }
}

/// Longer while the plug is ON
fn snake(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    let len = if s.on { 5 } else { 3 };
    // It goes to the end along the rows, and back
    let at = (y * 5 + if y % 2 == 1 { 4 - x } else { x }) as i32;
    let head = (ms / 167 % (50 + 2 * len) as u32) as i32;
    match [head - at, head - len - (49 - at)].into_iter().find(|v| (0..len).contains(v)) {
        Some(0) => WHITE,
        Some(v) => dim([4, 20, 7], (256 - v * 205 / len) as u32),
        None => BLACK,
    }
}

/// A beam going round; the devices heard are dots (8 at most)
fn radar(x: usize, y: usize, s: &Scene, ms: u32) -> Rgb {
    #[rustfmt::skip]
    const ANGLE: [u32; 25] = [
        640, 692, 768, 844, 896,
        588, 640, 768, 896, 948,
        512, 512,   0,   0,   0,
        436, 384, 256, 128,  76,
        384, 332, 256, 180, 128,
    ];
    const DOTS: [usize; 8] = [1, 18, 9, 21, 5, 14, 3, 15];
    if (x, y) == (2, 2) {
        return [12, 13, 14];
    }
    let at = y * 5 + x;
    let since = (turn(ms, 350) + 1024 - ANGLE[at]) % 1024;
    let fade = |gone: u32| (256 - since.min(gone) * 256 / gone).pow(2) / 256;
    if DOTS.iter().take(usize::from(s.devices)).any(|&d| d == at) {
        dim(WHITE, 38 + fade(800) * 218 / 256)
    } else {
        dim([0, 12, 5], fade(460))
    }
}

/// Conway's game of life on a board whose edges meet. One bit per cell
struct Life {
    now: u32,
    before: u32,
    step: u32,
}

impl Life {
    const CELLS: u32 = (1 << 25) - 1;

    fn advance(&mut self, ms: u32) {
        let step = ms / 500;
        if step == self.step && self.now != 0 {
            return;
        }
        self.step = step;
        let next = Self::next(self.now);
        self.before = self.now;
        // Died out, stopped moving, or 15 seconds have passed: new cells are born
        let born = next == 0 || next == self.now || step.is_multiple_of(30);
        self.now = if born { next | Self::some(ms) } else { next };
    }

    /// About 2 cells in 5
    fn some(seed: u32) -> u32 {
        let mut r = seed | 1;
        (0..25).fold(0, |cells, i| {
            r ^= r << 13;
            r ^= r >> 17;
            r ^= r << 5;
            cells | u32::from(r >> 16 & 0xFF < 102) << i
        }) & Self::CELLS | 1 << 12
    }

    fn next(now: u32) -> u32 {
        (0..25).fold(0, |cells, i| {
            let around = (0..9).filter(|&n| n != 4 && {
                let (y, x) = ((i / 5 + n / 3 + 4) % 5, (i % 5 + n % 3 + 4) % 5);
                now >> (y * 5 + x) & 1 == 1
            });
            let n = around.count();
            cells | u32::from(n == 3 || n == 2 && now >> i & 1 == 1) << i
        })
    }

    fn color(&self, x: usize, y: usize) -> Rgb {
        let on = |cells: u32| cells >> (y * 5 + x) & 1 == 1;
        match () {
            () if on(self.now) => [5, 18, 8],
            () if on(self.before) => [1, 3, 6],
            () => BLACK,
        }
    }
}

/// Fireworks: one every 2 seconds, each in another color
fn works(x: usize, y: usize, ms: u32) -> Rgb {
    let (n, f) = (ms / 2_000, (ms % 2_000 * 256 / 2_000) as i32);
    let cx = 1 + n % 3 * 7 % 3;
    if f < 90 {
        let near = (y as i32 * 256 - (1152 - f * 10)).abs() < 180;
        return if x as u32 == cx && near { dim(WHITE, 205) } else { BLACK };
    }
    let a = ((f - 90) * 256 / 166) as u32;
    let d = far(x, y, cx as i32 * 256, 384);
    let color = hue(n % 360 * 137);
    if d.abs_diff(a * 4) < 205 {
        dim(color, 256 - a * 4 / 5)
    } else if d < a * 4 && (x as u32 * 3 + y as u32 * 5 + n % 4).is_multiple_of(4) {
        dim(color, (256 - a) * 3 / 5)
    } else {
        BLACK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ON: Scene = Scene {
        on: true,
        left: Some(1000),
        deci_w: 180,
        deci_c: Some(230),
        hum: Some(45),
        other: Some((210, 60)),
        devices: 5,
        lost: false,
        minute: Some(12 * 60),
    };
    const OFF: Scene = Scene { on: false, left: None, ..ON };

    fn paint(art: Art, s: &Scene, ms: u32, signal: Option<(Signal, u32)>) -> Picture {
        Painter::new().paint(art, s, ms, signal)
    }
    fn lit(p: &Picture) -> usize {
        p.iter().flatten().filter(|c| **c != BLACK).count()
    }
    fn total(art: Art, s: Scene) -> usize {
        (0..200).map(|i| lit(&paint(art, &s, i * 37, None))).sum()
    }

    #[test]
    fn cards_differ_and_stay_dim() {
        let looks = [Look::Ready, Look::On, Look::Busy, Look::Lost];
        for bot in [false, true] {
            for (a, look) in looks.into_iter().enumerate() {
                for age in 0..5000 {
                    assert!(card(bot, look, 1, 4, age).iter().flatten().flatten().all(|&v| v <= MAX));
                }
                for other in &looks[a + 1..] {
                    assert!(bot || card(bot, look, 0, 2, 1000) != card(bot, *other, 0, 2, 1000));
                }
            }
        }
        assert_ne!(card(false, Look::On, 0, 3, 1000), card(false, Look::On, 1, 3, 1000)); // the dots
        assert_eq!(card(true, Look::Ready, 0, 1, 1000)[4], [BLACK; 5]); // nothing to choose from
        card(false, Look::On, 6, 7, u32::MAX); // more than fit: no panic
    }

    #[test]
    fn never_too_bright() {
        // Also at the limits of every value: no overflow, no index out of range
        let nothing = Scene::default();
        let least = Scene { on: true, left: Some(0), deci_c: Some(i16::MIN), hum: Some(0), other: Some((i16::MIN, 0)), minute: Some(0), ..nothing };
        let most = Scene {
            on: true,
            left: Some(u16::MAX),
            deci_w: u16::MAX,
            deci_c: Some(i16::MAX),
            hum: Some(u8::MAX),
            other: Some((i16::MAX, u8::MAX)),
            devices: u8::MAX,
            lost: true,
            minute: Some(u16::MAX),
        };
        for art in Art::ALL {
            let mut painter = Painter::new();
            for s in [nothing, least, most, ON, OFF] {
                for ms in (0..20_000).step_by(97).chain([u32::MAX - 500, u32::MAX]) {
                    for signal in [None, Some((Signal::On, ms % 1_000)), Some((Signal::Off, ms % 1_000)), Some((Signal::Passed, ms % 1_000)), Some((Signal::On, u32::MAX))] {
                        let p = painter.paint(art, &s, ms, signal);
                        assert!(p.iter().flatten().flatten().all(|&v| v <= MAX), "{art:?} {s:?} {ms}");
                    }
                }
            }
        }
    }

    #[test]
    fn all_move_and_none_stays_dark() {
        for art in Art::ALL.into_iter().filter(|&a| a != Art::Off) {
            for s in [ON, Scene { left: None, ..ON }, Scene::default()] {
                let mut painter = Painter::new();
                let all: Vec<_> = (0..100).map(|i| painter.paint(art, &s, i * 60, None)).collect();
                assert!(all.iter().any(|p| lit(p) > 0), "{art:?}");
                // Nothing to count down, or nothing to measure
                let still = !s.on && matches!(art, Art::Left | Art::Eq);
                assert!(all.iter().any(|p| p != &all[0]) || still, "{art:?}");
            }
        }
    }

    #[test]
    fn math() {
        assert_eq!([0, 256, 512, 768, 1024].map(sin), [0, 256, 0, -256, 0]);
        assert_eq!([0, 120, 240, 360].map(hue), [[20, 0, 0], [0, 20, 0], [0, 0, 20], [20, 0, 0]]);
        assert_eq!((warmth(400), warmth(330)), ([20, 0, 0], [20, 0, 0]));
        assert_eq!((far(2, 2, 512, 512), far(0, 2, 512, 512), far(1, 1, 512, 512)), (0, 512, 362));
    }

    #[test]
    fn sun_and_moon_cross_the_sky() {
        let brightest = |minute| {
            let p = paint(Art::Sky, &Scene { minute: Some(minute), ..OFF }, 0, None);
            let sum = |i: usize| p[i / 5][i % 5].iter().map(|&v| u32::from(v)).sum::<u32>();
            let i = (0..25).max_by_key(|&i| sum(i)).unwrap();
            (i % 5, i / 5)
        };
        assert_eq!([365, 720, 1075].map(brightest), [(0, 3), (2, 0), (4, 3)]); // sun
        assert_eq!([1085, 0, 355].map(brightest), [(0, 3), (2, 0), (4, 3)]); // moon
    }

    #[test]
    fn texts() {
        let text = |t| {
            let t = Text::temperature(t);
            String::from_utf8(t.chars[..t.len].to_vec()).unwrap()
        };
        let all = [Some(234), Some(5), Some(-52), Some(-123), Some(i16::MIN), None].map(text);
        assert_eq!(all, ["23.4", "0.5", "-5.2", "-12.3", "-99.9", "--"]);
        // "2" of 23.4 (its columns 1 to 3)
        let p = paint(Art::Digit, &ON, 0, None);
        let rows = p.map(|r| r.map(|c| if c == BLACK { '.' } else { '#' }).iter().collect::<String>());
        assert_eq!(rows, [".###.", "...#.", ".###.", ".#...", ".###."]);
    }

    #[test]
    fn binary_clock() {
        let p = paint(Art::Clock, &Scene { minute: Some(19 * 60 + 42), ..OFF }, 0, None);
        let col = |x: usize| (0..4).filter(|b| p[4 - b][x] != [1, 1, 1]).map(|b| 1 << b).sum::<u32>();
        assert_eq!([0, 1, 3, 4].map(col), [1, 9, 4, 2]);
    }

    #[test]
    fn life_goes_on() {
        // A row of three turns into a column of three
        assert_eq!(Life::next(0b111 << 11), 1 << 7 | 1 << 12 | 1 << 17);
        let mut painter = Painter::new();
        for i in 0..2_000 {
            let p = painter.paint(Art::Life, &OFF, i * 500, None);
            assert!(lit(&p) > 0, "{i}");
        }
    }

    #[test]
    fn follows_the_plug_and_the_room() {
        assert!(total(Art::Snake, ON) > total(Art::Snake, OFF));
        assert!(total(Art::Eq, Scene { deci_w: 500, ..ON }) > total(Art::Eq, Scene { deci_w: 0, ..ON }));
        let drops = |h| {
            let s = Scene { hum: Some(h), ..OFF };
            let at = |i: u32| paint(Art::Rain, &s, i * 37, None).iter().flatten().filter(|c| c[1] > 0).count();
            (0..500).map(at).sum::<usize>()
        };
        assert!(drops(90) > drops(50) && drops(50) > drops(20));
        let dots = |n| paint(Art::Radar, &Scene { devices: n, ..OFF }, 0, None).iter().flatten().filter(|c| c[0] > 0).count();
        assert_eq!([0, 3, 20].map(dots), [1, 4, 9]);
    }

    #[test]
    fn faces_differ_and_blink() {
        let at = |s: Scene| paint(Art::Face, &s, 1_000, None);
        let night = Scene { minute: Some(120), ..OFF };
        let all = [at(ON), at(OFF), at(night), at(Scene { lost: true, ..OFF }), paint(Art::Face, &night, 1_000, Some((Signal::Passed, 1_000)))];
        for (i, a) in all.iter().enumerate() {
            assert!(all[i + 1..].iter().all(|b| a != b));
        }
        assert_eq!(paint(Art::Face, &OFF, 4_100, None)[1], [BLACK; 5]);
        assert_ne!(paint(Art::Face, &night, 4_100, None)[1], [BLACK; 5]); // asleep: no blinking
        assert_eq!(at(Scene { minute: None, ..OFF }), at(OFF)); // clock not set
    }

    #[test]
    fn fire_grows_with_warmth() {
        let warm = |t| total(Art::Fire, Scene { deci_c: Some(t), ..OFF });
        assert!(warm(120) < warm(200) && warm(200) < warm(280));
        // Always some fire, never a full screen
        for i in 0..500 {
            let n = lit(&paint(Art::Fire, &Scene { deci_c: Some(-50), ..OFF }, i * 41, None));
            assert!((3..25).contains(&n), "{n}");
        }
    }

    #[test]
    fn bar_gets_shorter() {
        let n = |left| lit(&paint(Art::Left, &Scene { left: Some(left), ..ON }, 0, None));
        assert_eq!([1000, 801, 800, 401, 400, 1, 0].map(n), [15, 15, 12, 9, 6, 3, 3]);
        assert_eq!(lit(&paint(Art::Left, &OFF, 0, None)), 1);
        assert_eq!(lit(&paint(Art::Left, &Scene { left: None, ..ON }, 0, None)), 15);
    }

    #[test]
    fn signal_is_short() {
        let (plain, at) = (paint(Art::Face, &ON, 1_000, None), |s, t| paint(Art::Face, &ON, 1_000, Some((s, t))));
        for s in [Signal::On, Signal::Off, Signal::Passed] {
            assert_ne!(at(s, 300), plain);
            assert_eq!(at(s, s.lasts_ms()), plain);
            assert_eq!(lit(&paint(Art::Off, &ON, 0, Some((s, 300)))), 0);
        }
    }

    #[test]
    fn names_and_codes() {
        for a in Art::ALL {
            assert_eq!((Art::from_name(a.name()), Art::from_code(a as u8)), (Some(a), Some(a)));
        }
        assert_eq!((Art::from_name("x"), Art::from_code(99)), (None, None));
    }
}
