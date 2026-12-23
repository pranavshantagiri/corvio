//! How loud a song sounds, measured the way broadcasters do (ITU BS.1770):
//! filtered like an ear, in 0.4 s pieces, leaving out the quiet ones.

use crate::audio::buffer::AudioBuffer;
use crate::par;

/// The level that songs are brought to, in LUFS. ReplayGain 2 uses the same.
pub const TARGET: f64 = -18.0;

/// One second-order filter: b0, b1, b2, a1, a2 (a0 = 1).
fn filter(x: &mut [f32], c: [f64; 5]) {
    let (mut z1, mut z2) = (0f64, 0f64);
    for s in x {
        let v = *s as f64;
        let y = c[0] * v + z1;
        z1 = c[1] * v - c[3] * y + z2;
        z2 = c[2] * v - c[4] * y;
        *s = y as f32;
    }
}

/// The two filters of the standard, for any sample rate.
fn ear(rate: f64) -> [[f64; 5]; 2] {
    let k = (std::f64::consts::PI * 1681.974450955533 / rate).tan();
    let (q, vh) = (0.7071752369554196, 10f64.powf(3.999843853973347 / 20.0));
    let vb = vh.powf(0.4996667741545416);
    let a0 = 1.0 + k / q + k * k;
    let shelf = [
        (vh + vb * k / q + k * k) / a0,
        2.0 * (k * k - vh) / a0,
        (vh - vb * k / q + k * k) / a0,
        2.0 * (k * k - 1.0) / a0,
        (1.0 - k / q + k * k) / a0,
    ];
    let k = (std::f64::consts::PI * 38.13547087602444 / rate).tan();
    let q = 0.5003270373238773;
    let a0 = 1.0 + k / q + k * k;
    let high = [
        1.0,
        -2.0,
        1.0,
        2.0 * (k * k - 1.0) / a0,
        (1.0 - k / q + k * k) / a0,
    ];
    [shelf, high]
}

/// Loudness in LUFS, or nothing for silence.
pub fn loudness(buf: &AudioBuffer) -> Option<f64> {
    let hop = buf.sample_rate as usize / 10;
    let ear = ear(buf.sample_rate as f64);
    let mut power = par::pieces(buf.len() / hop.max(1), 200, |range| {
        // The filters forget what came before within a second.
        let from = range.start.saturating_sub(10);
        let mut power = vec![0f64; range.len()];
        for c in buf.channels.iter().take(2) {
            let mut x = c[from * hop..range.end * hop].to_vec();
            for f in ear {
                filter(&mut x, f);
            }
            let kept = x.chunks_exact(hop).skip(range.start - from);
            for (p, w) in power.iter_mut().zip(kept) {
                *p += w.iter().map(|v| (*v as f64).powi(2)).sum::<f64>() / hop as f64;
            }
        }
        power
    });
    // A mono file is heard from both sides.
    if buf.num_channels() == 1 {
        power.iter_mut().for_each(|p| *p *= 2.0);
    }
    let pieces: Vec<f64> = power
        .windows(4)
        .map(|w| w.iter().sum::<f64>() / 4.0)
        .collect();
    let level = |p: f64| -0.691 + 10.0 * p.max(1e-12).log10();
    let mean = |over: f64| {
        let loud = pieces.iter().filter(|p| level(**p) > over);
        let (n, sum) = loud.fold((0, 0.0), |(n, s), p| (n + 1, s + p));
        (n > 0).then(|| level(sum / n as f64))
    };
    mean(mean(-70.0)? - 10.0)
}

/// What to multiply a song by so that it is as loud as the others, without
/// its peaks going over the top.
pub fn gain(buf: &AudioBuffer) -> f32 {
    let Some(l) = loudness(buf) else { return 1.0 };
    let peaks = buf.channels.iter().flatten();
    let peak = peaks.fold(0f32, |m, x| m.max(x.abs()));
    let g = 10f64.powf((TARGET - l) / 20.0) as f32;
    g.min(1.0 / peak.max(1e-4)).clamp(0.05, 4.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, level: f32, quiet: usize) -> AudioBuffer {
        let turn = std::f32::consts::TAU * 997.0 / rate as f32;
        let n = rate as usize * 10;
        let mut x: Vec<f32> = (0..n).map(|i| (turn * i as f32).sin() * level).collect();
        x.extend(vec![0.0; rate as usize * quiet]);
        AudioBuffer::new(rate, vec![x.clone(), x])
    }

    #[test]
    fn matches_the_standard() {
        // The standard: a stereo 997 Hz tone at -23 dB peak is -23 LUFS.
        let level = 10f32.powf(-23.0 / 20.0);
        for rate in [44_100, 48_000, 96_000] {
            for quiet in [0, 10] {
                let l = loudness(&tone(rate, level, quiet)).unwrap();
                assert!((l + 23.0).abs() < 0.15, "{rate}: {l}");
            }
        }
        assert_eq!(loudness(&tone(48_000, 0.0, 0)), None);
    }

    #[test]
    fn brings_songs_to_one_level() {
        let g = gain(&tone(48_000, 0.5, 0));
        let l = loudness(&tone(48_000, 0.5 * g, 0)).unwrap();
        assert!((l - TARGET).abs() < 0.1, "{l}");
    }
}
