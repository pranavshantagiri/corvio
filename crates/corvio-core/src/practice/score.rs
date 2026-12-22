//! Scoring an attempt: did you sing the line with the right melody?
//!
//! 1. Track pitch (YIN) on the reference segment and on your recording.
//! 2. Keep voiced frames only and convert to semitones.
//! 3. Remove the octave difference (men singing a woman's part is fine).
//! 4. Align the two melodies with DTW (tempo differences don't matter) using
//!    an octave-folded, capped semitone distance.
//! 5. Pitch score from the mean aligned error; coverage score from how much
//!    voiced time you produced vs the reference.
//!
//! The reference is the *vocal guide* (mid channel, high-passed), or a user-
//! supplied vocal stem. On a full mix YIN is noisy, so scoring is lenient by
//! design: it rewards the right contour, not studio-perfect intonation.

use crate::dsp::dtw::dtw;
use crate::dsp::yin::{yin, YinConfig};

#[derive(Debug, Clone)]
pub struct AttemptScore {
    /// 0..100
    pub total: f32,
    pub pitch: f32,
    pub coverage: f32,
    pub mean_error_semitones: f32,
    pub octave_shift: i32,
    pub hop_secs: f32,
    /// Reference pitch per frame (MIDI semitones) for plotting.
    pub ref_curve: Vec<Option<f32>>,
    /// Your pitch per frame, octave-shifted onto the reference.
    pub user_curve: Vec<Option<f32>>,
    pub message: String,
    /// Timing score, for the coach steps that judge rhythm.
    pub rhythm: Option<f32>,
}

fn median(v: &mut [f32]) -> f32 {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap());
    v[v.len() / 2]
}

/// Semitone distance ignoring octaves, capped at 4 (a wild miss shouldn't
/// count more than "clearly wrong").
fn note_dist(a: f32, b: f32) -> f32 {
    let d = (a - b).rem_euclid(12.0);
    d.min(12.0 - d).min(4.0)
}

/// Snap octave jumps in a pitch curve onto the median octave. Trackers often
/// flip an octave on dense mixes; scoring already ignores octaves, and this
/// keeps the plotted contour readable.
fn fold_octaves(curve: &mut [Option<f32>]) {
    let mut v: Vec<f32> = curve.iter().flatten().copied().collect();
    if v.is_empty() {
        return;
    }
    let m = median(&mut v);
    for x in curve.iter_mut().flatten() {
        *x -= ((*x - m) / 12.0).round() * 12.0;
    }
}

pub fn score_attempt(reference: &[f32], ref_sr: u32, user: &[f32], user_sr: u32) -> AttemptScore {
    score_attempt_transposed(reference, ref_sr, user, user_sr, 0.0)
}

