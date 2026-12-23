//! WSOLA — Waveform-Similarity Overlap-Add time-stretching.
//!
//! Changes tempo without changing pitch. Each output hop we take a windowed
//! frame from the input around the *nominal* analysis position (which advances
//! by `speed * hop`), but we wiggle its start within `±tolerance` to the spot
//! that best continues the waveform we just emitted (maximum normalised
//! cross-correlation). Overlap-adding Hann windows at 50% overlap then gives a
//! seamless output.
//!
//! Reference: Verhelst & Roelands, "An overlap-add technique based on waveform
//! similarity (WSOLA) for high quality time-scale modification of speech",
//! ICASSP 1993.
//!
//! The implementation is *streaming* and allocation-free after construction,
//! so it runs inside the real-time audio callback. Jumps (seek / loop wrap)
//! never reset the overlap buffer: the next frame is simply searched near the
//! new position and cross-faded in by the window, so loops are click-free.

use crate::audio::buffer::AudioBuffer;

pub const MAX_CHANNELS: usize = 2;

pub struct Wsola {
    frame_len: usize,
    hop: usize,
    tolerance: usize,
    window: Vec<f32>,
    /// Overlap-add accumulator per channel, `frame_len` long.
    ola: [Vec<f32>; MAX_CHANNELS],
    /// Finished output samples (one hop) per channel.
    ready: [Vec<f32>; MAX_CHANNELS],
    ready_pos: usize,
    /// The read head moved and nothing has been computed from there yet.
    jumped: bool,
    /// Input index where the previous frame started (`None` before the first frame).
    prev_start: Option<isize>,
    /// Nominal analysis position in input frames.
    nominal: f64,
    speed: f64,
    /// Scratch for the correlation search (no allocation in `hop`).
    target: Vec<f32>,
    search: Vec<f32>,
}

impl Wsola {
    /// Window ≈ 46 ms: long enough for low male voices, short enough to keep
    /// consonants crisp.
    pub fn new(sample_rate: u32) -> Self {
        let mut frame_len = ((sample_rate as f64 * 0.046) as usize).max(64);
        frame_len -= frame_len % 8;
        let hop = frame_len / 2;
        let tolerance = (frame_len / 4) & !3; // multiple of 4 for the coarse search
                                              // Periodic Hann: overlap-adds to exactly 1.0 at 50% overlap.
        let window = (0..frame_len)
            .map(|i| {
                let x = std::f32::consts::PI * 2.0 * i as f32 / frame_len as f32;
                0.5 - 0.5 * x.cos()
            })
            .collect();
        Self {
            frame_len,
            hop,
            tolerance,
            window,
            ola: [vec![0.0; frame_len], vec![0.0; frame_len]],
            ready: [vec![0.0; hop], vec![0.0; hop]],
            ready_pos: hop, // empty
            jumped: true,
            prev_start: None,
            nominal: 0.0,
            speed: 1.0,
            target: vec![0.0; hop],
            search: vec![0.0; 2 * tolerance + hop + 1],
        }
    }

    pub fn frame_len(&self) -> usize {
        self.frame_len
    }

    pub fn hop_len(&self) -> usize {
        self.hop
    }

    /// Nominal position in input frames (what the user perceives as "now",
    /// ignoring the half-frame of algorithmic latency).
    pub fn position(&self) -> f64 {
        self.nominal
    }

    /// Position of the next sample `pop` returns, which trails `position` by
    /// whatever is left of the current hop.
    pub fn next_sample(&self) -> f64 {
        if self.jumped {
            return self.nominal;
        }
        self.nominal - (self.hop - self.ready_pos) as f64 * self.speed
    }

    /// Move the read head. Keeps the overlap state so the jump cross-fades.
    pub fn set_position(&mut self, frame: f64) {
        self.nominal = frame.max(0.0);
        self.jumped = true;
    }

    /// Hard reset: clears all state (used when a different song is loaded).
    pub fn reset(&mut self, frame: f64) {
        for c in 0..MAX_CHANNELS {
            self.ola[c].iter_mut().for_each(|x| *x = 0.0);
        }
        self.ready_pos = self.hop;
        self.jumped = true;
        self.prev_start = None;
        // Negative is allowed (zero-padded): `stretch` primes half a frame early.
        self.nominal = frame;
    }

