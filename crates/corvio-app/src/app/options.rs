//! The Settings screen: pages on the left, one setting per row on the right.

use super::*;
use crate::keys::ACTS;
use crate::scene::{self, Scene};
use crate::theme::{self, Theme};
use crate::{fonts, settings::Settings};

/// Where the page on sending feedback is in `PAGES`.
pub(super) const FEEDBACK_PAGE: usize = 10;
const SOURCE: &str = "https://github.com/pranavshantagiri/corvio";

const PAGES: [&str; 11] = [
    "Theme", "Text", "Start", "Sound", "Playback", "Singing", "Lyrics", "Library", "Keys",
    "System", "Feedback",
];

fn grid(id: &str) -> egui::Grid {
    egui::Grid::new(id)
        .num_columns(2)
        .spacing([24.0, 8.0])
        .min_col_width(170.0)
}

/// A row: name, then the control.
fn row(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(name).weak());
    ui.horizontal(add);
    ui.end_row();
}

fn yes(ui: &mut egui::Ui, name: &str, v: &mut bool) {
    row(ui, name, |ui| {
        crate::hud::rocker(ui, v, name);
    });
}

/// Pick a device by name, or leave it to Windows.
fn device(ui: &mut egui::Ui, name: &str, v: &mut String, found: &[String]) {
    const USUAL: &str = "Windows default";
    row(ui, name, |ui| {
        let missing = !v.is_empty() && !found.is_empty() && !found.contains(v);
        let shown = match v.as_str() {
            "" => USUAL.to_string(),
            v if missing => format!("{v} (not connected)"),
            v => v.to_string(),
        };
        egui::ComboBox::from_id_salt(name)
            .width(320.0)
            .selected_text(shown)
            .show_ui(ui, |ui| {
                ui.selectable_value(v, String::new(), USUAL);
                for d in found {
                    ui.selectable_value(v, d.clone(), d);
                }
            });
    });
}

fn num(
    ui: &mut egui::Ui,
    name: &str,
    v: &mut f64,
    range: std::ops::RangeInclusive<f64>,
    step: f64,
    unit: &str,
) {
    row(ui, name, |ui| {
        let shown = format!("{v:.0}{unit}");
        let d = crate::hud::Dial {
            name,
            shown: &shown,
            range: (*range.start(), *range.end()),
            step,
            home: *range.start(),
            from: *range.start(),
        };
        crate::hud::bar(ui, v, &d, Vec2::new(240.0, 22.0));
        ui.label(&shown);
    });
}

/// A theme as a small picture of itself. True when it is chosen.
fn theme_card(ui: &mut egui::Ui, name: &str, t: &Theme, on: bool) -> bool {
    use egui::{pos2, vec2, Rect};
    let (r, resp) = ui.allocate_exact_size(vec2(158.0, 112.0), egui::Sense::click());
    let kind = egui::WidgetType::Button;
    resp.widget_info(|| egui::WidgetInfo::selected(kind, true, on, name));
    let p = ui.painter();
    let round = t.corner.min(10);
    p.rect_filled(r, round, t.case);
    let part = |x: f32, y: f32, w: f32, h: f32| Rect::from_min_size(r.min + vec2(x, y), vec2(w, h));
    p.rect_filled(part(8.0, 8.0, 142.0, 74.0), round, t.panel);
    p.rect_filled(part(14.0, 14.0, 86.0, 40.0), round.min(6), t.well);
    // A line of notes with a voice over it, a knob and three keys.
    for (x, y, w) in [(20.0, 40.0, 16.0), (40.0, 32.0, 20.0), (64.0, 24.0, 28.0)] {
        p.rect_filled(part(x, y, w, 5.0), 2.0, t.song);
    }
    let voice = [
        (22.0, 45.0),
        (38.0, 43.0),
        (46.0, 36.0),
        (62.0, 34.0),
        (72.0, 28.0),
    ];
    let voice = voice.map(|(x, y)| r.min + vec2(x, y)).to_vec();
    p.line(voice, egui::Stroke::new(2.0, t.you));
    p.circle_filled(r.min + vec2(125.0, 34.0), 15.0, t.key);
    let (a, b) = (r.min + vec2(128.0, 30.0), r.min + vec2(135.0, 23.0));
    p.line_segment([a, b], egui::Stroke::new(2.0, t.lit));
    for (k, c) in [t.song, t.key, t.key].into_iter().enumerate() {
        p.rect_filled(
            part(14.0 + 30.0 * k as f32, 61.0, 26.0, 14.0),
            round.min(5),
            c,
        );
    }
    let at = pos2(r.left() + 10.0, r.bottom() - 15.0);
    let font = egui::FontId::proportional(14.0);
    p.text(at, egui::Align2::LEFT_CENTER, name, font, t.text);
    let (line, c) = match (on, resp.hovered() || resp.has_focus()) {
        (true, _) => (2.5, th().song),
        (_, true) => (1.5, th().lit),
        _ => (1.0, th().edge),
    };
    let line = egui::Stroke::new(line, c);
    p.rect_stroke(r, round, line, egui::StrokeKind::Outside);
    if on {
        widgets::lamp(p, r.right_bottom() - vec2(14.0, 15.0), true);
    }
    resp.clicked()
}

