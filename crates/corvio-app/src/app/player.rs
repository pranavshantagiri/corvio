//! The Player: cover, song, lyrics, queue and equaliser.

use super::panes::Pane;
use super::*;
use corvio_core::dsp::eq;

/// The cover, or the song's first letter on a plain square.
pub(super) fn cover(
    p: &egui::Painter,
    at: egui::Rect,
    art: Option<&egui::TextureHandle>,
    title: &str,
) {
    let t = th();
    if !t.simple {
        p.rect_filled(at.expand(1.0), 0.0, t.edge);
    }
    let round = if t.simple { t.corner } else { 0 };
    if let Some(c) = art {
        let uv = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        let shape = egui::epaint::RectShape::filled(at, round, Color32::WHITE);
        p.add(shape.with_texture(c.id(), uv));
        return;
    }
    p.rect_filled(at, round, theme::shade(t.key, -0.2));
    let first = title.chars().next().unwrap_or(' ').to_uppercase();
    p.text(
        at.center(),
        egui::Align2::CENTER_CENTER,
        first.to_string(),
        egui::FontId::proportional(at.height() * 0.5),
        t.weak,
    );
}

/// A cover with a name and a smaller line below, to click.
pub(super) fn tile(
    ui: &mut egui::Ui,
    art: Option<&egui::TextureHandle>,
    name: &str,
    sub: &str,
    side: f32,
) -> egui::Response {
    let t = th();
    let size = Vec2::new(side, side + 42.0);
    let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
    let kind = egui::WidgetType::Button;
    r.widget_info(|| egui::WidgetInfo::labeled(kind, true, name));
    let at = egui::Rect::from_min_size(rect.min, Vec2::splat(side));
    cover(ui.painter(), at, art, name);
    if r.hovered() || r.has_focus() {
        let line = egui::Stroke::new(2.0, t.song);
        let round = if t.simple { t.corner } else { 0 };
        let inside = egui::StrokeKind::Inside;
        ui.painter().rect_stroke(at, round, line, inside);
    }
    let p = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    let body = egui::TextStyle::Body.resolve(ui.style());
    let small = egui::TextStyle::Small.resolve(ui.style());
    for (y, text, font, color) in [(4.0, name, body, t.text), (22.0, sub, small, t.weak)] {
        let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, color);
        job.wrap = egui::text::TextWrapping::truncate_at_width(side);
        let g = p.layout_job(job);
        p.galley(at.left_bottom() + Vec2::new(0.0, y), g, color);
    }
    r
}

const CURVES: [(&str, [f32; 10]); 4] = [
    ("Flat", [0.0; 10]),
    ("Bass", [5.0, 5.0, 4.0, 2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0]),
    (
        "Voice",
        [-4.0, -3.0, -1.0, 0.0, 1.0, 3.0, 4.0, 2.0, 0.0, -1.0],
    ),
    ("Treble", [0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 4.0, 5.0, 5.0]),
];

impl App {
    /// One row to play the song from, on screens that have no player.
    pub(super) fn strip(&mut self, ctx: &egui::Context) {
        let t = th();
        let busy = self.practice.is_some() || self.singing.is_some();
        egui::TopBottomPanel::bottom("strip")
            .frame(egui::Frame::new().fill(t.over(t.case)).inner_margin(6))
            .show_separator_line(false)
            .show(ctx, |ui| {
                ui.add_enabled_ui(!busy, |ui| ui.horizontal(|ui| self.strip_row(ui)));
            });
    }

