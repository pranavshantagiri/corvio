//! Custom-painted widgets: waveform overview, pitch-contour plot and the
//! coach's lane.

use corvio_core::practice::coach::{note_name, WordTick};
use corvio_core::practice::take::{self, Note, Point};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

/// The song: its melody, its words, its playhead. A crow's beak.
pub const SONG: Color32 = Color32::from_rgb(242, 184, 75);
/// You: your pitch, your takes, the button that records you. A crow's sheen.
pub const YOU: Color32 = Color32::from_rgb(79, 209, 181);
pub const MISS: Color32 = Color32::from_rgb(240, 127, 106);
pub const BACK: Color32 = Color32::from_rgb(29, 36, 51);
pub const PANEL: Color32 = Color32::from_rgb(39, 48, 67);
pub const RAISED: Color32 = Color32::from_rgb(55, 67, 93);
const DEEP: Color32 = Color32::from_rgb(21, 27, 39);
pub const ACCENT: Color32 = SONG;
pub const SELECT: Color32 = Color32::from_rgb(124, 150, 205);

pub fn lyric_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("lyrics".into()))
}

pub fn theme(ctx: &egui::Context) {
    use egui::{FontId, TextStyle, Visuals};
    let mut v = Visuals::dark();
    v.panel_fill = BACK;
    v.window_fill = PANEL;
    v.extreme_bg_color = DEEP;
    v.faint_bg_color = Color32::from_white_alpha(5);
    v.override_text_color = None;
    v.selection.bg_fill = Color32::from_rgb(70, 88, 130);
    v.selection.stroke = Stroke::new(1.0, Color32::WHITE);
    let text = Color32::from_rgb(232, 236, 243);
    v.widgets.noninteractive.fg_stroke.color = text;
    // egui mixes text halfway to this for secondary text.
    v.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(66, 82, 114);
    v.widgets.noninteractive.bg_stroke.color = RAISED;
    v.widgets.inactive.fg_stroke.color = text;
    v.widgets.inactive.weak_bg_fill = RAISED;
    v.widgets.inactive.bg_fill = RAISED;
    v.widgets.hovered.weak_bg_fill = Color32::from_rgb(72, 86, 117);
    v.widgets.hovered.bg_fill = Color32::from_rgb(72, 86, 117);
    v.widgets.active.weak_bg_fill = Color32::from_rgb(86, 102, 137);
    v.slider_trailing_fill = true;
    ctx.set_theme(egui::Theme::Dark);
    ctx.set_visuals(v);
    ctx.style_mut(|s| {
        for (style, size) in [
            (TextStyle::Body, 15.0),
            (TextStyle::Button, 15.0),
            (TextStyle::Small, 13.0),
            (TextStyle::Heading, 24.0),
        ] {
            s.text_styles.insert(style, FontId::proportional(size));
        }
        s.spacing.interact_size.y = 30.0;
        s.spacing.icon_width = 18.0;
        s.spacing.button_padding = Vec2::new(10.0, 6.0);
        s.spacing.item_spacing = Vec2::new(8.0, 6.0);
        for w in [
            &mut s.visuals.widgets.inactive,
            &mut s.visuals.widgets.hovered,
            &mut s.visuals.widgets.active,
        ] {
            w.corner_radius = 5.into();
        }
    });
}

/// The one filled button on a screen: what you most likely want next.
pub fn main_button(text: &str, fill: Color32) -> egui::Button<'static> {
    let text = egui::RichText::new(text).size(16.0).color(DEEP);
    egui::Button::new(text).fill(fill).corner_radius(20.0)
}

pub fn fmt_clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub struct Melody<'a> {
    pub notes: &'a [Note],
    pub words: &'a [WordTick],
    /// Your pitch over song time.
    pub trace: &'a [Point],
    /// Semitones the song is transposed by.
    pub key: i32,
    pub pos: f64,
    /// Your pitch right now.
    pub live: Option<f32>,
    /// Shown when there are no notes.
    pub empty: &'a str,
}

