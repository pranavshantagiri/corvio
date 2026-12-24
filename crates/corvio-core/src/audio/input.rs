//! Microphone capture.
//!
//! The input callback down-mixes to mono and pushes into a lock-free ring
//! buffer; the practice controller drains it on the UI thread, or a [`Tape`]
//! does on its own. Like the output
//! engine, the callback never locks or allocates.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Arc;

use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

use super::tape::Tape;

pub struct Recorder {
    _stream: Option<cpal::Stream>,
    /// Empty while the tape has it.
    rx: Option<rtrb::Consumer<f32>>,
    tape: Option<Tape>,
    sample_rate: u32,
    level: Arc<AtomicU32>,
    /// Tells a stand-in microphone to start again, and from which second.
    cleared: Arc<AtomicU32>,
    from: Arc<AtomicU32>,
}

impl Recorder {
    /// Listen to the microphone called `name`; see [`super::devices`].
    pub fn new(name: &str) -> Result<Self> {
        let device = super::devices::input(name)?;
        let supported = device.default_input_config()?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let sample_rate = config.sample_rate.0;
        let channels = config.channels as usize;
        // 60 s of headroom; the UI drains every frame so this never fills.
        let (tx, rx) = rtrb::RingBuffer::new(sample_rate as usize * 60);
        let level = Arc::new(AtomicU32::new(0));

        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, channels, tx, level.clone())?,
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, channels, tx, level.clone())?,
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, channels, tx, level.clone())?,
            cpal::SampleFormat::I32 => build::<i32>(&device, &config, channels, tx, level.clone())?,
            other => return Err(anyhow!("unsupported microphone sample format {other:?}")),
        };
        stream.play()?;
        Ok(Self {
            _stream: Some(stream),
            rx: Some(rx),
            tape: None,
            sample_rate,
            level,
            cleared: Default::default(),
            from: Default::default(),
        })
    }

    /// A stand-in microphone that "hears" `samples` in real time, starting
    /// over at each [`clear`](Self::clear) and [`cue`](Self::cue). For testing
    /// without a device.
    pub fn simulated(samples: Vec<f32>, sample_rate: u32) -> Self {
        let (mut tx, rx) = rtrb::RingBuffer::new(sample_rate as usize * 60);
        let level = Arc::new(AtomicU32::new(0));
        let cleared = Arc::new(AtomicU32::new(0));
        let start: Arc<AtomicU32> = Default::default();
        let (lv, cl, st) = (level.clone(), cleared.clone(), start.clone());
        std::thread::spawn(move || {
            let (mut from, mut sent, mut seen) = (std::time::Instant::now(), 0usize, 0);
            let mut first = 0;
            while !tx.is_abandoned() {
                std::thread::sleep(std::time::Duration::from_millis(5));
                if cl.load(Ordering::Relaxed) != seen {
                    seen = cl.load(Ordering::Relaxed);
                    (from, sent) = (std::time::Instant::now(), 0);
                    let secs = f32::from_bits(st.load(Ordering::Relaxed));
                    first = (secs * sample_rate as f32) as usize;
                }
                let due = (from.elapsed().as_secs_f64() * sample_rate as f64) as usize;
                let mut peak = 0.0f32;
                for i in sent..due {
                    let s = samples.get(first + i).copied().unwrap_or(0.0);
                    peak = peak.max(s.abs());
                    let _ = tx.push(s);
                }
                sent = due;
                lv.store(peak.to_bits(), Ordering::Relaxed);
            }
        });
        Self {
            _stream: None,
            rx: Some(rx),
            tape: None,
            sample_rate,
            level,
            cleared,
            from: start,
        }
    }

    pub fn sample_rate(&self) -> u32 {
        self.sample_rate
    }

    /// Peak level of the most recent input block (0..1).
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    /// Move all captured samples into `out`.
    pub fn drain(&mut self, out: &mut Vec<f32>) {
        if let Some(t) = &self.tape {
            return t.take(out);
        }
        let Some(rx) = &mut self.rx else { return };
        if let Ok(chunk) = rx.read_chunk(rx.slots()) {
            let (a, b) = chunk.as_slices();
            out.extend_from_slice(a);
            out.extend_from_slice(b);
            chunk.commit_all();
        }
    }

    /// [`clear`](Self::clear) for a recording that starts `secs` into the
    /// song. A stand-in singer then sings from there.
    pub fn cue(&mut self, secs: f64) {
        self.from.store((secs as f32).to_bits(), Ordering::Relaxed);
        self.clear();
    }

    /// Stop listening, for a microphone that is no longer wanted. Closing it
    /// can block forever on some drivers.
    pub fn rest(&self) {
        if let Some(s) = &self._stream {
            let _ = s.pause();
        }
    }

    /// From now on take the microphone in on another thread, whether anyone
    /// [`drain`](Self::drain)s or not. `keep` gets every sample too.
    pub fn start_tape(&mut self, keep: impl FnMut(&[f32]) + Send + 'static) {
        if let Some(rx) = self.rx.take() {
            self.tape = Some(Tape::start(rx, keep));
        }
    }

    /// End that, and move what is left into `out`.
    pub fn stop_tape(&mut self, out: &mut Vec<f32>) {
        if let Some(t) = self.tape.take() {
            self.rx = t.end(out);
        }
    }

    /// Discard anything captured so far.
    pub fn clear(&mut self) {
        self.cleared.fetch_add(1, Ordering::Relaxed);
        self.stop_tape(&mut Vec::new());
        let Some(rx) = &mut self.rx else { return };
        if let Ok(chunk) = rx.read_chunk(rx.slots()) {
            chunk.commit_all();
        }
    }
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    channels: usize,
    mut tx: rtrb::Producer<f32>,
    level: Arc<AtomicU32>,
) -> Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let stream = device.build_input_stream(
        config,
        move |data: &[T], _| {
            let mut peak = 0.0f32;
            for frame in data.chunks(channels) {
                let s = frame.iter().map(|x| x.to_sample::<f32>()).sum::<f32>() / channels as f32;
                peak = peak.max(s.abs());
                let _ = tx.push(s); // drop on overflow rather than block
            }
            level.store(peak.to_bits(), Ordering::Relaxed);
        },
        |e| eprintln!("microphone error: {e}"),
        None,
    )?;
    Ok(stream)
}
