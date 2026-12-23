//! Check and correct the timing of downloaded lyrics against the actual audio.
//!
//! Synced lyrics are timed against one release of a song. Your file may be a
//! different edit (a longer intro, a remaster with extra silence, a vinyl rip)
//! and then every line is early or late by the same amount. This is the same
//! problem subtitle tools solve for films, and the same method works:
//! ffsubsync and alass turn the audio into a "voice present" signal and the
//! subtitles into a "line being spoken" signal, then slide one over the other
//! and take the offset where they agree most.
//!
//! For music, "voice present" can't come from a speech detector (instruments
//! play all the time), so it is estimated from the mix itself:
//! * band-limit to the voice's formant range (250-3500 Hz), where vocals
//!   carry most of their energy relative to bass and cymbals;
//! * in stereo mixes, weight by how centred that band is, because lead vocals
//!   are almost always panned centre while guitars and keys are spread;
//! * subtract a slow moving average so only "louder than the backing around
//!   it" counts.
//!
//! The result is a global offset plus a confidence. It never edits lyrics
//! unless the match is clearly better than the timing as downloaded.

use crate::audio::buffer::AudioBuffer;
use crate::dsp::karaoke::Biquad;
use crate::par;

use super::lrc::Lyrics;

/// Envelope frames per second (10 ms hop).
pub const RATE: f64 = 100.0;

/// Search window either side of the downloaded timing.
const MAX_SHIFT_SECS: f64 = 10.0;

/// Smaller offsets are within the normal timing slack of lyric files (and
/// of this estimate); the user can nudge those by hand.
const MIN_APPLY_SECS: f64 = 1.0;
/// The best offset must beat the downloaded timing by this much (in standard
/// deviations of the correlation curve).
const MIN_GAIN: f32 = 1.5;
/// Both halves of the song, estimated independently, must agree this closely.
const HALF_AGREE_SECS: f64 = 0.3;

/// Vocal-presence signal at 100 frames per second, zero mean, unit variance.
pub fn vocal_envelope(buf: &AudioBuffer) -> Vec<f32> {
    let sr = buf.sample_rate;
    let hop = (sr as f64 / RATE).round().max(1.0) as usize;
    let stereo = buf.num_channels() >= 2 && crate::dsp::karaoke::centre_ratio(buf) < 0.985;
    let q = std::f32::consts::FRAC_1_SQRT_2;
    let band = || {
        [
            Biquad::highpass(sr, 250.0, q),
            Biquad::highpass(sr, 250.0, q),
            Biquad::lowpass(sr, 3500.0, q),
            Biquad::lowpass(sr, 3500.0, q),
        ]
    };
    let run = |f: &mut [Biquad; 4], x: f32| f.iter_mut().fold(x, |v, b| b.process(v));

    let n = buf.len() / hop;
    let (l, r) = (
        &buf.channels[0],
        buf.channels.get(1).unwrap_or(&buf.channels[0]),
    );
    let out = par::pieces(n, 2000, |range| {
        let mut out = Vec::with_capacity(range.len());
        let (mut fm, mut fs) = (band(), band());
        // The filters forget what came before within half a second.
        for f in range.start.saturating_sub(50)..range.end {
            let (mut em, mut es) = (1e-10f64, 1e-10f64);
            for i in f * hop..(f + 1) * hop {
                let m = run(&mut fm, 0.5 * (l[i] + r[i]));
                em += (m * m) as f64;
                if stereo {
                    let s = run(&mut fs, 0.5 * (l[i] - r[i]));
                    es += (s * s) as f64;
                }
            }
            let db = 10.0 * em.log10() as f32;
            // Centre weighting: +0 dB when all of the band is centred, down to
            // -12 dB when mid and side are equal (no clear centre source).
            let centre = if stereo {
                (10.0 * (em / (em + es)).log10() as f32 * 4.0).max(-12.0)
            } else {
                0.0
            };
            if f >= range.start {
                out.push(db + centre);
            }
        }
        out
    });
    // Remove the slow trend (3 s moving average) so quiet verses and loud
    // choruses count equally, then normalise.
    let detrended = subtract_moving_average(&out, (3.0 * RATE) as usize);
    // Ignore digital silence at the edges, which would dominate the trend.
    normalise(detrended)
}