/// Feedback goes to the project's page on GitHub, in the browser. Nothing is
/// sent by the app; the address holds only the version.
fn feedback_page(ui: &mut egui::Ui) {
    section(
        ui,
        "Feedback",
        |_| {},
        |ui| {
            egui::Grid::new("feedback")
                .num_columns(2)
                .spacing([24.0, 8.0])
                .min_col_width(170.0)
                .show(ui, |ui| {
                    for (name, button, form) in [
                        ("Something is wrong", "Report", "problem.yml"),
                        ("Something is missing", "Suggest", "idea.yml"),
                        ("Your own theme", "Share", "theme.yml"),
                    ] {
                        row(ui, name, |ui| {
                            if ui.key(button).clicked() {
                                let version = env!("CARGO_PKG_VERSION");
                                ui.ctx().open_url(egui::OpenUrl::new_tab(format!(
                                    "{SOURCE}/issues/new?template={form}&version={version}"
                                )));
                            }
                        });
                    }
                });
            ui.add_space(4.0);
            ui.label(RichText::new("Opens GitHub in the browser. Reports are public.").weak());
        },
    );
}

/// The licences travel inside the program, since it is a single file.
fn open_licences() -> std::io::Result<()> {
    let file = data_dir().join("Licences and credits.txt");
    let text = concat!(
        include_str!("../../../../LICENSE"),
        "\n\n",
        include_str!("../../../../docs/CREDITS.md"),
        "\n\n",
        include_str!("../../assets/licences.txt"),
    );
    std::fs::write(&file, text)?;
    std::process::Command::new("explorer").arg(file).spawn()?;
    Ok(())
}

impl App {
    /// The theme named in the settings.
    fn chosen_theme(&self) -> Theme {
        if self.set.theme == "Custom" {
            return Theme::parse(&self.set.custom);
        }
        let own = self.themes.iter().map(|(n, t)| (n.as_str(), *t));
        theme::BUILT_IN
            .into_iter()
            .chain(own)
            .find(|x| x.0 == self.set.theme)
            .map_or(theme::BLACK, |x| x.1)
    }

    /// Bring colours, sizes and fonts in line with the settings.
    pub(super) fn apply_look(&mut self, ctx: &egui::Context) {
        let s = &self.set;
        let theme = self.chosen_theme();
        let font = |name: &str| match name {
            fonts::BY_THEME => theme.font().to_string(),
            name => name.to_string(),
        };
        let fonts_now = (font(&s.font), font(&s.lyric_font));
        if self.fonts_in_use.as_ref() != Some(&fonts_now) {
            fonts::install(ctx, &fonts_now.0, &fonts_now.1);
            self.fonts_in_use = Some(fonts_now);
        }
        let mut theme = theme;
        let from = (theme.picture, s.picture.clone());
        if from != self.picture_from {
            self.load_picture(from);
        }
        if self.picture.is_some() {
            theme.glass = self.set.glass as f32;
        }
        let s = &self.set;
        let look = (theme, s.text_size as f32, s.roomy);
        if self.look_in_use != Some(look) {
            look.0.apply(ctx, look.1, look.2);
            self.look_in_use = Some(look);
            // Crovious changes with it.
            self.crow = None;
        }
    }