    /// Begin at the first sample at full level, not fading in from silence.
    pub fn start(&mut self, src: &AudioBuffer) {
        self.reset(-(self.hop as f64));
        self.hop(src);
        self.ready_pos = self.hop;
        self.nominal = 0.0;
    }

    pub fn set_speed(&mut self, speed: f64) {
        self.speed = speed.clamp(0.25, 2.0);
    }

    pub fn speed(&self) -> f64 {
        self.speed
    }

    /// True when `pop` would need a new hop to be computed.
    pub fn needs_hop(&self) -> bool {
        self.ready_pos >= self.hop
    }

    /// Pop one output frame. Call `hop()` first whenever `needs_hop()`.
    #[inline]
    pub fn pop(&mut self) -> [f32; MAX_CHANNELS] {
        debug_assert!(!self.needs_hop());
        let i = self.ready_pos;
        self.ready_pos += 1;
        [self.ready[0][i], self.ready[1][i]]
    }

    /// Compute the next `hop` output samples from `src`.
    pub fn hop(&mut self, src: &AudioBuffer) {
        let nom = self.nominal.round() as isize;
        let start = match self.prev_start {
            None => nom,
            Some(prev) => {
                let natural = prev + self.hop as isize;
                if (self.nominal - natural as f64).abs() < 0.5 {
                    // Exactly on the natural continuation (speed 1.0, no jump):
                    // skip the search, reconstruction is bit-exact.
                    natural
                } else {
                    self.best_offset(src, natural, nom)
                }
            }
        };

        let n_src = src.num_channels();
        for c in 0..MAX_CHANNELS {
            let sc = c.min(n_src - 1);
            let data = &src.channels[sc];
            let ola = &mut self.ola[c];
            for (i, (o, w)) in ola.iter_mut().zip(&self.window).enumerate() {
                let idx = start + i as isize;
                let x = if idx >= 0 {
                    data.get(idx as usize).copied().unwrap_or(0.0)
                } else {
                    0.0
                };
                *o += w * x;
            }
            // Emit the first hop, shift the rest down.
            self.ready[c].copy_from_slice(&ola[..self.hop]);
            ola.copy_within(self.hop.., 0);
            let len = ola.len();
            ola[len - self.hop..].iter_mut().for_each(|x| *x = 0.0);
        }
        self.ready_pos = 0;
        self.jumped = false;
        self.prev_start = Some(start);

        if (self.speed - 1.0).abs() < 1e-9 {
            // At normal speed, lock onto the chosen frame so we fall back onto
            // the bit-exact natural-continuation path from the next hop on.
            self.nominal = (start + self.hop as isize) as f64;
        } else {
            self.nominal += self.hop as f64 * self.speed;
        }
    }

    /// Search `[nom - tol, nom + tol]` for the frame start whose first half
    /// best matches the natural continuation of the previous frame.
    fn best_offset(&mut self, src: &AudioBuffer, natural: isize, nom: isize) -> isize {
        let ch = &src.channels[0];
        let read = |idx: isize| {
            if idx >= 0 {
                ch.get(idx as usize).copied().unwrap_or(0.0)
            } else {
                0.0
            }
        };
        let hop = self.hop;
        let tol = self.tolerance as isize;

        for (i, t) in self.target.iter_mut().enumerate() {
            *t = read(natural + i as isize);
        }
        let base = nom - tol;
        for (i, s) in self.search.iter_mut().enumerate() {
            *s = read(base + i as isize);
        }
        let target_energy: f32 = self.target.iter().map(|x| x * x).sum();
        if target_energy < 1e-9 {
            return nom; // silence: nothing to match
        }

        let score = |off: usize, target: &[f32], search: &[f32]| -> f32 {
            let cand = &search[off..off + hop];
            let mut dot = 0.0f32;
            let mut en = 0.0f32;
            for (a, b) in target.iter().zip(cand) {
                dot += a * b;
                en += b * b;
            }
            dot / (en + 1e-6).sqrt()
        };

        // Coarse pass every 4 samples, then refine ±3 around the winner.
        let span = 2 * self.tolerance;
        let mut best = self.tolerance;
        let mut best_score = f32::MIN;
        let mut off = 0;
        while off <= span {
            let s = score(off, &self.target, &self.search);
            if s > best_score {
                best_score = s;
                best = off;
            }
            off += 4;
        }
        let lo = best.saturating_sub(3);
        let hi = (best + 3).min(span);
        for off in lo..=hi {
            let s = score(off, &self.target, &self.search);
            if s > best_score {
                best_score = s;
                best = off;
            }
        }
        base + best as isize
    }
}

