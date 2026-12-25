//! The deck's parts: knobs, faders, lit displays, level ladders, covers that
//! lean towards the mouse. Everything is drawn from the theme's colours and
//! moves only when it is touched.

use egui::{
    epaint::{Vertex, WHITE_UV},
    pos2, vec2, Align2, Color32, CursorIcon, FontId, Id, Mesh, Painter, Pos2, Rect, Response,
    Sense, Shape, Stroke, TextureId, Ui, Vec2, WidgetInfo, WidgetType,
};

use crate::controls::{symbol, Icon};
use crate::theme::{on, shade, th};

const TAU: f32 = std::f32::consts::TAU;

fn flat(pos: Pos2, color: Color32) -> Vertex {
    Vertex {
        pos,
        uv: WHITE_UV,
        color,
    }
}

/// A rectangle that goes from one colour to another, downwards.
pub fn fade(p: &Painter, r: Rect, top: Color32, bottom: Color32) {
    let mut m = Mesh::default();
    m.vertices.extend([
        flat(r.left_top(), top),
        flat(r.right_top(), top),
        flat(r.left_bottom(), bottom),
        flat(r.right_bottom(), bottom),
    ]);
    m.add_triangle(0, 1, 2);
    m.add_triangle(1, 2, 3);
    p.add(m);
}

/// A disc lit from the upper left.
fn dome(p: &Painter, c: Pos2, r: f32, face: Color32) {
    const N: u32 = 36;
    let mut m = Mesh::default();
    m.vertices
        .push(flat(c - Vec2::splat(r * 0.25), shade(face, 0.16)));
    for k in 0..N {
        let d = Vec2::angled(k as f32 / N as f32 * TAU);
        let light = d.dot(vec2(-0.6, -0.8));
        m.vertices.push(flat(c + d * r, shade(face, light * 0.30)));
        m.add_triangle(0, 1 + k, 1 + (k + 1) % N);
    }
    p.add(m);
}

/// Text that shines a little, as in a lit display.
pub fn glow(p: &Painter, at: Pos2, align: Align2, text: &str, size: f32, color: Color32) -> Rect {
    let font = FontId::proportional(size);
    if !th().is_light() {
        let soft = color.gamma_multiply(0.10);
        for k in 0..6 {
            let d = Vec2::angled(k as f32 / 6.0 * TAU) * (1.0 + size * 0.05);
            p.text(at + d, align, text, font.clone(), soft);
        }
    }
    p.text(at, align, text, font, color)
}

/// The glass of a display: dark, with a sheen and marked corners.
pub fn glass(p: &Painter, r: Rect) {
    let t = th();
    p.rect_filled(r, t.corner, t.edge);
    let inner = r.shrink(1.0);
    p.rect_filled(inner, t.corner.saturating_sub(1), t.well);
    if t.simple {
        return;
    }
    let sheen = inner.shrink(1.0).with_max_y(inner.center().y);
    let c = t.text.gamma_multiply(0.045);
    fade(p, sheen, c, Color32::TRANSPARENT);
    let line = Stroke::new(1.0, t.weak.gamma_multiply(0.55));
    let (a, len) = (inner.shrink(4.0), 9.0f32.min(inner.height() * 0.2));
    for (at, x, y) in [
        (a.left_top(), 1.0, 1.0),
        (a.right_top(), -1.0, 1.0),
        (a.left_bottom(), 1.0, -1.0),
        (a.right_bottom(), -1.0, -1.0),
    ] {
        p.line_segment([at, at + vec2(x * len, 0.0)], line);
        p.line_segment([at, at + vec2(0.0, y * len)], line);
    }
}

/// Change a value by dragging, by the wheel, or back with a double-click.
fn turn(ui: &Ui, r: &mut Response, v: &mut f64, (from, to): (f64, f64), step: f64, home: f64) {
    if r.hovered() || r.dragged() {
        ui.ctx().set_cursor_icon(CursorIcon::ResizeVertical);
    }
    let old = *v;
    // The whole way is 160 points, finer with Shift. What is held is kept
    // unrounded, or small moves would be lost.
    let held = r.id.with("held");
    if r.drag_started() {
        ui.data_mut(|d| d.insert_temp(held, *v));
    }
    if r.dragged() {
        let d = r.drag_delta();
        let fine = if ui.input(|i| i.modifiers.shift) {
            0.2
        } else {
            1.0
        };
        let by = (d.x - d.y) as f64 / 160.0 * (to - from) * fine;
        let raw = ui.data(|d| d.get_temp::<f64>(held)).unwrap_or(*v) + by;
        let raw = raw.clamp(from, to);
        ui.data_mut(|d| d.insert_temp(held, raw));
        *v = (raw / step).round() * step;
    } else if r.hovered() {
        let y = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
        let moved = ui.data(|d| d.get_temp::<f32>(held.with(0))).unwrap_or(0.0) + y;
        let ticks = (moved / 20.0).trunc();
        ui.data_mut(|d| d.insert_temp(held.with(0), moved - ticks * 20.0));
        *v = ((*v / step).round() + ticks as f64) * step;
    }
    if r.has_focus() {
        let by = ui.input(|i| {
            i.num_presses(egui::Key::ArrowUp) as f64 - i.num_presses(egui::Key::ArrowDown) as f64
        });
        *v += by * step;
    }
    if r.double_clicked() {
        *v = home;
    }
    *v = v.clamp(from, to);
    if *v != old {
        r.mark_changed();
    }
}

