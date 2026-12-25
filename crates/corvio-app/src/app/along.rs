//! The Karaoke screen: the song at the left, its words or notes over the
//! rest, and one large button to record. What it does is in `sing.rs`.

use super::*;
use crate::hud;
use egui::{pos2, vec2, Align2, FontId, Rect, Sense};

impl App {
    pub(super) fn karaoke_screen(&mut self, ctx: &egui::Context) {
        let gap = if th().simple { 10 } else { 6 };
        let bare = egui::Frame::new().fill(th().back());
        let around = |left, right, top, bottom| {
            bare.inner_margin(egui::Margin {
                left,
                right,
                top,
                bottom,
            })
        };
        egui::TopBottomPanel::bottom("karaoke_bar")
            .frame(around(gap, gap, 0, gap))
            .show_separator_line(false)
            .show(ctx, |ui| {
                self.wave_row(ui, 46.0);
                ui.add_space(6.0);
                self.record_row(ui);
            });
        egui::SidePanel::left("karaoke_song")
            .exact_width(if ctx.screen_rect().width() > 1040.0 {
                262.0
            } else {
                240.0
            })
            .resizable(false)
            .frame(around(gap, 0, gap, gap))
            .show_separator_line(false)
            .show(ctx, |ui| self.song_column(ui));
        // In a narrow window the notes need all of it; the words are on them.
        if self.set.karaoke_notes && ctx.screen_rect().width() > 1040.0 {
            egui::SidePanel::right("karaoke_lines")
                .default_width(280.0)
                .width_range(180.0..=420.0)
                .frame(around(0, gap, gap, gap))
                .show_separator_line(false)
                .show(ctx, |ui| {
                    let n = self.lyrics.lines.len().to_string();
                    let count = |ui: &mut egui::Ui| {
                        ui.label(RichText::new(n).small().weak());
                    };
                    section(ui, "Lyrics", count, |ui| self.line_list(ui))
                });
        }
        egui::CentralPanel::default()
            .frame(around(gap, gap, gap, gap))
            .show(ctx, |ui| {
                if self.set.karaoke_notes {
                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show(ui, |ui| self.stage(ui));
                    return;
                }
                if let Some(next) = self.tap_sync {
                    self.tap_banner(ui, next);
                    ui.add_space(6.0);
                }
                self.take_panel(ui);
                let rect = ui.available_rect_before_wrap();
                hud::glass(ui.painter(), rect);
                let (state, color) = self.state();
                let at = rect.left_top() + vec2(18.0, 20.0);
                let font = FontId::proportional(13.0);
                let p = ui.painter();
                p.text(at, Align2::LEFT_CENTER, state, font, color);
                let mut keys = rect.shrink2(vec2(16.0, 8.0));
                keys.max.y = keys.min.y + 26.0;
                let right = egui::Layout::right_to_left(Align::Center);
                let b = egui::UiBuilder::new().max_rect(keys).layout(right);
                let free = self.singing.is_none();
                let full = Key::new("Full screen");
                let mut top = ui.new_child(b);
                top.spacing_mut().item_spacing.x = 6.0;
                let big = top.add_enabled(free, full).clicked();
                if self.has_dub() {
                    let mut dub = self.dub.sing;
                    let r = top.switch(&mut dub, "Dub");
                    if r.on_hover_text("Your words instead of the song's")
                        .changed()
                    {
                        self.sing_dub(dub);
                    }
                }
                if big {
                    self.go_to(Tab::Player);
                    self.show_big(true);
                }
                let mut words = rect.shrink2(vec2(24.0, 14.0));
                words.min.y += 24.0;
                self.karaoke_words(ui, words);
            });
    }

    /// Cover, names, time and sound.
    fn song_column(&mut self, ui: &mut egui::Ui) {
        let t = th();
        let all = ui.available_rect_before_wrap();
        let gap = 6.0;
        let low = 122.0 + if t.simple { 52.0 } else { 42.0 };
        let glass = all.with_max_y(all.bottom() - low - gap);
        hud::glass(ui.painter(), glass);
        let inner = glass.shrink(14.0);
        let song = self.song.as_ref().unwrap();
        let side = (inner.height() - 132.0).clamp(40.0, inner.width());
        let art = Rect::from_min_size(
            pos2(inner.center().x - side * 0.5, inner.top()),
            Vec2::splat(side),
        );
        let r = ui.interact(art, ui.id().with("cover"), Sense::hover());
        let lean = hud::lean(ui, r.id, &r);
        let p = ui.painter().with_clip_rect(glass);
        match &song.large {
            Some(l) if !t.simple => {
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                hud::plate(&p, art, lean, Ok((l.id(), whole)));
            }
            l => player::cover(&p, art, l.as_ref(), &song.title),
        }
        let mut y = art.bottom() + 10.0;
        let mut line = |text: &str, size: f32, ink| {
            let font = FontId::proportional(size);
            let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(inner.width());
            p.galley(pos2(inner.left(), y), p.layout_job(job), ink);
            y += size + 6.0;
        };
        line(&song.title, 19.0, t.lit);
        line(&song.artist, 14.0, t.text);
        line(song.album.as_deref().unwrap_or(""), 12.5, t.weak);
        let clock = widgets::fmt_clock(self.position_secs());
        let at = pos2(inner.left(), inner.bottom() - 13.0);
        let c = hud::glow(&p, at, Align2::LEFT_CENTER, &clock, 30.0, t.song);
        let end = format!("/ {}", widgets::fmt_clock(song.duration));
        let small = FontId::proportional(13.0);
        let at = c.right_center() + vec2(8.0, 3.0);
        p.text(at, Align2::LEFT_CENTER, end, small, t.weak);

        let low = all.with_min_y(all.bottom() - low);
        self.sound_block(&mut ui.new_child(egui::UiBuilder::new().max_rect(low)));
    }

