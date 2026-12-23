//! A second voice for a song: its key, the chords under each note, and a part
//! about a third above or below the lead that fits both.

use rustfft::{num_complex::Complex, FftPlanner};

use super::take::Note;
use crate::audio::buffer::AudioBuffer;
use crate::par;

/// How strongly each of the twelve notes sounds, ten times a second. The
/// strongest is 1.
pub type Chroma = Vec<[f32; 12]>;
const RATE: f64 = 10.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Key {
    /// 0 is C.
    pub tonic: i32,
    pub minor: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Part {
    #[default]
    Lead,
    Above,
    Below,
}

/// What sounds in the song, without regard to octaves.
pub fn chroma(buf: &AudioBuffer) -> Chroma {
    // 5.5 kHz is enough for the notes chords are made of.
    let less = (buf.sample_rate as f64 / 5512.5).round().max(1.0) as usize;
    let mono = buf.mono_range(0, buf.len());
    let x: Vec<f32> = mono
        .chunks(less)
        .map(|c| c.iter().sum::<f32>() / c.len() as f32)
        .collect();
    let sr = buf.sample_rate as f64 / less as f64;
    const SIZE: usize = 4096;
    // Above this, the overtones of the voice would count as notes: the fifth
    // one is a major third, which would turn minor chords major.
    let bins: Vec<(usize, usize)> = (1..SIZE / 2)
        .filter_map(|k| {
            let hz = k as f64 * sr / SIZE as f64;
            let midi = 69.0 + 12.0 * (hz / 440.0).log2();
            let near = (midi - midi.round()).abs() < 0.4;
            (near && (80.0..600.0).contains(&hz))
                .then_some((k, (midi.round() as i32).rem_euclid(12) as usize))
        })
        .collect();
    let window: Vec<f32> = (0..SIZE)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos())
        .collect();
    let fft = FftPlanner::<f32>::new().plan_fft_forward(SIZE);
    let n = (x.len() as f64 / sr * RATE) as usize;
    par::pieces(n, 300, |range| {
        let mut block = vec![Complex::default(); SIZE];
        let one = |t: usize| {
            let from = (t as f64 / RATE * sr) as isize - SIZE as isize / 2;
            for (i, b) in block.iter_mut().enumerate() {
                let at = usize::try_from(from + i as isize).ok();
                let s = at.and_then(|k| x.get(k)).copied().unwrap_or(0.0);
                *b = Complex::new(s * window[i], 0.0);
            }
            fft.process(&mut block);
            let mut c = [0f32; 12];
            for &(k, pitch) in &bins {
                c[pitch] += block[k].norm();
            }
            let top = c.iter().fold(1e-3f32, |m, v| m.max(*v));
            c.map(|v| v / top)
        };
        range.map(one).collect()
    })
}

const SCALE: [[i32; 7]; 2] = [[0, 2, 4, 5, 7, 9, 11], [0, 2, 3, 5, 7, 8, 10]];

impl Key {
    pub fn has(self, midi: i32) -> bool {
        SCALE[self.minor as usize].contains(&(midi - self.tonic).rem_euclid(12))
    }

    /// The most likely key, by how much each note is used (Krumhansl and
    /// Kessler's profiles).
    pub fn find(chroma: &Chroma, notes: &[Note]) -> Self {
        const MAJOR: [f32; 12] = [
            6.35, 2.23, 3.48, 2.33, 4.38, 4.09, 2.52, 5.19, 2.39, 3.66, 2.29, 2.88,
        ];
        const MINOR: [f32; 12] = [
            6.33, 2.68, 3.52, 5.38, 2.60, 3.53, 2.54, 4.75, 3.98, 2.69, 3.34, 3.17,
        ];
        // The tune counts half as much as everything that sounds: it often
        // leaves out the third, which tells major from minor.
        let mut use_of = [0f32; 12];
        for c in chroma {
            for (u, v) in use_of.iter_mut().zip(c) {
                *u += v / chroma.len() as f32;
            }
        }
        let all: f64 = notes.iter().map(|n| n.end - n.start).sum();
        let sum: f32 = use_of.iter().sum();
        for n in notes {
            let share = (n.end - n.start) / all.max(1e-9);
            use_of[n.midi.rem_euclid(12) as usize] += share as f32 * sum * 0.5;
        }
        let alike = |tonic: usize, p: &[f32; 12]| {
            let (mu, mp) = (
                use_of.iter().sum::<f32>() / 12.0,
                p.iter().sum::<f32>() / 12.0,
            );
            let (mut ab, mut aa, mut bb) = (0.0, 1e-9, 1e-9);
            for i in 0..12 {
                let (a, b) = (use_of[(i + tonic) % 12] - mu, p[i] - mp);
                ab += a * b;
                aa += a * a;
                bb += b * b;
            }
            ab / f32::sqrt(aa * bb)
        };
        let keys = (0..12).flat_map(|t| [(t, false), (t, true)]);
        let best = keys.max_by(|a, b| {
            let of = |k: &(usize, bool)| alike(k.0, if k.1 { &MINOR } else { &MAJOR });
            of(a).total_cmp(&of(b))
        });
        let (tonic, minor) = best.unwrap_or_default();
        Self {
            tonic: tonic as i32,
            minor,
        }
    }

