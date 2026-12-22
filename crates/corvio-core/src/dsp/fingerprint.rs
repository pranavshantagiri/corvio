//! Acoustic fingerprint (Haitsma & Kalker, "A Highly Robust Audio
//! Fingerprinting System", ISMIR 2002 — the "Philips" fingerprint).
//!
//! Identifies a song by its *sound*, not its file: the same song as MP3 and
//! FLAC, renamed, or re-tagged maps to the same library entry, so your
//! annotations and progress follow the music.
//!
//! Per 11.6 ms frame we compute energies in 33 log-spaced bands (300–2000 Hz)
//! and emit 32 bits: bit m = sign of the band-energy difference's change over
//! time. Two recordings match when the bit error rate (BER) is low.

use rustfft::{num_complex::Complex, FftPlanner};

use crate::audio::buffer::AudioBuffer;

const TARGET_SR: f32 = 5512.5;
const FRAME: usize = 2048;
const HOP: usize = 64;
const BANDS: usize = 33;
/// Fingerprint the first N seconds (enough to identify, cheap to compute).
const MAX_SECS: f32 = 60.0;
/// BER below this = same recording (paper uses 0.35).
pub const MATCH_BER: f32 = 0.30;

pub fn fingerprint(src: &AudioBuffer) -> Vec<u32> {
    // Mono, decimated to ~5.5 kHz by block averaging.
    let factor = (src.sample_rate as f32 / TARGET_SR).round().max(1.0) as usize;
    let n_in = ((MAX_SECS * src.sample_rate as f32) as usize).min(src.len());
    let mono = src.mono_range(0, n_in);
    let x: Vec<f32> = mono
        .chunks(factor)
        .map(|c| c.iter().sum::<f32>() / c.len() as f32)
        .collect();
    let sr = src.sample_rate as f32 / factor as f32;
    if x.len() < FRAME * 2 {
        return Vec::new();
    }

    let fft = FftPlanner::new().plan_fft_forward(FRAME);
    let window: Vec<f32> = (0..FRAME)
        .map(|i| 0.5 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / FRAME as f32).cos())
        .collect();
    // Log-spaced band edges, as FFT bin indices.
    let edges: Vec<usize> = (0..=BANDS)
        .map(|b| {
            let hz = 300.0 * (2000.0f32 / 300.0).powf(b as f32 / BANDS as f32);
            ((hz / sr * FRAME as f32).round() as usize).min(FRAME / 2)
        })
        .collect();

    let mut buf = vec![Complex::new(0.0f32, 0.0); FRAME];
    let mut prev: Option<[f32; BANDS]> = None;
    let mut out = Vec::new();
    let mut start = 0;
    while start + FRAME <= x.len() {
        for (i, c) in buf.iter_mut().enumerate() {
            *c = Complex::new(x[start + i] * window[i], 0.0);
        }
        fft.process(&mut buf);
        let mut e = [0.0f32; BANDS];
        for b in 0..BANDS {
            e[b] = buf[edges[b]..edges[b + 1].max(edges[b] + 1)]
                .iter()
                .map(|c| c.norm_sqr())
                .sum();
        }
        if let Some(p) = prev {
            let mut bits = 0u32;
            for m in 0..32 {
                let d = (e[m] - e[m + 1]) - (p[m] - p[m + 1]);
                if d > 0.0 {
                    bits |= 1 << m;
                }
            }
            out.push(bits);
        }
        prev = Some(e);
        start += HOP;
    }
    out
}

/// Lowest bit error rate over small time offsets (encoders add a few ms of
/// padding). Returns 1.0 when there is too little overlap to compare.
pub fn ber(a: &[u32], b: &[u32]) -> f32 {
    let mut best = 1.0f32;
    for off in -40i32..=40 {
        let (a0, b0) = if off >= 0 {
            (off as usize, 0)
        } else {
            (0, (-off) as usize)
        };
        if a0 >= a.len() || b0 >= b.len() {
            continue;
        }
        let n = (a.len() - a0).min(b.len() - b0);
        if n < 256 {
            continue;
        }
        let errs: u32 = (0..n).map(|i| (a[a0 + i] ^ b[b0 + i]).count_ones()).sum();
        best = best.min(errs as f32 / (n as f32 * 32.0));
    }
    best
}

pub fn to_bytes(fp: &[u32]) -> Vec<u8> {
    fp.iter().flat_map(|v| v.to_le_bytes()).collect()
}

pub fn from_bytes(b: &[u8]) -> Vec<u32> {
    b.chunks_exact(4)
        .map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn music(seed: u32, sr: u32, secs: f32) -> AudioBuffer {
        // Pseudo-random chord sequence: distinct per seed.
        let mut s = seed;
        let mut rnd = || {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            (s >> 8) as f32 / (1u32 << 24) as f32
        };
        let n = (sr as f32 * secs) as usize;
        let seg = sr as usize / 4;
        let freqs: Vec<[f32; 3]> = (0..n / seg + 1)
            .map(|_| {
                [
                    300.0 + rnd() * 1500.0,
                    300.0 + rnd() * 1500.0,
                    300.0 + rnd() * 1500.0,
                ]
            })
            .collect();
        let x = (0..n)
            .map(|i| {
                let t = i as f32 / sr as f32;
                freqs[i / seg]
                    .iter()
                    .map(|f| (2.0 * std::f32::consts::PI * f * t).sin())
                    .sum::<f32>()
                    * 0.2
            })
            .collect();
        AudioBuffer::mono(sr, x)
    }

    #[test]
    fn same_song_matches_despite_gain_and_noise() {
        let a = music(1, 44100, 12.0);
        let mut b = a.clone();
        let mut s = 99u32;
        for v in &mut b.channels[0] {
            s = s.wrapping_mul(1664525).wrapping_add(1013904223);
            *v = *v * 0.6 + ((s >> 8) as f32 / (1u32 << 24) as f32 - 0.5) * 0.01;
        }
        let (fa, fb) = (fingerprint(&a), fingerprint(&b));
        assert!(ber(&fa, &fb) < MATCH_BER, "ber {}", ber(&fa, &fb));
    }

    #[test]
    fn different_songs_do_not_match() {
        let fa = fingerprint(&music(1, 44100, 12.0));
        let fb = fingerprint(&music(2, 44100, 12.0));
        assert!(ber(&fa, &fb) > 0.4, "ber {}", ber(&fa, &fb));
    }

    #[test]
    fn bytes_round_trip() {
        let v = vec![1u32, 0xdeadbeef, 42];
        assert_eq!(from_bytes(&to_bytes(&v)), v);
    }
}
