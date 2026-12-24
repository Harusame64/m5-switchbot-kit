//! The pictures made for the display: a room in dots, a running game, a fish tank, a train, rabbits, and a character by the light of a
//! stove. All but the character are drawn anew each time from a few shapes. Numbers are dots of the display unless noted
use sbl_core::screen::{Feast, Look, Pet, Season, View};

use crate::Band;

mod rabbit;
mod tank;
mod train;

pub(crate) type Rgb = [u8; 3];

const PI: f32 = core::f32::consts::PI;
const DAY_S: f32 = 24.0;

// `core` has none of these
pub(crate) fn floor(x: f32) -> i32 {
    let i = x as i32;
    if i as f32 > x { i - 1 } else { i }
}
/// Off by less than 0.002
pub(crate) fn sin(x: f32) -> f32 {
    let turns = x / (2.0 * PI);
    let x = (turns - floor(turns) as f32) * 2.0 * PI;
    let (x, sign) = if x > PI { (x - PI, -1.0) } else { (x, 1.0) };
    let q = x * (PI - x);
    sign * 16.0 * q / (5.0 * PI * PI - 4.0 * q)
}

pub(crate) fn mix(a: Rgb, b: Rgb, k: f32) -> Rgb {
    let k = (k.clamp(0.0, 1.0) * 256.0) as i32;
    core::array::from_fn(|i| (i32::from(a[i]) + (i32::from(b[i]) - i32::from(a[i])) * k / 256) as u8)
}
const fn hex(v: u32) -> Rgb {
    [(v >> 16) as u8, (v >> 8) as u8, v as u8]
}
/// 0 to 1 becomes 0 to 1, fast at first
fn ease(k: f32) -> f32 {
    let r = 1.0 - k.clamp(0.0, 1.0);
    1.0 - r * r * r
}
/// Rises and falls while `t` goes through the first `lasts` seconds of every `every`, then rests at 0
fn beat(t: f32, every: f32, lasts: f32) -> f32 {
    sin((t % every / lasts).min(1.0) * PI)
}
/// Always the same for the same `n`: 0 up to (not including) `below`
fn any(n: u32, below: u32) -> i32 {
    let v = (n + 1).wrapping_mul(0x9E37_79B1);
    ((v ^ v >> 15).wrapping_mul(0x85EB_CA6B) >> 16) as i32 % below as i32
}
/// Eyes are shut for a moment every now and then
fn blinks(t: f32) -> bool {
    t % 4.2 < 0.16
}

/// A view in the numbers the pictures are drawn with
struct Now {
    t: f32,
    /// Hours of the day. Noon if not known
    hour: f32,
    night: bool,
    /// How lit by the plug: 0 OFF to 1 ON, on the way for a moment after it was turned
    lit: f32,
    pet: Pet,
}

pub(crate) fn draw(to: &mut Band, v: &View) {
    let k = ease(v.since as f32 / 350.0);
    let hour = v.minute.map_or(12.0, |m| f32::from(m) / 60.0);
    let n = Now {
        t: v.ms as f32 / 1000.0,
        hour,
        night: !(6.0..19.0).contains(&hour),
        lit: if v.on { k } else { 1.0 - k },
        pet: v.pet,
    };
    match v.look {
        Look::Game => game(to, &n, v.far as i32, v.season, v.feast),
        Look::Anime => crate::anime::draw(to, v, n.t, n.hour, n.lit),
        Look::Tank => tank::draw(to, &n, v.season, v.feast),
        Look::Train => train::draw(to, &n, v.far as i32, v.season, v.feast),
        Look::Rabbits => rabbit::hill(to, &n, v.season, v.feast),
        Look::Room => room(to, &n, v.season, v.feast),
    }
    match v.look {
        Look::Game | Look::Tank | Look::Train | Look::Rabbits => {
            number(to, v.deci_c, 11, 13, hex(0x0C101E));
            number(to, v.deci_c, 10, 12, [255; 3]);
        }
        Look::Anime => crate::anime::number(to, v.deci_c, 9, 28),
        _ => number(to, v.deci_c, 10, 12, hex(0xF8F2E6)),
    }
    edge(to, v.on, v.since);
}

/// Where [`over`] writes the temperature: x and y, both from and to
pub(crate) const NUMBER: [core::ops::Range<usize>; 2] = [10..66, 12..33];

/// Over a picture of the user. `light`: that part of the picture is
pub(crate) fn over(to: &mut Band, number_of: Option<Option<i16>>, light: bool, on: bool, since: u32) {
    if let Some(deci_c) = number_of {
        // White as on the pictures. With only a thin line around it, white was hard to read on snow
        let (ink, line) = if light { (hex(0x0C101E), hex(0xFFDBBD)) } else { (hex(0xFFDBBD), hex(0x0C101E)) };
        for (x, y) in [(9, 12), (11, 12), (10, 11), (10, 13), (11, 13)] {
            number(to, deci_c, x, y, line);
        }
        number(to, deci_c, 10, 12, ink);
    }
    edge(to, on, since);
}

/// It lights up for a moment when the plug was turned
fn edge(to: &mut Band, on: bool, since: u32) {
    let u = since as f32 / 400.0;
    if u < 1.0 {
        let (color, a) = (if on { hex(0xFFD275) } else { hex(0x8FB8F0) }, (1.0 - u) * (1.0 - u));
        for (x, y, w, h) in [(0, 0, 128, 3), (0, 125, 128, 3), (0, 3, 3, 122), (125, 3, 3, 122)] {
            to.tint(x, y, w, h, color, a);
        }
    }
}

/// The sky at an hour: top and bottom. A little grey, so that what stands in front of it comes out
fn sky(hour: f32) -> (Rgb, Rgb) {
    const HOURS: [(f32, u32, u32); 8] = [
        (0.0, 0x080C28, 0x181E4E), (5.0, 0x181A4C, 0x96546E), (7.0, 0x60A0E0, 0xFFCEA0), (12.0, 0x4096EE, 0xB0E0FF),
        (16.5, 0x5896DE, 0xFFDCA8), (18.0, 0x463478, 0xFF8450), (20.0, 0x0C1034, 0x282660), (DAY_S, 0x080C28, 0x181E4E),
    ];
    let i = HOURS.windows(2).position(|w| hour < w[1].0).unwrap_or(6);
    let ((h0, a0, b0), (h1, a1, b1)) = (HOURS[i], HOURS[i + 1]);
    let at = |a, b| {
        let c = mix(hex(a), hex(b), (hour - h0) / (h1 - h0));
        let grey = (c.iter().map(|v| u32::from(*v)).sum::<u32>() / 3) as u8;
        mix(c, [grey; 3], 0.24)
    };
    (at(a0, a1), at(b0, b1))
}

