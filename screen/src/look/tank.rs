//! Life under water. The plug turns ON the lamp above it. Who swims there goes with the season
use super::*;

/// Facing right. b: body, s: stripes, c: belly, f: fins, e: eye
const FISH: [&[u8]; 8] = [
    b".....fff.....", b"f...bbbsbb...", b"ff.bbsbbsbbb.", b".ffbbsbbsbeb.", b".ffbbsbbsbbbb", b"ff.cbsbbsbbc.", b"f...ccsccc...", b".....ff......",
];
/// A goldfish, or at New Year a sea bream
const ROUND: [&[u8]; 9] = [
    b"......sss.....", b"ff...bbbbb....", b"fff.bbbbbbbb..", b".ffbbbsbbbeb..", b"..fbbsbbbbbbb.", b".ffbbbbbffbbb.", b"fff.cccbfccc..", b"ff...ccccc....", b"......ff......",
];
const SMALL: [&[u8]; 4] = [b"f.bbbb.", b"ffbbbeb", b"ffcccbb", b"f.cccc."];
const PENGUIN: [&[u8]; 8] = [
    b"..........bbbb..", b"....bbbbbbbbbbb.", b"..bbbbbbbbbbceb.", b"ffbbbbbbbbbbccff", b"ffbccccccccccbb.", b"...cccccccccc...", b".....bbb........", b"....bbb.........",
];

/// In blocks of 2. `left`: turned round
fn swimmer(to: &mut Band, rows: &[&[u8]], x: i32, y: i32, left: bool, color: impl Fn(u8) -> Option<Rgb>) {
    for (row, y) in rows.iter().zip((y..).step_by(2)) {
        for (i, c) in row.iter().enumerate() {
            let i = (if left { row.len() - 1 - i } else { i }) as i32;
            if let Some(c) = color(*c) {
                to.rect(x + i * 2, y, 2, 2, c);
            }
        }
    }
}

