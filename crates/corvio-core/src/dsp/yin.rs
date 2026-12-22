//! YIN fundamental-frequency estimator.
//!
//! de Cheveigné & Kawahara, "YIN, a fundamental frequency estimator for speech
//! and music", JASA 2002. Steps per frame:
//! 1. difference function `d(τ) = Σ (x[j] - x[j+τ])²`
//! 2. cumulative-mean-normalised difference `d'(τ)` (removes the τ=0 bias)
//! 3. first dip below an absolute threshold (avoids octave errors)
//! 4. parabolic interpolation around the dip for sub-sample precision.
//!
//! Input is first decimated to ~16 kHz: plenty for singing (f0 < 1.1 kHz) and
//! ~8× cheaper.

#[derive(Debug, Clone, Copy)]
pub struct YinConfig {
    pub fmin: f32,
    pub fmax: f32,
    pub threshold: f32,
    pub hop_secs: f32,
    /// Frames quieter than this (dBFS) are unvoiced.
    pub silence_db: f32,
}

impl Default for YinConfig {
    fn default() -> Self {
        Self {
            fmin: 70.0,
            fmax: 1100.0,
            threshold: 0.15,
            hop_secs: 0.01,
            silence_db: -45.0,
        }
    }
}

#[derive(Debug, Clone)]
pub struct PitchTrack {
    pub hop_secs: f32,
    /// f0 in Hz per frame, `None` when unvoiced.
    pub f0: Vec<Option<f32>>,
}

impl PitchTrack {
    pub fn voiced_secs(&self) -> f32 {
        self.f0.iter().filter(|f| f.is_some()).count() as f32 * self.hop_secs
    }

    /// Pitch in MIDI semitones (A4 = 69).
    pub fn semitones(&self) -> Vec<Option<f32>> {
        self.f0.iter().map(|f| f.map(hz_to_midi)).collect()
    }
}

pub fn hz_to_midi(hz: f32) -> f32 {
    69.0 + 12.0 * (hz / 440.0).log2()
}

/// Boxcar-average decimation (crude anti-alias, fine for pitch).
fn decimate(x: &[f32], sr: u32) -> (Vec<f32>, u32) {
    let factor = (sr / 16000).max(1) as usize;
    if factor == 1 {
        return (x.to_vec(), sr);
    }
    let out = x
        .chunks(factor)
        .map(|c| c.iter().sum::<f32>() / c.len() as f32)
        .collect();
    (out, sr / factor as u32)
}

pub fn yin(samples: &[f32], sample_rate: u32, cfg: YinConfig) -> PitchTrack {
    let (x, sr) = decimate(samples, sample_rate);
    let tau_min = (sr as f32 / cfg.fmax).floor().max(2.0) as usize;
    let tau_max = (sr as f32 / cfg.fmin).ceil() as usize;
    let w = tau_max; // integration window = longest period
    let hop = ((sr as f32 * cfg.hop_secs) as usize).max(1);
    let mut f0 = Vec::new();
    let mut d = vec![0.0f32; tau_max + 1];

    let mut start = 0;
    while start + w + tau_max < x.len() {
        let frame = &x[start..start + w + tau_max];
        let energy_db = crate::dsp::vad::rms_db(&frame[..w]);
        if energy_db < cfg.silence_db {
            f0.push(None);
            start += hop;
            continue;
        }
        // 1. difference function
        for tau in 1..=tau_max {
            let mut s = 0.0f32;
            for j in 0..w {
                let diff = frame[j] - frame[j + tau];
                s += diff * diff;
            }
            d[tau] = s;
        }
        // 2. cumulative mean normalisation
        d[0] = 1.0;
        let mut running = 0.0f32;
        for tau in 1..=tau_max {
            running += d[tau];
            d[tau] = if running > 0.0 {
                d[tau] * tau as f32 / running
            } else {
                1.0
            };
        }
        // 3. absolute threshold: first dip below threshold, then walk to its minimum
        let mut found = None;
        let mut tau = tau_min;
        while tau < tau_max {
            if d[tau] < cfg.threshold {
                while tau + 1 < tau_max && d[tau + 1] < d[tau] {
                    tau += 1;
                }
                found = Some(tau);
                break;
            }
            tau += 1;
        }
        // 4. parabolic interpolation
        f0.push(found.map(|t| {
            let (a, b, c) = (d[t - 1], d[t], d[t + 1]);
            let denom = a - 2.0 * b + c;
            let shift = if denom.abs() > 1e-9 {
                0.5 * (a - c) / denom
            } else {
                0.0
            };
            sr as f32 / (t as f32 + shift)
        }));
        start += hop;
    }
    median_smooth(&mut f0);
    PitchTrack {
        hop_secs: hop as f32 / sr as f32,
        f0,
    }
}

/// 3-point median filter on voiced runs: removes single-frame octave jumps.
fn median_smooth(f0: &mut [Option<f32>]) {
    let orig = f0.to_vec();
    for i in 1..orig.len().saturating_sub(1) {
        if let (Some(a), Some(b), Some(c)) = (orig[i - 1], orig[i], orig[i + 1]) {
            let mut v = [a, b, c];
            v.sort_by(|x, y| x.partial_cmp(y).unwrap());
            f0[i] = Some(v[1]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(freq: f32, sr: u32, secs: f32) -> Vec<f32> {
        (0..(sr as f32 * secs) as usize)
            .map(|i| {
                let t = i as f32 / sr as f32;
                // Harmonic-rich, like a voice: fundamental + 2 overtones.
                0.4 * (2.0 * std::f32::consts::PI * freq * t).sin()
                    + 0.2 * (4.0 * std::f32::consts::PI * freq * t).sin()
                    + 0.1 * (6.0 * std::f32::consts::PI * freq * t).sin()
            })
            .collect()
    }

    #[test]
    fn detects_pitch_of_harmonic_tone() {
        for f in [110.0, 220.0, 440.0, 660.0] {
            let track = yin(&tone(f, 44100, 0.5), 44100, YinConfig::default());
            let voiced: Vec<f32> = track.f0.iter().flatten().copied().collect();
            assert!(voiced.len() > 20, "{f} Hz: too few voiced frames");
            let mean = voiced.iter().sum::<f32>() / voiced.len() as f32;
            let cents = 1200.0 * (mean / f).log2();
            assert!(
                cents.abs() < 15.0,
                "{f} Hz detected as {mean} ({cents} cents)"
            );
        }
    }

    #[test]
    fn silence_is_unvoiced() {
        let track = yin(&vec![0.0; 44100], 44100, YinConfig::default());
        assert!(track.f0.iter().all(Option::is_none));
    }
}