fn bands(to: &mut Band, (a, b): (Rgb, Rgb), x: i32, y: i32, w: i32, h: i32) {
    for i in (0..h).step_by(4) {
        to.rect(x, y + i, w, 4.min(h - i), mix(a, b, i as f32 / h as f32));
    }
}

/// A round shape in blocks of 2, one line of blocks after the other: calls `f` with x, y, width
fn disc(x: i32, y: i32, r: i32, mut f: impl FnMut(i32, i32, i32)) {
    for j in (-r..r).step_by(2) {
        let w = ((r * r - (j + 1) * (j + 1)).max(0).isqrt() + 1) / 2 * 2;
        if w > 0 {
            f(x - w, y + j, w * 2);
        }
    }
}

/// A picture given by its left half, in blocks of 2
fn half(to: &mut Band, rows: &[&[u8; 8]], x: i32, y: i32, color: impl Fn(u8) -> Option<Rgb>) {
    for (row, y) in rows.iter().zip((y..).step_by(2)) {
        for (i, c) in row.iter().enumerate() {
            if let Some(c) = color(*c) {
                to.rect(x + i as i32 * 2, y, 2, 2, c);
                to.rect(x + (15 - i as i32) * 2, y, 2, 2, c);
            }
        }
    }
}

/// The temperature in blocks: large whole degrees, small tenths. Dashes if not known
fn number(to: &mut Band, deci_c: Option<i16>, x: i32, y: i32, c: Rgb) {
    // 5 wide, 7 high
    const DIGITS: [[u8; 7]; 11] = [
        [14, 17, 17, 17, 17, 17, 14], [4, 12, 4, 4, 4, 4, 14], [14, 17, 1, 6, 8, 16, 31], [14, 17, 1, 6, 1, 17, 14],
        [2, 6, 10, 18, 31, 2, 2], [31, 16, 30, 1, 1, 17, 14], [14, 16, 30, 17, 17, 17, 14], [31, 1, 2, 4, 4, 4, 4],
        [14, 17, 17, 14, 17, 17, 14], [14, 17, 17, 15, 1, 1, 14], [0, 0, 0, 31, 0, 0, 0],
    ];
    let mut digit = |i: usize, x: i32, y: i32, z: i32| {
        for (row, y) in DIGITS[i].iter().zip((y..).step_by(z as usize)) {
            for b in (0..5).filter(|b| row >> (4 - b) & 1 == 1) {
                to.rect(x + b * z, y, z, z, c);
            }
        }
    };
    let (whole, tenth) = crate::parts(deci_c);
    let mut at = x;
    for d in whole.into_iter().flatten() {
        digit(d, at, y, 3);
        at += 18;
    }
    digit(tenth, at + 5, y + 7, 2);
    to.rect(at, y + 18, 3, 3, c);
    // The degree sign: a ring, 7 wide and 2 thick, without its corners. A diamond of blocks looked like a plus
    for (i, j, w, h) in [(17, 0, 5, 1), (16, 1, 7, 1), (16, 2, 2, 3), (21, 2, 2, 3), (16, 5, 7, 1), (17, 6, 5, 1)] {
        to.rect(at + i, y + j, w, h, c);
    }
}

const CAT: [&[u8; 8]; 17] = [
    b".k......", b"kok.....", b"kpokkkkk", b"koooooow", b"koooooow", b"kooooooo", b"kooeooow", b"kooeooww", b"koooowwn",
    b".koowwww", b"kkoowwww", b"koooowww", b"koooowww", b"kooowwww", b"kooowwww", b"kowkowww", b".kkkkkkk",
];

/// Colors of the room at night and by day
type Pair = (u32, u32);
struct Paint {
    wall: Pair,
    rail: Pair,
    panel: Pair,
    floor: Pair,
    edge: Pair,
    rug: Pair,
    rim: Pair,
}

const fn paint(season: Season) -> Paint {
    match season {
        Season::Spring => Paint {
            wall: (0x272B3C, 0x6E8C7C), rail: (0x343A4C, 0x86A392), panel: (0x20242F, 0x5B7768), floor: (0x33251F, 0x9A7252),
            edge: (0x42322A, 0xB38A66), rug: (0x5A4458, 0xD49CAE), rim: (0x4A384A, 0xB87F94),
        },
        Season::Summer => Paint {
            wall: (0x14263C, 0x3E7C90), rail: (0x1E344C, 0x5A98AA), panel: (0x101E30, 0x326678), floor: (0x26291C, 0x8E9458),
            edge: (0x343824, 0xA6AC6C), rug: (0x22365C, 0x3E62A0), rim: (0x1A2A4A, 0x2F4C82),
        },
        Season::Autumn => Paint {
            wall: (0x2C1E2A, 0x80584A), rail: (0x3A2834, 0x9A6E5C), panel: (0x231822, 0x6A463C), floor: (0x26181A, 0x54342A),
            edge: (0x342224, 0x6A4436), rug: (0x5A3C2C, 0xC08442), rim: (0x482E24, 0x9E6834),
        },
        Season::Winter => Paint {
            wall: (0x1C2036, 0x46546C), rail: (0x262B45, 0x53627C), panel: (0x171A2D, 0x3C495F), floor: (0x2A1C22, 0x5A3C34),
            edge: (0x38262C, 0x6E4A3E), rug: (0x4A3F60, 0x8D7B98), rim: (0x3D3350, 0x7B6A86),
        },
    }
}

/// A room with a cat. The window, what the plug turns ON and what there is to eat go with the season
fn room(to: &mut Band, n: &Now, season: Season, feast: Option<Feast>) {
    let &Now { t, night, lit, .. } = n;
    let pick = |(a, b): Pair| hex(if night { a } else { b });
    let c = paint(season);
    to.rect(0, 0, 128, 72, pick(c.wall));
    to.rect(0, 72, 128, 2, pick(c.rail));
    to.rect(0, 74, 128, 20, pick(c.panel));
    to.rect(0, 94, 128, 34, pick(c.floor));
    to.rect(0, 94, 128, 2, pick(c.edge));
    // The light on the wall. That of the fire flickers once it burns well
    let flicker = if season == Season::Winter && lit > 0.9 && sin(t * 5.0) >= 0.5 { 2 } else { 0 };
    let (y, color, much) = match season {
        Season::Winter => (86, 0xFF8C32, 1.0),
        Season::Autumn => (58, 0xFFA040, 1.2),
        Season::Spring => (58, 0xFFE0A0, 1.1),
        Season::Summer => (62, 0xA0E8FF, 0.5),
    };
    for (r, a) in [(62, 0.10), (44, 0.12), (28, 0.17)] {
        disc(30, y, r + flicker, |x, y, w| to.tint(x, y, w, 2, hex(color), a * much * lit));
    }

    window(to, n, season, feast == Some(Feast::NewYear));

    to.rect(64, 110, 56, 2, pick(c.rim));
    to.rect(58, 112, 68, 8, pick(c.rug));
    to.rect(62, 120, 60, 2, pick(c.rim));

    match season {
        Season::Winter => stove(to, t, lit),
        Season::Summer => fan(to, t, lit),
        Season::Spring => lamp(to, lit, hex(0xF0DCC4), hex(0xFFF0C0)),
        Season::Autumn => lamp(to, lit, hex(0xB4623A), hex(0xFFB856)),
    }
    match feast {
        Some(Feast::Christmas) => tree(to, t, lit),
        Some(Feast::NewYear) => pines(to),
        None => {}
    }
    cat(to, n, season == Season::Winter, feast == Some(Feast::Christmas));
    if feast == Some(Feast::NewYear) { mochi(to) } else { food(to, season) }
}