/// What a knob or fader stands for.
pub struct Dial<'a> {
    pub name: &'a str,
    /// The value in words, shown below it.
    pub shown: &'a str,
    pub range: (f64, f64),
    pub step: f64,
    /// Where a double-click puts it.
    pub home: f64,
    /// Where its row of lamps begins.
    pub from: f64,
}

/// A knob in a ring of lamps. `size` is its width.
pub fn knob(ui: &mut Ui, v: &mut f64, d: &Dial, size: f32) -> Response {
    let t = th();
    let sense = Sense::click_and_drag();
    let (rect, mut r) = ui.allocate_exact_size(vec2(size, size + 30.0), sense);
    if ui.is_enabled() {
        turn(ui, &mut r, v, d.range, d.step, d.home);
    }
    r.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *v, d.name));
    let p = ui.painter();
    let c = rect.center_top() + vec2(0.0, size * 0.5 + 1.0);
    let part = |v: f64| ((v - d.range.0) / (d.range.1 - d.range.0)) as f32;
    let angle = |f: f32| (0.375 + 0.75 * f) * TAU;
    let (now, from) = (part(*v), part(d.from));
    const LAMPS: usize = 21;
    for k in 0..LAMPS {
        let f = k as f32 / (LAMPS - 1) as f32;
        // There is always one lit, or it would look switched off.
        let (a, b) = (now.min(from) - 0.026, now.max(from) + 0.026);
        let lit = f >= a && f <= b;
        let dir = Vec2::angled(angle(f));
        let ink = if lit {
            t.song
        } else {
            t.weak.gamma_multiply(0.3)
        };
        let (a, b) = (size * 0.42, size * 0.49);
        p.line_segment([c + dir * a, c + dir * b], Stroke::new(2.0, ink));
    }
    let round = size * 0.34;
    p.circle_filled(
        c + vec2(0.0, size * 0.045),
        round,
        t.edge.gamma_multiply(0.8),
    );
    let near = r.hovered() || r.dragged();
    let face = shade(t.key, if near { 0.10 } else { 0.0 });
    dome(p, c, round, shade(face, -0.12));
    dome(p, c, round * 0.80, face);
    let dir = Vec2::angled(angle(now));
    let mark = Stroke::new(2.5, if near { t.song } else { t.lit });
    p.line_segment([c + dir * round * 0.35, c + dir * round * 0.88], mark);
    let below = pos2(c.x, rect.top() + size + 2.0);
    let small = FontId::proportional(11.0);
    p.text(below, Align2::CENTER_TOP, d.name, small.clone(), t.weak);
    let at = below + vec2(0.0, 14.0);
    p.text(at, Align2::CENTER_TOP, d.shown, small, t.text);
    if r.has_focus() {
        p.circle_stroke(c, size * 0.5, Stroke::new(1.0, t.lit));
    }
    r
}

