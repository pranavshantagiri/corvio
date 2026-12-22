//! The shadowing loop as a pure state machine.
//!
//! ```text
//!            ┌──────────── fail (attempts left) ───────────┐
//!            ▼                                              │
//! Listen@1.0 → Listen@ladder speed → YourTurn (record) → Score
//!                     ▲                                     │ pass
//!                     └──── pass, ladder not at top ────────┤
//!                                                           ▼
//!                                                       next unit
//! ```
//!
//! The session knows nothing about audio devices: it emits [`Action`]s and
//! consumes [`Event`]s, so every transition is unit-tested.

use super::coach::Focus;
use super::plan::{units, PracticeOrder, Unit};

/// Real seconds of backing before the line in guided mode, so the singer
/// hears the playhead coming.
const LEAD_IN_SECS: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EchoMode {
    /// Song plays the line, pauses, you repeat it (shadowing / echo).
    CallAndResponse,
    /// Karaoke: the vocal-reduced line plays while you sing along.
    SingAlong,
    /// Coach: say the line in rhythm, sing it on one note, then sing the
    /// melody up the speed ladder, always over the backing with a lead-in.
    Guided,
}

#[derive(Debug, Clone)]
pub struct PracticeConfig {
    pub mode: EchoMode,
    pub order: PracticeOrder,
    /// Speed ladder, ascending, ending at 1.0 (e.g. `[0.7, 0.85, 1.0]`).
    pub speeds: Vec<f64>,
    pub pass_score: f32,
    pub max_attempts: u32,
}