/// 38 by 36 dots of the world outside, at 80, 14
fn window(to: &mut Band, n: &Now, season: Season, new_year: bool) {
    let &Now { t, hour, night, lit, .. } = n;
    let pick = |a, b| hex(if night { a } else { b });
    let frame = pick(0x10121F, 0xE6DFD0);
    let (a, b) = sky(hour);
    to.rect(76, 10, 46, 44, frame);
    bands(to, (a, b), 80, 14, 38, 36);
    if night {
        for i in (0..7).filter(|i| (t + *i as f32 * 1.7) % 5.0 > 0.5) {
            to.rect(82 + any(i, 17) * 2, 16 + any(i + 9, 9) * 2, 2, 2, hex(0xCFD6F0));
        }
        match season {
            Season::Summer => fireworks(to, t),
            Season::Autumn => disc(106, 26, 8, |x, y, w| to.rect(x, y, w, 2, hex(0xFFE9A8))),
            _ => {
                let x = if new_year { 90 } else { 106 }; // not behind the mountain
                disc(x, 24, 6, |x, y, w| to.rect(x, y, w, 2, hex(0xF4E8C0)));
                disc(x + 4, 22, 4, |x, y, w| to.rect(x, y, w, 2, mix(a, b, 0.25)));
            }
        }
    } else if new_year {
        // The sun comes up
        let y = 44 - floor((hour - 6.0).clamp(0.0, 4.0) * 3.0) * 2;
        disc(90, y, 9, |x, y, w| to.rect(x, y, w, 2, hex(0xFF9468)));
        disc(90, y, 7, |x, y, w| to.rect(x, y, w, 2, hex(0xF0483C)));
    } else if season == Season::Summer {
        // A thundercloud, slowly growing and shrinking
        let up = floor(sin(t * 0.25) * 1.5);
        for (x, y, r, c) in [(108, 40, 9, 0xD8E6F0), (97, 40, 8, 0xE4EEF5), (106, 32, 9, 0xF2F6FA), (100, 28, 5, 0xFFFFFF), (110, 26, 6, 0xFFFFFF)] {
            disc(x, y - up, r, |x, y, w| to.rect(x.max(80), y, w.min(118 - x.max(80)), 2, hex(c)));
        }
    } else {
        let x = floor(t * 1.2) % 60;
        for (p, y, w) in [(x, 24, 12), (x - 34, 32, 8)] {
            for i in (0..w).step_by(2).filter(|i| (0..38).contains(&(p + i))) {
                let high = if i > 2 && i < w - 2 { 6 } else { 4 };
                to.rect(80 + p + i, y, 2.min(38 - p - i), high, hex(0xF4F1EA));
            }
        }
    }

    // Hills
    for i in 0..19u32 {
        let q = i as f32;
        // Under snow the hills are smooth
        let rough = if season == Season::Winter { 0.0 } else { 1.6 };
        let h = 2 + floor(3.4 + 2.6 * sin(q * 0.6 + 1.0) + rough * sin(q * 1.4)) * 2;
        let (x, y) = (80 + i as i32 * 2, 50 - h);
        let c = match season {
            Season::Spring => pick(0x18302C, 0x7FAE6A),
            Season::Summer => pick(0x10282A, 0x3F8A56),
            Season::Autumn => pick(0x3A241E, 0xA8622E),
            Season::Winter => pick(0x2A3450, 0x8FA6B8),
        };
        to.rect(x, y, 2, h, c);
        if season == Season::Winter {
            to.rect(x, y, 2, 4.min(h), pick(0x8C9AC0, 0xF4F8FC));
        }
    }
    match season {
        Season::Spring => {
            // A cherry tree
            for (x, y, w, h) in [(106, 34, 4, 16), (102, 34, 4, 2), (110, 32, 4, 2)] {
                to.rect(x, y, w, h, pick(0x241A20, 0x6A4438));
            }
            for (x, y, r, a, b) in [(108, 26, 9, 0x6E4A66, 0xE890AC), (100, 30, 6, 0x7A5472, 0xF2A8C0), (113, 30, 5, 0x7A5472, 0xF2A8C0), (106, 23, 6, 0x9A708E, 0xFFCADA)] {
                disc(x, y, r, |x, y, w| to.rect(x, y, w.min(118 - x), 2, pick(a, b)));
            }
        }
        Season::Summer if !night => {
            for (x, h) in [(104, 16), (112, 12)] {
                to.rect(x, 50 - h, 2, h, hex(0x2F6E3C));
                to.rect(x + 2, 50 - h / 2, 4, 2, hex(0x2F6E3C));
                for (i, j, w, c) in [(-2, -4, 6, 0xFFC928), (-4, -2, 10, 0xFFC928), (-2, 2, 6, 0xF2A81E), (-2, -2, 6, 0x6E3E1E), (-2, 0, 6, 0x6E3E1E), (-4, 0, 2, 0xFFC928), (4, 0, 2, 0xFFC928)] {
                    to.rect(x + i, 50 - h + j, w, 2, hex(c));
                }
            }
        }
        Season::Autumn if !night => {
            for (x, y, r, c, light) in [(84, 42, 6, 0xC8452E, 0xE8643C), (94, 45, 5, 0xE0922E, 0xF4B24C), (104, 41, 7, 0xD8582C, 0xF07A3C), (114, 44, 5, 0xE4AA3C, 0xF8CC64)] {
                to.rect(x - 1, y, 2, 50 - y, hex(0x5E3A2A));
                disc(x, y, r, |x, y, w| to.rect(x.max(80), y, (x + w).min(118) - x.max(80), 2.min(50 - y), hex(c)));
                disc(x - 1, y - 2, r - 3, |x, y, w| to.rect(x.max(80), y, w, 2, hex(light)));
            }
        }
        Season::Winter if new_year => {
            // Mount Fuji
            for i in 0..12 {
                let (y, w) = (26 + i * 2, 4 + i * 2);
                let snow = i < 4 || i == 4 && !night;
                to.rect(106 - w, y, (106 + w).min(118) - 106 + w, 2, if snow { pick(0xA8B4D8, 0xFFFFFF) } else { pick(0x26345E, 0x5878B0) });
                if i == 5 {
                    for x in [96, 102, 108, 114] {
                        to.rect(x, y, 2, 2, pick(0xA8B4D8, 0xFFFFFF));
                    }
                }
            }
        }
        Season::Winter => {
            // Fir trees, white on one side
            for (x, y) in [(86, 34), (110, 32)] {
                to.rect(x - 1, y + 12, 2, 50 - y - 12, pick(0x20181E, 0x5A4236));
                for (i, w) in [2, 4, 6, 4, 8, 10].into_iter().enumerate() {
                    let y = y + i as i32 * 2;
                    to.rect(x - w / 2, y, w, 2, pick(0x1E3A40, 0x3E6E62));
                    to.rect(x - w / 2, y, w / 2, 1, pick(0x9AA8CC, 0xFFFFFF));
                }
            }
        }
        Season::Autumn => {
            // Pampas grass in the wind
            for (i, (x, h)) in [(82, 18), (86, 24), (90, 16), (94, 20)].into_iter().enumerate() {
                let lean = floor(sin(t * 0.9 + i as f32 * 0.7) * 1.5) + 1;
                to.rect(x, 50 - h, 1, h, hex(0x8A7A5C));
                for (j, k) in [(0, 0), (2, 1), (4, 2), (6, 2)] {
                    to.rect(x + (lean * (3 - k)).clamp(-2, 6), 50 - h + j - 2, 3, 2, hex(0xE8DCB4));
                }
            }
        }
        _ => {}
    }

    // What falls
    let falling: Option<(u32, f32, &[u32])> = match season {
        Season::Spring => Some((8, 5.0, &[0xFFD6E2, 0xF8B4C8])),
        Season::Summer => None,
        Season::Autumn => Some((5, 6.0, &[0xE8542E, 0xF0A03A, 0xC83C2C])),
        Season::Winter => Some((11, 7.0, &[0xFFFFFF])),
    };
    if let Some((many, fast, colors)) = falling {
        for i in 0..many {
            let way = any(i + 5, 34) as f32 + t * fast;
            let (y, sway) = (floor(way % 34.0) / 2 * 2, sin(way * 0.35 + i as f32));
            let drift = if season == Season::Winter { 0.6 } else { 2.6 };
            let x = (any(i, 18) + floor(sway * drift)).clamp(0, 18) * 2;
            to.rect(80 + x, 14 + y, 2, 2, hex(colors[i as usize % colors.len()]));
        }
    }
    to.rect(98, 14, 2, 36, frame);
    to.rect(74, 54, 50, 3, pick(0x262B45, 0xF4EEE0));
    if season == Season::Summer {
        // A wind chime, which swings in the wind of the fan
        let swing = floor(sin(t * 5.0) * 2.4 * lit);
        to.rect(88, 10, 1, 6, hex(0xD8E0E8));
        for (x, y, w, c) in [(85, 16, 7, 0xBCE8F4), (84, 18, 9, 0x8ED2EA), (84, 20, 9, 0xF0708A), (84, 22, 9, 0x8ED2EA)] {
            to.rect(x, y, w, 2, hex(c));
        }
        to.rect(88 + swing / 2, 24, 1, 4, hex(0xD8E0E8));
        to.rect(86 + swing, 28, 5, 9, hex(0xF8F4E8));
        to.rect(88 + swing, 30, 1, 5, hex(0xE0566A));
    }
}

