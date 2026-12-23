//! Learning lines as a pure state machine.
//!
//! ```text
//! hear the line -> your turn -> score -- pass at full speed --> next line
//!                    ^  ^         |
//!                    |  +--miss---+-- pass when slowed --> a step faster
//!                    |            |
//!                    +--- hear it slower <-- several misses
//! ```
//!
//! A session is one exercise, [`Focus`], over some lines. It knows nothing
//! about audio devices: it emits [`Action`]s and consumes [`Event`]s, so every
//! transition is unit-tested.

use super::coach::Focus;
use super::plan::{units, PracticeOrder, Unit};

/// Real seconds of backing before the line, so the singer hears the playhead
/// coming.
const LEAD_IN_SECS: f64 = 2.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Turn {
    /// Sing over the backing, with a lead-in.
    Over,
    /// The song plays the line and stops; repeat it in silence.
    After,
}

#[derive(Debug, Clone)]
pub struct PracticeConfig {
    pub focus: Focus,
    pub turn: Turn,
    pub order: PracticeOrder,
    /// Speeds to fall back on, ascending. Full speed is always among them.
    pub speeds: Vec<f64>,
    /// Start at the slowest speed instead of the full one.
    pub slow_first: bool,
    pub pass_score: f32,
    /// Misses in a row before it slows down.
    pub misses: u32,
}

