//! Finds when each word is sung, given only when each line starts.
//!
//! There is no trained model. Every song teaches the finder its own singer:
//! words are first spread over the line by syllables, the sound under each
//! letter is averaged over the whole song, and the words are then placed
//! again where the recording sounds most like those letters. A few rounds
//! settle it. It works for any language written with letters.

use std::collections::HashMap;

use rustfft::{num_complex::Complex, FftPlanner};

use crate::audio::buffer::AudioBuffer;
use crate::lyrics::sounds::{language, sounds, Kind};
use crate::par;
use crate::practice::coach::syllables;

/// Frames per second of everything here.
pub const RATE: f64 = 100.0;
const BANDS: usize = 26;
const CEPS: usize = 12;
/// Sound colour, and how it is changing.
pub const DIM: usize = CEPS * 2;
pub type Frame = [f32; DIM];

/// What the finder hears of a song.
#[derive(Clone, Default)]
pub struct Voice {
    pub frames: Vec<Frame>,
    /// How suddenly the sound changes: high where a syllable starts.
    pub onset: Vec<f32>,
    /// Loudness of the centre against the seconds around it.
    pub loud: Vec<f32>,
}

/// Listen to a song. Takes about a tenth of a second per minute of music.
pub fn listen(buf: &AudioBuffer) -> Voice {
    let sr = buf.sample_rate as f64;
    let hop = sr / RATE;
    let size = ((sr * 0.032) as usize).next_power_of_two();
    let n = (buf.len() as f64 / hop) as usize;
    if n == 0 {
        return Voice::default();
    }
    let l = &buf.channels[0];
    let r = buf.channels.get(1).unwrap_or(l);
    let fft = FftPlanner::<f32>::new().plan_fft_forward(size);
    let window: Vec<f32> = (0..size)
        .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / size as f32).cos())
        .collect();
    // Bands as wide as the ear's, from 120 Hz to 9 kHz.
    let mel = |f: f64| 2595.0 * (1.0 + f / 700.0).log10();
    let hz = |m: f64| 700.0 * (10f64.powf(m / 2595.0) - 1.0);
    let top = mel(9000f64.min(sr * 0.48));
    let edges: Vec<f64> = (0..BANDS + 2)
        .map(|i| hz(mel(120.0) + (top - mel(120.0)) * i as f64 / (BANDS + 1) as f64))
        .collect();
    let bank: Vec<Vec<(usize, f32)>> = (0..BANDS)
        .map(|b| {
            (1..size / 2)
                .filter_map(|k| {
                    let f = k as f64 * sr / size as f64;
                    let up = (f - edges[b]) / (edges[b + 1] - edges[b]);
                    let down = (edges[b + 2] - f) / (edges[b + 2] - edges[b + 1]);
                    let w = up.min(down);
                    (w > 0.0).then_some((k, w as f32))
                })
                .collect()
        })
        .collect();

    let logs: Vec<[f32; BANDS]> = par::pieces(n, 1000, |range| {
        let mut block = vec![Complex::default(); size];
        let mut scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
        let mut power = vec![0f32; size / 2];
        let mut logs = Vec::with_capacity(range.len());
        for t in range {
            let from = (t as f64 * hop) as isize - size as isize / 2;
            for (i, b) in block.iter_mut().enumerate() {
                let k = from + i as isize;
                *b = match usize::try_from(k).ok().filter(|k| *k < l.len()) {
                    // Left and right go through one transform.
                    Some(k) => Complex::new(l[k], r[k]) * window[i],
                    None => Complex::default(),
                };
            }
            fft.process_with_scratch(&mut block, &mut scratch);
            for k in 1..size / 2 {
                let (a, b) = (block[k], block[size - k].conj());
                let left = (a + b) * 0.5;
                let right = (a - b) * Complex::new(0.0, -0.5);
                let mid = ((left + right) * 0.5).norm_sqr();
                let side = ((left - right) * 0.5).norm_sqr();
                // Singers are in the middle. A pitch that is also at the sides
                // is mostly a guitar or a synth, so it goes.
                power[k] = (mid - 6.0 * side).max(mid * 0.02);
            }
            let mut bands = [0f32; BANDS];
            for (v, bin) in bands.iter_mut().zip(&bank) {
                let e: f32 = bin.iter().map(|&(k, w)| power[k] * w).sum();
                *v = (e + 1e-7).ln();
            }
            logs.push(bands);
        }
        logs
    });

    let at = |t: isize| &logs[t.clamp(0, n as isize - 1) as usize];
    let mut onset = vec![0f32; n];
    let mut loud = vec![0f32; n];
    let mut frames = vec![[0f32; DIM]; n];
    let turn = |c: usize, b: usize| {
        (std::f32::consts::PI * c as f32 * (b as f32 + 0.5) / BANDS as f32).cos()
    };
    let turns: [[f32; BANDS]; CEPS] = std::array::from_fn(|c| std::array::from_fn(|b| turn(c, b)));
    for t in 0..n {
        let i = t as isize;
        for b in 0..BANDS {
            let before = (at(i - 1)[b] + at(i - 2)[b] + at(i - 3)[b]) / 3.0;
            let after = (at(i)[b] + at(i + 1)[b] + at(i + 2)[b]) / 3.0;
            onset[t] += (after - before).max(0.0) / BANDS as f32;
        }
        // 250 Hz to 4 kHz, where a voice is strongest.
        loud[t] = logs[t][3..20].iter().sum::<f32>() / 17.0;
        for c in 0..CEPS {
            frames[t][c] = (0..BANDS).map(|b| logs[t][b] * turns[c][b]).sum();
        }
    }
    // Loudness counts against the seconds around it, not the whole song.
    smooth_out(&mut loud, 200);
    for (f, l) in frames.iter_mut().zip(&loud) {
        f[0] = *l;
    }
    for t in 0..n {
        let (a, b) = (t.saturating_sub(3), (t + 3).min(n - 1));
        for c in 0..CEPS {
            frames[t][CEPS + c] = frames[b][c] - frames[a][c];
        }
    }
    for d in 0..DIM {
        let mean = frames.iter().map(|f| f[d]).sum::<f32>() / n as f32;
        let var = frames.iter().map(|f| (f[d] - mean).powi(2)).sum::<f32>() / n as f32;
        let k = 1.0 / var.sqrt().max(1e-3);
        for f in &mut frames {
            f[d] = (f[d] - mean) * k;
        }
    }
    for v in [&mut onset, &mut loud] {
        let mean = v.iter().sum::<f32>() / n as f32;
        let var = v.iter().map(|x| (x - mean).powi(2)).sum::<f32>() / n as f32;
        let k = 1.0 / var.sqrt().max(1e-3);
        v.iter_mut().for_each(|x| *x = (*x - mean) * k);
    }
    Voice {
        frames,
        onset,
        loud,
    }
}

