//! Real-time playback engine.
//!
//! Threading model
//! ---------------
//! * The UI thread owns an [`Engine`] handle and sends [`Command`]s through a
//!   lock-free SPSC ring buffer (`rtrb`).
//! * The audio callback owns a [`Renderer`]. It never locks, never allocates
//!   and never frees: replaced tracks are sent *back* through a second ring
//!   buffer and dropped on the UI thread in [`Engine::collect_garbage`].
//! * State flows back to the UI through atomics in [`EngineStatus`].
//!
//! Signal path: track (source rate) → WSOLA (tempo) → gain ramp (click-free
//! pause/play) → linear resampler (source rate → device rate) → device.

use std::sync::atomic::{fence, AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

use super::buffer::SharedTrack;
use crate::dsp::wsola::Wsola;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VocalMode {
    Original,
    /// Centre-cancelled (vocals reduced) — sing over it.
    Karaoke,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionMode {
    /// Repeat forever until changed.
    Loop,
    /// Play once, then pause and bump `segments_finished`.
    Once,
}

/// What the audio thread hands back to be freed elsewhere.
type Garbage = (Option<SharedTrack>, Option<Box<Wsola>>);

/// A span of the song in *source* frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Region {
    pub start: usize,
    pub end: usize,
    pub mode: RegionMode,
}

pub enum Command {
    /// Built by [`Engine::load`], which prepares the stretcher off the
    /// audio thread.
    Load(SharedTrack, Box<Wsola>),
    Play,
    Pause,
    Seek(usize),
    /// Set (or clear) the active region. Does not move the playhead.
    SetRegion(Option<Region>),
    /// Set the region, jump to its start and play.
    PlayRegion(Region),
    SetSpeed(f64),
    /// Transpose by this many semitones (-12..=12) without changing tempo.
    SetPitch(f64),
    SetVocal(VocalMode),
    SetVolume(f32),
    /// Strike a note of this many hertz, like a key on a piano. It is heard
    /// over the song, or without one, and fades by itself.
    Strike(f32),
}

/// Which part of the song is heard when. Written once per audio block.
#[derive(Clone, Copy, Default)]
struct Clock {
    /// Song position, in source frames, of the block's first sample.
    first: f64,
    /// Position just after its last sample.
    last: f64,
    /// Where this stretch of playback began: a seek, a start or a loop.
    from: f64,
    /// Source frames per second of real time.
    rate: f64,
    /// When the first sample reaches the ear, in seconds since `epoch`.
    heard: f64,
}

impl Clock {
    /// The position heard at `now`.
    fn at(&self, now: f64) -> f64 {
        let p = self.first + (now - self.heard) * self.rate;
        // Not yet heard after a jump: wait at its start instead of showing
        // what came before. Late next block: wait for it.
        p.min(self.last).max(self.from)
    }
}

/// Lock-free state published by the audio thread.
pub struct EngineStatus {
    /// `Clock` as f64 bits. `turn` is odd while it is being written, so a
    /// reader can tell that it got half of an old one and try again.
    clock: [AtomicU64; 5],
    turn: AtomicU64,
    epoch: Instant,
    /// Seconds from writing a sample to hearing it, as f32 bits.
    delay: AtomicU32,
    playing: AtomicBool,
    loaded: AtomicBool,
    segments_finished: AtomicU64,
    /// Output peak of the last callback, as f32 bits.
    peak: AtomicU32,
}

impl Default for EngineStatus {
    fn default() -> Self {
        Self {
            clock: Default::default(),
            turn: AtomicU64::new(0),
            epoch: Instant::now(),
            delay: AtomicU32::new(0),
            playing: AtomicBool::new(false),
            loaded: AtomicBool::new(false),
            segments_finished: AtomicU64::new(0),
            peak: AtomicU32::new(0),
        }
    }
}

impl EngineStatus {
    fn set_clock(&self, c: Clock) {
        let turn = self.turn.load(Ordering::Relaxed);
        self.turn.store(turn + 1, Ordering::Relaxed);
        fence(Ordering::Release);
        for (a, v) in self
            .clock
            .iter()
            .zip([c.first, c.last, c.from, c.rate, c.heard])
        {
            a.store(v.to_bits(), Ordering::Relaxed);
        }
        self.turn.store(turn + 2, Ordering::Release);
    }

    fn clock(&self) -> Clock {
        loop {
            let turn = self.turn.load(Ordering::Acquire);
            let v = |i: usize| f64::from_bits(self.clock[i].load(Ordering::Relaxed));
            let c = Clock {
                first: v(0),
                last: v(1),
                from: v(2),
                rate: v(3),
                heard: v(4),
            };
            fence(Ordering::Acquire);
            if turn % 2 == 0 && self.turn.load(Ordering::Relaxed) == turn {
                return c;
            }
            std::hint::spin_loop();
        }
    }

    /// The song position being heard right now, in source frames.
    pub fn position(&self) -> usize {
        self.clock().at(self.epoch.elapsed().as_secs_f64()).max(0.0) as usize
    }
    /// Seconds between handing sound to the device and hearing it, as far as
    /// the device knows. Wireless headphones add more.
    pub fn delay(&self) -> f64 {
        f32::from_bits(self.delay.load(Ordering::Relaxed)) as f64
    }
    pub fn is_playing(&self) -> bool {
        self.playing.load(Ordering::Relaxed)
    }
    pub fn is_loaded(&self) -> bool {
        self.loaded.load(Ordering::Relaxed)
    }
    /// Monotonic counter; compare against a remembered value to detect
    /// "the region I asked for has finished playing".
    pub fn segments_finished(&self) -> u64 {
        self.segments_finished.load(Ordering::Acquire)
    }
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }
}