fn fireworks(to: &mut Band, t: f32) {
    // Eight directions, twice
    const WAYS: [(f32, f32); 8] = [(1.0, 0.0), (0.7, 0.7), (0.0, 1.0), (-0.7, 0.7), (-1.0, 0.0), (-0.7, -0.7), (0.0, -1.0), (0.7, -0.7)];
    for (k, every, x, y, c) in [(0.0, 3.6, 108, 26, 0xFFB03C), (1.7, 4.4, 92, 30, 0x6CD8FF), (3.0, 5.2, 104, 34, 0xFF6C94)] {
        let u = (t + k) % every;
        if u < 0.5 {
            to.rect(x, 48 - floor(u * 2.0 * (48 - y) as f32), 2, 3, hex(0xFFE8B0));
        } else if u < 2.0 {
            let k = (u - 0.5) / 1.5;
            for (r, a) in [(12.0, 1.0), (7.0, 0.7)] {
                let r = r * ease(k);
                for (i, j) in WAYS {
                    let (x, y) = (x + floor(i * r), y + floor(j * r + k * k * 4.0));
                    if (80..117).contains(&x) && (14..49).contains(&y) {
                        to.tint(x, y, 2, 2, mix(hex(0xFFFFFF), hex(c), k * 3.0), a * (1.0 - k * k));
                    }
                }
            }
        }
    }
}

fn stove(to: &mut Band, t: f32, lit: f32) {
    for (x, y, w, h, c) in [
        (26, 44, 8, 22, 0x14161E), (24, 44, 12, 3, 0x262A36), (24, 58, 12, 3, 0x262A36), (10, 64, 40, 4, 0x363B49),
        (12, 68, 36, 34, 0x20242E), (12, 68, 2, 34, 0x363B49), (16, 74, 28, 20, 0x0C0D12), (14, 102, 5, 4, 0x14161E),
        (41, 102, 5, 4, 0x14161E), (27, 97, 6, 2, 0x4A5060),
    ] {
        to.rect(x, y, w, h, hex(c));
    }
    if lit > 0.02 {
        let q = floor(t * 6.0) as u32 % 3;
        to.tint(16, 74, 28, 20, hex(0x96240E), lit);
        for i in 0..7 {
            let tall = 3.0 + any(i * 3 + q, 100) as f32 * 0.04 + 3.0 * sin((i as f32 + 0.5) / 7.0 * PI);
            let (x, h) = (16 + i as i32 * 4, floor(tall * lit) * 2);
            to.rect(x, 94 - h, 4, h, hex(0xF2561F));
            to.rect(x, 94 - h / 4 * 2, 4, h / 4 * 2, hex(0xFFC65A));
        }
        to.rect(18, 91, 24, 3, hex(0xFFE2A0));
    }
}

