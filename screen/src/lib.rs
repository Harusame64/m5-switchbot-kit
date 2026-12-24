//! Draws a scene for a display of 128x128, a band of a few lines at a time: the whole of it would take 32 KB.
#![cfg_attr(not(test), no_std)]
use core::convert::Infallible;
use core::fmt::Write;

use embedded_graphics::mono_font::{ascii, MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::{raw::ToBytes, Rgb565};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::{Alignment, Baseline, Text};
use qrcodegen_no_heap::{Mask, QrCode, QrCodeEcc, Version};
use sbl_core::art::{Picture, MAX};
use sbl_core::screen::{Scene, SETUP_SSID};

pub const SIDE: usize = 128;
pub const BAND_LINES: usize = 16;
/// Two bytes a dot (5-6-5), the high one first
pub const BAND_BYTES: usize = SIDE * BAND_LINES * 2;

/// Up to 53 characters
const QR_VERSION: Version = Version::new(3);
const QR_BYTES: usize = QR_VERSION.buffer_len();
const DOT: i32 = 3;

/// Draws the scene into `band` and hands it over, from the top to the bottom
pub fn draw<E>(scene: &Scene, band: &mut [u8; BAND_BYTES], mut send: impl FnMut(&[u8]) -> Result<(), E>) -> Result<(), E> {
    let (mut temp, mut out) = ([0; QR_BYTES], [0; QR_BYTES]);
    let mut text = Line::default();
    // The texts are ours and fit
    let _ = match scene {
        Scene::Setup(password) => write!(text, "WIFI:T:WPA;S:{SETUP_SSID};P:{password};;"),
        Scene::Address(ip) => write!(text, "http://{ip}/"),
        Scene::Offline | Scene::Picture(_) | Scene::Off => Ok(()),
    };
    let qr = if text.len == 0 {
        None
    } else {
        temp[..text.len].copy_from_slice(&text.bytes[..text.len]);
        QrCode::encode_binary(&mut temp, text.len, &mut out, QrCodeEcc::Low, Version::MIN, QR_VERSION, Some(Mask::new(2)), true).ok()
    };
    for i in 0..SIDE / BAND_LINES {
        let mut to = Band { top: (i * BAND_LINES) as i32, bytes: band };
        let Ok(()) = scene_on(&mut to, scene, qr.as_ref());
        send(band)?;
    }
    Ok(())
}

fn scene_on(to: &mut Band, scene: &Scene, qr: Option<&QrCode>) -> Result<(), Infallible> {
    match scene {
        Scene::Setup(password) => {
            to.clear(Rgb565::WHITE)?;
            code(to, qr, 8)?;
            words(to, SETUP_SSID, 100, &ascii::FONT_6X10, Rgb565::BLACK)?;
            words(to, password, 112, &ascii::FONT_9X15_BOLD, Rgb565::BLUE)
        }
        Scene::Address(ip) => {
            to.clear(Rgb565::WHITE)?;
            code(to, qr, 14)?;
            words(to, ip, 106, &ascii::FONT_7X13_BOLD, Rgb565::BLACK)
        }
        Scene::Offline => {
            to.clear(Rgb565::BLACK)?;
            words(to, "No Wi-Fi", 56, &ascii::FONT_10X20, Rgb565::RED)
        }
        Scene::Picture(p) => {
            to.clear(Rgb565::BLACK)?;
            picture(to, p)
        }
        Scene::Off => to.clear(Rgb565::BLACK),
    }
}

fn code(to: &mut Band, qr: Option<&QrCode>, top: i32) -> Result<(), Infallible> {
    let Some(qr) = qr else { return Ok(()) };
    let n = qr.size();
    let left = (SIDE as i32 - n * DOT) / 2;
    for (x, y) in (0..n).flat_map(|y| (0..n).map(move |x| (x, y))).filter(|&(x, y)| qr.get_module(x, y)) {
        let at = Point::new(left + x * DOT, top + y * DOT);
        to.fill_solid(&Rectangle::new(at, Size::new_equal(DOT as u32)), Rgb565::BLACK)?;
    }
    Ok(())
}

fn words(to: &mut Band, text: &str, top: i32, font: &MonoFont, color: Rgb565) -> Result<(), Infallible> {
    let at = Point::new(SIDE as i32 / 2, top);
    let mut text = Text::with_alignment(text, at, MonoTextStyle::new(font, color), Alignment::Center);
    text.text_style.baseline = Baseline::Top;
    text.draw(to).map(|_| ())
}

/// The 25 LEDs, as rounded blocks would be: 22 dots each, 3 apart
fn picture(to: &mut Band, picture: &Picture) -> Result<(), Infallible> {
    const EACH: i32 = 25;
    for (y, row) in picture.iter().enumerate() {
        for (x, rgb) in row.iter().enumerate().filter(|(_, rgb)| **rgb != [0; 3]) {
            // The LEDs are kept dim so as not to get hot. The display need not be
            let [r, g, b] = rgb.map(|v| (u32::from(v.min(MAX)) * 255 / u32::from(MAX)) as u8);
            let at = Point::new(3 + x as i32 * EACH, 3 + y as i32 * EACH);
            let style = PrimitiveStyle::with_fill(Rgb565::new(r >> 3, g >> 2, b >> 3));
            Rectangle::new(at, Size::new_equal(22)).into_styled(style).draw(to)?;
        }
    }
    Ok(())
}

/// A few lines of the display. What is outside of them is left out
struct Band<'a> {
    top: i32,
    bytes: &'a mut [u8; BAND_BYTES],
}

