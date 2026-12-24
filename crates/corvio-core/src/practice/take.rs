//! Singing along to a song and hearing it back: the melody to aim at, live
//! pitch while singing, a score per line, and the mix of voice and backing.

use std::path::Path;

use anyhow::Result;

use crate::audio::buffer::{AudioBuffer, Quiet, Track};
use crate::audio::engine::SONG_UNDER_VOICES;
use crate::dsp::wsola;
use crate::dsp::yin::{hz_to_midi, yin, YinConfig};
use crate::lyrics::align::RATE;

/// One steady note of the song's melody.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Note {
    pub start: f64,
    pub end: f64,
    pub midi: i32,
}

/// Your pitch at one moment: (seconds into the song, MIDI semitones).
pub type Point = (f64, f32);

const HOP: f64 = 0.01;
/// How far early or late a note may be and still count.
const TIMING_SLACK: f64 = 0.12;

/// The melody of the whole song, as notes. Slow (about a second per song);
/// run it in the background. `envelope` is `align::vocal_envelope`.
pub fn melody(guide: &[f32], sr: u32, envelope: &[f32]) -> Vec<Note> {
    let cfg = YinConfig {
        fmin: 85.0,
        fmax: 1000.0,
        threshold: 0.3,
        silence_db: -38.0,
        ..YinConfig::default()
    };
    let track = yin(guide, sr, cfg);
    let hop = track.hop_secs as f64;
    let semis = track.semitones();
    // The most common semitone nearby: rides over vibrato and stray frames.
    let level = |i: usize| -> Option<i32> {
        let near = &semis[i.saturating_sub(5)..(i + 6).min(semis.len())];
        let mut v: Vec<f32> = near.iter().flatten().copied().collect();
        if v.len() < 6 {
            return None;
        }
        v.sort_by(f32::total_cmp);
        Some(v[v.len() / 2].round() as i32)
    };
    let mut out: Vec<Note> = Vec::new();
    let mut run: Option<(usize, i32)> = None;
    for i in 0..=semis.len() {
        let now = if i < semis.len() { level(i) } else { None };
        if let Some((from, midi)) = run {
            if now == Some(midi) {
                continue;
            }
            if (i - from) as f64 * hop >= 0.09 {
                out.push(Note {
                    start: from as f64 * hop,
                    end: i as f64 * hop,
                    midi,
                });
            }
        }
        run = now.map(|n| (i, n));
    }
    keep_the_singer(&mut out, envelope);
    out
}

/// The bass and guitar leave notes too. Keep those that sound while a voice is
/// present and lie within reach of the range the voice mostly uses.
fn keep_the_singer(notes: &mut Vec<Note>, envelope: &[f32]) {
    let presence = |n: &Note| -> f32 {
        let at = |t: f64| ((t * RATE) as usize).min(envelope.len());
        let e = &envelope[at(n.start)..at(n.end)];
        e.iter().sum::<f32>() / e.len().max(1) as f32
    };
    let mut voiced: Vec<(Note, f32)> = notes.iter().map(|n| (*n, presence(n))).collect();
    voiced.retain(|(_, p)| *p > 0.0);
    // Median pitch, weighted by length and by how clearly it is a voice.
    voiced.sort_by_key(|(n, _)| n.midi);
    let weight = |(n, p): &(Note, f32)| (n.end - n.start) * *p as f64;
    let half = voiced.iter().map(weight).sum::<f64>() / 2.0;
    let mut sum = 0.0;
    let middle = voiced.iter().find(|v| {
        sum += weight(v);
        sum >= half
    });
    let Some(middle) = middle.map(|(n, _)| n.midi) else {
        notes.clear();
        return;
    };
    notes.retain(|n| presence(n) > 0.0 && (n.midi - middle).abs() <= 11);
}

/// The note sounding at `t`, or the closest one within `slack` seconds.
pub fn note_at(notes: &[Note], t: f64, slack: f64) -> Option<Note> {
    let i = notes.partition_point(|n| n.end < t - slack);
    notes[i..]
        .iter()
        .take_while(|n| n.start <= t + slack)
        .min_by(|a, b| {
            let gap = |n: &Note| (n.start - t).max(t - n.end).max(0.0);
            gap(a).total_cmp(&gap(b))
        })
        .copied()
}

