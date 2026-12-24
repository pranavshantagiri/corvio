//! Recall, the third exercise of Learn: words of the line are hidden, and you
//! type or click them. It needs no microphone and no times.

use super::*;
use corvio_core::learn::gaps::{self, Gaps, Hide};

#[derive(Default)]
pub(super) struct Recall {
    /// The line in `gaps`, and its text, to notice new lyrics.
    line: Option<(usize, String)>,
    gaps: Gaps,
    hide: Hide,
    /// Goes up with every try, so that other words are hidden.
    turn: usize,
    typed: String,
    choices: Vec<String>,
    /// A wrong word was tried just now.
    miss: bool,
    /// When the last word was filled in.
    done: Option<std::time::Instant>,
}

impl App {
    pub(super) fn recalling(&self) -> bool {
        self.way == Way::Learn && self.set.recall && self.practice.is_none()
    }

    /// Words of this line are hidden, so nothing else may show them.
    pub(super) fn is_secret(&self, line: usize) -> bool {
        self.recalling()
            && !self.recall.gaps.done()
            // A chorus is hidden wherever it stands.
            && self.recall.line.as_ref().is_some_and(|l| {
                l.0 == line || gaps::same_line(&l.1, &self.lyrics.lines[line].text)
            })
    }

    /// The line to fill in, made anew when another is chosen.
    fn tick_recall(&mut self) {
        let i = self.selected.unwrap_or(0);
        let Some(l) = self.lyrics.lines.get(i) else {
            self.recall.line = None;
            self.recall.gaps = Gaps::default();
            return;
        };
        let same = self.recall.line.as_ref();
        if !same.is_some_and(|(k, text)| *k == i && *text == l.text) {
            self.recall.hide = Hide::Gaps;
            self.start_recall(i);
        }
        // The line is heard to its end before the next one comes.
        let over = self.recall.done.is_some_and(|d| {
            let wait = if self.is_playing() { 20.0 } else { 0.7 };
            d.elapsed().as_secs_f64() > wait
        });
        if !over {
            return;
        }
        let clean = self.recall.gaps.shown + self.recall.gaps.wrong == 0;
        match self.recall.hide.harder() {
            Some(h) if clean => self.recall.hide = h,
            None if clean => {
                if self.set.auto_next {
                    let lines = &self.lyrics.lines;
                    let next = (i + 1..lines.len()).find(|&k| has_words(&lines[k].text));
                    match next {
                        Some(k) => return self.select_line(k, true),
                        None => self.recall.done = None,
                    }
                }
                // Stay, with the whole line to see.
                self.recall.done = None;
                return;
            }
            _ => {}
        }
        self.start_recall(i);
    }

    fn start_recall(&mut self, i: usize) {
        let r = &mut self.recall;
        let text = self.lyrics.lines[i].text.clone();
        r.turn += 1;
        r.gaps = Gaps::new(&text, r.hide, r.turn);
        r.line = Some((i, text));
        r.typed.clear();
        r.done = None;
        r.miss = false;
        self.new_choices();
    }

    fn new_choices(&mut self) {
        let r = &mut self.recall;
        let Some((i, _)) = r.line else { return };
        // Words from nearby lines are the ones to mix it up with.
        let lines = &self.lyrics.lines;
        let others: Vec<&str> = (1..6)
            .filter_map(|k| lines.get((i + k * 2) % lines.len()))
            .map(|l| l.text.as_str())
            .collect();
        r.choices = r.gaps.choices(&others.join(" "), 3);
    }

    /// Space: hear the line, or stop it. The Space that ends the last word is
    /// no wish to stop it.
    pub(super) fn hear_recall(&mut self) {
        let just_now = |t: std::time::Instant| t.elapsed().as_secs_f64() < 0.7;
        if self.recall.done.is_some_and(just_now) {
            return;
        }
        match self.recall.line {
            _ if self.is_playing() => self.send(Command::Pause),
            Some((i, _)) if self.lyrics.span(i).is_some() => {
                self.loop_line = false;
                self.play_line(i);
            }
            _ => {}
        }
    }

    fn try_word(&mut self, word: &str, typed: bool) {
        let song = self.lyrics.plain_text();
        let r = &mut self.recall;
        let right = r.gaps.fill(word, typed, &song);
        r.miss = !right;
        r.typed.clear();
        if right {
            self.filled();
        }
    }

    /// A word was filled in or shown.
    fn filled(&mut self) {
        if !self.recall.gaps.done() {
            return self.new_choices();
        }
        let r = &mut self.recall;
        r.choices.clear();
        r.done = Some(std::time::Instant::now());
        let clean = r.gaps.shown + r.gaps.wrong == 0;
        let Some((i, _)) = r.line else { return };
        if clean && r.hide == Hide::All {
            self.lamps.entry(i as i64).or_default().words = true;
            let id = self.song.as_ref().and_then(|s| s.id);
            if let (Some(st), Some(id)) = (&self.store, id) {
                let _ = st.light_words(id, i as i64);
            }
        }
        if self.lyrics.span(i).is_some() {
            self.loop_line = false;
            self.play_line(i);
        }
    }