impl Default for PracticeConfig {
    fn default() -> Self {
        Self {
            focus: Focus::Tune,
            turn: Turn::Over,
            order: PracticeOrder::Sequential,
            speeds: vec![0.5, 0.75, 1.0],
            slow_first: false,
            pass_score: 65.0,
            misses: 3,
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
    /// singing or after `max_secs`.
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
    pub focus: Focus,
    /// The best score at full speed.
    pub best_score: f32,
    pub attempts: u32,
    /// Passed at full speed.
    pub passed: bool,
}

pub struct Session {
    cfg: PracticeConfig,
    units: Vec<Unit>,
    /// `(start, end)` seconds of every lyric line.
    spans: Vec<(f64, f64)>,
    unit_idx: usize,
    /// Position in `cfg.speeds`.
    pace: usize,
    /// Misses in a row at this speed.
    misses: u32,
    attempts: u32,
    best: f32,
    stage: Stage,
    pub results: Vec<UnitResult>,
}

impl Session {
    /// `spans`: `(start, end)` in seconds for every lyric line of the song.
    /// Lines without words have an empty span and are passed over.
    /// `lines`: inclusive range of lines to practise.
    pub fn new(mut cfg: PracticeConfig, spans: Vec<(f64, f64)>, lines: (usize, usize)) -> Self {
        cfg.speeds.retain(|s| *s > 0.0 && *s < 1.0);
        cfg.speeds.push(1.0);
        cfg.speeds.sort_by(f64::total_cmp);
        cfg.speeds.dedup();
        cfg.misses = cfg.misses.max(1);
        let last = lines.1.min(spans.len().saturating_sub(1));
        let units = if spans.is_empty() {
            Vec::new()
        } else {
            // Nothing to sing in them, nothing to learn.
            let sung = |u: &Unit| (u.0..=u.1).any(|i| spans[i].1 > spans[i].0);
            let mut all = units((lines.0, last), cfg.order);
            all.retain(sung);
            all
        };
        Self {
            cfg,
            units,
            spans,
            unit_idx: 0,
            pace: 0,
            misses: 0,
            attempts: 0,
            best: 0.0,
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
        self.cfg.speeds[self.pace]
    }
    pub fn focus(&self) -> Focus {
        self.cfg.focus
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

    fn top(&self) -> usize {
        self.cfg.speeds.len() - 1
    }

    pub fn start(&mut self) -> Action {
        self.begin_unit()
    }

    fn begin_unit(&mut self) -> Action {
        if self.unit_idx >= self.units.len() {
            self.stage = Stage::Finished;
            return Action::Finished;
        }
        self.pace = if self.cfg.slow_first { 0 } else { self.top() };
        self.misses = 0;
        self.attempts = 0;
        self.best = 0.0;
        self.stage = Stage::ListenOriginal;
        self.play(1.0)
    }

    fn play(&self, speed: f64) -> Action {
        let (start, end) = self.span();
        Action::Play {
            start,
            end,
            speed,
            karaoke: false,
        }
    }

    /// Hear the line at the speed it is about to be sung.
    fn listen(&mut self) -> Action {
        self.stage = Stage::ListenSlow;
        self.play(self.speed())
    }

    fn your_turn(&mut self) -> Action {
        self.stage = Stage::YourTurn;
        let (start, end) = self.span();
        let speed = self.speed();
        let dur = (end - start) / speed;
        match self.cfg.turn {
            Turn::After => Action::Record {
                max_secs: dur * 2.0 + 4.0,
                accompany: None,
            },
            Turn::Over => {
                let lead = (LEAD_IN_SECS * speed).min(start);
                Action::Record {
                    max_secs: dur + LEAD_IN_SECS + 1.0,
                    accompany: Some((start - lead, end, speed)),
                }
            }
        }
    }

    fn next_unit(&mut self, passed: bool) -> Action {
        self.results.push(UnitResult {
            unit: self.units[self.unit_idx],
            focus: self.cfg.focus,
            best_score: self.best,
            attempts: self.attempts,
            passed,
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
            (Stage::ListenOriginal, Event::PlaybackFinished) if self.speed() < 1.0 => self.listen(),
            (Stage::ListenOriginal | Stage::ListenSlow, Event::PlaybackFinished) => {
                self.your_turn()
            }
            (Stage::YourTurn, Event::RecordingFinished | Event::PlaybackFinished) => {
                self.stage = Stage::Scoring;
                let (start, end) = self.span();
                Action::Score { start, end }
            }
            (Stage::Scoring, Event::Scored(score)) => self.scored(score),
            // Unexpected event for this stage (e.g. a late callback): ignore.
            _ => Action::Wait,
        }
    }

    fn scored(&mut self, score: f32) -> Action {
        self.attempts += 1;
        if self.pace == self.top() {
            self.best = self.best.max(score);
        }
        if score >= self.cfg.pass_score {
            if self.pace == self.top() {
                return self.next_unit(true);
            }
            self.pace += 1;
            self.misses = 0;
            return self.again();
        }
        self.misses += 1;
        // Enough for today: once through every speed and back up again.
        let enough = self.cfg.misses * (self.cfg.speeds.len() as u32 + 1);
        if self.misses < self.cfg.misses {
            if self.attempts >= enough {
                return self.next_unit(false);
            }
            return self.again();
        }
        if self.pace == 0 || self.attempts >= enough {
            return self.next_unit(false);
        }
        self.pace -= 1;
        self.misses = 0;
        self.listen()
    }

    /// Another go. The backing gives the line anyway; in silence it has to be
    /// heard first.
    fn again(&mut self) -> Action {
        match self.cfg.turn {
            Turn::Over => self.your_turn(),
            Turn::After => self.listen(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn session(cfg: PracticeConfig, lines: (usize, usize)) -> Session {
        let mut s = Session::new(cfg, vec![(0.0, 2.0), (2.0, 4.0)], lines);
        s.start();
        s
    }

    /// Hear whatever plays first, then sing for this score.
    fn sing(s: &mut Session, score: f32) -> Action {
        while matches!(s.stage(), Stage::ListenOriginal | Stage::ListenSlow) {
            s.on_event(Event::PlaybackFinished);
        }
        assert_eq!(s.stage(), Stage::YourTurn);
        assert!(matches!(
            s.on_event(Event::RecordingFinished),
            Action::Score { .. }
        ));
        s.on_event(Event::Scored(score))
    }

    #[test]
    fn a_pass_moves_to_the_next_line_by_itself() {
        let mut s = session(PracticeConfig::default(), (0, 1));
        let next = sing(&mut s, 90.0);
        assert!(matches!(next, Action::Play { start, speed, .. } if (start, speed) == (2.0, 1.0)));
        assert_eq!(sing(&mut s, 80.0), Action::Finished);
        assert!(s.results.iter().all(|r| r.passed && r.attempts == 1));
    }

    #[test]
    fn three_misses_slow_it_down_and_a_pass_speeds_it_up() {
        let mut s = session(PracticeConfig::default(), (1, 1));
        for _ in 0..2 {
            // A miss goes straight to another try, two real seconds ahead.
            let turn = sing(&mut s, 10.0);
            assert!(
                matches!(turn, Action::Record { accompany: Some(a), .. } if a == (0.0, 4.0, 1.0))
            );
        }
        let slower = sing(&mut s, 50.0);
        assert!(matches!(slower, Action::Play { speed, .. } if speed == 0.75));
        sing(&mut s, 99.0);
        assert_eq!((s.speed(), s.results.len()), (1.0, 0));
        sing(&mut s, 70.0);
        // Only full speed counts towards the score.
        let r = &s.results[0];
        assert_eq!((r.best_score, r.passed, r.attempts), (70.0, true, 5));
    }

    #[test]
    fn moves_on_from_a_line_that_will_not_come() {
        let mut s = session(PracticeConfig::default(), (0, 1));
        for _ in 0..9 {
            assert_eq!(s.current_unit(), Some((0, 0)));
            sing(&mut s, 0.0);
        }
        assert_eq!(s.current_unit(), Some((1, 1)));
        assert!(!s.results[0].passed);
        // Good slowly, never at full speed: that ends too.
        let mut tries = 0;
        while s.stage() != Stage::Finished {
            let score = if s.speed() < 1.0 { 90.0 } else { 20.0 };
            sing(&mut s, score);
            tries += 1;
            assert!(tries <= 13);
        }
        assert_eq!(
            (s.results[1].best_score, s.results[1].passed),
            (20.0, false)
        );
    }

    #[test]
    fn passes_over_lines_without_words() {
        let spans = vec![(0.0, 2.0), (2.0, 2.0), (4.0, 6.0)];
        let mut s = Session::new(PracticeConfig::default(), spans, (0, 2));
        s.start();
        sing(&mut s, 90.0);
        assert_eq!(s.current_unit(), Some((2, 2)));
    }

    #[test]
    fn can_start_slow_and_repeat_in_silence() {
        let cfg = PracticeConfig {
            turn: Turn::After,
            slow_first: true,
            speeds: vec![0.5],
            ..Default::default()
        };
        let mut s = session(cfg, (0, 0));
        let slow = s.on_event(Event::PlaybackFinished);
        assert!(matches!(slow, Action::Play { speed, .. } if speed == 0.5));
        let turn = s.on_event(Event::PlaybackFinished);
        assert!(matches!(
            turn,
            Action::Record {
                accompany: None,
                ..
            }
        ));
        // In silence, the line is heard again before every try.
        s.on_event(Event::RecordingFinished);
        let faster = s.on_event(Event::Scored(80.0));
        assert!(matches!(faster, Action::Play { speed, .. } if speed == 1.0));
        assert_eq!(sing(&mut s, 80.0), Action::Finished);
    }
}
