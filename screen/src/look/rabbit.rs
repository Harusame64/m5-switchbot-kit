//! Rabbits of four kinds: one in place of the cat, and all of them on a hill of their own
use super::*;

/// Colors of a kind: head and ears, body, inside of the ears, the white of its belly, the line around it
struct Fur {
    head: u32,
    body: u32,
    ear: u32,
    belly: u32,
    line: u32,
    /// Its ears hang down
    lop: bool,
}

fn fur(pet: Pet) -> Fur {
    match pet {
        Pet::Brown => Fur { head: 0xB87C4C, body: 0xB87C4C, ear: 0xE8A898, belly: 0xF0DCC0, line: 0x3A2620, lop: false },
        Pet::Lop => Fur { head: 0xB4AEB8, body: 0xB4AEB8, ear: 0x8C8494, belly: 0xF0ECF0, line: 0x34303C, lop: true },
        Pet::Panda => Fur { head: 0x565060, body: 0xF6F2EC, ear: 0xD88C98, belly: 0xFFFFFF, line: 0x26222C, lop: false },
        Pet::Cat | Pet::White => Fur { head: 0xF8F4F0, body: 0xF8F4F0, ear: 0xF4A8B4, belly: 0xFFFFFF, line: 0x5A4C58, lop: false },
    }
}

/// The left half. h: head, o: body, w: belly, p: ears inside, b: cheeks, n: nose, e: eyes
const EARS: [&[u8; 8]; 5] = [b"..kkk...", b".khhhk..", b".khphk..", b".khphk..", b"..khphk."];
const REST: [&[u8; 8]; 15] = [
    b"..khhhkk", b".khhhhhh", b"khhhhhhh", b"khhhhhhw", b"khhehhhw", b"khhehhww", b"kbbhhwwn", b"kbbhwwww", b".khhwwww", b"..kkkwww",
    b".koooooo", b"koooowww", b"kooowwww", b"kookowww", b".kkkkkkk",
];

pub(super) fn sit(to: &mut Band, n: &Now, pet: Pet, scarf: bool, hat: bool) {
    let &Now { t, night, lit, .. } = n;
    let f = fur(pet);
    let shut = night || blinks(t);
    // It breathes at night, and hops for joy now and then by day
    let hop = if night { 0 } else { floor(beat(t + 2.0, 6.1, 0.9).max(beat(t + 1.2, 6.1, 0.7)) * 2.9) * 2 };
    let y = 78 - hop + if night { floor(t / 1.8) % 2 } else { 0 };
    let tone = |v: u32| mix(mix(hex(v), hex(0x2A2C48), if night { 0.28 } else { 0.0 }), hex(0xFFE0B8), lit * 0.14);
    let color = |k: u8| match k {
        b'k' => Some(tone(f.line)),
        b'h' => Some(tone(f.head)),
        b'o' => Some(tone(f.body)),
        b'w' => Some(tone(f.belly)),
        b'p' => Some(tone(f.ear)),
        b'b' => Some(tone(0xF4A0A8)),
        b'n' => Some(tone(0xE0647C)),
        b'e' => Some(if shut { tone(f.head) } else { hex(0x1C1620) }),
        _ => None,
    };
    to.tint(80, 115, 36, 3, [0; 3], if hop > 0 { 0.12 } else { 0.2 });
    // The tail
    disc(113, y + 32, 5, |x, y, w| to.rect(x, y, w, 2, tone(f.line)));
    disc(113, y + 32, 4, |x, y, w| to.rect(x, y, w, 2, tone(0xFFFFFF)));
    if !f.lop {
        // One ear turns to listen
        let turn = floor(beat(t, 3.7, 0.7) * 1.9) * 2;
        for (i, row) in EARS.into_iter().enumerate() {
            let y = y - 10 + i as i32 * 2;
            let lean = if i < 3 { turn } else { turn / 2 };
            for (b, k) in row.iter().enumerate() {
                if let Some(c) = color(*k) {
                    to.rect(80 + b as i32 * 2, y, 2, 2, c);
                    to.rect(110 - b as i32 * 2 + lean, y, 2, 2, c);
                }
            }
        }
    }
    half(to, &REST, 80, y, color);
    if f.lop {
        let swing = floor(beat(t, 3.7, 0.8) * 1.9) * 2;
        for (x, out) in [(76, -swing), (108, swing)] {
            to.rect(x + 1, y, 7, 2, tone(f.line));
            to.rect(x, y + 2, 9, 8, tone(f.line));
            to.rect(x + 1, y + 2, 6, 8, tone(f.ear));
            to.rect(x + out, y + 10, 9, 12, tone(f.line));
            to.rect(x + 1 + out, y + 10, 6, 10, tone(f.ear));
        }
    }
    if shut {
        to.rect(85, y + 11, 5, 1, hex(0x1C1620));
        to.rect(103, y + 11, 5, 1, hex(0x1C1620));
    } else {
        for x in [86, 104] {
            to.rect(x, y + 8, 1, 1, hex(0xFFFFFF));
            to.rect(x + 1, y + 11, 1, 1, hex(0x7A5A78));
        }
        // It chews
        if t % 2.8 < 1.4 {
            to.rect(94, y + 14 + floor(t * 6.0) % 2, 4, 1, tone(0xC88C90));
        }
    }
    if hat {
        for (i, (x, w)) in [(98, 6), (95, 8), (92, 11), (90, 14), (88, 16)].into_iter().enumerate() {
            to.rect(x, y - 9 + i as i32 * 2, w, 2, hex(0xD03A44));
        }
        to.rect(86, y + 1, 20, 3, hex(0xF6F2EA));
        to.rect(102, y - 11, 5, 5, hex(0xF6F2EA));
    }
    if scarf {
        to.rect(82, y + 19, 28, 4, hex(0xC83C46));
        to.rect(85, y + 23, 6, 7, hex(0xC83C46));
        to.rect(85, y + 28, 6, 2, hex(0xF0D8C8));
    }
    if night {
        let z = t % 3.6 / 3.6;
        let (x, y, a) = (116 + floor(z * 3.0) * 2, 78 - floor(z * 8.0) * 2, sin(z * PI));
        for (i, j, w) in [(0, 0, 6), (2, 2, 2), (0, 4, 6)] {
            to.tint(x + i, y + j, w, 2, hex(0xCFD6F0), a);
        }
    }
}

