//! The character with something warm (in summer something cool) in its hands. Its pictures and the digits come from ../art/make.py
use sbl_core::screen::{Season, View};

use crate::look::{floor, sin, Rgb};
use crate::{Band, BAND_LINES, SIDE};

static DATA: &[u8; 4 * ONE] = include_bytes!("anime.bin");
/// One season: colors with and without the light of the stove, dots, two faces; colors and dots asleep.
/// The colors are made for this display (see make.py)
const ONE: usize = 3 * COLORS + 2 * DOTS + 2 * PART;
const COLORS: usize = 256 * 3;
const DOTS: usize = SIDE * SIDE;
/// The part of the face that changes
const FACE: (usize, usize, usize, usize) = (64, 50, 36, 26);
const PART: usize = FACE.2 * FACE.3;

/// Its colors as red, green and blue in one number. Not kept as such: there would be 12 KB of them
type Table = [u32; 256];
fn table(colors: &[u8]) -> Table {
    core::array::from_fn(|i| u32::from_be_bytes([0, colors[i * 3], colors[i * 3 + 1], colors[i * 3 + 2]]))
}

/// How the character holds itself at one moment. The pictures stay as they are: they are bent, by parts of a dot
#[derive(Default)]
struct Pose {
    /// How far the top of the head leans to the right (dots)
    lean: f32,
    /// The ends of the hair, which come after
    hair: f32,
    /// The face turns to the right: eyes and mouth move more than the head
    turn: f32,
    /// Head and body, down
    nod: f32,
    breath: f32,
    /// How far the eyes are shut, 0 to 1
    shut: f32,
}

/// 0 below 0, 1 above 1, and smooth between
fn soft(k: f32) -> f32 {
    let k = k.clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}
/// Rises and falls within `lasts`, once in `every`. `at`: when
fn once(t: f32, every: f32, at: f32, lasts: f32) -> f32 {
    let u = t % every - at;
    soft(u / 0.35) * soft((lasts - u) / 0.35)
}
/// A round hill: 1 in the middle, 0 from (`w`, `h`) on
fn round(x: f32, y: f32, w: f32, h: f32) -> f32 {
    let far = (x * x) / (w * w) + (y * y) / (h * h);
    if far < 1.0 { (1.0 - far) * (1.0 - far) } else { 0.0 }
}

impl Pose {
    fn awake(t: f32, lit: f32, cold: bool, joy: f32) -> Self {
        // Never quite the same again soon: the times have no common measure
        let look = once(t, 11.3, 3.0, 2.2) - once(t, 11.3, 7.4, 1.8);
        let smile = once(t, 17.9, 12.0, 2.4) * lit;
        let wink = |every: f32, at: f32| {
            let u = (t % every - at) / 0.22;
            (1.0 - (u * 2.0 - 1.0).abs()).max(0.0) * 1.7
        };
        let shake = if cold { sin(t * 38.0) * 0.35 * soft(once(t, 5.0, 0.6, 2.4) + 0.25) } else { 0.0 };
        let sway = |t: f32| sin(t * 0.83) * 1.1 + sin(t * 0.37 + 1.0) * 0.8;
        Self {
            lean: sway(t) + look * 0.8 + smile * 2.2 * sin(t * 3.4) + shake,
            hair: (sway(t - 0.55) - sway(t)) * 1.6 + sin(t * 1.9) * 0.45 + joy * sin(t * 16.0) * 1.2,
            turn: look * 1.9 + sin(t * 0.37 + 1.0) * 0.5,
            nod: 0.9 * once(t, 23.0, 5.5, 0.9) + smile * 0.6 - joy * 3.4,
            breath: sin(t * 1.6) * 0.75,
            shut: wink(4.2, 0.0).max(wink(13.7, 0.5)).max(smile * 1.4).max(joy * 1.6).min(1.0),
        }
    }

    fn asleep(t: f32) -> Self {
        Self { lean: sin(t * 0.8) * 0.5, hair: sin(t * 0.8 - 0.7) * 0.4, breath: sin(t * 0.8) * 1.3, nod: sin(t * 0.8 + 0.5) * 0.7, ..Self::default() }
    }

