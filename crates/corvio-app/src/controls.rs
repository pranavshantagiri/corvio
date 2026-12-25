//! Buttons, switches and panels. Every control is drawn here, so they share
//! one height, one padding and one way of being pressed.

use egui::{Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2, Widget};

use crate::theme::{on, shade, th};

#[derive(Clone, Copy, PartialEq)]
pub enum Icon {
    Play,
    Pause,
    Stop,
    Record,
    Back,
    Next,
    Close,
    PopOut,
    Shuffle,
    Repeat,
    RepeatOne,
    Mic,
    Menu,
    Gear,
    Small,
    Large,
}

/// A push button. `on` makes it a switch that stays pressed and lights up.
pub struct Key {
    text: String,
    icon: Option<Icon>,
    on: Option<bool>,
    fill: Option<Color32>,
    ink: Option<Color32>,
    min: Vec2,
    size: Option<f32>,
    /// The symbol stands before the words, not in their place.
    both: bool,
}

impl Key {
    pub fn new(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            icon: None,
            on: None,
            fill: None,
            ink: None,
            min: Vec2::ZERO,
            size: None,
            both: false,
        }
    }

    /// A symbol instead of words. `name` is for screen readers and the tip.
    pub fn icon(icon: Icon, name: &str) -> Self {
        Self {
            icon: Some(icon),
            ..Self::new(name)
        }
    }

    /// A symbol and words.
    #[allow(dead_code)]
    pub fn with_icon(icon: Icon, name: &str) -> Self {
        Self {
            both: true,
            ..Self::icon(icon, name)
        }
    }

    /// The size of its text.
    pub fn text(mut self, size: f32) -> Self {
        self.size = Some(size);
        self
    }

    pub fn on(mut self, on: bool) -> Self {
        self.on = Some(on);
        self
    }

    pub fn fill(mut self, c: Color32) -> Self {
        self.fill = Some(c);
        self
    }

    /// The colour of its text.
    pub fn ink(mut self, c: Color32) -> Self {
        self.ink = Some(c);
        self
    }

    pub fn min_size(mut self, v: Vec2) -> Self {
        self.min = v;
        self
    }
}

impl Widget for Key {
    fn ui(self, ui: &mut Ui) -> Response {
        let t = th();
        let lit = self.on == Some(true);
        let face = self.fill.unwrap_or(t.key);
        let ink = match (self.fill, lit) {
            (Some(f), _) => on(f),
            (None, true) => t.lit,
            (None, false) => self.ink.unwrap_or(t.text),
        };
        let height = ui.spacing().interact_size.y;
        let mut font = egui::TextStyle::Button.resolve(ui.style());
        font.size = self.size.unwrap_or(font.size);
        let sign = if self.both { font.size * 1.5 } else { 0.0 };
        let galley = self
            .icon
            .is_none_or(|_| self.both)
            .then(|| ui.painter().layout_no_wrap(self.text.clone(), font, ink));
        let wide = galley.as_ref().map_or(height + 6.0, |g| {
            g.size().x + sign + 2.0 * ui.spacing().button_padding.x
        });
        let size = Vec2::new(wide, height).max(self.min);
        let (rect, mut r) = ui.allocate_exact_size(size.round(), Sense::click());
        let kind = egui::WidgetType::Button;
        r.widget_info(|| match self.on {
            Some(on) => egui::WidgetInfo::selected(kind, ui.is_enabled(), on, &self.text),
            None => egui::WidgetInfo::labeled(kind, ui.is_enabled(), &self.text),
        });
        if ui.is_rect_visible(rect) {
            // In simple themes colour shows what is on, and rows stay level.
            let down = lit && !t.simple || r.is_pointer_button_down_on();
            let face = if r.hovered() && !down {
                shade(face, 0.07)
            } else {
                face
            };
            let (face, ink) = match (t.simple, lit, self.fill) {
                // Plain to see: a switch that is on has another colour.
                (true, true, None) => (t.lit, on(t.lit)),
                _ => (face, ink),
            };
            let sunk = raised(ui, rect, face, down);
            if let Some(on) = self.on.filter(|_| !t.simple) {
                // A lamp along the bottom edge.
                let x = rect.left() + 5.0..=rect.right() - 5.0;
                let c = if on { t.lit } else { shade(face, -0.35) };
                ui.painter()
                    .hline(x, rect.bottom() - 3.0, Stroke::new(2.0, c));
            }
            // The label moves with the face.
            let c = rect.center() + Vec2::new(0.0, sunk);
            let c = if self.on.is_some() && !t.simple {
                c - Vec2::new(0.0, 1.0)
            } else {
                c
            };
            match (galley, self.icon) {
                (Some(g), i) => {
                    let mut at = c - g.size() * 0.5;
                    if let Some(i) = i {
                        let c = Pos2::new(at.x - sign * 0.2, c.y);
                        symbol(ui, i, c, (sign * 0.6).round(), ink);
                        at.x += sign * 0.5;
                    }
                    ui.painter().galley_with_override_text_color(at, g, ink);
                }
                (None, Some(i)) => symbol(ui, i, c, (size.y * 0.42).round(), ink),
                _ => {}
            }
            if r.has_focus() {
                let s = Stroke::new(1.0, t.lit);
                ui.painter()
                    .rect_stroke(rect.shrink(2.0), t.corner, s, egui::StrokeKind::Inside);
            }
        }
        if self.icon.is_some() && !self.both {
            r = r.on_hover_text(self.text);
        }
        r
    }
}