/// The melody scrolling past a fixed line, with your voice drawn over it.
pub fn melody(ui: &mut Ui, m: &Melody, size: Vec2) {
    const BEFORE: f64 = 2.2;
    const AFTER: f64 = 5.0;
    const WORDS: f32 = 34.0;
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, 8.0, DEEP);
    let painter = painter.with_clip_rect(rect);
    let weak = ui.visuals().weak_text_color();
    let small = egui::FontId::proportional(13.0);
    let (t0, t1) = (m.pos - BEFORE, m.pos + AFTER);
    let x_of = |t: f64| rect.left() + ((t - t0) / (t1 - t0)) as f32 * rect.width();

    let lo = m.notes.iter().map(|n| n.midi).min().unwrap_or(57) + m.key - 3;
    let hi = (m.notes.iter().map(|n| n.midi).max().unwrap_or(69) + m.key + 3).max(lo + 12);
    let (top, bottom) = (rect.top() + 12.0, rect.bottom() - WORDS);
    let step = (bottom - top) / (hi - lo) as f32;
    let y_of = |midi: f32| bottom - (midi - lo as f32) * step;

    // A line for each natural C and G is enough to read height by.
    for n in lo..=hi {
        if matches!(n.rem_euclid(12), 0 | 7) {
            let y = y_of(n as f32);
            painter.hline(
                rect.x_range(),
                y,
                Stroke::new(1.0, Color32::from_white_alpha(3)),
            );
            painter.text(
                Pos2::new(rect.left() + 8.0, y),
                egui::Align2::LEFT_BOTTOM,
                note_name(n),
                small.clone(),
                weak.gamma_multiply(0.7),
            );
        }
    }
    if m.notes.is_empty() {
        painter.text(
            rect.center_top() + Vec2::new(0.0, 14.0),
            egui::Align2::CENTER_TOP,
            m.empty,
            egui::FontId::proportional(15.0),
            weak,
        );
    }

    let half = (step * 0.55).clamp(4.0, 9.0);
    let from = m.notes.partition_point(|n| n.end < t0);
    for n in m.notes[from..].iter().take_while(|n| n.start < t1) {
        let y = y_of((n.midi + m.key) as f32);
        let bar = Rect::from_x_y_ranges(
            x_of(n.start)..=x_of(n.end).max(x_of(n.start) + 4.0),
            y - half..=y + half,
        );
        let now = n.start <= m.pos && m.pos < n.end;
        let fill = if now {
            SONG
        } else {
            SONG.gamma_multiply(if n.end < m.pos { 0.35 } else { 0.65 })
        };
        painter.rect_filled(bar, half, fill);
    }

    // Words, each at the moment it is sung.
    let y = rect.bottom() - WORDS * 0.5;
    let mut free = f32::MIN;
    for w in m.words.iter().filter(|w| w.end > t0 - 1.0 && w.start < t1) {
        let color = if w.start <= m.pos && m.pos < w.end {
            SONG
        } else {
            ui.visuals()
                .text_color()
                .gamma_multiply(if w.end <= m.pos { 0.5 } else { 0.9 })
        };
        let g = painter.layout_no_wrap(w.text.clone(), lyric_font(18.0), color);
        let x = x_of(w.start).max(free);
        free = x + g.size().x + 6.0;
        painter.galley(Pos2::new(x, y - g.size().y * 0.5), g, color);
    }

    let px = x_of(m.pos);
    painter.vline(
        px,
        rect.y_range(),
        Stroke::new(1.5, Color32::from_white_alpha(90)),
    );

    // Draw your voice in the octave nearest the tune.
    let place = |t: f64, p: f32| -> f32 {
        let target = take::note_at(m.notes, t, 1.5)
            .map_or((lo + hi) as f32 / 2.0, |n| (n.midi + m.key) as f32);
        take::fold(p, target).clamp(lo as f32, hi as f32)
    };
    let mut last: Option<(f64, Pos2)> = None;
    let from = m.trace.partition_point(|p| p.0 < t0);
    for &(t, p) in m.trace[from..].iter().take_while(|p| p.0 < t1) {
        let at = Pos2::new(x_of(t), y_of(place(t, p)));
        if let Some((lt, lp)) = last {
            if t - lt < 0.09 && (lp.y - at.y).abs() < step * 7.0 {
                painter.line_segment([lp, at], Stroke::new(4.0, YOU));
            }
        }
        last = Some((t, at));
    }
    if let Some(p) = m.live {
        let at = Pos2::new(px, y_of(place(m.pos, p)));
        painter.circle_filled(at, 8.0, YOU);
        let hint = match take::note_at(m.notes, m.pos, 0.05) {
            Some(n) => {
                let target = (n.midi + m.key) as f32;
                match take::fold(p, target) - target {
                    d if d > 0.7 => "a little high",
                    d if d < -0.7 => "a little low",
                    _ => "on the note",
                }
            }
            None => "",
        };
        let label = format!("{}  {hint}", note_name(p.round() as i32));
        painter.text(
            rect.right_top() + Vec2::new(-14.0, 10.0),
            egui::Align2::RIGHT_TOP,
            label,
            egui::FontId::proportional(20.0),
            YOU,
        );
    }
}