/// A floor lamp: the shade while OFF and while ON
fn lamp(to: &mut Band, lit: f32, off: Rgb, on: Rgb) {
    for (x, y, w, h, c) in [(29, 62, 3, 40, 0x3A2C28), (31, 62, 1, 40, 0x5A463E), (22, 102, 17, 2, 0x4A3832), (20, 104, 21, 3, 0x30241F)] {
        to.rect(x, y, w, h, hex(c));
    }
    let shade = mix(mix(off, [0; 3], 0.35), on, lit);
    for i in 0..10 {
        let w = 18 + i / 2 * 4;
        let y = 42 + i * 2;
        to.rect(30 - w / 2, y, w, 2, shade);
        // Brighter in the middle, where the bulb is
        to.tint(30 - w / 4, y, w / 2, 2, [255; 3], 0.12 + 0.4 * lit);
        to.tint(30 + w / 2 - 4, y, 4, 2, [0; 3], 0.12);
    }
    to.rect(12, 62, 36, 2, mix(shade, [0; 3], 0.3));
    // The pool of light on the floor
    for (r, y) in [(16, 108), (24, 110), (28, 112), (24, 114), (16, 116)] {
        to.tint(30 - r, y, r * 2, 2, on, 0.28 * lit);
    }
    to.rect(38, 64, 1, 8, hex(0xC8B89A));
    to.rect(37, 72, 3, 3, hex(0xC8B89A));
}

/// An electric fan
fn fan(to: &mut Band, t: f32, lit: f32) {
    const X: i32 = 30;
    const Y: i32 = 62;
    for (x, y, w, h, c) in [(28, 80, 5, 22, 0xD4DCE2), (31, 80, 2, 22, 0xA8B4BE), (18, 102, 25, 3, 0xE8EEF2), (16, 105, 29, 3, 0xB4C0CA), (22, 103, 3, 1, 0x4AA8D8), (27, 103, 3, 1, 0xE86A6A)] {
        to.rect(x, y, w, h, hex(c));
    }
    disc(X, Y, 20, |x, y, w| to.rect(x, y, w, 2, hex(0xDCE6EC)));
    disc(X, Y, 18, |x, y, w| to.rect(x, y, w, 2, hex(0x2A4658)));
    // The blades: four sectors that turn
    let turn = t * 7.0 * lit + 0.3;
    let (s, c) = (sin(turn), sin(turn + PI / 2.0));
    for j in (-16..16).step_by(2) {
        for i in (-16..16).step_by(2) {
            let (x, y) = (i as f32 + 1.0, j as f32 + 1.0);
            let (u, v) = (x * c + y * s, y * c - x * s);
            if x * x + y * y < 250.0 && u * v * (u * u - v * v) > 0.0 {
                to.rect(X + i, Y + j, 2, 2, hex(0x5CB8DC));
            }
        }
    }
    disc(X, Y, 16, |x, y, w| to.tint(x, y, w, 2, hex(0x9ADCF0), 0.35 * lit));
    for r in [-10, 0, 10] {
        to.tint(X + r, Y - 14, 1, 28, [255; 3], 0.3);
        to.tint(X - 14, Y + r, 28, 1, [255; 3], 0.3);
    }
    disc(X, Y, 4, |x, y, w| to.rect(x, y, w, 2, hex(0xF4F8FA)));
    // The wind
    for (k, y) in [(0.0, 50), (0.45, 60), (0.8, 70), (0.2, 78)] {
        let u = (t * 0.9 + k) % 1.0;
        let (x, w) = (50 + floor(u * 34.0), 14);
        to.tint(x, y, w, 2, hex(0xE8FAFF), 0.55 * sin(u * PI) * lit);
        to.tint(x + w, y - 2, 4, 2, hex(0xE8FAFF), 0.45 * sin(u * PI) * lit);
    }
}

/// A Christmas tree. Its lights take turns, and are brighter while the plug is ON
fn tree(to: &mut Band, t: f32, lit: f32) {
    to.rect(62, 98, 4, 8, hex(0x5A3A2A));
    to.rect(58, 104, 12, 5, hex(0xA83A40));
    let (dark, light) = (hex(0x1F5A44), hex(0x2F7A58));
    for (top, rows, wide) in [(82, 9, 4), (70, 8, 2), (60, 7, 0)] {
        for i in 0..rows {
            let w = 4 + wide + i / 2 * 4;
            to.rect(64 - w / 2, top + i * 2, w, 2, dark);
            to.rect(64 - w / 2, top + i * 2, w / 2, 2, light);
        }
    }
    for (i, (x, y)) in [(62, 66), (66, 70), (58, 76), (64, 78), (68, 82), (56, 88), (62, 90), (70, 92), (54, 96), (66, 97)].into_iter().enumerate() {
        let c = hex([0xFFD24A, 0xFF5A5A, 0x6CC8FF][i % 3]);
        let glows = !(floor(t * 1.5) as usize + i).is_multiple_of(3);
        to.rect(x, y, 2, 2, mix(c, [0; 3], if glows { 0.0 } else { 0.5 }));
        if glows {
            to.tint(x - 2, y, 6, 2, c, 0.35 * lit);
            to.tint(x, y - 2, 2, 6, c, 0.35 * lit);
        }
    }
    for (x, y, w, h) in [(63, 54, 2, 8), (60, 57, 8, 2), (62, 56, 4, 4)] {
        to.rect(x, y, w, h, hex(0xFFE070));
    }
}

/// Bamboo and pine at the door, for the New Year
fn pines(to: &mut Band) {
    for (x, y, light) in [(53, 74, 0x7CB85C), (59, 74, 0x7CB85C), (56, 66, 0x8CC86A)] {
        // Cut at a slant
        to.rect(x, y + 2, 4, 28, hex(light));
        to.rect(x + 2, y, 2, 2, hex(light));
        to.rect(x + 3, y + 2, 1, 28, hex(0x4E8A44));
        to.rect(x, y + 2, 2, 2, hex(0xE8F0C0));
        to.rect(x, y + 12, 4, 1, hex(0x3E7038));
    }
    for (x, y, w, h, c) in [
        (50, 90, 16, 4, 0x2E6A48), (52, 87, 4, 3, 0x2E6A48), (61, 86, 3, 4, 0x2E6A48), (52, 94, 12, 12, 0xC8A060), (52, 97, 12, 2, 0xF4F0E8),
        (52, 101, 12, 2, 0xD03A44), (57, 90, 3, 3, 0xD03A44), (51, 91, 2, 2, 0xD03A44),
    ] {
        to.rect(x, y, w, h, hex(c));
    }
}