    /// Play, the big button to record, and what the microphone hears.
    fn record_row(&mut self, ui: &mut egui::Ui) {
        const TALL: f32 = 64.0;
        let t = th();
        let size = vec2(ui.available_width(), TALL);
        let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
        let singing = self.singing.is_some();
        let part = |r: Rect, layout| egui::UiBuilder::new().max_rect(r).layout(layout);

        // In the middle, whatever is at its sides.
        let mid = Rect::from_center_size(rect.center(), Vec2::splat(TALL));
        let mut m = ui.new_child(egui::UiBuilder::new().max_rect(mid));
        let r = if singing {
            hud::round_key(&mut m, Icon::Stop, "Stop", TALL, t.miss)
        } else {
            hud::round_key(&mut m, Icon::Mic, "Record", TALL, t.you)
        };
        if r.clicked() {
            self.record_here();
        }

        let left = rect.with_max_x(mid.left() - 12.0);
        let mut l = ui.new_child(part(left, egui::Layout::left_to_right(Align::Center)));
        l.spacing_mut().item_spacing.x = 4.0;
        l.add_enabled_ui(!singing, |ui| {
            self.play_keys(ui, vec2(42.0, 42.0), 62.0);
            ui.add_space(8.0);
            for (notes, name) in [(false, "Lyrics"), (true, "Notes")] {
                let k = Key::new(name).on(self.set.karaoke_notes == notes);
                if ui.add(k.min_size(vec2(66.0, 42.0))).clicked() {
                    self.set.karaoke_notes = notes;
                }
            }
        });

        // What it does, and to what.
        let at = mid.right_center() + vec2(12.0, 0.0);
        let name = if singing { "Stop" } else { "Record" };
        let what = self.voices.get().filter(|_| !singing);
        let up = if what.is_some() { 9.0 } else { 0.0 };
        let p = ui.painter();
        let font = FontId::proportional(17.0);
        p.text(at - vec2(0.0, up), Align2::LEFT_CENTER, name, font, t.lit);
        if let Some(f) = what {
            let font = FontId::proportional(13.0);
            let mut job = egui::text::LayoutJob::simple_singleline(f.name.clone(), font, t.weak);
            job.wrap = egui::text::TextWrapping::truncate_at_width(100.0);
            let g = p.layout_job(job);
            p.galley(at + vec2(0.0, 2.0), g, t.weak);
        }
        let right = rect.with_min_x(mid.right() + 124.0);
        let mut r = ui.new_child(part(right, egui::Layout::right_to_left(Align::Center)));
        r.spacing_mut().item_spacing.x = 8.0;
        let on = self.checking.is_some();
        if !singing {
            let k = Key::new("Check mic").on(on).min_size(vec2(0.0, 42.0));
            let tip = "Shows the note you sing, without recording";
            if r.add(k).on_hover_text(tip).clicked() {
                self.set_checking(!on);
            }
        }
        let level = match &self.singing {
            Some(s) => Some((s.mic.level(), s.live.midi)),
            None => self
                .checking
                .as_ref()
                .and_then(|c| Some((self.mic.as_ref()?.level(), c.midi))),
        };
        match level {
            Some((level, note)) => {
                let room = (r.available_width() - 60.0).clamp(40.0, 260.0);
                let (bar, _) = r.allocate_exact_size(vec2(room, 14.0), Sense::hover());
                hud::ladder(r.painter(), bar, (level * 3.0).min(1.0));
                let (at, _) = r.allocate_exact_size(vec2(44.0, 30.0), Sense::hover());
                if let Some(n) = note {
                    let n = corvio_core::practice::coach::note_name(n.round() as i32);
                    let c = Align2::CENTER_CENTER;
                    hud::glow(r.painter(), at.center(), c, &n, 22.0, t.you);
                }
            }
            None => {}
        }
    }