/// Waveform with lyric-line spans, selection and playhead.
/// Returns a seek fraction (0..1) when clicked/dragged.
pub fn waveform(
    ui: &mut Ui,
    peaks: &[(f32, f32)],
    duration: f64,
    spans: &[(f64, f64)],
    selected: Option<usize>,
    playhead_secs: f64,
    height: f32,
) -> Option<f64> {
    let width = ui.available_width();
    let (resp, painter) = ui.allocate_painter(Vec2::new(width, height), Sense::click_and_drag());
    let rect = resp.rect;
    painter.rect_filled(rect, 8.0, ui.visuals().extreme_bg_color);
    if peaks.is_empty() || duration <= 0.0 {
        return None;
    }
    let x_of = |t: f64| rect.left() + (t / duration) as f32 * rect.width();

    for (i, &(s, e)) in spans.iter().enumerate() {
        let fill = if Some(i) == selected {
            SELECT.gamma_multiply(0.35)
        } else if i % 2 == 0 {
            Color32::from_white_alpha(10)
        } else {
            Color32::from_white_alpha(4)
        };
        let r = Rect::from_x_y_ranges(x_of(s)..=x_of(e), rect.y_range());
        painter.rect_filled(r, 0.0, fill);
    }

    let mid = rect.center().y;
    let half = rect.height() * 0.45;
    let cols = rect.width().max(1.0) as usize;
    let color = ui.visuals().text_color().gamma_multiply(0.6);
    for c in 0..cols {
        let b = c * peaks.len() / cols;
        let (lo, hi) = peaks[b.min(peaks.len() - 1)];
        let x = rect.left() + c as f32 + 0.5;
        painter.line_segment(
            [Pos2::new(x, mid - hi * half), Pos2::new(x, mid - lo * half)],
            Stroke::new(1.0, color),
        );
    }

    let px = x_of(playhead_secs);
    painter.line_segment(
        [Pos2::new(px, rect.top()), Pos2::new(px, rect.bottom())],
        Stroke::new(2.0, ACCENT),
    );

    if resp.clicked() || resp.dragged() {
        if let Some(p) = resp.interact_pointer_pos() {
            return Some(((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64);
        }
    }
    None
}

/// Reference vs. user pitch contours (MIDI semitones), each stretched to the
/// full width so the *shape* of the melody can be compared at a glance.
pub fn pitch_plot(ui: &mut Ui, reference: &[Option<f32>], user: &[Option<f32>], size: Vec2) {
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, 8.0, ui.visuals().extreme_bg_color);
    let all: Vec<f32> = reference.iter().chain(user).flatten().copied().collect();
    if all.is_empty() {
        return;
    }
    let lo = all.iter().copied().fold(f32::MAX, f32::min) - 1.0;
    let hi = all.iter().copied().fold(f32::MIN, f32::max) + 1.0;
    let y_of = |st: f32| rect.bottom() - (st - lo) / (hi - lo).max(1.0) * rect.height();

    // Semitone grid every octave-C for orientation.
    let mut c = (lo / 12.0).ceil() * 12.0;
    while c < hi {
        let y = y_of(c);
        painter.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.right(), y)],
            Stroke::new(1.0, Color32::from_white_alpha(20)),
        );
        c += 12.0;
    }

    let draw = |curve: &[Option<f32>], color: Color32, width: f32| {
        let n = curve.len().max(2) as f32;
        let mut prev: Option<Pos2> = None;
        for (i, v) in curve.iter().enumerate() {
            match v {
                Some(st) => {
                    let p = Pos2::new(rect.left() + i as f32 / (n - 1.0) * rect.width(), y_of(*st));
                    if let Some(q) = prev {
                        painter.line_segment([q, p], Stroke::new(width, color));
                    }
                    prev = Some(p);
                }
                None => prev = None,
            }
        }
    };
    draw(reference, SONG, 5.0);
    draw(user, YOU, 3.0);
}

pub fn fmt_time(secs: f64) -> String {
    let s = secs.max(0.0);
    format!("{}:{:04.1}", (s / 60.0) as u32, s % 60.0)
}