/// For the runner of the game, whose body begins at `y`. They stream back when it jumps
pub(super) fn ears(to: &mut Band, pet: Pet, y: i32, t: f32, air: bool) {
    let f = fur(pet);
    for x in [32, 42] {
        if f.lop {
            let y = y + 4 + if air { -4 } else { 0 };
            let x = if x == 32 { 22 } else { 54 };
            to.rect(x, y, 8, 14, hex(f.line));
            to.rect(x + 1, y + 1, 6, 12, hex(f.ear));
        } else {
            for i in 0..7 {
                let lean = if air { i * 2 } else { floor(sin(t * 5.0) * i as f32 * 0.25) };
                to.rect(x - lean, y + 2 - i * 2, 7, 2, hex(f.line));
                if i < 6 {
                    to.rect(x + 1 - lean, y + 2 - i * 2, 5, 2, hex(f.head));
                    to.rect(x + 2 - lean, y + 2 - i * 2, 2, 2, hex(f.ear));
                }
            }
        }
    }
}

/// Facing right. d: the hanging ear
const HOP: [&[u8]; 11] = [
    b".......hh.hh..", b".......hp.hp..", b".......hphhp..", b"........hhhh..", b".......hhhhhh.", b"..oooohhhhheh.", b".oooooohhhhhhp", b"wooooooohhbbh.",
    b"wwoooooooow...", b".oooooooowww..", b".ooow..ooo....",
];
const HOP_LOP: [&[u8]; 8] = [
    b"........hhhh..", b".......hddhhh.", b"..oooohhddheh.", b".ooooohhddhhhp", b"wooooooohdbbh.", b"wwoooooooow...", b".oooooooowww..", b".ooow..ooo....",
];
const LOAF: [&[u8]; 7] = [b"........hhhh..", b".....pphhhhhh.", b"..oohhphhhhhh.", b".oooooohhheeh.", b"woooooohhhhhhp", b"wwoooooohbbh..", b".oooooooooo..."];

