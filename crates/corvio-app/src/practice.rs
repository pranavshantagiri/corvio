//! Bridges the pure practice [`Session`] state machine to real devices:
//! the playback [`Engine`], the microphone [`Recorder`] and the [`Vad`].

use std::mem::ManuallyDrop;
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::{Duration, Instant};

use corvio_core::audio::engine::{Command, Engine, Region, RegionMode, VocalMode};
use corvio_core::audio::input::Recorder;
use corvio_core::dsp::vad::{Vad, VadConfig, VadEvent};
use corvio_core::practice::coach::{self, Focus, WordTick};
use corvio_core::practice::plan::Unit;
use corvio_core::practice::score::{score_attempt_transposed, AttemptScore};
use corvio_core::practice::session::{Action, Event, PracticeConfig, Session, Stage, UnitResult};
use corvio_core::practice::take::LivePitch;

enum Waiting {
    Nothing,
    Playback {
        seen: u64,
    },
    Recording {
        started: Instant,
        max: Duration,
        accompany_seen: Option<u64>,
        heard_voice: bool,
    },
    Score {
        start: f64,
        end: f64,
    },
    /// Scoring runs on its own thread so the window never stutters.
    Scoring(Receiver<AttemptScore>),
}

pub struct Practice {
    pub session: Session,
    recorder: ManuallyDrop<Recorder>,
    vad: Vad,
    rec: Vec<f32>,
    waiting: Waiting,
    track_sr: u32,
    pub last_score: Option<AttemptScore>,
    /// The lines it was for.
    pub scored_unit: Option<Unit>,
    /// Attempts scored so far, so the UI can react to each new one.
    pub scored: u32,
    pub finished: bool,
    /// The singer's pitch right now.
    pub live: LivePitch,
    /// True while we are recording but the microphone delivers no samples.
    pub mic_silent: bool,
    /// Semitones the playback is transposed by (the reference melody moves too).
    pub transpose: f32,
    /// Seconds the singer hears and is heard late, beyond what the sound
    /// device reports.
    pub delay: f64,
    /// Song time where the backing of the current recording starts.
    backing_start: Option<f64>,
}

impl Practice {
    pub fn start(
        cfg: PracticeConfig,
        spans: Vec<(f64, f64)>,
        lines: (usize, usize),
        track_sr: u32,
        engine: &mut Engine,
        recorder: ManuallyDrop<Recorder>,
    ) -> Self {
        let vad = Vad::new(recorder.sample_rate(), VadConfig::default());
        let live = LivePitch::new(recorder.sample_rate());
        let mut p = Self {
            session: Session::new(cfg, spans, lines),
            recorder,
            vad,
            rec: Vec::new(),
            waiting: Waiting::Nothing,
            track_sr,
            last_score: None,
            scored_unit: None,
            scored: 0,
            finished: false,
            live,
            mic_silent: false,
            transpose: 0.0,
            delay: 0.0,
            backing_start: None,
        };
        let first = p.session.start();
        p.apply(first, engine);
        p
    }

    /// Hand the microphone back to the app (it is reused, never closed).
    pub fn into_recorder(self) -> ManuallyDrop<Recorder> {
        self.recorder
    }

    pub fn mic_level(&self) -> f32 {
        self.recorder.level()
    }

    /// Is the backing playing for the singer right now?
    pub fn has_backing(&self) -> bool {
        self.session.stage() == Stage::YourTurn && self.backing_start.is_some()
    }

    fn secs_to_frame(&self, s: f64) -> usize {
        (s.max(0.0) * self.track_sr as f64) as usize
    }

    fn play(
        &mut self,
        engine: &mut Engine,
        start: f64,
        end: f64,
        speed: f64,
        karaoke: bool,
    ) -> u64 {
        let seen = engine.status().segments_finished();
        engine.send(Command::SetSpeed(speed));
        engine.send(Command::SetVocal(if karaoke {
            VocalMode::Karaoke
        } else {
            VocalMode::Original
        }));
        engine.send(Command::PlayRegion(Region {
            start: self.secs_to_frame(start),
            end: self.secs_to_frame(end),
            mode: RegionMode::Once,
        }));
        seen
    }