impl OriginDimensions for Band<'_> {
    fn size(&self) -> Size {
        Size::new_equal(SIDE as u32)
    }
}

impl DrawTarget for Band<'_> {
    type Color = Rgb565;
    type Error = Infallible;
    fn draw_iter<I: IntoIterator<Item = Pixel<Rgb565>>>(&mut self, pixels: I) -> Result<(), Infallible> {
        for Pixel(p, color) in pixels {
            let (x, y) = (p.x, p.y - self.top);
            if (0..SIDE as i32).contains(&x) && (0..BAND_LINES as i32).contains(&y) {
                let i = (y as usize * SIDE + x as usize) * 2;
                self.bytes[i..i + 2].copy_from_slice(&color.to_be_bytes());
            }
        }
        Ok(())
    }

    /// For speed. All of our shapes are filled rectangles
    fn fill_solid(&mut self, area: &Rectangle, color: Rgb565) -> Result<(), Infallible> {
        let band = Rectangle::new(Point::new(0, self.top), Size::new(SIDE as u32, BAND_LINES as u32));
        let area = area.intersection(&band);
        if area.is_zero_sized() {
            return Ok(());
        }
        let (left, wide) = (area.top_left.x as usize * 2, area.size.width as usize * 2);
        for y in area.rows() {
            let line = (y - self.top) as usize * SIDE * 2 + left;
            for dot in self.bytes[line..line + wide].chunks_exact_mut(2) {
                dot.copy_from_slice(&color.to_be_bytes());
            }
        }
        Ok(())
    }

    fn clear(&mut self, color: Rgb565) -> Result<(), Infallible> {
        self.fill_solid(&Rectangle::new(Point::zero(), self.size()), color)
    }
}

struct Line {
    bytes: [u8; 64],
    len: usize,
}
impl Default for Line {
    fn default() -> Self {
        Self { bytes: [0; 64], len: 0 }
    }
}
impl Write for Line {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        let to = self.bytes.get_mut(self.len..self.len + s.len()).ok_or(core::fmt::Error)?;
        to.copy_from_slice(s.as_bytes());
        self.len += s.len();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole display, 8 bits a color. Saved as a picture to look at if SBL_SHOTS names a folder
    fn shot(name: &str, scene: Scene) -> Vec<[u8; 3]> {
        let mut all = Vec::new();
        let Ok(()) = draw(&scene, &mut [0xAA; BAND_BYTES], |b| {
            all.extend(b.chunks(2).map(|b| {
                let v = u16::from_be_bytes([b[0], b[1]]);
                [(v >> 11 << 3) as u8, (v >> 5 << 2) as u8, (v << 3) as u8]
            }));
            Ok::<_, Infallible>(())
        });
        assert_eq!(all.len(), SIDE * SIDE);
        if let Ok(dir) = std::env::var("SBL_SHOTS") {
            let mut ppm = format!("P6 {SIDE} {SIDE} 255\n").into_bytes();
            ppm.extend(all.iter().flatten());
            std::fs::write(format!("{dir}/{name}.ppm"), ppm).unwrap();
        }
        all
    }

    fn read(shot: &[[u8; 3]]) -> String {
        let mut img = rqrr::PreparedImage::prepare_from_greyscale(SIDE, SIDE, |x, y| shot[y * SIDE + x][1]);
        let grids = img.detect_grids();
        assert_eq!(grids.len(), 1);
        grids[0].decode().unwrap().1
    }

    #[test]
    fn a_phone_can_read_the_codes() {
        for password in ["12345678", "00000000", "32181383"] {
            let s = shot("setup", Scene::Setup(password));
            assert_eq!(read(&s), format!("WIFI:T:WPA;S:switchbot-local;P:{password};;"));
        }
        // The longest and the shortest address
        for ip in ["192.168.100.200", "10.0.0.2"] {
            assert_eq!(read(&shot("address", Scene::Address(ip))), format!("http://{ip}/"));
        }
    }

    #[test]
    fn the_picture_is_that_of_the_leds() {
        let mut p = Picture::default();
        p[0][0] = [MAX, 0, 0];
        p[4][4] = [0, 0, 255]; // too bright: capped
        let s = shot("picture", Scene::Picture(&p));
        assert_eq!(s[4 * SIDE + 4], [0xF8, 0, 0]);
        assert_eq!(s[110 * SIDE + 110], [0, 0, 0xF8]);
        assert_eq!(s[64 * SIDE + 64], [0; 3]);
        assert!(shot("off", Scene::Off).iter().all(|p| *p == [0; 3]));
        shot("offline", Scene::Offline);
    }

    #[test]
    fn nothing_to_fill_is_no_trouble() {
        let mut bytes = [0xAA; BAND_BYTES];
        let mut band = Band { top: 16, bytes: &mut bytes };
        for (x, y, w, h) in [(5, 20, 0, 4), (128, 31, 0, 1), (-5, 20, 0, 4), (5, 20, 4, 0), (200, 20, 4, 4), (-9, 20, 4, 4), (5, 90, 4, 4)] {
            let Ok(()) = band.fill_solid(&Rectangle::new(Point::new(x, y), Size::new(w, h)), Rgb565::RED);
        }
        assert!(bytes.iter().all(|b| *b == 0xAA));
    }
}