    fn strip_row(&mut self, ui: &mut egui::Ui) {
        const HIGH: f32 = 32.0;
        ui.set_height(HIGH);
        let side = Vec2::new(36.0, HIGH);
        self.play_keys(ui, side, 48.0);
        let pos = self.position_secs();
        let song = self.song.as_ref().unwrap();
        let duration = song.duration;
        let (rect, r) = ui.allocate_exact_size(Vec2::new(190.0, HIGH), egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Show song"));
        let p = ui.painter().with_clip_rect(rect);
        for (y, text, size, color) in [
            (1.0, &song.title, 14.0, th().text),
            (18.0, &song.artist, 12.0, th().weak),
        ] {
            let font = egui::FontId::proportional(size);
            let mut job = egui::text::LayoutJob::simple_singleline(text.clone(), font, color);
            job.wrap = egui::text::TextWrapping::truncate_at_width(178.0);
            p.galley(rect.min + Vec2::new(8.0, y), p.layout_job(job), color);
        }
        let marks = widgets::Marks {
            ab: self.ab,
            pads: &self.pads,
        };
        let mut middle = ui.available_rect_before_wrap();
        middle.max.x = (middle.right() - 210.0).max(middle.left() + 40.0);
        middle.max.y = middle.top() + HIGH;
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(middle));
        let moved = widgets::waveform(
            &mut child,
            &song.peaks,
            duration,
            &[],
            None,
            pos,
            HIGH,
            &marks,
        );
        if let Some(widgets::Move::To(t)) = moved {
            self.seek_secs(t);
        }
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.spacing_mut().slider_width = 80.0;
            let v = egui::Slider::new(&mut self.set.volume, 0.0..=1.5).show_value(false);
            if ui.add(v).on_hover_text("Volume").changed() {
                self.send(Command::SetVolume(self.set.volume as f32));
            }
            let at = format!("{} / {}", fmt_time(pos), fmt_time(duration));
            ui.label(RichText::new(at).weak());
        });
        if r.clicked() {
            self.go_to(Tab::Player);
        }
    }

    /// Previous, play and next.
    fn play_keys(&mut self, ui: &mut egui::Ui, side: Vec2, wide: f32) {
        let back = Key::icon(Icon::Back, "Previous song").min_size(side);
        if ui.add(back).clicked() {
            self.playing.press(Press::Previous);
        }
        let play = if self.is_playing() {
            Key::icon(Icon::Pause, "Pause")
        } else {
            Key::icon(Icon::Play, "Play")
        };
        let play = play.fill(th().song).min_size(Vec2::new(wide, side.y));
        if ui.add(play).clicked() {
            self.toggle_play();
        }
        let next = Key::icon(Icon::Next, "Next song").min_size(side);
        if ui.add(next).clicked() {
            self.playing.press(Press::Next);
        }
    }

    pub(super) fn player_screen(&mut self, ctx: &egui::Context) {
        let gap = if th().simple { 14 } else { 6 };
        let frame = egui::Frame::new().fill(th().back()).inner_margin(gap);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            if self.song.is_none() {
                section(
                    ui,
                    "Player",
                    |_| {},
                    |ui| {
                        ui.horizontal(|ui| {
                            if ui.key("Open file").clicked() {
                                self.open_song_dialog();
                            }
                            if ui.key("Library").clicked() {
                                self.go_to(Tab::Library);
                            }
                            if self.playing.opening() {
                                ui.spinner();
                            }
                        });
                    },
                );
                return;
            }
            let gap = gap as f32;
            ui.spacing_mut().item_spacing = Vec2::splat(gap);
            let all = ui.available_rect_before_wrap();
            // The title bars and margins of these panels, and what is in them.
            let edge = if th().simple { 52.0 } else { 42.0 };
            let eq = self.eq_open && !self.popped(Pane::Eq);
            let mut foot = if eq { 136.0 + edge + gap } else { 0.0 };
            if !self.popped(Pane::Song) {
                foot += 86.0 + edge + gap;
            }
            let (mut top, mut low) = (all, all);
            top.max.y = all.bottom() - foot;
            low.min.y = top.max.y + gap;
            // The queue is as wide as it needs, the rest is for the words.
            let mut left = top;
            left.max.x = top.left() + (top.width() * 0.62).max(top.width() - 460.0);
            if self.popped(Pane::Queue) {
                left = top;
            }
            let mut right = top;
            right.min.x = left.right() + gap;

            let place =
                |ui: &mut egui::Ui, r: egui::Rect| ui.new_child(egui::UiBuilder::new().max_rect(r));
            self.now_view(&mut place(ui, left));
            if !self.popped(Pane::Queue) {
                self.queue_view(&mut place(ui, right));
            }
            let ui = &mut place(ui, low);
            if eq {
                self.eq_view(ui);
            }
            if !self.popped(Pane::Song) {
                self.transport_view(ui);
            }
        });
    }

    /// Cover, names and lyrics.
    fn now_view(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_height();
        let (mut out, mut big, lyrics_out) = (None, false, self.popped(Pane::Lyrics));
        section(
            ui,
            "Playing",
            |ui| {
                if !lyrics_out {
                    Self::pop_key(ui, &mut out, Pane::Lyrics);
                }
                big = ui.key("Full screen").clicked();
            },
            |ui| {
                let room = egui::vec2(
                    ui.available_width(),
                    full - if th().simple { 52.0 } else { 42.0 },
                );
                let (rect, _) = ui.allocate_exact_size(room, egui::Sense::hover());
                let song = self.song.as_ref().unwrap();
                let side = (rect.width() * 0.44).min(rect.height() - 74.0).max(80.0);
                let art = egui::Rect::from_min_size(
                    rect.min + Vec2::splat(1.0),
                    Vec2::splat(side.min(rect.width() - 2.0)),
                );
                cover(ui.painter(), art, song.large.as_ref(), &song.title);
                let mut names = rect;
                names.min.y = art.bottom() + 8.0;
                names.max.x = art.right();
                let mut n = ui.new_child(egui::UiBuilder::new().max_rect(names));
                n.spacing_mut().item_spacing.y = 2.0;
                let mut line = |text: RichText| {
                    n.add(egui::Label::new(text).truncate().selectable(false));
                };
                line(RichText::new(&song.title).size(20.0));
                let mut by = song.artist.clone();
                if let Some(a) = song.album.as_ref().filter(|a| !a.is_empty()) {
                    by += &format!("   {a}");
                }
                line(RichText::new(by));
                line(RichText::new(&song.format).small().weak());
                let mut words = rect;
                words.min.x = art.right() + 20.0;
                if !lyrics_out {
                    self.words_view(ui, words, false);
                }
            },
        );
        if big {
            self.show_big(true);
        }
        if let Some(p) = out {
            self.pop_out(p);
        }
    }

    pub(super) fn show_big(&mut self, on: bool) {
        self.big_lyrics = on;
        let full = egui::ViewportCommand::Fullscreen(on);
        self.ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, full);
    }

    /// The whole screen for the lyrics. The mouse brings up the buttons.
    pub(super) fn big_screen(&mut self, ctx: &egui::Context) {
        let t = th();
        let frame = egui::Frame::new().fill(t.panel);
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let rect = ui.max_rect();
            let song = self.song.as_ref().unwrap();
            if let (Some(back), true) = (&song.backdrop, self.set.backdrop) {
                let (w, h) = (rect.width(), rect.height());
                let part = Vec2::new(w, h) / w.max(h) * 0.5;
                let middle = egui::pos2(0.5, 0.5);
                let uv = egui::Rect::from_min_max(middle - part, middle + part);
                ui.painter().image(back.id(), rect, uv, Color32::WHITE);
                let dark = t.panel.gamma_multiply(self.set.backdrop_dark as f32);
                ui.painter().rect_filled(rect, 0.0, dark);
            }
            let side = rect.width() * 0.1;
            let words = rect.shrink2(Vec2::new(side, 24.0));
            if self.lyrics.lines.is_empty() {
                let at = rect.center();
                let line = |up: f32, text: &str, size: f32, color| {
                    let font = widgets::lyric_font(size);
                    let align = egui::Align2::CENTER_CENTER;
                    ui.painter()
                        .text(at + Vec2::new(0.0, up), align, text, font, color);
                };
                line(-24.0, &song.title, 48.0, t.text);
                line(28.0, &song.artist, 26.0, t.weak);
            } else {
                self.words_view(ui, words, true);
            }

            let still = ui.input(|i| i.pointer.time_since_last_movement());
            let pointed = ui.input(|i| i.pointer.hover_pos()).is_some();
            if !pointed || still > 2.5 && !ui.input(|i| i.pointer.any_down()) {
                if pointed {
                    ctx.set_cursor_icon(egui::CursorIcon::None);
                }
                return;
            }
            let mut bar = rect;
            bar.min.y = rect.bottom() - 108.0;
            ui.painter().rect_filled(bar, 0.0, t.panel);
            let inside = bar.shrink2(Vec2::new(16.0, 10.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inside));
            self.transport_body(&mut ui, true);
        });
        if ctx.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.show_big(false);
        }
        let fps = if self.is_playing() { 15.0 } else { 4.0 };
        ctx.request_repaint_after(Duration::from_secs_f64(1.0 / self.set.fps.min(fps)));
    }

    /// The lyrics, with the line being sung in the middle. Click one to go
    /// there.
    pub(super) fn words_view(&mut self, ui: &mut egui::Ui, rect: egui::Rect, big: bool) {
        let t = th();
        let pos = self.position_secs();
        let now = self.lyrics.line_at(pos);
        let synced = self.lyrics.lines.iter().any(|l| l.start.is_some());
        let size = if big {
            (rect.height() * 0.07).clamp(24.0, 96.0)
        } else {
            (self.set.lyric_size as f32 * 0.85)
                .min(rect.width() * 0.075)
                .clamp(15.0, 44.0)
        };
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let mut go = None;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false; 2]);
        if synced {
            area = area.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        }
        let across = if big { Align::Center } else { Align::Min };
        let down = egui::Layout::top_down(across);
        area.show(&mut child, |ui| {
            ui.with_layout(down, |ui| {
                ui.spacing_mut().item_spacing.y = size * 0.45;
                // Room for the first and last line to reach the middle.
                let half = if synced { rect.height() * 0.42 } else { 0.0 };
                ui.add_space(half);
                // The line each place that shows lyrics was last moved to.
                let place = ui.id().with(("listed", big, rect.height() as i32));
                let listed = ui.data(|d| d.get_temp::<Option<usize>>(place)).flatten();
                if now.is_none() {
                    ui.data_mut(|d| d.insert_temp(place, now));
                }
                for (i, l) in self.lyrics.lines.iter().enumerate() {
                    let on = now == Some(i);
                    let color = match (synced, on) {
                        (true, true) => t.song,
                        (true, false) => t.weak,
                        _ => t.text,
                    };
                    let text = RichText::new(&l.text)
                        .font(widgets::lyric_font(size))
                        .color(color);
                    let label = egui::Label::new(text).selectable(false);
                    let r = ui.add(label.sense(egui::Sense::click()));
                    if on && listed != now {
                        ui.data_mut(|d| d.insert_temp(place, now));
                        r.scroll_to_me(Some(Align::Center));
                    }
                    if r.clicked() {
                        go = l.start;
                    }
                }
                ui.add_space(half);
            })
        });
        if let Some(at) = go {
            self.seek_secs(at);
        }
    }

    /// Title and "artist, time" of a file.
    pub(super) fn name_of(&self, path: &Path) -> (String, String) {
        match self.by_path.get(path).map(|i| &self.index.tracks[*i]) {
            Some(t) => (
                t.title.clone(),
                format!("{}   {}", t.artist, fmt_time(t.duration)),
            ),
            None => {
                let (artist, title) = guess_from_filename(path);
                (title, artist)
            }
        }
    }

    fn queue_view(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_height();
        let len = self.playing.state().queue.list().len();
        let (mut save, mut out) = (false, None);
        section(
            ui,
            &format!("Queue   {len}"),
            |ui| {
                Self::pop_key(ui, &mut out, Pane::Queue);
                save = ui.key("Save as playlist").clicked();
            },
            |ui| {
                ui.set_height(full - if th().simple { 52.0 } else { 42.0 });
                self.queue_list(ui);
            },
        );
        if save {
            let s = self.playing.state();
            let list = s.queue.list().iter();
            let paths: Vec<String> = list.map(|p| p.to_string_lossy().into_owned()).collect();
            drop(s);
            self.new_playlist(&paths);
        }
        if let Some(p) = out {
            self.pop_out(p);
        }
    }

    pub(super) fn queue_list(&mut self, ui: &mut egui::Ui) {
        let (len, now) = {
            let s = self.playing.state();
            (s.queue.list().len(), s.queue.now())
        };
        let wish = self.path_list(ui, len, now, |rows| {
            let s = self.playing.state();
            let list = s.queue.list();
            list.get(rows).map(<[_]>::to_vec).unwrap_or_default()
        });
        if let Some((a, b)) = wish.shift {
            self.playing.state().queue.shift(a, b);
        }
        if let Some(i) = wish.remove {
            self.playing.state().queue.remove(i);
        }
        if let Some(i) = wish.play {
            let path = self.playing.state().queue.jump(i).map(Path::to_path_buf);
            if let Some(p) = path {
                self.playing.open(p, true);
            }
        }
    }

    fn transport_view(&mut self, ui: &mut egui::Ui) {
        let mut out = None;
        section(
            ui,
            "Song",
            |ui| Self::pop_key(ui, &mut out, Pane::Song),
            |ui| self.transport_body(ui, false),
        );
        if let Some(p) = out {
            self.pop_out(p);
        }
    }

    /// The waveform and the buttons.
    pub(super) fn transport_body(&mut self, ui: &mut egui::Ui, small: bool) {
        let high = if small { 34.0 } else { 44.0 };
        ui.spacing_mut().item_spacing.y = if small { 6.0 } else { 8.0 };
        let pos = self.position_secs();
        let song = self.song.as_ref().unwrap();
        let duration = song.duration;
        let marks = widgets::Marks {
            ab: self.ab,
            pads: &self.pads,
        };
        let moved = widgets::waveform(ui, &song.peaks, duration, &[], None, pos, high, &marks);
        if let Some(widgets::Move::To(t)) = moved {
            self.seek_secs(t);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 3.0;
            let tall = if small { 28.0 } else { 34.0 };
            let side = Vec2::new(if small { 32.0 } else { 40.0 }, tall);
            self.play_keys(ui, side, 56.0);
            ui.add_space(4.0);
            let shuffle = Key::icon(Icon::Shuffle, "Shuffle").on(self.set.shuffle);
            if ui.add(shuffle.min_size(side)).clicked() {
                self.set.shuffle ^= true;
                let on = self.set.shuffle;
                self.playing.state().queue.shuffle(on, seed());
            }
            let (icon, name) = match self.set.repeat.as_str() {
                "One" => (Icon::RepeatOne, "Repeat song"),
                "All" => (Icon::Repeat, "Repeat all"),
                _ => (Icon::Repeat, "Repeat off"),
            };
            let repeat = Key::icon(icon, name).on(self.set.repeat != "Off");
            if ui.add(repeat.min_size(side)).clicked() {
                let (to, name) = match self.set.repeat.as_str() {
                    "Off" => (Repeat::All, "All"),
                    "All" => (Repeat::One, "One"),
                    _ => (Repeat::Off, "Off"),
                };
                self.set.repeat = name.into();
                self.playing.state().queue.repeat = to;
            }
            ui.add_space(8.0);
            well(ui, |ui| {
                ui.set_height(if small { 20.0 } else { 26.0 });
                widgets::clock(ui, pos, duration, if small { 15.0 } else { 20.0 });
                ui.label(RichText::new(widgets::fmt_clock(duration)).weak());
            });
            if !small {
                ui.add_space(8.0);
                let tall = Vec2::new(0.0, tall);
                let eq = Key::new("Equaliser").on(self.eq_open).min_size(tall);
                if ui.add(eq).clicked() {
                    self.eq_open ^= true;
                }
                if ui.add(Key::new("Sing").min_size(tall)).clicked() {
                    self.go_to(Tab::Practice);
                }
                let room = ui.available_width() - 210.0;
                if room > 120.0 && self.set.visual != "Off" {
                    ui.add_space(8.0);
                    let size = Vec2::new(room.min(420.0), tall.y);
                    let (area, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    self.show_visual(ui, area);
                }
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().slider_width = if small { 70.0 } else { 110.0 };
                let v = egui::Slider::new(&mut self.set.volume, 0.0..=1.5);
                if ui.add(v.show_value(false)).changed() {
                    self.send(Command::SetVolume(self.set.volume as f32));
                }
                if !small {
                    ui.label(RichText::new("Volume").weak());
                }
            });
        });
    }

    fn eq_view(&mut self, ui: &mut egui::Ui) {
        let mut out = None;
        section(
            ui,
            "Equaliser",
            |ui| Self::pop_key(ui, &mut out, Pane::Eq),
            |ui| self.eq_body(ui),
        );
        if let Some(p) = out {
            self.pop_out(p);
        }
    }

    pub(super) fn eq_body(&mut self, ui: &mut egui::Ui) {
        let mut db = self.set.eq();
        let (before, was_on) = (db, self.set.eq_on);
        ui.scope(|ui| {
            ui.set_height(136.0);
            ui.horizontal_top(|ui| {
                ui.vertical(|ui| {
                    ui.set_width(70.0);
                    ui.spacing_mut().item_spacing.y = 6.0;
                    let name = if self.set.eq_on { "On" } else { "Off" };
                    ui.switch(&mut self.set.eq_on, name);
                    ui.menu_button("Curves", |ui| {
                        for (name, curve) in CURVES {
                            if ui.button(name).clicked() {
                                db = curve;
                                ui.close_menu();
                            }
                        }
                    });
                });
                if !self.set.eq_on {
                    ui.set_opacity(0.45);
                }
                ui.add_space(26.0);
                let wide = (ui.available_width() - 8.0) / 10.0;
                ui.spacing_mut().item_spacing.x = 0.0;
                // Lines at the ends and the middle of the sliders.
                let all = ui.available_rect_before_wrap();
                let small = egui::FontId::proportional(11.0);
                for (part, name) in [(0.0, "+12"), (0.5, "0"), (1.0, "-12")] {
                    let y = all.top() + 26.0 + part * 76.0;
                    let line = egui::Stroke::new(1.0, th().weak.gamma_multiply(0.25));
                    ui.painter().hline(all.x_range(), y, line);
                    let at = egui::pos2(all.left() - 4.0, y);
                    let right = egui::Align2::RIGHT_CENTER;
                    ui.painter().text(at, right, name, small.clone(), th().weak);
                }
                for (hz, v) in eq::BANDS.into_iter().zip(&mut db) {
                    let size = Vec2::new(wide, 134.0);
                    let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                    ui.spacing_mut().slider_width = 92.0;
                    let r = -eq::MOST_DB..=eq::MOST_DB;
                    let s = egui::Slider::new(v, r).vertical().show_value(false);
                    let thick = ui.spacing().interact_size.y;
                    let at = egui::Rect::from_center_size(
                        rect.center_top() + Vec2::new(0.0, 64.0),
                        Vec2::new(thick, 92.0),
                    );
                    // `put` would move the next band to this slider's edge.
                    let mut own = ui.new_child(egui::UiBuilder::new().max_rect(at));
                    let r = own.add(s.step_by(0.5));
                    if r.double_clicked() {
                        *v = 0.0;
                    }
                    if *v != 0.0 {
                        let at = rect.center_top() + Vec2::new(0.0, 7.0);
                        let middle = egui::Align2::CENTER_CENTER;
                        let font = egui::FontId::proportional(11.0);
                        ui.painter()
                            .text(at, middle, format!("{v:+.1}"), font, th().text);
                    }
                    let name = if hz < 1000.0 {
                        format!("{hz}")
                    } else {
                        format!("{}k", hz / 1000.0)
                    };
                    ui.painter().text(
                        rect.center_bottom() - Vec2::new(0.0, 6.0),
                        egui::Align2::CENTER_CENTER,
                        name,
                        egui::TextStyle::Small.resolve(ui.style()),
                        th().weak,
                    );
                }
            });
        });
        if db != before {
            // Moving a slider means wanting to hear it.
            self.set.eq_on = db != [0.0; 10] || self.set.eq_on;
            self.set.eq = db.map(|v| v.to_string()).join(",");
        }
        if db != before || self.set.eq_on != was_on {
            self.send_sound();
        }
    }
}