/// An upright fader. Its value is written on top, its name below.
pub fn fader(ui: &mut Ui, v: &mut f64, d: &Dial, size: Vec2) -> Response {
    let t = th();
    let (rect, mut r) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let way = rect.shrink2(vec2(0.0, 24.0));
    let part = ((*v - d.range.0) / (d.range.1 - d.range.0)) as f32;
    let y = way.bottom() - part * way.height();
    if ui.is_enabled() {
        turn(ui, &mut r, v, d.range, d.step, d.home);
        // It follows the hand exactly, unlike a knob.
        if let Some(at) = r.interact_pointer_pos().filter(|_| r.dragged()) {
            let f = ((way.bottom() - at.y) / way.height()).clamp(0.0, 1.0) as f64;
            let to = d.range.0 + f * (d.range.1 - d.range.0);
            *v = ((to / d.step).round() * d.step).clamp(d.range.0, d.range.1);
            r.mark_changed();
        }
    }
    r.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *v, d.name));
    let p = ui.painter();
    let x = rect.center().x;
    let home = ((d.home - d.range.0) / (d.range.1 - d.range.0)) as f32;
    for k in 0..=8 {
        let y = way.top() + way.height() * k as f32 / 8.0;
        let main = (1.0 - k as f32 / 8.0 - home).abs() < 0.01;
        let (half, dim) = if main { (11.0, 0.8) } else { (7.0, 0.3) };
        let line = Stroke::new(1.0, t.weak.gamma_multiply(dim));
        p.hline(x - half..=x + half, y, line);
    }
    let slot = Rect::from_center_size(way.center(), vec2(4.0, way.height() + 8.0));
    p.rect_filled(slot.expand(1.0), 2.0, t.edge);
    p.rect_filled(slot, 2.0, t.well);
    let rest = way.bottom() - home * way.height();
    let lit = Rect::from_x_y_ranges(slot.x_range(), y.min(rest)..=y.max(rest));
    p.rect_filled(lit, 0.0, t.song);
    let cap = Rect::from_center_size(pos2(x, y), vec2(rect.width().min(26.0) - 2.0, 15.0));
    p.rect_filled(cap.expand(1.0).translate(vec2(0.0, 2.0)), 3.0, t.edge);
    let near = r.hovered() || r.dragged();
    let face = shade(t.key, if near { 0.18 } else { 0.08 });
    let (a, b) = cap.split_top_bottom_at_fraction(0.5);
    fade(p, a, shade(face, 0.18), shade(face, -0.25));
    fade(p, b, shade(face, 0.05), shade(face, -0.40));
    let mark = if near { t.song } else { t.lit };
    p.hline(cap.x_range(), y, Stroke::new(1.5, mark));
    let small = FontId::proportional(11.0);
    let c = Align2::CENTER_CENTER;
    p.text(pos2(x, rect.top() + 6.0), c, d.shown, small.clone(), t.text);
    p.text(pos2(x, rect.bottom() - 6.0), c, d.name, small, t.weak);
    if r.has_focus() {
        p.rect_stroke(rect, 2.0, Stroke::new(1.0, t.lit), egui::StrokeKind::Inside);
    }
    r
}