/// Take away the average of the `half` frames on either side.
fn smooth_out(x: &mut [f32], half: usize) {
    let mut sum = vec![0f64; x.len() + 1];
    for (i, v) in x.iter().enumerate() {
        sum[i + 1] = sum[i] + *v as f64;
    }
    let n = x.len();
    for (i, v) in x.iter_mut().enumerate() {
        let (a, b) = (i.saturating_sub(half), (i + half + 1).min(n));
        *v -= ((sum[b] - sum[a]) / (b - a) as f64) as f32;
    }
}

/// One line to place.
pub struct Line {
    pub start: f64,
    /// When the next line starts.
    pub end: f64,
    pub words: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placed {
    pub start: f64,
    /// When the voice lets go of the word.
    pub end: f64,
    /// How many of the separate searches put it here, 0 to 1.
    pub sure: f32,
}

/// What was found by trying values on the French, German and Spanish songs
/// of the benchmark. English was kept for judging.
#[derive(Debug, Clone)]
pub struct Tuning {
    pub rounds: f32,
    /// How much the sound counts against the expected lengths.
    pub sound: f32,
    pub onset: f32,
    pub vowel_onset: f32,
    /// Cost per frame of staying on a consonant, a vowel, and silence.
    pub hold_c: f32,
    pub hold_v: f32,
    pub hold_gap: f32,
    pub gap: f32,
    pub skip: f32,
    /// How many frames of the general sound are mixed into each letter's.
    pub prior: f32,
    pub loud: f32,
    pub syllable: f32,
    /// The same for a word's own sound against its letters'.
    pub own: f32,
    pub own_rounds: f32,
    /// Kinds of sound to tell apart when nobody sings.
    pub gaps: f32,
    /// Cost of the first word coming late.
    pub late: f32,
    /// Singing speeds to start from.
    pub starts: f32,
    /// Above 0: the searches vote on each line.
    pub vote: f32,
    /// Seconds before its time that a line may begin.
    pub early: f32,
    /// How much quieter than itself a word must get to be over.
    pub drop: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            rounds: 12.0,
            sound: 0.15,
            onset: 0.076,
            vowel_onset: 0.52,
            hold_c: 0.1,
            hold_v: 0.015,
            hold_gap: 0.028,
            gap: 1.76,
            skip: 1.0,
            prior: 60.0,
            loud: 0.11,
            syllable: 0.258,
            own: 186.0,
            own_rounds: 1.0,
            gaps: 3.0,
            late: 1.0,
            starts: 3.0,
            vote: 1.0,
            early: 0.2,
            drop: 1.0,
        }
    }
}