/// Lyric "a line is being sung" signal on the same 100 Hz grid.
pub fn lyric_template(lyrics: &Lyrics, frames: usize) -> Vec<f32> {
    let mut t = vec![0.0f32; frames];
    let starts: Vec<(usize, f64)> = lyrics
        .lines
        .iter()
        .enumerate()
        .filter_map(|(i, l)| Some((i, l.start?)))
        .collect();
    for (k, &(i, s)) in starts.iter().enumerate() {
        let next = starts
            .get(k + 1)
            .map(|&(_, n)| n)
            .or(lyrics.lines[i].end)
            .unwrap_or(s + 4.0);
        // Lines are followed by gaps; assume a sung length from the word
        // count (about 3 words a second) but never past the next line.
        let words = lyrics.lines[i].text.split_whitespace().count().max(1) as f64;
        let sung = (0.25 + words * 0.32).min((next - s - 0.1).max(0.2));
        let a = (s * RATE).max(0.0) as usize;
        let b = (((s + sung) * RATE) as usize).min(frames);
        for v in t.iter_mut().take(b).skip(a) {
            *v = 1.0;
        }
    }
    t
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SyncResult {
    /// Seconds to add to every timestamp.
    pub offset: f64,
    /// Improvement of the best offset over the timing as downloaded, in
    /// standard deviations of the correlation curve.
    pub gain: f32,
    /// Offsets found from the first and second half of the lines alone.
    pub halves: (f64, f64),
    /// True when the evidence is strong enough to apply `offset`.
    pub confident: bool,
}

/// Find the offset that best lines the lyrics up with the vocals.
///
/// Confidence follows alass's idea of consistency: a real timing error moves
/// every line by the same amount, so the first and second halves of the song,
/// matched independently, must give the same answer. Repetitive songs that
/// "match" at several offsets fail this check and are left alone.
pub fn estimate_offset(envelope: &[f32], lyrics: &Lyrics) -> Option<SyncResult> {
    let timed = lyrics.lines.iter().filter(|l| l.start.is_some()).count();
    if timed < 8 || envelope.len() < (10.0 * RATE) as usize {
        return None;
    }
    let tpl = lyric_template(lyrics, envelope.len());
    let on: Vec<usize> = tpl
        .iter()
        .enumerate()
        .filter(|(_, &v)| v > 0.0)
        .map(|(i, _)| i)
        .collect();
    if on.len() < 2 {
        return None;
    }
    let (offset, gain) = best_lag(envelope, &on)?;
    let mid = on.len() / 2;
    let (first, _) = best_lag(envelope, &on[..mid])?;
    let (second, _) = best_lag(envelope, &on[mid..])?;
    let agree =
        (first - offset).abs() <= HALF_AGREE_SECS && (second - offset).abs() <= HALF_AGREE_SECS;
    let confident = agree && offset.abs() >= MIN_APPLY_SECS && gain >= MIN_GAIN;
    Some(SyncResult {
        offset,
        gain,
        halves: (first, second),
        confident,
    })
}

/// Returns (best offset in seconds, gain over zero offset in curve SDs).
fn best_lag(envelope: &[f32], on: &[usize]) -> Option<(f64, f32)> {
    let max_lag = (MAX_SHIFT_SECS * RATE) as isize;
    let n = envelope.len() as isize;
    // Score for a lag = mean vocal presence while lines are sung, minus the
    // mean while they aren't. Only "on" frames are visited: O(lags * sung).
    let total: f64 = envelope.iter().map(|&v| v as f64).sum();
    let mut curve = Vec::with_capacity(2 * max_lag as usize + 1);
    for lag in -max_lag..=max_lag {
        let (mut sum_on, mut cnt) = (0.0f64, 0usize);
        for &i in on {
            let j = i as isize + lag;
            if j >= 0 && j < n {
                sum_on += envelope[j as usize] as f64;
                cnt += 1;
            }
        }
        if cnt == 0 {
            curve.push(f32::MIN);
            continue;
        }
        let off_cnt = envelope.len() - cnt;
        let mean_on = sum_on / cnt as f64;
        let mean_off = if off_cnt > 0 {
            (total - sum_on) / off_cnt as f64
        } else {
            0.0
        };
        curve.push((mean_on - mean_off) as f32);
    }
    let valid: Vec<f32> = curve.iter().copied().filter(|&c| c > f32::MIN).collect();
    let mean = valid.iter().sum::<f32>() / valid.len().max(1) as f32;
    let sd = (valid.iter().map(|c| (c - mean) * (c - mean)).sum::<f32>()
        / valid.len().max(1) as f32)
        .sqrt()
        .max(1e-6);
    let (best_i, &best) = curve.iter().enumerate().max_by(|a, b| a.1.total_cmp(b.1))?;
    let at_zero = curve[max_lag as usize];
    Some((
        (best_i as isize - max_lag) as f64 / RATE,
        (best - at_zero) / sd,
    ))
}

/// Shift every timestamp in `lyrics` by `secs` (clamped at 0).
pub fn shift(lyrics: &mut Lyrics, secs: f64) {
    for l in &mut lyrics.lines {
        l.start = l.start.map(|t| (t + secs).max(0.0));
        l.end = l.end.map(|t| (t + secs).max(0.0));
        for w in &mut l.words {
            w.start = (w.start + secs).max(0.0);
        }
    }
}

fn subtract_moving_average(x: &[f32], win: usize) -> Vec<f32> {
    let half = win / 2;
    let mut prefix = Vec::with_capacity(x.len() + 1);
    prefix.push(0.0f64);
    for &v in x {
        prefix.push(prefix.last().unwrap() + v as f64);
    }
    (0..x.len())
        .map(|i| {
            let a = i.saturating_sub(half);
            let b = (i + half + 1).min(x.len());
            x[i] - ((prefix[b] - prefix[a]) / (b - a) as f64) as f32
        })
        .collect()
}

fn normalise(mut x: Vec<f32>) -> Vec<f32> {
    let n = x.len().max(1) as f32;
    let mean = x.iter().sum::<f32>() / n;
    let sd = (x.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n)
        .sqrt()
        .max(1e-6);
    for v in &mut x {
        // Clip outliers (drum hits, silence edges) so they can't dominate.
        *v = ((*v - mean) / sd).clamp(-3.0, 3.0);
    }
    x
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lyrics::lrc;

    /// Synthetic song: a centred "voice" (harmonic 220 Hz tone) only while
    /// lines are sung, over wide-panned noise backing. Lyrics are given 1.7 s
    /// late; the estimator must find -1.7 s.
    #[test]
    fn recovers_a_known_offset() {
        let sr = 16_000u32;
        let secs = 60.0;
        let n = (secs * sr as f64) as usize;
        let mut seed = 12345u32;
        let mut noise = || {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed >> 9) as f32 / (1u32 << 23) as f32 - 0.5
        };
        let starts: Vec<f64> = (0..12)
            .map(|k| 4.0 + k as f64 * 4.3 + (k % 3) as f64 * 0.4)
            .collect();
        let (mut l, mut r) = (vec![0.0f32; n], vec![0.0f32; n]);
        for i in 0..n {
            let t = i as f64 / sr as f64;
            let singing = starts.iter().any(|&s| t >= s && t < s + 2.2);
            let v = if singing {
                (0..6)
                    .map(|h| {
                        ((2.0 * std::f64::consts::PI * 220.0 * (h + 1) as f64 * t).sin()
                            / (h + 1) as f64) as f32
                    })
                    .sum::<f32>()
                    * 0.2
            } else {
                0.0
            };
            l[i] = v + 0.15 * noise();
            r[i] = v + 0.15 * noise();
        }
        let buf = AudioBuffer::new(sr, vec![l, r]);
        let text: String = starts
            .iter()
            .map(|s| format!("{}la la la la la la\n", lrc::format_ts(s + 1.7)))
            .collect();
        let lyrics = lrc::parse(&text);
        let env = vocal_envelope(&buf);
        let res = estimate_offset(&env, &lyrics).unwrap();
        assert!((res.offset + 1.7).abs() < 0.08, "{res:?}");
        assert!(res.confident, "{res:?}");

        // Already-correct lyrics must be left alone.
        let text: String = starts
            .iter()
            .map(|s| format!("{}la la la la la la\n", lrc::format_ts(*s)))
            .collect();
        let res = estimate_offset(&env, &lrc::parse(&text)).unwrap();
        assert!(!res.confident, "{res:?}");
        assert!(res.offset.abs() < 0.1, "{res:?}");
    }
}