    /// Where the dot shown at (`x`, `y`) comes from, as a way from there
    fn from(&self, x: f32, y: f32) -> (f32, f32) {
        // Only the character: the room is blurred, but its lines would be seen to move
        let here = soft((x - 48.0) / 9.0) * soft((126.0 - x) / 8.0);
        let head = here * soft((84.0 - y) / 18.0) * soft((y - 14.0) / 10.0);
        let ends = round(x - 62.0, y - 66.0, 15.0, 20.0) + round(x - 113.0, y - 64.0, 15.0, 24.0);
        let face = round(x - 82.0, y - 65.0, 27.0, 21.0);
        let chest = here * round(x - 84.0, y - 96.0, 60.0, 46.0);
        let dx = head * self.lean * (84.0 - y) / 52.0 + ends * self.hair + face * self.turn;
        let dy = (head + chest * 0.4).min(1.0) * self.nod - chest * self.breath - head * self.breath * 0.7;
        (-dx, -dy)
    }
}

/// Dots between the points where the way is worked out
const STEP: usize = 8;
const POINTS: usize = SIDE / STEP + 1;

/// Between four dots, each in its color. `x`, `y`: 1/256 dots
#[inline(always)]
fn sample(x: i32, y: i32, color: impl Fn(usize, usize) -> u32) -> u32 {
    const END: i32 = SIDE as i32 * 256 - 257;
    let (x, y) = (x.clamp(0, END), y.clamp(0, END));
    let (i, j, u, v) = ((x >> 8) as usize, (y >> 8) as usize, (x & 255) as u32, (y & 255) as u32);
    if u | v == 0 {
        return color(i, j);
    }
    // Parts of 256. Red and blue are worked out together: what is between them is room enough
    let both = (u * v) >> 8;
    let parts = [(color(i, j), 256 - u - v + both), (color(i + 1, j), u - both), (color(i, j + 1), v - both), (color(i + 1, j + 1), both)];
    let (mut rb, mut g) = (0, 0);
    for (c, part) in parts {
        rb += (c & 0xFF_00FF) * part;
        g += (c & 0xFF00) * part;
    }
    ((rb >> 8) & 0xFF_00FF) | ((g >> 8) & 0xFF00)
}

/// `k` of 256 of `a`, the rest of `b`
#[inline(always)]
fn between(a: u32, b: u32, k: u32) -> u32 {
    let of = |mask: u32| ((a & mask) * k + (b & mask) * (256 - k)) >> 8 & mask;
    of(0xFF_00FF) | of(0xFF00)
}