/// Paints the body of a button. Returns how far its label moves down.
fn raised(ui: &Ui, rect: Rect, face: Color32, down: bool) -> f32 {
    let t = th();
    let p = ui.painter();
    if t.simple {
        // A thick coloured lip below, which the face is pressed into.
        let lip = if t.bevel { 4.0 } else { 0.0 };
        let sunk = if down { lip - 1.0 } else { 0.0 };
        let round = (t.corner as f32).min(rect.height() * 0.42);
        if t.bevel {
            let base = Rect::from_min_max(rect.min + Vec2::new(0.0, sunk), rect.max);
            p.rect_filled(base, round, shade(face, -0.42));
        }
        let top = Rect::from_min_max(rect.min, rect.max - Vec2::new(0.0, lip));
        p.rect_filled(top.translate(Vec2::new(0.0, sunk)), round, face);
        return sunk - lip * 0.5;
    }
    p.rect_filled(rect, t.corner, t.edge);
    let inner = rect.shrink(1.0);
    let face = if down { shade(face, -0.28) } else { face };
    p.rect_filled(inner, t.corner.saturating_sub(1), face);
    let sunk = if down { 1.0 } else { 0.0 };
    if !t.bevel {
        return sunk;
    }
    let inset = t.corner as f32 * 0.5;
    let x = inner.left() + inset..=inner.right() - inset;
    if t.corner <= 4 {
        // Light falls from above; a pressed key is lit the other way round.
        let (top, bottom) = if down { (-0.12, 0.03) } else { (0.09, -0.10) };
        let body = inner.shrink(1.0);
        let mut m = egui::Mesh::default();
        for (y, by) in [(body.top(), top), (body.bottom(), bottom)] {
            m.colored_vertex(Pos2::new(body.left(), y), shade(face, by));
            m.colored_vertex(Pos2::new(body.right(), y), shade(face, by));
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(1, 2, 3);
        p.add(m);
    }
    let rim = if down { -0.45 } else { 0.24 };
    p.hline(x, inner.top() + 0.5, Stroke::new(1.0, shade(face, rim)));
    sunk
}

pub fn symbol(ui: &Ui, icon: Icon, c: Pos2, size: f32, ink: Color32) {
    let p = ui.painter();
    let h = size * 0.5;
    let tri = |x: f32, dir: f32| {
        egui::Shape::convex_polygon(
            vec![
                Pos2::new(x - h * 0.8 * dir, c.y - h),
                Pos2::new(x + h * 0.9 * dir, c.y),
                Pos2::new(x - h * 0.8 * dir, c.y + h),
            ],
            ink,
            Stroke::NONE,
        )
    };
    let bar = |x: f32, w: f32| {
        let r = Rect::from_center_size(Pos2::new(x, c.y), Vec2::new(w, size));
        p.rect_filled(r, 0.0, ink);
    };
    match icon {
        Icon::Play => {
            p.add(tri(c.x, 1.0));
        }
        Icon::Pause => {
            bar(c.x - h * 0.55, h * 0.65);
            bar(c.x + h * 0.55, h * 0.65);
        }
        Icon::Stop => bar(c.x, size),
        Icon::Record => {
            p.circle_filled(c, h, ink);
        }
        Icon::Back => {
            bar(c.x - h, h * 0.4);
            p.add(tri(c.x + h * 0.15, -1.0));
        }
        Icon::Next => {
            p.add(tri(c.x - h * 0.15, 1.0));
            bar(c.x + h, h * 0.4);
        }
        Icon::PopOut => {
            let line = Stroke::new(1.4, ink);
            let a = Rect::from_min_size(c - Vec2::new(h * 1.1, h * 0.4), Vec2::splat(h * 1.4));
            let b = Rect::from_min_size(c + Vec2::new(-h * 0.3, -h * 1.1), Vec2::splat(h * 1.4));
            p.rect_stroke(a, 0.0, line, egui::StrokeKind::Middle);
            p.rect_filled(b, 0.0, ink);
        }
        Icon::Shuffle => {
            let line = Stroke::new(1.6, ink);
            for s in [1.0, -1.0] {
                let at = |x: f32, y: f32| c + Vec2::new(x * h, y * s * h);
                p.line(
                    vec![at(-1.3, -0.7), at(-0.6, -0.7), at(0.5, 0.7), at(1.2, 0.7)],
                    line,
                );
                p.line(vec![at(0.8, 0.3), at(1.3, 0.7), at(0.8, 1.1)], line);
            }
        }
        Icon::Repeat | Icon::RepeatOne => {
            let line = Stroke::new(1.6, ink);
            let at = |x: f32, y: f32| c + Vec2::new(x * h, y * h);
            for s in [1.0, -1.0] {
                p.line(
                    vec![
                        at(-1.3 * s, 0.3 * s),
                        at(-1.3 * s, -0.7 * s),
                        at(1.1 * s, -0.7 * s),
                    ],
                    line,
                );
                p.line(
                    vec![
                        at(0.7 * s, -1.1 * s),
                        at(1.2 * s, -0.7 * s),
                        at(0.7 * s, -0.3 * s),
                    ],
                    line,
                );
            }
            if matches!(icon, Icon::RepeatOne) {
                p.line_segment([at(0.0, -0.3), at(0.0, 0.35)], line);
            }
        }
        Icon::Mic => {
            let line = Stroke::new((size * 0.11).max(1.3), ink);
            let head = Rect::from_center_size(c - Vec2::new(0.0, h * 0.4), Vec2::new(h, h * 1.4));
            p.rect_filled(head, h * 0.5, ink);
            let arc = (0..=10).map(|k| {
                let a = k as f32 / 10.0 * std::f32::consts::PI;
                c + Vec2::new(a.cos() * h * 0.95, a.sin() * h * 0.8 - h * 0.1)
            });
            p.line(arc.collect(), line);
            p.vline(c.x, c.y + h * 0.7..=c.y + h * 1.15, line);
            p.hline(c.x - h * 0.5..=c.x + h * 0.5, c.y + h * 1.15, line);
        }
        Icon::Menu => {
            for k in [-1.0, 0.0, 1.0] {
                let y = c.y + k * h * 0.75;
                p.hline(c.x - h..=c.x + h, y, Stroke::new(1.8, ink));
            }
        }
        Icon::Gear => {
            for k in 0..8 {
                let d = Vec2::angled(k as f32 / 8.0 * std::f32::consts::TAU);
                p.line_segment([c + d * h * 0.6, c + d * h * 1.1], Stroke::new(h * 0.42, ink));
            }
            p.circle_stroke(c, h * 0.62, Stroke::new(h * 0.40, ink));
        }
        Icon::Small => {
            let r = Rect::from_center_size(c + Vec2::new(0.0, h * 0.6), Vec2::new(size * 1.1, h * 0.6));
            p.rect_filled(r, 0.0, ink);
        }
        Icon::Large => {
            let r = Rect::from_center_size(c, Vec2::new(size * 1.1, size * 0.9));
            p.rect_stroke(r, 0.0, Stroke::new(1.5, ink), egui::StrokeKind::Inside);
            p.rect_filled(r.with_max_y(r.top() + h * 0.5), 0.0, ink);
        }
        Icon::Close => {
            let d = h * 0.7;
            for s in [1.0, -1.0] {
                p.line_segment(
                    [c + Vec2::new(-d, -d * s), c + Vec2::new(d, d * s)],
                    Stroke::new(1.5, ink),
                );
            }
        }
    }
}

/// Short names for the common controls.
pub trait Controls {
    fn key(&mut self, text: impl Into<String>) -> Response;
    /// One of several choices; the chosen one stays pressed.
    fn pick<T: PartialEq>(&mut self, value: &mut T, this: T, text: impl Into<String>) -> Response;
    /// On or off.
    fn switch(&mut self, value: &mut bool, text: impl Into<String>) -> Response;
}

impl Controls for Ui {
    fn key(&mut self, text: impl Into<String>) -> Response {
        self.add(Key::new(text))
    }

    fn pick<T: PartialEq>(&mut self, value: &mut T, this: T, text: impl Into<String>) -> Response {
        let mut r = self.add(Key::new(text).on(*value == this));
        if r.clicked() && *value != this {
            *value = this;
            r.mark_changed();
        }
        r
    }

    fn switch(&mut self, value: &mut bool, text: impl Into<String>) -> Response {
        let mut r = self.add(Key::new(text).on(*value));
        if r.clicked() {
            *value = !*value;
            r.mark_changed();
        }
        r
    }
}

/// A titled panel with an edge. `right` draws at the right end of the title.
/// Keys at the right of a section's title bar, drawn after the section. `at`
/// is the space it was given.
pub fn title_keys(ui: &mut Ui, at: Rect, keys: impl FnOnce(&mut Ui)) {
    let t = th();
    let (tall, inset) = if t.simple { (34.0, 14.0) } else { (24.0, 8.0) };
    let bar = at.with_max_y(at.top() + tall + 1.0);
    let mut r = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(bar.shrink2(Vec2::new(inset - 4.0, 2.0)))
            .layout(egui::Layout::right_to_left(egui::Align::Center)),
    );
    r.spacing_mut().interact_size.y = if t.simple { 24.0 } else { 18.0 };
    keys(&mut r);
}

