//! The idle LED picture, "4 dots". Same as the Arduino version.
//! - Top left: orange in home mode
//! - Top right: health (green / yellow: no meter / red: AWS unreachable for long). Lit once every 3 seconds
//! - Center: room temperature versus target (blue low / green within 0.5 °C / red high)
//! - Bottom row: duty (1-20% is 1 dot ... 81-100% is 5 dots). Orange if the plug is ON, dim white if OFF.
//!   Not shown while stopped on weekday daytime (Idle)
use crate::wire::{Mode, Status};

/// Red if AWS has not been reached for longer than this
pub const AWS_STALE_S: u32 = 30 * 60;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tone {
    #[default]
    Off,
    Orange,
    Green,
    Yellow,
    Red,
    Blue,
    DimWhite,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct View {
    pub mode: Tone,
    pub health: Tone,
    pub temp: Tone,
    pub duty: Tone,
    pub duty_dots: u8,
}

/// `room_c`: fresh room temperature (None if old). `since_aws_ok_s`: seconds since AWS last accepted (or since boot).
/// `status`: the last reply from AWS (None if none yet)
pub fn view(room_c: Option<f32>, since_aws_ok_s: u32, status: Option<&Status>) -> View {
    let mut v = View {
        health: if since_aws_ok_s > AWS_STALE_S {
            Tone::Red
        } else if room_c.is_none() {
            Tone::Yellow
        } else {
            Tone::Green
        },
        ..View::default()
    };
    let Some(s) = status else { return v }; // until the status is known, health only
    if s.home == Some(true) {
        v.mode = Tone::Orange;
    }
    if let (Some(room), Some(target)) = (room_c, s.target) {
        let diff = room - target;
        v.temp = if diff <= -0.5 {
            Tone::Blue
        } else if diff >= 0.5 {
            Tone::Red
        } else {
            Tone::Green
        };
    }
    if s.mode != Some(Mode::Idle) {
        if let Some(duty) = s.duty {
            // Any duty at all shows at least 1 dot
            let dots = libm_ceil(duty * 5.0 - 1e-4);
            v.duty_dots = dots.clamp(0, 5) as u8;
            v.duty = if s.plug == Some(true) { Tone::Orange } else { Tone::DimWhite };
        }
    }
    v
}

/// no f32::ceil in no_std
fn libm_ceil(x: f32) -> i32 {
    let t = x as i32;
    if (t as f32) < x {
        t + 1
    } else {
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn status(home: bool, target: f32, duty: f32, plug: bool, mode: Mode) -> Status {
        Status {
            home: Some(home),
            target: Some(target),
            duty: Some(duty),
            mode: Some(mode),
            plug: Some(plug),
            ..Status::default()
        }
    }

    #[test]
    fn health_only_without_status() {
        assert_eq!(view(Some(22.0), 10, None), View { health: Tone::Green, ..View::default() });
        assert_eq!(view(None, 10, None).health, Tone::Yellow);
        assert_eq!(view(Some(22.0), AWS_STALE_S + 1, None).health, Tone::Red);
    }

    #[test]
    fn dots() {
        let s = status(true, 24.0, 0.55, true, Mode::Pid);
        let v = view(Some(24.2), 10, Some(&s));
        assert_eq!((v.mode, v.temp, v.duty, v.duty_dots), (Tone::Orange, Tone::Green, Tone::Orange, 3));
        let v = view(Some(23.5), 10, Some(&status(false, 24.0, 0.0, false, Mode::Pid)));
        assert_eq!((v.mode, v.temp, v.duty, v.duty_dots), (Tone::Off, Tone::Blue, Tone::DimWhite, 0));
        assert_eq!(view(Some(24.5), 10, Some(&s)).temp, Tone::Red);
        assert_eq!(view(None, 10, Some(&s)).temp, Tone::Off);
        for (duty, n) in [(0.01, 1), (0.2, 1), (0.21, 2), (0.8, 4), (0.81, 5), (1.0, 5), (1.5, 5)] {
            assert_eq!(view(Some(24.0), 10, Some(&status(false, 24.0, duty, true, Mode::Pid))).duty_dots, n, "{duty}");
        }
        let idle = view(Some(24.0), 10, Some(&status(false, 24.0, 0.5, true, Mode::Idle)));
        assert_eq!((idle.duty, idle.duty_dots), (Tone::Off, 0));
    }
}