pub(crate) fn draw(to: &mut Band, v: &View, t: f32, hour: f32, lit: f32) {
    let season = v.season;
    let (cold, hot) = (v.deci_c.is_some_and(|d| d < 180), v.deci_c.is_some_and(|d| d >= 290));
    let one = &DATA[ONE * (season as usize - Season::Spring as usize)..][..ONE];
    let (warm, rest) = one.split_at(COLORS);
    let (cool, rest) = rest.split_at(COLORS);
    let (base, rest) = rest.split_at(DOTS);
    let (shut, rest) = rest.split_at(PART);
    let (chilly, rest) = rest.split_at(PART);
    let (moon, sleeping) = rest.split_at(COLORS);

    let late = !(6.0..22.0).contains(&hour);
    // Glad when the plug was turned ON just now
    let joy = if v.on { sin((v.since as f32 / 1000.0).min(1.0) * core::f32::consts::PI) } else { 0.0 };
    let up = Pose::awake(t, lit, cold, joy);
    let down = Pose::asleep(t);
    // How much of the picture of the sleeping one is seen
    let sleeps = if late { 1.0 - lit } else { 0.0 };
    let pose = if sleeps > 0.5 { &down } else { &up };
    let open = 256 - (pose.shut * 256.0) as u32;
    let eyes = if cold { chilly } else { base };
    let face = |colors: &Table, x: usize, y: usize| {
        let (fx, fy) = (x.wrapping_sub(FACE.0), y.wrapping_sub(FACE.1));
        let dot = y * SIDE + x;
        if fx >= FACE.2 || fy >= FACE.3 {
            return colors[usize::from(base[dot])];
        }
        let at = fy * FACE.2 + fx;
        between(colors[usize::from(eyes[if cold { at } else { dot }])], colors[usize::from(shut[at])], open)
    };
    // Rows where the eyes may come from. Elsewhere, and while they are wide open, there is nothing to look up
    let special = cold || open < 256;
    let awake = |colors: &Table, x: i32, y: i32| {
        if special && (FACE.0 as i32 - 2..(FACE.0 + FACE.2) as i32 + 2).contains(&(x >> 8)) && (FACE.1 as i32 - 2..(FACE.1 + FACE.3) as i32 + 2).contains(&(y >> 8)) {
            sample(x, y, |x, y| face(colors, x, y))
        } else {
            sample(x, y, |x, y| colors[usize::from(base[y * SIDE + x])])
        }
    };
    let with = (lit * 256.0) as u32;
    let bright = table(if with == 0 { if late { moon } else { cool } } else { warm });

    let ways = |y: usize| -> [(f32, f32); POINTS] { core::array::from_fn(|i| pose.from((i * STEP) as f32, y as f32)) };
    let mut above = ways(to.top as usize);
    for block in 0..BAND_LINES / STEP {
        let top = to.top as usize + block * STEP;
        let below = ways(top + STEP);
        for j in 0..STEP {
            let (y, k) = (top + j, j as f32 / STEP as f32);
            let way = |i: usize| {
                let to_dots = |a: f32, b: f32| ((a + (b - a) * k) * 256.0) as i32;
                (to_dots(above[i].0, below[i].0), to_dots(above[i].1, below[i].1))
            };
            let mut left = way(0);
            for i in 0..POINTS - 1 {
                let right = way(i + 1);
                for n in 0..STEP {
                    let along = |a: i32, b: i32| a + (b - a) * n as i32 / STEP as i32;
                    let x = i * STEP + n;
                    let (sx, sy) = (x as i32 * 256 + along(left.0, right.0), y as i32 * 256 + along(left.1, right.1));
                    let c = if with == 0 && late {
                        sample(sx, sy, |x, y| bright[usize::from(sleeping[y * SIDE + x])])
                    } else {
                        awake(&bright, sx, sy)
                    };
                    // On the way from one to the other, for a moment
                    let c = if with == 0 || with == 256 {
                        c
                    } else {
                        let one = |colors: &[u8], i: u8| {
                            let i = usize::from(i) * 3;
                            u32::from_be_bytes([0, colors[i], colors[i + 1], colors[i + 2]])
                        };
                        let dot = |x: usize, y: usize| {
                            let i = y * SIDE + x;
                            if late { one(moon, sleeping[i]) } else { one(cool, base[i]) }
                        };
                        between(c, sample(sx, sy, dot), with)
                    };
                    let [_, c @ ..] = c.to_be_bytes();
                    to.bytes[((y - to.top as usize) * SIDE + x) * 2..][..2].copy_from_slice(&Band::code(c));
                }
                left = right;
            }
        }
        above = below;
    }

    outside(to, season, t, hour);
    // The fire is never still
    let flicker = 0.07 + 0.05 * sin(t * 7.3) + 0.04 * sin(t * 11.9 + 1.0);
    if season != Season::Summer {
        glow(to, 122, 104, 44, [255, 120, 40], lit * flicker.max(0.0) * 2.2);
    }
    // Steam from the mug; there is none from a melon
    for i in 0..if season == Season::Summer { 0 } else { 4 } {
        let q = (t / 3.6 + i as f32 / 4.0) % 1.0;
        let x = 75.0 + sin(q * 5.0 + i as f32 * 2.0 + t * 0.3) * 3.4 + (i - 2) as f32 * 2.0;
        glow(to, floor(x), 92 - floor(q * 26.0), 3 + floor(q * 5.0), [255, 246, 232], sin(q * core::f32::consts::PI) * 0.38);
    }
    // The plug on the head lights up
    let (hx, hy) = pose.from(101.0, 38.0);
    let (hx, hy) = (101 - floor(hx + 0.5), 38 - floor(hy + 0.5));
    glow(to, hx, hy, 15 + floor(joy * 6.0), [255, 190, 70], lit * (0.55 + 0.08 * sin(t * 1.6)) + joy * 0.3);
    for i in 0..6 {
        // Sparks fly from it
        let turn = i as f32 * 1.047 + 0.4;
        let far = 8.0 + joy_time(v) * 18.0;
        sparkle(to, hx + floor(sin(turn) * far), hy + floor(sin(turn + 1.571) * far), [255, 226, 140], joy);
    }
    if sleeps < 0.5 {
        // A heart now and then, while she smiles
        let u = (t % 17.9 - 12.0) / 2.6;
        if (0.0..1.0).contains(&u) {
            heart(to, 56 + floor(sin(u * 7.0) * 2.0), 56 - floor(u * 16.0), sin(u * core::f32::consts::PI) * lit);
        }
        let blush = once(t, 17.9, 12.0, 2.4) * lit + joy + if cold { 0.5 } else { 0.0 };
        for x in [69, 94] {
            glow(to, x + floor(pose.turn + 0.5), 69, 7, [240, 80, 70], blush.min(1.0) * 0.4);
        }
        if cold {
            let q = t % 3.1 / 3.1;
            glow(to, 76 - floor(q * 14.0), 74 - floor(q * 5.0), 3 + floor(q * 6.0), [236, 244, 255], sin(q * core::f32::consts::PI) * 0.45);
        }
        if hot {
            let q = t % 2.6 / 2.6;
            let y = 52 + floor(q * q * 12.0);
            for (i, w) in [1, 1, 3, 3, 3, 1].into_iter().enumerate() {
                to.tint(101 - w / 2, y + i as i32, w, 1, [170, 224, 255], sin(q * core::f32::consts::PI) * 0.9);
            }
        }
    }
    if late && !v.on {
        for i in 0..2 {
            let q = (t / 4.4 + i as f32 * 0.5) % 1.0;
            let (x, y, w) = (54 - floor(q * 8.0) + floor(sin(q * 6.0) * 2.0), 54 - floor(q * 18.0), 5 + floor(q * 5.0));
            for k in 0..w {
                let a = sin(q * core::f32::consts::PI);
                to.tint(x + k, y, 1, 2, [230, 238, 255], a);
                to.tint(x + w - 1 - k, y + 1 + k, 2, 1, [230, 238, 255], a);
                to.tint(x + k, y + w, 1, 2, [230, 238, 255], a);
            }
        }
    }
}

