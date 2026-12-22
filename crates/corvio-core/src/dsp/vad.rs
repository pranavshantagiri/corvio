//! Voice activity detection: "has the user started / finished singing?"
//!
//! Classic energy detector with an adaptive noise floor and hysteresis:
//! 1. The first `calibrate_ms` estimate the room's noise floor (dBFS).
//! 2. A 20 ms frame is "voiced" when it is `threshold_db` above the floor.
//! 3. Speech *starts* after `min_speech_ms` of consecutive voiced frames
//!    (ignores clicks and coughs) and *ends* after `end_silence_ms` of
//!    consecutive unvoiced frames (tolerates breaths between words).
//! 4. While silent, the floor tracks down instantly and creeps up slowly, so
//!    a fan switching on doesn't break it.

#[derive(Debug, Clone, Copy)]
pub struct VadConfig {
    pub frame_ms: f32,
    pub calibrate_ms: f32,
    pub threshold_db: f32,
    pub min_speech_ms: f32,
    pub end_silence_ms: f32,
    /// Never treat anything quieter than this as speech.
    pub abs_floor_db: f32,
}

impl Default for VadConfig {
    fn default() -> Self {
        Self {
            frame_ms: 20.0,
            calibrate_ms: 300.0,
            threshold_db: 12.0,
            min_speech_ms: 120.0,
            end_silence_ms: 800.0,
            abs_floor_db: -55.0,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadEvent {
    SpeechStarted,
    SpeechEnded,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VadState {
    Calibrating,
    Silence,
    Speech,
}

pub struct Vad {
    cfg: VadConfig,
    frame_len: usize,
    pending: Vec<f32>,
    state: VadState,
    calib_frames: usize,
    calib_sum_db: f32,
    calib_count: usize,
    noise_db: f32,
    run: usize,
    frames: usize,
    speech_start_frame: Option<usize>,
    last_db: f32,
}

pub fn rms_db(x: &[f32]) -> f32 {
    let ms = x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32;
    10.0 * (ms + 1e-12).log10()
}

impl Vad {
    pub fn new(sample_rate: u32, cfg: VadConfig) -> Self {
        let frame_len = ((sample_rate as f32 * cfg.frame_ms / 1000.0) as usize).max(16);
        Self {
            cfg,
            frame_len,
            pending: Vec::with_capacity(frame_len),
            state: VadState::Calibrating,
            calib_frames: (cfg.calibrate_ms / cfg.frame_ms).ceil() as usize,
            calib_sum_db: 0.0,
            calib_count: 0,
            noise_db: cfg.abs_floor_db - cfg.threshold_db,
            run: 0,
            frames: 0,
            speech_start_frame: None,
            last_db: -120.0,
        }
    }

    pub fn state(&self) -> VadState {
        self.state
    }

    pub fn noise_floor_db(&self) -> f32 {
        self.noise_db
    }

    pub fn last_db(&self) -> f32 {
        self.last_db
    }

    pub fn threshold_db(&self) -> f32 {
        (self.noise_db + self.cfg.threshold_db).max(self.cfg.abs_floor_db)
    }

    /// Seconds (from the first sample fed) where speech started, if it did.
    pub fn speech_start_secs(&self) -> Option<f32> {
        self.speech_start_frame
            .map(|f| f as f32 * self.cfg.frame_ms / 1000.0)
    }

    /// Feed samples; returns the events that happened, in order.
    pub fn feed(&mut self, samples: &[f32]) -> Vec<VadEvent> {
        let mut events = Vec::new();
        for &s in samples {
            self.pending.push(s);
            if self.pending.len() == self.frame_len {
                let db = rms_db(&self.pending);
                self.pending.clear();
                if let Some(e) = self.frame(db) {
                    events.push(e);
                }
            }
        }
        events
    }

    fn frame(&mut self, db: f32) -> Option<VadEvent> {
        self.frames += 1;
        self.last_db = db;
        let ms = self.cfg.frame_ms;
        match self.state {
            VadState::Calibrating => {
                self.calib_sum_db += db;
                self.calib_count += 1;
                if self.calib_count >= self.calib_frames {
                    self.noise_db = self.calib_sum_db / self.calib_count as f32;
                    self.state = VadState::Silence;
                }
                None
            }
            VadState::Silence => {
                if db > self.threshold_db() {
                    self.run += 1;
                    if self.run as f32 * ms >= self.cfg.min_speech_ms {
                        self.state = VadState::Speech;
                        self.speech_start_frame = Some(self.frames - self.run);
                        self.run = 0;
                        return Some(VadEvent::SpeechStarted);
                    }
                } else {
                    self.run = 0;
                    // Track the floor: fast down, slow up (0.5 dB/s).
                    if db < self.noise_db {
                        self.noise_db = db;
                    } else {
                        self.noise_db += 0.5 * ms / 1000.0;
                    }
                }
                None
            }
            VadState::Speech => {
                // Hysteresis: once speaking, a 3 dB lower threshold keeps us there.
                if db < self.threshold_db() - 3.0 {
                    self.run += 1;
                    if self.run as f32 * ms >= self.cfg.end_silence_ms {
                        self.state = VadState::Silence;
                        self.run = 0;
                        return Some(VadEvent::SpeechEnded);
                    }
                } else {
                    self.run = 0;
                }
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn noise(n: usize, amp: f32, seed: &mut u32) -> Vec<f32> {
        (0..n)
            .map(|_| {
                *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                ((*seed >> 8) as f32 / (1u32 << 24) as f32 * 2.0 - 1.0) * amp
            })
            .collect()
    }

    #[test]
    fn detects_start_and_end() {
        let sr = 16000;
        let mut seed = 1;
        let mut x = noise(sr as usize / 2, 0.002, &mut seed); // 0.5 s room noise
        x.extend((0..sr as usize).map(|i| 0.3 * (i as f32 * 0.1).sin())); // 1 s "voice"
        x.extend(noise(sr as usize * 2, 0.002, &mut seed)); // 2 s silence
        let mut vad = Vad::new(sr, VadConfig::default());
        let ev = vad.feed(&x);
        assert_eq!(ev, vec![VadEvent::SpeechStarted, VadEvent::SpeechEnded]);
        let start = vad.speech_start_secs().unwrap();
        assert!((start - 0.5).abs() < 0.05, "start {start}");
    }

    #[test]
    fn short_click_is_ignored() {
        let sr = 16000;
        let mut seed = 7;
        let mut x = noise(sr as usize / 2, 0.002, &mut seed);
        x.extend(std::iter::repeat(0.5).take(sr as usize / 50)); // 20 ms click
        x.extend(noise(sr as usize, 0.002, &mut seed));
        let mut vad = Vad::new(sr, VadConfig::default());
        assert!(vad.feed(&x).is_empty());
    }
}