struct State {
    /// Index into the sounds of the song; 0 is "nobody sings".
    sound: usize,
    kind: Option<Kind>,
    word: usize,
    first: bool,
    skippable: bool,
}

#[derive(Clone)]
struct Model {
    mean: Frame,
    /// One over the variance.
    sharp: Frame,
    level: f32,
}

impl Model {
    fn new(mean: Frame, var: Frame) -> Self {
        let level = -0.5 * var.iter().map(|v| v.ln()).sum::<f32>();
        Self {
            mean,
            sharp: var.map(|v| 1.0 / v),
            level,
        }
    }
    fn fit(&self, x: &Frame) -> f32 {
        // Eight sums side by side, which the processor does at once.
        let mut d = [0f32; 8];
        let parts = x.chunks_exact(8).zip(self.mean.chunks_exact(8));
        for ((x, m), k) in parts.zip(self.sharp.chunks_exact(8)) {
            for i in 0..8 {
                let e = x[i] - m[i];
                d[i] += e * e * k[i];
            }
        }
        self.level - 0.5 * d.iter().sum::<f32>()
    }
}

#[derive(Clone)]
struct Sum {
    n: f32,
    x: [f32; DIM],
    xx: [f32; DIM],
}

impl Sum {
    fn new() -> Self {
        Self {
            n: 0.0,
            x: [0.0; DIM],
            xx: [0.0; DIM],
        }
    }
    fn add(&mut self, f: &Frame) {
        self.n += 1.0;
        for i in 0..DIM {
            self.x[i] += f[i];
            self.xx[i] += f[i] * f[i];
        }
    }
    fn merge(&mut self, o: &Sum) {
        self.n += o.n;
        for i in 0..DIM {
            self.x[i] += o.x[i];
            self.xx[i] += o.xx[i];
        }
    }
    /// These frames, with `weight` typical frames of `other` mixed in.
    fn leaning(&self, other: &Sum, weight: f32) -> Sum {
        let k = weight / other.n.max(1.0);
        let mut out = self.clone();
        out.n += weight;
        for i in 0..DIM {
            out.x[i] += k * other.x[i];
            out.xx[i] += k * other.xx[i];
        }
        out
    }
    fn model(&self) -> Model {
        let n = self.n.max(1.0);
        let mean = self.x.map(|x| x / n);
        let mut var = [0.0; DIM];
        for i in 0..DIM {
            var[i] = (self.xx[i] / n - mean[i] * mean[i]).max(0.15);
        }
        Model::new(mean, var)
    }
}

