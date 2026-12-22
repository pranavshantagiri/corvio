//! Material for the guided coach: when each word starts, which note it is
//! sung on, and how well an attempt kept the rhythm.
//!
//! Most synced lyrics only time whole lines. Word times are then *estimated*:
//! the sung part of the line is shared out by syllable count (the last word
//! gets extra, because phrases usually end on a held note) and each guess is
//! snapped to the nearest rise in the vocal-presence envelope.

use crate::dsp::vad::rms_db;
use crate::dsp::yin::{yin, YinConfig};
use crate::lyrics::align::RATE;
use crate::lyrics::lrc::LyricLine;
use crate::lyrics::words::{self, Voice};
use crate::practice::score::AttemptScore;

/// What the singer is asked to do in one step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Say the words in time; pitch is ignored.
    Rhythm,
    /// Sing the words in time on any single comfortable note.
    OneNote,
    /// Sing the real melody.
    Melody,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WordTick {
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// True when the time is a guess rather than taken from the lyrics.
    pub estimated: bool,
    /// Nearest MIDI note, only when the melody was tracked clearly.
    pub note: Option<i32>,
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF | 0x3400..=0x4DBF | 0x4E00..=0x9FFF)
}

/// Pieces of a line that get their own tick: words, or single characters in
/// scripts written without spaces.
pub fn pieces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for w in text.split_whitespace() {
        if w.chars().any(is_cjk) {
            out.extend(w.chars().filter(|c| c.is_alphanumeric()).map(String::from));
        } else if w.chars().any(char::is_alphanumeric) {
            out.push(w.to_string());
        }
    }
    out
}

/// Rough syllable count: vowel groups, minus a silent final "e".
pub fn syllables(word: &str) -> usize {
    let w: Vec<char> = word
        .to_lowercase()
        .chars()
        .filter(|c| c.is_alphabetic())
        .collect();
    let vowel = |c: char| "aeiouyáàâäãéèêëíìîïóòôöõúùûüœæ".contains(c);
    let mut n = 0;
    let mut prev = false;
    for &c in &w {
        let v = vowel(c);
        if v && !prev {
            n += 1;
        }
        prev = v;
    }
    let silent_e = w.len() > 2
        && w[w.len() - 1] == 'e'
        && !vowel(w[w.len() - 2])
        && !(w[w.len() - 2] == 'l' && !vowel(w[w.len() - 3]));
    if silent_e && n > 1 {
        n -= 1;
    }
    n.max(1)
}

/// Time every word of `line`. `envelope` is `align::vocal_envelope`.
pub fn word_ticks(line: &LyricLine, envelope: &[f32]) -> Vec<WordTick> {
    let (Some(start), Some(end)) = (line.start, line.end) else {
        return Vec::new();
    };
    let tick = |start: f64, text: String, estimated: bool| WordTick {
        start,
        end,
        text,
        estimated,
        note: None,
    };
    let mut out: Vec<WordTick> = if line.words.is_empty() {
        let words = pieces(&line.text);
        let times = estimate(&words, start, end, envelope);
        words
            .into_iter()
            .zip(times)
            .map(|(w, t)| tick(t, w, true))
            .collect()
    } else {
        line.words
            .iter()
            .filter(|w| !w.text.trim().is_empty())
            .map(|w| tick(w.start, w.text.trim().to_string(), false))
            .collect()
    };
    for i in 1..out.len() {
        out[i - 1].end = out[i].start;
    }
    out
}

/// Time every word of a song, line by line, from the recording itself. Takes
/// about a second, so run it in the background; `word_ticks` is the quick
/// guess to show until then. Times that came with the lyrics are kept.
pub fn find_words(lyrics: &[LyricLine], voice: &Voice) -> Vec<Vec<WordTick>> {
    let lines: Vec<words::Line> = lyrics
        .iter()
        .map(|l| {
            let timed = l.start.is_some() && l.end.is_some() && l.words.is_empty();
            words::Line {
                start: l.start.unwrap_or(0.0),
                end: l.end.unwrap_or(0.0),
                words: if timed { pieces(&l.text) } else { Vec::new() },
            }
        })
        .collect();
    let found = words::find(&lines, voice, &words::Tuning::default());
    let each = lyrics.iter().zip(lines).zip(found);
    each.map(|((l, line), found)| {
        if line.words.is_empty() {
            return word_ticks(l, &[]);
        }
        let own = line.words.into_iter().zip(found);
        own.map(|(text, f)| WordTick {
            start: f.start,
            end: f.end.max(f.start + 0.05),
            text,
            estimated: true,
            note: None,
        })
        .collect()
    })
    .collect()
}

