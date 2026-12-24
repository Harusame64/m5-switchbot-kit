//! The character with something warm (in summer something cool) in its hands. Its pictures and the digits come from ../art/make.py
use sbl_core::screen::Season;

use crate::look::{floor, mix, sin, Rgb};
use crate::{Band, BAND_LINES, SIDE};

static DATA: &[u8; 4 * ONE] = include_bytes!("anime.bin");
/// One season: colors, dots, two faces; colors and dots asleep
const ONE: usize = 2 * (COLORS + DOTS) + 2 * PART;
const COLORS: usize = 256 * 3;
const DOTS: usize = SIDE * SIDE;
/// The part of the face that changes
const FACE: (usize, usize, usize, usize) = (64, 50, 36, 26);
const PART: usize = FACE.2 * FACE.3;

/// Breathing moves what is right of and above this by one dot. The background is blurred there
const BREATH: (usize, usize) = (50, 96);

fn color(colors: &[u8], i: u8) -> Rgb {
    let i = usize::from(i) * 3;
    strong([colors[i], colors[i + 1], colors[i + 2]])
}

/// The display shows light colors almost white, and all a little blue. So the light ones are sent darker, which leaves room for their
/// color, and with less blue. On a PC this looks too orange
fn strong(c: Rgb) -> Rgb {
    let grey = (i32::from(c[0]) * 77 + i32::from(c[1]) * 150 + i32::from(c[2]) * 29) >> 8;
    core::array::from_fn(|i| {
        let color = (grey + (i32::from(c[i]) - grey) * 125 / 100).clamp(0, 255);
        let darker = (color * color / 255 * 80 + color * 20) / 100;
        (darker * [100, 86, 74][i] / 100) as u8
    })
}

/// Without the light of the stove. Only a little: the display itself is bluish, and more left no color in the face
fn cool(c: Rgb) -> Rgb {
    let grey = (u32::from(c[0]) * 77 + u32::from(c[1]) * 150 + u32::from(c[2]) * 29) >> 8;
    let blue = [grey * 60 / 100, grey * 76 / 100, grey];
    core::array::from_fn(|i| ((u32::from(c[i]) * 90 + blue[i] * 10) / 100) as u8)
}

pub(crate) fn draw(to: &mut Band, t: f32, hour: f32, lit: f32, cold: bool, on: bool, season: Season) {
    let one = &DATA[ONE * (season as usize - Season::Spring as usize)..][..ONE];
    let (warm, rest) = one.split_at(COLORS);
    let (base, rest) = rest.split_at(DOTS);
    let (shut, rest) = rest.split_at(PART);
    let (chilly, rest) = rest.split_at(PART);
    let (moon, sleeping) = rest.split_at(COLORS);

    let late = !(6.0..22.0).contains(&hour);
    let face = if t % 4.2 < 0.16 { Some(shut) } else { cold.then_some(chilly) };
    let up = usize::from(sin(t * 1.6) > 0.0);
    // The colors as sent, worked out once and not for every dot
    let table: [[u8; 2]; 256] = core::array::from_fn(|i| {
        let stove = color(warm, i as u8);
        Band::code(if lit >= 1.0 {
            stove
        } else if late {
            color(moon, i as u8)
        } else {
            mix(cool(stove), stove, lit)
        })
    });
    for y in to.top as usize..to.top as usize + BAND_LINES {
        for x in 0..SIDE {
            let y0 = if x >= BREATH.0 && y < BREATH.1 { y + up } else { y };
            let at = y0 * SIDE + x;
            let (fx, fy) = (x.wrapping_sub(FACE.0), y0.wrapping_sub(FACE.1));
            let i = match face {
                Some(f) if fx < FACE.2 && fy < FACE.3 => f[fy * FACE.2 + fx],
                _ => base[at],
            };
            let c = if !late || lit >= 1.0 {
                table[usize::from(i)]
            } else if lit <= 0.0 {
                table[usize::from(sleeping[at])]
            } else {
                Band::code(mix(color(moon, sleeping[at]), color(warm, i), lit))
            };
            to.bytes[((y - to.top as usize) * SIDE + x) * 2..][..2].copy_from_slice(&c);
        }
    }

    // Steam from the mug; there is none from a melon
    for i in 0..if season == Season::Summer { 0 } else { 3 } {
        let q = (t / 3.2 + i as f32 / 3.0) % 1.0;
        let x = 75.0 + sin(q * 5.0 + i as f32 * 2.0) * 3.0 + (i - 1) as f32 * 3.0;
        glow(to, floor(x), 92 - floor(q * 24.0), 3 + floor(q * 4.0), [255, 246, 232], sin(q * core::f32::consts::PI) * 0.4);
    }
    // The plug on the head lights up
    glow(to, 101, 38, 15, [255, 190, 70], lit * (0.55 + 0.08 * sin(t * 1.6)));
    if late && !on {
        let q = t % 4.0 / 4.0;
        let (x, y) = (52 - floor(q * 6.0), 52 - floor(q * 12.0));
        for (i, j, w) in [(0, 0, 8), (5, 2, 3), (3, 4, 3), (0, 6, 8)] {
            to.tint(x + i, y + j, w, 2, [230, 238, 255], sin(q * core::f32::consts::PI));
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