/// Between the words there may be silence, drums or a guitar: sort those
/// moments into a few kinds by how they sound.
fn kinds_of_gap(quiet: &[usize], voice: &Voice, count: usize) -> Vec<Model> {
    let mut all = Sum::new();
    quiet.iter().for_each(|&i| all.add(&voice.frames[i]));
    if quiet.len() < 200 || count < 2 {
        // Hardly any: quieter than the rest of the song is a fair guess.
        let mut guess = Sum::new();
        let mut frame = [0.0; DIM];
        frame[0] = -1.5;
        guess.add(&frame);
        frame[0] = -0.5;
        guess.add(&frame);
        return vec![all.leaning(&guess, 50.0).model()];
    }
    // Start from loudness, which separates silence from instruments.
    let mut order = quiet.to_vec();
    order.sort_by(|a, b| voice.loud[*a].total_cmp(&voice.loud[*b]));
    let mut models: Vec<Model> = order
        .chunks(order.len().div_ceil(count))
        .map(|c| {
            let mut s = Sum::new();
            c.iter().for_each(|&i| s.add(&voice.frames[i]));
            s.leaning(&all, 20.0).model()
        })
        .collect();
    for _ in 0..2 {
        let mut sums = vec![Sum::new(); models.len()];
        for &i in quiet {
            let x = &voice.frames[i];
            let fit = models.iter().map(|m| m.fit(x));
            let k = fit
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .unwrap()
                .0;
            sums[k].add(x);
        }
        models = sums.iter().map(|s| s.leaning(&all, 20.0).model()).collect();
    }
    models
}

/// Place every word of a song.
pub fn find(lines: &[Line], voice: &Voice, tune: &Tuning) -> Vec<Vec<Placed>> {
    let mut found = find_starts(lines, voice, tune);
    let ends: Vec<f64> = lines.iter().map(|l| l.end).collect();
    let starts: Vec<Option<f64>> = found.iter().map(|l| l.first().map(|w| w.start)).collect();
    for (i, line) in found.iter_mut().enumerate() {
        let limit = starts.get(i + 1).copied().flatten().unwrap_or(ends[i]);
        let next: Vec<f64> = line
            .iter()
            .skip(1)
            .map(|w| w.start)
            .chain([limit])
            .collect();
        for (w, next) in line.iter_mut().zip(next) {
            w.end = let_go(w, next, &voice.loud, tune.drop);
        }
    }
    found
}

/// Follow a held word until its sound drops. A held note changes so little
/// that it can pass for an instrument, so the placing lets go too early.
fn let_go(w: &Placed, next: f64, loud: &[f32], drop: f32) -> f64 {
    let at = |t: f64| ((t.max(0.0) * RATE).round() as usize).min(loud.len());
    let (a, b, limit) = (at(w.start), at(w.end), at(next));
    if b <= a || limit <= b {
        return w.end;
    }
    let level = |x: &[f32]| x.iter().sum::<f32>() / x.len().max(1) as f32;
    let floor = level(&loud[a..b]) - drop;
    // Voices waver, so it takes a tenth of a second below to count.
    let quiet = (b..limit).find(|&i| level(&loud[i..(i + 10).min(limit)]) < floor);
    quiet.unwrap_or(limit) as f64 / RATE
}

/// When the voice lets go of a word that starts at `start`, at the latest at
/// `limit`. For lyrics that only say when words start.
pub fn release(start: f64, limit: f64, voice: &Voice) -> f64 {
    // Enough of the word to know how loud it is.
    let end = (start + 0.25).min(limit);
    let_go(
        &Placed {
            start,
            end,
            sure: 1.0,
        },
        limit,
        &voice.loud,
        Tuning::default().drop,
    )
}