fn estimate(words: &[String], start: f64, end: f64, env: &[f32]) -> Vec<f64> {
    if words.is_empty() {
        return Vec::new();
    }
    let at = |t: f64| (t.max(0.0) * RATE) as usize;
    let mut weights: Vec<f64> = words.iter().map(|w| syllables(w) as f64).collect();
    let syl: f64 = weights.iter().sum();
    *weights.last_mut().unwrap() += 0.5;
    let total: f64 = weights.iter().sum();

    // The singing usually stops before the next line starts.
    let last_active = (at(start)..at(end).min(env.len()))
        .rev()
        .find(|&i| env[i] > 0.0)
        .map_or(end, |i| i as f64 / RATE);
    let shortest = (0.18 * syl).min(end - start);
    let sung = (last_active - start).clamp(shortest, end - start);

    let rise = |i: usize| -> f32 {
        if i < 3 || i + 3 >= env.len() {
            return 0.0;
        }
        env[i + 3] - env[i - 3]
    };
    let mut out = Vec::with_capacity(words.len());
    let mut left = total;
    let mut prev = start;
    out.push(start);
    for w in &weights[..weights.len() - 1] {
        // Share out what is left after the previous word, so that one snapped
        // tick also corrects the guesses that follow it.
        let guess = prev + w / left * (start + sung - prev).max(0.0);
        left -= w;
        let reach = (0.45 * sung / total).min(0.22);
        let best = (at(guess - reach)..=at(guess + reach))
            .map(|i| (i, rise(i)))
            .fold((0, 0.5f32), |b, c| if c.1 > b.1 { c } else { b });
        let t = if best.0 > 0 {
            best.0 as f64 / RATE
        } else {
            guess
        };
        prev = t.max(prev + 0.06).min(end);
        out.push(prev);
    }
    out
}

/// Fill in the note of each word from the scoring reference. A word gets a
/// note only if most of it is voiced and the pitch sits still.
pub fn add_notes(words: &mut [WordTick], guide: &[f32], sr: u32) {
    let (Some(first), Some(last)) = (words.first(), words.last()) else {
        return;
    };
    let t0 = first.start;
    let a = ((t0 * sr as f64) as usize).min(guide.len());
    let b = ((last.end * sr as f64) as usize).clamp(a, guide.len());
    let track = yin(
        &guide[a..b],
        sr,
        YinConfig {
            threshold: 0.3,
            ..YinConfig::default()
        },
    );
    let curve = track.semitones();
    let hop = track.hop_secs as f64;
    for w in words {
        let i = (((w.start - t0) / hop) as usize).min(curve.len());
        // A long gap after the word says nothing about its note.
        let len = (w.end - w.start).min(0.6);
        let j = (i + (len / hop) as usize).min(curve.len());
        let mut v: Vec<f32> = curve[i..j].iter().flatten().copied().collect();
        if v.len() < 6 || v.len() * 2 < j - i {
            continue;
        }
        v.sort_by(f32::total_cmp);
        let m = v[v.len() / 2];
        let near = v.iter().filter(|x| (*x - m).abs() < 0.8).count();
        if near * 10 >= v.len() * 6 {
            w.note = Some(m.round() as i32);
        }
    }
}

/// "A4" for 69.
pub fn note_name(midi: i32) -> String {
    const N: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    format!(
        "{}{}",
        N[midi.rem_euclid(12) as usize],
        midi.div_euclid(12) - 1
    )
}

/// Times (seconds) where a new sound starts: a quick jump in level.
pub fn onsets(x: &[f32], sr: u32) -> Vec<f64> {
    let hop = (sr as usize / 100).max(1);
    let db: Vec<f32> = x.chunks_exact(hop).map(rms_db).collect();
    if db.len() < 8 {
        return Vec::new();
    }
    let peak = db.iter().copied().fold(f32::MIN, f32::max);
    let gate = (peak - 30.0).max(-55.0);
    let jump = |i: usize| {
        db[i]
            - db[i.saturating_sub(4)..i]
                .iter()
                .copied()
                .fold(f32::MAX, f32::min)
    };
    let mut out: Vec<f64> = Vec::new();
    let mut i = 1;
    while i < db.len() {
        if db[i] > gate && jump(i) > 5.0 {
            out.push(i as f64 / 100.0);
            i += 10; // nobody sings more than ten words a second
        } else {
            i += 1;
        }
    }
    out
}

#[derive(Debug, Clone, PartialEq)]
pub struct Timing {
    /// 0..100
    pub score: f32,
    /// How late (+) or early (-) the attempt was overall, in seconds. This
    /// includes the delay of the sound card, typically around 0.1 s.
    pub offset: f64,
}

