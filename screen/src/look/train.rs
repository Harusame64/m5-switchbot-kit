//! At the window of a train, with the cat. The plug makes the train go: without it, it waits at a station
use super::*;

/// Where the land outside begins. The window ends a little below
const LAND: i32 = 92;

pub(super) fn draw(to: &mut Band, n: &Now, far: i32, season: Season, feast: Option<Feast>) {
    let &Now { t, hour, night, lit, .. } = n;
    let dusk = !night && !(7.5..16.5).contains(&hour);
    let (a, b) = sky(hour);
    bands(to, (a, b), 0, 0, 128, LAND);
    if night {
        for i in 0..12 {
            to.rect(any(i, 64) * 2, any(i + 30, 26) * 2, 2, 2, hex(if i % 3 > 0 { 0x5A6494 } else { 0xC8D0F0 }));
        }
    }
    let new_year = feast == Some(Feast::NewYear);
    let (y, r, sun) = if night { (50, 9, 0xF0E8CC) } else if dusk { (66, 18, 0xFFD9A0) } else { (50, 11, 0xFFF6DC) };
    disc(98, y, r, |x, y, w| to.rect(x, y, w, 2, hex(if new_year && !night { 0xF0483C } else { sun })));
    let c = |v| mix(hex(v), hex(0x10142C), if night { 0.55 } else if dusk { 0.15 } else { 0.0 });
    if matches!(season, Season::Winter) {
        // A great mountain, so far away that it stays where it is
        let (rock, snow) = (mix(b, c(0x5C78A4), 0.8), mix(b, c(0xF8FAFF), 0.9));
        for i in 0..24 {
            to.rect(38 - i * 2, LAND - 48 + i * 2, 12 + i * 4, 2, if i < 6 { snow } else { rock });
        }
        // The lower edge of the snow
        for i in 0..17 {
            to.rect(27 + i * 2, LAND - 36, 2, 2 + [3, 1, 0, 2, 4, 1, 0, 3][i as usize % 8] * 2, if (i - 8).abs() < 8 { snow } else { rock });
        }
    }

    let (hill, ground, grain) = match season {
        Season::Spring => (0x5C9A68, 0x6AAE5C, 0xF4D860),
        Season::Summer => (0x2E8A8E, 0x4CA858, 0x8CD070),
        Season::Autumn => (0xB0603A, 0xD8AC4C, 0xF0CC70),
        Season::Winter => (0x8CA4C0, 0xE4EEF8, 0xB8C8DC),
    };
    for (j, (speed, high, p, s)) in [(0.06, 26, 0.09, 6.0), (0.16, 15, 0.15, 4.0)].into_iter().enumerate() {
        let color = mix(b, c(hill), 0.4 + j as f32 * 0.35);
        for i in 0..64 {
            let q = floor(i as f32 + far as f32 * speed / 2.0) as f32;
            let h = high + floor(sin(q * p + j as f32 * 2.0) * s + sin(q * p * 2.6) * s * 0.4);
            to.rect(i * 2, LAND - h, 2, h, color);
        }
    }
    if season == Season::Summer {
        to.rect(0, LAND - 14, 128, 14, c(0x2F8EC4));
        to.rect(0, LAND - 14, 128, 2, c(0x8CD8EE));
        for i in 0..8 {
            let x = (any(i, 160) - far / 5).rem_euclid(160) - 16;
            to.rect(x, LAND - 10 + i as i32 % 3 * 3, 10, 1, c(0x8CD8EE));
        }
    }
    // Houses. At night somebody is at home
    for i in 0..4 {
        let x = (i * 47 + any(i as u32, 16) - far / 3).rem_euclid(188) - 30;
        let wall = [0xF0E4D0, 0xD8C0A8, 0xC8D4DC, 0xF0D8B8][i as usize];
        let roof = if season == Season::Winter { 0xFFFFFF } else { [0xB04C3C, 0x4C6484, 0x8C5A3C, 0x4C7C74][i as usize] };
        to.rect(x, LAND - 12, 20, 12, c(wall));
        for (k, w) in [(0, 14), (1, 20), (2, 26)] {
            to.rect(x + 10 - w / 2, LAND - 18 + k * 2, w, 2, c(roof));
        }
        for w in [4, 12] {
            to.rect(x + w, LAND - 8, 4, 4, if night { hex(0xFFD880) } else { c(0x5C7890) });
        }
    }
    to.rect(0, LAND, 128, 16, c(ground));
    for i in 0..9 {
        to.rect((i * 18 - far).rem_euclid(162) - 14, LAND + 2 + i % 3 * 3, 8, 2, c(grain));
    }
    for i in 0..3 {
        let x = (i * 84 - far).rem_euclid(252) - 30;
        obstacle(to, LAND + 4, x, i != 1 || season == Season::Summer, season, new_year, c);
    }
    let flying: &[u32] = match season {
        Season::Spring => &[0xFFD6E2, 0xF8B4C8],
        Season::Summer => &[],
        Season::Autumn => &[0xE8542E, 0xF0A03A],
        Season::Winter => &[0xFFFFFF],
    };
    if !flying.is_empty() {
        for i in 0..16 {
            let y = (any(i + 5, 96) + floor(t * 14.0)) % 96;
            let x = (any(i, 140) - far * 3 / 2 + floor(sin(y as f32 * 0.09 + i as f32) * 4.0)).rem_euclid(140) - 6;
            to.rect(x / 2 * 2, y / 2 * 2, 2, 2, c(flying[i as usize % flying.len()]));
        }
    }

    // A station comes along when it stops
    if lit < 1.0 {
        let x = floor(lit * 68.0) * 2;
        to.rect(x, LAND - 6, 128, 24, c(0xA8A8A4));
        to.rect(x, LAND - 6, 128, 2, c(0xF4D040));
        for i in [22, 62] {
            to.rect(x + i, 50, 3, 36, c(0x6C7480));
        }
        to.rect(x + 14, 42, 60, 24, hex(if night { 0xD8DCE0 } else { 0xF8F8F4 }));
        to.rect(x + 14, 58, 60, 4, hex(0x2C9A5C));
        to.rect(x + 40, 57, 8, 6, hex(0xF08030));
        // KIT
        for (k, rows) in [[5, 6, 4, 6, 5], [7, 2, 2, 2, 7], [7, 2, 2, 2, 2]].into_iter().enumerate() {
            for (j, row) in rows.into_iter().enumerate() {
                for b in (0..3).filter(|b| row >> (2 - b) & 1 == 1) {
                    to.rect(x + 32 + k as i32 * 9 + b * 2, 45 + j as i32 * 2, 2, 2, hex(0x28303C));
                }
            }
        }
    }

    // Inside: brighter while it goes
    let inside = |dim: u32, bright: u32| mix(hex(dim), hex(bright), if night { lit } else { 0.55 + lit * 0.45 });
    let (wall, edge) = (inside(0x3A3440, 0xF0DEC0), inside(0x2A2630, 0xB88E60));
    for (x, y, w, h) in [(0, 0, 128, 6), (0, 6, 6, 98), (122, 6, 6, 98)] {
        to.rect(x, y, w, h, wall);
    }
    for (x, y, w, h) in [(6, 6, 116, 2), (6, 8, 2, 94), (120, 8, 2, 94), (8, 8, 4, 2), (8, 10, 2, 2), (116, 8, 4, 2), (118, 10, 2, 2)] {
        to.rect(x, y, w, h, edge);
    }
    // Light on the glass
    for i in 0..18 {
        to.tint(66 - i * 2, 40 + i * 2, 6, 2, [255; 3], 0.10);
        to.tint(76 - i * 2, 40 + i * 2, 2, 2, [255; 3], 0.10);
    }
    // Straps to hold on to
    for (i, x) in [88, 108].into_iter().enumerate() {
        let sway = floor(sin(t * 3.2 + i as f32 * 0.5) * 1.6 * lit) * 2;
        to.rect(x + 4, 0, 2, 12, inside(0x4A4450, 0xE8E0D0));
        to.rect(x + 4 + sway / 2, 12, 2, 6, inside(0x4A4450, 0xE8E0D0));
        for (i, j, w, h) in [(2, 18, 6, 2), (0, 20, 2, 6), (8, 20, 2, 6), (2, 26, 6, 2)] {
            to.rect(x + i + sway, j, w, h, inside(0x8A8490, 0xFFFFFF));
        }
    }
    to.rect(0, 102, 128, 2, inside(0x5A4A48, 0xE8C090));
    to.rect(0, 104, 128, 10, inside(0x4A3A3C, 0xC89464));
    to.rect(0, 114, 128, 14, inside(0x1C3A40, 0x2E7C74));
    for i in 0..16 {
        to.rect(i * 8 + 2, 118 + i % 2 * 4, 2, 2, inside(0x2C5054, 0x4CA494));
    }
    cat(to, n, season == Season::Winter, feast == Some(Feast::Christmas));
    if new_year { mochi(to) } else { food(to, season) }
}