pub(super) fn draw(to: &mut Band, n: &Now, season: Season, feast: Option<Feast>) {
    let &Now { t, night, lit, .. } = n;
    let (dark, bright) = if night { ((0x122A50, 0x071128), (0x3AA4C8, 0x14487E)) } else { ((0x3F7C9C, 0x1B4468), (0x74DCE8, 0x2482BE)) };
    let water = (mix(hex(dark.0), hex(bright.0), lit), mix(hex(dark.1), hex(bright.1), lit));
    bands(to, water, 0, 0, 128, 128);
    // Things take the color of the water where there is little light
    let deep = mix(water.0, water.1, 0.6);
    let dull = (1.0 - lit) * if night { 0.62 } else { 0.4 };
    let c = |v: u32| mix(hex(v), deep, dull);

    // The light of the lamp, moving with the waves
    for (x, w, speed) in [(8, 14, 0.5), (46, 20, 0.35), (88, 12, 0.6)] {
        let x = x + floor(sin(t * speed + x as f32) * 4.0) * 2;
        for y in (4..100).step_by(4) {
            to.tint(x + y / 8 * 2, y, w + y / 16 * 2, 4, hex(0xE8FFFF), lit * 0.20 * (1.0 - y as f32 / 100.0));
        }
    }

    // The ground
    let (sand, grain, weed, tip) = match season {
        Season::Spring => (0xD8C0B0, 0xF0A8BC, 0x3E9A58, 0x86CC6C),
        Season::Summer => (0xF0DCA8, 0xD0B47C, 0x2E9A7C, 0x5CC89C),
        Season::Autumn => (0xB08A60, 0xD8A868, 0x9A4A3C, 0xD8783C),
        Season::Winter => (0xD4DEEC, 0xA8BAD0, 0x3C7A80, 0x68A8A4),
    };
    for i in 0..64 {
        let h = 18 + floor(sin(i as f32 * 0.13) * 1.6 + sin(i as f32 * 0.31)) * 2;
        to.rect(i * 2, 128 - h, 2, h, c(sand));
    }
    for i in 0..18 {
        to.rect(any(i, 64) * 2, 116 + any(i + 40, 6) * 2, 4, 2, c(grain));
    }
    for (i, (x, high)) in [(4, 17), (12, 12), (20, 7), (108, 9), (116, 15), (122, 20)].into_iter().enumerate() {
        for j in 0..high {
            let sway = floor(sin(t * 1.1 + i as f32 - j as f32 * 0.25) * j as f32 * 0.16) * 2;
            to.rect(x + sway + j % 2 * 2, 114 - j * 2, 2, 2, c(if j > high - 4 { tip } else { weed }));
            to.rect(x + sway, 114 - j * 2, 2, 2, c(weed));
        }
    }
    match (season, feast) {
        (_, Some(Feast::Christmas)) => fir(to, t, lit, c),
        (_, Some(Feast::NewYear)) => gate(to, c),
        (Season::Spring, _) => {
            for (x, y, r, v) in [(48, 112, 9, 0x7C8890), (62, 115, 7, 0x96A2A8)] {
                disc(x, y, r, |x, y, w| to.rect(x, y, w, 2, c(v)));
            }
            to.rect(44, 106, 6, 2, c(0xB0BCC0));
        }
        (Season::Summer, _) => {
            // Coral, a starfish and a shell
            for (x, y, w, h, v) in [
                (44, 92, 4, 24, 0xF0607A), (36, 96, 4, 10, 0xF0607A), (36, 104, 10, 4, 0xF0607A), (52, 90, 4, 12, 0xF0607A), (46, 100, 10, 4, 0xF0607A), (44, 88, 4, 4, 0xFFA0B0),
                (36, 94, 4, 4, 0xFFA0B0), (52, 88, 4, 4, 0xFFA0B0), (66, 116, 10, 2, 0xF89A3C), (70, 112, 2, 10, 0xF89A3C), (68, 114, 6, 4, 0xF89A3C), (86, 118, 8, 4, 0xF8F0E4), (88, 116, 4, 2, 0xE8C8C0),
            ] {
                to.rect(x, y, w, h, c(v));
            }
        }
        (Season::Autumn, _) => octopus(to, t, night, c),
        (Season::Winter, _) => {
            // A lost anchor
            for (x, y, w, h) in [(54, 88, 4, 26), (48, 94, 16, 3), (42, 108, 4, 6), (66, 108, 4, 6), (44, 112, 24, 4), (52, 84, 8, 2), (52, 90, 8, 2), (50, 86, 2, 4), (60, 86, 2, 4)] {
                to.rect(x, y, w, h, c(0x5A6A80));
            }
        }
    }

    // Air, while the lamp is ON
    for i in 0..6u32 {
        let up = (t * 14.0 + i as f32 * 17.0) % 100.0;
        let x = 96 + floor(sin(up * 0.12 + i as f32) * 1.6) * 2;
        let size = if i % 3 == 0 { 4 } else { 2 };
        to.tint(x, 112 - up as i32 / 2 * 2, size, size, hex(0xF0FFFF), lit * 0.65);
    }
    if night {
        for (i, x, y) in [(0.0, 92, 40), (2.6, 24, 62)] {
            jelly(to, x + floor(sin(t * 0.2 + i) * 5.0) * 2, y + floor(sin(t * 0.7 + i) * 3.0) * 2, t + i, 0.8 - lit * 0.35);
        }
    }

    // It never stops, so that nothing leaps when the plug is turned. In the dark all stay lower
    let shut = night && lit < 0.5;
    let at = |i: f32, speed: f32, low: i32, wide: f32| {
        let x = (t * speed + i * 67.0) % (128.0 + 2.0 * wide) - wide;
        (floor(x / 2.0) * 2, low - floor(lit * 5.0 + sin(t * 0.8 + i * 2.0) * 1.7) * 2)
    };
    // For each swimmer: body, stripes, belly, fins
    let look = |[b, s, belly, f]: [u32; 4]| {
        move |k: u8| match k {
            b'b' => Some(c(b)),
            b's' => Some(c(s)),
            b'c' => Some(c(belly)),
            b'f' => Some(c(f)),
            b'e' => Some(if shut { c(b) } else { hex(0x14161F) }),
            _ => None,
        }
    };
    const PINK: [u32; 4] = [0xF08CA8, 0xFFFFFF, 0xFFE4EC, 0xF8B4C8];
    const SILVER: [u32; 4] = [0x9CB4CC, 0, 0xEAF2FA, 0x7C98B4];
    let (few, colors): (u32, [[u32; 4]; 2]) = match season {
        Season::Spring => (6, [[0xF4A040, 0, 0xFFE8C0, 0xF8C070], PINK]),
        Season::Summer => (4, [[0xFFD83C, 0, 0xFFF0A0, 0xF0B020], [0x58E0E0, 0, 0xD8FFFF, 0x30B0D0]]),
        Season::Autumn => (4, [SILVER, [0xD88858, 0, 0xF8E0C8, 0xB86840]]),
        Season::Winter => (5, [SILVER, [0x6CA0D8, 0, 0xE0F0FF, 0x4C80B8]]),
    };
    for i in 0..few {
        let (x, y) = at(i as f32 * 0.31, 11.0, 72 + any(i, 5) * 3, 16.0);
        swimmer(to, &SMALL, 114 - x, y - floor(lit * any(i + 3, 4) as f32 * 4.0) * 2, true, look(colors[i as usize % 2]));
    }
    match (season, feast) {
        (Season::Winter, Some(Feast::NewYear)) => {
            let (x, y) = at(0.9, 13.0, 68, 32.0);
            swimmer(to, &ROUND, x, y, false, look([0xF0485A, 0xFFD060, 0xFFD8D0, 0xE02C44]));
            let (x, y) = at(0.0, 9.0, 98, 32.0);
            swimmer(to, &ROUND, 100 - x, y, true, look([0xF8F4EC, 0xF0485A, 0xFFFFFF, 0xF8C8C8]));
        }
        (Season::Winter, _) => {
            let (x, y) = at(0.9, 22.0, 68, 36.0);
            let penguin = |k: u8| match k {
                b'b' => Some(c(0x26304A)),
                b'c' => Some(c(0xF8FAFF)),
                b'f' => Some(c(0xF8A430)),
                b'e' => Some(if shut { c(0xF8FAFF) } else { hex(0x14161F) }),
                _ => None,
            };
            swimmer(to, &PENGUIN, x, y, false, penguin);
            let (x2, y2) = at(0.35, 17.0, 100, 36.0);
            swimmer(to, &PENGUIN, 96 - x2, y2, true, penguin);
            if feast.is_some() {
                for (x, y, left) in [(x, y, false), (96 - x2, y2, true)] {
                    for (i, w) in [(0, 4), (1, 6), (2, 8)] {
                        to.rect(if left { x + 2 } else { x + 30 - w }, y - 6 + i * 2, w, 2, c(0xD83A44));
                    }
                    to.rect(if left { x + 2 } else { x + 20 }, y, 10, 2, c(0xFFFFFF));
                    to.rect(if left { x + 2 } else { x + 26 }, y - 9, 4, 4, c(0xFFFFFF));
                }
            }
        }
        (Season::Autumn, _) => {
            let (x, y) = at(0.9, 13.0, 66, 32.0);
            swimmer(to, &ROUND, x, y, false, look([0xF05A34, 0xF8904C, 0xFFC890, 0xF88058]));
            let (x, y) = at(0.2, 9.0, 94, 32.0);
            swimmer(to, &ROUND, 100 - x, y, true, look([0xF8F0E8, 0xF05A34, 0xFFFFFF, 0xF8A088]));
        }
        _ => {
            let (one, two) = if season == Season::Summer { ([0xF87C28, 0xFFFFFF, 0xF89848, 0xE05C1C], [0x2C64E0, 0x142C78, 0x5C94F8, 0xFFD83C]) } else { (PINK, [0x68B4A0, 0xE8FFF4, 0xD8F4E4, 0x4C9484]) };
            let (x, y) = at(0.9, 15.0, 68, 30.0);
            swimmer(to, &FISH, x, y, false, look(one));
            let (x, y) = at(0.25, 10.0, 96, 30.0);
            swimmer(to, &FISH, 102 - x, y, true, look(two));
        }
    }

    // The lamp, and what floats on the water
    to.tint(0, 4, 128, 2, [255; 3], 0.25 + 0.35 * lit);
    if season == Season::Winter {
        for i in 0..32 {
            let h = 2 + any(i, 3) * 2;
            to.rect(i as i32 * 4, 4, 4, h, c(0xE4F4FF));
            to.rect(i as i32 * 4, 4 + h, 2, 2, c(0xA8D4F0));
        }
    } else if season != Season::Summer {
        for i in 0..6 {
            let x = (any(i, 140) + floor(t * 2.0)) % 140 - 8;
            let y = 4 + floor(sin(t * 1.2 + i as f32) + 1.0) * 2;
            to.rect(x, y, 6, 2, c(if season == Season::Spring { 0xFFC4D4 } else { 0xE8642C }));
            to.rect(x + 2, y - 2, 2, 2, c(if season == Season::Spring { 0xF8A4BC } else { 0xF0A03A }));
        }
    }
    to.rect(0, 0, 128, 4, mix(hex(0x20283A), hex(0xFFF8DC), lit));
}