/// Compare the attempt with the ticks. `user` starts `lead` real seconds
/// before the line does and is sung at `speed`.
pub fn score_timing(words: &[WordTick], user: &[f32], sr: u32, lead: f64, speed: f64) -> Timing {
    let found = onsets(user, sr);
    if words.is_empty() || found.is_empty() {
        return Timing {
            score: 0.0,
            offset: 0.0,
        };
    }
    let t0 = words[0].start;
    // Estimated ticks can be off themselves, so judge them more gently.
    let tol = if words.iter().any(|w| w.estimated) {
        0.30
    } else {
        0.20
    };
    let credit = |offset: f64| -> f64 {
        words
            .iter()
            .map(|w| {
                let t = lead + (w.start - t0) / speed + offset;
                let d = found.iter().map(|o| (o - t).abs()).fold(f64::MAX, f64::min);
                // Full marks inside half the tolerance, then a linear drop.
                (2.0 * (1.0 - d / tol)).clamp(0.0, 1.0)
            })
            .sum::<f64>()
            / words.len() as f64
    };
    let (mut offset, mut best) = (0.0, f64::MIN);
    for k in -30..=50 {
        let o = k as f64 / 100.0;
        // Prefer the smallest shift that explains the attempt.
        let c = credit(o) - 0.1 * o.abs();
        if c > best {
            (offset, best) = (o, c);
        }
    }
    // Words that run together have no onset of their own, so 80% is full marks.
    let mut score = (credit(offset) / 0.8).min(1.0);
    // Making noise all the time would hit every tick; don't reward it.
    let expected: usize = words.iter().map(|w| syllables(&w.text)).sum();
    let limit = expected as f64 * 1.4 + 2.0;
    if found.len() as f64 > limit {
        score *= limit / found.len() as f64;
    }
    Timing {
        score: score as f32 * 100.0,
        offset,
    }
}

fn timing_tip(t: &Timing) -> Option<&'static str> {
    if t.offset > 0.28 {
        Some("Late")
    } else if t.offset < -0.12 {
        Some("Early")
    } else {
        None
    }
}