impl Default for PracticeConfig {
    fn default() -> Self {
        Self {
            mode: EchoMode::CallAndResponse,
            order: PracticeOrder::Sequential,
            speeds: vec![0.7, 0.85, 1.0],
            pass_score: 65.0,
            max_attempts: 4,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    ListenOriginal,
    ListenSlow,
    YourTurn,
    Scoring,
    Finished,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// Play `[start, end)` seconds once at `speed`; report `PlaybackFinished`.
    Play {
        start: f64,
        end: f64,
        speed: f64,
        karaoke: bool,
    },
    /// Record the user. With `accompany`, also play that segment (sing-along)
    /// and stop recording when it ends; otherwise stop when the user stops
    /// singing (VAD) or after `max_secs`.
    Record {
        max_secs: f64,
        accompany: Option<(f64, f64, f64)>,
    },
    /// Score the recording against `[start, end)`; report `Scored`.
    Score {
        start: f64,
        end: f64,
    },
    /// Nothing to do; keep waiting for the next event.
    Wait,
    Finished,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Event {
    PlaybackFinished,
    RecordingFinished,
    Scored(f32),
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnitResult {
    pub unit: Unit,
    pub best_score: f32,
    pub attempts: u32,
    pub passed: bool,
    pub top_speed_passed: f64,
}

pub struct Session {
    cfg: PracticeConfig,
    units: Vec<Unit>,
    /// What to do at each rung, and how fast.
    steps: Vec<(Focus, f64)>,
    /// `(start, end)` seconds of every lyric line.
    spans: Vec<(f64, f64)>,
    unit_idx: usize,
    ladder: usize,
    attempts: u32,
    best: f32,
    top_passed: f64,
    stage: Stage,
    pub results: Vec<UnitResult>,
}

impl Session {
    /// `spans`: `(start, end)` in seconds for every lyric line of the song.
    /// `lines`: inclusive range of lines to practise.
    pub fn new(mut cfg: PracticeConfig, spans: Vec<(f64, f64)>, lines: (usize, usize)) -> Self {
        cfg.speeds.retain(|s| *s > 0.0 && *s <= 1.0);
        cfg.speeds.sort_by(|a, b| a.partial_cmp(b).unwrap());
        cfg.speeds.dedup();
        if cfg.speeds.last() != Some(&1.0) {
            cfg.speeds.push(1.0);
        }
        let mut steps = Vec::new();
        if cfg.mode == EchoMode::Guided {
            steps.push((Focus::Rhythm, cfg.speeds[0]));
            steps.push((Focus::OneNote, cfg.speeds[0]));
        }
        steps.extend(cfg.speeds.iter().map(|&s| (Focus::Melody, s)));
        let last = lines.1.min(spans.len().saturating_sub(1));
        let units = if spans.is_empty() {
            Vec::new()
        } else {
            units((lines.0, last), cfg.order)
        };
        Self {
            cfg,
            units,
            steps,
            spans,
            unit_idx: 0,
            ladder: 0,
            attempts: 0,
            best: 0.0,
            top_passed: 0.0,
            stage: Stage::ListenOriginal,
            results: Vec::new(),
        }
    }

    pub fn stage(&self) -> Stage {
        self.stage
    }
    pub fn current_unit(&self) -> Option<Unit> {
        self.units.get(self.unit_idx).copied()
    }
    pub fn unit_progress(&self) -> (usize, usize) {
        (self.unit_idx, self.units.len())
    }
    pub fn speed(&self) -> f64 {
        self.steps[self.ladder].1
    }
    pub fn focus(&self) -> Focus {
        self.steps[self.ladder].0
    }
    /// `(current, total)` steps for this unit.
    pub fn step_progress(&self) -> (usize, usize) {
        (self.ladder, self.steps.len())
    }
    pub fn attempts(&self) -> u32 {
        self.attempts
    }
    pub fn config(&self) -> &PracticeConfig {
        &self.cfg
    }

    fn span(&self) -> (f64, f64) {
        let (a, b) = self.units[self.unit_idx];
        (self.spans[a].0, self.spans[b].1)
    }

    pub fn start(&mut self) -> Action {
        self.begin_unit()
    }

    fn begin_unit(&mut self) -> Action {
        if self.unit_idx >= self.units.len() {
            self.stage = Stage::Finished;
            return Action::Finished;
        }
        self.ladder = 0;
        self.attempts = 0;
        self.best = 0.0;
        self.top_passed = 0.0;
        self.listen_original()
    }

    fn listen_original(&mut self) -> Action {
        self.stage = Stage::ListenOriginal;
        let (start, end) = self.span();
        Action::Play {
            start,
            end,
            speed: 1.0,
            karaoke: false,
        }
    }

    fn listen_slow_or_turn(&mut self) -> Action {
        if self.speed() < 1.0 {
            self.stage = Stage::ListenSlow;
            let (start, end) = self.span();
            Action::Play {
                start,
                end,
                speed: self.speed(),
                karaoke: false,
            }
        } else {
            self.your_turn()
        }
    }

    fn your_turn(&mut self) -> Action {
        self.stage = Stage::YourTurn;
        let (start, end) = self.span();
        let dur = (end - start) / self.speed();
        match self.cfg.mode {
            EchoMode::CallAndResponse => Action::Record {
                max_secs: dur * 2.0 + 4.0,
                accompany: None,
            },
            EchoMode::SingAlong => Action::Record {
                max_secs: dur + 1.0,
                accompany: Some((start, end, self.speed())),
            },
            EchoMode::Guided => {
                let lead = (LEAD_IN_SECS * self.speed()).min(start);
                Action::Record {
                    max_secs: dur + LEAD_IN_SECS + 1.0,
                    accompany: Some((start - lead, end, self.speed())),
                }
            }
        }
    }

    fn next_unit(&mut self, passed: bool) -> Action {
        self.results.push(UnitResult {
            unit: self.units[self.unit_idx],
            best_score: self.best,
            attempts: self.attempts,
            passed,
            top_speed_passed: self.top_passed,
        });
        self.unit_idx += 1;
        self.begin_unit()
    }

    /// Skip the current unit (counts as not passed).
    pub fn skip(&mut self) -> Action {
        if self.stage == Stage::Finished {
            return Action::Finished;
        }
        self.next_unit(false)
    }

    pub fn on_event(&mut self, ev: Event) -> Action {
        match (self.stage, ev) {
            (Stage::ListenOriginal, Event::PlaybackFinished) => match self.cfg.mode {
                // Sing-along: one listen is enough, then straight to karaoke.
                EchoMode::SingAlong => self.your_turn(),
                _ => self.listen_slow_or_turn(),
            },
            (Stage::ListenSlow, Event::PlaybackFinished) => self.your_turn(),
            (Stage::YourTurn, Event::RecordingFinished | Event::PlaybackFinished) => {
                self.stage = Stage::Scoring;
                let (start, end) = self.span();
                Action::Score { start, end }
            }
            (Stage::Scoring, Event::Scored(score)) => {
                self.attempts += 1;
                // Rhythm and one-note scores say nothing about the melody.
                if self.focus() == Focus::Melody {
                    self.best = self.best.max(score);
                }
                if score >= self.cfg.pass_score {
                    if self.focus() == Focus::Melody {
                        self.top_passed = self.top_passed.max(self.speed());
                    }
                    if self.ladder + 1 >= self.steps.len() {
                        return self.next_unit(true);
                    }
                    self.ladder += 1;
                    self.attempts = 0;
                    // Guided: the singer has just heard this speed.
                    if self.cfg.mode == EchoMode::Guided {
                        return self.your_turn();
                    }
                    self.listen_slow_or_turn()
                } else if self.attempts >= self.cfg.max_attempts {
                    self.next_unit(false)
                } else {
                    // Failed: step down the ladder and hear it again. Slower
                    // melody is easier; going back to speaking is not a step
                    // down, so stay within the same kind of step.
                    if self.ladder > 0 && self.steps[self.ladder - 1].0 == self.focus() {
                        self.ladder -= 1;
                    }
                    match self.cfg.mode {
                        EchoMode::SingAlong => self.listen_original(),
                        _ => self.listen_slow_or_turn(),
                    }
                }
            }
            // Unexpected event for this stage (e.g. a late callback): ignore.
            _ => Action::Wait,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spans() -> Vec<(f64, f64)> {
        vec![(0.0, 2.0), (2.0, 4.0)]
    }

    #[test]
    fn full_pass_climbs_ladder_then_advances() {
        let cfg = PracticeConfig {
            speeds: vec![0.5, 1.0],
            ..Default::default()
        };
        let mut s = Session::new(cfg, spans(), (0, 1));
        assert_eq!(
            s.start(),
            Action::Play {
                start: 0.0,
                end: 2.0,
                speed: 1.0,
                karaoke: false
            }
        );
        assert_eq!(
            s.on_event(Event::PlaybackFinished),
            Action::Play {
                start: 0.0,
                end: 2.0,
                speed: 0.5,
                karaoke: false
            }
        );
        assert!(matches!(
            s.on_event(Event::PlaybackFinished),
            Action::Record {
                accompany: None,
                ..
            }
        ));
        assert_eq!(
            s.on_event(Event::RecordingFinished),
            Action::Score {
                start: 0.0,
                end: 2.0
            }
        );
        // Pass at 0.5 → no slow listen at 1.0, straight to your turn.
        assert!(matches!(
            s.on_event(Event::Scored(90.0)),
            Action::Record { .. }
        ));
        assert_eq!(
            s.on_event(Event::RecordingFinished),
            Action::Score {
                start: 0.0,
                end: 2.0
            }
        );
        // Pass at 1.0 → next line.
        assert_eq!(
            s.on_event(Event::Scored(80.0)),
            Action::Play {
                start: 2.0,
                end: 4.0,
                speed: 1.0,
                karaoke: false
            }
        );
        assert_eq!(s.results.len(), 1);
        assert!(s.results[0].passed);
    }

    #[test]
    fn gives_up_after_max_attempts() {
        let cfg = PracticeConfig {
            speeds: vec![1.0],
            max_attempts: 2,
            ..Default::default()
        };
        let mut s = Session::new(cfg, spans(), (0, 0));
        s.start();
        s.on_event(Event::PlaybackFinished);
        s.on_event(Event::RecordingFinished);
        assert!(matches!(
            s.on_event(Event::Scored(10.0)),
            Action::Record { .. }
        ));
        s.on_event(Event::RecordingFinished);
        assert_eq!(s.on_event(Event::Scored(20.0)), Action::Finished);
        assert!(!s.results[0].passed);
        assert_eq!(s.results[0].best_score, 20.0);
    }

    #[test]
    fn guided_teaches_rhythm_then_one_note_then_melody() {
        let cfg = PracticeConfig {
            mode: EchoMode::Guided,
            speeds: vec![0.5, 1.0],
            ..Default::default()
        };
        let mut s = Session::new(cfg, spans(), (1, 1));
        s.start();
        s.on_event(Event::PlaybackFinished); // heard at full speed
        let turn = s.on_event(Event::PlaybackFinished); // heard slowly
                                                        // Two real seconds of lead-in are one second of song at half speed.
        assert!(matches!(turn, Action::Record { accompany: Some(a), .. } if a == (1.0, 4.0, 0.5)));
        for (focus, speed) in [
            (Focus::Rhythm, 0.5),
            (Focus::OneNote, 0.5),
            (Focus::Melody, 0.5),
            (Focus::Melody, 1.0),
        ] {
            assert_eq!((s.focus(), s.speed()), (focus, speed));
            // A miss repeats the same kind of step.
            if focus == Focus::OneNote {
                s.on_event(Event::PlaybackFinished);
                s.on_event(Event::Scored(10.0));
                assert_eq!(s.focus(), Focus::OneNote);
                s.on_event(Event::PlaybackFinished);
            }
            s.on_event(Event::PlaybackFinished);
            s.on_event(Event::Scored(if focus == Focus::Melody {
                80.0
            } else {
                99.0
            }));
        }
        assert_eq!(s.stage(), Stage::Finished);
        // Only melody counts towards the line's score.
        assert_eq!(s.results[0].best_score, 80.0);
        assert!(s.results[0].passed);
    }

    #[test]
    fn sing_along_accompanies() {
        let cfg = PracticeConfig {
            mode: EchoMode::SingAlong,
            speeds: vec![1.0],
            ..Default::default()
        };
        let mut s = Session::new(cfg, spans(), (1, 1));
        s.start();
        match s.on_event(Event::PlaybackFinished) {
            Action::Record {
                accompany: Some((a, b, sp)),
                ..
            } => assert_eq!((a, b, sp), (2.0, 4.0, 1.0)),
            other => panic!("{other:?}"),
        }
        // In sing-along, the accompaniment ending ends the recording.
        assert_eq!(
            s.on_event(Event::PlaybackFinished),
            Action::Score {
                start: 2.0,
                end: 4.0
            }
        );
    }
}
