//! Decides on precautionary restarts. The same three rules as the Arduino version, to keep running for days:
//!
//! - Low free memory for one minute (before leaks or fragmentation make every allocation fail)
//! - Daily, 3:00-3:04 (only when the clock is set). Waits while a plug is being operated
//! - After 26 hours (no clock, or busy at 3:00 every time). Waits while busy,
//!   but no longer after 30 hours
//!
//! Hardware-independent. The caller supplies the free memory and the time.

/// Below this is "low" (bytes). Idle free memory in the Rust version is about 109 KB (KIT) and 95 KB (heater),
/// and it dropped to 47 KB during TLS (this is well below that, so that sampling then does not restart us)
pub const HEAP_FLOOR: u32 = 36_000;
/// Lower limit of the largest block we can allocate. The 16 KB TLS receive buffer and a little more
pub const BLOCK_FLOOR: u32 = 24_000;
/// Restart after this many in a row (sampled every 10 seconds, so 1 minute)
pub const LOW_STREAK: u8 = 6;
/// Sampling interval (seconds)
pub const CHECK_EVERY_S: u32 = 10;
/// If memory is low from the start, the limit is wrong. Do not judge for 30 minutes, to avoid a restart loop
pub const MIN_UPTIME_LOW_S: u32 = 30 * 60;
/// Time of the daily restart (minutes since 0:00) and its window (minutes)
pub const DAILY_MINUTE: u16 = 3 * 60;
pub const DAILY_WINDOW_MIN: u16 = 5;
/// So that we do not restart again in the same window right after a restart
pub const MIN_UPTIME_DAILY_S: u32 = 2 * 3600;
/// Beyond this, restart when no plug is being operated
pub const MAX_UPTIME_S: u32 = 26 * 3600;
/// Beyond this, restart even when busy (every ON ends eventually, so this normally never happens)
pub const HARD_UPTIME_S: u32 = 30 * 3600;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Restart {
    LowHeap,
    Daily,
    MaxUptime,
}

impl Restart {
    pub fn name(self) -> &'static str {
        match self {
            Restart::LowHeap => "low memory",
            Restart::Daily => "daily 3:00",
            Restart::MaxUptime => "over 26 hours",
        }
    }
}

pub fn heap_low(free: u32, largest: u32) -> bool {
    free < HEAP_FLOOR || largest < BLOCK_FLOOR
}

/// Call `check` every 10 seconds
#[derive(Debug, Default)]
pub struct Watch {
    low_streak: u8,
}

impl Watch {
    pub const fn new() -> Self {
        Self { low_streak: 0 }
    }

    /// `minute`: local minutes since 0:00 (None if the clock is not set).
    /// `idle`: no plug is being operated (the daily restart waits while busy)
    pub fn check(&mut self, uptime_s: u32, free: u32, largest: u32, minute: Option<u16>, idle: bool) -> Option<Restart> {
        self.low_streak = if heap_low(free, largest) { self.low_streak.saturating_add(1) } else { 0 };
        if self.low_streak >= LOW_STREAK && uptime_s >= MIN_UPTIME_LOW_S {
            return Some(Restart::LowHeap);
        }
        if let Some(m) = minute {
            let in_window = (DAILY_MINUTE..DAILY_MINUTE + DAILY_WINDOW_MIN).contains(&m);
            if in_window && uptime_s >= MIN_UPTIME_DAILY_S && idle {
                return Some(Restart::Daily);
            }
        }
        let over = (uptime_s >= MAX_UPTIME_S && idle) || uptime_s >= HARD_UPTIME_S;
        over.then_some(Restart::MaxUptime)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OK: (u32, u32) = (95_000, 55_000);
    const HOUR: u32 = 3600;

    fn check(w: &mut Watch, up: u32, heap: (u32, u32), minute: Option<u16>, idle: bool) -> Option<Restart> {
        w.check(up, heap.0, heap.1, minute, idle)
    }

    #[test]
    fn healthy_does_nothing() {
        let mut w = Watch::new();
        for i in 0..100 {
            assert_eq!(check(&mut w, 3 * HOUR + i * 10, OK, Some(12 * 60), true), None);
        }
    }

    #[test]
    fn low_heap_must_last_a_minute() {
        let mut w = Watch::new();
        let up = HOUR;
        for _ in 0..5 {
            assert_eq!(check(&mut w, up, (30_000, 30_000), None, false), None);
        }
        assert_eq!(check(&mut w, up, OK, None, false), None); // only temporary; start counting again
        assert_eq!(check(&mut w, up, (47_000, 30_000), None, false), None, "the level seen during TLS is not low");
        for _ in 0..5 {
            assert_eq!(check(&mut w, up, (90_000, 20_000), None, false), None); // small largest block
        }
        assert_eq!(check(&mut w, up, (90_000, 20_000), None, false), Some(Restart::LowHeap));
    }

    #[test]
    fn low_heap_right_after_boot_waits() {
        let mut w = Watch::new();
        for _ in 0..10 {
            assert_eq!(check(&mut w, 60, (30_000, 30_000), None, true), None);
        }
        assert_eq!(check(&mut w, MIN_UPTIME_LOW_S, (30_000, 30_000), None, true), Some(Restart::LowHeap));
    }

    #[test]
    fn daily_in_window_when_idle() {
        let mut w = Watch::new();
        assert_eq!(check(&mut w, 5 * HOUR, OK, Some(179), true), None);
        assert_eq!(check(&mut w, 5 * HOUR, OK, Some(180), false), None, "waits while busy");
        assert_eq!(check(&mut w, 5 * HOUR, OK, Some(182), true), Some(Restart::Daily));
        assert_eq!(check(&mut w, 5 * HOUR, OK, Some(185), true), None, "past the window");
        assert_eq!(check(&mut w, HOUR, OK, Some(181), true), None, "only just restarted");
    }

    #[test]
    fn max_uptime_without_clock() {
        let mut w = Watch::new();
        assert_eq!(check(&mut w, MAX_UPTIME_S - 1, OK, None, true), None);
        assert_eq!(check(&mut w, MAX_UPTIME_S, OK, None, true), Some(Restart::MaxUptime));
        assert_eq!(check(&mut w, MAX_UPTIME_S, OK, Some(5 * 60), false), None, "does not cut the morning ON");
        assert_eq!(check(&mut w, HARD_UPTIME_S, OK, None, false), Some(Restart::MaxUptime));
    }
}
