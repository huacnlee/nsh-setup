// Portions ported from Inno Setup, and altered. See THIRD_PARTY_NOTICES.md.
// Copyright (C) 1997-2026 Jordan Russell. All rights reserved.
// Portions Copyright (C) 2000-2026 Martijn Laan. All rights reserved.

//! Limits how often a script hears of progress.

use std::time::{Duration, Instant};

const INTERVAL: Duration = Duration::from_millis(50);

/// Decides which progress to report.
#[derive(Clone, Debug, Default)]
pub struct Throttle {
    started: Option<Instant>,
    last: i64,
}

impl Throttle {
    /// Lets the next progress through, as for another file.
    pub fn reset(&mut self) {
        self.started = None;
    }

    /// Whether to report this progress: the first one, the end, and others after some time.
    pub fn accepts(&mut self, progress: i64, maximum: i64) -> bool {
        let is_end = progress == maximum && self.last != maximum;
        let is_due = self
            .started
            .is_none_or(|started| started.elapsed() >= INTERVAL);
        if is_due || is_end {
            self.started = Some(Instant::now());
            self.last = progress;
        }
        is_due || is_end
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn throttles() {
        let mut throttle = Throttle::default();
        assert!(throttle.accepts(1, 9));
        assert!(!throttle.accepts(2, 9));
        assert!(throttle.accepts(9, 9));
        assert!(!throttle.accepts(9, 9));
        throttle.reset();
        assert!(throttle.accepts(9, 9));
        std::thread::sleep(INTERVAL);
        assert!(throttle.accepts(3, 9));
    }
}