    fn apply(&mut self, action: Action, engine: &mut Engine) {
        match action {
            Action::Play {
                start,
                end,
                speed,
                karaoke,
            } => {
                let seen = self.play(engine, start, end, speed, karaoke);
                self.waiting = Waiting::Playback { seen };
            }
            Action::Record {
                max_secs,
                accompany,
            } => {
                self.recorder.cue(accompany.map_or(0.0, |a| a.0));
                self.rec.clear();
                self.vad = Vad::new(self.recorder.sample_rate(), VadConfig::default());
                let accompany_seen = accompany.map(|(s, e, sp)| self.play(engine, s, e, sp, true));
                self.backing_start = accompany.map(|a| a.0);
                self.waiting = Waiting::Recording {
                    started: Instant::now(),
                    max: Duration::from_secs_f64(max_secs),
                    accompany_seen,
                    heard_voice: false,
                };
            }
            Action::Score { start, end } => self.waiting = Waiting::Score { start, end },
            Action::Wait => {}
            Action::Finished => {
                self.finished = true;
                self.waiting = Waiting::Nothing;
                engine.send(Command::Pause);
                engine.send(Command::SetRegion(None));
            }
        }
    }

    /// Advance the state machine. `guide` is the mono scoring reference at
    /// `guide_sr`; `words` are the ticks of the current unit. Returns units
    /// that finished during this tick.
    pub fn tick(
        &mut self,
        engine: &mut Engine,
        guide: &Arc<Vec<f32>>,
        guide_sr: u32,
        words: &[WordTick],
    ) -> Vec<UnitResult> {
        let before = self.session.results.len();
        let event = match &mut self.waiting {
            Waiting::Nothing => None,
            Waiting::Playback { seen } => {
                (engine.status().segments_finished() > *seen).then_some(Event::PlaybackFinished)
            }
            Waiting::Recording {
                started,
                max,
                accompany_seen,
                heard_voice,
            } => {
                let n0 = self.rec.len();
                self.recorder.drain(&mut self.rec);
                self.live.feed(&self.rec[n0..]);
                let events = self.vad.feed(&self.rec[n0..]);
                // No samples at all is a device/permission problem, not a
                // quiet singer: say so and keep waiting instead of scoring 0.
                self.mic_silent =
                    self.rec.is_empty() && started.elapsed() > Duration::from_millis(1500);
                if events.contains(&VadEvent::SpeechStarted) {
                    *heard_voice = true;
                }
                if let Some(seen) = accompany_seen {
                    (engine.status().segments_finished() > *seen).then_some(Event::PlaybackFinished)
                } else if events.contains(&VadEvent::SpeechEnded)
                    || (started.elapsed() >= *max && !self.rec.is_empty())
                {
                    Some(Event::RecordingFinished)
                } else {
                    None
                }
            }
            Waiting::Score { start, end } => {
                let (start, end) = (*start, *end);
                let (tx, rx) = channel();
                let guide = guide.clone();
                let user = std::mem::take(&mut self.rec);
                let user_sr = self.recorder.sample_rate();
                let transpose = self.transpose;
                let (focus, speed) = (self.session.focus(), self.session.speed());
                // The backing is heard late, so an exact singer is recorded
                // late by as much.
                let late = engine.status().delay() + self.delay;
                let lead = self
                    .backing_start
                    .map_or(0.0, |b| (start - b) / speed + late);
                let words = words.to_vec();
                std::thread::spawn(move || {
                    let score = if focus == Focus::Tune || words.is_empty() {
                        let a = ((start * guide_sr as f64) as usize).min(guide.len());
                        let b = ((end * guide_sr as f64) as usize).clamp(a, guide.len());
                        // Drop the lead-in, but keep a slightly early start.
                        let skip = ((lead - 0.25).max(0.0) * user_sr as f64) as usize;
                        score_attempt_transposed(
                            &guide[a..b],
                            guide_sr,
                            &user[skip.min(user.len())..],
                            user_sr,
                            transpose,
                        )
                    } else {
                        coach::score_step(&words, &user, user_sr, lead, speed)
                    };
                    let _ = tx.send(score);
                });
                self.waiting = Waiting::Scoring(rx);
                None
            }
            Waiting::Scoring(rx) => match rx.try_recv() {
                Ok(score) => {
                    let total = score.total;
                    self.last_score = Some(score);
                    self.scored_unit = self.session.current_unit();
                    self.scored += 1;
                    Some(Event::Scored(total))
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
                // The scorer died; count it as a miss rather than hang.
                Err(_) => Some(Event::Scored(0.0)),
            },
        };
        if let Some(ev) = event {
            self.waiting = Waiting::Nothing;
            let next = self.session.on_event(ev);
            self.apply(next, engine);
        }
        self.session.results[before..].to_vec()
    }

    pub fn skip(&mut self, engine: &mut Engine) -> Vec<UnitResult> {
        let before = self.session.results.len();
        engine.send(Command::Pause);
        let next = self.session.skip();
        self.apply(next, engine);
        self.session.results[before..].to_vec()
    }

    pub fn stop(&mut self, engine: &mut Engine) {
        self.finished = true;
        engine.send(Command::Pause);
        engine.send(Command::SetRegion(None));
    }
}