/// Two rice cakes and a mandarin on a stand
fn mochi(to: &mut Band) {
    for (x, y, w, h, c) in [
        (69, 87, 6, 5, 0xF89C34), (71, 85, 2, 2, 0x5E8A44), (74, 85, 3, 2, 0x5E8A44), (67, 92, 10, 5, 0xFFFDF6), (66, 93, 12, 3, 0xFFFDF6), (67, 96, 10, 1, 0xD8D0C4),
        (65, 97, 14, 6, 0xFFFDF6), (64, 98, 16, 4, 0xFFFDF6), (65, 102, 14, 1, 0xD8D0C4), (62, 103, 20, 2, 0xD8A868), (66, 105, 12, 7, 0xC08C50), (70, 107, 4, 3, 0x7A5430),
        (66, 103, 3, 5, 0xF4F0E8), (75, 103, 3, 5, 0xF4F0E8), (67, 103, 1, 5, 0xD03A44), (76, 103, 1, 5, 0xD03A44),
    ] {
        to.rect(x, y, w, h, hex(c));
    }
}

/// The cat, or the rabbit chosen instead
fn cat(to: &mut Band, n: &Now, scarf: bool, hat: bool) {
    if n.pet != Pet::Cat {
        return rabbit::sit(to, n, n.pet, scarf, hat);
    }
    let &Now { t, night, lit, .. } = n;
    let pick = |a, b| hex(if night { a } else { b });
    let shut = night || blinks(t);
    let y = 82 + if night { floor(t / 1.8) % 2 } else { 0 };
    let tail = if night { 0 } else { floor(beat(t, 3.3, 0.8) * 2.9) * 2 };
    let orange = mix(hex(0xC9763A), hex(0xE88F48), lit * 0.8);
    let white = mix(pick(0xB9BCCB, 0xECE6DA), hex(0xFFEED2), lit * 0.8);
    to.tint(80, 115, 36, 3, [0; 3], 0.2);
    to.rect(110, 106, 6, 5, orange);
    to.rect(114, 98 - tail, 4, 10 + tail, orange);
    to.rect(114, 96 - tail, 4, 3, white);
    let dark = hex(0x1A1620);
    half(to, &CAT, 80, y, |c| match c {
        b'k' => Some(pick(0x12131F, 0x2A2530)),
        b'o' => Some(orange),
        b'p' => Some(hex(0xE79A8C)),
        b'w' => Some(white),
        b'n' => Some(hex(0xC65A5E)),
        b'e' => Some(if shut { orange } else { dark }),
        _ => None,
    });
    if shut {
        to.rect(84, y + 15, 6, 2, dark);
        to.rect(102, y + 15, 6, 2, dark);
    }
    to.tint(80, y + 6, 2, 12, hex(0xFFC070), lit * 0.8);
    to.tint(80, y + 22, 2, 10, hex(0xFFC070), lit * 0.8);
    if hat {
        for (i, (x, w)) in [(98, 6), (94, 10), (92, 14), (90, 16), (88, 18)].into_iter().enumerate() {
            to.rect(x, y - 8 + i as i32 * 2, w, 2, hex(0xD03A44));
        }
        to.rect(86, y + 2, 22, 3, hex(0xF6F2EA));
        to.rect(102, y - 10, 5, 5, hex(0xF6F2EA));
    }
    if scarf {
        to.rect(80, y + 19, 32, 4, hex(0xC83C46));
        to.rect(84, y + 23, 6, 7, hex(0xC83C46));
        to.rect(84, y + 28, 6, 2, hex(0xF0D8C8));
    }
    if night {
        let z = t % 3.6 / 3.6;
        let (x, y, a) = (114 + floor(z * 3.0) * 2, 78 - floor(z * 8.0) * 2, sin(z * PI));
        for (i, j, w) in [(0, 0, 6), (2, 2, 2), (0, 4, 6)] {
            to.tint(x + i, y + j, w, 2, hex(0xCFD6F0), a);
        }
    }
}

/// On a small plate in front of the cat
fn food(to: &mut Band, season: Season) {
    let what: &[(i32, i32, i32, i32, u32)] = match season {
        // Dango
        Season::Spring => &[(64, 101, 6, 6, 0xF4A0B8), (70, 101, 6, 6, 0xF8F4E8), (76, 101, 6, 6, 0x9CC47A), (60, 103, 4, 2, 0xC8A070), (65, 102, 2, 2, 0xFFD0DC), (77, 102, 2, 2, 0xC4E0A4)],
        // Watermelon
        Season::Summer => &[(68, 97, 4, 2, 0xE84A50), (66, 99, 8, 2, 0xE84A50), (64, 101, 12, 2, 0xE84A50), (62, 103, 16, 2, 0xE84A50), (61, 105, 18, 1, 0xF0F0D0), (60, 106, 20, 2, 0x3C8A4A), (69, 100, 1, 2, 0x2A1418), (66, 103, 1, 2, 0x2A1418), (73, 103, 1, 2, 0x2A1418)],
        // A persimmon and a chestnut
        Season::Autumn => &[(62, 99, 8, 8, 0xE8782C), (60, 101, 12, 5, 0xE8782C), (63, 98, 6, 2, 0x5E8A44), (62, 101, 2, 2, 0xFFB070), (75, 101, 4, 2, 0xA05A30), (73, 103, 8, 3, 0xA05A30), (73, 106, 8, 2, 0xD8A870)],
        // Mandarins
        Season::Winter => &[(61, 102, 8, 6, 0xF08C24), (71, 102, 8, 6, 0xF08C24), (66, 97, 8, 6, 0xF89C34), (69, 96, 2, 2, 0x5E8A44), (67, 98, 2, 2, 0xFFC878)],
    };
    to.rect(58, 108, 24, 2, hex(0xE4E0D4));
    to.rect(62, 110, 16, 1, hex(0xA8A498));
    for &(x, y, w, h, c) in what {
        to.rect(x, y, w, h, hex(c));
    }
}

const HERO: [&[u8; 8]; 11] = [
    b"..kk....", b"..kk....", b".kkkkkkk", b"kwwwwwww", b"kwwwwwww", b"kwwwwwww", b"kwwwwwww", b"kwwwwwww", b"kswwwwww",
    b"kssssssw", b".kkkkkkk",
];

