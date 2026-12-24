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
use std::sync::{Arc, Mutex};
use std::time::Instant;

use anyhow::{anyhow, Result};
use cpal::traits::{DeviceTrait, StreamTrait};
use cpal::{FromSample, SizedSample};

use super::buffer::{AudioBuffer, Quiet, SharedTrack, Track};
use crate::dsp::eq::Equaliser;
use crate::dsp::karaoke::Cancel;
use crate::dsp::wsola::Wsola;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VocalMode {
    Original,
    /// Centre-cancelled (vocals reduced) — sing over it.
    Karaoke,
}

impl VocalMode {
    fn of(self, t: &Track) -> &AudioBuffer {
        match self {
            VocalMode::Karaoke => match &t.quiet {
                Quiet::Other(b) => b,
                _ => &t.original,
            },
            VocalMode::Original => &t.original,
        }
    }
}

/// Whether songs are brought to one loudness.
#[derive(Clone, Copy)]
struct Level(bool);

impl Level {
    fn of(self, t: &Track) -> f32 {
        if self.0 {
            t.gain
        } else {
            1.0
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegionMode {
    /// Repeat forever until changed.
    Loop,
    /// Play once, then pause and bump `segments_finished`.
    Once,
}

/// What the audio thread hands back to be freed elsewhere.
type Garbage = (Option<SharedTrack>, Option<Box<Wsola>>, Option<Tones>);

/// Voices to be heard beside the song: what is heard of the track without the
/// singer. It has the speed and key in it already.
pub struct Beside {
    pub track: SharedTrack,
    /// Where in the song it begins, in seconds, and at what speed it was sung.
    pub start: f64,
    pub speed: f64,
}

/// Notes for the engine to hum: from and to in source frames, and hertz.
pub type Tones = Arc<Vec<(f64, f64, f32)>>;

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
    /// What to go on with when this song ends, without a gap. See
    /// [`Engine::follow`].
    Follow(Option<(SharedTrack, Box<Wsola>)>),
    /// Seconds over which one song fades into the next. 0: no fade.
    Crossfade(f32),
    /// Play every song equally loud.
    Level(bool),
    /// Decibels for each band of [`crate::dsp::eq::BANDS`].
    Equalise([f32; 10]),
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
    /// Hum these notes along with the song, in its key and at its speed, until
    /// told otherwise or another song begins.
    Hum(Option<Tones>),
    /// Play these voices along with the song, until told otherwise or another
    /// song begins. The song is turned down for them as in a finished mix.
    With(Option<Beside>),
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
    ended: AtomicU64,
    /// How often one song has gone over into the next by itself.
    followed: AtomicU64,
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
            ended: AtomicU64::new(0),
            followed: AtomicU64::new(0),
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
    /// Counts the songs that began by themselves after another.
    /// Songs that came to their own end with nothing to go on with. A line
    /// played by itself is not counted, even the last one.
    pub fn ended(&self) -> u64 {
        self.ended.load(Ordering::Acquire)
    }

    pub fn followed(&self) -> u64 {
        self.followed.load(Ordering::Acquire)
    }
    pub fn peak(&self) -> f32 {
        f32::from_bits(self.peak.load(Ordering::Relaxed))
    }
}

/// How loud the song is with recorded voices over it.
pub const SONG_UNDER_VOICES: f32 = 0.6;

/// Lives inside the audio callback.
pub struct Renderer {
    track: Option<SharedTrack>,
    wsola: Option<Box<Wsola>>,
    vocal: VocalMode,
    /// Takes the voice out; `quiet` is how far, 0 to 1.
    cancel: Cancel,
    cancel_rate: u32,
    quiet: f32,
    /// The song to go on with, and the one fading out.
    next: Option<(SharedTrack, Box<Wsola>)>,
    tail: Option<(SharedTrack, Box<Wsola>)>,
    tail_gain: f32,
    crossfade: f32,
    eq: Equaliser,
    level: Level,
    region: Option<Region>,
    speed: f64,
    /// Pitch ratio, 2^(semitones/12).
    pitch: f64,
    volume: f32,

    /// Whether the transport is running (we still render the fade-out tail
    /// after a pause until `gain` hits zero).
    running: bool,
    /// A segment ended in this block; told once the block is done.
    finished: bool,
    /// It is the end of the song, not of a region.
    over: bool,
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

    // The hummed part: the notes, the next one to end, and the same as above.
    tones: Option<Tones>,
    tone: usize,
    hum_at: f32,
    hum_step: f32,
    hum: f32,

    // The voices beside the song, the next frame of them, and how loud.
    beside: Option<Beside>,
    beside_at: f64,
    beside_gain: f32,
    beside_leaves: bool,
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
            cancel: Cancel::new(device_rate),
            cancel_rate: device_rate,
            quiet: 0.0,
            next: None,
            tail: None,
            tail_gain: 0.0,
            crossfade: 0.0,
            eq: Equaliser::new(device_rate),
            level: Level(false),
            region: None,
            speed: 1.0,
            pitch: 1.0,
            volume: 1.0,
            running: false,
            finished: false,
            over: false,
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
            tones: None,
            tone: 0,
            hum_at: 0.0,
            hum_step: 0.0,
            hum: 0.0,
            beside: None,
            beside_at: 0.0,
            beside_gain: 0.0,
            beside_leaves: false,
        }
    }