    /// Record from where the song is, or stop.
    pub(super) fn record_here(&mut self) {
        if self.singing.is_some() {
            return self.stop_singing();
        }
        let Some(end) = self.song.as_ref().map(|s| s.duration) else {
            return;
        };
        let pos = self.position_secs();
        if pos < 2.0 || pos > end - 2.0 {
            return self.start_singing(0.0);
        }
        self.sing_on_from(self.lyrics.line_at(pos).unwrap_or(0), pos);
    }

    /// The words, large: the line being sung fills word by word, with what
    /// comes next below it. A click goes there.
    fn karaoke_words(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let t = th();
        let mut own = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        own.set_clip_rect(rect);
        let ui = &mut own;
        if self.lyrics.lines.is_empty() {
            return self.big_words(ui);
        }
        if !self.lyrics.is_synced() {
            return self.words_view(ui, rect, true);
        }
        let pos = self.position_secs();
        let lines = &self.lyrics.lines;
        let now = self.lyrics.line_at(pos);
        let next = lines.iter().position(|l| l.start.is_some_and(|s| s > pos));
        let focus = now.or(next).unwrap_or(0);
        let most = self.set.lyric_size as f32 * 1.9;
        let size = (rect.height() * 0.15).min(rect.width() * 0.065);
        let size = size.min(most).max(20.0);
        let small = size * 0.62;
        let gap = size * 0.42;
        // The lines glide up when the next one begins.
        let id = ui.id().with("glide");
        let at = ui.ctx().animate_value_with_time(id, focus as f32, 0.28);
        let slide = (focus as f32 - at).clamp(-1.0, 1.0) * size * 1.3;
        let mut go = None;

        let a = lines[focus].start.unwrap_or(0.0);
        let b = lines[focus].end.unwrap_or(a);
        let words: Vec<&WordTick> = sing::words_between(self.shown_words(), a, b).collect();
        let top = rect.top() + rect.height() * 0.30 + slide;
        let mut y = top;
        let place = |y: f32| Rect::from_min_max(pos2(rect.left(), y), rect.max);
        if words.is_empty() {
            let c = if now.is_some() { t.song } else { t.text };
            let font = widgets::lyric_font(size);
            let g = ui
                .painter()
                .layout(self.line_text(focus).into(), font, c, rect.width());
            let h = g.size().y;
            let x = rect.center().x - g.size().x * 0.5;
            ui.painter().galley(pos2(x, y), g, c);
            y += h;
        } else {
            let mut c = ui.new_child(egui::UiBuilder::new().max_rect(place(y)));
            if let Some(w) = widgets::sung_line(&mut c, &words, pos, size) {
                go = Some(words[w].start);
            }
            y = c.min_rect().bottom();
        }

        // How long until the next word: a row of lamps that go out.
        let waiting = match now {
            None => next.and_then(|n| lines[n].start),
            Some(_) if pos > b => next.and_then(|n| lines[n].start),
            _ => None,
        };
        if let Some(left) = waiting.map(|s| s - pos).filter(|l| *l < 5.0) {
            let y = if now.is_some() {
                y + gap * 0.55
            } else {
                top - gap
            };
            for k in 0..5 {
                let x = rect.center().x + (k as f32 - 2.0) * size * 0.42;
                let on = left > k as f64;
                let c = if on {
                    t.you
                } else {
                    t.weak.gamma_multiply(0.25)
                };
                ui.painter().circle_filled(pos2(x, y), size * 0.09, c);
            }
        }

        let line = |ui: &mut egui::Ui, i: usize, y: f32, up: bool, dim: f32| {
            let font = widgets::lyric_font(small);
            let c = t.text.gamma_multiply(dim);
            let text = self.line_text(i).to_string();
            let g = ui.painter().layout(text.clone(), font, c, rect.width());
            let h = g.size().y;
            let y = if up { y - h } else { y };
            let at = pos2(rect.center().x - g.size().x * 0.5, y);
            let area = Rect::from_min_size(at, g.size());
            let r = ui.interact(area, ui.id().with(("line", i)), Sense::click());
            let kind = egui::WidgetType::Label;
            r.widget_info(|| egui::WidgetInfo::labeled(kind, true, &text));
            let ink = if r.hovered() { t.lit } else { c };
            ui.painter().galley_with_override_text_color(at, g, ink);
            (h, r.clicked())
        };
        y += gap * 1.1;
        for i in focus + 1..lines.len() {
            if y > rect.bottom() {
                break;
            }
            let far = (i - focus) as f32;
            let (h, hit) = line(ui, i, y, false, (0.75 - 0.12 * far).max(0.25));
            if hit {
                go = lines[i].start;
            }
            y += h + gap * 0.7;
        }
        let mut y = top - gap;
        for i in (0..focus).rev().take(2) {
            if y < rect.top() {
                break;
            }
            let (h, hit) = line(ui, i, y, true, 0.3);
            if hit {
                go = lines[i].start;
            }
            y -= h + gap * 0.7;
        }
        if let Some(t) = go {
            self.jump(t, true);
        }
    }
}