/// A value on a row of lamps, to drag along.
pub fn bar(ui: &mut Ui, v: &mut f64, d: &Dial, size: Vec2) -> Response {
    let t = th();
    let (rect, mut r) = ui.allocate_exact_size(size, Sense::click_and_drag());
    if ui.is_enabled() {
        let old = *v;
        if let Some(at) = r.interact_pointer_pos() {
            let f = ((at.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64;
            let to = d.range.0 + f * (d.range.1 - d.range.0);
            *v = (to / d.step).round() * d.step;
        }
        if r.has_focus() {
            let n = |k| ui.input(|i| i.num_presses(k)) as f64;
            *v += (n(egui::Key::ArrowRight) - n(egui::Key::ArrowLeft)) * d.step;
        }
        *v = v.clamp(d.range.0, d.range.1);
        if *v != old {
            r.mark_changed();
        }
    }
    r.widget_info(|| WidgetInfo::slider(ui.is_enabled(), *v, d.name));
    let part = ((*v - d.range.0) / (d.range.1 - d.range.0)) as f32;
    let near = r.hovered() || r.dragged() || r.has_focus();
    let p = ui.painter();
    p.rect_filled(rect, t.corner.min(6), t.edge);
    p.rect_filled(rect.shrink(1.0), t.corner.min(5), t.well);
    let inner = rect.shrink2(vec2(5.0, 5.0));
    let n = (inner.width() / 7.0) as usize;
    for k in 0..n {
        let x = inner.left() + k as f32 * inner.width() / n as f32;
        let lamp = Rect::from_min_size(pos2(x, inner.top()), vec2(4.5, inner.height()));
        let on = (k as f32 + 0.5) / n as f32 <= part;
        let c = if on {
            t.song
        } else {
            t.weak.gamma_multiply(0.2)
        };
        p.rect_filled(lamp, 1.0, c);
    }
    let x = inner.left() + part * inner.width();
    let grip = Rect::from_center_size(pos2(x, rect.center().y), vec2(7.0, rect.height() + 4.0));
    let grip = grip.translate(vec2((3.5 - part * 7.0).clamp(-3.5, 3.5), 0.0));
    p.rect_filled(grip.expand(1.0), 2.0, t.edge);
    p.rect_filled(grip, 2.0, if near { t.lit } else { shade(t.key, 0.45) });
    r
}

/// A switch that slides over, with a lamp.
pub fn rocker(ui: &mut Ui, on: &mut bool, name: &str) -> Response {
    let t = th();
    let (rect, mut r) = ui.allocate_exact_size(vec2(54.0, 24.0), Sense::click());
    if r.clicked() {
        *on = !*on;
        r.mark_changed();
    }
    r.widget_info(|| WidgetInfo::selected(WidgetType::Checkbox, ui.is_enabled(), *on, name));
    let way = ui.ctx().animate_bool_with_time(r.id, *on, 0.10);
    let near = r.hovered() || r.has_focus();
    let p = ui.painter();
    let round = if t.simple { 12 } else { 3 };
    p.rect_filled(rect, round, t.edge);
    let back = if *on {
        t.you.gamma_multiply(0.45)
    } else {
        t.well
    };
    p.rect_filled(rect.shrink(1.0), round, back);
    let grip = Rect::from_min_size(rect.min + vec2(2.0 + way * 24.0, 2.0), vec2(26.0, 20.0));
    let face = shade(t.key, if near { 0.30 } else { 0.18 });
    p.rect_filled(grip, round.min(10), face);
    let lamp = if *on {
        t.you
    } else {
        t.weak.gamma_multiply(0.4)
    };
    p.circle_filled(grip.center(), 3.5, lamp);
    r
}

/// A ladder of lamps, from left to right.
pub fn ladder(p: &Painter, r: Rect, level: f32) {
    let t = th();
    let n = (r.width() / 7.0).floor().max(1.0) as usize;
    for k in 0..n {
        let f = k as f32 / n as f32;
        let color = match f {
            f if f > 0.88 => t.miss,
            f if f > 0.70 => t.song,
            _ => t.you,
        };
        let on = f < level;
        let color = color.gamma_multiply(if on { 1.0 } else { 0.14 });
        let x = r.left() + k as f32 * 7.0;
        let lamp = Rect::from_min_size(pos2(x, r.top()), vec2(5.0, r.height()));
        p.rect_filled(lamp, 1.0, color);
    }
}

/// A name in a flat bar. Only light tells which is chosen.
pub struct Tab<'a> {
    pub name: &'a str,
    pub icon: Option<Icon>,
    pub on: bool,
    /// Stands out in this colour.
    pub color: Option<Color32>,
    pub size: f32,
    pub tall: f32,
}

pub fn tab(ui: &mut Ui, tab: &Tab) -> Response {
    let t = th();
    let ink = match (tab.color, tab.on) {
        (Some(c), _) => c,
        (_, true) => t.lit,
        _ => t.weak,
    };
    let font = FontId::proportional(tab.size);
    let g = ui.painter().layout_no_wrap(tab.name.to_owned(), font, ink);
    let sign = if tab.icon.is_some() { tab.size } else { 0.0 };
    let gap = if tab.icon.is_some() && !tab.name.is_empty() {
        8.0
    } else {
        0.0
    };
    let pad = tab.size * 0.95;
    let wide = g.size().x + sign + gap + 2.0 * pad;
    let (rect, r) = ui.allocate_exact_size(vec2(wide, tab.tall), Sense::click());
    r.widget_info(|| WidgetInfo::selected(WidgetType::Button, ui.is_enabled(), tab.on, tab.name));
    let p = ui.painter();
    let near = r.hovered() || r.has_focus();
    let ink = if near && tab.color.is_none() {
        t.text
    } else {
        ink
    };
    if let Some(c) = tab.color {
        let by = match (tab.on, near) {
            (true, _) => 0.26,
            (_, true) => 0.20,
            _ => 0.11,
        };
        fade(p, rect, Color32::TRANSPARENT, c.gamma_multiply(by));
    } else if near || tab.on {
        let by = if tab.on { 0.10 } else { 0.06 };
        fade(p, rect, Color32::TRANSPARENT, t.lit.gamma_multiply(by));
    }
    let down = if r.is_pointer_button_down_on() {
        1.0
    } else {
        0.0
    };
    let mid = rect.center().y + down;
    let mut x = rect.left() + pad;
    if let Some(i) = tab.icon {
        symbol(ui, i, pos2(x + sign * 0.5, mid), sign * 0.8, ink);
        x += sign + gap;
    }
    // By its capitals, not by its line.
    let up = g.size().y * 0.5;
    p.galley_with_override_text_color(pos2(x, mid - up), g, ink);
    if tab.on {
        let line = rect
            .with_min_y(rect.bottom() - 2.0)
            .shrink2(vec2(pad * 0.6, 0.0));
        p.rect_filled(line, 1.0, tab.color.unwrap_or(t.song));
        let light = line.expand2(vec2(0.0, 5.0)).with_max_y(line.top());
        let c = tab.color.unwrap_or(t.song).gamma_multiply(0.22);
        fade(p, light, Color32::TRANSPARENT, c);
    }
    r
}

/// The thin line between two names of a flat bar.
pub fn divider(ui: &mut Ui, tall: f32) {
    let (r, _) = ui.allocate_exact_size(vec2(1.0, tall), Sense::hover());
    let y = r.center().y - tall * 0.24..=r.center().y + tall * 0.24;
    let c = th().weak.gamma_multiply(0.35);
    ui.painter().vline(r.center().x, y, Stroke::new(1.0, c));
}

/// A large round key with a symbol, for the one thing a screen is for.
pub fn round_key(ui: &mut Ui, icon: Icon, name: &str, size: f32, fill: Color32) -> Response {
    let (rect, r) = ui.allocate_exact_size(Vec2::splat(size), Sense::click());
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), name));
    let t = th();
    let p = ui.painter();
    let c = rect.center();
    let down = r.is_pointer_button_down_on();
    let near = r.hovered() || r.has_focus();
    if near {
        p.circle_filled(c, size * 0.5, fill.gamma_multiply(0.25));
    }
    let round = size * 0.44;
    p.circle_filled(c + vec2(0.0, 2.5), round, t.edge);
    let c = c + vec2(0.0, if down { 1.5 } else { 0.0 });
    let face = shade(fill, if down { -0.2 } else { 0.0 });
    dome(p, c, round, shade(face, -0.18));
    dome(p, c, round * 0.86, face);
    symbol(ui, icon, c, size * 0.32, on(fill));
    r.on_hover_text(name)
}