    /// Read the theme's picture, or the user's own, off this thread.
    fn load_picture(&mut self, from: (theme::Picture, String)) {
        let (built_in, own) = from.clone();
        self.picture_from = from;
        self.picture_rx = None;
        if own.is_empty() && built_in == theme::Picture::None {
            self.picture = None;
            return;
        }
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let bytes = if own.is_empty() {
                built_in.file().map(<[u8]>::to_vec)
            } else {
                std::fs::read(own).ok()
            };
            let _ = tx.send(bytes.and_then(|b| read_picture(&b)));
            ctx.request_repaint();
        });
        self.picture_rx = Some(rx);
    }

    /// Fill the window with the picture, cutting off what does not fit.
    pub(super) fn paint_picture(&mut self, ctx: &egui::Context) {
        if let Some(done) = self.picture_rx.as_ref().and_then(|rx| rx.try_recv().ok()) {
            self.picture_rx = None;
            let own = !self.picture_from.1.is_empty();
            if done.is_none() && own {
                self.status = format!("Could not open picture: {}", self.picture_from.1);
            }
            // The built-in ones are pixel art, which keeps its edges.
            let pixels = !own;
            let options = if pixels {
                egui::TextureOptions::NEAREST
            } else {
                egui::TextureOptions::LINEAR
            };
            self.picture = done.map(|p| ctx.load_texture("picture", p, options));
            // The panels change with it on the next frame.
            ctx.request_repaint();
        }
        let Some(pic) = &self.picture else { return };
        let rect = ctx.screen_rect();
        let size = pic.size_vec2();
        let scale = (rect.width() / size.x).max(rect.height() / size.y);
        let part = rect.size() / (size * scale) * 0.5;
        let middle = egui::pos2(0.5, 0.5);
        let uv = egui::Rect::from_min_max(middle - part, middle + part);
        ctx.layer_painter(egui::LayerId::background())
            .image(pic.id(), rect, uv, Color32::WHITE);
    }

    /// Save changed settings, but not on every step of a dragged slider.
    pub(super) fn save_settings(&mut self, ctx: &egui::Context) {
        if self.devices_set.0 != self.set.output {
            self.devices_set.0.clone_from(&self.set.output);
            self.open_output();
        }
        if self.devices_set.1 != self.set.mic {
            self.devices_set.1.clone_from(&self.set.mic);
            self.change_mic();
        }
        if self.set != self.saved && !ctx.input(|i| i.pointer.any_down()) {
            if let Some(st) = &self.store {
                self.set.save(&mut self.saved, st);
            }
        }
    }

    pub(super) fn settings_view(&mut self, ui: &mut egui::Ui) {
        let page = self.settings_page;
        egui::SidePanel::left("settings_pages")
            .exact_width(170.0)
            .resizable(false)
            .show_separator_line(false)
            .frame(egui::Frame::new())
            .show_inside(ui, |ui| {
                section(
                    ui,
                    "Settings",
                    |_| {},
                    |ui| {
                        for (i, name) in PAGES.iter().enumerate() {
                            let k = Key::new(*name).on(page == i);
                            let k = k.min_size(Vec2::new(ui.available_width(), 28.0));
                            if ui.add(k).clicked() {
                                self.settings_page = i;
                                if *name == "Sound" {
                                    self.look_for_devices();
                                }
                            }
                        }
                    },
                );
            });
        egui::CentralPanel::default()
            .frame(egui::Frame::new().inner_margin(egui::Margin {
                left: 6,
                ..Default::default()
            }))
            .show_inside(ui, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| match PAGES[page] {
                        "Theme" => self.theme_page(ui),
                        "Sound" => self.sound_page(ui),
                        "Library" => self.library_page(ui),
                        "Keys" => self.keys_page(ui),
                        "System" => self.system_page(ui),
                        "Feedback" => feedback_page(ui),
                        name => {
                            section(
                                ui,
                                name,
                                |_| {},
                                |ui| {
                                    grid(name).show(ui, |ui| self.plain_page(ui, name));
                                },
                            );
                        }
                    });
            });
    }

    fn plain_page(&mut self, ui: &mut egui::Ui, page: &str) {
        let s = &mut self.set;
        match page {
            "Text" => {
                for (name, v) in [
                    ("Interface font", &mut s.font),
                    ("Lyric font", &mut s.lyric_font),
                ] {
                    row(ui, name, |ui| {
                        egui::ComboBox::from_id_salt(name)
                            .width(200.0)
                            .selected_text(v.as_str())
                            .show_ui(ui, |ui| {
                                for f in fonts::available() {
                                    ui.selectable_value(v, f.to_string(), f);
                                }
                            });
                    });
                }
                num(
                    ui,
                    "Interface size",
                    &mut s.text_size,
                    11.0..=20.0,
                    1.0,
                    " px",
                );
                num(
                    ui,
                    "Sung line size",
                    &mut s.lyric_size,
                    20.0..=72.0,
                    1.0,
                    " px",
                );
                num(
                    ui,
                    "Lyric list size",
                    &mut s.list_size,
                    11.0..=26.0,
                    1.0,
                    " px",
                );
                yes(ui, "Wider spacing", &mut s.roomy);
                yes(ui, "Note names", &mut s.note_names);
            }
            "Start" => {
                yes(ui, "Crovious", &mut s.crovious);
                if s.crovious {
                    yes(ui, "Crovious's text box", &mut s.crovious_box);
                }
                yes(ui, "Open the last song", &mut s.reopen);
            }
            "Playback" => {
                num(ui, "Arrow keys move", &mut s.step, 1.0..=30.0, 1.0, " s");
                yes(ui, "Lyrics follow the song", &mut s.follow);
                num(
                    ui,
                    "Fade into the next song",
                    &mut s.crossfade,
                    0.0..=12.0,
                    1.0,
                    " s",
                );
                yes(ui, "Equal loudness", &mut s.level);
                self.send_sound();
            }
            "Singing" => {
                num(
                    ui,
                    "Play before a line",
                    &mut s.run_up,
                    0.0..=10.0,
                    1.0,
                    " s",
                );
                num(ui, "Pass score", &mut s.pass_score, 30.0..=95.0, 1.0, "");
                num(
                    ui,
                    "Misses before it slows down",
                    &mut s.tries,
                    1.0..=20.0,
                    1.0,
                    "",
                );
                yes(ui, "Start slow", &mut s.slow_first);
                yes(ui, "Next line after a pass", &mut s.auto_next);
            }
            "Lyrics" => {
                yes(ui, "Search online automatically", &mut s.auto_lyrics);
                yes(ui, "Correct shifted lyrics", &mut s.check_timing);
                row(ui, "Source", |ui| {
                    ui.label("lrclib.net receives the title and artist");
                });
                row(ui, "Dictionary", |ui| {
                    match &self.dict {
                        Some(d) => ui.label(format!("{} words", d.len())),
                        None => ui.label(RichText::new("None").weak()),
                    };
                    if ui.key("Load").clicked() {
                        self.load_dictionary_dialog();
                    }
                });
            }
            _ => {}
        }
    }

    fn look_for_devices(&mut self) {
        let (tx, rx) = channel();
        let ctx = self.ctx.clone();
        std::thread::spawn(move || {
            let _ = tx.send(devices::names());
            ctx.request_repaint();
        });
        self.devices_rx = Some(rx);
    }

    fn sound_page(&mut self, ui: &mut egui::Ui) {
        if let Some(Ok(found)) = self.devices_rx.as_ref().map(|rx| rx.try_recv()) {
            self.devices = found;
            self.devices_rx = None;
        }
        let level = self.mic.as_ref().filter(|_| self.checking.is_some());
        let level = level.map(|m| m.level());
        let (mut look, mut listen) = (false, level.is_some());
        let (mut start, mut tap) = (false, false);
        let taps = self.delay_taps.as_ref().map(|d| d.clicks.len());
        let can = self.engine.is_some();
        section(
            ui,
            "Sound",
            |ui| look = ui.key("Look again").clicked(),
            |ui| {
                grid("sound").show(ui, |ui| {
                    let s = &mut self.set;
                    device(ui, "Headphones", &mut s.output, &self.devices.outputs);
                    let mut ms = s.sound_delay * 1000.0;
                    num(ui, "Headphone delay", &mut ms, 0.0..=500.0, 5.0, " ms");
                    s.sound_delay = ms / 1000.0;
                    row(ui, "", |ui| {
                        ui.label(
                            RichText::new("Raise it if words light up before you hear them")
                                .small()
                                .weak(),
                        );
                    });
                    row(ui, "", |ui| match taps {
                        Some(n) => {
                            let all = by_hand::DelayTaps::CLICKS;
                            let k = Key::new("Tap, or press Space").fill(th().you);
                            let r = ui.add(k);
                            tap = r.contains_pointer() && ui.input(|i| i.pointer.primary_pressed());
                            ui.label(format!("{n} of {all}"));
                        }
                        None => {
                            let k = Key::new("Tap along to a click");
                            start = ui.add_enabled(can, k).clicked();
                        }
                    });
                    device(ui, "Microphone", &mut s.mic, &self.devices.inputs);
                    row(ui, "Level", |ui| {
                        ui.switch(&mut listen, "Test");
                        widgets::meter(ui, level.unwrap_or(0.0) * 3.0, Vec2::new(200.0, 12.0));
                    });
                    let mut ms = s.voice_delay * 1000.0;
                    num(ui, "Voice delay", &mut ms, -500.0..=500.0, 5.0, " ms");
                    s.voice_delay = ms / 1000.0;
                });
            },
        );
        if start {
            self.start_delay_taps();
        }
        if tap {
            self.tap_delay();
        }
        if look {
            self.look_for_devices();
        }
        let free = self.singing.is_none() && self.practice.is_none();
        if listen != level.is_some() && free {
            self.set_checking(listen);
        }
    }

    fn keys_page(&mut self, ui: &mut egui::Ui) {
        let mut reset = false;
        section(
            ui,
            "Keys",
            |ui| reset = ui.key("Reset").clicked(),
            |ui| {
                grid("keys").show(ui, |ui| {
                    for (act, _, name, _) in ACTS {
                        row(ui, name, |ui| {
                            let waiting = self.new_key == Some(act);
                            let text = match self.keys.1.get(act) {
                                _ if waiting => "Press a key".into(),
                                Some(k) => k.label(),
                                None => "None".into(),
                            };
                            let k = Key::new(text).on(waiting);
                            let r = ui.add(k.min_size(Vec2::new(110.0, 0.0)));
                            if r.on_hover_text("Click, then press the new key").clicked() {
                                self.new_key = (!waiting).then_some(act);
                            }
                        });
                    }
                });
            },
        );
        if reset {
            self.set.keys.clear();
        }
    }

    fn theme_page(&mut self, ui: &mut egui::Ui) {
        section(
            ui,
            "Theme",
            |_| {},
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::splat(12.0);
                    let own = self.themes.iter().map(|(n, t)| (n.clone(), *t));
                    let built = theme::BUILT_IN.iter().map(|(n, t)| (n.to_string(), *t));
                    let mut all: Vec<_> = built.chain(own).collect();
                    if !self.set.custom.is_empty() {
                        all.push(("Custom".into(), Theme::parse(&self.set.custom)));
                    }
                    for (name, t) in all {
                        if theme_card(ui, &name, &t, self.set.theme == name) {
                            self.set.theme = name;
                        }
                    }
                });
            },
        );
        ui.add_space(6.0);
        section(
            ui,
            "Moving scene behind the notes",
            |_| {},
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let all = Scene::NAMES.iter().map(|x| x.0);
                    for name in std::iter::once(scene::BY_THEME).chain(all) {
                        // The theme buttons above have the same names.
                        ui.push_id("scene", |ui| {
                            ui.pick(&mut self.set.scene, name.to_string(), name)
                        });
                    }
                });
                egui::Grid::new("scene").num_columns(2).show(ui, |ui| {
                    let mut dark = self.set.scene_dark * 100.0;
                    num(ui, "Dimming", &mut dark, 0.0..=90.0, 1.0, "%");
                    self.set.scene_dark = dark / 100.0;
                    yes(ui, "Pale notes", &mut self.set.pale_notes);
                    yes(ui, "Note borders", &mut self.set.note_edge);
                });
            },
        );
        ui.add_space(6.0);
        section(
            ui,
            "Picture behind the window",
            |_| {},
            |ui| {
                egui::Grid::new("picture")
                    .num_columns(2)
                    .spacing([24.0, 8.0])
                    .min_col_width(170.0)
                    .show(ui, |ui| {
                        row(ui, "Your own picture", |ui| {
                            if ui.key("Choose").clicked() {
                                let ask = rfd::FileDialog::new()
                                    .add_filter("Pictures", &["png", "jpg", "jpeg"]);
                                if let Some(p) = ask.pick_file() {
                                    self.set.picture = p.to_string_lossy().into_owned();
                                }
                            }
                            if !self.set.picture.is_empty() {
                                if ui.key("Remove").clicked() {
                                    self.set.picture.clear();
                                }
                                let name = Path::new(&self.set.picture).file_name();
                                let name = name.unwrap_or_default().to_string_lossy();
                                ui.label(RichText::new(name).weak());
                            }
                        });
                        if self.picture.is_some() {
                            let mut glass = self.set.glass * 100.0;
                            num(ui, "See-through panels", &mut glass, 2.0..=70.0, 1.0, "%");
                            self.set.glass = glass / 100.0;
                        }
                    });
            },
        );
        ui.add_space(6.0);
        let before = self.chosen_theme();
        let mut t = before;
        section(
            ui,
            "Colours",
            |_| {},
            |ui| {
                egui::Grid::new("colours")
                    .num_columns(4)
                    .spacing([24.0, 8.0])
                    .min_col_width(120.0)
                    .show(ui, |ui| {
                        for (i, (_, name, c)) in t.colours().into_iter().enumerate() {
                            ui.label(RichText::new(name).weak());
                            ui.horizontal(|ui| {
                                ui.color_edit_button_srgba(c);
                                let hex = format!("#{:02X}{:02X}{:02X}", c.r(), c.g(), c.b());
                                ui.label(RichText::new(hex).monospace().small());
                            });
                            if i % 2 == 1 {
                                ui.end_row();
                            }
                        }
                    });
            },
        );
        ui.add_space(6.0);
        section(
            ui,
            "Shape",
            |_| {},
            |ui| {
                egui::Grid::new("shape")
                    .num_columns(2)
                    .spacing([24.0, 8.0])
                    .min_col_width(170.0)
                    .show(ui, |ui| {
                        let mut corner = t.corner as f64;
                        num(
                            ui,
                            "Corners",
                            &mut corner,
                            0.0..=theme::MOST_ROUND as f64,
                            1.0,
                            " px",
                        );
                        t.corner = corner as u8;
                        yes(ui, "Raised buttons", &mut t.bevel);
                        yes(ui, "Simple", &mut t.simple);
                        yes(ui, "Cover behind the song name", &mut self.set.backdrop);
                        let mut dark = self.set.backdrop_dark * 100.0;
                        num(ui, "Cover dimming", &mut dark, 40.0..=95.0, 1.0, "%");
                        self.set.backdrop_dark = dark / 100.0;
                    });
            },
        );
        ui.add_space(6.0);
        if t != before {
            self.set.custom = t.to_text();
            self.set.theme = "Custom".into();
        }
        ui.add_space(6.0);
        section(
            ui,
            "Theme file",
            |_| {},
            |ui| {
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut self.theme_name)
                            .hint_text("Name")
                            .desired_width(180.0),
                    );
                    let name: String = self.theme_name.trim().to_string();
                    let ok = !name.is_empty()
                        && !name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*', '.'])
                        && name != "Custom"
                        && theme::BUILT_IN.iter().all(|b| b.0 != name);
                    if ui.add_enabled(ok, Key::new("Save")).clicked() {
                        let dir = themes_dir();
                        let file = dir.join(format!("{name}.theme"));
                        let res = std::fs::create_dir_all(&dir)
                            .and_then(|()| std::fs::write(&file, t.to_text()));
                        match res {
                            Ok(()) => {
                                self.themes = theme::saved(&dir);
                                self.set.theme = name;
                                self.theme_name.clear();
                                self.status = format!("Saved {}", file.display());
                            }
                            Err(e) => self.status = format!("Could not save the theme: {e}"),
                        }
                    }
                    if ui.key("Reload files").clicked() {
                        self.themes = theme::saved(&themes_dir());
                    }
                    if ui.key("Folder").clicked() {
                        let dir = themes_dir();
                        let _ = std::fs::create_dir_all(&dir);
                        let _ = std::process::Command::new("explorer").arg(dir).spawn();
                    }
                });
            },
        );
    }

    fn library_page(&mut self, ui: &mut egui::Ui) {
        let (mut forget, mut add) = (None, false);
        let (mut check, busy) = (false, self.scan_rx.is_some());
        section(
            ui,
            "Music folders",
            |_| {},
            |ui| {
                for f in &self.folders {
                    ui.horizontal(|ui| {
                        if ui
                            .add_enabled(!busy, Key::new("Remove"))
                            .on_hover_text("Files are not deleted")
                            .clicked()
                        {
                            forget = Some(f.clone());
                        }
                        ui.label(f);
                    });
                }
                ui.horizontal(|ui| {
                    add = ui.key("Add folder").clicked();
                    let any = !self.folders.is_empty() && !busy;
                    check = ui.add_enabled(any, Key::new("Check for changes")).clicked();
                    if busy {
                        ui.spinner();
                    }
                });
            },
        );
        ui.add_space(6.0);
        section(
            ui,
            "Checking",
            |_| {},
            |ui| {
                egui::Grid::new("scan").min_col_width(170.0).show(ui, |ui| {
                    yes(ui, "Check at start", &mut self.set.scan);
                });
            },
        );
        if add {
            self.add_folder();
        }
        if let (Some(f), Some(st)) = (forget, &self.store) {
            let _ = st.remove_folder(&f);
            self.reload_tracks();
        }
        if check {
            self.start_scan();
        }
    }

    fn system_page(&mut self, ui: &mut egui::Ui) {
        section(
            ui,
            "Frames per second",
            |_| {},
            |ui| {
                grid("fps").show(ui, |ui| {
                    let s = &mut self.set;
                    num(ui, "Playing", &mut s.fps, 10.0..=60.0, 5.0, "");
                    num(ui, "Singing", &mut s.fps_sing, 20.0..=60.0, 5.0, "");
                    num(
                        ui,
                        "In the background",
                        &mut s.fps_away,
                        1.0..=30.0,
                        1.0,
                        "",
                    );
                });
            },
        );
        ui.add_space(6.0);
        section(
            ui,
            "Corvio",
            |_| {},
            |ui| {
                grid("about").show(ui, |ui| {
                    row(ui, "Version", |ui| {
                        ui.label(env!("CARGO_PKG_VERSION"));
                    });
                    row(ui, "Data", |ui| {
                        let dir = data_dir();
                        ui.label(dir.display().to_string());
                        if ui.key("Folder").clicked() {
                            let _ = std::process::Command::new("explorer").arg(dir).spawn();
                        }
                    });
                    row(ui, "Source", |ui| {
                        ui.hyperlink(SOURCE);
                    });
                    row(ui, "Licences and credits", |ui| {
                        if ui.key("Open").clicked() {
                            if let Err(e) = open_licences() {
                                self.status = format!("Could not open the licences: {e}");
                            }
                        }
                    });
                    #[cfg(windows)]
                    row(ui, "Start menu", |ui| {
                        let there = crate::install::shortcut().is_some_and(|s| s.exists());
                        let text = if there { "Remove" } else { "Add" };
                        if ui.key(text).clicked() {
                            let done = if there {
                                crate::install::remove()
                            } else {
                                crate::install::add()
                            };
                            self.status = match done {
                                Ok(()) if there => "Removed from the Start menu".into(),
                                Ok(()) => "Added to the Start menu".into(),
                                Err(e) => format!("Could not change the Start menu: {e}"),
                            };
                        }
                    });
                    row(ui, "All settings", |ui| {
                        let k = Key::new("Reset").fill(th().miss);
                        if ui.add(k).clicked() {
                            self.set = Settings {
                                custom: self.set.custom.clone(),
                                last_song: self.set.last_song.clone(),
                                ..Settings::default()
                            };
                            self.send(Command::SetVolume(1.0));
                        }
                    });
                });
            },
        );
    }
}

pub(super) fn themes_dir() -> PathBuf {
    data_dir().join("Themes")
}