fn find_starts(lines: &[Line], voice: &Voice, tune: &Tuning) -> Vec<Vec<Placed>> {
    let found = place(lines, voice, tune);
    // Look a little before each line only if the lyrics are inexact. If the
    // first words fall where the lines say, trust the lines completely.
    let mut off: Vec<f64> = lines
        .iter()
        .zip(&found)
        .filter_map(|(l, w)| Some((w.first()?.start - l.start).abs()))
        .collect();
    off.sort_by(f64::total_cmp);
    if tune.early == 0.0 || off.get(off.len() / 2).is_none_or(|m| *m > 0.12) {
        return found;
    }
    let exact = Tuning {
        early: 0.0,
        ..tune.clone()
    };
    place(lines, voice, &exact)
}

fn place(lines: &[Line], voice: &Voice, tune: &Tuning) -> Vec<Vec<Placed>> {
    let frame = |t: f64| ((t.max(0.0) * RATE).round() as usize).min(voice.frames.len());
    let mut names: HashMap<String, usize> = HashMap::new();
    // Every sound leans on a more general one: a sound of this very word, then
    // that letter in any word, then any vowel or any consonant.
    let mut own: HashMap<(String, usize), usize> = HashMap::new();
    let mut parent: Vec<usize> = vec![0];
    let mut kinds: Vec<Kind> = Vec::new();
    let spoken = language(lines.iter().flat_map(|l| &l.words).map(String::as_str));
    let mut chains: Vec<Vec<State>> = Vec::new();
    for l in lines {
        let mut chain = vec![State {
            sound: 0,
            kind: None,
            word: 0,
            first: false,
            skippable: true,
        }];
        for (word, text) in l.words.iter().enumerate() {
            let list = sounds(text, spoken);
            let spelled: String = list.iter().map(|x| x.0.as_str()).collect();
            let last = list.len() - 1;
            for (i, (name, kind)) in list.into_iter().enumerate() {
                let silent = i > 0 && (kind == Kind::Consonant || i == last && name == "e");
                let next = names.len();
                let letter = *names.entry(name).or_insert(next);
                if letter == next {
                    kinds.push(kind);
                }
                let next = parent.len();
                let sound = *own.entry((spelled.clone(), i)).or_insert(next);
                if sound == next {
                    parent.push(letter);
                }
                chain.push(State {
                    sound,
                    kind: Some(kind),
                    word,
                    first: i == 0,
                    skippable: silent,
                });
            }
            chain.push(State {
                sound: 0,
                kind: None,
                word,
                first: false,
                skippable: true,
            });
        }
        chains.push(chain);
    }
    // Where each line's frames begin and how many could belong to it.
    let spans: Vec<(usize, usize)> = lines
        .iter()
        .map(|l| {
            let syl: usize = l.words.iter().map(|w| syllables(w)).sum();
            let longest = 6.0 + syl as f64 * 1.2;
            let from = frame(l.start - tune.early as f64);
            // Broken files have lines that end before they start.
            (from, frame(l.end.min(l.start + longest)).max(from))
        })
        .collect();

    // First guess: a usual singing speed, squeezed into short lines.
    let first_guess = |pace: f32| -> Vec<Vec<u16>> {
        chains
            .iter()
            .zip(&spans)
            .map(|(chain, &(a, b))| {
                let weight = |s: &State| match s.kind {
                    Some(Kind::Vowel) => 0.7,
                    Some(Kind::Consonant) => 0.25,
                    None => 0.0,
                };
                let total: f32 = chain.iter().map(weight).sum();
                let len = (b - a) as f32;
                let sung = (total * pace * tune.syllable * RATE as f32).min(len * 0.95);
                let mut path = Vec::with_capacity(b - a);
                let mut done = 0.0;
                for (i, s) in chain.iter().enumerate() {
                    done += weight(s);
                    while (path.len() as f32) < sung * done / total.max(0.1) {
                        path.push(i as u16);
                    }
                }
                path.resize(b - a, chain.len().saturating_sub(1) as u16);
                path
            })
            .collect()
    };

    let mut covered = vec![false; voice.frames.len()];
    for &(a, b) in &spans {
        covered[a..b].fill(true);
    }
    let improve = |paths: &mut Vec<Vec<u16>>, own: f32| -> f32 {
        // Learn: what does each sound of this song look like?
        let mut sums = vec![Sum::new(); parent.len()];
        let mut quiet: Vec<usize> = (0..covered.len()).filter(|i| !covered[*i]).collect();
        for ((chain, path), &(a, _)) in chains.iter().zip(paths.iter()).zip(&spans) {
            for (i, &s) in path.iter().enumerate() {
                match chain[s as usize].sound {
                    0 => quiet.push(a + i),
                    k => sums[k].add(&voice.frames[a + i]),
                }
            }
        }
        let mut letters = vec![Sum::new(); kinds.len()];
        for (s, p) in sums.iter().zip(&parent).skip(1) {
            letters[*p].merge(s);
        }
        let mut general = [Sum::new(), Sum::new()];
        for (s, k) in letters.iter().zip(&kinds) {
            general[(*k == Kind::Consonant) as usize].merge(s);
        }
        let letters: Vec<Sum> = letters
            .iter()
            .zip(&kinds)
            .map(|(s, k)| s.leaning(&general[(*k == Kind::Consonant) as usize], tune.prior))
            .collect();
        let models: Vec<Model> = sums
            .iter()
            .zip(&parent)
            .map(|(s, p)| match letters.get(*p) {
                Some(l) => s.leaning(l, own).model(),
                None => Model::new([0.0; DIM], [1.0; DIM]),
            })
            .collect();
        let gaps = kinds_of_gap(&quiet, voice, tune.gaps as usize);
        let mut total = 0.0;
        // Place: the likeliest way through each line.
        for ((chain, path), &(a, b)) in chains.iter().zip(paths.iter_mut()).zip(&spans) {
            if b > a && !chain.is_empty() {
                let (way, fit) = best_path(chain, &models, &gaps, voice, a, b, tune);
                *path = way;
                total += fit;
            }
        }
        total
    };
    // A wrong first guess can settle into a wrong answer, so start from
    // several singing speeds and keep what explains the recording best.
    const NEVER: f32 = 1e6;
    let rounds = tune.rounds as usize;
    let paces = [1.0, 0.7, 1.4, 0.5, 2.0];
    let tries: Vec<(f32, Vec<Vec<u16>>)> = paces[..(tune.starts as usize).clamp(1, 5)]
        .iter()
        .map(|&pace| {
            let mut paths = first_guess(pace);
            let mut fit = 0.0;
            for _ in 0..rounds / 2 {
                fit = improve(&mut paths, NEVER);
            }
            (fit, paths)
        })
        .collect();
    let read = |paths: &[Vec<u16>]| -> Vec<Vec<Placed>> {
        chains
            .iter()
            .zip(paths)
            .zip(lines.iter().zip(&spans))
            .map(|((chain, path), (line, span))| {
                let mut out: Vec<Placed> = Vec::with_capacity(line.words.len());
                for (i, &s) in path.iter().enumerate() {
                    let s = &chain[s as usize];
                    if s.kind.is_none() {
                        continue;
                    }
                    let t = (span.0 + i) as f64 / RATE;
                    while out.len() <= s.word {
                        out.push(Placed {
                            start: t,
                            end: t,
                            sure: 1.0,
                        });
                    }
                    out[s.word].end = t + 1.0 / RATE;
                }
                let last = out.last().map_or(line.start, |w| w.end);
                out.resize(
                    line.words.len(),
                    Placed {
                        start: last,
                        end: last,
                        sure: 0.0,
                    },
                );
                out
            })
            .collect()
    };
    let others: Vec<_> = tries.iter().map(|t| read(&t.1)).collect();
    let best = tries.iter().max_by(|a, b| a.0.total_cmp(&b.0));
    let mut paths = best.map(|x| x.1.clone()).unwrap_or_default();
    // It takes about a hundred words for the vote to help.
    let words: usize = lines.iter().map(|l| l.words.len()).sum();
    if tune.vote > 0.0 && words >= 100 {
        // Line by line, go on from the search that the others are closest to.
        for (i, path) in paths.iter_mut().enumerate() {
            let apart = |a: &Vec<Vec<Placed>>| -> f64 {
                let off = |b: &Vec<Vec<Placed>>| -> f64 {
                    let pairs = a[i].iter().zip(&b[i]);
                    pairs.map(|(x, y)| (x.start - y.start).abs().min(1.0)).sum()
                };
                others.iter().map(off).sum()
            };
            let all = tries.iter().zip(&others).map(|(t, o)| (apart(o), t));
            if let Some((_, t)) = all.min_by(|a, b| a.0.total_cmp(&b.0)) {
                path.clone_from(&t.1[i]);
            }
        }
    }
    for round in rounds / 2..rounds {
        // A word may only learn a sound of its own once it is roughly in
        // place. Any earlier and it learns its own mistake.
        let settled = round + tune.own_rounds as usize >= rounds;
        improve(&mut paths, if settled { tune.own } else { NEVER });
    }

    let mut found = read(&paths);
    // Searches that began differently and still agree are seldom all wrong.
    for (i, line) in found.iter_mut().enumerate() {
        for (k, w) in line.iter_mut().enumerate() {
            let near = |o: &&Vec<Vec<Placed>>| (o[i][k].start - w.start).abs() < 0.15;
            let agree = others.iter().filter(near).count();
            w.sure *= agree as f32 / others.len().max(1) as f32;
        }
    }
    found
}