/// How long ago the joy began, 0 to 1
fn joy_time(v: &View) -> f32 {
    (v.since as f32 / 1000.0).min(1.0)
}

/// A star of four points
fn sparkle(to: &mut Band, x: i32, y: i32, c: Rgb, a: f32) {
    for (i, a) in [(0, a), (1, a * 0.7), (2, a * 0.35)] {
        for (x, y) in [(x + i, y), (x - i, y), (x, y + i), (x, y - i)] {
            to.tint(x, y, 1, 1, c, a);
        }
    }
}

fn heart(to: &mut Band, x: i32, y: i32, a: f32) {
    for (j, row) in [0b0110110u8, 0b1111111, 0b1111111, 0b0111110, 0b0011100, 0b0001000].into_iter().enumerate() {
        for i in (0..7).filter(|i| row >> i & 1 == 1) {
            to.tint(x + i, y + j as i32, 1, 1, if j < 2 && i > 3 { [255, 176, 176] } else { [244, 84, 104] }, a);
        }
    }
}

/// What goes by outside, on the left where the character is not
fn outside(to: &mut Band, season: Season, t: f32, hour: f32) {
    let dark = !(6.0..18.5).contains(&hour);
    let (many, down, aside, c): (i32, f32, f32, Rgb) = match season {
        Season::Spring => (9, 7.0, 5.0, [255, 176, 200]),
        Season::Summer => (7, 0.0, 0.0, [214, 255, 110]),
        Season::Autumn => (6, 9.0, 6.0, [236, 120, 44]),
        Season::Winter => (16, 8.0, 2.0, [236, 242, 255]),
    };
    for i in 0..many {
        let n = i as f32;
        if season == Season::Summer {
            // Fireflies
            let (x, y) = (22.0 + sin(t * 0.31 + n * 2.1) * 20.0, 74.0 + sin(t * 0.43 + n * 1.3) * 30.0);
            let a = soft(sin(t * 1.3 + n * 1.7) * 0.5 + 0.5);
            glow(to, floor(x), floor(y), 5, c, a * 0.5);
            to.tint(floor(x), floor(y), 1, 1, [250, 255, 210], a);
            continue;
        }
        // Each at its own depth: the near ones are larger and faster
        let near = 0.6 + (i * 7 % 5) as f32 * 0.16;
        let y = (t * down * near + n * 23.7) % 54.0;
        let x = (n * 17.3 + t * aside * near + sin(t * 0.9 + n) * 3.0) % 46.0;
        // Behind the bars of the window it is not seen
        let a = soft(y / 8.0) * soft((52.0 - y) / 8.0) * soft((44.0 - x) / 4.0) * if dark { 0.55 } else { 0.8 };
        if (x - 15.5).abs() > 1.6 {
            to.tint(floor(x), floor(y), if near > 0.9 { 2 } else { 1 }, if near > 0.9 { 2 } else { 1 }, c, a);
        }
    }
}

