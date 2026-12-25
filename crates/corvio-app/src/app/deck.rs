//! The Player: a deck with a record to turn by hand, a display, cue points,
//! an equaliser and knobs.

use super::panes::Pane;
use super::*;
use crate::hud::{self, Dial};
use crate::theme::shade;
use crate::widgets::Move;
use egui::{pos2, vec2, Align2, FontId, Rect, Sense, Stroke};

/// "-2", "0", "+1".
pub(super) fn key_text(k: i32) -> String {
    if k > 0 {
        format!("+{k}")
    } else {
        k.to_string()
    }
}

impl App {
    pub(super) fn deck_screen(&mut self, ctx: &egui::Context) {
        let gap = if th().simple { 10.0 } else { 6.0 };
        let frame = egui::Frame::new().fill(th().back()).inner_margin(gap);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            if self.song.is_none() {
                section(
                    ui,
                    "Player",
                    |_| {},
                    |ui| {
                        self.shelf.covers.take_in(ui.ctx());
                        self.wall_view(ui)
                    },
                );
                return;
            }
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            let all = ui.available_rect_before_wrap();
            let wide = all.width() > 1080.0;
            let edge = if th().simple { 52.0 } else { 42.0 };
            let foot = 122.0 + edge;
            let wave = if self.popped(Pane::Song) {
                0.0
            } else {
                52.0 + gap
            };
            let mut top = all;
            top.max.y = all.bottom() - foot - gap - wave;
            // The record, as large as the height allows.
            let side = top.height().min(all.width() * 0.36);
            let plate = top.with_max_x(top.left() + side);
            let mut middle = top.with_min_x(plate.right() + gap);
            let queue = wide && !self.popped(Pane::Queue);
            if queue {
                middle.max.x = top.right() - (all.width() * 0.22).clamp(230.0, 380.0) - gap;
            }
            let place = |ui: &mut egui::Ui, r: Rect, name: &str| {
                let b = egui::UiBuilder::new().max_rect(r).id_salt(name.to_owned());
                ui.new_child(b)
            };
            self.platter(&mut place(ui, plate, "platter"), plate);
            self.display(&mut place(ui, middle, "display"), middle, wide);
            if queue {
                let r = top.with_min_x(middle.right() + gap);
                self.queue_view(&mut place(ui, r, "queue"));
            }
            if wave > 0.0 {
                let r = Rect::from_min_size(
                    pos2(all.left(), top.bottom() + gap),
                    vec2(all.width(), 52.0),
                );
                self.wave_row(&mut place(ui, r, "wave"), 52.0);
            }
            let low = all.with_min_y(all.bottom() - foot);
            let ui = &mut place(ui, low, "low");
            self.controls_row(ui, wide);
        });
    }

    /// The song as a waveform. A click goes there, whatever is going on.
    pub(super) fn wave_row(&mut self, ui: &mut egui::Ui, high: f32) {
        let pos = self.position_secs();
        let lines = self.lyrics.lines.iter();
        let spans: Vec<_> = lines.filter_map(|l| Some((l.start?, l.end?))).collect();
        let song = self.song.as_ref().unwrap();
        let marks = widgets::Marks {
            ab: self.ab,
            pads: &self.pads,
        };
        let line = self.selected.filter(|_| self.tab == Tab::Practice);
        let moved = widgets::waveform(
            ui,
            &song.peaks,
            song.duration,
            &spans,
            line,
            pos,
            high,
            &marks,
        );
        match moved {
            Some(Move::To(t)) => self.jump(t, !ui.input(|i| i.pointer.any_down())),
            Some(Move::Edge(k, t)) if self.singing.is_none() && self.practice.is_none() => {
                // The edges may not pass each other while held.
                let t = match (k, self.ab) {
                    (0, [_, Some(b)]) => t.min(b - 0.2),
                    (1, [Some(a), _]) => t.max(a + 0.2),
                    _ => t,
                };
                self.set_ab(k, Some(t));
            }
            _ => {}
        }
    }

    /// Go to a moment. While recording, what was sung is kept and recording
    /// goes on from there, once the mouse is let go.
    pub(super) fn jump(&mut self, t: f64, let_go: bool) {
        if self.practice.is_some() {
            return;
        }
        if let Some(s) = &self.singing {
            if let_go && s.open_end() {
                self.stop_singing();
                let line = self.lyrics.line_at(t).unwrap_or(0);
                self.sing_on_from(line, t);
            }
            return;
        }
        self.seek_secs(t);
        if let Some(i) = self.lyrics.line_at(t) {
            self.selected = Some(i);
            self.apply_loop();
        }
    }

    /// The record on its plate. Turn it by hand, or move the arm.
    fn platter(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let t = th();
        let p = ui.painter().clone();
        p.rect_filled(rect, t.corner, t.edge);
        let base = rect.shrink(1.0);
        if t.simple {
            p.rect_filled(base, t.corner, t.over(t.panel));
        } else {
            hud::fade(&p, base, shade(t.panel, 0.10), shade(t.panel, -0.15));
        }
        let c = rect.center() + vec2(-rect.width() * 0.04, rect.height() * 0.02);
        let r = rect.width().min(rect.height()) * 0.44;
        let pos = self.position_secs();
        let turned = (pos / 1.8).fract() as f32 * std::f32::consts::TAU;
        p.circle_filled(c + vec2(0.0, 4.0), r + 5.0, t.edge.gamma_multiply(0.7));
        p.circle_filled(c, r + 5.0, shade(t.key, -0.1));
        // The dots on the rim of the plate, by which its speed is judged.
        for k in 0..60 {
            let d = Vec2::angled(turned + k as f32 / 60.0 * std::f32::consts::TAU);
            p.circle_filled(c + d * (r + 1.8), 1.3, t.weak);
        }
        let disc = Rect::from_center_size(c, Vec2::splat(r * 2.0 - 6.0));
        let song = self.song.as_ref().unwrap();
        let (duration, free) = (song.duration, self.practice.is_none());
        let show = crate::visual::Show {
            kind: "Record",
            sound: &song.track.original,
            pos,
            playing: self.is_playing(),
            cover: song.cover.as_ref().map(|c| c.id()),
            free,
        };
        match self.visual.paint(ui, disc, &show) {
            Some(crate::visual::Hand::Next) => self.toggle_play(),
            Some(crate::visual::Hand::Turn(by)) => self.scrub_by(by),
            None => {}
        }

        // The arm: its needle is as far in as the song has come.
        let hinge = c + vec2(r * 1.02, -r * 0.86);
        let long = r * 1.32;
        let (out, inside) = (r * 0.93, r * 0.47);
        let done = (pos / duration.max(0.1)).clamp(0.0, 1.0) as f32;
        let needle = |d: f32| {
            // Where the arm's circle meets the groove, below the hinge.
            let to = c - hinge;
            let gap = to.length();
            let a = (long * long - d * d + gap * gap) / (2.0 * gap);
            let h = (long * long - a * a).max(0.0).sqrt();
            let u = to / gap;
            hinge + u * a + vec2(u.y, -u.x) * h
        };
        let at = needle(out + (inside - out) * done);
        let grip = Rect::from_center_size(at, Vec2::splat(34.0));
        let arm = ui.interact(grip, ui.id().with("arm"), Sense::drag());
        arm.widget_info(|| egui::WidgetInfo::slider(true, done as f64 * 100.0, "Needle"));
        if arm.hovered() || arm.dragged() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
        }
        if let (true, Some(m)) = (arm.dragged() && free, arm.interact_pointer_pos()) {
            let f = ((out - (m - c).length()) / (out - inside)).clamp(0.0, 1.0);
            self.seek_secs(f as f64 * duration);
        }
        let near = arm.hovered() || arm.dragged();
        let metal = shade(t.weak, if near { 0.4 } else { 0.1 });
        let dark = t.edge.gamma_multiply(0.55);
        let along = (at - hinge).normalized();
        let bend = hinge + along * long * 0.80;
        let drop = vec2(3.0, 5.0);
        p.line_segment([hinge + drop, at + drop], Stroke::new(5.0, dark));
        p.circle_filled(hinge + vec2(0.0, 2.0), r * 0.13, t.edge);
        p.circle_filled(hinge, r * 0.125, shade(t.key, 0.05));
        p.circle_filled(hinge, r * 0.075, shade(t.key, 0.25));
        let back = hinge - along * r * 0.17;
        p.line_segment([back, hinge], Stroke::new(r * 0.075, shade(t.key, 0.15)));
        p.line_segment([hinge, bend], Stroke::new(4.0, metal));
        p.line_segment([bend, at], Stroke::new(8.0, shade(metal, -0.35)));
        let tip = if near { t.lit } else { t.song };
        p.circle_filled(at, 3.0, tip);
    }

    /// Lit glass with the song, its time, its sound and its words.
    fn display(&mut self, ui: &mut egui::Ui, rect: Rect, wide: bool) {
        let t = th();
        let p = ui.painter().clone();
        hud::glass(&p, rect);
        let inner = rect.shrink2(vec2(16.0, 14.0));
        let song = self.song.as_ref().unwrap();
        let side = (inner.height() * 0.30).clamp(64.0, 128.0);
        let art = Rect::from_min_size(inner.min, Vec2::splat(side));
        let r = ui.interact(art, ui.id().with("cover"), Sense::hover());
        let lean = hud::lean(ui, r.id, &r);
        match &song.large {
            Some(l) if !t.simple => {
                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                hud::plate(&p, art, lean, Ok((l.id(), whole)));
            }
            l => player::cover(&p, art, l.as_ref(), &song.title),
        }
        let (pos, duration) = (self.position_secs(), song.duration);
        let x = art.right() + 16.0;
        let clock = widgets::fmt_clock(pos);
        let big = if inner.width() > 420.0 { 34.0 } else { 24.0 };
        let right = pos2(inner.right(), inner.top() + big * 0.5);
        let c = hud::glow(&p, right, Align2::RIGHT_CENTER, &clock, big, t.song);
        let end = widgets::fmt_clock(duration);
        let small = FontId::proportional(13.0);
        let under = pos2(inner.right(), c.bottom() + 8.0);
        p.text(under, Align2::RIGHT_CENTER, end, small.clone(), t.weak);
        let room = inner.right() - x - c.width().max(100.0) - 12.0;
        let line = |y: f32, text: &str, size: f32, ink: Color32| {
            let font = FontId::proportional(size);
            let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(room);
            p.galley(pos2(x, inner.top() + y), p.layout_job(job), ink);
        };
        line(0.0, &song.title, 22.0, t.lit);
        line(28.0, &song.artist, 14.0, t.text);
        let album = song.album.clone().unwrap_or_default();
        if side > 84.0 {
            line(47.0, &album, 13.0, t.weak);
        }
        if side > 104.0 {
            line(65.0, &song.format, 12.0, t.weak);
        }

        // Bars or a wave, below the names. The record is beside it already.
        let mut show = Rect::from_min_max(
            pos2(x, inner.top() + side * 0.72),
            pos2(inner.right(), art.bottom()),
        );
        if show.height() > 40.0 {
            show.min.y = show.max.y - 40.0;
        }
        let kind = if self.set.visual == "Wave" {
            "Wave"
        } else {
            "Bars"
        };
        let view = crate::visual::Show {
            kind,
            sound: &song.track.original,
            pos,
            playing: self.is_playing(),
            cover: None,
            free: false,
        };
        let mut own = ui.new_child(egui::UiBuilder::new().max_rect(show).id_salt("show"));
        if let Some(crate::visual::Hand::Next) = self.visual.paint(&mut own, show, &view) {
            self.set.visual = if kind == "Bars" { "Wave" } else { "Bars" }.into();
        }

        let mut words = inner;
        words.min.y = art.bottom() + 14.0;
        p.hline(
            words.x_range(),
            art.bottom() + 7.0,
            Stroke::new(1.0, t.weak.gamma_multiply(0.35)),
        );
        // Without room for the queue at the side it shares this place.
        let id = ui.id().with("queue here");
        let mut queue = ui.data(|d| d.get_temp(id)).unwrap_or(false);
        let mut keys = words;
        keys.max.y = keys.min.y + 26.0;
        let lyrics_out = self.popped(Pane::Lyrics);
        let (mut out, mut big) = (None, false);
        let mut k = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(keys)
                .layout(egui::Layout::right_to_left(Align::Center)),
        );
        k.spacing_mut().item_spacing.x = 4.0;
        if !queue && !lyrics_out {
            Self::pop_key(&mut k, &mut out, Pane::Lyrics);
            big = k.key("Full screen").clicked();
        }
        if !wide {
            k.pick(&mut queue, true, "Queue");
            k.pick(&mut queue, false, "Lyrics");
            ui.data_mut(|d| d.insert_temp(id, queue));
        }
        words.min.y = keys.bottom() + 4.0;
        if queue && !wide {
            let mut own = ui.new_child(egui::UiBuilder::new().max_rect(words));
            self.queue_list(&mut own);
        } else if !lyrics_out {
            if self.lyrics.lines.is_empty() {
                let c = words.center();
                p.text(c, Align2::CENTER_CENTER, "No lyrics", small, t.weak);
            } else {
                self.words_view(ui, words, false);
            }
        }
        if big {
            self.show_big(true);
        }
        if let Some(o) = out {
            self.pop_out(o);
        }
    }

    /// Buttons, cue points, equaliser, knobs, and the way to Learn.
    fn controls_row(&mut self, ui: &mut egui::Ui, wide: bool) {
        let gap = ui.spacing().item_spacing.x;
        let margin = if th().simple { 28.0 } else { 14.0 };
        let (last, knobs) = (136.0, 3.0 * 68.0 + 8.0 + margin);
        let rest = ui.available_width() - last - knobs - 2.0 * gap;
        let eq_out = self.popped(Pane::Eq);
        let both = wide && !eq_out;
        let deck = if both { 372.0 + margin } else { rest };
        let area = ui.available_rect_before_wrap();
        let high = area.height();
        let mut x = area.left();
        let mut block = |ui: &mut egui::Ui, w: f32, body: &mut dyn FnMut(&mut egui::Ui)| {
            let r = Rect::from_min_size(pos2(x, area.top()), vec2(w, high));
            x += w + gap;
            let b = egui::UiBuilder::new().max_rect(r).id_salt(x as i32);
            body(&mut ui.new_child(b));
        };
        if both || !self.eq_open || eq_out {
            block(ui, deck, &mut |ui| self.cue_block(ui, !wide && !eq_out));
        }
        if both || self.eq_open && !eq_out {
            let w = if both { rest - deck - gap } else { rest };
            block(ui, w, &mut |ui| self.eq_block(ui, !wide));
        }
        block(ui, knobs, &mut |ui| self.sound_block(ui));
        block(ui, last, &mut |ui| {
            let top = vec2(last, high - gap - 62.0);
            let (r, _) = ui.allocate_exact_size(top, Sense::hover());
            self.levels(ui, r);
            let k = Key::new("Learn").fill(shell::learn_colour()).text(21.0);
            if ui.add(k.min_size(vec2(last, 62.0))).clicked() {
                self.go_way(Way::Learn);
            }
        });
    }

    /// How loud the left and the right side are at this moment.
    fn levels(&mut self, ui: &mut egui::Ui, rect: Rect) {
        let t = th();
        let p = ui.painter();
        hud::glass(p, rect);
        let song = self.song.as_ref().unwrap();
        let sound = &song.track.original;
        let from = (self.position_secs() * sound.sample_rate as f64) as isize;
        let inner = rect.shrink2(vec2(14.0, 14.0));
        let tall = ((inner.height() - 24.0) * 0.5).clamp(8.0, 18.0);
        for (k, name) in ["L", "R"].into_iter().enumerate() {
            let side = k.min(sound.num_channels() - 1);
            let level = if self.is_playing() {
                let all = (0..512).map(|i| sound.get(side, from + i * 3).powi(2));
                // From -36 dB to 0, as the ear judges loudness.
                let db = 10.0 * (all.sum::<f32>() / 512.0 * 2.0).max(1e-6).log10();
                (db / 36.0 + 1.0).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let y = inner.center().y + (k as f32 - 0.5) * (tall + 14.0);
            let font = FontId::proportional(11.0);
            let at = pos2(inner.left(), y);
            p.text(at, Align2::LEFT_CENTER, name, font, t.weak);
            let bar = Rect::from_center_size(inner.center(), vec2(inner.width(), tall));
            let bar = bar.with_min_x(inner.left() + 14.0);
            hud::ladder(p, bar.translate(vec2(0.0, y - inner.center().y)), level);
        }
    }

    fn cue_block(&mut self, ui: &mut egui::Ui, swap: bool) {
        let mut out = None;
        let mut eq = false;
        section(
            ui,
            "Deck",
            |ui| {
                Self::pop_key(ui, &mut out, Pane::Song);
                if swap {
                    eq = ui.key("Equaliser").clicked();
                }
            },
            |ui| {
                ui.set_height(122.0);
                ui.spacing_mut().item_spacing = vec2(4.0, 5.0);
                ui.horizontal(|ui| {
                    self.play_keys(ui, vec2(46.0, 44.0), 76.0);
                    ui.add_space(6.0);
                    self.order_keys(ui, vec2(40.0, 44.0));
                });
                ui.add_space(4.0);
                self.cues(ui);
            },
        );
        if eq {
            self.eq_open = true;
        }
        if let Some(p) = out {
            self.pop_out(p);
        }
    }

    /// Eight cue points and the loop, in two rows.
    pub(super) fn cues(&mut self, ui: &mut egui::Ui) {
        let own = if ui.available_width() > 420.0 {
            84.0
        } else {
            68.0
        };
        let w = (ui.available_width() - 5.0 * 4.0 - 10.0 - 2.0 * own) * 0.25;
        let size = vec2(w.min(84.0), 29.0);
        ui.spacing_mut().button_padding.x = 2.0;
        for row in 0..2 {
            ui.horizontal(|ui| {
                for i in row * 4..row * 4 + 4 {
                    let (name, tip) = match self.pads[i] {
                        Some(t) => (widgets::fmt_time(t), "Go there. Right-click to clear"),
                        None => (format!("Cue {}", i + 1), "Click to keep this moment"),
                    };
                    let mut k = Key::new(name).text(12.5).min_size(size);
                    if self.pads[i].is_some() {
                        k = k.fill(th().song);
                    }
                    let r = ui.add(k).on_hover_text(tip);
                    if r.clicked() {
                        self.press_pad(i);
                    }
                    if r.secondary_clicked() {
                        self.set_pad(i, None);
                    }
                }
                ui.add_space(6.0);
                let loops: &[usize] = if row == 0 { &[0, 1] } else { &[2, 3] };
                for &k in loops {
                    let (name, on, tip) = [
                        ("Loop in", self.ab[0].is_some(), "The loop begins here"),
                        ("Loop out", self.ab[1].is_some(), "The loop ends here"),
                        ("Loop line", self.loop_line, "Repeat the line being sung"),
                        ("No loop", false, "Play on"),
                    ][k];
                    let any = self.loop_line || self.ab != [None, None];
                    let key = Key::new(name).on(on).text(12.0).min_size(vec2(own, 29.0));
                    if !ui
                        .add_enabled(k < 3 || any, key)
                        .on_hover_text(tip)
                        .clicked()
                    {
                        continue;
                    }
                    match k {
                        0 | 1 => {
                            let now = self.position_secs();
                            self.set_ab(k, Some(now));
                        }
                        2 => {
                            self.loop_line ^= true;
                            self.selected = self.lyrics.line_at(self.position_secs());
                            self.apply_loop();
                        }
                        _ => {
                            self.loop_line = false;
                            self.ab = [None; 2];
                            self.apply_loop();
                        }
                    }
                }
            });
        }
    }

    fn eq_block(&mut self, ui: &mut egui::Ui, swap: bool) {
        let mut out = None;
        let mut back = false;
        section(
            ui,
            "Equaliser",
            |ui| {
                Self::pop_key(ui, &mut out, Pane::Eq);
                if swap {
                    back = ui.key("Deck").clicked();
                }
            },
            |ui| self.eq_body(ui, 122.0),
        );
        if back {
            self.eq_open = false;
        }
        if let Some(p) = out {
            self.pop_out(p);
        }
    }

    pub(super) fn singer_tip(&self) -> &'static str {
        if self.song.as_ref().is_some_and(|s| s.centre > 0.9) {
            "Turning the singer off also removes some instruments in this song"
        } else {
            "Turning the singer off leaves a faint echo"
        }
    }

    pub(super) fn sound_block(&mut self, ui: &mut egui::Ui) {
        let quiet_ok = self.song.as_ref().is_some_and(|s| s.karaoke_ok);
        let tip = self.singer_tip();
        let mut singer = self.vocal == VocalMode::Original;
        let fits = self.key_for_voice().filter(|b| *b != self.pitch);
        let mut fit = false;
        section(
            ui,
            "Sound",
            |ui| {
                ui.add_enabled_ui(quiet_ok, |ui| {
                    ui.switch(&mut singer, "Singer")
                        .on_hover_text(tip)
                        .on_disabled_hover_text("Mono recording: the singer can't be separated")
                });
                if let Some(best) = fits {
                    let k = ui.key(format!("Fits {}", key_text(best)));
                    fit = k.on_hover_text("The key that suits your range").clicked();
                }
            },
            |ui| {
                ui.set_height(122.0);
                ui.add_space(8.0);
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.horizontal(|ui| self.sound_knobs(ui, 68.0));
            },
        );
        if fit {
            self.change_key(fits.unwrap());
        }
        self.set_singer(singer);
    }

    pub(super) fn set_singer(&mut self, on: bool) {
        let to = if on {
            VocalMode::Original
        } else {
            VocalMode::Karaoke
        };
        if self.vocal != to {
            self.vocal = to;
            self.send(Command::SetVocal(to));
        }
    }

    /// Speed, key and volume.
    pub(super) fn sound_knobs(&mut self, ui: &mut egui::Ui, size: f32) {
        let locked = self.singing.is_some() || self.practice.is_some() || self.hearing_take;
        ui.add_enabled_ui(!locked, |ui| {
            let mut v = self.speed * 100.0;
            let shown = format!("{v:.0}%");
            let d = Dial {
                name: "Speed",
                shown: &shown,
                range: (50.0, 125.0),
                from: 100.0,
                step: 5.0,
                home: 100.0,
            };
            if hud::knob(ui, &mut v, &d, size).changed() {
                self.change_speed(v / 100.0);
            }
            let mut k = self.pitch as f64;
            let shown = key_text(self.pitch);
            let d = Dial {
                name: "Key",
                shown: &shown,
                range: (-6.0, 6.0),
                from: 0.0,
                step: 1.0,
                home: 0.0,
            };
            if hud::knob(ui, &mut k, &d, size).changed() {
                self.change_key(k.round() as i32);
            }
        });
        self.volume_knob(ui, size);
    }

    pub(super) fn volume_knob(&mut self, ui: &mut egui::Ui, size: f32) {
        let mut v = self.set.volume * 100.0;
        let shown = format!("{v:.0}%");
        let d = Dial {
            name: "Volume",
            shown: &shown,
            range: (0.0, 150.0),
            from: 0.0,
            step: 5.0,
            home: 100.0,
        };
        if hud::knob(ui, &mut v, &d, size).changed() {
            self.set.volume = v / 100.0;
            self.send(Command::SetVolume(self.set.volume as f32));
        }
    }
}
