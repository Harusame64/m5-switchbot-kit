//! Draws a scene for a display of 128x128, a band of a few lines at a time: the whole of it would take 32 KB.
#![cfg_attr(not(test), no_std)]
mod anime;
mod card;
mod look;

use core::convert::Infallible;
use core::fmt::Write;

use embedded_graphics::mono_font::{ascii, MonoFont, MonoTextStyle};
use embedded_graphics::pixelcolor::{raw::ToBytes, Rgb565};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::{PrimitiveStyle, Rectangle};
use embedded_graphics::text::{Alignment, Baseline, Text};
use qrcodegen_no_heap::{Mask, QrCode, QrCodeEcc, Version};
use sbl_core::art::{Picture, MAX};
use sbl_core::screen::{Own, Scene};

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
        Scene::Setup(ssid, password) => write!(text, "WIFI:T:WPA;S:{ssid};P:{password};;"),
        Scene::Address(ip) => write!(text, "http://{ip}/"),
        Scene::Offline | Scene::Holding(_) | Scene::Picture(_) | Scene::View(_) | Scene::Card(_) | Scene::Own(_) | Scene::Off => Ok(()),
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
        Scene::Setup(ssid, password) => {
            to.clear(Rgb565::WHITE)?;
            code(to, qr, 8)?;
            words(to, ssid, 101, &ascii::FONT_5X8, Rgb565::BLACK)?;
            words(to, password, 112, &ascii::FONT_9X15_BOLD, Rgb565::BLUE)
        }
        Scene::Address(ip) => {
            to.clear(Rgb565::WHITE)?;
            code(to, qr, 14)?;
            words(to, ip, 106, &ascii::FONT_7X13_BOLD, Rgb565::BLACK)
        }
        Scene::Offline => {
            to.clear(Rgb565::BLACK)?;
            words(to, "No Wi-Fi", 30, &ascii::FONT_10X20, Rgb565::RED)?;
            words(to, "To choose one:", 66, &ascii::FONT_7X13_BOLD, Rgb565::WHITE)?;
            words(to, "hold the button", 82, &ascii::FONT_7X13_BOLD, Rgb565::WHITE)?;
            words(to, "for 6 seconds", 98, &ascii::FONT_7X13_BOLD, Rgb565::WHITE)
        }
        Scene::Holding(left) => {
            to.clear(Rgb565::BLUE)?;
            words(to, "Wi-Fi setup", 30, &ascii::FONT_10X20, Rgb565::WHITE)?;
            if *left == 0 {
                return words(to, "starting...", 66, &ascii::FONT_9X15_BOLD, Rgb565::WHITE);
            }
            let mut digit = [0];
            words(to, char::from(b'0' + left % 10).encode_utf8(&mut digit), 58, &ascii::FONT_10X20, Rgb565::WHITE)?;
            words(to, "Let go to cancel", 90, &ascii::FONT_7X13_BOLD, Rgb565::WHITE)
        }
        Scene::Picture(p) => {
            to.clear(Rgb565::BLACK)?;
            picture(to, p)
        }
        Scene::View(v) => {
            look::draw(to, v);
            Ok(())
        }
        Scene::Card(c) => card::draw(to, c),
        Scene::Own(o) => own(to, o),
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

fn own(to: &mut Band, own: &Own) -> Result<(), Infallible> {
    let from = to.top as usize * SIDE * 2;
    match own.dots {
        Some(read) => {
            if !read(own.which, from, &mut to.bytes[..]) {
                to.clear(Rgb565::BLACK)?;
            }
        }
        None => {
            to.clear(Rgb565::BLACK)?;
            words(to, "Choose a picture", 60, &ascii::FONT_7X13_BOLD, Rgb565::WHITE)?;
            words(to, "on the page", 76, &ascii::FONT_7X13_BOLD, Rgb565::WHITE)?;
        }
    }
    if own.dim {
        // Half of each color
        for dot in to.bytes.chunks_exact_mut(2) {
            let half = (u16::from_be_bytes([dot[0], dot[1]]) >> 1) & 0x7BEF;
            dot.copy_from_slice(&half.to_be_bytes());
        }
    }
    look::over(to, own.number.then_some(own.deci_c), own.number && to.top < look::NUMBER[1].end as i32 && is_light(own), own.on, own.since);
    Ok(())
}