/// Move `pitch` by whole octaves to sit closest to `target`: singing the tune
/// an octave lower or higher is still singing the tune.
pub fn fold(pitch: f32, target: f32) -> f32 {
    pitch - ((pitch - target) / 12.0).round() * 12.0
}

/// Pitch of the microphone right now, from the last few hundredths of a second.
pub struct LivePitch {
    sr: u32,
    tail: Vec<f32>,
    fresh: usize,
    pub midi: Option<f32>,
}

impl LivePitch {
    pub fn new(sr: u32) -> Self {
        Self {
            sr,
            tail: Vec::new(),
            fresh: 0,
            midi: None,
        }
    }

    pub fn feed(&mut self, samples: &[f32]) {
        let window = self.sr as usize * 6 / 100;
        self.tail.extend_from_slice(samples);
        let extra = self.tail.len().saturating_sub(window);
        self.tail.drain(..extra);
        self.fresh += samples.len();
        if self.fresh < self.sr as usize / 70 || self.tail.len() < window {
            return;
        }
        self.fresh = 0;
        let track = yin(&self.tail, self.sr, YinConfig::default());
        self.midi = track
            .f0
            .iter()
            .rev()
            .flatten()
            .next()
            .map(|&f| hz_to_midi(f));
    }
}

/// A finished recording and how it lines up with the song.
#[derive(Clone)]
pub struct Take {
    pub voice: std::sync::Arc<Vec<f32>>,
    pub voice_sr: u32,
    /// Song time where the backing started.
    pub start: f64,
    /// Song time where it stopped.
    pub end: f64,
    pub speed: f64,
    /// Semitones the backing was moved by.
    pub key: i32,
    /// Seconds of recording before the singer heard `start`.
    pub shift: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineScore {
    pub line: usize,
    /// Share of the melody sung on the right note, 0..100.
    pub score: f32,
    /// Share of the melody where any note was sung, 0..100.
    pub sung: f32,
    /// Average semitones above (+) or below (-) the note, when near it.
    pub lean: f32,
    /// With a harmony part: share of it sung on the lead's notes, 0..100.
    pub slips: f32,
}

/// How the voice got from one note to the next.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MoveKind {
    Clean,
    /// Arrived late.
    Late,
    /// Went past the note first.
    Past,
    /// Slid for a long time.
    Slow,
    /// Never arrived.
    Missed,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Move {
    /// Song time of the new note, and the note.
    pub at: f64,
    pub to: i32,
    /// 0..100.
    pub score: f32,
    pub kind: MoveKind,
}

impl LineScore {
    /// One plain sentence about what to change.
    pub fn advice(&self) -> &'static str {
        if self.sung < 45.0 {
            "Much of this line was silent"
        } else if self.slips > 25.0 {
            "Slipped onto the lead"
        } else if self.score >= 80.0 {
            "On the notes"
        } else if self.lean > 0.35 {
            "A little high"
        } else if self.lean < -0.35 {
            "A little low"
        } else {
            "Notes wander off the tune"
        }
    }
}

impl Take {
    /// The recording's pitch over song time.
    pub fn pitch(&self) -> Vec<Point> {
        let t = yin(&self.voice, self.voice_sr, YinConfig::default());
        let hop = t.hop_secs as f64;
        t.semitones()
            .into_iter()
            .enumerate()
            .filter_map(|(i, p)| {
                // Frames are centred a little after they start.
                let at = i as f64 * hop + 0.015 - self.shift;
                Some((self.start + at * self.speed, p?))
            })
            .filter(|p| p.0 >= self.start - 0.3)
            .collect()
    }

