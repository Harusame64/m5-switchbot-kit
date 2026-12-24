//! The last line against switching back and forth, for whatever an app decides by itself. An app should have rules of its
//! own that suit the appliance; the base does not know what is plugged in. What a person asks for, and every OFF, is
//! never held back.
//!
//! Kept in memory only: after a restart it counts from zero.

/// An app's own ON (or press) comes at least this long after the last ON ended (or the last press)
pub const GAP_S: u32 = 10;
/// At most this many ONs (or presses) by the app in any hour, for each plug or Bot
pub const MAX_PER_HOUR: u8 = 30;

const BUCKET_S: u32 = 600;
/// One more than an hour has, as the oldest is only partly over
const BUCKETS: usize = 7;

/// Counts what happened in the last hour. In steps of ten minutes, so something may count for up to 70 minutes
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Hour {
    /// Number of the newest bucket, `n[0]`
    at: u32,
    n: [u8; BUCKETS],
}

impl Hour {
    pub const NONE: Self = Self { at: 0, n: [0; BUCKETS] };

    pub fn count(&self, now: u32) -> u8 {
        let passed = (now / BUCKET_S).saturating_sub(self.at) as usize;
        self.n.iter().take(BUCKETS.saturating_sub(passed)).fold(0, |a, n| a.saturating_add(*n))
    }

    pub fn add(&mut self, now: u32) {
        let at = now / BUCKET_S;
        let passed = (at.saturating_sub(self.at) as usize).min(BUCKETS);
        self.n.rotate_right(passed % BUCKETS);
        self.n[..passed].fill(0);
        self.at = self.at.max(at);
        self.n[0] = self.n[0].saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Against a list of all times
    #[test]
    fn never_more_than_allowed_in_any_hour() {
        for every in [1, 7, 119, 121, 599, 601, 3599, 5000] {
            let (mut h, mut all) = (Hour::NONE, vec![]);
            for now in (0..40_000).step_by(every) {
                let exact = all.iter().filter(|&&t| now - t < 3600).count();
                let longer = all.iter().filter(|&&t| now - t < 4200).count();
                let n = usize::from(h.count(now));
                assert!(exact <= n && n <= longer, "{every} {now}: {exact} {n} {longer}");
                if n < usize::from(MAX_PER_HOUR) {
                    h.add(now);
                    all.push(now);
                }
            }
            assert!(all.last().is_some_and(|&t| t > 34_000), "goes on after a while");
        }
    }
}
