//! The Settings screen: pages on the left, one setting per row on the right.

use super::*;
use crate::theme::{self, Theme};
use crate::{fonts, settings::Settings};

const PAGES: [&str; 8] = [
    "Theme", "Text", "Start", "Playback", "Singing", "Lyrics", "Library", "System",
];

const KEYS: [(&str, &str); 8] = [
    ("Space", "Play, pause, record"),
    ("Left, Right", "Move back, forward"),
    ("Up, Down", "Previous, next line"),
    ("Enter", "Play line"),
    ("L", "Loop line"),
    ("P", "Learn line"),
    ("Ctrl F", "Search library"),
    ("Ctrl ,", "Settings"),
];

/// A row: name, then the control.
fn row(ui: &mut egui::Ui, name: &str, add: impl FnOnce(&mut egui::Ui)) {
    ui.label(RichText::new(name).weak());
    ui.horizontal(add);
    ui.end_row();
}

fn yes(ui: &mut egui::Ui, name: &str, v: &mut bool) {
    row(ui, name, |ui| {
        let text = if *v { "On" } else { "Off" };
        let k = Key::new(text).on(*v).min_size(Vec2::new(48.0, 0.0));
        if ui.add(k).clicked() {
            *v = !*v;
        }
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
        ui.spacing_mut().slider_width = 200.0;
        ui.add(
            egui::Slider::new(v, range)
                .step_by(step)
                .fixed_decimals(0)
                .suffix(unit),
        );
    });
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
        let look = (theme, s.text_size as f32, s.roomy);
        if self.look_in_use != Some(look) {
            look.0.apply(ctx, look.1, look.2);
            self.look_in_use = Some(look);
            // Crovious changes with it.
            self.crow = None;
        }
    }

    /// Save changed settings, but not on every step of a dragged slider.
    pub(super) fn save_settings(&mut self, ctx: &egui::Context) {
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
                        "Library" => self.library_page(ui),
                        "System" => self.system_page(ui),
                        name => {
                            section(
                                ui,
                                name,
                                |_| {},
                                |ui| {
                                    egui::Grid::new(name)
                                        .num_columns(2)
                                        .spacing([24.0, 8.0])
                                        .min_col_width(170.0)
                                        .show(ui, |ui| self.plain_page(ui, name));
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
                yes(ui, "Start in the library", &mut s.start_library);
                yes(ui, "Open the last song", &mut s.reopen);
            }
            "Playback" => {
                num(ui, "Arrow keys move", &mut s.step, 1.0..=30.0, 1.0, " s");
                yes(ui, "Lyrics follow the song", &mut s.follow);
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
                let mut ms = s.voice_delay * 1000.0;
                num(ui, "Voice delay", &mut ms, -500.0..=500.0, 5.0, " ms");
                s.voice_delay = ms / 1000.0;
                num(ui, "Pass score", &mut s.pass_score, 30.0..=95.0, 1.0, "");
                num(ui, "Tries per step", &mut s.tries, 1.0..=20.0, 1.0, "");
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

    fn theme_page(&mut self, ui: &mut egui::Ui) {
        section(
            ui,
            "Theme",
            |_| {},
            |ui| {
                ui.horizontal_wrapped(|ui| {
                    let own = self.themes.iter().map(|t| t.0.clone());
                    let built = theme::BUILT_IN.iter().map(|t| t.0.to_string());
                    for name in built.chain(own).collect::<Vec<_>>() {
                        ui.pick(&mut self.set.theme, name.clone(), name);
                    }
                    if !self.set.custom.is_empty() {
                        ui.pick(&mut self.set.theme, "Custom".to_string(), "Custom");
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
        let grid = |id: &'static str| {
            egui::Grid::new(id)
                .num_columns(2)
                .spacing([24.0, 8.0])
                .min_col_width(170.0)
        };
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
            "Keys",
            |_| {},
            |ui| {
                grid("keys").show(ui, |ui| {
                    for (k, what) in KEYS {
                        row(ui, what, |ui| {
                            ui.label(k);
                        });
                    }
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
                        ui.hyperlink("https://github.com/pranavshantagiri/corvio");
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