/// What stands in the way of the runner at `x`, standing on `ground`: a tree, or something lower. `c` makes a color fit the hour
fn obstacle(to: &mut Band, ground: i32, x: i32, tall: bool, season: Season, new_year: bool, c: impl Fn(u32) -> Rgb) {
    let rects: &[(i32, i32, i32, i32, u32)] = match (season, tall) {
        // A daruma
        (Season::Winter, false) if new_year => &[
            (-8, 16, 16, 14, 0xD83A40), (-10, 13, 20, 10, 0xD83A40), (-5, 18, 10, 2, 0xD83A40), (-6, 15, 12, 8, 0xF8EAD8), (-6, 15, 5, 2, 0x20242E), (1, 15, 5, 2, 0x20242E),
            (-5, 12, 3, 3, 0x20242E), (2, 12, 3, 3, 0x20242E), (-1, 9, 2, 1, 0xC04838), (-3, 5, 6, 3, 0xF0C050),
        ],
        // Cherry
        (Season::Spring, true) => &[(-2, 12, 4, 12, 0x6A4438)],
        // Tulips
        (Season::Spring, false) => &[
            (-8, 8, 2, 8, 0x4E9A50), (-1, 10, 2, 10, 0x4E9A50), (6, 8, 2, 8, 0x4E9A50), (-10, 4, 20, 4, 0x3F8446), (-10, 14, 6, 6, 0xF0507A), (-10, 15, 2, 1, 0xF0507A),
            (-6, 15, 2, 1, 0xF0507A), (-3, 16, 6, 6, 0xFFD04A), (-3, 17, 2, 1, 0xFFD04A), (1, 17, 2, 1, 0xFFD04A), (4, 14, 6, 6, 0xF47AA0),
        ],
        // A palm
        (Season::Summer, true) => &[
            (-2, 8, 3, 8, 0x8A6240), (-1, 14, 3, 6, 0x9A7048), (0, 20, 3, 6, 0x8A6240), (-10, 24, 24, 3, 0x2F8A54), (-12, 21, 6, 4, 0x2F8A54), (10, 21, 6, 4, 0x2F8A54),
            (-6, 27, 16, 2, 0x48A868), (-6, 18, 3, 5, 0x26744A), (7, 18, 3, 5, 0x26744A), (-1, 20, 3, 3, 0x6E4A2C),
        ],
        // A watermelon
        (Season::Summer, false) => &[],
        // A maple
        (Season::Autumn, true) => &[(-2, 12, 4, 12, 0x5E3A2A)],
        // A pumpkin
        (Season::Autumn, false) => &[
            (-10, 11, 20, 8, 0xE88428), (-8, 13, 16, 13, 0xE88428), (-4, 13, 2, 13, 0xC8641C), (3, 13, 2, 13, 0xC8641C), (-1, 16, 3, 4, 0x5E8A44), (-8, 11, 2, 4, 0xF8A850),
        ],
        // A fir
        (Season::Winter, true) => &[
            (-2, 4, 4, 4, 0x5A4236), (-10, 8, 20, 4, 0x2F6E58), (-7, 12, 14, 4, 0x3A8068), (-8, 14, 16, 2, 0x2F6E58), (-5, 18, 10, 4, 0x3A8068), (-6, 18, 12, 2, 0x2F6E58),
            (-3, 24, 6, 6, 0x3A8068), (-1, 26, 2, 2, 0xFFFFFF), (-3, 24, 6, 2, 0xF4F8FC), (-5, 20, 6, 2, 0xF4F8FC), (-7, 14, 8, 2, 0xF4F8FC), (-10, 9, 10, 2, 0xF4F8FC),
        ],
        // A snowman
        (Season::Winter, false) => &[
            (-8, 9, 16, 7, 0xF8FBFF), (-6, 11, 12, 11, 0xF8FBFF), (-5, 18, 10, 8, 0xF8FBFF), (4, 9, 4, 7, 0xC8D6E8), (-5, 12, 10, 2, 0xD84450), (-3, 16, 2, 2, 0x20242E),
            (2, 16, 2, 2, 0x20242E), (-5, 20, 10, 2, 0x20242E), (-3, 23, 6, 3, 0x20242E), (-1, 14, 3, 1, 0xF08C24),
        ],
    };
    // x, height of the top edge above the ground, width, height
    for &(i, top, w, h, color) in rects {
        to.rect(x + i, ground - top, w, h.min(top), c(color));
    }
    let discs: &[(i32, i32, i32, u32)] = match (season, tall) {
        (Season::Spring, true) => &[(-4, 16, 8, 0xE890AC), (5, 17, 7, 0xEE9CB6), (0, 23, 8, 0xF6B4C8), (-2, 25, 4, 0xFFD0DE)],
        (Season::Autumn, true) => &[(-4, 16, 8, 0xC8452E), (5, 17, 7, 0xD8582C), (0, 23, 8, 0xE8743A), (-2, 25, 4, 0xF8A850)],
        (Season::Summer, false) => &[(0, 8, 8, 0x2F8A48)],
        _ => &[],
    };
    for &(i, up, r, color) in discs {
        disc(x + i, ground - up, r, |x, y, w| to.rect(x, y, w, 2, c(color)));
    }
    if (season, tall) == (Season::Summer, false) {
        for i in [-5, -1, 3] {
            to.rect(x + i, ground - 13, 2, 11, c(0x1C5A30));
        }
    }
}

