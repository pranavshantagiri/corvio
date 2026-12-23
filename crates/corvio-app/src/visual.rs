//! What moves in the header while a song plays: bars, a wave, or the record
//! itself, which can be turned by hand.

use corvio_core::audio::buffer::AudioBuffer;
use corvio_core::dsp::spectrum::Spectrum;
use egui::{Color32, Pos2, Rect, Sense, Shape, Stroke, TextureId, Ui, Vec2};

use crate::theme::{shade, th};

/// The choices, in the order a click goes through them.
pub const KINDS: [&str; 4] = ["Bars", "Wave", "Record", "Off"];
/// Seconds for one turn at 33 and a third.
const TURN: f64 = 1.8;
const BARS: usize = 24;

#[derive(Default)]
pub struct Visual {
    spectrum: Option<Spectrum>,
    level: [f32; BARS],
    /// Markers that fall slowly from the top of each bar.
    top: [f32; BARS],
}

pub enum Hand {
    /// Clicked: show the next kind.
    Next,
    /// The record is being turned: move the song by this many seconds.
    Turn(f64),
}

pub struct Show<'a> {
    pub kind: &'a str,
    pub sound: &'a AudioBuffer,
    pub pos: f64,
    pub playing: bool,
    pub cover: Option<TextureId>,
    /// The song may be moved by hand.
    pub free: bool,
}

impl Visual {
    pub fn paint(&mut self, ui: &mut Ui, rect: Rect, s: &Show) -> Option<Hand> {
        let r = ui.interact(rect, ui.id().with("visual"), Sense::click_and_drag());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Visual"));
        let r = r.on_hover_text("Click to change");
        let p = ui.painter().with_clip_rect(rect);
        match s.kind {
            "Bars" => self.bars(&p, rect, s),
            "Wave" => wave(&p, rect, s),
            "Record" => {
                let c = rect.center();
                record(&p, c, rect.height() * 0.5, s);
                if s.free {
                    if r.hovered() {
                        ui.ctx().set_cursor_icon(egui::CursorIcon::Grab);
                    }
                    if let (true, Some(now)) = (r.dragged(), r.interact_pointer_pos()) {
                        let (a, b) = (now - r.drag_delta() - c, now - c);
                        // Near the middle a small move would be half a turn.
                        if a.length() > 6.0 && b.length() > 6.0 {
                            let by = (a.x * b.y - a.y * b.x).atan2(a.dot(b)) as f64;
                            return Some(Hand::Turn(by / std::f64::consts::TAU * TURN));
                        }
                        return Some(Hand::Turn(0.0));
                    }
                }
            }
            _ => {}
        }
        r.clicked().then_some(Hand::Next)
    }

    fn bars(&mut self, p: &egui::Painter, rect: Rect, s: &Show) {
        let mut now = [0.0; BARS];
        if s.playing {
            let sp = self.spectrum.get_or_insert_with(Spectrum::default);
            sp.bands(s.sound, s.pos, &mut now);
        }
        let dt = p.ctx().input(|i| i.stable_dt).min(0.1);
        let t = th();
        let step = rect.width() / BARS as f32;
        for (k, n) in now.into_iter().enumerate() {
            self.level[k] = n.max(self.level[k] - 2.2 * dt);
            self.top[k] = self.level[k].max(self.top[k] - 0.5 * dt);
            let x = rect.left() + k as f32 * step;
            let y = |v: f32| rect.bottom() - 2.0 - v * (rect.height() - 6.0);
            let bar = |a: f32, b: f32| Rect::from_x_y_ranges(x + 1.0..=x + step - 1.0, a..=b);
            p.rect_filled(bar(y(self.level[k]), rect.bottom()), 1.0, t.song);
            let cap = y(self.top[k]) - 3.0;
            p.rect_filled(bar(cap, cap + 2.0), 0.0, t.text.gamma_multiply(0.6));
        }
    }

    /// Still falling after the song stopped?
    pub fn settling(&self) -> bool {
        self.top.iter().any(|x| *x > 0.0)
    }
}

fn wave(p: &egui::Painter, rect: Rect, s: &Show) {
    let t = th();
    let mid = rect.center().y;
    if !s.playing {
        p.hline(rect.x_range(), mid, Stroke::new(1.5, t.weak));
        return;
    }
    let sr = s.sound.sample_rate as f64;
    let at = (s.pos * sr) as isize;
    let x = |i: isize| s.sound.get(0, i);
    // Start where the wave rises through zero, so it stands still.
    let from = (at..at + 1200)
        .find(|&i| x(i) <= 0.0 && x(i + 1) > 0.0)
        .unwrap_or(at);
    let n = rect.width() as isize / 2;
    let line = (0..n).map(|k| {
        let v = x(from + k * 6).clamp(-1.0, 1.0);
        Pos2::new(rect.left() + k as f32 * 2.0, mid - v * rect.height() * 0.48)
    });
    p.add(Shape::line(line.collect(), Stroke::new(1.5, t.song)));
}

fn record(p: &egui::Painter, c: Pos2, radius: f32, s: &Show) {
    let t = th();
    let r = radius - 1.0;
    let black = shade(t.well, -0.4);
    p.circle(c, r, black, Stroke::new(1.0, t.edge));
    for k in 1..6 {
        let ring = r * (0.45 + 0.09 * k as f32);
        p.circle_stroke(c, ring, Stroke::new(0.6, t.text.gamma_multiply(0.10)));
    }
    let angle = (s.pos / TURN).fract() as f32 * std::f32::consts::TAU;
    // Light on the grooves turns a little with it, as on a warped record.
    for side in [0.0, std::f32::consts::PI] {
        let a = side + 0.6 + 0.12 * angle.sin();
        let fan = |d: f32, r: f32| c + Vec2::angled(a + d) * r;
        let shine = vec![
            fan(-0.16, r),
            fan(0.16, r),
            fan(0.16, r * 0.42),
            fan(-0.16, r * 0.42),
        ];
        let light = t.text.gamma_multiply(0.07);
        p.add(Shape::convex_polygon(shine, light, Stroke::NONE));
    }
    // The label: the cover, cut round and turned.
    let label = r * 0.42;
    let mut m = match s.cover {
        Some(id) => egui::Mesh::with_texture(id),
        None => egui::Mesh::default(),
    };
    let tint = if s.cover.is_some() {
        Color32::WHITE
    } else {
        t.song
    };
    let mut corner = |at: Vec2| {
        let uv = Pos2::new(0.5, 0.5) + at * 0.5;
        m.vertices.push(egui::epaint::Vertex {
            pos: c + egui::emath::Rot2::from_angle(angle) * at * label,
            uv: if s.cover.is_some() {
                uv
            } else {
                egui::epaint::WHITE_UV
            },
            color: tint,
        });
    };
    corner(Vec2::ZERO);
    const N: u32 = 40;
    for k in 0..N {
        corner(Vec2::angled(k as f32 / N as f32 * std::f32::consts::TAU));
    }
    for k in 0..N {
        m.add_triangle(0, 1 + k, 1 + (k + 1) % N);
    }
    p.add(m);
    if s.cover.is_none() {
        // A mark on the plain label, or it would not be seen to turn.
        let d = Vec2::angled(angle);
        p.line_segment(
            [c + d * label * 0.45, c + d * label * 0.9],
            Stroke::new(2.0, black),
        );
    }
    p.circle_filled(c, r * 0.05, t.panel);
}