/// Lives inside the audio callback.
pub struct Renderer {
    track: Option<SharedTrack>,
    wsola: Option<Box<Wsola>>,
    vocal: VocalMode,
    region: Option<Region>,
    speed: f64,
    /// Pitch ratio, 2^(semitones/12).
    pitch: f64,
    volume: f32,

    /// Whether the transport is running (we still render the fade-out tail
    /// after a pause until `gain` hits zero).
    running: bool,
    gain: f32,
    gain_step: f32,
    finish_after_fade: bool,
    /// Where the current stretch of playback began, in source frames.
    from: f64,

    // Linear resampler state.
    step: f64,
    phase: f64,
    a: [f32; 2],
    b: [f32; 2],

    commands: rtrb::Consumer<Command>,
    garbage: rtrb::Producer<Garbage>,
    status: Arc<EngineStatus>,
    device_rate: u32,

    // The struck note: how far through its wave, how far per sample, how loud.
    note_at: f32,
    note_step: f32,
    note: f32,
    note_want: f32,
}

impl Renderer {
    fn new(
        device_rate: u32,
        commands: rtrb::Consumer<Command>,
        garbage: rtrb::Producer<Garbage>,
        status: Arc<EngineStatus>,
    ) -> Self {
        Self {
            track: None,
            wsola: None,
            vocal: VocalMode::Original,
            region: None,
            speed: 1.0,
            pitch: 1.0,
            volume: 1.0,
            running: false,
            gain: 0.0,
            // 8 ms fades.
            gain_step: 1.0 / (0.008 * device_rate as f32),
            finish_after_fade: false,
            from: 0.0,
            step: 1.0,
            phase: 0.0,
            a: [0.0; 2],
            b: [0.0; 2],
            commands,
            garbage,
            status,
            device_rate,
            note_at: 0.0,
            note_step: 0.0,
            note: 0.0,
            note_want: 0.0,
        }
    }