    fn handle_commands(&mut self) {
        while let Ok(cmd) = self.commands.pop() {
            match cmd {
                Command::Follow(next) => {
                    let old = std::mem::replace(&mut self.next, next);
                    self.release(old);
                }
                Command::Crossfade(secs) => self.crossfade = secs.clamp(0.0, 12.0),
                Command::Level(on) => self.level = Level(on),
                Command::Equalise(db) => self.eq.set(&db),
                Command::Hum(tones) => self.set_tones(tones),
                // They fade out first.
                Command::With(None) => self.beside_leaves = true,
                Command::With(voices) => self.set_beside(voices),
                Command::Load(track, mut wsola) => {
                    self.set_tones(None);
                    self.set_beside(None);
                    let (next, tail) = (self.next.take(), self.tail.take());
                    self.release(next);
                    self.release(tail);
                    wsola.reset(0.0);
                    // Hand the old song back to be freed off the RT thread.
                    let old = (self.track.replace(track), self.wsola.replace(wsola));
                    let _ = self.garbage.push((old.0, old.1, None));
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
                    let tail = self.tail.take();
                    self.release(tail);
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

    fn set_tones(&mut self, tones: Option<Tones>) {
        if let Some(old) = std::mem::replace(&mut self.tones, tones) {
            if let Err(rtrb::PushError::Full(old)) = self.garbage.push((None, None, Some(old))) {
                std::mem::forget(old);
            }
        }
        self.tone = 0;
    }

    fn set_beside(&mut self, voices: Option<Beside>) {
        if let Some(old) = std::mem::replace(&mut self.beside, voices) {
            let old = (Some(old.track), None, None);
            if let Err(rtrb::PushError::Full(old)) = self.garbage.push(old) {
                std::mem::forget(old);
            }
        }
        self.beside_gain = 0.0;
        self.beside_leaves = false;
    }

    /// Where the voices should be with the song at `pos`, and how much faster
    /// or slower than normal they go to get there. Far off, they jump.
    fn steer_beside(&mut self, pos: f64) -> f64 {
        if self.beside_leaves && self.beside_gain == 0.0 {
            self.set_beside(None);
        }
        let (Some(b), Some(t)) = (&self.beside, &self.track) else {
            return 1.0;
        };
        let rate = VocalMode::Karaoke.of(&b.track).sample_rate as f64;
        let want = (pos / t.original.sample_rate as f64 - b.start) / b.speed;
        let off = want - self.beside_at / rate;
        if off.abs() > 0.03 {
            self.beside_at = want * rate;
            self.beside_gain = 0.0;
            return 1.0;
        }
        // Stretching moves the song about by some milliseconds. Following each
        // step would click; this much is not heard.
        1.0 + (off * 0.5).clamp(-0.002, 0.002)
    }

    /// The next sample of the voices beside the song, and what the song is
    /// turned down to.
    fn sing_beside(&mut self, hurry: f64) -> (f32, f32) {
        let Some(b) = &self.beside else {
            return (0.0, 1.0);
        };
        let x = VocalMode::Karaoke.of(&b.track);
        let at = self.beside_at;
        self.beside_at += x.sample_rate as f64 / self.device_rate as f64 * hurry;
        let step = match self.beside_leaves {
            true => -self.gain_step,
            false => self.gain_step,
        };
        self.beside_gain = (self.beside_gain + step).clamp(0.0, 1.0);
        let mut v = 0.0;
        if at >= 0.0 {
            let (i, f) = (at as usize, at.fract() as f32);
            let c = &x.channels[0];
            if let (Some(p), Some(q)) = (c.get(i), c.get(i + 1)) {
                v = p + (q - p) * f;
            }
        }
        let under = 1.0 - (1.0 - SONG_UNDER_VOICES) * self.beside_gain;
        (v * self.beside_gain * self.gain * self.volume, under)
    }

    /// The next sample of the hummed part, at `pos` in the song.
    fn hum(&mut self, pos: f64) -> f32 {
        let Some(tones) = &self.tones else {
            return 0.0;
        };
        while tones.get(self.tone).is_some_and(|t| t.1 <= pos) {
            self.tone += 1;
        }
        let on = tones.get(self.tone).filter(|t| t.0 <= pos);
        if let Some(t) = on {
            let step = t.2 * self.pitch as f32 / self.device_rate as f32;
            // A quick slide between notes, as a voice would.
            self.hum_step = if self.hum < 1e-3 {
                step
            } else {
                self.hum_step + (step - self.hum_step) * (200.0 / self.device_rate as f32)
            };
        }
        let want = if on.is_some() { 0.13 } else { 0.0 };
        self.hum += (want - self.hum) * (120.0 / self.device_rate as f32);
        self.hum_at = (self.hum_at + self.hum_step).fract();
        let w = self.hum_at * std::f32::consts::TAU;
        let v = w.sin() + 0.4 * (2.0 * w).sin() + 0.2 * (3.0 * w).sin();
        v * self.hum * self.gain * self.volume
    }

    /// Have a song freed off this thread.
    fn release(&mut self, old: Option<(SharedTrack, Box<Wsola>)>) {
        if let Some((t, w)) = old {
            if let Err(rtrb::PushError::Full(old)) = self.garbage.push((Some(t), Some(w), None)) {
                // Freeing here could stutter; losing it is only memory.
                std::mem::forget(old);
            }
        }
    }

    /// Go on with the next song. The old one fades out behind it.
    fn go_on(&mut self, fade: bool) {
        let Some((track, mut wsola)) = self.next.take() else {
            return;
        };
        wsola.start(self.vocal.of(&track));
        let old = self.track.replace(track).zip(self.wsola.replace(wsola));
        if fade {
            let before = std::mem::replace(&mut self.tail, old);
            self.tail_gain = 1.0;
            self.release(before);
        } else {
            self.release(old);
        }
        self.from = 0.0;
        self.set_tones(None);
        self.set_beside(None);
        self.apply_rate();
        self.status.followed.fetch_add(1, Ordering::Release);
    }

    /// Transposition = time-stretch then resample. Reading the stretched
    /// signal `pitch` times faster raises pitch by `pitch` and tempo by
    /// `pitch`, so WSOLA runs at `speed / pitch` to cancel the tempo change.
    fn apply_rate(&mut self) {
        let rate = self
            .track
            .as_ref()
            .map_or(self.device_rate, |t| t.original.sample_rate);
        if rate != self.cancel_rate {
            self.cancel_rate = rate;
            self.cancel = Cancel::new(rate);
        }
        self.step = rate as f64 / self.device_rate as f64 * self.pitch;
        let both = self
            .wsola
            .iter_mut()
            .chain(self.tail.iter_mut().map(|t| &mut t.1));
        for w in both {
            w.set_speed(self.speed / self.pitch);
        }
    }

    /// Next frame at the *source* sample rate.
    fn next_source_frame(&mut self) -> [f32; 2] {
        if self.next.is_some() && self.region.is_none() && self.running {
            if let (Some(t), Some(w), Some(n)) = (&self.track, &self.wsola, &self.next) {
                let left = t.original.len() as f64 - w.next_sample();
                // Two songs share one resampler, so only songs of one rate
                // can fade into each other.
                let rate = t.original.sample_rate;
                let same = rate == n.0.original.sample_rate;
                let fade = if same { self.crossfade as f64 } else { 0.0 };
                if left <= fade * rate as f64 {
                    self.go_on(fade > 0.0);
                }
            }
        }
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
                                self.over = false;
                                self.finish_after_fade = true;
                            }
                        }
                    }
                }
            }
            if pos >= len as f64 && self.running && self.next.is_none() {
                self.running = false;
                self.over = true;
                self.finish_after_fade = true;
            }
            w.hop(self.vocal.of(track));
        }
        let mut f = w.pop().map(|x| x * self.level.of(track));
        let mut quiet = matches!(track.quiet, Quiet::Cancel);
        if let Some((track, w)) = &mut self.tail {
            if w.needs_hop() {
                w.hop(self.vocal.of(track));
            }
            let step = 1.0 / (self.crossfade.max(0.05) * track.original.sample_rate as f32);
            self.tail_gain -= step;
            // Equal power: the sum stays as loud as either song.
            let turn = self.tail_gain.max(0.0) * std::f32::consts::FRAC_PI_2;
            quiet |= matches!(track.quiet, Quiet::Cancel);
            let old = w.pop();
            for (x, o) in f.iter_mut().zip(old) {
                *x = *x * turn.cos() + o * self.level.of(track) * turn.sin();
            }
            if self.tail_gain <= 0.0 {
                let done = self.tail.take();
                self.release(done);
            }
        }

        // Over 10 ms, so that the switch does not click.
        let want = (quiet && self.vocal == VocalMode::Karaoke) as u8 as f32;
        if want > 0.0 || self.quiet > 0.0 {
            self.quiet += (want - self.quiet).clamp(-1.0 / 441.0, 1.0 / 441.0);
            let no_voice = self.cancel.run(f);
            for (x, q) in f.iter_mut().zip(no_voice) {
                *x += (q - *x) * self.quiet;
            }
        }

        // Click-free transport via a short linear gain ramp.
        let target = if self.running { 1.0 } else { 0.0 };
        if self.gain < target {
            self.gain = (self.gain + self.gain_step).min(1.0);
        } else if self.gain > target {
            self.gain = (self.gain - self.gain_step).max(0.0);
            if self.gain == 0.0 && self.finish_after_fade {
                self.finish_after_fade = false;
                self.finished = true;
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
        let rate = self.track.as_ref().map_or(0, |t| t.original.sample_rate);
        let along = rate as f64 / self.device_rate as f64 * self.speed;
        let mut pos = first;
        if let Some(t) = &self.tones {
            self.tone = t.partition_point(|t| t.1 <= pos);
        }
        let hurry = self.steer_beside(pos);
        for frame in out.chunks_mut(channels) {
            let (v, under) = self.sing_beside(hurry);
            let n = self.strike() + self.hum(pos) + v;
            pos += along;
            let s = [
                (self.a[0] + (self.b[0] - self.a[0]) * self.phase as f32) * under + n,
                (self.a[1] + (self.b[1] - self.a[1]) * self.phase as f32) * under + n,
            ];
            let s = self.eq.run(s);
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
        }
        let delay = (delay as f32).to_bits();
        self.status.delay.store(delay, Ordering::Relaxed);
        self.status.playing.store(self.running, Ordering::Relaxed);
        // After `playing`: who sees the end must not still see it playing.
        if std::mem::take(&mut self.finished) {
            let ends = &self.status.segments_finished;
            ends.fetch_add(1, Ordering::Release);
            if self.over {
                self.status.ended.fetch_add(1, Ordering::Release);
            }
        }
        self.status.peak.store(peak.to_bits(), Ordering::Relaxed);
    }
}

