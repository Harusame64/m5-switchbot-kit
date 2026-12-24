//! Tells a deliberate shake from being picked up, tilted, knocked or carried.
//! Also tells when the device is lifted.
//! A shake is several swings to and fro along one axis in quick succession.

/// A swing must be at least this strong, gravity taken away (1/1000 g)
const SWING_MG: i32 = 1_300;
/// Three times to and fro. Moving the device somewhere and back, even twice, is fewer
pub const SWINGS: u8 = 6;
/// Longer than this between two swings and it is not one movement
const GAP_MS: u32 = 300;
/// One long shake counts once. It is over after this long without a swing
const REST_MS: u32 = 400;

#[derive(Debug, Clone, Copy, Default)]
struct Axis {
    /// What stays (gravity), times 16
    level: i32,
    up: bool,
    swings: u8,
    at: u32,
}

#[derive(Debug, Default)]
pub struct Shake {
    axes: [Axis; 3],
    started: bool,
    /// Already counted; waiting for it to end. The time of the last swing
    ending: Option<u32>,
    /// The most swings in a row so far, and the strongest one (1/1000 g). Shows how close everyday handling gets
    pub most: (u8, u16),
}

impl Shake {
    pub const fn new() -> Self {
        Self { axes: [Axis { level: 0, up: false, swings: 0, at: 0 }; 3], started: false, ending: None, most: (0, 0) }
    }

    /// One reading (1/1000 g), about every 30 ms. True once per shake
    pub fn feed(&mut self, mg: [i16; 3], ms: u32) -> bool {
        let first = !core::mem::replace(&mut self.started, true);
        let mut swinging = false;
        let mut enough = false;
        for (axis, v) in self.axes.iter_mut().zip(mg.map(i32::from)) {
            if first {
                axis.level = v * 16;
            }
            let swing = v - axis.level / 16;
            axis.level += swing; // follows with a time constant of 16 readings
            if ms.wrapping_sub(axis.at) > GAP_MS {
                axis.swings = 0;
            }
            self.most.1 = self.most.1.max(swing.unsigned_abs().min(u32::from(u16::MAX)) as u16);
            if swing.abs() < SWING_MG {
                continue;
            }
            swinging = true;
            if axis.swings == 0 || axis.up != (swing > 0) {
                axis.up = swing > 0;
                axis.swings = axis.swings.saturating_add(1);
                axis.at = ms;
            }
            self.most.0 = self.most.0.max(axis.swings);
            enough |= axis.swings >= SWINGS;
        }
        if let Some(at) = &mut self.ending {
            if swinging {
                *at = ms;
            } else if ms.wrapping_sub(*at) > REST_MS {
                self.ending = None;
            }
            return false;
        }
        if enough {
            self.ending = Some(ms);
        }
        enough
    }
}

/// Off the level it lay at by this much is movement (1/1000 g). Lying on a desk it reads within a few
const MOVE_MG: i32 = 70;
/// Lay still for this long before it can be lifted
const STILL_MS: u32 = 1_500;
/// How many of the last eight readings (about 240 ms) must be movement. A knock on the desk is over sooner
const MOVING: u32 = 6;

/// Tells that the device was lifted (or turned) after lying still
#[derive(Debug, Default)]
pub struct Lift {
    /// Where it lies
    level: [i32; 3],
    /// Since when it lies there
    since: Option<u32>,
    lying: bool,
    /// The last eight readings, 1 = moving
    recent: u8,
}

impl Lift {
    pub const fn new() -> Self {
        Self { level: [0; 3], since: None, lying: false, recent: 0 }
    }