    pub fn name(self) -> String {
        const NAMES: [&str; 12] = [
            "C", "C#", "D", "Eb", "E", "F", "F#", "G", "Ab", "A", "Bb", "B",
        ];
        let kind = if self.minor { "minor" } else { "major" };
        format!("{} {kind}", NAMES[self.tonic.rem_euclid(12) as usize])
    }
}

/// The second voice: a third from the lead, or a fourth where the chord asks
/// for it.
pub fn part(lead: &[Note], key: Key, chroma: &Chroma, part: Part) -> Vec<Note> {
    let way = match part {
        Part::Lead => return lead.to_vec(),
        Part::Above => 1,
        Part::Below => -1,
    };
    let sounds = |n: &Note, midi: i32| -> f32 {
        // A short note says little by itself about the chord it is in.
        let more = (0.6 - (n.end - n.start)).max(0.0) / 2.0;
        let at = |t: f64| ((t.max(0.0) * RATE) as usize).min(chroma.len());
        let around = &chroma[at(n.start - more)..at(n.end + more)];
        let i = midi.rem_euclid(12) as usize;
        around.iter().map(|c| c[i]).sum::<f32>() / around.len().max(1) as f32
    };
    let fit = |n: &Note, by: i32| -> f32 {
        let midi = n.midi + way * by;
        let scale = if key.has(midi) { 0.5 } else { 0.0 };
        let third = if by == 5 { 0.0 } else { 0.25 };
        scale + third + sounds(n, midi)
    };
    lead.iter()
        .map(|n| {
            let by = (3..=5).max_by(|&a, &b| fit(n, a).total_cmp(&fit(n, b)));
            Note {
                midi: n.midi + way * by.unwrap_or(4),
                ..*n
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chords of sines, a second each.
    fn chords(all: &[[i32; 3]]) -> AudioBuffer {
        let sr = 22050;
        let len = sr as usize;
        let mut x = Vec::new();
        for c in all {
            for i in 0..len {
                let t = i as f32 / sr as f32;
                let wave = |m: &i32| {
                    let hz = 440.0 * 2f32.powf((m - 69) as f32 / 12.0);
                    (std::f32::consts::TAU * hz * t).sin() * 0.2
                };
                x.push(c.iter().map(wave).sum());
            }
        }
        AudioBuffer::mono(sr, x)
    }

    fn tune(midi: &[i32]) -> Vec<Note> {
        let one = |(i, &midi): (usize, &i32)| Note {
            start: i as f64,
            end: i as f64 + 0.9,
            midi,
        };
        midi.iter().enumerate().map(one).collect()
    }

    #[test]
    fn finds_keys_and_fits_the_chords() {
        // C, F, G, C and Am, Dm, Em, Am, in every key.
        let major = [[48, 52, 55], [53, 57, 60], [55, 59, 62], [48, 52, 55]];
        let minor = [[57, 60, 64], [50, 53, 57], [52, 55, 59], [57, 60, 64]];
        // Not higher: single tones above 600 Hz are left out on purpose.
        for up in -6..6 {
            for (set, tonic, is_minor) in [(major, 0, false), (minor, 9, true)] {
                let set = set.map(|c| c.map(|m| m + up));
                let c = chroma(&chords(&set));
                let lead = tune(&set.map(|c| c[0] + 12));
                let key = Key::find(&c, &lead);
                let want = Key {
                    tonic: (tonic + up).rem_euclid(12),
                    minor: is_minor,
                };
                assert_eq!(key, want, "up {up}");
                // Over the root of a chord, the part above is its third.
                let above = part(&lead, key, &c, Part::Above);
                for (h, c) in above.iter().zip(&set) {
                    assert_eq!(h.midi, c[1] + 12, "up {up} minor {is_minor}");
                }
                // Below the root, the chord has a fourth and no third.
                let below = part(&lead, key, &c, Part::Below);
                for (h, c) in below.iter().zip(&set) {
                    assert_eq!(h.midi, c[2], "up {up} minor {is_minor}");
                }
            }
        }
    }

    #[test]
    fn copes_with_nothing() {
        let c = chroma(&AudioBuffer::mono(22050, vec![0.0; 100]));
        let key = Key::find(&c, &[]);
        assert!(part(&[], key, &c, Part::Above).is_empty());
        assert_eq!(part(&tune(&[60]), key, &c, Part::Lead), tune(&[60]));
        part(&tune(&[60]), key, &c, Part::Below);
    }
}
