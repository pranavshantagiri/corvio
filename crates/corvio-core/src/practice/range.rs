//! Warming up: how low and high a voice reaches, how steady it holds a note,
//! and which key of a song suits it.

use super::take::Note;

/// A note counts once it is held this long.
const HOLD: f64 = 0.8;
/// Further from the held note than this is another note.
const SAME: f32 = 0.7;

/// Below this, a held tone is the hum of the mains (50 or 60 Hz), not a voice.
const HUM: f32 = 35.5;

/// Listens for held notes. A squeak or a slide through a note is no reason to
/// say that someone can sing it.
#[derive(Debug, Clone, Default)]
pub struct RangeFinder {
    pub low: Option<i32>,
    pub high: Option<i32>,
    /// How far the held note wanders, in cents. Set while one is held.
    pub wander: Option<f32>,
    held: Vec<(f64, f32)>,
}

impl RangeFinder {
    /// The pitch heard at `t` seconds.
    pub fn feed(&mut self, t: f64, midi: Option<f32>) {
        let Some(p) = midi.filter(|p| *p > HUM) else {
            // Short dropouts happen within a note.
            if self.held.last().is_some_and(|l| t - l.0 > 0.15) {
                self.held.clear();
                self.wander = None;
            }
            return;
        };
        let near = self.held.is_empty() || (p - self.middle()).abs() < SAME;
        if !near || self.held.last().is_some_and(|l| t - l.0 > 0.15) {
            self.held.clear();
            self.wander = None;
        }
        self.held.push((t, p));
        let from = self.held.partition_point(|h| h.0 < t - 2.0);
        // Judge the last two seconds, but remember that it was held.
        if t - self.held[0].0 < HOLD {
            return;
        }
        self.held.drain(..from);
        let middle = self.middle();
        let off = self.held.iter().map(|h| (h.1 - middle).powi(2));
        self.wander = Some(100.0 * (off.sum::<f32>() / self.held.len() as f32).sqrt());
        let note = middle.round() as i32;
        self.low = Some(self.low.map_or(note, |l| l.min(note)));
        self.high = Some(self.high.map_or(note, |h| h.max(note)));
    }

    fn middle(&self) -> f32 {
        let mut all: Vec<f32> = self.held.iter().map(|h| h.1).collect();
        all.sort_by(f32::total_cmp);
        all[all.len() / 2]
    }
}

/// The share of the singing time that lies within `low..=high` when the song
/// is moved by `key` semitones, in the singer's best octave.
pub fn fit(notes: &[Note], key: i32, low: i32, high: i32) -> f32 {
    let all: f64 = notes.iter().map(|n| n.end - n.start).sum();
    let within = |octave: i32| -> f64 {
        let ok = |n: &&Note| (low..=high).contains(&(n.midi + key + octave));
        notes.iter().filter(ok).map(|n| n.end - n.start).sum()
    };
    let best = [-24, -12, 0, 12, 24].map(within);
    (best.into_iter().fold(0.0, f64::max) / all.max(1e-6)) as f32
}

/// The key that suits a voice best, as semitones from the song's own. Moves
/// no further than it helps.
pub fn best_key(notes: &[Note], low: i32, high: i32) -> i32 {
    let worth = |key: &i32| fit(notes, *key, low, high) - 0.01 * key.abs() as f32;
    let keys = (0..=6).flat_map(|k| [k, -k]);
    keys.fold((0, f32::MIN), |best, k| {
        let w = worth(&k);
        if w > best.1 {
            (k, w)
        } else {
            best
        }
    })
    .0
}

/// Up and down five notes of a scale, starting a semitone higher each time,
/// from the lowest note to the highest and back.
pub fn fives(low: i32, high: i32) -> Vec<Note> {
    const STEPS: [i32; 9] = [0, 2, 4, 5, 7, 5, 4, 2, 0];
    const BEAT: f64 = 0.45;
    let top = (high - 7).max(low);
    let starts = (low..=top).chain((low..top).rev());
    let mut out = Vec::new();
    let mut t = 1.5;
    for start in starts {
        for (k, step) in STEPS.into_iter().enumerate() {
            let long = if k == 8 { 2.0 } else { 1.0 };
            out.push(Note {
                start: t,
                end: t + BEAT * long - 0.03,
                midi: start + step,
            });
            t += BEAT * long;
        }
        t += BEAT;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sing(f: &mut RangeFinder, from: f64, secs: f64, pitch: impl Fn(f64) -> f32) -> f64 {
        let n = (secs * 60.0) as usize;
        for i in 0..n {
            let t = i as f64 / 60.0;
            f.feed(from + t, Some(pitch(t)));
        }
        from + secs
    }

    #[test]
    fn only_held_notes_count() {
        let mut f = RangeFinder::default();
        // A slide over two octaves, then a squeak.
        let t = sing(&mut f, 0.0, 2.0, |t| 45.0 + 12.0 * t as f32);
        let t = sing(&mut f, t, 0.3, |_| 84.0);
        let t = sing(&mut f, t + 0.5, 2.0, |_| 31.35);
        assert_eq!((f.low, f.high), (None, None), "mains hum");
        let t = sing(&mut f, t + 0.5, 1.2, |_| 48.1);
        assert!(f.wander.unwrap() < 1.0);
        let shaky = |t: f64| 67.0 + 0.4 * (t * 34.0).sin() as f32;
        sing(&mut f, t, 1.5, shaky);
        assert_eq!((f.low, f.high), (Some(48), Some(67)));
        assert!((20.0..35.0).contains(&f.wander.unwrap()), "{:?}", f.wander);
    }

    #[test]
    fn finds_the_key_that_fits() {
        let note = |i: usize, midi| Note {
            start: i as f64,
            end: i as f64 + 0.9,
            midi,
        };
        // An octave wide, from 60 to 72.
        let song: Vec<Note> = [60, 64, 67, 72, 67, 64]
            .into_iter()
            .enumerate()
            .map(|(i, m)| note(i, m))
            .collect();
        assert_eq!(best_key(&song, 55, 74), 0, "fits as it is");
        assert_eq!(best_key(&song, 57, 70), -2);
        assert_eq!(best_key(&song, 48, 60), 0, "an octave lower");
        assert_eq!(best_key(&song, 50, 62), 2);
        assert_eq!(best_key(&[], 50, 62), 0);
    }

    #[test]
    fn fives_stay_in_range() {
        let n = fives(50, 62);
        assert!(n.iter().all(|n| (50..=62).contains(&n.midi)));
        assert_eq!(n.len(), 9 * 11);
        assert!(n.windows(2).all(|w| w[0].end <= w[1].start));
        assert!(!fives(50, 52).is_empty());
    }
}
