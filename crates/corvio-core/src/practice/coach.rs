//! Material for the guided coach: when each word starts, which note it is
//! sung on, and how well an attempt kept time.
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

/// The two exercises. They are never mixed: each judges one thing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// Say or sing each word at its moment, for as long as it lasts. Pitch is
    /// ignored.
    Timing,
    /// Sing the right notes, in any octave. Small timing errors are ignored.
    Tune,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WordTick {
    pub start: f64,
    pub end: f64,
    pub text: String,
    /// True when the time is a guess rather than taken from the lyrics.
    pub estimated: bool,
    /// How much a guessed time can be trusted, 0 to 1. Of the words above
    /// 0.9, nine in ten are within 0.3 s; below 0.5, half are.
    pub sure: f32,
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
        sure: if estimated { 0.0 } else { 1.0 },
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
    let own = line.words.iter().filter(|w| !w.text.trim().is_empty());
    for (o, w) in out.iter_mut().zip(own) {
        o.end = w.end.map_or(o.end, |e| e.min(o.end).max(o.start));
    }
    out
}

/// Time every word of a song, line by line, from the recording itself. Takes
/// about a second, so run it in the background; `word_ticks` is the quick
/// guess to show until then. Times that came with the lyrics are kept.
pub fn find_words(lyrics: &[LyricLine], voice: &Voice) -> Vec<Vec<WordTick>> {
    let guess = lyrics
        .iter()
        .any(|l| l.start.is_some() && l.words.is_empty());
    let lines: Vec<words::Line> = lyrics
        .iter()
        .map(|l| {
            // Lines with word times of their own are still something to
            // learn the singer's sounds from.
            let timed = guess && l.start.is_some() && l.end.is_some();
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
        if line.words.is_empty() || !l.words.is_empty() {
            let mut own = word_ticks(l, &[]);
            // Word times say when a word starts. The last one would seem to
            // last until the next line.
            let open = l.words.last().is_some_and(|w| w.end.is_none());
            if let Some(w) = own.last_mut().filter(|_| open) {
                w.end = words::release(w.start, w.end, voice);
            }
            return own;
        }
        let own = line.words.into_iter().zip(found);
        own.map(|(text, f)| WordTick {
            start: f.start,
            end: f.end.max(f.start + 0.05),
            text,
            estimated: true,
            sure: f.sure,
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
    /// 0..100, from starts and lengths together.
    pub score: f32,
    /// How well words started on time, 0..100.
    pub starts: f32,
    /// How well long words were held and let go, 0..100. None without any.
    pub lengths: Option<f32>,
    /// Long words were mostly cut short (-1), sung into the rest after them
    /// (1), or neither (0).
    pub held: i32,
    /// How late (+) or early (-) the attempt was overall, in seconds. This
    /// includes the delay of the sound card, typically around 0.1 s.
    pub offset: f64,
    /// 0..1 for each word.
    pub words: Vec<f32>,
    /// Where the singer made sound, in song time.
    pub sung: Vec<(f64, f64)>,
}

/// Hundredths of a second in which there is a voice. Gaps shorter than
/// 0.08 s are part of a word: a "t" closes the mouth.
fn sounding(x: &[f32], sr: u32) -> Vec<bool> {
    let hop = (sr as usize / 100).max(1);
    let db: Vec<f32> = x.chunks_exact(hop).map(rms_db).collect();
    let peak = db.iter().copied().fold(f32::MIN, f32::max);
    let gate = (peak - 26.0).max(-55.0);
    let mut on: Vec<bool> = db.iter().map(|d| *d > gate).collect();
    let mut last = None;
    for i in 0..on.len() {
        if on[i] {
            if let Some(l) = last.filter(|l| i - l <= 8) {
                on[l..i].fill(true);
            }
            last = Some(i);
        }
    }
    on
}

/// A word this long (in real seconds) has a length worth judging. Shorter
/// ones are over before a listener could tell.
const LONG: f64 = 0.45;

/// Compare the attempt with the ticks. `user` starts `lead` real seconds
/// before the line does and is sung at `speed`.
pub fn score_timing(words: &[WordTick], user: &[f32], sr: u32, lead: f64, speed: f64) -> Timing {
    let found = onsets(user, sr);
    let mut out = Timing {
        score: 0.0,
        starts: 0.0,
        lengths: None,
        held: 0,
        offset: 0.0,
        words: vec![0.0; words.len()],
        sung: Vec::new(),
    };
    if words.is_empty() || found.is_empty() {
        return out;
    }
    let t0 = words[0].start;
    // Full marks within `near` of the tick, none beyond `far`. Estimated ticks
    // can be off themselves, so judge them more gently.
    let (near, far) = if words.iter().any(|w| w.estimated) {
        (0.13, 0.30)
    } else {
        (0.07, 0.17)
    };
    // Real seconds into the attempt.
    let at = |t: f64| lead + (t - t0) / speed;
    let worth = |d: f64| ((far - d) / (far - near)).clamp(0.0, 1.0);
    // A sound counts for one word only, or noise would do for all of them.
    let place = |offset: f64| -> Vec<f64> {
        let mut free = 0;
        let mut marks = Vec::with_capacity(words.len());
        for (i, w) in words.iter().enumerate() {
            let t = at(w.start) + offset;
            let next = words.get(i + 1).map(|n| at(n.start) + offset);
            // The closest sound that is not closer to the next word.
            let best = (free..found.len())
                .take_while(|&k| found[k] < t + far)
                .filter(|&k| next.is_none_or(|n| (found[k] - t).abs() <= (found[k] - n).abs()))
                .min_by(|&a, &b| (found[a] - t).abs().total_cmp(&(found[b] - t).abs()));
            marks.push(best.map_or(0.0, |k| {
                free = k + 1;
                worth((found[k] - t).abs())
            }));
        }
        marks
    };
    let (mut offset, mut best) = (0.0, f64::MIN);
    for k in -30..=50 {
        let o = k as f64 / 100.0;
        // Prefer the smallest shift that explains the attempt.
        let c = place(o).iter().sum::<f64>() / words.len() as f64 - 0.3 * o.abs();
        if c > best {
            (offset, best) = (o, c);
        }
    }
    out.offset = offset;
    let mut marks = place(offset);

    let on = sounding(user, sr);
    let share = |a: f64, b: f64| -> f64 {
        let i = |t: f64| ((t.max(0.0) * 100.0) as usize).min(on.len());
        let part = &on[i(a)..i(b).max(i(a))];
        // Past the end of the recording there was no sound.
        part.iter().filter(|x| **x).count() as f64 / ((b - a) * 100.0).max(1.0)
    };
    // Words may run together, with no new sound where one starts. Up to a third
    // of them get most of their marks for a voice that carries on; more than
    // that is a hum.
    let mut joined = words.len() / 3;
    for (i, w) in words.iter().enumerate().skip(1) {
        let t = at(w.start) + offset;
        let quiet = !found.iter().any(|o| (o - t).abs() < far + 0.1);
        if joined > 0 && marks[i] == 0.0 && quiet && share(t - 0.05, t + 0.1) > 0.99 {
            marks[i] = 0.8;
            joined -= 1;
        }
    }
    // Sounds that belong to no word. "Stays" bursts twice before its vowel, and
    // a long word may have several syllables.
    let belongs = |o: f64, w: &WordTick| {
        let (t, end) = (at(w.start) + offset, at(w.end) + offset);
        let most = if syllables(&w.text) > 1 { 9.0 } else { 0.4 };
        (o - t).abs() < far || o > t && o < end.min(t + most)
    };
    let stray = found
        .iter()
        .filter(|&&o| !words.iter().any(|w| belongs(o, w)))
        .count();
    let extra = (stray as f64 - words.len() as f64 / 6.0).max(0.0);
    let starts = marks.iter().sum::<f64>() / (words.len() as f64 + 0.7 * extra);
    // Sound cards and headphones explain a little lateness, not a lot.
    let late = (offset - 0.25).max(-0.05 - offset).max(0.0);
    let starts = (starts / 0.95).min(1.0) * (1.0 - 2.0 * late).max(0.0);
    out.starts = starts as f32 * 100.0;

    let (mut lengths, mut count, mut short, mut over) = (0.0, 0, 0, 0);
    for (i, w) in words.iter().enumerate() {
        let start = marks[i];
        out.words[i] = start as f32;
        let (a, b) = (at(w.start) + offset, at(w.end) + offset);
        if b - a < LONG {
            continue;
        }
        // Breathing in early is fine: 75% held is full marks.
        let hold = ((share(a, b) - 0.35) / 0.4).clamp(0.0, 1.0);
        // The rest after it, if there is one. A little late is fine too.
        let next = words.get(i + 1).map_or(w.end + 0.6 * speed, |n| n.start);
        let (ra, rb) = (b + 0.25, (at(next) + offset).min(b + 1.2));
        let spill = if rb - ra > 0.15 { share(ra, rb) } else { 0.0 };
        let quiet = (1.0 - (spill - 0.3) / 0.6).clamp(0.0, 1.0);
        short += usize::from(hold < 0.5);
        over += usize::from(quiet < 0.5);
        lengths += hold * quiet;
        count += 1;
        out.words[i] = (0.6 * start + 0.4 * hold * quiet) as f32;
    }
    let mut score = starts;
    if count > 0 {
        let l = lengths / count as f64;
        out.lengths = Some(l as f32 * 100.0);
        // One long word among many should not decide the line.
        let weight = if count > 1 || words.len() < 4 {
            0.4
        } else {
            0.2
        };
        // Holding notes well does not make up for missed words.
        score = starts * (1.0 - weight * (1.0 - l));
        out.held = if 2 * short >= count.max(2) || short == count {
            -1
        } else {
            i32::from(2 * over >= count.max(2) || over == count)
        };
    }
    out.score = score as f32 * 100.0;

    let song = |i: usize| t0 + (i as f64 / 100.0 - lead) * speed;
    let mut from = None;
    for i in 0..=on.len() {
        let now = on.get(i).copied().unwrap_or(false);
        let new = found.iter().any(|o| (o * 100.0).round() as usize == i);
        if let Some(f) = from.filter(|_| !now || new) {
            out.sung.push((song(f), song(i)));
            from = None;
        }
        if now && from.is_none() {
            from = Some(i);
        }
    }
    out
}

/// Score a try at the Timing exercise.
pub fn score_step(
    words: &[WordTick],
    user: &[f32],
    sr: u32,
    lead: f64,
    speed: f64,
) -> AttemptScore {
    let t = score_timing(words, user, sr, lead, speed);
    let message = if t.sung.is_empty() {
        "No voice heard"
    } else if t.offset > 0.28 {
        "Late"
    } else if t.offset < -0.12 {
        "Early"
    } else if t.starts < 65.0 {
        "Words off their marks"
    } else if t.held < 0 {
        "Long words cut short"
    } else if t.held > 0 {
        "Held too long"
    } else {
        "In time"
    };
    AttemptScore {
        total: t.score,
        message: message.into(),
        timing: Some(t),
        ..Default::default()
    }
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
            w.end = w.start + 0.2;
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
    fn long_words_must_be_held_and_let_go() {
        // "one" lasts 1.5 s with a second of rest after it, "two" 1 s.
        let mut t = word_ticks(&line("one two", 10.0, 14.0), &[]);
        (t[0].start, t[0].end) = (10.0, 11.5);
        (t[1].start, t[1].end) = (12.5, 13.5);
        let run = |a: f64, b: f64| {
            let mut x = sing(&[1.0], a, &[200.0], 6.0);
            for (x, y) in x.iter_mut().zip(sing(&[3.5], b, &[200.0], 6.0)) {
                *x += y;
            }
            let s = score_step(&t, &x, 16000, 1.0, 1.0);
            (s.total, s.message, s.timing.unwrap())
        };
        let (good, said, marks) = run(1.4, 0.95);
        assert!(good > 90.0 && said == "In time", "{good} {said}");
        assert_eq!(marks.sung.len(), 2);
        assert!((marks.sung[0].0 - 10.0).abs() < 0.05 && (marks.sung[0].1 - 11.4).abs() < 0.1);
        let (cut, said, _) = run(0.2, 0.2);
        assert!(cut < 65.0 && said == "Long words cut short", "{cut} {said}");
        let (long, said, _) = run(2.35, 1.6);
        assert!(long < 65.0 && said == "Held too long", "{long} {said}");
    }

    #[test]
    fn a_word_with_its_own_time_ends_when_the_voice_does() {
        let l = crate::lyrics::lrc::parse("[00:01.00]<00:01.00>one <00:01.50>two\n[00:05.00]x");
        let mut loud = vec![-1.0f32; 600];
        loud[100..270].fill(1.0);
        let voice = Voice {
            loud,
            ..Default::default()
        };
        let t = find_words(&l.lines, &voice);
        assert!((t[0][1].end - 2.7).abs() < 0.1, "{:?}", t[0]);
    }
}
