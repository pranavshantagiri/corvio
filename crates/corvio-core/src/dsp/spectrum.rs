//! How loud each part of the sound is, low to high, for drawing.

use std::sync::Arc;

use rustfft::{num_complex::Complex, Fft, FftPlanner};

use crate::audio::buffer::AudioBuffer;

const SIZE: usize = 2048;

pub struct Spectrum {
    fft: Arc<dyn Fft<f32>>,
    window: Vec<f32>,
    work: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
}

impl Default for Spectrum {
    fn default() -> Self {
        let fft = FftPlanner::new().plan_fft_forward(SIZE);
        let turn = std::f32::consts::TAU / SIZE as f32;
        Self {
            window: (0..SIZE)
                .map(|i| 0.5 - 0.5 * (turn * i as f32).cos())
                .collect(),
            work: vec![Complex::default(); SIZE],
            scratch: vec![Complex::default(); fft.get_inplace_scratch_len()],
            fft,
        }
    }
}

impl Spectrum {
    /// Fill `out` with levels from 0 to 1 around second `at`, from 50 Hz to
    /// 14 kHz in equal musical steps.
    pub fn bands(&mut self, buf: &AudioBuffer, at: f64, out: &mut [f32]) {
        let first = (at * buf.sample_rate as f64) as isize - SIZE as isize / 2;
        let n = buf.num_channels() as f32;
        for (i, (w, x)) in self.window.iter().zip(&mut self.work).enumerate() {
            let s: f32 = (0..buf.num_channels())
                .map(|c| buf.get(c, first + i as isize))
                .sum();
            *x = Complex::new(s / n * w, 0.0);
        }
        self.fft
            .process_with_scratch(&mut self.work, &mut self.scratch);
        let (lo, hi) = (50f32, 14_000f32);
        let steps = out.len() as f32;
        let bin = |k: usize| {
            let hz = lo * (hi / lo).powf(k as f32 / steps);
            ((hz * SIZE as f32 / buf.sample_rate as f32) as usize).min(SIZE / 2 - 1)
        };
        for (k, o) in out.iter_mut().enumerate() {
            let (a, b) = (bin(k), bin(k + 1).max(bin(k) + 1));
            let top = self.work[a..b]
                .iter()
                .map(|c| c.norm_sqr())
                .fold(0.0, f32::max);
            // A full-scale tone is about SIZE / 4 after the window. High
            // sounds carry less, so lift them a little.
            let db = 10.0 * (top + 1e-9).log10() - 20.0 * (SIZE as f32 / 4.0).log10();
            let lift = 14.0 * k as f32 / steps;
            *o = ((db + lift + 62.0) / 56.0).clamp(0.0, 1.0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tone_lights_its_own_band() {
        let sr = 44_100;
        let tone = |hz: f32| -> Vec<f32> {
            let x = (0..sr).map(|i| (i as f32 * hz * std::f32::consts::TAU / sr as f32).sin());
            x.map(|s| s * 0.5).collect()
        };
        let mut s = Spectrum::default();
        let mut top = |hz: f32| {
            let mut out = [0.0; 24];
            s.bands(&AudioBuffer::mono(sr as u32, tone(hz)), 0.5, &mut out);
            let max = out.iter().copied().fold(0.0, f32::max);
            assert!(max > 0.8, "{out:?}");
            assert!(out.iter().filter(|x| **x > 0.5).count() < 8, "{out:?}");
            out.iter().position(|x| *x == max).unwrap()
        };
        let (low, high) = (top(200.0), top(3000.0));
        assert!(low < high && high - low > 8, "{low} {high}");
        let mut out = [1.0; 24];
        s.bands(&AudioBuffer::mono(44_100, vec![0.0; 100]), 9.0, &mut out);
        assert_eq!(out, [0.0; 24]);
    }
}
