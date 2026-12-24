//! Warm-up: finds your range from notes you hold, and scales to sing along.

use super::*;
use corvio_core::practice::coach::note_name;
use corvio_core::practice::range::{self, RangeFinder};
use corvio_core::practice::take::{self, Note, Point};

pub(super) struct Warm {
    began: std::time::Instant,
    finder: RangeFinder,
    trace: Vec<Point>,
    /// The scales to sing, or none while finding the range.
    notes: Vec<Note>,
    /// How many of them were struck, and are over.
    struck: usize,
    over: usize,
    /// Notes that were hit, of those over.
    hit: usize,
}

impl Default for Warm {
    fn default() -> Self {
        Self {
            began: std::time::Instant::now(),
            finder: RangeFinder::default(),
            trace: Vec::new(),
            notes: Vec::new(),
            struck: 0,
            over: 0,
            hit: 0,
        }
    }
}

/// A voice nobody has measured yet.
const USUAL: (i32, i32) = (48, 67);

/// On the note for a good part of its time, in any octave. The first moment is
/// left out: there the microphone may hear the piano instead of you.
fn hit(trace: &[Point], n: &Note) -> bool {
    let from = trace.partition_point(|p| p.0 < n.start + 0.15);
    // Who follows the tone is a little late.
    let to = trace.partition_point(|p| p.0 < n.end + 0.1);
    let target = n.midi as f32;
    let on = |p: &Point| (take::fold(p.1, target) - target).abs() < 0.6;
    let on_time: f64 = trace[from..to]
        .windows(2)
        .filter(|w| on(&w[0]) && on(&w[1]))
        .map(|w| (w[1].0 - w[0].0).min(0.1))
        .sum();
    on_time > 0.4 * (n.end - n.start - 0.15)
}

impl App {
    /// The lowest and highest note held, if known.
    pub(super) fn voice(&self) -> Option<(i32, i32)> {
        let (low, high) = (self.set.voice_low as i32, self.set.voice_high as i32);
        (low > 0 && high > low).then_some((low, high))
    }

    /// How far to move the song so that it suits the voice.
    pub(super) fn key_for_voice(&self) -> Option<i32> {
        let (low, high) = self.voice()?;
        let notes = self.target();
        (!notes.is_empty()).then(|| range::best_key(notes, low, high))
    }

    fn start_warm(&mut self, scales: bool) {
        self.send(Command::Pause);
        self.set_checking(true);
        if self.checking.is_none() {
            return; // no microphone; the status line says why
        }
        self.warm = Warm::default();
        // Known notes stay; a search can only add to them.
        let known = self.voice();
        self.warm.finder.low = known.map(|v| v.0);
        self.warm.finder.high = known.map(|v| v.1);
        if scales {
            let (low, high) = self.voice().unwrap_or(USUAL);
            self.warm.notes = range::fives(low, high);
        }
    }

    fn tick_warm(&mut self) {
        let Some(live) = self.checking.as_ref().map(|c| c.midi) else {
            return;
        };
        // A song in the speakers would be measured instead of you.
        if self.is_playing() && self.warm.began.elapsed().as_secs_f64() > 0.5 {
            return self.set_checking(false);
        }
        let w = &mut self.warm;
        let now = w.began.elapsed().as_secs_f64();
        if let Some(p) = live {
            // The pitch is that of the last tenth of a second.
            w.trace.push((now - 0.05, p));
        }
        if w.notes.is_empty() {
            w.finder.feed(now, live);
            if let (Some(low), Some(high)) = (w.finder.low, w.finder.high) {
                if high > low {
                    self.set.voice_low = low as f64;
                    self.set.voice_high = high as f64;
                }
            }
            return;
        }
        let mut strike = None;
        while w.notes.get(w.struck).is_some_and(|n| n.start <= now) {
            strike = Some(w.notes[w.struck].midi);
            w.struck += 1;
        }
        while w.notes.get(w.over).is_some_and(|n| n.end + 0.15 <= now) {
            w.hit += hit(&w.trace, &w.notes[w.over]) as usize;
            w.over += 1;
        }
        let over = w.notes.last().is_some_and(|n| now > n.end + 1.0);
        if let Some(n) = strike {
            self.hear_note(n);
        }
        if over {
            self.set_checking(false);
        }
    }