    /// Score each line in `spans` that the take covers completely.
    pub fn score(&self, pitch: &[Point], notes: &[Note], spans: &[(f64, f64)]) -> Vec<LineScore> {
        let slack = TIMING_SLACK * self.speed;
        let mut out = Vec::new();
        for (line, &(a, b)) in spans.iter().enumerate() {
            if a < self.start - 0.05 || b > self.end + 0.3 {
                continue;
            }
            let (mut frames, mut sung, mut hit) = (0, 0, 0.0f32);
            let (mut lean, mut near) = (0.0f32, 0);
            for n in notes.iter().filter(|n| n.start >= a - 0.1 && n.start < b) {
                let target = (n.midi + self.key) as f32;
                let mut t = n.start;
                while t < n.end {
                    frames += 1;
                    t += HOP;
                    let from = pitch.partition_point(|p| p.0 < t - slack);
                    let best = pitch[from..]
                        .iter()
                        .take_while(|p| p.0 <= t + slack)
                        .map(|p| fold(p.1, target) - target)
                        .min_by(|x, y| x.abs().total_cmp(&y.abs()));
                    let Some(off) = best else { continue };
                    sung += 1;
                    hit += (1.0 - (off.abs() - 0.6).max(0.0) / 1.2).max(0.0);
                    if off.abs() < 3.0 {
                        lean += off;
                        near += 1;
                    }
                }
            }
            if frames >= 10 {
                out.push(LineScore {
                    line,
                    score: 100.0 * hit / frames as f32,
                    sung: 100.0 * sung as f32 / frames as f32,
                    lean: lean / near.max(1) as f32,
                    slips: 0.0,
                });
            }
        }
        out
    }

    /// How much of each scored line was sung on the lead's notes instead of
    /// the harmony's, which is the usual mistake.
    pub fn find_slips(
        &self,
        pitch: &[Point],
        notes: &[Note],
        lead: &[Note],
        spans: &[(f64, f64)],
        lines: &mut [LineScore],
    ) {
        for l in lines {
            let (a, b) = spans[l.line];
            let from = pitch.partition_point(|p| p.0 < a);
            let (mut all, mut off) = (0, 0);
            for p in pitch[from..].iter().take_while(|p| p.0 < b) {
                let at = |notes| {
                    let n = note_at(notes, p.0, 0.0)?;
                    let target = (n.midi + self.key) as f32;
                    Some((fold(p.1, target) - target).abs())
                };
                if let (Some(own), Some(other)) = (at(notes), at(lead)) {
                    all += 1;
                    off += (other < 0.7 && own > 1.5) as usize;
                }
            }
            l.slips = 100.0 * off as f32 / all.max(1) as f32;
        }
    }

    /// Judge every move between two notes sung in one breath: does it arrive
    /// in time, without going past the note or sliding for long?
    pub fn moves(&self, pitch: &[Point], notes: &[Note]) -> Vec<Move> {
        // Times are as heard by the singer, so a slowed song allows more.
        let real = |t: f64| t / self.speed;
        let mut out = Vec::new();
        for w in notes.windows(2) {
            let (a, b) = (w[0], w[1]);
            let joined = b.start - a.end < 0.12 && a.midi != b.midi && b.end - b.start > 0.12;
            if !joined || b.start < self.start || b.start > self.end - 0.1 {
                continue;
            }
            let (old, new) = ((a.midi + self.key) as f32, (b.midi + self.key) as f32);
            let up = (new - old).signum();
            let (t0, t1) = (
                a.start.max(b.start - 0.45 * self.speed),
                (b.start + 0.45 * self.speed).min(b.end),
            );
            let i = pitch.partition_point(|p| p.0 < t0);
            let j = pitch.partition_point(|p| p.0 < t1);
            // How far above the new note, in the octave nearest the two.
            let path: Vec<(f64, f32)> = pitch[i..j]
                .iter()
                .map(|p| (p.0, fold(p.1, (old + new) * 0.5) - new))
                .collect();
            // Silent for most of it: that is for the note score.
            if (path.len() as f64) < real(t1 - t0) / HOP * 0.4 {
                continue;
            }
            // There, and still there a moment later.
            let on = |x: f32| x.abs() < 0.6;
            let lands = (0..path.len()).find(|&k| {
                let soon = path[k..]
                    .iter()
                    .take_while(|p| real(p.0 - path[k].0) < 0.06);
                let (n, ok) = soon.fold((0, 0), |(n, ok), p| (n + 1, ok + on(p.1) as usize));
                on(path[k].1) && n >= 3 && ok * 5 >= n * 4
            });
            let Some(k) = lands else {
                out.push(Move {
                    at: b.start,
                    to: b.midi,
                    score: 0.0,
                    kind: MoveKind::Missed,
                });
                continue;
            };
            let late = real(path[k].0 - b.start);
            let left = path[..k]
                .iter()
                .rev()
                .find(|p| (p.1 - (old - new)).abs() < 0.6);
            // Already on the way when we began to look: since then.
            let slide = real(path[k].0 - left.unwrap_or(&path[0]).0);
            // Vibrato swings by half a semitone or so; this is more.
            let past = path[..k].iter().map(|p| p.1 * up).fold(0f32, f32::max);
            let costs = [
                (MoveKind::Late, ((late - 0.1) / 0.25) as f32),
                (MoveKind::Past, (past - 0.8) / 1.5),
                (MoveKind::Slow, ((slide - 0.15) / 0.3) as f32),
            ]
            .map(|(k, c)| (k, c.clamp(0.0, 1.0)));
            let kept: f32 = costs.iter().map(|c| 1.0 - c.1 * 0.8).product();
            let worst = costs.iter().max_by(|x, y| x.1.total_cmp(&y.1));
            out.push(Move {
                at: b.start,
                to: b.midi,
                score: 100.0 * kept,
                kind: match worst {
                    Some((k, c)) if *c > 0.25 => *k,
                    _ => MoveKind::Clean,
                },
            });
        }
        out
    }