/// UI-side handle. Not `Send` on every platform (holds the cpal stream), so
/// keep it on the thread that created it.
pub struct Engine {
    _stream: Option<cpal::Stream>,
    /// The device in use. Empty for a silent engine.
    pub device: String,
    link: Link,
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
            link: Link::new(cmd_tx, gb_rx, status),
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
            link: Link::new(commands, garbage, status),
            device_rate,
        }
    }

    /// The same engine for another thread.
    pub fn link(&self) -> Link {
        self.link.clone()
    }

    pub fn device_rate(&self) -> u32 {
        self.device_rate
    }
}

impl std::ops::Deref for Engine {
    type Target = Link;
    fn deref(&self) -> &Link {
        &self.link
    }
}

/// Controls the engine, from any thread but the audio thread, which never
/// waits for the locks in here.
#[derive(Clone)]
pub struct Link {
    commands: Arc<Mutex<rtrb::Producer<Command>>>,
    garbage: Arc<Mutex<rtrb::Consumer<Garbage>>>,
    status: Arc<EngineStatus>,
}

impl Link {
    fn new(
        commands: rtrb::Producer<Command>,
        garbage: rtrb::Consumer<Garbage>,
        status: Arc<EngineStatus>,
    ) -> Self {
        Self {
            commands: Arc::new(Mutex::new(commands)),
            garbage: Arc::new(Mutex::new(garbage)),
            status,
        }
    }