/// As `score_attempt`, for when playback is transposed by `semitones`: the
/// user is singing along with the shifted key, so the reference moves too.
pub fn score_attempt_transposed(
    reference: &[f32],
    ref_sr: u32,
    user: &[f32],
    user_sr: u32,
    semitones: f32,
) -> AttemptScore {
    // A full mix is far less periodic than a solo voice, so YIN needs a looser
    // aperiodicity threshold on the reference to find the sung melody at all.
    let ref_cfg = YinConfig {
        threshold: 0.3,
        ..YinConfig::default()
    };
    let rt = yin(reference, ref_sr, ref_cfg);
    let ut = yin(user, user_sr, YinConfig::default());
    let mut ref_curve = rt.semitones();
    for v in ref_curve.iter_mut().flatten() {
        *v += semitones;
    }
    fold_octaves(&mut ref_curve);
    let mut user_curve = ut.semitones();
    let r: Vec<f32> = ref_curve.iter().flatten().copied().collect();
    let u: Vec<f32> = user_curve.iter().flatten().copied().collect();

    let mut out = AttemptScore {
        total: 0.0,
        pitch: 0.0,
        coverage: 0.0,
        mean_error_semitones: 0.0,
        octave_shift: 0,
        hop_secs: rt.hop_secs,
        ref_curve,
        user_curve: user_curve.clone(),
        message: String::new(),
        rhythm: None,
    };

    let (rv, uv) = (rt.voiced_secs(), ut.voiced_secs());
    if uv < 0.25 {
        out.message = "Didn't hear you. Sing louder or move closer to the mic.".into();
        return out;
    }
    let line_secs = reference.len() as f32 / ref_sr as f32;
    // Coverage: did you sing (about) as much as the line contains? Tempo is
    // DTW's job, so singing slower or a bit faster is not penalised — only
    // leaving most of it out, or rambling far past it.
    let ratio = uv / rv.max(1e-3);
    out.coverage = if ratio < 0.7 {
        ratio / 0.7
    } else if ratio > 1.8 {
        1.8 / ratio
    } else {
        1.0
    }
    .clamp(0.0, 1.0)
        * 100.0;

    if rv < 0.25 || r.len() < 5 {
        // Spoken word / rap / the tracker lost the vocal under the band. There
        // is no melody to compare, so judge only whether you sang through
        // most of the line (about half its length voiced is typical).
        let ratio = uv / (0.5 * line_secs).max(0.25);
        out.coverage = (if ratio > 1.8 {
            1.8 / ratio
        } else {
            ratio.min(1.0)
        }) * 100.0;
        out.total = out.coverage;
        out.message =
            "No clear melody found in this line of the song, so only coverage was scored.".into();
        return out;
    }

    let shift = ((median(&mut r.clone()) - median(&mut u.clone())) / 12.0).round() as i32;
    out.octave_shift = shift;
    let shift_st = shift as f32 * 12.0;
    let u_shifted: Vec<f32> = u.iter().map(|x| x + shift_st).collect();
    for v in user_curve.iter_mut().flatten() {
        *v += shift_st;
    }
    out.user_curve = user_curve;

    let al = dtw(&r, &u_shifted, |a, b| note_dist(*a, *b)).expect("non-empty");
    let err = al.mean_cost();
    out.mean_error_semitones = err;
    out.pitch = (1.0 - err / 4.0).clamp(0.0, 1.0) * 100.0;
    out.total = 0.75 * out.pitch + 0.25 * out.coverage;
    out.message = match out.total {
        t if t >= 85.0 => "Very close to the original.".into(),
        t if t >= 65.0 => "Passed.".into(),
        t if t >= 45.0 => "Close. Listen again and match the melody.".into(),
        _ => "Not yet. Try it slower.".into(),
    };
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn melody(notes: &[(f32, f32)], sr: u32) -> Vec<f32> {
        let mut out = Vec::new();
        let mut phase = 0.0f32;
        for &(hz, secs) in notes {
            for _ in 0..(secs * sr as f32) as usize {
                phase += 2.0 * std::f32::consts::PI * hz / sr as f32;
                out.push(0.4 * phase.sin() + 0.15 * (2.0 * phase).sin());
            }
        }
        out
    }

    #[test]
    fn same_melody_slower_and_octave_down_scores_high() {
        let sr = 44100;
        let reference = melody(&[(440.0, 0.4), (494.0, 0.4), (554.0, 0.4)], sr);
        // Sung an octave lower and 1.5x slower.
        let user = melody(&[(220.0, 0.6), (247.0, 0.6), (277.0, 0.6)], 16000);
        let s = score_attempt(&reference, sr, &user, 16000);
        assert_eq!(s.octave_shift, 1);
        assert!(s.pitch > 90.0, "pitch {}", s.pitch);
        assert!(s.total > 75.0, "total {}", s.total);
    }

    #[test]
    fn wrong_melody_scores_low() {
        let sr = 44100;
        let reference = melody(&[(440.0, 0.4), (494.0, 0.4), (554.0, 0.4)], sr);
        let user = melody(&[(370.0, 0.4), (330.0, 0.4), (311.0, 0.4)], sr);
        let s = score_attempt(&reference, sr, &user, sr);
        assert!(s.pitch < 50.0, "pitch {}", s.pitch);
    }

    #[test]
    fn silence_scores_zero() {
        let reference = melody(&[(440.0, 1.0)], 44100);
        let s = score_attempt(&reference, 44100, &vec![0.0; 44100], 44100);
        assert_eq!(s.total, 0.0);
    }
}