    /// One reading (1/1000 g), about every 30 ms. True once each time it is lifted
    pub fn feed(&mut self, mg: [i16; 3], ms: u32) -> bool {
        let mg = mg.map(i32::from);
        let moving = mg.iter().zip(self.level).any(|(v, l)| (v - l).abs() > MOVE_MG);
        self.recent = self.recent << 1 | u8::from(moving);
        if self.lying {
            if self.recent.count_ones() < MOVING {
                return false;
            }
            self.lying = false;
            self.since = None;
            return true;
        }
        match self.since {
            Some(at) if !moving => self.lying = ms.wrapping_sub(at) >= STILL_MS,
            _ => (self.level, self.since) = (mg, Some(ms)), // look for a new level to lie at
        }
        if self.lying {
            self.recent = 0;
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f32::consts::TAU;

    /// Lies flat for a second, does `f(seconds)` for `secs`, then lies flat again. Returns how many shakes were seen
    fn count(s: &mut Shake, from: u32, secs: f32, f: impl Fn(f32) -> [f32; 3]) -> usize {
        let end = 1000 + (secs * 1000.0) as u32;
        (0..end + 1000)
            .step_by(30)
            .filter(|&t| {
                let g = if (1000..end).contains(&t) { f((t - 1000) as f32 / 1000.0) } else { [0.0, 0.0, 1.0] };
                s.feed(g.map(|v| (v * 1000.0) as i16), from.wrapping_add(t))
            })
            .count()
    }

    #[test]
    fn a_shake_counts_once_at_any_usual_speed_and_direction() {
        for hz in [2.5f32, 3.0, 4.0, 5.0, 6.0] {
            for axis in 0..3 {
                for from in [0, u32::MAX - 1500] {
                    let n = count(&mut Shake::new(), from, 1.5, |t| {
                        let mut g = [0.0, 0.0, 1.0];
                        g[axis] += 1.8 * (t * hz * TAU).sin();
                        g
                    });
                    assert_eq!(n, 1, "{hz} Hz, axis {axis}");
                }
            }
        }
    }

    #[test]
    fn two_shakes_with_a_pause_count_twice() {
        let mut s = Shake::new();
        let shake = |t: f32| [1.8 * (t * 4.0 * TAU).sin(), 0.0, 1.0];
        assert_eq!(count(&mut s, 0, 1.0, shake) + count(&mut s, 3000, 1.0, shake), 2);
    }

    /// Lies flat for 2 s, does `f(seconds)` for `secs`, then lies as `f` left it. Returns how often it was lifted
    fn lifts(l: &mut Lift, from: u32, secs: f32, f: impl Fn(f32) -> [f32; 3]) -> usize {
        let end = 2000 + (secs * 1000.0) as u32;
        (0..end + 2000)
            .step_by(30)
            .filter(|&t| {
                let g = if t < 2000 { [0.0, 0.0, 1.0] } else { f((t.min(end) - 2000) as f32 / 1000.0) };
                l.feed(g.map(|v| (v * 1000.0) as i16), from.wrapping_add(t))
            })
            .count()
    }

    #[test]
    fn lifting_is_seen_once() {
        let up = |t: f32| [0.0, 0.0, 1.0 + 0.25 * (t * 1.2 * TAU).sin()];
        let turn = |t: f32| [(t * 0.6).sin(), 0.0, (t * 0.6).cos()]; // slowly turned towards the face and kept there
        for from in [0, u32::MAX - 2500] {
            assert_eq!(lifts(&mut Lift::new(), from, 0.83, up), 1);
            assert_eq!(lifts(&mut Lift::new(), from, 1.2, turn), 1);
        }
        let mut l = Lift::new();
        assert_eq!(lifts(&mut l, 0, 0.83, up) + lifts(&mut l, 9000, 0.83, up), 2); // put down and lifted again
        // Kept moving in the hand: only the first counts
        assert_eq!(lifts(&mut Lift::new(), 0, 6.0, |t| [0.3 * (t * TAU).sin(), 0.2 * (t * 1.7 * TAU).cos(), 1.0]), 1);
    }

    #[test]
    fn knocks_and_typing_do_not_lift() {
        let knock = |t: f32| [0.0, 0.0, if t < 0.15 { 1.0 + 0.8 * (1.0 - t / 0.15) * (t * 30.0 * TAU).cos() } else { 1.0 }];
        assert_eq!(lifts(&mut Lift::new(), 0, 1.0, knock), 0);
        assert_eq!(lifts(&mut Lift::new(), 0, 5.0, |t| [0.0, 0.0, 1.0 + 0.05 * (t * 11.0 * TAU).sin()]), 0);
        // Lying at another angle, or drifting slowly with the temperature... within the limit
        assert_eq!(lifts(&mut Lift::new(), 0, 5.0, |t| [0.01 * t, 0.0, 1.0]), 0);
    }

    #[test]
    fn everyday_handling_is_not_a_shake() {
        let mut s = Shake::new();
        assert_eq!(count(&mut s, 0, 3.0, |_| [0.0, 0.0, 1.0]), 0); // lying there
        assert_eq!(count(&mut s, 9000, 0.09, |t| [0.0, 0.0, if t < 0.04 { 5.0 } else { -3.0 }]), 0); // a knock
        assert_eq!(count(&mut s, 18000, 2.0, |t| [(t * 1.5).sin(), 0.0, (t * 1.5).cos()]), 0); // turned over
        assert_eq!(count(&mut s, 27000, 5.0, |t| [0.0, 0.0, 1.0 + 0.5 * (t * 2.0 * TAU).sin()]), 0); // walking
        let run = |t: f32| [0.6 * (t * 1.4 * TAU).sin(), 0.0, 1.0 + 1.6 * (t * 2.8 * TAU).sin().max(-0.6)];
        assert_eq!(count(&mut s, 36000, 5.0, run), 0); // running with it
        // Pushed aside and back, twice, briskly: speeds up, slows down, and the same in return
        let there_and_back = |t: f32| match (t % 0.9 / 0.15) as u8 {
            0 | 3 => [2.0, 0.0, 1.0],
            1 | 2 => [-2.0, 0.0, 1.0],
            _ => [0.0, 0.0, 1.0],
        };
        assert_eq!(count(&mut s, 45000, 1.8, there_and_back), 0);
        // Knocked on, four times a second, ringing both ways
        let knocks = |t: f32| [0.0, 0.0, match t % 0.25 { x if x < 0.03 => 4.0, x if x < 0.06 => -2.0, _ => 1.0 }];
        assert_eq!(count(&mut s, 54000, 0.7, knocks), 0);
        assert_eq!(count(&mut s, 63000, 3.0, |t| [0.2 * (t * 9.0 * TAU).sin(), 0.0, 1.0]), 0); // a fan nearby
    }
}