    /// Sing `from` to `to` (song time) again: that part of `new` replaces
    /// this one's, faded over 30 ms at each end so the joins can't be heard.
    /// Both must have the same speed. The take grows if it has to.
    pub fn join(&mut self, new: &Take, from: f64, to: f64) {
        let sr = self.voice_sr as f64;
        let voice = std::sync::Arc::make_mut(&mut self.voice);
        if from < self.start {
            // What was recorded before its start was never part of it.
            let lead = ((self.shift * sr).max(0.0) as usize).min(voice.len());
            voice[..lead].fill(0.0);
            let more = ((self.start - from) / self.speed * sr) as usize;
            voice.splice(0..0, std::iter::repeat_n(0.0, more));
            self.start = from;
        }
        self.end = self.end.max(to);
        let last = ((to - self.start) / self.speed + self.shift) * sr;
        voice.resize(voice.len().max(last as usize), 0.0);
        let place = |t: &Take, at: f64| (at - t.start) / t.speed + t.shift;
        let (a, b) = (place(self, from) * sr, place(self, to) * sr);
        let a = a.max(0.0) as usize;
        let b = (b.max(0.0) as usize).min(self.voice.len());
        let first = place(new, from) * new.voice_sr as f64;
        let step = new.voice_sr as f64 / sr;
        let fade = 0.03 * sr;
        let voice = std::sync::Arc::make_mut(&mut self.voice);
        for i in a..b {
            let pos = first + (i - a) as f64 * step;
            let (k, f) = (pos.max(0.0) as usize, pos.max(0.0).fract() as f32);
            let s = |k: usize| new.voice.get(k).copied().unwrap_or(0.0);
            let fresh = s(k) + (s(k + 1) - s(k)) * f;
            let near = (i - a).min(b - 1 - i) as f64;
            let mix = (near / fade).min(1.0) as f32;
            voice[i] = voice[i] * (1.0 - mix) + fresh * mix;
        }
    }

    /// The take over `song`, alone. See [`sum`].
    pub fn mix(&self, song: &AudioBuffer) -> Track {
        let bed = backing(song, self.start, self.end, self.speed, self.key);
        sum(&bed, self.start, &[(self.clone(), 1.0)])
    }
}