/// Score the "say it in rhythm" and "one note" steps.
pub fn score_step(
    focus: Focus,
    words: &[WordTick],
    user: &[f32],
    sr: u32,
    lead: f64,
    speed: f64,
) -> AttemptScore {
    let timing = score_timing(words, user, sr, lead, speed);
    let track = yin(user, sr, YinConfig::default());
    let user_curve = track.semitones();
    let mut voiced: Vec<f32> = user_curve.iter().flatten().copied().collect();
    let mut out = AttemptScore {
        total: timing.score,
        pitch: 0.0,
        coverage: 0.0,
        mean_error_semitones: 0.0,
        octave_shift: 0,
        hop_secs: track.hop_secs,
        ref_curve: Vec::new(),
        user_curve: Vec::new(),
        message: String::new(),
        rhythm: Some(timing.score),
    };
    if onsets(user, sr).is_empty() {
        out.message = "No voice heard".into();
        return out;
    }
    let mut steady = 100.0;
    if focus == Focus::OneNote {
        if voiced.len() < 25 {
            out.total = 0.0;
            out.message = "Spoken, not sung".into();
            return out;
        }
        voiced.sort_by(f32::total_cmp);
        let m = voiced[voiced.len() / 2];
        let near = voiced.iter().filter(|v| (*v - m).abs() <= 1.0).count();
        // Slides in and out of a note are normal: 80% steady is full marks.
        steady = (near as f32 / voiced.len() as f32 / 0.8).min(1.0) * 100.0;
        out.pitch = steady;
        out.total = 0.5 * steady + 0.5 * timing.score;
        out.ref_curve = vec![Some(m); user_curve.len()];
        out.user_curve = user_curve;
    }
    out.message = match timing_tip(&timing) {
        Some(tip) => tip.into(),
        None if steady < 65.0 => "Note not steady".into(),
        None if timing.score < 65.0 => "Words off their marks".into(),
        None => "In time".into(),
    };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(text: &str, start: f64, end: f64) -> LyricLine {
        LyricLine {
            start: Some(start),
            end: Some(end),
            ..LyricLine::unsynced(text)
        }
    }

    /// Tone bursts at `times`, each `len` long.
    fn sing(times: &[f64], len: f64, hz: &[f32], secs: f64) -> Vec<f32> {
        let sr = 16000.0;
        let mut x = vec![0.0f32; (secs * sr) as usize];
        for (k, &t) in times.iter().enumerate() {
            let f = hz[k % hz.len()] as f64;
            for i in 0..(len * sr) as usize {
                if let Some(v) = x.get_mut((t * sr) as usize + i) {
                    *v = 0.3 * (i as f64 / sr * f * std::f64::consts::TAU).sin() as f32;
                }
            }
        }
        x
    }

    #[test]
    fn counts_syllables() {
        for (w, n) in [
            ("time", 1),
            ("alive", 2),
            ("pouring", 2),
            ("little", 2),
            ("the", 1),
        ] {
            assert_eq!(syllables(w), n, "{w}");
        }
    }

    #[test]
    fn uses_word_times_from_the_lyrics() {
        let l = crate::lyrics::lrc::parse("[00:01.00]<00:01.00>one <00:01.50>two\n[00:03.00]x");
        let t = word_ticks(&l.lines[0], &[]);
        assert_eq!((t[0].start, t[0].end), (1.0, 1.5));
        assert_eq!((t[1].start, t[1].end), (1.5, 3.0));
        assert!(!t[0].estimated);
    }

    #[test]
    fn estimated_ticks_snap_to_the_voice() {
        // Four words at 0.6 s spacing from 1.0 s, with gaps between them.
        let mut env = vec![-1.0f32; 600];
        for k in 0..4 {
            let s = 100 + k * 60;
            env[s..s + 45].fill(1.0);
        }
        let t = word_ticks(&line("one two three four", 1.0, 5.0), &env);
        for (k, w) in t.iter().enumerate() {
            let truth = 1.0 + 0.6 * k as f64;
            assert!((w.start - truth).abs() < 0.08, "{} at {}", w.text, w.start);
            assert!(w.estimated);
        }
    }

    #[test]
    fn ticks_stay_ordered_without_any_audio() {
        let t = word_ticks(&line("a b c d e f g h", 1.0, 1.4), &[]);
        assert_eq!(t.len(), 8);
        assert!(t.windows(2).all(|w| w[0].start <= w[1].start));
        assert!(t.iter().all(|w| w.start <= 1.4));
        assert!(word_ticks(&line("...", 1.0, 2.0), &[]).is_empty());
    }

    #[test]
    fn names_notes() {
        assert_eq!(note_name(69), "A4");
        assert_eq!(note_name(60), "C4");
        let x = sing(&[0.0, 0.5], 0.45, &[440.0, 293.66], 1.0);
        let mut w = word_ticks(&line("la la", 0.0, 1.0), &[]);
        w[1].start = 0.5;
        w[0].end = 0.5;
        add_notes(&mut w, &x, 16000);
        assert_eq!((w[0].note, w[1].note), (Some(69), Some(62)));
    }

    fn ticks() -> Vec<WordTick> {
        let mut t = word_ticks(&line("one two three four", 10.0, 13.0), &[]);
        for (k, w) in t.iter_mut().enumerate() {
            w.start = 10.0 + 0.6 * k as f64;
            w.estimated = false;
        }
        t
    }

    #[test]
    fn rhythm_rewards_timing_not_noise() {
        let t = ticks();
        // Half speed, one second of lead-in, 0.1 s of sound card delay.
        let good = sing(&[1.1, 2.3, 3.5, 4.7], 0.4, &[200.0], 7.0);
        let g = score_timing(&t, &good, 16000, 1.0, 0.5);
        assert!(g.score > 90.0, "{g:?}");
        assert!((g.offset - 0.1).abs() < 0.12, "{g:?}");
        // Rushed: all four words crammed into the start.
        let rushed = sing(&[1.1, 1.4, 1.7, 2.0], 0.2, &[200.0], 7.0);
        assert!(score_timing(&t, &rushed, 16000, 1.0, 0.5).score < 65.0);
        // Constant tapping hits every tick but must not pass.
        let taps: Vec<f64> = (0..45).map(|k| k as f64 * 0.15).collect();
        let n = score_timing(&t, &sing(&taps, 0.06, &[200.0], 7.0), 16000, 1.0, 0.5);
        assert!(n.score < 65.0, "{n:?}");
        assert_eq!(score_timing(&t, &[0.0; 16000], 16000, 1.0, 0.5).score, 0.0);
    }

    #[test]
    fn one_note_step_wants_a_steady_note() {
        let t = ticks();
        let at = [1.1, 2.3, 3.5, 4.7];
        let step = |hz: &[f32]| {
            score_step(
                Focus::OneNote,
                &t,
                &sing(&at, 0.6, hz, 7.0),
                16000,
                1.0,
                0.5,
            )
        };
        assert!(step(&[220.0]).total > 90.0);
        let wandering = step(&[220.0, 262.0, 330.0, 392.0]);
        assert!(wandering.pitch < 65.0, "{}", wandering.pitch);
        assert!(wandering.message.contains("steady"));
    }
}