/// What the coach's lane shows for the current line.
pub struct Lane<'a> {
    pub words: &'a [WordTick],
    pub start: f64,
    pub end: f64,
    /// Semitones the song is transposed by (note names follow).
    pub transpose: i32,
    /// Hidden when there is nothing playing to follow.
    pub playhead: Option<f64>,
    /// Show the "Sing here" arrow; it turns to "Now" as the playhead passes.
    pub cue: bool,
    /// Draw notes on one level, for steps that ignore the melody.
    pub flat: bool,
}

/// One line of the song up close: each word under its tick, with its note.
pub fn lane(ui: &mut Ui, l: &Lane, size: Vec2) {
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, 8.0, ui.visuals().extreme_bg_color);
    if l.words.is_empty() || l.end <= l.start {
        return;
    }
    let painter = painter.with_clip_rect(rect);
    // Leave room before the line for the lead-in.
    let lead = ((l.end - l.start) * 0.22).clamp(0.6, 2.0);
    let (t0, t1) = (l.start - lead, l.end);
    let x_of = |t: f64| rect.left() + ((t - t0) / (t1 - t0)) as f32 * rect.width();
    let text = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let small = egui::FontId::proportional(12.0);
    let word_font = lyric_font(20.0);
    let (tick_y, word_y) = (rect.bottom() - 34.0, rect.bottom() - 16.0);
    let (top, bottom) = (rect.top() + 18.0, tick_y - 8.0);

    let notes = l.words.iter().filter_map(|w| w.note);
    let lo = notes.clone().min().unwrap_or(0);
    let hi = notes.max().unwrap_or(0);
    let y_of = |n: Option<i32>| match n {
        Some(n) if !l.flat && hi > lo => {
            bottom - (n - lo) as f32 / (hi - lo).max(5) as f32 * (bottom - top)
        }
        _ => (top + bottom) * 0.5,
    };

    let mut free_x = f32::MIN; // keeps crowded words from overlapping
    for w in l.words {
        let (x, x2) = (x_of(w.start), x_of(w.end));
        let now = l.playhead.is_some_and(|p| p >= w.start && p < w.end);
        let past = l.playhead.is_some_and(|p| p >= w.end);
        let color = if now {
            ACCENT
        } else if past {
            weak
        } else {
            text
        };
        painter.line_segment(
            [Pos2::new(x, tick_y), Pos2::new(x, tick_y + 6.0)],
            Stroke::new(2.0, color),
        );
        let g = painter.layout_no_wrap(w.text.clone(), word_font.clone(), color);
        let at = x.max(free_x);
        free_x = at + g.size().x + 5.0;
        painter.galley(Pos2::new(at, word_y - g.size().y * 0.5), g, color);

        let y = y_of(w.note);
        let bar = Rect::from_min_max(
            Pos2::new(x, y - 5.0),
            Pos2::new((x2 - 3.0).max(x + 3.0), y + 5.0),
        );
        let known = w.note.is_some() || l.flat;
        let fill = if known {
            color
        } else {
            color.gamma_multiply(0.3)
        };
        painter.rect_filled(bar, 5.0, fill);
        if let (Some(n), false) = (w.note, l.flat) {
            painter.text(
                Pos2::new(x, y - 6.0),
                egui::Align2::LEFT_BOTTOM,
                note_name(n + l.transpose),
                small.clone(),
                weak,
            );
        }
    }

    if l.cue {
        let x = x_of(l.start);
        let on = l.playhead.is_some_and(|p| p >= l.start);
        let label = if on { "Now" } else { "Sing here" };
        let g = painter.layout_no_wrap(label.into(), word_font, ACCENT);
        let y = rect.top() + 3.0;
        painter.galley(Pos2::new(x - g.size().x - 12.0, y), g, ACCENT);
        let s = Stroke::new(2.0, ACCENT);
        painter.line_segment([Pos2::new(x, y + 2.0), Pos2::new(x, tick_y)], s);
        painter.line_segment(
            [Pos2::new(x - 9.0, y + 9.0), Pos2::new(x - 2.0, y + 9.0)],
            s,
        );
        painter.line_segment(
            [Pos2::new(x - 6.0, y + 5.0), Pos2::new(x - 2.0, y + 9.0)],
            s,
        );
        painter.line_segment(
            [Pos2::new(x - 6.0, y + 13.0), Pos2::new(x - 2.0, y + 9.0)],
            s,
        );
    }
    if let Some(p) = l.playhead.filter(|p| (t0..=t1).contains(p)) {
        let x = x_of(p);
        painter.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x, rect.bottom())],
            Stroke::new(2.0, SELECT),
        );
    }
}