fn game(to: &mut Band, n: &Now, far: i32, season: Season, feast: Option<Feast>) {
    let &Now { t, hour, night, lit, .. } = n;
    let dusk = !night && !(7.5..16.5).contains(&hour);
    let near = hex(0x161B2A);
    let rim = hex(if night { 0x4A5E96 } else if dusk { 0xFFA463 } else { 0x8FB4C8 });
    let (a, b) = sky(hour);
    // Without power the whole country is subdued
    let dull = |c| mix(c, hex(if night { 0x05060C } else { 0x3A4254 }), (1.0 - lit) * if night { 0.25 } else { 0.45 });
    let (a, b, rim) = (dull(a), dull(b), dull(rim));
    bands(to, (a, b), 0, 0, 128, 104);
    if night {
        for i in 0..14 {
            to.rect(any(i, 64) * 2, any(i + 30, 32) * 2, 2, 2, hex(if i % 3 > 0 { 0x5A6494 } else { 0xC8D0F0 }));
        }
    }
    let (y, r, sun) = if night { (34, 10, 0xF0E8CC) } else if dusk { (70, 22, 0xFFD9A0) } else { (36, 12, 0xFFF6DC) };
    let sun = if feast == Some(Feast::NewYear) && !night { 0xF0483C } else { sun };
    disc(94, y, r, |x, y, w| to.rect(x, y, w, 2, dull(hex(sun))));
    let c = |v| dull(mix(hex(v), hex(0x10142C), if night { 0.5 } else if dusk { 0.15 } else { 0.0 }));
    let (hill, ground, grain) = match season {
        Season::Spring => (0x4E8A5A, 0x5A9A54, 0x7CBA6C),
        Season::Summer => (0x2E8A8E, 0xD8BE84, 0xF0DCA8),
        Season::Autumn => (0xA85A34, 0x8A5A34, 0xC88A48),
        Season::Winter => (0x7E98B8, 0xDCE8F4, 0xB4C8DC),
    };

    // Hills, the nearer the faster: speed, height, and two waves of (steepness, size)
    for (j, (speed, high, (p1, s1), (p2, s2))) in
        [(0.05, 34, (0.09, 6.0), (0.23, 3.0)), (0.13, 24, (0.13, 5.0), (0.31, 3.0)), (0.28, 14, (0.2, 3.0), (0.47, 2.0))]
            .into_iter()
            .enumerate()
    {
        let j = j as f32;
        let color = mix(b, c(hill), 0.3 + j * 0.3);
        for i in 0..64 {
            let p = floor((i as f32 * 2.0 + far as f32 * speed) / 2.0) as f32;
            let h = high + floor(sin(p * p1 + j * 2.0) * s1 + sin(p * p2) * s2);
            to.rect(i * 2, 104 - h, 2, h, color);
        }
    }
    if season == Season::Summer {
        // The sea, with the light on it
        to.rect(0, 84, 128, 20, c(0x2F8EC4));
        to.rect(0, 84, 128, 2, c(0x6CC4E4));
        for i in 0..9 {
            let (x, y) = ((any(i, 160) - far / 4 + floor(sin(t + i as f32) * 2.0) * 2).rem_euclid(160) - 16, 88 + i as i32 % 4 * 4);
            to.rect(x, y, 10, 2, c(0x8CD8EE));
        }
        to.rect(0, 102, 128, 2, c(0xF4FAFC));
    }
    to.rect(0, 104, 128, 24, c(ground));
    to.rect(0, 104, 128, 2, mix(c(grain), rim, 0.4));
    for i in 0..7 {
        to.rect((i * 22 - far).rem_euclid(154) - 14, 112 + i % 2 * 6, 8, 2, c(grain));
    }

    // A tree and a block in turn. How high to jump depends only on how near they are
    let mut jump = 0.0f32;
    for i in 0..2 {
        let x = (i * 128 - far + 90).rem_euclid(256) - 15;
        obstacle(to, 104, x, i == 1, season, feast == Some(Feast::NewYear), c);
        let d = (x - 42) as f32 / 29.0;
        jump = jump.max(1.0 - d * d);
    }
    let y = floor((77.0 - jump * 30.0) / 2.0) * 2;
    let air = jump > 0.02;
    let gold = hex(0xFFC23E);
    let scarf = mix(hex(0xC8584C), gold, lit);
    for i in 1..3 {
        disc(42 - i * 9, y + 12, 10, |x, y, w| to.tint(x, y, w, 2, gold, lit * (0.34 - 0.1 * i as f32)));
    }
    for i in 0..3 {
        to.tint((i * 61 - far * 12 / 5).rem_euclid(170) - 30, 40 + i * 13, 18, 1, [255; 3], lit * 0.6);
    }
    for i in 0..7 {
        let q = i as f32;
        let wave = floor(sin(t * (4.0 + if lit > 0.5 { 5.0 } else { 0.0 }) - q * 0.8) * 1.4 * q / 4.0) * 2;
        to.rect(26 - i * 2, y + 15 + wave - if air { i / 3 * 2 } else { 0 }, 2, if i > 5 { 2 } else { 4 }, scarf);
    }
    if n.pet != Pet::Cat {
        rabbit::ears(to, n.pet, y, t, air);
    }
    half(to, &HERO, 26, y, |c| match c {
        b'k' => Some(near),
        b'w' => Some(hex(0xF6F7FA)),
        b's' => Some(hex(0xB9C2D4)),
        _ => None,
    });
    to.rect(28, y + 15, 28, 3, scarf);
    let (top, high) = if blinks(t) { (11, 2) } else { (8, 5) };
    to.rect(42, y + top, 2, high, near);
    to.rect(50, y + top, 2, high, near);
    let (left, right) = if air { (3, 3) } else if far / 9 % 2 == 1 { (5, 2) } else { (2, 5) };
    to.rect(32, y + 22, 5, left, near);
    to.rect(45, y + 22, 5, right, near);
    if feast == Some(Feast::Christmas) {
        for (i, (x, w)) in [(38, 5), (37, 9), (36, 12), (35, 14)].into_iter().enumerate() {
            to.rect(x, y - 5 + i as i32 * 2, w, 2, hex(0xD03A44));
        }
        to.rect(33, y + 3, 18, 2, hex(0xF6F2EA));
        to.rect(35, y - 7, 4, 4, hex(0xF6F2EA));
    }

    if feast == Some(Feast::NewYear) {
        // A kite
        let (x, y) = (70 + floor(sin(t * 0.7) * 3.0) * 2, 50 + floor(sin(t * 1.1) * 2.0) * 2);
        for (i, j, w, h, v) in [(0, 0, 14, 16, 0xF8F4E8), (0, 0, 14, 2, 0xD83A40), (0, 14, 14, 2, 0xD83A40), (0, 0, 2, 16, 0xD83A40), (12, 0, 2, 16, 0xD83A40), (5, 4, 4, 8, 0xD83A40)] {
            to.rect(x + i, y + j, w, h, c(v));
        }
        for i in 0..5 {
            let sway = floor(sin(t * 4.0 - i as f32) * 1.4);
            to.rect(x + 2 + sway, y + 16 + i * 2, 1, 2, c(0xF8F4E8));
            to.rect(x + 11 + sway, y + 16 + i * 2, 1, 2, c(0xF8F4E8));
        }
    }

    // In the air, before everything else
    let flying: Option<(u32, i32, &[u32])> = match season {
        Season::Spring => Some((12, 12, &[0xFFD6E2, 0xF8B4C8])),
        Season::Summer => None,
        Season::Autumn => Some((8, 15, &[0xE8542E, 0xF0A03A, 0xC83C2C])),
        Season::Winter => Some((18, 18, &[0xFFFFFF])),
    };
    if let Some((many, fast, colors)) = flying {
        for i in 0..many {
            let y = (any(i + 5, 104) + floor(t * fast as f32)) % 104;
            let x = (any(i, 140) - far / 2 + floor(sin(y as f32 * 0.09 + i as f32) * 5.0)).rem_euclid(140) - 6;
            to.rect(x / 2 * 2, y / 2 * 2, 2, 2, c(colors[i as usize % colors.len()]));
        }
    }
}
