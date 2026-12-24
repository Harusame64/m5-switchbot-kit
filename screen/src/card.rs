//! What the button of the device operates now: a plug or a Bot, how it is doing, and which one of how many it is
use core::convert::Infallible;
use core::fmt::Write;

use embedded_graphics::mono_font::{ascii, MonoTextStyle};
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Alignment, Baseline, Text};
use sbl_core::art::Look;
use sbl_core::screen::Card;

use crate::look::{mix, sin, Rgb};
use crate::{Band, Line, BAND_LINES, SIDE};

const WHITE: Rgb = [244, 246, 248];
const SHADE: Rgb = [196, 203, 212];
const DARK: Rgb = [44, 52, 64];

/// A filled shape with round corners and smooth edges
#[allow(clippy::too_many_arguments)]
fn round(to: &mut Band, x: i32, y: i32, w: i32, h: i32, r: i32, c: Rgb, a: u8) {
    for j in y.max(to.top)..(y + h).min(to.top + BAND_LINES as i32) {
        for i in x.max(0)..(x + w).min(SIDE as i32) {
            // How far the middle of the dot is into a corner, in 1/16 dots
            let into = |at: i32, from: i32, long: i32| ((from + r) * 16 - at * 16 - 8).max(at * 16 + 8 - (from + long - r) * 16).max(0);
            let (dx, dy) = (into(i, x, w), into(j, y, h));
            let over = (dx * dx + dy * dy).isqrt() - r * 16 + 8;
            to.dot(i, j, c, (i32::from(a) * (16 - over.clamp(0, 16)) / 16) as u8);
        }
    }
}

pub(crate) fn draw(to: &mut Band, card: &Card) -> Result<(), Infallible> {
    let &Card { bot, look, i, of, deci_w, age } = card;
    let t = age as f32 / 1000.0;
    let light: Rgb = match look {
        Look::On => [52, 211, 120],
        Look::Busy => [255, 176, 32],
        Look::Lost => [240, 84, 84],
        Look::Ready if bot => [86, 156, 255],
        Look::Ready => [120, 134, 156],
    };
    for y in to.top..to.top + BAND_LINES as i32 {
        to.rect(0, y, SIDE as i32, 1, mix(mix([14, 18, 26], light, 0.10), mix([14, 18, 26], light, 0.30), y as f32 / 128.0));
    }
    // It comes in from the right
    let left = 1.0 - (t / 0.25).min(1.0);
    let x = 64 + (left * left * 110.0) as i32;
    let glow = match look {
        Look::On => 0.75 + 0.25 * sin(t * 3.0),
        Look::Busy => 0.55 + 0.45 * sin(t * 12.0),
        Look::Ready | Look::Lost => 0.0,
    };
    for (more, a) in [(12, 26.0), (8, 40.0), (4, 70.0)] {
        round(to, x - 28 - more, 14 - more, 56 + 2 * more, 56 + 2 * more, 14 + more, light, (a * glow) as u8);
    }
    let body = if look == Look::Lost { [150, 154, 162] } else { WHITE };
    if bot {
        // The arm goes out and back while it presses
        let out = if look == Look::Busy { (7.0 + 7.0 * sin(t * 12.0)) as i32 } else { 0 };
        round(to, x + 20, 34, 16 + out, 14, 5, DARK, 255);
        round(to, x + 26 + out, 32, 9, 18, 4, light, 255);
        round(to, x - 28, 16, 56, 56, 12, SHADE, 255);
        round(to, x - 28, 14, 56, 55, 12, body, 255);
        let blink = age % 2500 > 2350;
        for eye in [x - 14, x + 6] {
            round(to, eye, if blink { 41 } else { 36 }, 8, if blink { 3 } else { 12 }, if blink { 1 } else { 4 }, DARK, 255);
        }
        round(to, x - 6, 55, 12, 3, 1, light, 255);
    } else {
        round(to, x - 28, 16, 56, 56, 14, SHADE, 255);
        round(to, x - 28, 14, 56, 55, 14, body, 255);
        // The socket
        round(to, x - 19, 22, 38, 38, 19, mix(body, SHADE, 0.55), 255);
        round(to, x - 10, 32, 4, 16, 1, DARK, 255);
        round(to, x + 6, 30, 4, 20, 1, DARK, 255);
        round(to, x + 17, 60, 5, 5, 2, light, 255);
    }

    let mut line = Line::default();
    let _ = match (look, bot) {
        (Look::Lost, _) => line.write_str("No signal"),
        (Look::Busy, true) => line.write_str("Pressing"),
        (Look::Busy, false) => line.write_str("Wait..."),
        (_, true) => line.write_str("Press"),
        (Look::On, false) if deci_w >= 10 => write!(line, "ON {} W", (u32::from(deci_w) + 5) / 10),
        (Look::On, false) => line.write_str("ON"),
        (Look::Ready, false) => line.write_str("OFF"),
    };
    let [r, g, b] = mix(light, [255; 3], 0.45);
    let style = MonoTextStyle::new(&ascii::FONT_10X20, Rgb565::new(r >> 3, g >> 2, b >> 3));
    let text = core::str::from_utf8(&line.bytes[..line.len]).unwrap_or_default();
    let mut text = Text::with_alignment(text, Point::new(x, 84), style, Alignment::Center);
    text.text_style.baseline = Baseline::Top;
    text.draw(to)?;

    // One dot for each thing to choose from. The last one is the address of the page
    let of = i32::from(of.min(8));
    for k in (0..of).filter(|_| of > 1) {
        let here = k == i32::from(i);
        round(to, 64 - of * 6 + k * 12 + 3, 113, 6, 6, 3, if here { WHITE } else { [96, 106, 122] }, 255);
    }
    Ok(())
}
