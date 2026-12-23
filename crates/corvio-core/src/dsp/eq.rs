//! Ten-band equaliser: one peaking filter per octave.

/// Middle of each band, in hertz.
pub const BANDS: [f32; 10] = [
    31.0, 62.0, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16_000.0,
];
pub const MOST_DB: f32 = 12.0;

#[derive(Clone, Copy, Default)]
struct Band {
    /// b0, b1, b2, a1, a2.
    c: [f32; 5],
    /// What each channel remembers.
    z: [[f32; 2]; 2],
    on: bool,
}

/// Uses no memory beyond itself, so the audio thread may change it.
pub struct Equaliser {
    bands: [Band; 10],
    /// Turns the sound down by as much as the bands can add, so that it does
    /// not get too loud for the device.
    pre: f32,
    rate: f32,
}

impl Equaliser {
    pub fn new(rate: u32) -> Self {
        Self {
            bands: Default::default(),
            pre: 1.0,
            rate: rate as f32,
        }
    }

    pub fn set(&mut self, gains_db: &[f32; 10]) {
        let mut most = 0f32;
        for ((b, hz), db) in self.bands.iter_mut().zip(BANDS).zip(gains_db) {
            let db = db.clamp(-MOST_DB, MOST_DB);
            let on = db.abs() > 0.05 && hz < self.rate * 0.45;
            if !on {
                *b = Band::default();
                continue;
            }
            most = most.max(db);
            // The usual peaking filter (Bristow-Johnson), one octave wide.
            let w = std::f32::consts::TAU * hz / self.rate;
            let a = 10f32.powf(db / 40.0);
            let alpha = w.sin() / (2.0 * 1.41);
            let a0 = 1.0 + alpha / a;
            b.c = [
                (1.0 + alpha * a) / a0,
                -2.0 * w.cos() / a0,
                (1.0 - alpha * a) / a0,
                -2.0 * w.cos() / a0,
                (1.0 - alpha / a) / a0,
            ];
            b.on = true;
        }
        self.pre = 10f32.powf(-most / 20.0);
    }

    #[inline]
    pub fn run(&mut self, mut x: [f32; 2]) -> [f32; 2] {
        for b in self.bands.iter_mut().filter(|b| b.on) {
            let [b0, b1, b2, a1, a2] = b.c;
            for (x, z) in x.iter_mut().zip(&mut b.z) {
                let y = b0 * *x + z[0];
                z[0] = b1 * *x - a1 * y + z[1];
                z[1] = b2 * *x - a2 * y;
                *x = y;
            }
        }
        x.map(|x| x * self.pre)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn level(gains: [f32; 10], hz: f32) -> f32 {
        let mut e = Equaliser::new(48_000);
        e.set(&gains);
        let turn = std::f32::consts::TAU * hz / 48_000.0;
        let out = (0..48_000).map(|i| e.run([(turn * i as f32).sin(); 2])[1]);
        let top = out.skip(24_000).fold(0f32, |m, x| m.max(x.abs()));
        20.0 * top.log10()
    }

    #[test]
    fn each_band_moves_its_own_octave() {
        assert!(level([0.0; 10], 1000.0).abs() < 0.01);
        let mut g = [0.0; 10];
        g[5] = -9.0;
        assert!((level(g, 1000.0) + 9.0).abs() < 0.2);
        assert!(level(g, 100.0).abs() < 0.3);
        // A boost turns the rest down instead of going over the top.
        g[5] = 9.0;
        assert!(level(g, 1000.0).abs() < 0.2);
        assert!((level(g, 100.0) + 9.0).abs() < 0.4);
    }
}