    pub(super) fn warm_screen(&mut self, ui: &mut egui::Ui) {
        self.tick_warm();
        let t = th();
        let on = self.checking.is_some();
        let scales = !self.warm.notes.is_empty();
        let foot = if t.simple { 118.0 } else { 78.0 };
        let height = (ui.available_height() - foot - 50.0).max(140.0);
        let note = self.checking.as_ref().and_then(|c| c.midi);
        let (low, high) = self.voice().unwrap_or(USUAL);
        let wander = self.warm.finder.wander.filter(|_| on && !scales);
        section(
            ui,
            "Warm-up",
            |ui| {
                if let Some(w) = wander {
                    let c = if w < 20.0 { t.you } else { t.weak };
                    ui.label(RichText::new(format!("Within {w:.0} cents")).color(c))
                        .on_hover_text("How far the held note wanders. A semitone is 100");
                }
            },
            |ui| {
                let size = Vec2::new(ui.available_width(), height);
                let pos = if on {
                    self.warm.began.elapsed().as_secs_f64()
                } else {
                    self.warm.trace.last().map_or(0.0, |p| p.0)
                };
                // The board's height comes from its notes: the range, and
                // whatever is sung beyond it.
                let edge = |midi| Note {
                    start: -9.0,
                    end: -9.0,
                    midi,
                };
                let (lo, hi) = match note {
                    Some(p) if !scales => (low.min(p as i32), high.max(p as i32 + 1)),
                    _ => (low, high),
                };
                let ends = [edge(lo), edge(hi)];
                widgets::melody(
                    ui,
                    &widgets::Melody {
                        notes: &self.warm.notes,
                        lead: &ends,
                        moves: &[],
                        words: &[],
                        trace: &self.warm.trace,
                        key: 0,
                        pos,
                        part: 0.0,
                        scene: None,
                        live: note,
                        pale_notes: false,
                        note_edge: self.set.note_edge,
                        names: true,
                        width: 9.0,
                        free: false,
                        any_octave: scales,
                        range: self.voice(),
                    },
                    size,
                )
            },
        );
        ui.add_space(6.0);
        section(
            ui,
            "Range",
            |_| {},
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let size = Vec2::new(98.0, 32.0);
                    for (is_scales, name) in [(false, "Find range"), (true, "Scales")] {
                        let running = on && scales == is_scales;
                        let k = if running {
                            Key::new("Stop").fill(t.miss)
                        } else if !is_scales {
                            Key::new(name).fill(t.you)
                        } else {
                            Key::new(name)
                        };
                        if ui.add(k.min_size(size)).clicked() {
                            if running {
                                self.set_checking(false);
                            } else {
                                self.start_warm(is_scales);
                            }
                        }
                    }
                    ui.add_space(12.0);
                    self.range_keys(ui);
                    ui.add_space(12.0);
                    if self.warm.over > 0 {
                        ui.label(RichText::new("Notes hit").weak());
                        let of = self.warm.over;
                        ui.label(format!("{} of {of}", self.warm.hit));
                    } else if on {
                        ui.label(RichText::new("Mic").weak());
                        let level = self.mic.as_ref().map_or(0.0, |m| m.level());
                        widgets::meter(ui, level * 3.0, Vec2::new(160.0, 12.0));
                    }
                });
            },
        );
    }

    /// Lowest and highest, to hear and to correct by hand.
    fn range_keys(&mut self, ui: &mut egui::Ui) {
        let known = self.voice();
        let (mut low, mut high) = known.unwrap_or((0, 0));
        for (name, note, up) in [("Lowest", &mut low, false), ("Highest", &mut high, true)] {
            ui.label(RichText::new(name).weak());
            let Some(_) = known else {
                ui.label("-");
                ui.add_space(8.0);
                continue;
            };
            let tip = |by| match (up, by) {
                (true, 1) | (false, -1) => "Wider",
                _ => "Narrower",
            };
            if ui.key("-").on_hover_text(tip(-1)).clicked() {
                *note -= 1;
            }
            let k = Key::new(note_name(*note)).min_size(Vec2::new(44.0, 0.0));
            if ui.add(k).on_hover_text("Hear it").clicked() {
                self.hear_note(*note);
            }
            if ui.key("+").on_hover_text(tip(1)).clicked() {
                *note += 1;
            }
            ui.add_space(8.0);
        }
        if known.is_none() {
            return;
        }
        if high > low {
            self.set.voice_low = low.clamp(24, 96) as f64;
            self.set.voice_high = high.clamp(24, 96) as f64;
            // Or the search would undo it.
            self.warm.finder.low = Some(low);
            self.warm.finder.high = Some(high);
        }
        if ui.key("Clear").clicked() {
            self.set.voice_low = 0.0;
            self.set.voice_high = 0.0;
            self.warm.finder = RangeFinder::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn passing_through_a_note_is_no_hit() {
        let n = Note {
            start: 1.0,
            end: 1.42,
            midi: 60,
        };
        let sing = |p: &dyn Fn(f64) -> f32| -> Vec<Point> {
            (0..60)
                .map(|i| 0.8 + i as f64 / 60.0)
                .map(|t| (t, p(t)))
                .collect()
        };
        assert!(hit(&sing(&|_| 48.2), &n), "an octave lower is fine");
        assert!(!hit(&sing(&|t| 55.0 + 20.0 * (t - 1.0) as f32), &n));
        assert!(
            !hit(&sing(&|t| if t < 1.15 { 60.0 } else { 63.0 }), &n),
            "only the piano"
        );
        let late = |t: f64| if t < 1.25 { 55.0 } else { 60.0 };
        assert!(hit(&sing(&late), &n), "a quarter of a second late");
        assert!(!hit(&[], &n));
    }

    use crate::look::Look;
    use std::path::PathBuf;

    #[test]
    fn a_known_range_offers_a_key() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = demo.join("Corvio Demo - Line by Line.wav");
        let mut look = Look::new();
        look.run(&format!("open:{};click:Sing;click:Karaoke", demo.display()));
        for _ in 0..200 {
            look.wait(0.05);
            if !look.app.state().app().map.busy() {
                break;
            }
        }
        assert!(look.names(|n| n.starts_with("Fits")).is_empty());
        // The song's own range, moved down by two.
        {
            let mut state = look.app.state_mut().app();
            let notes = state.map.notes.iter().map(|n| n.midi);
            let (low, high) = (notes.clone().min().unwrap(), notes.max().unwrap());
            state.set.voice_low = (low - 2) as f64;
            state.set.voice_high = (high - 2) as f64;
        }
        look.wait(0.05);
        assert!(look.click("Fits -2"));
        look.wait(0.05);
        assert_eq!(look.app.state().app().pitch, -2);
        assert!(look.names(|n| n.starts_with("Fits")).is_empty());
    }
}