    pub fn send(&self, cmd: Command) {
        // The queue holds 256 commands; the UI never sends that many per frame.
        let _ = self.commands.lock().unwrap().push(cmd);
    }

    pub fn load(&self, track: SharedTrack) {
        let wsola = Box::new(Wsola::new(track.original.sample_rate));
        self.send(Command::Load(track, wsola));
    }

    /// Go on with this song when the one playing ends, or with none.
    pub fn follow(&self, track: Option<SharedTrack>) {
        let next = track.map(|t| {
            let wsola = Box::new(Wsola::new(t.original.sample_rate));
            (t, wsola)
        });
        self.send(Command::Follow(next));
    }

    pub fn status(&self) -> &Arc<EngineStatus> {
        &self.status
    }

    /// Drop tracks the audio thread has released. Call now and then.
    pub fn collect_garbage(&self) {
        let mut g = self.garbage.lock().unwrap();
        while g.pop().is_ok() {}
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
        let track = Arc::new(Track::new(buf, Quiet::Same));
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

    #[test]
    fn the_singer_is_taken_out_while_playing() {
        use crate::dsp::karaoke::make_karaoke;
        let wave = |hz: f32, n: usize| (std::f32::consts::TAU * hz * n as f32 / 48_000.0).sin();
        let side = |sign: f32| {
            let x = (0..96_000).map(|n| wave(440.0, n) * 0.4 + sign * wave(660.0, n) * 0.3);
            x.collect::<Vec<f32>>()
        };
        let song = AudioBuffer::new(48_000, vec![side(1.0), side(-1.0)]);
        let (want, _) = make_karaoke(&song);
        let (mut tx, rx) = rtrb::RingBuffer::new(16);
        let (gtx, _keep) = rtrb::RingBuffer::new(4);
        let mut r = Renderer::new(48_000, rx, gtx, Default::default());
        let track = Arc::new(Track::new(song, Quiet::Cancel));
        let _ = tx.push(Command::SetVocal(VocalMode::Karaoke));
        let _ = tx.push(Command::Load(track, Box::new(Wsola::new(48_000))));
        let _ = tx.push(Command::Play);
        let mut out = vec![0f32; 96_000];
        r.render(&mut out, 2, 0.0);
        let miss = |lag: usize| {
            let at = |i: usize| out[(i + lag) * 2] - want.channels[0][i];
            (20_000..40_000).fold(0f32, |m, i| m.max(at(i).abs()))
        };
        let best = (0..3).map(miss).fold(1f32, f32::min);
        assert!(best < 0.01, "{best}");
    }

    /// Two songs of steady tones after each other, and what is heard.
    fn two_songs(fade: f32) -> (Vec<f32>, Arc<EngineStatus>) {
        let sr = 48_000;
        let song = |hz: f32, secs: usize| {
            let turn = std::f32::consts::TAU * hz / sr as f32;
            let x = (0..sr * secs).map(|i| (turn * i as f32).sin() * 0.5);
            let b = AudioBuffer::mono(sr as u32, x.collect());
            Arc::new(Track::new(b, Quiet::Same))
        };
        let (mut tx, rx) = rtrb::RingBuffer::new(16);
        let (gtx, _keep) = rtrb::RingBuffer::new(8);
        let status = Arc::new(EngineStatus::default());
        let mut r = Renderer::new(sr as u32, rx, gtx, status.clone());
        let stretch = || Box::new(Wsola::new(sr as u32));
        let _ = tx.push(Command::Crossfade(fade));
        let _ = tx.push(Command::Load(song(300.0, 3), stretch()));
        let _ = tx.push(Command::Follow(Some((song(600.0, 3), stretch()))));
        let _ = tx.push(Command::Play);
        let mut out = vec![0f32; sr * 2 * 4];
        out.chunks_mut(960).for_each(|b| r.render(b, 2, 0.0));
        (out.chunks(2).map(|f| f[0]).collect(), status)
    }

    #[test]
    fn the_next_song_follows_without_a_gap() {
        let (x, status) = two_songs(0.0);
        assert_eq!(status.followed(), 1);
        assert_eq!(status.segments_finished(), 0);
        assert!(status.is_playing());
        // Every sample of the first song, then every one of the second.
        let turn = std::f32::consts::TAU / 48_000.0;
        let lag = (0..3)
            .find(|k| (x[100_000 + k] - (turn * 300.0 * 100_000.0).sin() * 0.5).abs() < 0.01)
            .unwrap();
        for i in 140_000..150_000 {
            let want = match i {
                i if i < 144_000 => (turn * 300.0 * (i % 160) as f32).sin(),
                i => (turn * 600.0 * ((i - 144_000) % 80) as f32).sin(),
            };
            assert!(
                (x[i + lag] - want * 0.5).abs() < 0.03,
                "{i}: {}",
                x[i + lag]
            );
        }
        assert!((zero_crossing_hz(&x[100_000..140_000], 48_000) - 300.0).abs() < 3.0);
        assert!((zero_crossing_hz(&x[150_000..190_000], 48_000) - 600.0).abs() < 5.0);
        // The clock is the new song's: 4 s heard, 3 of them the old one.
        let at = status.clock().last / 48_000.0;
        assert!((at - 1.0).abs() < 0.06, "{at}");
    }

    #[test]
    fn songs_fade_into_each_other() {
        let (x, status) = two_songs(1.0);
        let at = status.clock().last / 48_000.0;
        assert!((at - 2.0).abs() < 0.06, "{at}");
        assert!((zero_crossing_hz(&x[50_000..95_000], 48_000) - 300.0).abs() < 3.0);
        assert!((zero_crossing_hz(&x[146_000..190_000], 48_000) - 600.0).abs() < 5.0);
        let loud = |x: &[f32]| (x.iter().map(|x| x * x).sum::<f32>() / x.len() as f32).sqrt();
        let (alone, both) = (loud(&x[50_000..90_000]), loud(&x[115_000..125_000]));
        assert!((both / alone - 1.0).abs() < 0.1, "{alone} {both}");
    }

    fn rig() -> (Renderer, rtrb::Producer<Command>, Arc<EngineStatus>) {
        let buf = AudioBuffer::new(48_000, vec![vec![0.1; 48_000 * 20]]);
        let track = Arc::new(Track::new(buf, Quiet::Same));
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
    fn voices_go_along_with_the_song() {
        for speed in [0.5, 1.0, 1.25] {
            let (mut r, mut tx, _) = rig();
            // From 2 s into the song; louder with every second.
            let x = (0..80_000).map(|i| i as f32 / 160_000.0).collect();
            let voices = Track::new(AudioBuffer::mono(8000, x), Quiet::Same);
            let _ = tx.push(Command::SetSpeed(speed));
            let _ = tx.push(Command::With(Some(Beside {
                track: Arc::new(voices),
                start: 2.0,
                speed,
            })));
            let _ = tx.push(Command::Play);
            let mut out = vec![0.0f32; 960];
            let mut check = |r: &mut Renderer, blocks: usize| {
                for i in 0..blocks {
                    r.render(&mut out, 2, 0.0);
                    let at = r.wsola.as_ref().map_or(0.0, |w| w.next_sample()) / 48_000.0;
                    let want = ((at - 2.0) / speed / 20.0).max(0.0) as f32;
                    let got = out[958] - 0.1 * SONG_UNDER_VOICES;
                    // 0.0015 are 30 ms.
                    if i > 5 {
                        assert!((got - want).abs() < 0.0016, "{got} {want} at {at}");
                    }
                }
            };
            check(&mut r, 600);
            let _ = tx.push(Command::Seek(48_000 * 4));
            check(&mut r, 100);
            let _ = tx.push(Command::With(None));
            r.render(&mut out, 2, 0.0);
            assert!(
                (out[958] - 0.1).abs() < 0.001,
                "the song is as loud as before"
            );
            r.render(&mut out, 2, 0.0);
            assert!(r.beside.is_none());
        }
    }

    #[test]
    fn hums_the_part_in_the_songs_key_and_time() {
        let (mut r, mut tx, _) = rig();
        // Half speed, an octave up: 220 Hz from 1 s is heard as 440 from 2 s.
        let sr = 48_000.0;
        let tones = vec![(sr, 1.5 * sr, 220.0f32)];
        let _ = tx.push(Command::SetSpeed(0.5));
        let _ = tx.push(Command::SetPitch(12.0));
        let _ = tx.push(Command::Hum(Some(Arc::new(tones))));
        let _ = tx.push(Command::Play);
        let mut heard = Vec::new();
        let mut out = vec![0.0f32; 960];
        for _ in 0..400 {
            let at = r.wsola.as_ref().map_or(0.0, |w| w.next_sample());
            r.render(&mut out, 2, 0.0);
            heard.push((at / sr, r.hum, r.hum_step));
        }
        for (at, hum, step) in heard {
            if (1.1..1.45).contains(&at) {
                assert!(hum > 0.1, "silent at {at}");
                assert!((step * 48_000.0 - 440.0).abs() < 1.0, "{step} at {at}");
            }
            if !(0.98..1.6).contains(&at) {
                assert!(hum < 0.01, "hums at {at}");
            }
        }
        let _ = tx.push(Command::Hum(None));
        r.render(&mut out, 2, 0.0);
        assert!(r.tones.is_none());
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