/// Offline convenience: stretch a whole buffer. Output length ≈ len / speed.
pub fn stretch(src: &AudioBuffer, speed: f64) -> AudioBuffer {
    let mut w = Wsola::new(src.sample_rate);
    w.set_speed(speed);
    w.reset(0.0);
    let n_out = (src.len() as f64 / speed).round() as usize;
    let mut out: Vec<Vec<f32>> = vec![Vec::with_capacity(n_out); src.num_channels()];
    // The first half-frame is a fade-in (window ramp); compensate by starting
    // half a frame early so output sample 0 aligns with input sample 0.
    w.reset(-(w.hop_len() as f64));
    let mut skip = w.hop_len();
    while out[0].len() < n_out {
        if w.needs_hop() {
            w.hop(src);
        }
        let f = w.pop();
        if skip > 0 {
            skip -= 1;
            continue;
        }
        for (c, ch) in out.iter_mut().enumerate() {
            ch.push(f[c]);
        }
    }
    AudioBuffer::new(src.sample_rate, out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(freq: f32, sr: u32, secs: f32) -> AudioBuffer {
        let n = (sr as f32 * secs) as usize;
        let s = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * freq * i as f32 / sr as f32).sin() * 0.5)
            .collect();
        AudioBuffer::mono(sr, s)
    }

    /// Frequency estimate from positive-going zero crossings.
    fn est_freq(x: &[f32], sr: u32) -> f32 {
        let crossings: Vec<usize> = (1..x.len())
            .filter(|&i| x[i - 1] < 0.0 && x[i] >= 0.0)
            .collect();
        let span = (crossings.last().unwrap() - crossings[0]) as f32;
        (crossings.len() - 1) as f32 * sr as f32 / span
    }

    #[test]
    fn unity_speed_is_transparent() {
        let src = sine(220.0, 44100, 1.0);
        let out = stretch(&src, 1.0);
        assert_eq!(out.len(), src.len());
        // Skip the edges; interior must be (near) bit-exact.
        let err = (2000..src.len() - 4000)
            .map(|i| (src.channels[0][i] - out.channels[0][i]).abs())
            .fold(0.0f32, f32::max);
        assert!(err < 1e-4, "max error {err}");
    }

    #[test]
    fn slow_down_preserves_pitch_and_scales_length() {
        let src = sine(330.0, 44100, 1.0);
        for speed in [0.5, 0.75, 1.5] {
            let out = stretch(&src, speed);
            let expected = (src.len() as f64 / speed) as usize;
            assert!((out.len() as i64 - expected as i64).abs() <= 1);
            let f = est_freq(&out.channels[0][4000..out.len() - 4000], 44100);
            assert!((f - 330.0).abs() < 3.0, "speed {speed}: got {f} Hz");
        }
    }

    #[test]
    fn slowed_output_has_no_dropouts() {
        // A WSOLA bug typically shows up as amplitude dips between frames.
        let src = sine(200.0, 44100, 1.0);
        let out = stretch(&src, 0.6);
        let x = &out.channels[0][5000..out.len() - 5000];
        let win = 441; // 10 ms RMS windows
        for chunk in x.chunks(win).filter(|c| c.len() == win) {
            let rms = (chunk.iter().map(|v| v * v).sum::<f32>() / win as f32).sqrt();
            assert!(rms > 0.3, "RMS dropped to {rms}");
        }
    }
}