    fn handle_commands(&mut self) {
        while let Ok(cmd) = self.commands.pop() {
            match cmd {
                Command::Load(track, mut wsola) => {
                    wsola.reset(0.0);
                    // Hand the old song back to be freed off the RT thread.
                    let old = (self.track.replace(track), self.wsola.replace(wsola));
                    let _ = self.garbage.push(old);
                    self.phase = 0.0;
                    self.a = [0.0; 2];
                    self.b = [0.0; 2];
                    self.region = None;
                    self.running = false;
                    self.gain = 0.0;
                    self.from = 0.0;
                    self.apply_rate();
                    self.status.loaded.store(true, Ordering::Relaxed);
                }
                Command::Play => {
                    if self.track.is_some() {
                        self.running = true;
                        self.finish_after_fade = false;
                    }
                }
                Command::Pause => self.running = false,
                Command::Seek(f) => {
                    if let Some(w) = &mut self.wsola {
                        w.set_position(f as f64);
                    }
                    self.from = f as f64;
                }
                Command::SetRegion(r) => self.region = r,
                Command::PlayRegion(r) => {
                    self.region = Some(r);
                    if let Some(w) = &mut self.wsola {
                        w.set_position(r.start as f64);
                    }
                    self.from = r.start as f64;
                    if self.track.is_some() {
                        self.running = true;
                        self.finish_after_fade = false;
                    }
                }
                Command::SetSpeed(s) => {
                    self.speed = s;
                    self.apply_rate();
                }
                Command::SetPitch(semitones) => {
                    self.pitch = 2f64.powf(semitones.clamp(-12.0, 12.0) / 12.0);
                    self.apply_rate();
                }
                Command::SetVocal(v) => self.vocal = v,
                Command::Strike(hz) => {
                    self.note_step = hz.clamp(20.0, 5000.0) / self.device_rate as f32;
                    self.note_want = 0.22 * self.volume.min(1.0);
                }
                Command::SetVolume(v) => self.volume = v.clamp(0.0, 2.0),
            }
        }
    }

    /// Transposition = time-stretch then resample. Reading the stretched
    /// signal `pitch` times faster raises pitch by `pitch` and tempo by
    /// `pitch`, so WSOLA runs at `speed / pitch` to cancel the tempo change.
    fn apply_rate(&mut self) {
        let rate = self
            .track
            .as_ref()
            .map_or(self.device_rate, |t| t.original.sample_rate);
        self.step = rate as f64 / self.device_rate as f64 * self.pitch;
        if let Some(w) = &mut self.wsola {
            w.set_speed(self.speed / self.pitch);
        }
    }

    /// Next frame at the *source* sample rate.
    fn next_source_frame(&mut self) -> [f32; 2] {
        let (Some(track), Some(w)) = (&self.track, &mut self.wsola) else {
            return [0.0; 2];
        };
        if self.gain <= 0.0 && !self.running {
            return [0.0; 2];
        }

        if w.needs_hop() {
            let len = track.original.len();
            let pos = w.position();
            if let Some(r) = self.region {
                if pos >= r.end as f64 {
                    match r.mode {
                        RegionMode::Loop => {
                            w.set_position(r.start as f64);
                            self.from = r.start as f64;
                        }
                        RegionMode::Once => {
                            if self.running {
                                self.running = false;
                                self.finish_after_fade = true;
                            }
                        }
                    }
                }
            }
            if pos >= len as f64 && self.running {
                self.running = false;
                self.finish_after_fade = true;
            }
            let src = match self.vocal {
                VocalMode::Original => &track.original,
                VocalMode::Karaoke => &track.karaoke,
            };
            w.hop(src);
        }
        let f = w.pop();

        // Click-free transport via a short linear gain ramp.
        let target = if self.running { 1.0 } else { 0.0 };
        if self.gain < target {
            self.gain = (self.gain + self.gain_step).min(1.0);
        } else if self.gain > target {
            self.gain = (self.gain - self.gain_step).max(0.0);
            if self.gain == 0.0 && self.finish_after_fade {
                self.finish_after_fade = false;
                self.status
                    .segments_finished
                    .fetch_add(1, Ordering::Release);
            }
        }
        let g = self.gain * self.volume;
        [f[0] * g, f[1] * g]
    }

    /// The next sample of the struck note.
    fn strike(&mut self) -> f32 {
        if self.note_want < 1e-4 && self.note < 1e-4 {
            return 0.0;
        }
        // Rises in a few milliseconds, so it does not click; then dies away
        // in about a second.
        self.note += (self.note_want - self.note) * (400.0 / self.device_rate as f32);
        self.note_want *= 1.0 - 3.5 / self.device_rate as f32;
        self.note_at = (self.note_at + self.note_step).fract();
        let w = self.note_at * std::f32::consts::TAU;
        self.note * (w.sin() + 0.35 * (2.0 * w).sin() + 0.12 * (3.0 * w).sin())
    }