/// `song` from `start` to `end` as the singer heard it: at this speed and in
/// this key, in real time. Slow.
pub fn backing(song: &AudioBuffer, start: f64, end: f64, speed: f64, key: i32) -> AudioBuffer {
    let sr = song.sample_rate;
    let (a, b) = (song.secs_to_frame(start), song.secs_to_frame(end));
    let part = song.channels.iter().map(|c| c[a..b].to_vec()).collect();
    let part = AudioBuffer::new(sr, part);
    if (speed - 1.0).abs() < 1e-6 && key == 0 {
        return part;
    }
    let ratio = 2f64.powf(key as f64 / 12.0);
    let part = wsola::stretch(&part, speed / ratio);
    let n = (part.len() as f64 / ratio) as usize;
    let channels = part.channels.iter();
    let channels = channels.map(|c| (0..n).map(|i| between(c, i as f64 * ratio)).collect());
    AudioBuffer::new(sr, channels.collect())
}

/// The sample at `pos`, between two others if need be; silence outside.
fn between(x: &[f32], pos: f64) -> f32 {
    if pos < 0.0 {
        return 0.0;
    }
    let (i, f) = (pos as usize, pos.fract() as f32);
    match (x.get(i), x.get(i + 1)) {
        (Some(p), Some(q)) => p + (q - p) * f,
        _ => 0.0,
    }
}

/// `n` samples of these voices, each this loud, from `start` in the song on.
pub fn alone(sr: u32, n: usize, start: f64, voices: &[(Take, f32)]) -> Vec<f32> {
    let mut alone = vec![0f32; n];
    for (t, volume) in voices.iter().filter(|v| v.1 > 0.0) {
        // Bring it to a steady level whatever the microphone gain is.
        let mut loud: Vec<f32> = t.voice.iter().step_by(17).map(|x| x.abs()).collect();
        loud.sort_by(f32::total_cmp);
        let p98 = loud.get(loud.len() * 98 / 100).copied().unwrap_or(0.0);
        let gain = (0.45 / p98.max(1e-4)).min(12.0) * volume;
        let step = t.voice_sr as f64 / sr as f64;
        let first = (t.shift - (t.start - start) / t.speed) * t.voice_sr as f64;
        // What was recorded before its start is not part of it.
        let from = ((t.start - start) / t.speed * sr as f64).max(0.0) as usize;
        for (i, x) in alone.iter_mut().enumerate().skip(from) {
            *x += between(&t.voice, first + i as f64 * step) * gain;
        }
    }
    alone
}

/// Voices, each this loud, over a [`backing`] that begins at `start`. All were
/// sung at its speed and key. `original` of the result is everything; without
/// the singer it is the voices alone, so the player can switch between them
/// while playing.
pub fn sum(backing: &AudioBuffer, start: f64, voices: &[(Take, f32)]) -> Track {
    let sr = backing.sample_rate;
    let mut alone = alone(sr, backing.len(), start, voices);
    let mut both: Vec<Vec<f32>> = backing
        .channels
        .iter()
        .map(|c| {
            c.iter()
                .zip(&alone)
                .map(|(b, v)| b * SONG_UNDER_VOICES + v)
                .collect()
        })
        .collect();
    // Turned down as a whole when too loud, not cut off at the top.
    let all = both.iter().flatten().chain(&alone);
    let peak = all.fold(1f32, |m, x| m.max(x.abs()));
    for x in both.iter_mut().flatten().chain(&mut alone) {
        *x /= peak;
    }
    Track::new(
        AudioBuffer::new(sr, both),
        Quiet::Other(AudioBuffer::mono(sr, alone)),
    )
}