pub fn section<R>(
    ui: &mut Ui,
    title: &str,
    right: impl FnOnce(&mut Ui),
    body: impl FnOnce(&mut Ui) -> R,
) -> R {
    let t = th();
    let edge = if t.simple { 0.0 } else { 1.0 };
    egui::Frame::new()
        .fill(t.over(t.panel))
        .stroke(Stroke::new(edge, t.edge))
        .corner_radius(t.corner)
        .show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            let size = Vec2::new(ui.available_width(), if t.simple { 34.0 } else { 24.0 });
            let (bar, _) = ui.allocate_exact_size(size, Sense::hover());
            let p = ui.painter();
            if t.bevel && !t.simple {
                let x = bar.left() + 2.0..=bar.right() - 2.0;
                p.hline(x, bar.top() + 0.5, Stroke::new(1.0, shade(t.panel, 0.1)));
            }
            p.hline(bar.x_range(), bar.bottom(), Stroke::new(edge, t.edge));
            let (inset, size) = if t.simple { (14.0, 16.0) } else { (8.0, 12.0) };
            p.text(
                bar.left_center() + Vec2::new(inset, 0.0),
                Align2::LEFT_CENTER,
                title,
                FontId::proportional(size),
                t.weak,
            );
            let mut r = ui.new_child(
                egui::UiBuilder::new()
                    .max_rect(bar.shrink2(Vec2::new(inset - 4.0, 2.0)))
                    .layout(egui::Layout::right_to_left(egui::Align::Center)),
            );
            r.spacing_mut().interact_size.y = if t.simple { 24.0 } else { 18.0 };
            right(&mut r);
            ui.reset_style();
            egui::Frame::new()
                .inner_margin(if t.simple {
                    egui::Margin {
                        left: 14,
                        right: 14,
                        top: 2,
                        bottom: 14,
                    }
                } else {
                    egui::Margin::same(8)
                })
                .show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    body(ui)
                })
                .inner
        })
        .inner
}

/// A sunken display.
pub fn well<R>(ui: &mut Ui, body: impl FnOnce(&mut Ui) -> R) -> R {
    let t = th();
    egui::Frame::new()
        .fill(t.well)
        .stroke(Stroke::new(1.0, t.edge))
        .corner_radius(t.corner)
        .inner_margin(egui::Margin::symmetric(8, 3))
        .show(ui, body)
        .inner
}