fn jelly(to: &mut Band, x: i32, y: i32, t: f32, a: f32) {
    let c = hex(0xC8B8FF);
    disc(x, y, 14, |i, j, w| if j < y { to.tint(i, j, w, 2, c, a * 0.12) });
    for (i, w) in [8, 12, 16, 16, 16].into_iter().enumerate() {
        to.tint(x - w / 2, y - 10 + i as i32 * 2, w, 2, c, a * 0.8);
    }
    for k in 0..4 {
        for j in 0..6 {
            to.tint(x - 7 + k * 4 + floor(sin(t * 2.0 - j as f32 * 0.7 + k as f32) * 1.4), y + j * 2, 2, 2, c, a * (0.6 - j as f32 * 0.08));
        }
    }
}

/// Looks out of a pot
fn octopus(to: &mut Band, t: f32, night: bool, c: impl Fn(u32) -> Rgb) {
    let up = if night { 0 } else { floor(beat(t, 7.0, 3.0) * 5.0) * 2 };
    disc(56, 96 - up, 9, |x, y, w| to.rect(x, y, w, 2, c(0xE8604C)));
    to.rect(47, 96 - up, 18, 14, c(0xE8604C));
    if up > 4 {
        for x in [50, 58] {
            to.rect(x, 94 - up, 4, 4, hex(0xFFFFFF));
            to.rect(x + 2, 94 - up, 2, if blinks(t) { 0 } else { 4 }, hex(0x14161F));
        }
        to.rect(54, 101 - up, 4, 3, c(0xF8A088));
    }
    for (x, y, w, h, v) in [(44, 98, 24, 4, 0xA0643C), (46, 102, 20, 2, 0x5E3622), (42, 104, 28, 12, 0x86502E), (46, 116, 20, 4, 0x86502E), (45, 106, 4, 8, 0xB47C50), (42, 109, 28, 2, 0x6E4026)] {
        to.rect(x, y, w, h, c(v));
    }
}