    /// The line with its gaps, the box to type in and the words to click.
    pub(super) fn recall_board(&mut self, ui: &mut egui::Ui, size: Vec2) {
        self.tick_recall();
        let t = th();
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        ui.painter().rect_filled(rect, t.corner, t.well);
        let r = &self.recall;
        if r.line.is_none() || r.gaps.words.is_empty() {
            return;
        }
        let next = r.gaps.next();
        // One long string with a mark for each gap, laid out by egui so that
        // long lines wrap.
        let big = (rect.height() * 0.15).clamp(22.0, 44.0);
        let font = widgets::lyric_font(big);
        let mut job = egui::text::LayoutJob::default();
        job.halign = Align::Center;
        job.wrap.max_width = rect.width() - 48.0;
        for (i, w) in r.gaps.words.iter().enumerate() {
            let (text, color) = match (r.gaps.hidden[i], next == Some(i)) {
                (true, true) if r.miss => ("____".to_string(), t.miss),
                (true, true) => ("____".to_string(), t.you),
                (true, false) => ("____".to_string(), t.weak),
                _ if next.is_none() => (w.clone(), t.song),
                _ => (w.clone(), t.text),
            };
            let gap = if i == 0 { 0.0 } else { big * 0.35 };
            job.append(&text, gap, egui::TextFormat::simple(font.clone(), color));
            job.append(" ", 0.0, egui::TextFormat::simple(font.clone(), color));
        }
        let g = ui.painter().layout_job(job);
        let at = egui::pos2(
            rect.center().x,
            rect.top() + rect.height() * 0.3 - g.size().y * 0.5,
        );
        ui.painter().galley(at, g, t.text);
        if next.is_none() {
            return;
        }
        let mut low = rect.shrink(16.0);
        low.min.y = rect.top() + rect.height() * 0.58;
        let mut ui = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(low)
                .layout(egui::Layout::top_down(Align::Center)),
        );
        let (mut tried, mut picked) = (false, None);
        let edit = egui::TextEdit::singleline(&mut self.recall.typed)
            .frame(false)
            .font(widgets::lyric_font(18.0))
            .horizontal_align(Align::Center)
            .desired_width(220.0)
            .hint_text("Next word");
        let (seat, _) = ui.allocate_exact_size(Vec2::new(240.0, 34.0), egui::Sense::hover());
        let line = egui::Stroke::new(1.5, t.weak);
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect(seat, t.corner, t.panel, line, inside);
        let e = ui.put(seat.shrink(5.0), edit);
        ui.add_space(10.0);
        // Centred by hand: a wrapped row does not centre itself.
        let font = egui::TextStyle::Button.resolve(ui.style());
        let gaps = ui.spacing().item_spacing.x + 2.0 * ui.spacing().button_padding.x;
        let choices = self.recall.choices.iter();
        let guess: f32 = choices
            .map(|w| {
                let g = ui.painter().layout_no_wrap(w.clone(), font.clone(), t.text);
                g.size().x + gaps
            })
            .sum();
        let side = ((ui.available_width() - guess) * 0.5).max(0.0);
        ui.horizontal_wrapped(|ui| {
            ui.add_space(side);
            for w in &self.recall.choices {
                if ui.key(w).clicked() {
                    picked = Some(w.clone());
                }
            }
        });
        let ends = |i: &egui::InputState| {
            i.key_pressed(egui::Key::Enter) || i.key_pressed(egui::Key::Space)
        };
        if e.has_focus() || e.lost_focus() {
            tried = ui.input(ends) && !self.recall.typed.trim().is_empty();
        }
        if let Some(w) = picked {
            self.try_word(&w, false);
        } else if tried {
            let w = self.recall.typed.trim().to_string();
            self.try_word(&w, true);
            e.request_focus();
        }
    }

    /// The keys below the board.
    pub(super) fn recall_keys(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let Some((i, _)) = self.recall.line.clone() else {
            return;
        };
        for (hide, name) in [
            (Hide::Gaps, "Gaps"),
            (Hide::End, "Second half"),
            (Hide::All, "Whole line"),
        ] {
            let k = Key::new(name).on(self.recall.hide == hide);
            if ui.add(k.min_size(Vec2::new(76.0, size.y))).clicked() {
                self.recall.hide = hide;
                self.start_recall(i);
            }
        }
        ui.add_space(10.0);
        let small = Vec2::new(64.0, size.y);
        let can = self.lyrics.span(i).is_some();
        if ui
            .add_enabled(can, Key::new("Hear").min_size(small))
            .clicked()
        {
            self.loop_line = false;
            self.play_line(i);
        }
        let open = !self.recall.gaps.done();
        let k = Key::new("Show word").min_size(small);
        if ui.add_enabled(open, k).clicked() {
            self.recall.gaps.show();
            self.recall.miss = false;
            self.filled();
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::look::Look;
    use std::path::PathBuf;

    #[test]
    fn words_are_hidden_until_filled_in() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = demo.join("Corvio Demo - Line by Line.wav");
        let mut look = Look::new();
        look.run(&format!("open:{};click:Sing;click:Learn", demo.display()));
        look.run(
            "click:Recall;wait:0.1;click:Slowly line by line;wait:0.4;click:Whole line;wait:0.1",
        );
        assert!(!look.shows("Slowly line by line"), "the answer can be read");
        assert!(look.shows("Every word you learn"));
        for word in ["slowly", "line", "by", "line"] {
            assert!(look.click(word), "no key for {word}");
            look.wait(0.05);
        }
        {
            let state = look.app.state();
            let app = state.app();
            assert!(app.recall.gaps.done());
            assert!(app.lamps[&1].words, "the lamp is off");
        }
        // Space right after the last word, and once more later.
        for _ in 0..2 {
            look.run("key:Space;wait:0.8");
            let state = look.app.state();
            let app = state.app();
            assert!(app.practice.is_none() && app.recalling(), "left Recall");
        }
    }
}
