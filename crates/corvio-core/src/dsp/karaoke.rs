//! Karaoke (vocal-reduced) track by centre-channel cancellation.
//!
//! In most pop mixes the lead vocal is panned dead centre, i.e. identical in
//! L and R. Subtracting the channels (`L - R`) cancels it — the classic
//! hardware "vocal cut" trick. It also cancels the (usually centred) bass and
//! kick, so we add the low end of the mid signal back via a low-pass filter.
//!
//! Limits, stated honestly: it fails on mono files, on vocals with stereo
//! reverb/doubling, and anything else centred (snare, bass) is affected. An
//! optional ML stem separator can replace this later; this path needs no
//! model and runs in milliseconds.

use crate::audio::buffer::AudioBuffer;

/// RBJ cookbook biquad (Direct Form I).
#[derive(Clone, Copy)]
pub struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Biquad {
    pub fn lowpass(sample_rate: u32, cutoff: f32, q: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * cutoff / sample_rate as f32;
        let alpha = w0.sin() / (2.0 * q);
        let cos = w0.cos();
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 - cos) / 2.0 / a0,
            b1: (1.0 - cos) / a0,
            b2: (1.0 - cos) / 2.0 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    pub fn highpass(sample_rate: u32, cutoff: f32, q: f32) -> Self {
        let w0 = 2.0 * std::f32::consts::PI * cutoff / sample_rate as f32;
        let alpha = w0.sin() / (2.0 * q);
        let cos = w0.cos();
        let a0 = 1.0 + alpha;
        Self {
            b0: (1.0 + cos) / 2.0 / a0,
            b1: -(1.0 + cos) / a0,
            b2: (1.0 + cos) / 2.0 / a0,
            a1: -2.0 * cos / a0,
            a2: (1.0 - alpha) / a0,
            x1: 0.0,
            x2: 0.0,
            y1: 0.0,
            y2: 0.0,
        }
    }

    #[inline]
    pub fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

/// Returns `(karaoke_buffer, available)`. For mono input the original is
/// returned with `available = false`.
pub fn make_karaoke(src: &AudioBuffer) -> (AudioBuffer, bool) {
    // Mono files, and mono recordings stored as two identical channels (most
    // music before ~1967): L-R would cancel the whole song, not just the voice.
    if src.num_channels() < 2 || centre_ratio(src) > 0.985 {
        return (src.clone(), false);
    }
    let (l, r) = (&src.channels[0], &src.channels[1]);
    // Two cascaded Butterworth sections = 4th-order low-pass at 160 Hz.
    let mut lp1 = Biquad::lowpass(src.sample_rate, 160.0, std::f32::consts::FRAC_1_SQRT_2);
    let mut lp2 = lp1;
    let mut out_l = Vec::with_capacity(l.len());
    let mut out_r = Vec::with_capacity(l.len());
    for (&a, &b) in l.iter().zip(r) {
        let side = 0.5 * (a - b);
        let low = lp2.process(lp1.process(0.5 * (a + b)));
        out_l.push(side + low);
        out_r.push(-side + low);
    }
    (AudioBuffer::new(src.sample_rate, vec![out_l, out_r]), true)
}

/// Mono "vocal guide" used as the scoring reference: the mid (centre)
/// channel with bass removed (4th-order high-pass at 120 Hz). Centre-panned
/// lead vocals dominate this signal in most mixes.
pub fn vocal_guide(src: &AudioBuffer) -> Vec<f32> {
    let mid = src.to_mono();
    let mut hp1 = Biquad::highpass(src.sample_rate, 120.0, std::f32::consts::FRAC_1_SQRT_2);
    let mut hp2 = hp1;
    mid.into_iter()
        .map(|x| hp2.process(hp1.process(x)))
        .collect()
}

/// How much of the signal is "centred" (0 = fully wide, 1 = mono-like).
/// Used to warn the user when karaoke mode won't work well.
pub fn centre_ratio(src: &AudioBuffer) -> f32 {
    if src.num_channels() < 2 {
        return 1.0;
    }
    let (mut mid, mut side) = (0.0f64, 0.0f64);
    for (&a, &b) in src.channels[0].iter().zip(&src.channels[1]).step_by(7) {
        mid += ((a + b) as f64).powi(2);
        side += ((a - b) as f64).powi(2);
    }
    (mid / (mid + side + 1e-12)) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centre_vocal_is_cancelled_side_kept() {
        let sr = 44100;
        let n = sr as usize;
        let vocal: Vec<f32> = (0..n)
            .map(|i| (i as f32 * 2.0 * 3.14159 * 440.0 / sr as f32).sin())
            .collect();
        let guitar: Vec<f32> = (0..n)
            .map(|i| (i as f32 * 2.0 * 3.14159 * 660.0 / sr as f32).sin())
            .collect();
        // Vocal centred, guitar hard left.
        let l: Vec<f32> = vocal.iter().zip(&guitar).map(|(v, g)| v + g).collect();
        let r = vocal.clone();
        let (k, ok) = make_karaoke(&AudioBuffer::new(sr, vec![l, r]));
        assert!(ok);
        // Output L should be ≈ 0.5 * guitar (vocal gone).
        let err: f32 = k.channels[0][2000..]
            .iter()
            .zip(&guitar[2000..])
            .map(|(o, g)| (o - 0.5 * g).abs())
            .fold(0.0, f32::max);
        assert!(err < 0.05, "residual {err}");
    }
}
