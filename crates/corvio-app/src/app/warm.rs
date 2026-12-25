//! Warm-up: finds your range from notes you hold, and scales to sing along.

use super::*;
use corvio_core::practice::coach::note_name;
use corvio_core::practice::range::{self, RangeFinder};
use corvio_core::practice::routine::{self, Plan, EXERCISES};
use corvio_core::practice::take::{self, Note, Point};

pub(super) struct Warm {
    began: std::time::Instant,
    finder: RangeFinder,
    trace: Vec<Point>,
    /// The scales to sing, or none while finding the range.
    notes: Vec<Note>,
    /// The exercise of the routine that is running, and what it asks for.
    step: Option<usize>,
    plan: Plan,
    /// The exercises that were gone through.
    done: [bool; EXERCISES.len()],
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
            step: None,
            plan: Plan::default(),
            done: Default::default(),
            struck: 0,
            over: 0,
            hit: 0,
        }
    }
}

/// Where the routine comes from, and more to read.
const LINKS: [(&str, &str, &str); 7] = [
    (
        "Warm-ups and practice",
        "Monroe Community College",
        "https://courses.lumenlearning.com/atd-monroecc-voiceclass/chapter/basics-of-singing-2-warmups-and-practice-technique/",
    ),
    (
        "Teacher's guide to warm-ups",
        "Trinity College London",
        "https://resources.trinitycollege.com/sing/warm-ups",
    ),
    (
        "Warming up the voice",
        "St. Olaf College",
        "https://wp.stolaf.edu/musician-health/warming-up-the-voice/",
    ),
    (
        "Humming",
        "Cambridge University Hospitals",
        "https://cuh.nhs.uk/patient-information/humming-exercises",
    ),
    (
        "Lip trills",
        "Hull University Teaching Hospitals",
        "https://www.hey.nhs.uk/patient-leaflet/lip-trills/",
    ),
    (
        "Singing through a straw",
        "Cambridge University Hospitals",
        "https://cuh.nhs.uk/patient-information/semi-occluded-vocal-tract-exercises",
    ),
    (
        "Taking care of your voice",
        "US National Institutes of Health",
        "https://www.nidcd.nih.gov/health/taking-care-your-voice",
    ),
];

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