/// Save as 16-bit WAV.
pub fn write_wav(path: &Path, buf: &AudioBuffer) -> Result<()> {
    let ch = buf.num_channels();
    let bytes = (buf.len() * ch * 2) as u32;
    let mut out = Vec::with_capacity(44 + bytes as usize);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend((ch as u16).to_le_bytes());
    out.extend(buf.sample_rate.to_le_bytes());
    out.extend((buf.sample_rate * ch as u32 * 2).to_le_bytes());
    out.extend((ch as u16 * 2).to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    for i in 0..buf.len() {
        for c in &buf.channels {
            out.extend(((c[i].clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
        }
    }
    std::fs::write(path, out)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    /// Sine voice: (midi, secs) in sequence.
    fn voice(notes: &[(f32, f64)], sr: u32) -> Vec<f32> {
        let mut ph = 0.0f64;
        let mut out = Vec::new();
        for &(m, d) in notes {
            let f = 440.0 * 2f64.powf((m as f64 - 69.0) / 12.0);
            for _ in 0..(d * sr as f64) as usize {
                ph += std::f64::consts::TAU * f / sr as f64;
                out.push((ph.sin() * 0.4 + (2.0 * ph).sin() * 0.15) as f32);
            }
        }
        out
    }

    fn take(v: Vec<f32>, sr: u32, shift: f64, speed: f64) -> Take {
        Take {
            voice: Arc::new(v),
            voice_sr: sr,
            start: 0.0,
            end: 4.0,
            speed,
            key: 0,
            shift,
        }
    }

    const TUNE: [(f32, f64); 4] = [(60.0, 1.0), (64.0, 1.0), (67.0, 1.0), (62.0, 1.0)];
    const LINES: [(f64, f64); 2] = [(0.0, 2.0), (2.0, 4.0)];

    #[test]
    fn melody_becomes_notes() {
        let n = melody(&voice(&TUNE, 44100), 44100, &[1.0; 400]);
        let midi: Vec<i32> = n.iter().map(|n| n.midi).collect();
        assert_eq!(midi, [60, 64, 67, 62]);
        assert!((n[1].start - 1.0).abs() < 0.08, "{:?}", n[1]);
        assert_eq!(note_at(&n, 1.5, 0.0).unwrap().midi, 64);
    }

    #[test]
    fn right_notes_score_high_in_any_octave_and_wrong_ones_low() {
        let notes = melody(&voice(&TUNE, 44100), 44100, &[1.0; 400]);
        let run = |t: &Take| t.score(&t.pitch(), &notes, &LINES);
        // An octave down, with half a second recorded before the song began.
        let mut v = vec![0.0; 24_000];
        v.extend(voice(&TUNE.map(|(m, d)| (m - 12.0, d)), 48_000));
        let good = run(&take(v, 48_000, 0.5, 1.0));
        assert!(good.iter().all(|l| l.score > 90.0), "{good:?}");
        // Second line three semitones out.
        let mut wrong = TUNE;
        wrong[2].0 += 3.0;
        wrong[3].0 += 3.0;
        let r = run(&take(voice(&wrong, 48_000), 48_000, 0.0, 1.0));
        assert!(r[0].score > 90.0 && r[1].score < 20.0, "{r:?}");
        // Slightly flat throughout is named as such.
        let flat = run(&take(
            voice(&TUNE.map(|(m, d)| (m - 1.2, d)), 48_000),
            48_000,
            0.0,
            1.0,
        ));
        assert_eq!(flat[0].advice(), "A little low", "{flat:?}");
        let quiet = run(&take(vec![0.0; 192_000], 48_000, 0.0, 1.0));
        assert_eq!(quiet[0].score, 0.0);
    }

    #[test]
    fn a_line_sung_again_replaces_only_that_line() {
        let notes = melody(&voice(&TUNE, 44100), 44100, &[1.0; 400]);
        // The second line is three semitones out.
        let mut wrong = TUNE;
        wrong[2].0 += 3.0;
        wrong[3].0 += 3.0;
        let mut t = take(voice(&wrong, 48_000), 48_000, 0.0, 1.0);
        let old = t.clone();
        // Sung again from a second before it, on another microphone that
        // started half a second early.
        let mut v = vec![0.0; 22_050];
        v.extend(voice(&TUNE[1..], 44_100));
        let again = Take {
            start: 1.0,
            ..take(v, 44_100, 0.5, 1.0)
        };
        t.join(&again, 2.0, 4.0);
        let r = t.score(&t.pitch(), &notes, &LINES);
        assert!(r.iter().all(|l| l.score > 90.0), "{r:?}");
        assert_eq!(t.voice[..96_000], old.voice[..96_000]);
        assert_eq!(t.voice.len(), old.voice.len());
        // No click where they meet.
        let jump = |x: &[f32]| {
            x.windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0, f32::max)
        };
        let (joined, whole) = (jump(&t.voice), jump(&old.voice));
        assert!(joined < 1.05 * whole, "{joined} {whole}");
    }

    #[test]
    fn half_speed_take_still_lines_up() {
        let notes = melody(&voice(&TUNE, 44100), 44100, &[1.0; 400]);
        let t = take(
            voice(&TUNE.map(|(m, d)| (m, d * 2.0)), 48_000),
            48_000,
            0.0,
            0.5,
        );
        assert!(t
            .score(&t.pitch(), &notes, &LINES)
            .iter()
            .all(|l| l.score > 90.0));
        let backing = AudioBuffer::new(44100, vec![vec![0.0; 44100 * 4]; 2]);
        let m = t.mix(&backing);
        assert!((m.original.duration_secs() - 8.0).abs() < 0.05);
        let Quiet::Other(alone) = &m.quiet else {
            panic!()
        };
        assert!(alone.channels[0].iter().any(|x| x.abs() > 0.3));
    }

    /// Sung on from a line, past the end of the old take, and from before it.
    #[test]
    fn a_take_grows() {
        let sr = 8000;
        let level = |v: f32, start: f64, end: f64, shift: f64| {
            let n = (((end - start) / 0.5 + shift) * sr as f64) as usize;
            let mut t = take(vec![v; n], sr, shift, 0.5);
            (t.start, t.end) = (start, end);
            t
        };
        let mut t = level(0.1, 1.0, 2.0, 0.2);
        t.join(&level(0.5, 1.2, 3.0, 0.4), 1.5, 3.0);
        t.join(&level(0.3, 0.2, 0.8, 0.0), 0.5, 0.8);
        assert_eq!((t.start, t.end), (0.5, 3.0));
        let at = |s: f64| t.voice[(((s - t.start) / t.speed + t.shift) * sr as f64) as usize];
        let heard = [0.6, 0.9, 1.3, 1.7, 2.9].map(at);
        for (x, want) in heard.into_iter().zip([0.3, 0.0, 0.1, 0.5, 0.5]) {
            assert!((x - want).abs() < 0.01, "{heard:?}");
        }
    }

    /// Voices that begin at different places, all heard where they were sung.
    #[test]
    fn several_voices_line_up() {
        let sr = 8000u32;
        // A click one second into the song, for each.
        let click = |start: f64, shift: f64| {
            let mut x = vec![0f32; sr as usize * 3];
            x[((1.0 - start) / 0.5 * sr as f64 + shift * sr as f64) as usize] = 0.04;
            let mut t = take(x, sr, shift, 0.5);
            (t.start, t.end) = (start, start + 1.0);
            t
        };
        let voices = [(click(0.5, 0.1), 1.0), (click(0.25, 0.0), 1.0)];
        let song = AudioBuffer::new(sr, vec![vec![0.0; sr as usize * 4]; 2]);
        let bed = backing(&song, 0.25, 1.5, 0.5, 0);
        assert!((bed.duration_secs() - 2.5).abs() < 0.05);
        let heard = |voices: &[(Take, f32)]| {
            let m = sum(&bed, 0.25, voices);
            let x = m.original.channels[0].clone();
            let loud = |i: &usize| x[*i].abs() > 0.05;
            ((0..x.len()).filter(loud).collect::<Vec<_>>(), x)
        };
        let (at, x) = heard(&voices);
        assert!(
            at.iter().all(|i| i.abs_diff(sr as usize * 3 / 2) < 3),
            "{at:?}"
        );
        assert!(!at.is_empty() && x.iter().all(|v| v.abs() <= 1.0));
        let (one, _) = heard(&[voices[0].clone(), (voices[1].0.clone(), 0.0)]);
        assert!(!one.is_empty(), "the other is only muted");
        assert!(heard(&[(voices[0].0.clone(), 0.0)]).0.is_empty());
    }

    /// Moves from C4 to E4 in different ways.
    #[test]
    fn moves_are_judged() {
        let note = |start: f64, end, midi| Note { start, end, midi };
        let notes = [note(1.0, 2.0, 60), note(2.0, 3.0, 64)];
        // The pitch at `t`, sung through the whole recorder and pitch finder.
        let judge = |speed: f64, sing: &dyn Fn(f64) -> f64| {
            let sr = 16_000;
            let mut turn = 0.0;
            let voice = (0..(4.0 / speed * sr as f64) as usize).map(|i| {
                let midi = sing(i as f64 / sr as f64 * speed);
                turn += 440.0 * 2f64.powf((midi - 69.0) / 12.0) / sr as f64;
                let w = turn * std::f64::consts::TAU;
                (0.4 * w.sin() + 0.2 * (2.0 * w).sin()) as f32
            });
            let take = Take {
                voice: std::sync::Arc::new(voice.collect()),
                voice_sr: sr,
                start: 0.0,
                end: 4.0,
                speed,
                key: 0,
                shift: 0.0,
            };
            let m = take.moves(&take.pitch(), &notes);
            assert_eq!(m.len(), 1);
            m[0]
        };
        // A slide from 60 to 64 between two times.
        let slide = |a: f64, b: f64| move |t: f64| 60.0 + 4.0 * ((t - a) / (b - a)).clamp(0.0, 1.0);
        for speed in [1.0, 0.7] {
            let m = judge(speed, &slide(1.97, 2.03));
            assert!(m.kind == MoveKind::Clean && m.score > 90.0, "{m:?}");
            // An octave lower is the same tune.
            let m = judge(speed, &|t| slide(1.97, 2.03)(t) - 12.0);
            assert_eq!(m.kind, MoveKind::Clean);
        }
        let shake = |t: f64| slide(1.97, 2.03)(t) + 0.4 * (t * 6.0 * 6.28).sin();
        assert_eq!(judge(1.0, &shake).kind, MoveKind::Clean);
        assert_eq!(judge(1.0, &slide(2.24, 2.28)).kind, MoveKind::Late);
        assert_eq!(judge(1.0, &slide(1.7, 2.1)).kind, MoveKind::Slow);
        assert_eq!(judge(1.0, &|_| 60.0).kind, MoveKind::Missed);
        let past = |t: f64| {
            if (2.0..2.1).contains(&t) {
                66.5
            } else {
                slide(1.99, 2.0)(t)
            }
        };
        assert_eq!(judge(1.0, &past).kind, MoveKind::Past);
    }

    #[test]
    fn slipping_onto_the_lead_is_noticed() {
        let lead: Vec<Note> = (0..8)
            .map(|i| Note {
                start: i as f64 * 0.5,
                end: i as f64 * 0.5 + 0.45,
                midi: 60 + i % 3,
            })
            .collect();
        let part: Vec<Note> = lead
            .iter()
            .map(|n| Note {
                midi: n.midi + 4,
                ..*n
            })
            .collect();
        let take = Take {
            voice: Default::default(),
            voice_sr: 16_000,
            start: 0.0,
            end: 4.0,
            speed: 1.0,
            key: 2,
            shift: 0.0,
        };
        let spans = [(0.0, 2.0), (2.0, 4.0)];
        // The part in the first line, the lead in the second.
        let pitch: Vec<Point> = (0..400)
            .filter_map(|i| {
                let t = i as f64 * 0.01;
                let own = if t < 2.0 { &part } else { &lead };
                Some((t, note_at(own, t, 0.0)?.midi as f32 + 2.1))
            })
            .collect();
        let mut lines = take.score(&pitch, &part, &spans);
        take.find_slips(&pitch, &part, &lead, &spans, &mut lines);
        assert!(lines[0].score > 90.0 && lines[0].slips < 5.0, "{lines:?}");
        assert!(lines[1].score < 30.0 && lines[1].slips > 90.0, "{lines:?}");
        assert_eq!(lines[1].advice(), "Slipped onto the lead");
    }

    #[test]
    fn live_pitch_follows_the_voice() {
        let mut p = LivePitch::new(48_000);
        for c in voice(&[(60.0, 0.3), (67.0, 0.3)], 48_000).chunks(800) {
            p.feed(c);
        }
        assert!((p.midi.unwrap() - 67.0).abs() < 0.2);
        for c in vec![0.0f32; 9600].chunks(800) {
            p.feed(c);
        }
        assert_eq!(p.midi, None);
    }
}