#[allow(clippy::too_many_arguments)]
fn small(to: &mut Band, pet: Pet, x: i32, y: i32, left: bool, asleep: bool, shut: bool, c: &impl Fn(u32) -> Rgb) {
    let f = fur(pet);
    let rows: &[&[u8]] = if asleep { &LOAF } else if f.lop { &HOP_LOP } else { &HOP };
    let y = y - rows.len() as i32 * 2;
    for (row, y) in rows.iter().zip((y..).step_by(2)) {
        for (i, k) in row.iter().enumerate() {
            let i = (if left { row.len() - 1 - i } else { i }) as i32;
            let v = match k {
                b'h' => c(f.head),
                b'o' => c(f.body),
                b'w' => c(0xFFFFFF),
                b'p' | b'd' => c(f.ear),
                b'b' => c(0xF4A0A8),
                b'e' if asleep || shut => c(mixed(f.head)),
                b'e' => hex(0x1C1620),
                _ => continue,
            };
            to.rect(x + i * 2, y, 2, 2, v);
        }
    }
}
/// A closed eye
fn mixed(head: u32) -> u32 {
    if head == 0x565060 { 0xC8C0D0 } else { 0x5A4850 }
}

/// `left`: it stands on the right and strikes to the left
fn mallet(to: &mut Band, x: i32, y: i32, left: bool, down: f32, c: &impl Fn(u32) -> Rgb) {
    let turn = |i: i32| if left { -i } else { i };
    let up = floor((1.0 - down) * 7.0) * 2;
    for i in 0..5 {
        to.rect(x + turn(i * 3) - 1, y - i * up / 8, 4, 2, c(0xC89458));
    }
    let (x, y) = (x + turn(15), y - up);
    to.rect(x - 4, y - 5, 8, 12, c(0xA8703C));
    to.rect(x - 4, y + 5, 8, 2, c(0xE0B880));
}