/// The air in the lungs, as a hill that passes the line: up while breathing
/// in, down while it goes out.
fn lungs(ui: &mut egui::Ui, size: Vec2, breaths: &[(f64, f64, bool)], now: f64) {
    let t = th();
    let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
    let p = ui.painter().with_clip_rect(r);
    p.rect_filled(r, t.corner, t.well);
    let line = r.left() + r.width() * 0.3;
    let each = r.width() / 16.0;
    let foot = r.bottom() - 26.0;
    let x = |at: f64| line + (at - now) as f32 * each;
    let y = |air: f32| foot - air * (r.height() - 60.0);
    let mut air_now = 0.0;
    for &(a, b, goes_in) in breaths {
        let air = |at: f64| {
            let f = ((at - a) / (b - a)).clamp(0.0, 1.0) as f32;
            if goes_in {
                f * f * (3.0 - 2.0 * f)
            } else {
                1.0 - f
            }
        };
        if (a..b).contains(&now) {
            air_now = air(now);
        }
        let color = if goes_in { t.song } else { t.you };
        let steps = ((b - a) * 12.0) as usize;
        let mut top = Vec::with_capacity(steps + 1);
        for k in 0..steps {
            let from = a + (b - a) * k as f64 / steps as f64;
            let to = a + (b - a) * (k + 1) as f64 / steps as f64;
            let at = egui::pos2(x(from), y(air(from)));
            top.push(at);
            if k + 1 == steps {
                top.push(egui::pos2(x(to), y(air(to))));
            }
            // A bar for each step, like the lamps elsewhere.
            let bar = egui::Rect::from_min_max(at, egui::pos2(x(to) - 1.5, foot));
            let part = if to <= now { 0.12 } else { 0.38 };
            p.rect_filled(bar, 0.0, color.gamma_multiply(part));
        }
        p.line(top, egui::Stroke::new(2.5, color));
        let count = (b - a).round() as usize;
        for k in 0..count {
            let at = egui::pos2(x(a + k as f64 + 0.5), r.bottom() - 13.0);
            let font = egui::FontId::proportional(14.0);
            let ink = if (a + k as f64..a + k as f64 + 1.0).contains(&now) {
                t.lit
            } else {
                t.weak
            };
            p.text(
                at,
                egui::Align2::CENTER_CENTER,
                (k + 1).to_string(),
                font,
                ink,
            );
        }
    }
    p.vline(line, r.y_range(), egui::Stroke::new(1.0, t.weak));
    p.circle_filled(egui::pos2(line, y(air_now)), 8.0, t.lit);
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
        self.warm = Warm {
            done: self.warm.done,
            ..Default::default()
        };
        // Known notes stay; a search can only add to them.
        let known = self.voice();
        self.warm.finder.low = known.map(|v| v.0);
        self.warm.finder.high = known.map(|v| v.1);
        if scales {
            let (low, high) = self.voice().unwrap_or(USUAL);
            self.warm.notes = range::fives(low, high);
        }
    }

    /// Begin exercise `i` of the routine. It also runs without a microphone.
    fn start_step(&mut self, i: usize) {
        self.send(Command::Pause);
        if self.checking.is_none() {
            self.set_checking(true);
        }
        let (low, high) = self.voice().unwrap_or(USUAL);
        let first = routine::first_note(low, high);
        // Time to read what comes, and longer the first time.
        let plan = EXERCISES[i].plan(first, high, 4.0);
        self.warm = Warm {
            done: self.warm.done,
            step: Some(i),
            notes: plan.notes.clone(),
            plan,
            ..Default::default()
        };
    }

    pub(super) fn stop_warm(&mut self) {
        self.warm.step = None;
        self.set_checking(false);
    }

    fn tick_warm(&mut self) {
        if self.checking.is_none() && self.warm.step.is_none() {
            return;
        }
        let live = self.checking.as_ref().and_then(|c| c.midi);
        // A song in the speakers would be measured instead of you.
        if self.is_playing() && self.warm.began.elapsed().as_secs_f64() > 0.5 {
            return self.stop_warm();
        }
        let w = &mut self.warm;
        let now = w.began.elapsed().as_secs_f64();
        if let Some(p) = live {
            // The pitch is that of the last tenth of a second.
            w.trace.push((now - 0.05, p));
        }
        if w.notes.is_empty() && w.step.is_none() {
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
        if w.step.is_some() {
            while let Some(s) = w.plan.strikes.get(w.struck).filter(|s| s.0 <= now) {
                strike = Some(s.1);
                w.struck += 1;
            }
        } else {
            while w.notes.get(w.struck).is_some_and(|n| n.start <= now) {
                strike = Some(w.notes[w.struck].midi);
                w.struck += 1;
            }
        }
        while w.notes.get(w.over).is_some_and(|n| n.end + 0.15 <= now) {
            w.hit += hit(&w.trace, &w.notes[w.over]) as usize;
            w.over += 1;
        }
        let over = match w.step {
            Some(_) => now > w.plan.end,
            None => w.notes.last().is_some_and(|n| now > n.end + 1.0),
        };
        if let Some(n) = strike {
            self.hear_note(n);
        }
        if over {
            let Some(i) = self.warm.step else {
                return self.stop_warm();
            };
            self.warm.done[i] = true;
            if i + 1 < EXERCISES.len() {
                self.start_step(i + 1);
            } else {
                self.stop_warm();
            }
        }
    }

    /// The eight exercises, what they are, and where to read more.
    fn routine_panel(&mut self, ui: &mut egui::Ui) {
        let t = th();
        let now = self.warm.step;
        let mut go = None;
        let mut stop = false;
        section(
            ui,
            "Routine, 6 minutes",
            |_| {},
            |ui| {
                ui.spacing_mut().item_spacing.y = 2.0;
                for (i, e) in EXERCISES.iter().enumerate() {
                    let on = now == Some(i);
                    let size = Vec2::new(ui.available_width(), 27.0);
                    let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                    let kind = egui::WidgetType::SelectableLabel;
                    resp.widget_info(|| egui::WidgetInfo::selected(kind, true, on, e.name));
                    widgets::row_back(ui, r, i, on, resp.hovered() || resp.has_focus());
                    let p = ui.painter();
                    let mid = r.left_center();
                    widgets::lamp(p, mid + Vec2::new(12.0, 0.0), self.warm.done[i]);
                    let ink = if on { t.lit } else { t.text };
                    let font = egui::FontId::proportional(14.0);
                    let at = mid + Vec2::new(26.0, 0.0);
                    p.text(at, egui::Align2::LEFT_CENTER, e.name, font, ink);
                    let at = r.right_center() - Vec2::new(8.0, 0.0);
                    let font = egui::FontId::proportional(13.0);
                    p.text(at, egui::Align2::RIGHT_CENTER, e.sound, font, t.weak);
                    if resp.clicked() {
                        go = Some(i);
                    }
                }
                ui.add_space(8.0);
                let size = Vec2::new(ui.available_width(), 40.0);
                if now.is_some() {
                    let k = Key::new("Stop routine").fill(t.miss).text(16.0);
                    stop = ui.add(k.min_size(size)).clicked();
                } else {
                    let all = self.warm.done.iter().all(|d| *d);
                    let next = self.warm.done.iter().position(|d| !d);
                    let name = match next {
                        Some(i) if i > 0 => "Continue routine",
                        _ => "Start routine",
                    };
                    let k = Key::new(name).fill(t.you).text(16.0);
                    if ui.add(k.min_size(size)).clicked() {
                        if all {
                            self.warm.done = Default::default();
                        }
                        go = Some(next.unwrap_or(0));
                    }
                }
                ui.add_space(6.0);
                let note = "Stop if it hurts or you feel dizzy. Rest a hoarse voice; \
                            see a doctor if it lasts two weeks.";
                ui.label(RichText::new(note).small().weak());
            },
        );
        ui.add_space(6.0);
        section(
            ui,
            "Read more",
            |_| {},
            |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        for (name, who, link) in LINKS {
                            let size = Vec2::new(ui.available_width(), 40.0);
                            let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                            let kind = egui::WidgetType::Link;
                            resp.widget_info(|| egui::WidgetInfo::labeled(kind, true, name));
                            let near = resp.hovered() || resp.has_focus();
                            widgets::row_back(ui, r, 0, false, near);
                            let ink = if near { t.lit } else { t.text };
                            let p = ui.painter().with_clip_rect(r);
                            let left = egui::Align2::LEFT_CENTER;
                            let at = r.left_top() + Vec2::new(8.0, 12.0);
                            p.text(at, left, name, egui::FontId::proportional(14.0), ink);
                            let at = r.left_top() + Vec2::new(8.0, 29.0);
                            p.text(at, left, who, egui::FontId::proportional(11.5), t.weak);
                            if resp.on_hover_text("Opens in the browser").clicked() {
                                ui.ctx().open_url(egui::OpenUrl::new_tab(link));
                            }
                        }
                    });
            },
        );
        if stop {
            self.stop_warm();
        }
        if let Some(i) = go {
            self.start_step(i);
        }
    }

    /// What to do now, large, with lamps for each breath.
    fn tell(&self, ui: &mut egui::Ui, size: Vec2) {
        let t = th();
        let (r, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        crate::hud::glass(ui.painter(), r);
        let Some(i) = self.warm.step else { return };
        let e = &EXERCISES[i];
        let p = ui.painter().with_clip_rect(r);
        let left = egui::Align2::LEFT_CENTER;
        let at = r.left_center() + Vec2::new(20.0, 0.0);
        let c = crate::hud::glow(&p, at, left, e.sound, 38.0, t.you);
        let x = c.right() + 24.0;
        let up = Vec2::new(0.0, -13.0);
        let big = egui::FontId::proportional(20.0);
        let mid = egui::pos2(x, r.center().y);
        p.text(mid + up, left, e.name, big, t.lit);
        let small = egui::FontId::proportional(15.0);
        p.text(mid - up, left, e.tell, small, t.text);
        let now = self.warm.began.elapsed().as_secs_f64();
        let first = self.warm.plan.strikes.first().map(|s| s.0);
        let first = first.or(self.warm.plan.breaths.first().map(|b| b.0));
        let breath = self
            .warm
            .plan
            .breaths
            .iter()
            .find(|b| (b.0..b.1).contains(&now));
        let right = r.right() - 20.0;
        if self.warm.over > 0 {
            let big = egui::FontId::proportional(20.0);
            let small = egui::FontId::proportional(13.0);
            let n = format!("{} of {}", self.warm.hit, self.warm.over);
            let at = egui::pos2(right, r.center().y - 13.0);
            p.text(at, egui::Align2::RIGHT_CENTER, n, big, t.you);
            let at = egui::pos2(right, r.center().y + 13.0);
            p.text(at, egui::Align2::RIGHT_CENTER, "Notes hit", small, t.weak);
        }
        let (word, left, of, color) = match (breath, first) {
            (Some(&(a, b, true)), _) => ("Breathe in", b - now, b - a, t.song),
            (Some(&(a, b, false)), _) => ("Hiss", b - now, b - a, t.you),
            (None, Some(f)) if now < f => ("Ready", f - now, 4.0, t.weak),
            _ => return,
        };
        let at = egui::pos2(right, r.center().y - 13.0);
        let big = egui::FontId::proportional(20.0);
        p.text(at, egui::Align2::RIGHT_CENTER, word, big, color);
        for k in 0..of.round() as usize {
            let c = egui::pos2(right - 5.0 - k as f32 * 16.0, r.center().y + 14.0);
            let on = (k as f64) < left;
            let ink = if on {
                color
            } else {
                t.weak.gamma_multiply(0.25)
            };
            p.circle_filled(c, 5.0, ink);
        }
    }

    pub(super) fn warm_screen(&mut self, ui: &mut egui::Ui) {
        self.tick_warm();
        let t = th();
        let routine = self.warm.step.is_some();
        let on = self.checking.is_some() || routine;
        let scales = !self.warm.notes.is_empty() || routine;
        egui::SidePanel::right("routine")
            .exact_width(268.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 6,
                ..Default::default()
            }))
            .show_inside(ui, |ui| self.routine_panel(ui));
        // With the range in two rows when there is no room for one.
        let narrow = if ui.available_width() < 620.0 {
            48.0
        } else {
            0.0
        };
        let foot = match routine {
            true => 0.0,
            false if t.simple => 126.0 + narrow,
            false => 90.0 + narrow,
        };
        let told = if routine { 92.0 } else { 0.0 };
        let height = (ui.available_height() - foot - told - 50.0).max(120.0);
        if routine {
            self.tell(ui, Vec2::new(ui.available_width(), 86.0));
            ui.add_space(6.0);
        }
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
                if !self.warm.plan.breaths.is_empty() {
                    let now = self.warm.began.elapsed().as_secs_f64();
                    return lungs(ui, size, &self.warm.plan.breaths, now);
                }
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
                );
            },
        );
        if routine {
            return;
        }
        ui.add_space(6.0);
        section(
            ui,
            "Range",
            |_| {},
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let size = Vec2::new(120.0, 42.0);
                    for (is_scales, name) in [(false, "Find range"), (true, "Scales")] {
                        let running = on && !routine && scales == is_scales;
                        let k = if running {
                            Key::new("Stop").fill(t.miss)
                        } else if !is_scales {
                            Key::new(name).fill(t.you)
                        } else {
                            Key::new(name)
                        };
                        if ui.add(k.min_size(size)).clicked() {
                            if running {
                                self.stop_warm();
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
                    } else if self.checking.is_some() {
                        ui.label(RichText::new("Mic").weak());
                        let level = self.mic.as_ref().map_or(0.0, |m| m.level());
                        let (r, _) =
                            ui.allocate_exact_size(Vec2::new(150.0, 14.0), egui::Sense::hover());
                        crate::hud::ladder(ui.painter(), r, (level * 3.0).min(1.0));
                    }
                });
            },
        );
    }

    /// Lowest and highest, to hear and to correct by hand.
    fn range_keys(&mut self, ui: &mut egui::Ui) {
        let step = Vec2::new(36.0, 42.0);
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
            if ui
                .add(Key::new("-").min_size(step))
                .on_hover_text(tip(-1))
                .clicked()
            {
                *note -= 1;
            }
            let k = Key::new(note_name(*note))
                .text(17.0)
                .min_size(Vec2::new(58.0, 42.0));
            if ui.add(k).on_hover_text("Hear it").clicked() {
                self.hear_note(*note);
            }
            if ui
                .add(Key::new("+").min_size(step))
                .on_hover_text(tip(1))
                .clicked()
            {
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
        look.run(&format!("open:{};click:Karaoke", demo.display()));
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
