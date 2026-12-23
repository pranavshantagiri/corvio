//! What is put right by hand: when words are sung, and the headphone delay.

use super::*;
use corvio_core::lyrics::lrc::Word;

/// No word is shorter than this.
const SHORTEST: f64 = 0.05;
/// Edges closer than this belong together and move together.
const TOUCHING: f64 = 0.02;

/// Tapping the words of one line at half speed.
pub(super) struct WordTaps {
    pub(super) line: usize,
    /// Start and end of each word tapped so far.
    done: Vec<(f64, f64)>,
    held: bool,
    /// The speed to go back to.
    speed: f64,
    began: std::time::Instant,
}

/// Tapping along to a click.
pub(super) struct DelayTaps {
    began: std::time::Instant,
    pub(super) clicks: Vec<f64>,
    taps: Vec<f64>,
}

impl DelayTaps {
    pub(super) const CLICKS: usize = 12;
    /// Seconds from click to click. Long, so that even a very late tap
    /// belongs to one click only.
    const APART: f64 = 1.0;
}

/// Seconds from a click to its tap, typically. `None` if the taps are too few
/// or too uneven to say.
fn typical_delay(clicks: &[f64], taps: &[f64]) -> Option<f64> {
    // The first ones are for finding the beat.
    let clicks = clicks.get(3..)?;
    let mut late: Vec<f64> = clicks
        .iter()
        .filter_map(|c| {
            let own = taps.iter().map(|t| t - c);
            own.filter(|d| (-0.25..0.75).contains(d))
                .min_by(|a, b| a.abs().total_cmp(&b.abs()))
        })
        .collect();
    late.sort_by(f64::total_cmp);
    let n = late.len();
    let even = n >= 6 && late[n * 3 / 4] - late[n / 4] < 0.08;
    even.then(|| late[n / 2])
}

/// Move the start or end of word `i` to `at`, between its neighbours and
/// within `lo` to `hi`.
fn move_edge(w: &mut [WordTick], i: usize, end: bool, at: f64, lo: f64, hi: f64) {
    if end {
        let limit = w.get(i + 1).map_or(hi, |n| n.start);
        w[i].end = at.min(limit).max(w[i].start + SHORTEST);
        return;
    }
    let mut low = lo;
    let touching = i > 0 && w[i].start - w[i - 1].end < TOUCHING;
    if i > 0 {
        low = if touching {
            w[i - 1].start + SHORTEST
        } else {
            w[i - 1].end
        };
    }
    w[i].start = at.max(low).min(w[i].end - SHORTEST);
    if touching {
        w[i - 1].end = w[i].start;
    }
}

impl App {
    /// So that Space does not also press the button that was clicked last.
    fn drop_focus(&self) {
        self.ctx.memory_mut(|m| {
            if let Some(id) = m.focused() {
                m.surrender_focus(id);
            }
        });
    }

    /// A hand on the words of the Learn lane.
    pub(super) fn touch_word(&mut self, touch: widgets::WordTouch) {
        use widgets::WordTouch::*;
        let Some((line, last)) = self.lane.unit else {
            return;
        };
        match touch {
            Hear(i) => {
                let Some(w) = self.lane.words.get(i) else {
                    return;
                };
                self.send(Command::PlayRegion(Region {
                    start: self.secs_to_frame(w.start),
                    end: self.secs_to_frame(w.end),
                    mode: RegionMode::Once,
                }));
            }
            Edge(i, end, at) if line == last && i < self.lane.words.len() => {
                let before = line.checked_sub(1).and_then(|p| self.lyrics.span(p));
                let lo = before.map_or(0.0, |(s, _)| s + 0.5);
                move_edge(&mut self.lane.words, i, end, at, lo, self.lane.end);
            }
            Edge(..) => {}
            Done if line == last => self.keep_words(line, self.lane.words.clone()),
            Done => {}
        }
    }

    /// Save these times as the line's own.
    fn keep_words(&mut self, line: usize, words: Vec<WordTick>) {
        let (Some(l), Some(first)) = (self.lyrics.lines.get_mut(line), words.first()) else {
            return;
        };
        let first = first.start;
        l.words = words
            .iter()
            .map(|w| Word {
                start: w.start,
                end: Some(w.end),
                text: w.text.clone(),
            })
            .collect();
        // A line starts no later than its first word.
        if l.start.is_some_and(|s| first < s) {
            l.start = Some(first);
            if let Some(p) = line.checked_sub(1) {
                let p = &mut self.lyrics.lines[p];
                p.end = p.end.map(|e| e.min(first));
            }
        }
        self.save_lyrics();
    }

    /// Give the words of a line back to the word finder.
    pub(super) fn forget_words(&mut self, line: usize) {
        if let Some(l) = self.lyrics.lines.get_mut(line) {
            l.words.clear();
            self.save_lyrics();
        }
    }

    pub(super) fn start_word_taps(&mut self, line: usize) {
        let Some((start, end)) = self.lyrics.span(line) else {
            return;
        };
        if self.map.unit(line, line).is_empty() {
            return;
        }
        self.drop_focus();
        self.select_line(line, false);
        self.word_taps = Some(WordTaps {
            line,
            done: Vec::new(),
            held: false,
            speed: self.speed,
            began: std::time::Instant::now(),
        });
        self.change_speed(0.5);
        self.send(Command::PlayRegion(Region {
            start: self.secs_to_frame((start - 1.5).max(0.0)),
            end: self.secs_to_frame(end),
            mode: RegionMode::Once,
        }));
        self.status = "Hold Space for as long as each word lasts. Esc stops.".into();
    }