/// A soft round light
fn glow(to: &mut Band, x: i32, y: i32, r: i32, c: Rgb, a: f32) {
    let a = (a.clamp(0.0, 1.0) * 255.0) as i32;
    let lines = to.top..to.top + BAND_LINES as i32;
    for j in (-r..=r).filter(|j| lines.contains(&(y + j))) {
        for i in -r..=r {
            let far = (i * i + j * j) * 256 / (r * r);
            if far < 256 {
                to.dot(x + i, y + j, c, (a * (256 - far) / 256 * (256 - far) / 256) as u8);
            }
        }
    }
}

static DIGITS: &[u8; 11 * CELL[0] + 12 * CELL[1]] = include_bytes!("digits.bin");
/// Digits are 21 and 12 dots wide and high at most. One byte before the dots says how wide this one is
const EACH: [usize; 2] = [21, 12];
const CELL: [usize; 2] = [1 + EACH[0] * EACH[0], 1 + EACH[1] * EACH[1]];
const POINT: usize = 11;

/// The temperature, standing on the line `y`
pub(crate) fn number(to: &mut Band, deci_c: Option<i16>, x: i32, y: i32) {
    let mut at = x;
    let mut digit = |small: usize, i: usize| {
        let (each, cell) = (EACH[small], CELL[small]);
        let glyph = &DIGITS[small * 11 * CELL[0] + i * cell..][..cell];
        for (j, row) in glyph[1..].chunks_exact(each).enumerate() {
            for (i, a) in row.iter().enumerate().filter(|(_, a)| **a > 0) {
                to.dot(at + i as i32, y + 1 - each as i32 + j as i32, [255; 3], *a);
            }
        }
        at += i32::from(glyph[0]);
    };
    let (whole, tenth) = crate::parts(deci_c);
    whole.into_iter().flatten().for_each(|d| digit(0, d));
    digit(1, POINT);
    digit(1, tenth);
    // The ring of the degrees
    for (j, row) in [0b01110, 0b10001, 0b10001, 0b10001, 0b01110].into_iter().enumerate() {
        for i in (0..5).filter(|i| row >> i & 1 == 1) {
            to.dot(at + 1 + i, y - 19 + j as i32, [255; 3], 255);
        }
    }
}
