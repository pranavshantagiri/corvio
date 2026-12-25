//! A guided warm-up of about six minutes: what to sing, when, and what to
//! read meanwhile. Built from exercises published by voice clinics and music
//! schools; the sources are in `docs/DESIGN.md`, section 10.

use super::take::Note;

/// A pause, in place of a note.
const R: i32 = -99;

enum Shape {
    /// Counts to breathe in and to let out again, without a pitch.
    Breath(&'static [(f64, f64)]),
    /// Semitones above the starting note, and beats.
    Notes(&'static [(i32, f64)]),
    /// The same, but the voice slides there in that many beats.
    Slide(&'static [(i32, f64)]),
}

pub struct Exercise {
    pub name: &'static str,
    /// What to sing it on.
    pub sound: &'static str,
    pub tell: &'static str,
    beat: f64,
    shape: Shape,
    /// It is sung once for each of these, so many semitones higher.
    shifts: &'static [i32],
}

pub const EXERCISES: [Exercise; 8] = [
    Exercise {
        name: "Breath",
        sound: "sss",
        tell: "Hiss evenly",
        beat: 1.0,
        shape: Shape::Breath(&[(4.0, 8.0), (4.0, 8.0), (4.0, 12.0), (4.0, 12.0)]),
        shifts: &[0],
    },
    Exercise {
        name: "Hum",
        sound: "mmm",
        tell: "Lips closed",
        beat: 1.0,
        shape: Shape::Notes(&[(5, 4.0), (R, 2.0)]),
        shifts: &[0; 5],
    },
    Exercise {
        name: "Lip trill",
        sound: "brrr",
        tell: "Loose lips, follow the notes",
        beat: 0.75,
        shape: Shape::Notes(&[
            (0, 0.5),
            (2, 0.5),
            (4, 0.5),
            (5, 0.5),
            (7, 0.5),
            (5, 0.5),
            (4, 0.5),
            (2, 0.5),
            (0, 2.0),
            (R, 2.0),
        ]),
        shifts: &[0, 1, 2, 3, 4, 3, 2, 1],
    },
    Exercise {
        name: "Siren",
        sound: "oo",
        tell: "Slide, do not step",
        beat: 1.0,
        shape: Shape::Slide(&[
            (0, 0.0),
            (7, 4.0),
            (0, 4.0),
            (R, 2.0),
            (0, 0.0),
            (7, 4.0),
            (0, 4.0),
            (R, 2.0),
            (0, 0.0),
            (12, 4.0),
            (0, 4.0),
            (R, 2.0),
            (0, 0.0),
            (12, 4.0),
            (0, 4.0),
            (R, 2.0),
            (0, 0.0),
            (12, 4.0),
            (0, 4.0),
            (R, 2.0),
        ]),
        shifts: &[0],
    },
    Exercise {
        name: "Five notes down",
        sound: "na",
        tell: "One breath each",
        beat: 0.625,
        shape: Shape::Notes(&[(7, 1.0), (5, 1.0), (4, 1.0), (2, 1.0), (0, 2.0), (R, 2.0)]),
        shifts: &[0, 1, 2, 3, 4, 5, 4, 3, 2, 1],
    },
    Exercise {
        name: "Wide steps",
        sound: "nah",
        tell: "Leave out any note that strains",
        beat: 0.625,
        shape: Shape::Notes(&[
            (0, 1.0),
            (4, 1.0),
            (7, 1.0),
            (12, 1.0),
            (7, 1.0),
            (4, 1.0),
            (0, 2.0),
            (R, 2.0),
        ]),
        shifts: &[0, 1, 2, 3, 2, 1],
    },
    Exercise {
        name: "Long notes",
        sound: "oo",
        tell: "Hold it steady, stop before you run out",
        beat: 1.0,
        shape: Shape::Notes(&[
            (5, 4.0),
            (R, 4.0),
            (5, 8.0),
            (R, 4.0),
            (7, 8.0),
            (R, 4.0),
            (3, 12.0),
            (R, 4.0),
        ]),
        shifts: &[0],
    },
    Exercise {
        name: "Cool-down",
        sound: "mmm",
        tell: "Slide down softly",
        beat: 1.0,
        shape: Shape::Slide(&[(7, 0.0), (0, 4.0), (R, 2.0)]),
        shifts: &[5, 4, 3, 2, 1, 0],
    },
];

/// An exercise worked out for a voice, in seconds from its start.
#[derive(Default)]
pub struct Plan {
    pub notes: Vec<Note>,
    /// When the piano plays which note.
    pub strikes: Vec<(f64, i32)>,
    /// Breathing: from, to, and whether it goes in.
    pub breaths: Vec<(f64, f64, bool)>,
    pub end: f64,
}

/// A comfortable low note for someone who sings from `low` to `high`.
pub fn first_note(low: i32, high: i32) -> i32 {
    // The highest note of all is 15 above it.
    (low + 3).min(high - 15).max(low)
}

impl Exercise {
    /// Begins after `wait` seconds on `first`; what would go above `high` is
    /// left out.
    pub fn plan(&self, first: i32, high: i32, wait: f64) -> Plan {
        let mut p = Plan::default();
        let mut t = wait;
        let steps = match &self.shape {
            Shape::Breath(all) => {
                for &(i, o) in *all {
                    let (i, o) = (i * self.beat, o * self.beat);
                    p.breaths.push((t, t + i, true));
                    p.breaths.push((t + i, t + i + o, false));
                    t += i + o;
                }
                p.end = t;
                return p;
            }
            Shape::Notes(n) | Shape::Slide(n) => *n,
        };
        let slides = matches!(self.shape, Shape::Slide(_));
        let top = steps.iter().map(|s| s.0).max().unwrap_or(0);
        // One round is always sung, or there would be nothing to do.
        let mut shifts: Vec<i32> = self.shifts.to_vec();
        shifts.retain(|s| first + s + top <= high);
        if shifts.is_empty() {
            shifts.push(0);
        }
        for shift in shifts {
            let mut from: Option<i32> = None;
            for &(step, beats) in steps {
                let long = beats * self.beat;
                if step == R {
                    (t, from) = (t + long, None);
                    continue;
                }
                let midi = (first + shift + step).min(high.max(first));
                match from.filter(|_| slides) {
                    // A slide is shown as the semitones it passes.
                    Some(a) if a != midi => {
                        let n: i32 = (midi - a).abs();
                        for k in 0..=n {
                            let each = long / (n + 1) as f64;
                            p.notes.push(Note {
                                start: t + k as f64 * each,
                                end: t + (k + 1) as f64 * each,
                                midi: a + k * (midi - a).signum(),
                            });
                        }
                        if midi > a {
                            p.strikes.push((t + long, midi));
                        }
                    }
                    _ => {
                        p.strikes.push((t, midi));
                        if long > 0.0 {
                            p.notes.push(Note {
                                start: t,
                                end: t + long - 0.03,
                                midi,
                            });
                        }
                    }
                }
                t += long;
                from = Some(midi);
            }
        }
        p.end = t;
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn six_minutes_within_the_voice() {
        let first = first_note(48, 72);
        assert_eq!(first, 51);
        let mut all = 0.0;
        for e in &EXERCISES {
            let p = e.plan(first, 72, 0.0);
            assert!(p.notes.iter().all(|n| (48..=72).contains(&n.midi)));
            assert!(p.notes.windows(2).all(|w| w[0].end <= w[1].start + 1e-9));
            assert!(p.strikes.windows(2).all(|w| w[0].0 <= w[1].0));
            assert!(!p.notes.is_empty() || !p.breaths.is_empty(), "{}", e.name);
            all += p.end;
        }
        assert!((330.0..380.0).contains(&all), "{all}");
    }

    #[test]
    fn a_small_voice_is_not_asked_for_more() {
        for (low, high) in [(50, 60), (45, 46), (60, 90)] {
            let first = first_note(low, high);
            for e in &EXERCISES {
                let p = e.plan(first, high, 2.0);
                assert!(p.notes.iter().all(|n| n.midi <= high && n.midi >= low));
            }
        }
    }
}