/// How far something leans towards the mouse, -1 to 1 each way.
pub fn lean(ui: &Ui, id: Id, r: &Response) -> Vec2 {
    let to = match r.hover_pos().filter(|_| r.hovered()) {
        Some(p) => {
            let d = (p - r.rect.center()) / (r.rect.size() * 0.5);
            d.clamp(Vec2::splat(-1.0), Vec2::splat(1.0))
        }
        None => Vec2::ZERO,
    };
    let near = |k: &str, v: f32| ui.ctx().animate_value_with_time(id.with(k), v, 0.12);
    vec2(near("x", to.x), near("y", to.y))
}

/// A flat picture or colour, leaning in space. Gives where its corners are.
pub fn plate(
    p: &Painter,
    r: Rect,
    lean: Vec2,
    face: Result<(TextureId, Rect), Color32>,
) -> [Pos2; 4] {
    const N: u32 = 8;
    let (sx, cx) = (lean.x * 0.30).sin_cos();
    let (sy, cy) = (-lean.y * 0.30).sin_cos();
    let far = r.width().max(r.height()) * 2.4;
    let c = r.center();
    let place = |u: f32, v: f32| {
        let (x, y) = ((u - 0.5) * r.width(), (v - 0.5) * r.height());
        let z = x * sx;
        let (x, y, z) = (x * cx, y * cy - z * sy, y * sy + z * cy);
        // Nearer is larger. The side the mouse is on goes down.
        let near = far / (far + z);
        c + vec2(x, y) * near
    };
    let (id, uv) = match face {
        Ok(x) => x,
        Err(_) => (TextureId::default(), Rect::from_min_max(WHITE_UV, WHITE_UV)),
    };
    let mut m = Mesh::with_texture(id);
    for j in 0..=N {
        for i in 0..=N {
            let (u, v) = (i as f32 / N as f32, j as f32 / N as f32);
            // A light above it slides over the face as it leans.
            let shine = ((u - 0.5) * lean.x + (v - 0.5) * lean.y) * -0.5;
            let base = face.err().unwrap_or(Color32::WHITE);
            let color = shade(base, (-0.06 * lean.length() + shine).clamp(-0.5, 0.0));
            m.vertices.push(Vertex {
                pos: place(u, v),
                uv: uv.min + uv.size() * vec2(u, v),
                color,
            });
        }
    }
    for j in 0..N {
        for i in 0..N {
            let a = j * (N + 1) + i;
            m.add_triangle(a, a + 1, a + N + 1);
            m.add_triangle(a + 1, a + N + 1, a + N + 2);
        }
    }
    p.add(m);
    [
        place(0.0, 0.0),
        place(1.0, 0.0),
        place(1.0, 1.0),
        place(0.0, 1.0),
    ]
}

/// An outline around the corners a plate has.
pub fn outline(p: &Painter, corners: [Pos2; 4], line: Stroke) {
    p.add(Shape::closed_line(corners.to_vec(), line));
}