    /// `delay`: seconds until the first sample of `out` is heard.
    fn render<T: SizedSample + FromSample<f32>>(
        &mut self,
        out: &mut [T],
        channels: usize,
        delay: f64,
    ) {
        self.handle_commands();
        let now = self.status.epoch.elapsed().as_secs_f64();
        let first = self.wsola.as_ref().map_or(0.0, |w| w.next_sample());
        let mut peak = 0.0f32;
        for frame in out.chunks_mut(channels) {
            let n = self.strike();
            let s = [
                self.a[0] + (self.b[0] - self.a[0]) * self.phase as f32 + n,
                self.a[1] + (self.b[1] - self.a[1]) * self.phase as f32 + n,
            ];
            self.phase += self.step;
            while self.phase >= 1.0 {
                self.phase -= 1.0;
                self.a = self.b;
                self.b = self.next_source_frame();
            }
            peak = peak.max(s[0].abs()).max(s[1].abs());
            for (c, o) in frame.iter_mut().enumerate() {
                *o = T::from_sample(s[c.min(1)]);
            }
        }
        if let Some(w) = &self.wsola {
            let last = w.next_sample();
            let secs = (out.len() / channels.max(1)) as f64 / self.device_rate as f64;
            // Measured, so it is right for every speed and pitch. A block with
            // a loop in it starts over from the loop's start.
            let first = if last < first { self.from } else { first };
            self.status.set_clock(Clock {
                first,
                last,
                from: self.from,
                rate: (last - first) / secs.max(1e-6),
                heard: now + delay,
            });
            self.status
                .delay
                .store((delay as f32).to_bits(), Ordering::Relaxed);
        }
        self.status.playing.store(self.running, Ordering::Relaxed);
        self.status.peak.store(peak.to_bits(), Ordering::Relaxed);
    }
}

/// UI-side handle. Not `Send` on every platform (holds the cpal stream), so
/// keep it on the thread that created it.
pub struct Engine {
    _stream: Option<cpal::Stream>,
    /// The device in use. Empty for a silent engine.
    pub device: String,
    commands: rtrb::Producer<Command>,
    garbage: rtrb::Consumer<Garbage>,
    status: Arc<EngineStatus>,
    device_rate: u32,
}

impl Engine {
    /// Play through the device called `name`; see [`super::devices`].
    pub fn new(name: &str) -> Result<Self> {
        let device = super::devices::output(name)?;
        let supported = device.default_output_config()?;
        let format = supported.sample_format();
        let config: cpal::StreamConfig = supported.into();
        let channels = config.channels as usize;
        let device_rate = config.sample_rate.0;

        let (cmd_tx, cmd_rx) = rtrb::RingBuffer::new(256);
        let (gb_tx, gb_rx) = rtrb::RingBuffer::new(16);
        let status = Arc::new(EngineStatus::default());
        let renderer = Renderer::new(device_rate, cmd_rx, gb_tx, status.clone());

        let err_fn = |e| eprintln!("audio output error: {e}");
        let stream = match format {
            cpal::SampleFormat::F32 => build::<f32>(&device, &config, renderer, channels, err_fn)?,
            cpal::SampleFormat::I16 => build::<i16>(&device, &config, renderer, channels, err_fn)?,
            cpal::SampleFormat::U16 => build::<u16>(&device, &config, renderer, channels, err_fn)?,
            cpal::SampleFormat::I32 => build::<i32>(&device, &config, renderer, channels, err_fn)?,
            other => return Err(anyhow!("unsupported output sample format {other:?}")),
        };
        stream.play()?;
        Ok(Self {
            _stream: Some(stream),
            device: device.name().unwrap_or_default(),
            commands: cmd_tx,
            garbage: gb_rx,
            status,
            device_rate,
        })
    }

