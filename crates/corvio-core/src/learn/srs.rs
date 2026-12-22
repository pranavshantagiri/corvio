//! Spaced repetition: SM-2 (Wozniak, SuperMemo 2, 1987).
//!
//! Used for both lyric lines (quality derived from your sung score) and
//! vocabulary flashcards (quality from the Again/Hard/Good/Easy buttons).

use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SrsState {
    pub ease: f64,
    pub interval_days: f64,
    pub reps: u32,
    /// Unix seconds.
    pub due_at: i64,
}

impl Default for SrsState {
    fn default() -> Self {
        Self {
            ease: 2.5,
            interval_days: 0.0,
            reps: 0,
            due_at: 0,
        }
    }
}

pub fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Apply one review with quality `q` (0 = blackout … 5 = perfect).
pub fn review(s: SrsState, q: u8, now: i64) -> SrsState {
    let q = q.min(5);
    let mut n = s;
    if q < 3 {
        // Lapse: relearn soon. 10 minutes rather than SM-2's full day, so a
        // failed line comes back in the same practice sitting.
        n.reps = 0;
        n.interval_days = 10.0 / (24.0 * 60.0);
    } else {
        n.reps += 1;
        n.interval_days = match n.reps {
            1 => 1.0,
            2 => 6.0,
            _ => (s.interval_days.max(1.0) * s.ease).round(),
        };
    }
    let qf = q as f64;
    n.ease = (s.ease + (0.1 - (5.0 - qf) * (0.08 + (5.0 - qf) * 0.02))).max(1.3);
    n.due_at = now + (n.interval_days * 86400.0) as i64;
    n
}

/// Map a 0–100 singing score to SM-2 quality.
pub fn quality_from_score(score: f32) -> u8 {
    match score {
        s if s >= 90.0 => 5,
        s if s >= 78.0 => 4,
        s if s >= 65.0 => 3,
        s if s >= 45.0 => 2,
        s if s >= 25.0 => 1,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intervals_grow_on_success() {
        let mut s = SrsState::default();
        let mut ivs = Vec::new();
        for _ in 0..4 {
            s = review(s, 4, 0);
            ivs.push(s.interval_days);
        }
        assert_eq!(&ivs[..2], &[1.0, 6.0]);
        assert!(ivs[2] > 6.0 && ivs[3] > ivs[2]);
    }

    #[test]
    fn lapse_resets_and_ease_floor() {
        let mut s = SrsState {
            reps: 5,
            interval_days: 30.0,
            ..Default::default()
        };
        for _ in 0..20 {
            s = review(s, 0, 1000);
        }
        assert_eq!(s.reps, 0);
        assert!(s.interval_days < 0.01);
        assert!((s.ease - 1.3).abs() < 1e-9);
        assert_eq!(s.due_at, 1000 + 600);
    }
}