/// Whether the picture is light where the temperature is written. Every band has to get the same answer, so it looks at the
/// picture itself: at every fourth line there
fn is_light(own: &Own) -> bool {
    let [across, down] = look::NUMBER;
    let mut line = [0; 2 * SIDE];
    let line = &mut line[..2 * across.len()];
    let (mut sum, mut dots) = (0, 0);
    for y in down.step_by(4) {
        if !own.dots.is_some_and(|read| read(own.which, (y * SIDE + across.start) * 2, line)) {
            return false;
        }
        for dot in line.chunks_exact(2) {
            let c = u32::from(u16::from_be_bytes([dot[0], dot[1]]));
            sum += (c >> 11) * 8 * 77 + (c >> 5 & 63) * 4 * 150 + (c & 31) * 8 * 29;
            dots += 256;
        }
    }
    // The middle of what the eye sees is that dark on this display
    (sum / dots) >> u32::from(own.dim) > 100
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

/// The digits of a temperature: the whole degrees (up to 2; a minus sign counts as one) and the tenths.
/// 10 stands for a dash; only dashes if it is not known or does not fit
fn parts(deci_c: Option<i16>) -> ([Option<usize>; 2], usize) {
    const DASH: usize = 10;
    let Some(d) = deci_c.filter(|d| (-99..1000).contains(d)) else { return ([Some(DASH); 2], DASH) };
    let (whole, tenth) = (usize::from(d.unsigned_abs() / 10), usize::from(d.unsigned_abs() % 10));
    let first = if d < 0 { Some(DASH) } else { Some(whole / 10).filter(|w| *w > 0) };
    ([first, Some(whole % 10)], tenth)
}

/// A few lines of the display. What is outside of them is left out
struct Band<'a> {
    top: i32,
    bytes: &'a mut [u8; BAND_BYTES],
}

