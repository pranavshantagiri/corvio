//! The bar at the top, going from one screen to another and back, and the
//! small bar the window can shrink to.

use super::*;
use crate::hud;
use egui::{vec2, ViewportCommand};

/// Where someone was when they went to another screen, to go on from there.
pub(super) struct Left {
    way: Way,
    song: PathBuf,
    pos: f64,
    /// A recording or an exercise was going on.
    going: bool,
}

const TALL: f32 = 42.0;

/// The colour that stands for learning.
pub(super) fn learn_colour() -> Color32 {
    let t = th();
    let hue = |c: Color32| egui::ecolor::HsvaGamma::from(c).h;
    let apart = (hue(t.throat) - hue(t.miss)).abs();
    if apart.min(1.0 - apart) < 0.12 {
        // Stop has this colour already.
        let (h, s, v) = (0.76, 0.48, if t.is_light() { 0.72 } else { 0.98 });
        return egui::ecolor::HsvaGamma { h, s, v, a: 1.0 }.into();
    }
    let by = if t.is_light() { -0.15 } else { 0.38 };
    crate::theme::shade(t.throat, by)
}

impl App {
    pub(super) fn top_bar(&mut self, ctx: &egui::Context) {
        let t = th();
        let frame = egui::Frame::new().fill(t.over(t.case));
        egui::TopBottomPanel::top("top")
            .frame(frame)
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.set_height(TALL);
                    ui.spacing_mut().item_spacing.x = 0.0;
                    self.main_menu(ui);
                    hud::divider(ui, TALL);
                    let narrow = ui.available_width() < 760.0;
                    let size = if narrow { 13.0 } else { 14.0 };
                    let tab = |name, icon, on, color, size| hud::Tab {
                        name,
                        icon,
                        on,
                        color,
                        size,
                        tall: TALL,
                    };
                    let sing = |way| self.tab == Tab::Practice && self.way == way;
                    let (along, learn) = (sing(Way::Along), sing(Way::Learn));
                    let mut to = None;
                    for (this, name) in [(Tab::Library, "Library"), (Tab::Player, "Player")] {
                        let on = self.tab == this;
                        if hud::tab(ui, &tab(name, None, on, None, size)).clicked() {
                            to = Some((this, None));
                        }
                        hud::divider(ui, TALL);
                    }
                    let mic = Some(Icon::Mic);
                    let k = tab("Karaoke", mic, along, Some(t.you), size + 1.0);
                    if hud::tab(ui, &k).clicked() {
                        to = Some((Tab::Practice, Some(Way::Along)));
                    }
                    hud::divider(ui, TALL);
                    let k = tab("Learn", None, learn, Some(learn_colour()), size + 3.0);
                    if hud::tab(ui, &k).clicked() {
                        to = Some((Tab::Practice, Some(Way::Learn)));
                    }
                    hud::divider(ui, TALL);
                    for (this, name) in [(Tab::Warm, "Warm-up"), (Tab::Words, "Words")] {
                        let on = self.tab == this;
                        if hud::tab(ui, &tab(name, None, on, None, size)).clicked() {
                            to = Some((this, None));
                        }
                        hud::divider(ui, TALL);
                    }
                    match to {
                        Some((_, Some(way))) => self.go_way(way),
                        Some((tab, None)) => self.go_to(tab),
                        None => {}
                    }
                    if self.playing.opening()
                        || self.lyrics_rx.is_some()
                        || self.search_rx.is_some()
                        || self.dict_rx.is_some()
                    {
                        ui.add_space(10.0);
                        ui.spinner();
                    }
                    ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                        let on = self.tab == Tab::Settings;
                        let gear = tab("", Some(Icon::Gear), on, None, 16.0);
                        if named(hud::tab(ui, &gear), "Settings").clicked() {
                            self.go_to(Tab::Settings);
                        }
                        let busy = self.singing.is_some() || self.practice.is_some();
                        ui.add_enabled_ui(self.song.is_some() && !busy, |ui| {
                            let small = tab("", Some(Icon::Small), false, None, 16.0);
                            if named(hud::tab(ui, &small), "Small bar").clicked() {
                                self.show_mini(true);
                            }
                        });
                        self.back_key(ui);
                    });
                });
            });
    }

    /// Back to the singing that was left, and on with it.
    fn back_key(&mut self, ui: &mut egui::Ui) {
        let here = self.song.as_ref().map(|s| &s.path);
        let left = self.left.as_ref().filter(|l| Some(&l.song) == here);
        let Some(l) = left.filter(|_| self.tab != Tab::Practice) else {
            return;
        };
        let name = if l.way == Way::Learn {
            "Learn"
        } else {
            "Karaoke"
        };
        let name = format!("Back to {name}  {}", widgets::fmt_clock(l.pos));
        let k = Key::new(name).fill(th().song);
        if ui.add(k.min_size(vec2(0.0, 28.0))).clicked() {
            self.go_back();
        }
        ui.add_space(8.0);
    }

    pub(super) fn go_back(&mut self) {
        let Some(l) = self.left.take() else { return };
        self.go_way(l.way);
        self.seek_secs(l.pos);
        if l.going && l.way == Way::Learn {
            self.drill_line(self.selected.unwrap_or(0));
        } else if l.going {
            let line = self.lyrics.line_at(l.pos).unwrap_or(0);
            self.sing_on_from(line, l.pos);
        }
    }

    /// Note where someone is before another screen comes up.
    fn leave_here(&mut self) {
        if self.tab != Tab::Practice {
            return;
        }
        let Some(song) = &self.song else { return };
        let going = self.singing.as_ref().is_some_and(|s| s.open_end());
        let sung = self.singing.as_ref().map(|s| s.at);
        self.left = Some(Left {
            way: self.way,
            song: song.path.clone(),
            pos: sung.unwrap_or_else(|| self.position_secs()),
            going: going || self.practice.is_some(),
        });
    }

    pub(super) fn go_to(&mut self, tab: Tab) {
        if self.tab == tab {
            return;
        }
        self.leave_here();
        if self.tab == Tab::Warm {
            self.stop_warm();
        }
        self.tab = tab;
        self.stop_singing();
        if self.practice.is_some() {
            self.stop_practice();
        }
        if tab == Tab::Warm {
            self.send(Command::Pause);
        }
        if matches!(tab, Tab::Words | Tab::Library) {
            self.refresh_review();
        }
    }

    fn main_menu(&mut self, ui: &mut egui::Ui) {
        let quiet = egui::Button::new(RichText::new("Menu").color(Color32::TRANSPARENT));
        let quiet = quiet.frame(false).min_size(vec2(44.0, TALL));
        let r = egui::menu::menu_custom_button(ui, quiet, |ui| {
            ui.set_min_width(220.0);
            self.file_items(ui);
            ui.separator();
            self.lyrics_items(ui);
        });
        let r = r.response;
        let ink = if r.hovered() { th().lit } else { th().text };
        crate::controls::symbol(ui, Icon::Menu, r.rect.center(), 15.0, ink);
    }

    // ---- the small bar -------------------------------------------------------------

    /// Shrink the window to a bar that stays on top, or bring it back.
    pub(super) fn show_mini(&mut self, on: bool) {
        if on == self.mini.is_some() {
            return;
        }
        let was = self.mini.take();
        if on {
            let v = self.ctx.input_for(egui::ViewportId::ROOT, |i| {
                let v = i.viewport();
                (v.inner_rect.map(|r| r.size()), v.maximized)
            });
            self.mini = Some((v.0.unwrap_or(vec2(1200.0, 760.0)), v.1 == Some(true)));
        }
        let (size, full) = was.unwrap_or((vec2(1200.0, 760.0), false));
        let tell = |c| {
            self.ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, c);
        };
        let level = if on {
            egui::WindowLevel::AlwaysOnTop
        } else {
            egui::WindowLevel::Normal
        };
        if on {
            tell(ViewportCommand::Maximized(false));
            tell(ViewportCommand::MinInnerSize(vec2(360.0, 46.0)));
            tell(ViewportCommand::Decorations(false));
            tell(ViewportCommand::InnerSize(vec2(620.0, 46.0)));
        } else {
            tell(ViewportCommand::Decorations(true));
            tell(ViewportCommand::MinInnerSize(vec2(860.0, 540.0)));
            tell(ViewportCommand::InnerSize(size));
            tell(ViewportCommand::Maximized(full));
        }
        tell(ViewportCommand::WindowLevel(level));
    }

    /// All there is to playing, 46 points high. Drag it by any free place.
    pub(super) fn mini_bar(&mut self, ctx: &egui::Context) {
        let t = th();
        let frame = egui::Frame::new()
            .fill(t.panel)
            .stroke(egui::Stroke::new(1.0, crate::theme::shade(t.key, 0.2)));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let all = ui.max_rect();
            let back = ui.interact(all, ui.id().with("move"), egui::Sense::click_and_drag());
            if back.drag_started() {
                ctx.send_viewport_cmd(ViewportCommand::StartDrag);
            }
            let mut large = back.double_clicked();
            ui.horizontal_centered(|ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                ui.add_space(5.0);
                let (art, _) = ui.allocate_exact_size(vec2(36.0, 36.0), egui::Sense::hover());
                let song = self.song.as_ref().unwrap();
                player::cover(ui.painter(), art, song.cover.as_ref(), &song.title);
                let (title, artist) = (song.title.clone(), song.artist.clone());
                let duration = song.duration;
                self.play_keys(ui, vec2(28.0, 28.0), 36.0);
                let pos = self.position_secs();
                let mut rest = ui.available_rect_before_wrap();
                rest.max.x -= 134.0;
                let p = ui.painter().with_clip_rect(rest);
                let small = |text: &str, size: f32, ink| {
                    let font = egui::FontId::proportional(size);
                    let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
                    job.wrap = egui::text::TextWrapping::truncate_at_width(rest.width() - 60.0);
                    p.layout_job(job)
                };
                let at = rest.left_top() + vec2(8.0, 6.0);
                p.galley(at, small(&title, 13.0, t.text), t.text);
                p.galley(at + vec2(0.0, 15.0), small(&artist, 11.0, t.weak), t.weak);
                let clock = widgets::fmt_clock(pos);
                let right = rest.right_top() + vec2(-6.0, 14.0);
                hud::glow(&p, right, egui::Align2::RIGHT_CENTER, &clock, 15.0, t.song);
                // Where in the song, to click and drag.
                let line = egui::Rect::from_min_max(
                    egui::pos2(rest.left() + 8.0, rest.bottom() - 12.0),
                    rest.right_bottom() - vec2(6.0, 2.0),
                );
                let sense = egui::Sense::click_and_drag();
                let r = ui.interact(line, ui.id().with("place"), sense);
                let y = line.center().y;
                p.hline(line.x_range(), y, egui::Stroke::new(3.0, t.well));
                let x = line.left() + (pos / duration.max(0.1)) as f32 * line.width();
                p.hline(line.left()..=x, y, egui::Stroke::new(3.0, t.song));
                if let Some(at) = r.interact_pointer_pos() {
                    let f = ((at.x - line.left()) / line.width()).clamp(0.0, 1.0);
                    self.seek_secs(f as f64 * duration);
                }
                ui.advance_cursor_after_rect(rest);
                ui.spacing_mut().slider_width = 74.0;
                let v = egui::Slider::new(&mut self.set.volume, 0.0..=1.5).show_value(false);
                if ui.add(v).on_hover_text("Volume").changed() {
                    self.send(Command::SetVolume(self.set.volume as f32));
                }
                let k = Key::icon(Icon::Large, "Full window").min_size(vec2(30.0, 28.0));
                large |= ui.add(k).clicked();
            });
            if large {
                self.show_mini(false);
            }
        });
        let fps = if self.is_playing() { 4.0 } else { 1.0 };
        ctx.request_repaint_after(Duration::from_secs_f64(1.0 / fps));
    }
}

/// A sign needs its name for the tip and for screen readers.
fn named(r: egui::Response, name: &str) -> egui::Response {
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, name));
    r.on_hover_text(name)
}