pub(super) fn hill(to: &mut Band, n: &Now, season: Season, feast: Option<Feast>) {
    let &Now { t, hour, night, lit, .. } = n;
    let dusk = !night && !(7.5..16.5).contains(&hour);
    let (a, b) = sky(hour);
    bands(to, (a, b), 0, 0, 128, 76);
    if night {
        for i in 0..14 {
            let glows = (t + i as f32 * 1.7) % 5.0 > 0.5;
            to.rect(any(i, 64) * 2, any(i + 30, 30) * 2, 2, 2, hex(if i % 3 > 0 || !glows { 0x5A6494 } else { 0xE8ECFF }));
        }
    }
    let c = |v| mix(hex(v), hex(0x141A3C), if night { 0.48 } else if dusk { 0.14 } else { 0.0 });
    let new_year = feast == Some(Feast::NewYear);
    let (r, sun) = match (night, season) {
        (true, Season::Autumn) => (17, 0xFFE9A0),
        (true, _) => (10, 0xF4E8C0),
        _ if new_year => (13, 0xF0483C),
        _ => (11, if dusk { 0xFFC880 } else { 0xFFF6DC }),
    };
    if night {
        disc(100, 28, r + 5, |x, y, w| to.tint(x, y, w, 2, hex(sun), 0.14));
    }
    disc(100, 28, r, |x, y, w| to.rect(x, y, w, 2, hex(sun)));
    for i in 0..2 {
        let x = (i * 86 + floor(t * (1.2 + i as f32 * 0.5))) % 170 - 40;
        for (dx, dy, w) in [(6, 0, 16), (0, 4, 30), (4, 8, 20)] {
            to.tint(x + dx, 42 + i * 9 + dy, w, 4, [255; 3], if night { 0.10 } else { 0.55 });
        }
    }

    let (hill, grass, light, dark) = match season {
        Season::Spring => (0x8CC47C, 0x74B85C, 0x9CD878, 0x58984C),
        Season::Summer => (0x4CA468, 0x4CA84C, 0x7CCC5C, 0x36803C),
        Season::Autumn => (0xC08048, 0xC49C4C, 0xE4C070, 0x9C7438),
        Season::Winter => (0xA8BCD4, 0xCCDAEA, 0xF4F8FC, 0xB0C2DA),
    };
    for i in 0..64 {
        let x = i as f32;
        let h = floor(sin(x * 0.07 + 2.4) * 5.0) * 2;
        to.rect(i * 2, 66 - h, 2, 40, mix(b, c(hill), 0.75));
        let h = floor(sin(x * 0.05 + 0.6) * 3.4) * 2;
        to.rect(i * 2, 82 - h, 2, 60, c(grass));
        to.rect(i * 2, 82 - h, 2, 2, c(light));
    }
    for i in 0..26 {
        to.rect(any(i, 64) * 2, 90 + any(i + 60, 19) * 2, 4, 2, c(if i % 3 == 0 { light } else { dark }));
    }

    // The way into their home. The plug lights it
    let glow = mix(c(0x4A3428), hex(0xFFD070), lit);
    disc(26, 78, 20, |x, y, w| if y < 82 { to.rect(x, y, w, 2, c(dark)) });
    disc(26, 76, 18, |x, y, w| if y < 82 { to.rect(x, y, w, 2, c(light)) });
    disc(26, 72, 11, |x, y, w| to.rect(x, y, w, 2, c(0x8C5C38)));
    to.rect(16, 72, 20, 12, c(0x8C5C38));
    disc(26, 72, 8, |x, y, w| to.rect(x, y, w, 2, glow));
    to.rect(18, 72, 16, 12, glow);
    to.rect(25, 64, 2, 20, c(0x8C5C38));
    to.rect(18, 73, 16, 2, c(0x8C5C38));
    // Ears over the door
    for x in [18, 30] {
        to.rect(x, 46, 4, 14, c(0xF8F4F0));
        to.rect(x + 1, 48, 2, 12, c(0xF4A8B4));
    }
    for (r, a) in [(46, 0.07), (32, 0.10), (20, 0.12)] {
        disc(26, 80, r, |x, y, w| to.tint(x, y, w, 2, hex(0xFFC860), a * lit * if night { 1.6 } else { 0.8 }));
    }

    match season {
        Season::Spring => {
            obstacle(to, 84, 116, true, season, false, c);
            for i in 0..9 {
                let (x, y) = (44 + any(i, 40) * 2, 88 + any(i + 9, 18) * 2);
                to.rect(x - 2, y, 6, 2, c([0xFFFFFF, 0xF890B0, 0xFFE060][i as usize % 3]));
                to.rect(x, y - 2, 2, 6, c([0xFFFFFF, 0xF890B0, 0xFFE060][i as usize % 3]));
                to.rect(x, y, 2, 2, c(0xF8B030));
            }
        }
        Season::Summer => {
            for (x, high) in [(106, 22), (118, 30)] {
                let sway = floor(sin(t * 1.3 + x as f32) * 1.4);
                to.rect(x, 86 - high, 2, high, c(0x3C8440));
                to.rect(x - 4, 80, 4, 2, c(0x3C8440));
                disc(x + 1 + sway, 84 - high, 7, |x, y, w| to.rect(x, y, w, 2, c(0xFFC828)));
                disc(x + 1 + sway, 84 - high, 3, |x, y, w| to.rect(x, y, w, 2, c(0x7C4C28)));
            }
        }
        Season::Autumn => {
            // Pampas grass
            for (i, x) in [104, 111, 118, 124].into_iter().enumerate() {
                for j in 0..14 {
                    let x = x + floor(sin(t * 1.1 + i as f32 * 0.6) * j as f32 * 0.14 + j as f32 * 0.2);
                    to.rect(x, 86 - j * 2, if j > 8 { 4 } else { 1 }, 2, c(if j > 8 { 0xF4E4BC } else { 0xA88C4C }));
                }
            }
        }
        Season::Winter if feast == Some(Feast::Christmas) => {
            obstacle(to, 86, 112, true, season, false, c);
            for (i, (x, y)) in [(108, 78), (115, 74), (111, 68), (113, 62)].into_iter().enumerate() {
                let glows = !(floor(t * 1.5) as usize + i).is_multiple_of(3);
                to.rect(x, y, 2, 2, mix(hex([0xFFD24A, 0xFF5A5A, 0x6CC8FF][i % 3]), [0; 3], if glows { 0.0 } else { 0.5 }));
            }
        }
        Season::Winter => obstacle(to, 86, 112, false, season, new_year, c),
    }

    // Asleep they lie at home, else each goes its way: up and down over eight hops, with a rest after each
    let asleep = lit < 0.5;
    let shut = blinks(t);
    let pounding = season == Season::Autumn || new_year;
    for (i, (pet, home, y, every)) in [(Pet::White, 50, 94, 1.3), (Pet::Brown, 92, 102, 1.0), (Pet::Panda, 14, 110, 1.15), (Pet::Lop, 64, 122, 1.45)].into_iter().enumerate() {
        if pounding && i < 2 && !asleep {
            continue;
        }
        let hops = t / every + i as f32 * 5.3;
        let k = floor(hops);
        let part = ((hops - k as f32) / 0.42).min(1.0);
        let path = |k: i32| (k % 16 - 8).abs() * 11 + 6;
        let (from, next) = (path(k), path(k + 1));
        let away = from + floor((next - from) as f32 * part);
        let x = (home + floor((away - home) as f32 * lit)) / 2 * 2;
        let up = floor(sin(part * PI) * 5.0 * lit) * 2;
        to.tint(x + 4, y - 2, 20, 3, [0; 3], 0.14);
        small(to, pet, x, y - up, !asleep && next < from || asleep && i % 2 == 1, asleep, shut, &c);
        let left = next < from;
        if feast == Some(Feast::Christmas) && !asleep {
            let (top, ears) = (y - up - if pet == Pet::Lop { 18 } else { 16 }, if left { 4 } else { 14 });
            for (j, w) in [4, 6, 8].into_iter().enumerate() {
                to.rect(x + ears + 4 - w / 2, top - 4 + j as i32 * 2, w, 2, hex(0xD03A44));
            }
            to.rect(x + ears - 1, top + 2, 10, 2, hex(0xF6F2EA));
        } else if season == Season::Winter && !asleep {
            to.rect(x + if left { 6 } else { 12 }, y - up - 8, 10, 3, hex([0xD84450, 0x4C8CD0, 0x5CB070, 0xF0B040][i]));
        }
        if asleep {
            let z = (t + i as f32 * 0.9) % 3.6 / 3.6;
            let (zx, zy) = (x + 26, y - 18 - floor(z * 6.0) * 2);
            for (dx, dy, w) in [(0, 0, 5), (2, 2, 1), (1, 3, 1), (0, 4, 5)] {
                to.tint(zx + dx, zy + dy, w, 1, hex(0xF0F4FF), sin(z * PI) * 0.9);
            }
        }
    }
    if pounding && !asleep {
        // Rice cakes, as the rabbits on the moon make them
        let beat_of = |shift: f32| {
            let u = (t * 0.9 + shift) % 1.0;
            if u < 0.18 { u / 0.18 } else { (1.0 - (u - 0.18) / 0.35).max(0.0) }
        };
        let (one, two) = (beat_of(0.0), beat_of(0.5));
        small(to, Pet::White, 42, 96, false, false, shut, &c);
        small(to, Pet::Brown, 92, 96, true, false, shut, &c);
        let squash = one.max(two) > 0.7;
        disc(81, 82, 7, |x, y, w| if y < 82 { to.rect(x, y + if squash { 2 } else { 0 }, w, 2, c(0xFFFDF6)) });
        for (x, y, w, h, v) in [(70, 82, 22, 4, 0xC08C50), (72, 86, 18, 8, 0x8C5C34), (76, 94, 10, 3, 0x8C5C34), (70, 97, 22, 3, 0x744828)] {
            to.rect(x, y, w, h, c(v));
        }
        mallet(to, 64, 80, false, one, &c);
        mallet(to, 97, 80, true, two, &c);
    }

    let flying: &[u32] = match season {
        Season::Spring => &[0xFFD6E2, 0xF8B4C8],
        Season::Summer => &[],
        Season::Autumn => &[0xE8542E, 0xF0A03A],
        Season::Winter => &[0xFFFFFF],
    };
    for i in 0..if flying.is_empty() { 0 } else if season == Season::Winter { 18 } else { 8 } {
        let y = (any(i + 5, 128) + floor(t * 12.0)) % 128;
        let x = (any(i, 140) + floor(t * 5.0) + floor(sin(y as f32 * 0.09 + i as f32) * 5.0)) % 140 - 6;
        to.rect(x / 2 * 2, y / 2 * 2, 2, 2, c(flying[i as usize % flying.len()]));
    }
    if season == Season::Summer && night {
        for i in 0..8 {
            let (x, y) = (any(i, 116) + floor(sin(t * 0.7 + i as f32) * 8.0), 60 + any(i + 3, 50) + floor(sin(t * 0.9 + i as f32 * 2.0) * 6.0));
            let a = (0.5 + 0.5 * sin(t * 2.0 + i as f32 * 1.9)).max(0.0);
            to.tint(x - 2, y - 2, 6, 6, hex(0xC8FF60), a * 0.25);
            to.tint(x, y, 2, 2, hex(0xF0FFA0), a);
        }
    }
}