/// A Christmas tree under water
fn fir(to: &mut Band, t: f32, lit: f32, c: impl Fn(u32) -> Rgb) {
    to.rect(54, 110, 4, 8, c(0x5A3A2A));
    for i in 0..16 {
        let w = 4 + i % 6 * 4 + i / 6 * 4;
        to.rect(56 - w / 2, 78 + i * 2, w, 2, c(0x1F6A4C));
        to.rect(56 - w / 2, 78 + i * 2, w / 2, 2, c(0x2F8A60));
    }
    for (i, (x, y)) in [(54, 84), (60, 88), (50, 92), (58, 98), (48, 104), (64, 106), (56, 108)].into_iter().enumerate() {
        let glows = !(floor(t * 1.5) as usize + i).is_multiple_of(3);
        let v = hex([0xFFD24A, 0xFF5A5A, 0x6CC8FF][i % 3]);
        to.rect(x, y, 2, 2, mix(v, [0; 3], if glows { 0.0 } else { 0.5 }));
        to.tint(x - 2, y - 2, 6, 6, v, if glows { 0.2 + 0.2 * lit } else { 0.0 });
    }
    to.rect(54, 72, 4, 8, hex(0xFFE070));
    to.rect(52, 74, 8, 3, hex(0xFFE070));
}

/// A red gate, for the New Year
fn gate(to: &mut Band, c: impl Fn(u32) -> Rgb) {
    for (x, y, w, h, v) in [(40, 80, 36, 2, 0x2A2430), (38, 82, 40, 4, 0xD8402C), (44, 92, 28, 3, 0xD8402C), (47, 86, 5, 30, 0xD8402C), (64, 86, 5, 30, 0xD8402C), (56, 86, 4, 6, 0xF0C050), (46, 112, 7, 4, 0x2A2430), (63, 112, 7, 4, 0x2A2430)] {
        to.rect(x, y, w, h, c(v));
    }
}