    /// An engine that keeps time but makes no sound, for testing without a
    /// device.
    pub fn silent() -> Self {
        let device_rate = 48_000;
        let (commands, cmd_rx) = rtrb::RingBuffer::new(256);
        let (gb_tx, garbage) = rtrb::RingBuffer::new(16);
        let status = Arc::new(EngineStatus::default());
        let mut r = Renderer::new(device_rate, cmd_rx, gb_tx, status.clone());
        std::thread::spawn(move || {
            let from = std::time::Instant::now();
            let mut done = 0;
            let mut block = [0.0f32; 960];
            while !r.commands.is_abandoned() {
                while done < (from.elapsed().as_secs_f64() * device_rate as f64) as usize {
                    r.render(&mut block, 2, 0.0);
                    done += 480;
                }
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        });
        Self {
            _stream: None,
            device: String::new(),
            commands,
            garbage,
            status,
            device_rate,
        }
    }

    pub fn send(&mut self, cmd: Command) {
        // The queue holds 256 commands; the UI never sends that many per frame.
        let _ = self.commands.push(cmd);
    }

    pub fn load(&mut self, track: SharedTrack) {
        let wsola = Box::new(Wsola::new(track.original.sample_rate));
        self.send(Command::Load(track, wsola));
    }

    pub fn status(&self) -> &Arc<EngineStatus> {
        &self.status
    }

    pub fn device_rate(&self) -> u32 {
        self.device_rate
    }

    /// Drop tracks the audio thread has released. Call once per UI frame.
    pub fn collect_garbage(&mut self) {
        while self.garbage.pop().is_ok() {}
    }
}

fn build<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    mut renderer: Renderer,
    channels: usize,
    err_fn: impl FnMut(cpal::StreamError) + Send + 'static,
) -> Result<cpal::Stream> {
    Ok(device.build_output_stream(
        config,
        move |data: &mut [T], info| {
            let t = info.timestamp();
            let delay = t.playback.duration_since(&t.callback);
            // Some drivers report nonsense; no real device takes a second.
            let delay = delay.map_or(0.0, |d| d.as_secs_f64().min(1.0));
            renderer.render(data, channels, delay)
        },
        err_fn,
        None,
    )?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::buffer::{AudioBuffer, Track};

    fn zero_crossing_hz(x: &[f32], rate: u32) -> f64 {
        let crossings = x.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        crossings as f64 / (x.len() as f64 / rate as f64)
    }

    /// Render `secs` of a 440 Hz tone with the given transpose and speed.
    /// Returns (measured Hz, source seconds consumed).
    fn run(semitones: f64, speed: f64, secs: f64) -> (f64, f64) {
        let rate = 44_100u32;
        let n = rate as usize * 20;
        let tone: Vec<f32> = (0..n)
            .map(|i| (2.0 * std::f32::consts::PI * 440.0 * i as f32 / rate as f32).sin() * 0.5)
            .collect();
        let buf = AudioBuffer::new(rate, vec![tone.clone(), tone]);
        let track = Arc::new(Track {
            original: buf.clone(),
            karaoke: buf,
        });
        let (mut tx, rx) = rtrb::RingBuffer::new(16);
        let (gtx, _grx) = rtrb::RingBuffer::new(4);
        let status = Arc::new(EngineStatus::default());
        let mut r = Renderer::new(48_000, rx, gtx, status.clone());
        for c in [
            Command::Load(track, Box::new(Wsola::new(rate))),
            Command::SetSpeed(speed),
            Command::SetPitch(semitones),
            Command::Play,
        ] {
            let _ = tx.push(c);
        }
        let mut out = vec![0.0f32; (48_000.0 * secs) as usize * 2];
        r.render(&mut out, 2, 0.0);
        let left: Vec<f32> = out.chunks(2).skip(4800).map(|f| f[0]).collect(); // skip fade-in
        let consumed = status.clock().last / rate as f64;
        (zero_crossing_hz(&left, 48_000), consumed)
    }

    #[test]
    fn transpose_changes_pitch_not_tempo() {
        let (hz, used) = run(0.0, 1.0, 4.0);
        assert!((hz - 440.0).abs() < 5.0, "{hz}");
        assert!((used - 4.0).abs() < 0.15, "{used}");

        let (hz, used) = run(12.0, 1.0, 4.0);
        assert!((hz - 880.0).abs() < 10.0, "up an octave: {hz}");
        assert!((used - 4.0).abs() < 0.15, "tempo kept: {used}");

        let (hz, used) = run(-5.0, 0.7, 4.0);
        let want = 440.0 * 2f64.powf(-5.0 / 12.0);
        assert!((hz - want).abs() < 5.0, "down 5 semitones: {hz} vs {want}");
        assert!((used - 2.8).abs() < 0.15, "70% speed kept: {used}");
    }

    #[test]
    fn a_struck_note_sounds_alone_and_fades() {
        let (mut tx, rx) = rtrb::RingBuffer::new(16);
        let (gtx, _grx) = rtrb::RingBuffer::new(4);
        let mut r = Renderer::new(48_000, rx, gtx, Default::default());
        let _ = tx.push(Command::Strike(440.0));
        let mut out = vec![0.0f32; 48_000 * 4 * 2];
        r.render(&mut out, 2, 0.0);
        let left: Vec<f32> = out.chunks(2).map(|f| f[0]).collect();
        let loud = |a: usize, b: usize| left[a..b].iter().fold(0f32, |m, x| m.max(x.abs()));
        assert!(loud(2_000, 10_000) > 0.1);
        assert!(loud(180_000, 192_000) < 0.001);
        assert!((zero_crossing_hz(&left[2_000..50_000], 48_000) - 440.0).abs() < 3.0);
        let jump = left
            .windows(2)
            .fold(0f32, |m, w| m.max((w[1] - w[0]).abs()));
        assert!(jump < 0.03, "{jump}");
    }

    fn rig() -> (Renderer, rtrb::Producer<Command>, Arc<EngineStatus>) {
        let buf = AudioBuffer::new(48_000, vec![vec![0.1; 48_000 * 20]]);
        let track = Arc::new(Track {
            original: buf.clone(),
            karaoke: buf,
        });
        let (mut tx, rx) = rtrb::RingBuffer::new(16);
        let (gtx, _) = rtrb::RingBuffer::new(4);
        let status = Arc::new(EngineStatus::default());
        let r = Renderer::new(48_000, rx, gtx, status.clone());
        let _ = tx.push(Command::Load(track, Box::new(Wsola::new(48_000))));
        (r, tx, status)
    }

    #[test]
    fn the_clock_shows_what_is_heard_not_what_is_prepared() {
        for speed in [0.5, 1.0, 1.25] {
            let (mut r, mut tx, status) = rig();
            let _ = tx.push(Command::SetSpeed(speed));
            let _ = tx.push(Command::Play);
            let mut out = vec![0.0f32; 960]; // 10 ms
            for _ in 0..200 {
                r.render(&mut out, 2, 0.08);
            }
            let c = status.clock();
            // The last block starts 1.99 s in, and is heard 80 ms after that.
            let at = |t: f64| c.at(c.heard + t) / 48_000.0;
            assert!((at(0.0) - 1.99 * speed).abs() < 0.005, "{}", at(0.0));
            assert!((at(-0.08) - 1.91 * speed).abs() < 0.005, "{}", at(-0.08));
            // It never runs past the sound that exists.
            assert!((at(5.0) - 2.0 * speed).abs() < 0.005, "{}", at(5.0));
        }
    }

    #[test]
    fn a_seek_shows_its_target_at_once_and_never_what_came_before() {
        let (mut r, mut tx, status) = rig();
        let _ = tx.push(Command::Play);
        let mut out = vec![0.0f32; 960];
        for _ in 0..33 {
            r.render(&mut out, 2, 0.1);
        }
        let _ = tx.push(Command::Pause);
        r.render(&mut out, 2, 0.1);
        r.render(&mut out, 2, 0.1);
        let _ = tx.push(Command::Seek(480_000));
        r.render(&mut out, 2, 0.1);
        assert_eq!(status.position(), 480_000, "paused");
        let _ = tx.push(Command::PlayRegion(Region {
            start: 96_000,
            end: 144_000,
            mode: RegionMode::Loop,
        }));
        for i in 0..250 {
            r.render(&mut out, 2, 0.1);
            let p = status.position();
            assert!((96_000..145_500).contains(&p), "block {i}: {p}");
        }
    }
}
