//! The Player: cover, song, lyrics, queue and equaliser.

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

impl App {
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
            let foot = 86.0
                + edge
                + if self.eq_open {
                    118.0 + edge + gap
                } else {
                    0.0
                };
            let (mut top, mut low) = (all, all);
            top.max.y = all.bottom() - foot - gap;
            low.min.y = top.max.y + gap;
            // The queue is as wide as it needs, the rest is for the words.
            let mut left = top;
            left.max.x = top.left() + (top.width() * 0.62).max(top.width() - 460.0);
            let mut right = top;
            right.min.x = left.right() + gap;

            let place =
                |ui: &mut egui::Ui, r: egui::Rect| ui.new_child(egui::UiBuilder::new().max_rect(r));
            self.now_view(&mut place(ui, left));
            self.queue_view(&mut place(ui, right));
            let ui = &mut place(ui, low);
            if self.eq_open {
                self.eq_view(ui);
            }
            self.transport_view(ui);
        });
    }

    /// Cover, names and lyrics.
    fn now_view(&mut self, ui: &mut egui::Ui) {
        let full = ui.available_height();
        section(
            ui,
            "Playing",
            |_| {},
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
                self.words_view(ui, words);
            },
        );
    }

    /// The lyrics, with the line being sung in the middle. Click one to go
    /// there.
    fn words_view(&mut self, ui: &mut egui::Ui, rect: egui::Rect) {
        let t = th();
        let pos = self.position_secs();
        let now = self.lyrics.line_at(pos);
        let synced = self.lyrics.lines.iter().any(|l| l.start.is_some());
        let size = (self.set.lyric_size as f32 * 0.62).clamp(15.0, 40.0);
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(rect));
        let mut go = None;
        let mut area = egui::ScrollArea::vertical().auto_shrink([false; 2]);
        if synced {
            area = area.scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::AlwaysHidden);
        }
        area.show(&mut child, |ui| {
            ui.spacing_mut().item_spacing.y = size * 0.45;
            // Room for the first and last line to reach the middle.
            let half = if synced { rect.height() * 0.42 } else { 0.0 };
            ui.add_space(half);
            for (i, l) in self.lyrics.lines.iter().enumerate() {
                let on = now == Some(i);
                let color = if on || !synced { t.text } else { t.weak };
                let text = RichText::new(&l.text)
                    .font(widgets::lyric_font(size))
                    .color(color);
                let label = egui::Label::new(text).selectable(false);
                let r = ui.add(label.sense(egui::Sense::click()));
                if on && self.listed_line != now {
                    self.listed_line = now;
                    r.scroll_to_me(Some(Align::Center));
                }
                if r.clicked() {
                    go = l.start;
                }
            }
            ui.add_space(half);
        });
        if let Some(at) = go {
            self.seek_secs(at);
        }
    }

    /// Title and "artist, time" of a file.
    fn name_of(&self, path: &Path) -> (String, String) {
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
        let (len, now) = {
            let s = self.playing.state();
            (s.queue.list().len(), s.queue.now())
        };
        let title = format!("Queue   {len}");
        let (mut jump, mut remove, mut shift) = (None, None, None);
        section(
            ui,
            &title,
            |_| {},
            |ui| {
                ui.set_height(full - if th().simple { 52.0 } else { 42.0 });
                ui.spacing_mut().item_spacing.y = 0.0;
                let height = ui.spacing().interact_size.y + 2.0;
                let area = egui::ScrollArea::vertical().auto_shrink([false; 2]);
                area.show_rows(ui, height, len, |ui, rows| {
                    let paths: Vec<PathBuf> = {
                        let s = self.playing.state();
                        let list = s.queue.list();
                        rows.clone().filter_map(|i| list.get(i).cloned()).collect()
                    };
                    let top = ui.cursor().top();
                    for (i, path) in rows.clone().zip(&paths) {
                        let (name, details) = self.name_of(path);
                        let r = widgets::row(ui, &name, &details, now == Some(i));
                        let r = r.interact(egui::Sense::click_and_drag());
                        if r.double_clicked() {
                            jump = Some(i);
                        }
                        if let (true, Some(p)) =
                            (r.dragged() || r.drag_stopped(), r.interact_pointer_pos())
                        {
                            let to = rows.start as f32 + (p.y - top) / height;
                            let to = (to.max(0.0) as usize).min(len - 1);
                            let y = top + (to - rows.start.min(to)) as f32 * height;
                            let y = if to > i { y + height } else { y };
                            let line = egui::Stroke::new(2.0, th().song);
                            ui.painter().hline(r.rect.x_range(), y, line);
                            if r.drag_stopped() {
                                shift = Some((i, to));
                            }
                        }
                        r.context_menu(|ui| {
                            if ui.button("Play").clicked() {
                                jump = Some(i);
                                ui.close_menu();
                            }
                            if ui.button("Remove").clicked() {
                                remove = Some(i);
                                ui.close_menu();
                            }
                        });
                    }
                });
            },
        );
        if let Some((a, b)) = shift {
            self.playing.state().queue.shift(a, b);
        }
        if let Some(i) = remove {
            self.playing.state().queue.remove(i);
        }
        if let Some(i) = jump {
            let path = self.playing.state().queue.jump(i).map(Path::to_path_buf);
            if let Some(p) = path {
                self.playing.open(p, true);
            }
        }
    }

    fn transport_view(&mut self, ui: &mut egui::Ui) {
        section(
            ui,
            "Song",
            |_| {},
            |ui| {
                ui.spacing_mut().item_spacing.y = 8.0;
                let pos = self.position_secs();
                let song = self.song.as_ref().unwrap();
                let duration = song.duration;
                let marks = widgets::Marks {
                    ab: self.ab,
                    pads: &self.pads,
                };
                let moved =
                    widgets::waveform(ui, &song.peaks, duration, &[], None, pos, 44.0, &marks);
                if let Some(widgets::Move::To(t)) = moved {
                    self.seek_secs(t);
                }
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    let tall = 34.0;
                    let small = Vec2::new(40.0, tall);
                    let back = Key::icon(Icon::Back, "Previous song").min_size(small);
                    if ui.add(back).clicked() {
                        self.playing.press(Press::Previous);
                    }
                    let play = if self.is_playing() {
                        Key::icon(Icon::Pause, "Pause")
                    } else {
                        Key::icon(Icon::Play, "Play")
                    };
                    let play = play.fill(th().song).min_size(Vec2::new(56.0, tall));
                    if ui.add(play).clicked() {
                        self.toggle_play();
                    }
                    let next = Key::icon(Icon::Next, "Next song").min_size(small);
                    if ui.add(next).clicked() {
                        self.playing.press(Press::Next);
                    }
                    ui.add_space(4.0);
                    let shuffle = Key::icon(Icon::Shuffle, "Shuffle").on(self.set.shuffle);
                    if ui.add(shuffle.min_size(small)).clicked() {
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
                    if ui.add(repeat.min_size(small)).clicked() {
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
                        ui.set_height(26.0);
                        widgets::clock(ui, pos, duration, 20.0);
                        ui.label(RichText::new(widgets::fmt_clock(duration)).weak());
                    });
                    ui.add_space(8.0);
                    let tall = Vec2::new(0.0, tall);
                    let eq = Key::new("Equaliser").on(self.eq_open).min_size(tall);
                    if ui.add(eq).clicked() {
                        self.eq_open ^= true;
                    }
                    if ui.add(Key::new("Sing").min_size(tall)).clicked() {
                        self.go_to(Tab::Practice);
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        ui.spacing_mut().slider_width = 110.0;
                        let v = egui::Slider::new(&mut self.set.volume, 0.0..=1.5);
                        if ui.add(v.show_value(false)).changed() {
                            self.send(Command::SetVolume(self.set.volume as f32));
                        }
                        ui.label(RichText::new("Volume").weak());
                    });
                });
            },
        );
    }

    fn eq_view(&mut self, ui: &mut egui::Ui) {
        let mut db = self.set.eq();
        let (before, was_on) = (db, self.set.eq_on);
        section(
            ui,
            "Equaliser",
            |_| {},
            |ui| {
                ui.set_height(118.0);
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width(70.0);
                        ui.spacing_mut().item_spacing.y = 6.0;
                        ui.switch(&mut self.set.eq_on, "On");
                        if ui.key("Flat").clicked() {
                            db = [0.0; 10];
                        }
                    });
                    let wide = ((ui.available_width() - 20.0) / 10.0).min(90.0);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    for (hz, v) in eq::BANDS.into_iter().zip(&mut db) {
                        let size = Vec2::new(wide, 116.0);
                        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                        ui.spacing_mut().slider_width = 92.0;
                        let r = -eq::MOST_DB..=eq::MOST_DB;
                        let s = egui::Slider::new(v, r).vertical().show_value(false);
                        let thick = ui.spacing().interact_size.y;
                        let at = egui::Rect::from_center_size(
                            rect.center_top() + Vec2::new(0.0, 48.0),
                            Vec2::new(thick, 92.0),
                        );
                        let r = ui.put(at, s.step_by(0.5));
                        if r.double_clicked() {
                            *v = 0.0;
                        }
                        r.on_hover_text(format!("{v:+.1} dB"));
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
            },
        );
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