    pub(super) fn tick_word_taps(&mut self, ctx: &egui::Context) {
        let Some(mut t) = self.word_taps.take() else {
            return;
        };
        let pos = self.position_secs();
        let words = self.map.unit(t.line, t.line);
        let (press, free, esc) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_released(egui::Key::Space),
                i.key_pressed(egui::Key::Escape),
            )
        });
        if press && !t.held && t.done.len() < words.len() {
            // One word at a time.
            let from = t.done.last().map_or(0.0, |w| w.1);
            t.done.push((pos.max(from), pos.max(from)));
            t.held = true;
        }
        if let (true, Some(w)) = (t.held, t.done.last_mut()) {
            w.1 = pos.max(w.0 + SHORTEST);
        }
        t.held &= !free;
        for (w, (a, b)) in self.lane.words.iter_mut().zip(&t.done) {
            (w.start, w.end) = (*a, *b);
        }
        let all = t.done.len() == words.len() && !t.held;
        let over = t.began.elapsed() > Duration::from_millis(500) && !self.is_playing();
        if !(all || over || esc) {
            self.word_taps = Some(t);
            return;
        }
        self.send(Command::Pause);
        self.change_speed(t.speed);
        if t.done.len() == words.len() && !esc {
            let mut own = words;
            for (w, (a, b)) in own.iter_mut().zip(&t.done) {
                (w.start, w.end) = (*a, *b);
            }
            self.keep_words(t.line, own);
            self.status = "Word times saved".into();
        } else {
            self.status = format!(
                "{} of {} words tapped. Nothing was changed.",
                t.done.len(),
                words.len()
            );
        }
        self.lane = LaneState::default();
    }

    pub(super) fn start_delay_taps(&mut self) {
        if self.engine.is_none() {
            return;
        }
        self.drop_focus();
        self.send(Command::Pause);
        self.delay_taps = Some(DelayTaps {
            began: std::time::Instant::now(),
            clicks: Vec::new(),
            taps: Vec::new(),
        });
    }

    pub(super) fn tap_delay(&mut self) {
        if let Some(d) = &mut self.delay_taps {
            d.taps.push(d.began.elapsed().as_secs_f64());
        }
    }

    pub(super) fn tick_delay_taps(&mut self) {
        let Some(d) = &mut self.delay_taps else {
            return;
        };
        let now = d.began.elapsed().as_secs_f64();
        let next = (d.clicks.len() + 1) as f64 * DelayTaps::APART;
        if now < next {
            return;
        }
        if d.clicks.len() < DelayTaps::CLICKS {
            d.clicks.push(now);
            self.send(Command::Strike(1500.0));
            return;
        }
        let found = typical_delay(&d.clicks, &d.taps);
        self.delay_taps = None;
        // Part of it is known already; only the rest is a setting.
        let known = self.engine.as_ref().map_or(0.0, |e| e.status().delay());
        self.status = match found {
            Some(late) => {
                let ms = ((late - known) * 200.0).round().max(0.0) * 5.0;
                self.set.sound_delay = (ms / 1000.0).min(0.5);
                format!("Headphone delay: {ms:.0} ms")
            }
            None => "Too few taps, or too uneven. Nothing was changed.".into(),
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_comes_from_steady_taps_only() {
        let clicks: Vec<f64> = (1..=12).map(f64::from).collect();
        let wobble = |i: usize| [0.02, -0.03, 0.0, 0.01][i % 4];
        let tap = |late: f64, by: f64| -> Vec<f64> {
            let each = clicks.iter().enumerate();
            each.map(|(i, c)| c + late + by * wobble(i)).collect()
        };
        let d = typical_delay(&clicks, &tap(0.22, 1.0)).unwrap();
        assert!((d - 0.22).abs() < 0.015, "{d}");
        assert_eq!(typical_delay(&clicks, &tap(0.2, 8.0)), None);
        assert_eq!(typical_delay(&clicks, &[4.1, 5.1]), None);
        assert_eq!(typical_delay(&[], &[]), None);
    }

    #[test]
    fn edges_stop_at_their_neighbours() {
        let word = |start, end| WordTick {
            start,
            end,
            text: "x".into(),
            estimated: false,
            sure: 1.0,
            note: None,
        };
        let mut w = [word(1.0, 2.0), word(2.0, 3.0), word(3.5, 4.0)];
        // Touching words share the edge.
        move_edge(&mut w, 1, false, 1.5, 0.0, 9.0);
        assert_eq!((w[0].end, w[1].start), (1.5, 1.5));
        // Pulled back, an end leaves a gap, and a start then stops at it.
        move_edge(&mut w, 0, true, 1.2, 0.0, 9.0);
        assert_eq!((w[0].end, w[1].start), (1.2, 1.5));
        move_edge(&mut w, 1, false, 0.3, 0.0, 9.0);
        assert_eq!((w[0].end, w[1].start), (1.2, 1.2));
        move_edge(&mut w, 1, true, 8.0, 0.0, 9.0);
        assert_eq!(w[1].end, 3.5);
        move_edge(&mut w, 2, true, 20.0, 0.0, 9.0);
        assert_eq!(w[2].end, 9.0);
        move_edge(&mut w, 0, false, -5.0, 0.4, 9.0);
        assert_eq!(w[0].start, 0.4);
        move_edge(&mut w, 2, true, 0.0, 0.0, 9.0);
        assert_eq!(w[2].end, 3.55);
    }
}