fn best_path(
    chain: &[State],
    models: &[Model],
    gaps: &[Model],
    voice: &Voice,
    a: usize,
    b: usize,
    tune: &Tuning,
) -> (Vec<u16>, f32) {
    let (n, len) = (chain.len(), b - a);
    const NO: f32 = -1e30;
    let mut best = vec![NO; n];
    let mut from = vec![0u8; n * len];
    let mut fits: Vec<f32> = vec![0.0; models.len()];
    let mut used: Vec<usize> = chain.iter().map(|s| s.sound).collect();
    used.sort_unstable();
    used.dedup();
    // The first word, or a pause before it.
    best[0] = -tune.late;
    best[1.min(n - 1)] = 0.0;
    for t in 0..len {
        let x = &voice.frames[a + t];
        for &u in &used {
            fits[u] = tune.sound
                * match u {
                    0 => gaps.iter().map(|g| g.fit(x)).fold(f32::MIN, f32::max),
                    _ => models[u].fit(x),
                };
        }
        let (rise, loud) = (voice.onset[a + t].clamp(-1.0, 4.0), voice.loud[a + t]);
        // Backwards, so that each state still sees the frame before.
        for s in (0..n).rev() {
            let st = &chain[s];
            let (stay, enter) = match st.kind {
                Some(Kind::Vowel) => (-tune.hold_v, tune.vowel_onset * rise),
                Some(Kind::Consonant) => (-tune.hold_c, 0.0),
                None => (-tune.hold_gap, -tune.gap),
            };
            let enter = if st.first { tune.onset * rise } else { enter };
            let mut top = (best[s] + stay, 0u8);
            if t > 0 {
                let mut skipped = 0.0;
                for back in 1..=s.min(4) {
                    let v = best[s - back] + enter - skipped;
                    if v > top.0 {
                        top = (v, back as u8);
                    }
                    let over = &chain[s - back];
                    if !over.skippable {
                        break;
                    }
                    skipped += if over.kind.is_some() { tune.skip } else { 0.0 };
                }
            }
            let voiced = if st.kind.is_some() {
                tune.loud * loud.clamp(-2.0, 1.0)
            } else {
                0.0
            };
            best[s] = top.0 + fits[st.sound] + voiced;
            from[t * n + s] = top.1;
        }
    }
    let mut path = vec![0u16; len];
    let mut s = n - 1;
    if n > 1 && best[n - 2] > best[n - 1] {
        s = n - 2;
    }
    let fit = best[s];
    for t in (0..len).rev() {
        path[t] = s as u16;
        s -= from[t * n + s] as usize;
    }
    (path, fit)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A singer with a hiss for "s" and a different buzz for each vowel, over
    /// a drum that never stops. Returns the song and when each word starts
    /// and is let go.
    fn sing(lines: &[&[(&str, f64)]]) -> (AudioBuffer, Vec<Line>, Vec<Vec<(f64, f64)>>) {
        let sr = 22_050.0;
        let (mut x, mut out, mut truth) = (vec![0f32; sr as usize], Vec::new(), Vec::new());
        let mut noise = 1u32;
        let mut hiss = || {
            noise = noise.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            noise as f32 / u32::MAX as f32 - 0.5
        };
        for words in lines {
            let start = x.len() as f64 / sr;
            let mut own = Vec::new();
            for (word, secs) in *words {
                let from = x.len() as f64 / sr;
                let mut before = 0.0;
                for _ in 0..(0.07 * sr) as usize {
                    let h = hiss();
                    x.push((h - before) * 0.3);
                    before = h;
                }
                let tone = match &word[1..2] {
                    "a" => 900.0,
                    "o" => 500.0,
                    _ => 2300.0,
                };
                for i in 0..(secs * sr) as usize {
                    let t = i as f64 / sr;
                    let voice: f64 = (1..18)
                        .map(|k| {
                            let f = 180.0 * k as f64;
                            let gain = 1.0 / (1.0 + ((f - tone) / 250.0).powi(2));
                            gain * (std::f64::consts::TAU * f * t).sin()
                        })
                        .sum();
                    x.push(voice as f32 * 0.2);
                }
                own.push((from, x.len() as f64 / sr));
            }
            x.extend(vec![0.0; (sr * 1.5) as usize]);
            truth.push(own);
            out.push(Line {
                start,
                end: x.len() as f64 / sr,
                words: words.iter().map(|w| w.0.to_string()).collect(),
            });
        }
        for (i, v) in x.iter_mut().enumerate() {
            let beat = i % (sr as usize / 2);
            *v += 0.1 * hiss() * (-(beat as f32) / 700.0).exp() + 0.002 * hiss();
        }
        (AudioBuffer::mono(sr as u32, x), out, truth)
    }

    #[test]
    fn learns_the_singer_and_finds_held_words() {
        let a: &[(&str, f64)] = &[("sa", 0.2), ("so", 1.6), ("si", 0.2), ("sa", 0.3)];
        let b: &[(&str, f64)] = &[("so", 0.2), ("si", 0.2), ("sa", 0.9), ("so", 0.2)];
        let c: &[(&str, f64)] = &[("si", 0.7), ("sa", 0.2), ("so", 0.2), ("si", 1.2)];
        let (song, lines, truth) = sing(&[a, b, c, a, b, c]);
        let found = find(&lines, &listen(&song), &Tuning::default());
        for (f, t) in found.iter().flatten().zip(truth.iter().flatten()) {
            assert!((f.start - t.0).abs() < 0.12, "start {f:?} {t:?}");
            assert!((f.end - t.1).abs() < 0.2, "end {f:?} {t:?}");
        }
    }

    #[test]
    fn odd_input_does_no_harm() {
        let line = |a: f64, b: f64, w: &[&str]| Line {
            start: a,
            end: b,
            words: w.iter().map(|x| x.to_string()).collect(),
        };
        let quiet = listen(&AudioBuffer::mono(8000, vec![0.0; 16_000]));
        let lines = [
            line(0.0, 0.0, &["one", "two"]),
            line(0.5, 0.52, &["a", "b", "c", "d", "e"]),
            line(1.0, 1.5, &[]),
            line(1.5, 1.2, &["back"]),
            line(90.0, 95.0, &["after", "the", "end"]),
        ];
        for voice in [quiet, Voice::default()] {
            let found = find(&lines, &voice, &Tuning::default());
            for (f, l) in found.iter().zip(&lines) {
                assert_eq!(f.len(), l.words.len());
                assert!(f.iter().all(|w| w.start.is_finite() && w.end >= w.start));
                assert!(f.windows(2).all(|w| w[1].start >= w[0].start));
            }
        }
        assert!(find(&[], &Voice::default(), &Tuning::default()).is_empty());
    }
}