impl Band<'_> {
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, [r, g, b]: [u8; 3]) {
        let area = Rectangle::new(Point::new(x, y), Size::new(w.max(0) as u32, h.max(0) as u32));
        let Ok(()) = self.fill_solid(&area, Rgb565::new(r >> 3, g >> 2, b >> 3));
    }

    /// Like [`Self::rect`], letting through what is there: `a` is 0 (all of it) to 1 (nothing)
    fn tint(&mut self, x: i32, y: i32, w: i32, h: i32, c: [u8; 3], a: f32) {
        let a = (a.clamp(0.0, 1.0) * 255.0) as u8;
        for y in y.max(self.top)..(y + h).min(self.top + BAND_LINES as i32) {
            for x in x.max(0)..(x + w).min(SIDE as i32) {
                self.dot(x, y, c, a);
            }
        }
    }

    fn code([r, g, b]: [u8; 3]) -> [u8; 2] {
        Rgb565::new(r >> 3, g >> 2, b >> 3).to_be_bytes()
    }

    /// `a` is 0 (as it was) to 255 (only the new color)
    fn dot(&mut self, x: i32, y: i32, [r, g, b]: [u8; 3], a: u8) {
        let y = y - self.top;
        if a == 0 || !(0..SIDE as i32).contains(&x) || !(0..BAND_LINES as i32).contains(&y) {
            return;
        }
        let i = (y as usize * SIDE + x as usize) * 2;
        let was = u32::from(u16::from_be_bytes([self.bytes[i], self.bytes[i + 1]]));
        // All in 8 bits, or thin tints would come to nothing
        let over = |new: u8, old: u32| (u32::from(new) * u32::from(a) + old * (255 - u32::from(a)) + 127) / 255;
        let [r, g, b] = if a == 255 {
            [r, g, b].map(u32::from)
        } else {
            [over(r, (was >> 11) * 255 / 31), over(g, (was >> 5 & 63) * 255 / 63), over(b, (was & 31) * 255 / 31)]
        };
        self.bytes[i..i + 2].copy_from_slice(&Self::code([r, g, b].map(|v| v as u8)));
    }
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
    use sbl_core::screen::{Card, Feast, Look, Pet, Season, View};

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
            let s = shot("setup", Scene::Setup("m5-switchbot-kit-atoms3r", password));
            assert_eq!(read(&s), format!("WIFI:T:WPA;S:m5-switchbot-kit-atoms3r;P:{password};;"));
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
        assert_ne!(shot("holding", Scene::Holding(3)), shot("holding-now", Scene::Holding(0)));
    }

    #[test]
    fn a_picture_of_ones_own() {
        // Red gets stronger to the right, blue downwards
        fn dots(which: u8, at: usize, to: &mut [u8]) -> bool {
            for (k, dot) in to.chunks_exact_mut(2).enumerate() {
                let i = at / 2 + k;
                dot.copy_from_slice(&(((i % SIDE / 4) << 11 | (i / SIDE / 4)) as u16).to_be_bytes());
            }
            which == 3
        }
        let own = Own { dots: Some(dots), which: 3, stamp: 1, dim: false, number: false, deci_c: None, on: true, since: 1_000 };
        let a = shot("own", Scene::Own(own));
        assert_eq!((a[0], a[127], a[127 * SIDE]), ([0; 3], [0xF8, 0, 0], [0, 0, 0xF8]));
        let dark = shot("own-dim", Scene::Own(Own { dim: true, ..own }));
        assert_eq!((dark[127], dark[127 * SIDE]), ([0x78, 0, 0], [0, 0, 0x78]));
        let with = shot("own-number", Scene::Own(Own { number: true, deci_c: Some(224), ..own }));
        assert!(with[40 * SIDE..] == a[40 * SIDE..] && with != a);
        // The number is dark on a light picture, and light on the same one when that is darker
        fn snow(_: u8, _: usize, to: &mut [u8]) -> bool {
            to.chunks_exact_mut(2).for_each(|dot| dot.copy_from_slice(&0xD594u16.to_be_bytes()));
            true
        }
        let on_snow = Own { dots: Some(snow), number: true, deci_c: Some(232), ..own };
        let darkest = |shot: Vec<[u8; 3]>| shot.iter().filter(|p| p.iter().all(|c| *c < 0x28)).count();
        let (ink, line) = (darkest(shot("own-snow", Scene::Own(on_snow))), darkest(shot("own-snow-dim", Scene::Own(Own { dim: true, ..on_snow }))));
        assert!(ink > line && line > 0, "{ink} {line}");
        // None yet, or it cannot be read
        let none = shot("own-none", Scene::Own(Own { dots: None, ..own }));
        assert!(none.iter().any(|p| *p != [0; 3]));
        assert!(shot("own-unread", Scene::Own(Own { which: 4, ..own })).iter().all(|p| *p == [0; 3]));
    }

    #[test]
    fn what_the_button_operates() {
        use sbl_core::art::Look::{Busy, Lost, On, Ready};
        let mut seen: Vec<Vec<[u8; 3]>> = Vec::new();
        for bot in [false, true] {
            for look in [Ready, On, Busy, Lost].into_iter().filter(|l| !(bot && *l == On)) {
                let card = Card { bot, look, i: bot.into(), of: 3, deci_w: 235, age: 1_130 };
                let a = shot(&format!("card-{bot}-{look:?}"), Scene::Card(card));
                assert!(seen.iter().all(|b| a.iter().zip(b).filter(|(a, b)| a != b).count() > 500));
                seen.push(a);
                for (i, of, age, deci_w) in [(0, 1, 0, 0), (7, 8, 100, u16::MAX), (200, 255, u32::MAX, 5), (0, 0, 2_400, 9)] {
                    shot("other", Scene::Card(Card { bot, look, i, of, deci_w, age }));
                }
            }
        }
    }

    #[test]
    fn digits_of_a_temperature() {
        assert_eq!(parts(Some(215)), ([Some(2), Some(1)], 5));
        assert_eq!(parts(Some(73)), ([None, Some(7)], 3));
        assert_eq!(parts(Some(-4)), ([Some(10), Some(0)], 4));
        assert_eq!(parts(Some(-99)), ([Some(10), Some(9)], 9));
        for d in [None, Some(-100), Some(1000), Some(i16::MIN)] {
            assert_eq!(parts(d), ([Some(10); 2], 10));
        }
    }

    /// Every picture in many situations: drawn without trouble, and different when the plug is ON
    #[test]
    fn the_looks_show_whether_the_plug_is_on() {
        let all = [(215, 18 * 60, true), (150, 9 * 60, false), (300, 13 * 60, true), (200, 23 * 60, false)];
        for look in Look::ALL {
            for (i, (deci_c, minute, on)) in all.into_iter().enumerate() {
                let v = View { look, ms: 21_300, on, since: 10_000, far: 700, deci_c: Some(deci_c), minute: Some(minute), season: Season::Winter, feast: None, pet: Pet::Cat };
                let a = shot(&format!("{}-{i}", look.name()), Scene::View(v));
                let b = shot("other", Scene::View(View { on: !on, ..v }));
                let changed = a.iter().zip(&b).filter(|(a, b)| a != b).count();
                assert!(changed > 500, "{look:?} {i}: {changed}");
            }
            let v = View { look, ms: 0, on: false, since: 0, far: 0, deci_c: None, minute: None, season: Season::Spring, feast: None, pet: Pet::Cat };
            shot(&format!("{}-none", look.name()), Scene::View(v));
            for i in 0..300u32 {
                let v = View {
                    look,
                    ms: i * 47_997,
                    on: i % 2 == 0,
                    since: i * 7 % 500,
                    far: i * 3_333,
                    deci_c: Some(i as i16 * 7 - 400),
                    minute: Some((i * 5 % 1440) as u16),
                    season: Season::ALL[i as usize % 4],
                    feast: [None, Some(Feast::Christmas), Some(Feast::NewYear)][i as usize % 3],
                    pet: Pet::ALL[i as usize % 5],
                };
                shot("other", Scene::View(v));
            }
        }
    }

    /// Told apart at a glance, on the days of a feast, too
    #[test]
    fn the_pictures_go_with_the_season() {
        let kinds = Season::ALL.map(|s| (s, None)).into_iter().chain([Feast::Christmas, Feast::NewYear].map(|f| (Season::Winter, Some(f))));
        for look in Look::ALL {
            let mut seen: Vec<(usize, Vec<[u8; 3]>)> = Vec::new();
            for (i, (season, feast)) in kinds.clone().enumerate().filter(|(i, _)| look != Look::Anime || *i < 4) {
                for (j, (minute, on)) in [(11 * 60, true), (11 * 60, false), (22 * 60, true)].into_iter().enumerate() {
                    let v = View { look, ms: 21_300, on, since: 10_000, far: 700, deci_c: Some(224), minute: Some(minute), season, feast, pet: Pet::Cat };
                    let a = shot(&format!("{}-{i}-{j}", look.name()), Scene::View(v));
                    // With the stove on, the character looks the same by day and by night
                    for (_, b) in seen.iter().filter(|(k, _)| look != Look::Anime || *k != i) {
                        let changed = a.iter().zip(b).filter(|(a, b)| a != b).count();
                        assert!(changed > 60, "{look:?} {season:?} {feast:?} {j}: {changed}");
                    }
                    seen.push((i, a));
                }
            }
        }
    }

    #[test]
    fn every_pet_looks_different() {
        for look in [Look::Room, Look::Game, Look::Train] {
            let mut seen: Vec<Vec<[u8; 3]>> = Vec::new();
            for (i, pet) in Pet::ALL.into_iter().enumerate() {
                for (j, minute) in [11 * 60, 22 * 60].into_iter().enumerate() {
                    let v = View { look, ms: 21_300, on: true, since: 10_000, far: 700, deci_c: Some(224), minute: Some(minute), season: Season::ALL[(i + 3) % 4], feast: None, pet };
                    let a = shot(&format!("pet-{}-{i}-{j}", look.name()), Scene::View(v));
                    let same = shot("other", Scene::View(View { pet: Pet::Cat, ..v }));
                    let changed = a.iter().zip(&same).filter(|(a, b)| a != b).count();
                    assert!(pet == Pet::Cat || changed > 100, "{look:?} {pet:?}: {changed}");
                    assert!(seen.iter().all(|b| *b != a));
                    seen.push(a);
                }
            }
        }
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
