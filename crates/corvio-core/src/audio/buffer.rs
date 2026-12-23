//! In-memory audio storage.
//!
//! Songs are decoded fully into RAM as planar `f32`. A 4-minute stereo song at
//! 44.1 kHz is ~85 MB, which is fine on a desktop and makes random access
//! (seeking, looping, time-stretching) trivial and allocation-free.

use std::sync::Arc;

/// Planar audio: `channels[c][i]` is sample `i` of channel `c`.
#[derive(Debug, Clone)]
pub struct AudioBuffer {
    pub sample_rate: u32,
    pub channels: Vec<Vec<f32>>,
}

impl AudioBuffer {
    pub fn new(sample_rate: u32, channels: Vec<Vec<f32>>) -> Self {
        debug_assert!(!channels.is_empty());
        debug_assert!(channels.iter().all(|c| c.len() == channels[0].len()));
        Self {
            sample_rate,
            channels,
        }
    }

    pub fn mono(sample_rate: u32, samples: Vec<f32>) -> Self {
        Self::new(sample_rate, vec![samples])
    }

    pub fn num_channels(&self) -> usize {
        self.channels.len()
    }

    /// Number of frames (samples per channel).
    pub fn len(&self) -> usize {
        self.channels.first().map_or(0, Vec::len)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn duration_secs(&self) -> f64 {
        self.len() as f64 / self.sample_rate as f64
    }

    pub fn secs_to_frame(&self, secs: f64) -> usize {
        ((secs.max(0.0) * self.sample_rate as f64) as usize).min(self.len())
    }

    pub fn frame_to_secs(&self, frame: usize) -> f64 {
        frame as f64 / self.sample_rate as f64
    }

    /// Sample with zero-padding outside the buffer (keeps DSP loops branch-light).
    #[inline]
    pub fn get(&self, ch: usize, idx: isize) -> f32 {
        if idx < 0 {
            return 0.0;
        }
        self.channels[ch].get(idx as usize).copied().unwrap_or(0.0)
    }

    /// Down-mix to mono by averaging channels.
    pub fn to_mono(&self) -> Vec<f32> {
        let n = self.num_channels() as f32;
        (0..self.len())
            .map(|i| self.channels.iter().map(|c| c[i]).sum::<f32>() / n)
            .collect()
    }

    /// Mono slice of `[start, end)` frames.
    pub fn mono_range(&self, start: usize, end: usize) -> Vec<f32> {
        let end = end.min(self.len());
        let start = start.min(end);
        let n = self.num_channels() as f32;
        (start..end)
            .map(|i| self.channels.iter().map(|c| c[i]).sum::<f32>() / n)
            .collect()
    }

    /// Min/max peak pairs for drawing a waveform with `buckets` columns.
    pub fn peaks(&self, buckets: usize) -> Vec<(f32, f32)> {
        let len = self.len();
        if len == 0 || buckets == 0 {
            return Vec::new();
        }
        let mono = self.to_mono();
        (0..buckets)
            .map(|b| {
                let s = b * len / buckets;
                let e = ((b + 1) * len / buckets).max(s + 1).min(len);
                mono[s..e]
                    .iter()
                    .fold((0.0f32, 0.0f32), |(lo, hi), &x| (lo.min(x), hi.max(x)))
            })
            .collect()
    }
}

/// A loaded song plus derived versions used by the engine.
#[derive(Debug)]
pub struct Track {
    /// The original mix.
    pub original: AudioBuffer,
    pub quiet: Quiet,
    /// Multiply by this to hear it as loud as other songs.
    pub gain: f32,
}

/// What is heard with the singer turned off.
#[derive(Debug)]
pub enum Quiet {
    /// The song itself: its voice can't be taken out.
    Same,
    /// Worked out while playing (see `dsp::karaoke`).
    Cancel,
    /// Something else, such as a recorded voice alone.
    Other(AudioBuffer),
}

impl Track {
    pub fn new(original: AudioBuffer, quiet: Quiet) -> Self {
        Self {
            original,
            quiet,
            gain: 1.0,
        }
    }
}

pub type SharedTrack = Arc<Track>;
