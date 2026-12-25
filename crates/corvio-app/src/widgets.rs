//! Custom-painted widgets: waveform overview, pitch-contour plot and the
//! coach's lane.

use crate::theme::th;
use corvio_core::practice::coach::{note_name, Timing, WordTick};
use corvio_core::practice::take::{self, Move as Step, MoveKind, Note, Point};
use egui::{Color32, Pos2, Rect, Sense, Stroke, Ui, Vec2};

pub fn lyric_font(size: f32) -> egui::FontId {
    egui::FontId::new(size, egui::FontFamily::Name("lyrics".into()))
}

/// A faint line or fill that shows on light and dark themes alike.
fn faint(by: f32) -> Color32 {
    th().text.gamma_multiply(by)
}

pub fn fmt_clock(secs: f64) -> String {
    let s = secs.max(0.0) as u64;
    format!("{}:{:02}", s / 60, s % 60)
}

pub struct Melody<'a> {
    pub notes: &'a [Note],
    /// The melody, when `notes` is another part.
    pub lead: &'a [Note],
    /// How the last take got from note to note.
    pub moves: &'a [Step],
    pub words: &'a [WordTick],
    /// Your pitch over song time.
    pub trace: &'a [Point],
    /// Semitones the song is transposed by.
    pub key: i32,
    pub pos: f64,
    /// How far through the song that is, 0 to 1.
    pub part: f64,
    /// The moving picture behind, and how much it is dimmed.
    pub scene: Option<(&'a crate::scene::Board, f32)>,
    /// Your pitch right now.
    pub live: Option<f32>,
    /// Notes in a colour no scene has, instead of the song's.
    pub pale_notes: bool,
    /// A dark rim around the notes.
    pub note_edge: bool,
    /// Write note names beside the lines.
    pub names: bool,
    /// How many seconds fit in the width.
    pub width: f64,
    /// The song may be moved by hand.
    pub free: bool,
    /// Show your voice in the octave nearest the notes, not where it is.
    pub any_octave: bool,
    /// The singer's lowest and highest note.
    pub range: Option<(i32, i32)>,
}

/// What a hand did to the note board.
pub enum Touch {
    /// Clicked at this time.
    Go(f64),
    /// Dragged by this many seconds.
    Drag(f64),
    /// Clicked this note.
    Hear(i32),
    /// Turned the wheel: show this many times as much.
    Zoom(f64),
}

/// Notes in front of a scene. The scenes are blue, orange, purple and dark.
const PALE: Color32 = Color32::from_rgb(0xD6, 0xF5, 0xEC);
const PALE_NOW: Color32 = Color32::WHITE;

/// The middle one of a few pitches around this one: a consonant or a breath
/// can fool the pitch finder for a moment. Only for drawing.
fn steady(trace: &[Point], i: usize) -> f32 {
    let t = trace[i].0;
    let near = &trace[i.saturating_sub(3)..trace.len().min(i + 4)];
    let mut all = [0.0; 7];
    let mut n = 0;
    for p in near.iter().filter(|p| (p.0 - t).abs() < 0.07) {
        all[n] = p.1;
        n += 1;
    }
    all[..n].sort_by(f32::total_cmp);
    all[n / 2]
}

/// The melody scrolling past a fixed line, with your voice drawn over it.
pub fn melody(ui: &mut Ui, m: &Melody, size: Vec2) -> Option<Touch> {
    /// Width of the piano keys at the left.
    const PIANO: f32 = 26.0;
    let before = m.width * 0.3;
    const WORDS: f32 = 34.0;
    let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    let rect = resp.rect;
    painter.rect_filled(rect, th().corner, th().well);
    let painter = painter.with_clip_rect(rect);
    let weak = th().weak;
    let small = egui::FontId::proportional(13.0);
    let (t0, t1) = (m.pos - before, m.pos - before + m.width);
    let x_of = |t: f64| rect.left() + ((t - t0) / (t1 - t0)) as f32 * rect.width();

    let all = || m.notes.iter().chain(m.lead);
    let lo = all().map(|n| n.midi).min().unwrap_or(57) + m.key - 2;
    let hi = (all().map(|n| n.midi).max().unwrap_or(69) + m.key + 2).max(lo + 12);
    let (top, bottom) = (rect.top() + 12.0, rect.bottom() - WORDS);
    let step = (bottom - top) / (hi - lo) as f32;
    let y_of = |midi: f32| bottom - (midi - lo as f32) * step;

    let piano = m.names && step >= 4.0;
    let left = rect.left() + if piano { PIANO } else { 0.0 };
    if let Some((scene, dark)) = m.scene {
        scene.paint(&painter, rect, m.pos, m.part, dark);
    }
    // Nothing shows through the piano.
    let whole = painter;
    let painter = whole.with_clip_rect(rect.with_min_x(left).intersect(whole.clip_rect()));
    // A line for each natural C and G is enough to read height by.
    for n in (lo..=hi).filter(|_| !th().simple) {
        if matches!(n.rem_euclid(12), 0 | 7) {
            let y = y_of(n as f32);
            painter.hline(rect.x_range(), y, Stroke::new(1.0, faint(0.012)));
            if m.names {
                painter.text(
                    Pos2::new(left + 6.0, y),
                    egui::Align2::LEFT_BOTTOM,
                    note_name(n),
                    small.clone(),
                    weak.gamma_multiply(0.7),
                );
            }
        }
    }
    if let Some((low, high)) = m.range {
        let ends = [y_of(high as f32 + 0.5), y_of(low as f32 - 0.5)];
        let inside = Rect::from_x_y_ranges(rect.x_range(), ends[0]..=ends[1]);
        painter.rect_filled(inside, 0.0, th().you.gamma_multiply(0.06));
        for y in ends {
            let line = Stroke::new(1.0, th().you.gamma_multiply(0.6));
            painter.hline(rect.x_range(), y, line);
        }
    }
    let half = if th().simple {
        (step * 0.7).clamp(6.0, 14.0)
    } else {
        (step * 0.6).clamp(4.0, 11.0)
    };
    let round = if th().simple { half } else { 2.0 };
    // The melody behind a second part: outlines only.
    let from = m.lead.partition_point(|n| n.end < t0);
    for n in m.lead[from..].iter().take_while(|n| n.start < t1) {
        let y = y_of((n.midi + m.key) as f32);
        let bar = Rect::from_x_y_ranges(x_of(n.start)..=x_of(n.end), y - half..=y + half);
        let edge = Stroke::new(1.0, weak.gamma_multiply(0.8));
        painter.rect_stroke(bar, round, edge, egui::StrokeKind::Inside);
    }
    let from = m.notes.partition_point(|n| n.end < t0);
    let mut last: Option<Note> = None;
    for n in m.notes[from..].iter().take_while(|n| n.start < t1) {
        let y = y_of((n.midi + m.key) as f32);
        let bar = Rect::from_x_y_ranges(
            x_of(n.start)..=x_of(n.end).max(x_of(n.start) + 4.0),
            y - half..=y + half,
        );
        let now = n.start <= m.pos && m.pos < n.end;
        let over = n.end < m.pos;
        let busy = m.scene.is_some_and(|s| s.0.busy());
        // On a picture, see-through notes would take on its colours.
        let (bar, fill) = match (busy && m.pale_notes, now) {
            (true, true) => (bar.expand(1.5), PALE_NOW),
            (true, false) if over => (bar, PALE.gamma_multiply(0.45)),
            (true, false) => (bar, PALE),
            (false, true) => (bar.expand(1.5), th().song),
            (false, false) if over => (bar, th().song.gamma_multiply(0.5)),
            (false, false) => (bar, th().song),
        };
        // Sung in one breath within a word: joined.
        let same_word = |p: &Note| {
            let next = m.words.partition_point(|w| w.start <= p.end - 0.05);
            m.words.get(next).is_none_or(|w| w.start > n.start + 0.05)
        };
        if let Some(p) = last.filter(|p| n.start - p.end < LINKED && same_word(p)) {
            let ys = [y_of((p.midi + m.key) as f32), y];
            link(&painter, [x_of(p.end) - 1.0, x_of(n.start) + 1.0], ys, fill);
        }
        last = Some(*n);
        if m.note_edge {
            painter.rect_filled(bar.expand(2.5), round + 2.5, th().well);
        }
        painter.rect_filled(bar, round, fill);
        if now {
            let edge = Stroke::new(1.5, th().lit);
            painter.rect_stroke(bar, round, edge, egui::StrokeKind::Inside);
        }
    }

    // Words, each at the moment it is sung.
    let y = rect.bottom() - WORDS * 0.5;
    let mut free = f32::MIN;
    for w in m.words.iter().filter(|w| w.end > t0 - 1.0 && w.start < t1) {
        let color = if w.start <= m.pos && m.pos < w.end {
            th().song
        } else {
            th().text
                .gamma_multiply(if w.end <= m.pos { 0.5 } else { 0.9 })
        };
        let g = painter.layout_no_wrap(w.text.clone(), lyric_font(18.0), color);
        let x = x_of(w.start).max(free);
        free = x + g.size().x + 6.0;
        painter.galley(Pos2::new(x, y - g.size().y * 0.5), g, color);
    }

    let px = x_of(m.pos);
    painter.vline(px, rect.y_range(), Stroke::new(1.5, faint(0.353)));

    // Draw your voice in the octave nearest the tune.
    let place = |t: f64, p: f32| -> f32 {
        if !m.any_octave {
            return p.clamp(lo as f32, hi as f32);
        }
        let target = take::note_at(m.notes, t, 1.5)
            .map_or((lo + hi) as f32 / 2.0, |n| (n.midi + m.key) as f32);
        take::fold(p, target).clamp(lo as f32, hi as f32)
    };
    let mut last: Option<(f64, Pos2)> = None;
    let mut runs: Vec<Vec<Pos2>> = Vec::new();
    let from = m.trace.partition_point(|p| p.0 < t0);
    let seen = &m.trace[from..];
    let seen = &seen[..seen.partition_point(|p| p.0 < t1)];
    for (i, &(t, _)) in seen.iter().enumerate() {
        let p = steady(seen, i);
        let at = Pos2::new(x_of(t), y_of(place(t, p)));
        let joined = last.is_some_and(|(lt, lp)| t - lt < 0.07 && (lp.y - at.y).abs() < step * 5.0);
        match runs.last_mut().filter(|_| joined) {
            Some(run) => run.push(at),
            None => runs.push(vec![at]),
        }
        last = Some((t, at));
    }
    // Up to where you are now.
    if let (Some(p), Some((t, _))) = (m.live, last) {
        if (0.0..0.2).contains(&(m.pos - t)) {
            let at = Pos2::new(px, y_of(place(m.pos, p)));
            runs.last_mut().unwrap().push(at);
        }
    }
    // A rim in the colour behind keeps the line clear of the notes.
    for (width, color) in [(6.5, th().well), (3.5, th().you)] {
        for run in &runs {
            painter.line(run.clone(), Stroke::new(width, color));
        }
    }
    // Where a new note was reached cleanly, or was not.
    let from = m.moves.partition_point(|v| v.at < t0);
    for v in m.moves[from..].iter().take_while(|v| v.at < t1) {
        let at = Pos2::new(x_of(v.at), y_of((v.to + m.key) as f32) - half - 7.0);
        let color = if v.kind == MoveKind::Clean {
            th().you
        } else {
            th().miss
        };
        painter.circle_filled(at, 3.5, color);
    }
    if piano {
        let hot = m.live.map(|p| place(m.pos, p).round() as i32);
        let on = take::note_at(m.notes, m.pos, 0.0).map(|n| n.midi + m.key);
        for n in lo..=hi {
            let black = matches!(n.rem_euclid(12), 1 | 3 | 6 | 8 | 10);
            let long = if black { PIANO * 0.62 } else { PIANO };
            let y = y_of(n as f32);
            let key = Rect::from_x_y_ranges(
                rect.left()..=rect.left() + long,
                y - step * 0.5 + 0.5..=y + step * 0.5 - 0.5,
            );
            let color = match n {
                n if hot == Some(n) => th().you,
                n if on == Some(n) => th().song,
                _ if black => th().edge,
                _ => th().weak,
            };
            whole.rect_filled(key, 1.0, color);
        }
    }

    if let Some(p) = m.live {
        let at = Pos2::new(px, y_of(place(m.pos, p)));
        // How far off the note you are.
        if let Some(n) = take::note_at(m.notes, m.pos, 0.05) {
            let y = y_of((n.midi + m.key) as f32);
            painter.line_segment([at, Pos2::new(px, y)], Stroke::new(2.0, th().you));
        }
        painter.circle_filled(at, 9.0, th().well);
        painter.circle_filled(at, 6.5, th().you);
        let hint = match take::note_at(m.notes, m.pos, 0.05) {
            Some(n) => {
                let target = (n.midi + m.key) as f32;
                match take::fold(p, target) - target {
                    d if d > 0.7 => "high",
                    d if d < -0.7 => "low",
                    _ => "in tune",
                }
            }
            None => "",
        };
        // The octave it is drawn in, not always the one that was sung.
        let shown = place(m.pos, p).round() as i32;
        let label = format!("{}  {hint}", note_name(shown));
        painter.text(
            rect.right_top() + Vec2::new(-14.0, 10.0),
            egui::Align2::RIGHT_TOP,
            label,
            egui::FontId::proportional(20.0),
            th().you,
        );
    }

    let at = resp.hover_pos()?;
    let note = lo + ((bottom - at.y) / step).round() as i32;
    let time = t0 + ((at.x - rect.left()) / rect.width()) as f64 * m.width;
    let on_piano = piano && at.x < rect.left() + PIANO && (lo..=hi).contains(&note);
    let on_note = m.notes.iter().find(|n| {
        let y = y_of((n.midi + m.key) as f32);
        (n.start..n.end).contains(&time) && (at.y - y).abs() < half + 3.0
    });
    let wheel = ui.input(|i| i.smooth_scroll_delta.y);
    if wheel != 0.0 {
        // The board takes the wheel; the page behind must not move too.
        ui.input_mut(|i| i.smooth_scroll_delta = Vec2::ZERO);
        return Some(Touch::Zoom((-wheel as f64 * 0.002).exp()));
    }
    let icon = match (on_piano || on_note.is_some(), m.free, resp.dragged()) {
        (_, true, true) => egui::CursorIcon::Grabbing,
        (true, ..) => egui::CursorIcon::PointingHand,
        (_, true, _) => egui::CursorIcon::Grab,
        _ => egui::CursorIcon::Default,
    };
    ui.ctx().set_cursor_icon(icon);
    if resp.dragged() && m.free {
        let by = resp.drag_delta().x / rect.width();
        return Some(Touch::Drag(-by as f64 * m.width));
    }
    if resp.clicked() {
        return match on_note {
            _ if on_piano => Some(Touch::Hear(note)),
            Some(n) => Some(Touch::Hear(n.midi + m.key)),
            None => m.free.then_some(Touch::Go(time)),
        };
    }
    None
}

/// Hills under an evening sky, passed at `pos` seconds.
pub fn evening(p: &egui::Painter, rect: Rect, pos: f32) {
    let t = th();
    let mix = |a: Color32, b: Color32, by: f32| -> Color32 {
        (egui::Rgba::from(a) * (1.0 - by) + egui::Rgba::from(b) * by).into()
    };
    let round = (t.corner as f32).min(rect.height() * 0.2);
    p.rect_filled(rect, round, t.well);
    // A band from `top` to `bottom` (0 is the upper edge), each a height and
    // a colour for a place along the width.
    let band = |top: &dyn Fn(f32) -> f32, bottom: f32, from: Color32, to: Color32| {
        const STEPS: u32 = 64;
        let mut m = egui::Mesh::default();
        for i in 0..=STEPS {
            let f = i as f32 / STEPS as f32;
            let x = rect.left() + rect.width() * f;
            m.colored_vertex(Pos2::new(x, top(f)), from);
            m.colored_vertex(Pos2::new(x, bottom), to);
            if i > 0 {
                let k = i * 2;
                m.add_triangle(k - 2, k - 1, k);
                m.add_triangle(k - 1, k, k + 1);
            }
        }
        p.add(m);
    };
    let height = |part: f32| rect.top() + rect.height() * part;
    // Meshes have square corners, so they stop short of the round ones.
    let foot = rect.bottom() - round;
    let glow = mix(t.well, t.throat, 0.42);
    band(
        &|_| height(0.0) + round,
        height(0.78).min(foot),
        t.well,
        glow,
    );
    // Two steps that share no pattern leave no clumps or rows.
    for i in 1..46 {
        let along = (i as f32 * 0.754_878 - pos * 0.002).rem_euclid(1.0);
        let down = (i as f32 * 0.569_84).fract() * 0.55;
        let at = rect.min + Vec2::new(rect.width() * along, 8.0 + rect.height() * down);
        let size = if i % 5 == 0 { 1.9 } else { 1.1 };
        p.circle_filled(at, size, t.text.gamma_multiply(0.55));
    }
    let hill = |at: f32, waves: f32, shift: f32| {
        move |f: f32| {
            let wave = (f * waves * std::f32::consts::TAU + shift).sin();
            (height(at + 0.07 * wave)).min(foot)
        }
    };
    let (far, near) = (mix(t.key, glow, 0.55), t.panel);
    band(
        &hill(0.66, 1.3, 0.4 + pos * 0.06),
        foot,
        far,
        mix(far, near, 0.6),
    );
    let ground = mix(t.case, t.well, 0.3);
    band(&hill(0.80, 2.1, 2.6 + pos * 0.2), foot, ground, ground);
    let base = Rect::from_min_max(Pos2::new(rect.left(), foot - 0.5), rect.max);
    let r = round as u8;
    let corners = egui::CornerRadius {
        nw: 0,
        ne: 0,
        sw: r,
        se: r,
    };
    p.rect_filled(base, corners, ground);
}

/// Places marked in the song: a loop from A to B, and the pads.
pub struct Marks<'a> {
    pub ab: [Option<f64>; 2],
    pub pads: &'a [Option<f64>],
}

pub enum Move {
    /// Go to this second.
    To(f64),
    /// Move A (0) or B (1) to this second.
    Edge(usize, f64),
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
    marks: &Marks,
) -> Option<Move> {
    let width = ui.available_width();
    let (resp, painter) = ui.allocate_painter(Vec2::new(width, height), Sense::click_and_drag());
    let rect = resp.rect;
    painter.rect_filled(rect, th().corner, th().well);
    if peaks.is_empty() || duration <= 0.0 {
        return None;
    }
    let x_of = |t: f64| rect.left() + (t / duration) as f32 * rect.width();

    let simple = th().simple;
    for (i, &(s, e)) in spans.iter().enumerate().filter(|_| !simple) {
        let fill = if Some(i) == selected {
            th().select.gamma_multiply(0.35)
        } else if i % 2 == 0 {
            faint(0.039)
        } else {
            faint(0.016)
        };
        let r = Rect::from_x_y_ranges(x_of(s)..=x_of(e), rect.y_range());
        painter.rect_filled(r, 0.0, fill);
    }

    let mid = rect.center().y;
    let half = rect.height() * 0.45;
    let cols = rect.width().max(1.0) as usize;
    let color = th().text.gamma_multiply(0.6);
    // Chunky bars, coloured up to where the song is.
    const BAR: usize = 7;
    for c in (0..cols / BAR).filter(|_| simple) {
        let part = |c: usize| (c * BAR * peaks.len() / cols).min(peaks.len());
        let loud = peaks[part(c)..part(c + 1).max(part(c) + 1).min(peaks.len())]
            .iter()
            .fold(0f32, |m, p| m.max(p.1).max(-p.0));
        let x = rect.left() + (c * BAR) as f32 + BAR as f32 * 0.5;
        let tall = (loud * half).max(2.0);
        let bar = Rect::from_center_size(Pos2::new(x, mid), Vec2::new(4.0, tall * 2.0));
        let sung = x < x_of(playhead_secs);
        let color = if sung { th().song } else { th().key };
        painter.rect_filled(bar, 2.0, color);
    }
    for c in (0..cols).filter(|_| !simple) {
        let b = c * peaks.len() / cols;
        let (lo, hi) = peaks[b.min(peaks.len() - 1)];
        let x = rect.left() + c as f32 + 0.5;
        let sung = x < x_of(playhead_secs);
        let color = if sung { th().song } else { color };
        painter.line_segment(
            [Pos2::new(x, mid - hi * half), Pos2::new(x, mid - lo * half)],
            Stroke::new(1.0, color),
        );
    }

    let px = x_of(playhead_secs);
    painter.line_segment(
        [Pos2::new(px, rect.top()), Pos2::new(px, rect.bottom())],
        Stroke::new(2.0, th().song),
    );

    if let [Some(a), Some(b)] = marks.ab {
        let part = Rect::from_x_y_ranges(x_of(a)..=x_of(b), rect.y_range());
        painter.rect_filled(part, 0.0, th().you.gamma_multiply(0.18));
    }
    for (name, t) in ["[", "]"].iter().zip(marks.ab) {
        let Some(x) = t.map(x_of) else { continue };
        painter.vline(x, rect.y_range(), Stroke::new(2.0, th().you));
        flag(&painter, Pos2::new(x, rect.bottom() - 13.0), name, th().you);
    }
    for (i, t) in marks.pads.iter().enumerate() {
        let Some(x) = t.map(x_of) else { continue };
        painter.vline(x, rect.y_range(), Stroke::new(1.0, th().song));
        let name = (i + 1).to_string();
        flag(&painter, Pos2::new(x, rect.top()), &name, th().song);
    }

    // An edge of the loop, once taken, stays in the hand.
    let id = resp.id.with("edge");
    let edge = |x: f32| (0..2).find(|&k| marks.ab[k].is_some_and(|t| (x_of(t) - x).abs() < 7.0));
    let held: Option<usize> = ui.data(|d| d.get_temp(id)).flatten();
    if held.is_some() || resp.hover_pos().is_some_and(|p| edge(p.x).is_some()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    if resp.drag_started() {
        let from = ui.input(|i| i.pointer.press_origin());
        let took = from.and_then(|p| edge(p.x));
        ui.data_mut(|d| d.insert_temp(id, took));
        return None;
    }
    let p = resp.interact_pointer_pos()?;
    let t = ((p.x - rect.left()) / rect.width()).clamp(0.0, 1.0) as f64 * duration;
    if resp.drag_stopped() {
        ui.data_mut(|d| d.insert_temp(id, None::<usize>));
    }
    match held {
        Some(k) if resp.dragged() || resp.drag_stopped() => Some(Move::Edge(k, t)),
        _ if resp.clicked() || resp.dragged() => Some(Move::To(t)),
        _ => None,
    }
}

/// A small flag with a letter, hanging from `at`.
fn flag(p: &egui::Painter, at: Pos2, name: &str, color: Color32) {
    let r = Rect::from_min_size(at, Vec2::new(12.0, 13.0));
    p.rect_filled(r, 0.0, color);
    p.text(
        r.center(),
        egui::Align2::CENTER_CENTER,
        name,
        egui::FontId::proportional(10.0),
        crate::theme::on(color),
    );
}

/// Reference vs. user pitch contours (MIDI semitones), each stretched to the
/// full width so the *shape* of the melody can be compared at a glance.
pub fn pitch_plot(ui: &mut Ui, reference: &[Option<f32>], user: &[Option<f32>], size: Vec2) {
    let (resp, painter) = ui.allocate_painter(size, Sense::hover());
    let rect = resp.rect;
    painter.rect_filled(rect, th().corner, th().well);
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
            Stroke::new(1.0, faint(0.078)),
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
    draw(reference, th().song, 5.0);
    draw(user, th().you, 3.0);
}

pub fn fmt_time(secs: f64) -> String {
    // Cut, not rounded: 59.96 must not read "0:60.0".
    let t = (secs.max(0.0) * 10.0) as u64;
    format!("{}:{:02}.{}", t / 600, t / 10 % 60, t % 10)
}

/// A running clock. Every digit has the same room, and there is room for the
/// longest time in the song, so nothing beside it moves as it counts.
pub fn clock(ui: &mut Ui, secs: f64, longest: f64, size: f32) {
    let text = fmt_time(secs);
    let font = egui::FontId::proportional(size);
    let (cell, dot, high) = ui.fonts(|f| {
        let w = |c| f.glyph_width(&font, c);
        let cell = ('0'..='9').map(w).fold(0.0, f32::max);
        (cell, w(':').max(w('.')) + 1.0, f.row_height(&font))
    });
    let room = |c: char| if c.is_ascii_digit() { cell } else { dot };
    let width = |s: &str| s.chars().map(room).sum::<f32>();
    let full = width(&fmt_time(longest)).max(width(&text));
    let (rect, r) = ui.allocate_exact_size(Vec2::new(full, high), Sense::hover());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &text));
    let mut x = rect.right() - width(&text);
    for c in text.chars() {
        let at = Pos2::new(x + room(c) * 0.5, rect.center().y);
        ui.painter()
            .text(at, egui::Align2::CENTER_CENTER, c, font.clone(), th().song);
        x += room(c);
    }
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
    /// How the last try went, word by word.
    pub marks: Option<&'a Timing>,
    /// The song's melody; a word can move through several notes.
    pub notes: &'a [Note],
    /// Words may be moved by hand.
    pub free: bool,
}

/// Notes of one word closer than this are sung in one breath.
const LINKED: f64 = 0.08;

/// Joins two notes of one word: from the end of one to the start of the next.
fn link(p: &egui::Painter, x: [f32; 2], y: [f32; 2], color: Color32) {
    let mid = (x[0] + x[1]) * 0.5;
    let r = Rect::from_two_pos(Pos2::new(mid, y[0]), Pos2::new(mid, y[1]));
    p.rect_filled(r.expand2(Vec2::new(1.5, 0.0)), 0.0, color);
    for (a, y) in x.into_iter().zip(y) {
        let r = Rect::from_two_pos(Pos2::new(a, y), Pos2::new(mid, y));
        p.rect_filled(r.expand(1.5), 0.0, color);
    }
}

/// What a hand did to a word in the lane.
pub enum WordTouch {
    /// Clicked it.
    Hear(usize),
    /// Moving the word's start (false) or end (true) to this time.
    Edge(usize, bool, f64),
    /// Let go of an edge.
    Done,
}

/// One line of the song up close: each word under its tick, with its notes.
pub fn lane(ui: &mut Ui, l: &Lane, size: Vec2) -> Option<WordTouch> {
    let (resp, painter) = ui.allocate_painter(size, Sense::click_and_drag());
    let rect = resp.rect;
    painter.rect_filled(rect, th().corner, th().well);
    if l.words.is_empty() || l.end <= l.start {
        return None;
    }
    let painter = painter.with_clip_rect(rect);
    // Leave room before the line for the lead-in.
    let lead = ((l.end - l.start) * 0.14).clamp(0.5, 1.5);
    let (t0, t1) = (l.start - lead, l.end);
    let x_of = |t: f64| rect.left() + ((t - t0) / (t1 - t0)) as f32 * rect.width();
    let text = th().text;
    let weak = th().weak;
    let small = egui::FontId::proportional(12.0);
    // As large as the closest two words allow.
    let wide = |i: usize| {
        let g = painter.layout_no_wrap(l.words[i].text.clone(), lyric_font(20.0), text);
        g.size().x + 8.0
    };
    let next = |i: usize| l.words.get(i + 1).map_or(rect.right(), |w| x_of(w.start));
    let fits = (0..l.words.len()).map(|i| (next(i) - x_of(l.words[i].start)) / wide(i));
    let word = 20.0 * fits.fold(rect.height() / 120.0, f32::min).clamp(1.0, 1.9);
    let word_font = lyric_font(word);
    let half = (rect.height() * 0.035).clamp(5.0, 11.0);
    // Without heights to show, bars and words sit together in the middle.
    let foot = if l.flat {
        rect.center().y + word * 1.3
    } else {
        rect.bottom()
    };
    let (tick_y, word_y) = (foot - 16.0 - word, foot - 6.0 - word * 0.5);
    let (top, bottom) = (rect.top() + 14.0 + half, tick_y - 8.0 - half);

    // The notes a word moves through, cut to the word.
    let sung = |w: &WordTick| -> Vec<Note> {
        if l.flat {
            return Vec::new();
        }
        let from = l.notes.partition_point(|n| n.end <= w.start + 0.03);
        let own = l.notes[from..]
            .iter()
            .take_while(|n| n.start < w.end - 0.03);
        own.map(|n| Note {
            start: n.start.max(w.start),
            end: n.end.min(w.end),
            midi: n.midi,
        })
        .collect()
    };
    let sung: Vec<Vec<Note>> = l.words.iter().map(sung).collect();
    let notes = l
        .words
        .iter()
        .zip(&sung)
        .filter(|(_, s)| s.is_empty())
        .filter_map(|(w, _)| w.note)
        .chain(sung.iter().flatten().map(|n| n.midi));
    let lo = notes.clone().min().unwrap_or(0);
    let hi = notes.max().unwrap_or(0);
    let y_of = |n: Option<i32>| match n {
        Some(n) if !l.flat && hi > lo => {
            bottom - (n - lo) as f32 / (hi - lo).max(5) as f32 * (bottom - top)
        }
        _ if l.flat => tick_y - 12.0 - half,
        _ => (top + bottom) * 0.5,
    };

    let mut free_x = f32::MIN; // keeps crowded words from overlapping
    for (i, w) in l.words.iter().enumerate() {
        let missed = l
            .marks
            .and_then(|m| m.words.get(i))
            .is_some_and(|c| *c < 0.5);
        let (x, x2) = (x_of(w.start), x_of(w.end));
        let now = l.playhead.is_some_and(|p| p >= w.start && p < w.end);
        let past = l.playhead.is_some_and(|p| p >= w.end);
        let color = if now {
            th().song
        } else if missed {
            th().miss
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

        // Hollow: the word finder is not sure when this word is sung.
        let block = |r: Rect, c: Color32| {
            if w.sure < 0.5 {
                let s = Stroke::new(1.5, c);
                painter.rect_stroke(r, 2.0, s, egui::StrokeKind::Inside);
            } else {
                painter.rect_filled(r, 2.0, c);
            }
        };
        for (k, n) in sung[i].iter().enumerate() {
            let y = y_of(Some(n.midi));
            let (a, b) = (x_of(n.start), x_of(n.end));
            let bar = Rect::from_x_y_ranges(a..=b.max(a + 3.0), y - half..=y + half);
            block(bar, color);
            let before = k.checked_sub(1).map(|k| sung[i][k]);
            if let Some(p) = before.filter(|p| n.start - p.end < LINKED) {
                link(&painter, [x_of(p.end), a], [y_of(Some(p.midi)), y], color);
            }
            if before.is_none_or(|p| p.midi != n.midi) {
                painter.text(
                    Pos2::new(a, y - half - 1.0),
                    egui::Align2::LEFT_BOTTOM,
                    note_name(n.midi + l.transpose),
                    small.clone(),
                    weak,
                );
            }
        }
        if !sung[i].is_empty() {
            continue;
        }
        let y = y_of(w.note);
        let bar = Rect::from_min_max(
            Pos2::new(x, y - half),
            Pos2::new((x2 - 3.0).max(x + 3.0), y + half),
        );
        let known = w.note.is_some() || l.flat;
        let fill = if known {
            color
        } else {
            color.gamma_multiply(0.3)
        };
        block(bar, fill);
        if let (Some(n), false) = (w.note, l.flat) {
            painter.text(
                Pos2::new(x, y - half - 1.0),
                egui::Align2::LEFT_BOTTOM,
                note_name(n + l.transpose),
                small.clone(),
                weak,
            );
        }
    }

    // Where the singer made sound, under the words' own bars.
    for &(a, b) in l.marks.iter().flat_map(|m| &m.sung) {
        let y = (top + bottom) * 0.5 + 16.0;
        let x = x_of(a)..=(x_of(b) - 2.0).max(x_of(a) + 2.0);
        painter.rect_filled(Rect::from_x_y_ranges(x, y - 4.0..=y + 4.0), 2.0, th().you);
    }

    if l.cue {
        let x = x_of(l.start);
        let on = l.playhead.is_some_and(|p| p >= l.start);
        let label = if on { "Now" } else { "Sing here" };
        let g = painter.layout_no_wrap(label.into(), word_font, th().song);
        let y = rect.top() + 3.0;
        painter.galley(Pos2::new(x - g.size().x - 12.0, y), g, th().song);
        let s = Stroke::new(2.0, th().song);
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
            Stroke::new(2.0, th().lit),
        );
    }
    if !l.free {
        return None;
    }
    // An edge, once taken, stays in the hand.
    let id = resp.id.with("edge");
    let edge = |x: f32| {
        l.words.iter().enumerate().find_map(|(i, w)| {
            let (a, b) = (x_of(w.start), x_of(w.end));
            let near = (b - a).min(24.0) * 0.3;
            // Where two words touch, each side has its own edge.
            let out = |other: Option<f32>| other.map_or(6.0, |o| (o * 0.5).clamp(0.0, 6.0));
            let before = i.checked_sub(1).map(|p| a - x_of(l.words[p].end));
            let after = l.words.get(i + 1).map(|n| x_of(n.start) - b);
            if x >= a - out(before) && x < a + near {
                return Some((i, false));
            }
            (x >= b - near && x < b + out(after)).then_some((i, true))
        })
    };
    let held: Option<(usize, bool)> = ui.data(|d| d.get_temp(id)).flatten();
    if resp.drag_started() {
        let from = ui.input(|i| i.pointer.press_origin());
        let took = from.and_then(|p| edge(p.x));
        ui.data_mut(|d| d.insert_temp(id, took));
        return None;
    }
    if resp.drag_stopped() {
        ui.data_mut(|d| d.insert_temp(id, None::<(usize, bool)>));
        return held.map(|_| WordTouch::Done);
    }
    let x = resp.interact_pointer_pos().or(resp.hover_pos())?.x;
    if let (Some((i, end)), true) = (held, resp.dragged()) {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
        let at = t0 + ((x - rect.left()) / rect.width()) as f64 * (t1 - t0);
        return Some(WordTouch::Edge(i, end, at));
    }
    if edge(x).is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeHorizontal);
    }
    let i = l
        .words
        .iter()
        .position(|w| x >= x_of(w.start) && x < x_of(w.end))?;
    if edge(x).is_none() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    let hit = resp.clicked();
    if l.words[i].sure < 0.5 {
        resp.on_hover_text("Time not certain");
    }
    hit.then_some(WordTouch::Hear(i))
}

/// Background of a list row: striped, hovered or selected.
pub fn row_back(ui: &Ui, rect: Rect, i: usize, on: bool, hover: bool) {
    let fill = if on {
        th().select
    } else if hover {
        faint(0.08)
    } else if i % 2 == 1 {
        faint(0.025)
    } else {
        return;
    };
    ui.painter().rect_filled(rect, 0.0, fill);
}

/// A clickable list row: a name, and details at the right.
pub fn row(ui: &mut Ui, name: &str, details: &str, on: bool) -> egui::Response {
    let t = th();
    let size = Vec2::new(ui.available_width(), ui.spacing().interact_size.y + 2.0);
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    let kind = egui::WidgetType::SelectableLabel;
    r.widget_info(|| egui::WidgetInfo::selected(kind, true, on, name));
    row_back(ui, rect, 0, on, r.hovered() || r.has_focus());
    let font = egui::TextStyle::Body.resolve(ui.style());
    let p = ui
        .painter()
        .with_clip_rect(rect.shrink2(Vec2::new(8.0, 0.0)));
    let end = p.text(
        rect.right_center() - Vec2::new(8.0, 0.0),
        egui::Align2::RIGHT_CENTER,
        details,
        font.clone(),
        t.weak,
    );
    let name_area = rect.with_max_x(end.left() - 12.0);
    ui.painter().with_clip_rect(name_area).text(
        rect.left_center() + Vec2::new(8.0, 0.0),
        egui::Align2::LEFT_CENTER,
        name,
        font,
        t.text,
    );
    r
}

/// A level meter made of segments.
pub fn meter(ui: &mut Ui, level: f32, size: Vec2) {
    let t = th();
    let (r, p) = ui.allocate_painter(size, Sense::hover());
    p.rect_filled(r.rect, t.corner, t.well);
    let area = r.rect.shrink(2.0);
    let n = (area.width() / 5.0) as usize;
    let lit = (level.clamp(0.0, 1.0) * n as f32).round() as usize;
    for i in 0..n {
        let seg = Rect::from_min_size(
            area.min + Vec2::new(i as f32 * 5.0, 0.0),
            Vec2::new(4.0, area.height()),
        );
        let c = match i {
            i if i >= lit => faint(0.08),
            i if i * 10 > n * 9 => t.miss,
            _ => t.you,
        };
        p.rect_filled(seg, 0.0, c);
    }
}

/// A small round lamp.
pub fn lamp(p: &egui::Painter, at: egui::Pos2, on: bool) {
    let t = th();
    p.circle_filled(at, 4.0, if on { t.you } else { t.well });
    p.circle_stroke(at, 4.5, Stroke::new(1.0, if on { t.you } else { t.weak }));
}

/// The line being sung. Each word fills from left to right for as long as it
/// is held.
/// Returns the word that was clicked.
pub fn sung_line(ui: &mut Ui, words: &[&WordTick], pos: f64, size: f32) -> Option<usize> {
    let t = th();
    let font = lyric_font(size);
    let gap = size * 0.28;
    let galleys: Vec<_> = words
        .iter()
        .map(|w| {
            let lay = |c| ui.painter().layout_no_wrap(w.text.clone(), font.clone(), c);
            (lay(t.text), lay(t.song))
        })
        .collect();
    // Break into rows that fit, then centre each row.
    let width = ui.available_width();
    let mut rows: Vec<(f32, Vec<usize>)> = vec![(0.0, Vec::new())];
    for (i, (g, _)) in galleys.iter().enumerate() {
        let w = g.size().x;
        let row = rows.last_mut().unwrap();
        if !row.1.is_empty() && row.0 + gap + w > width {
            rows.push((w, vec![i]));
        } else {
            row.0 += w + if row.1.is_empty() { 0.0 } else { gap };
            row.1.push(i);
        }
    }
    let height = galleys.iter().map(|g| g.0.size().y).fold(size, f32::max);
    let area = Vec2::new(width, height * rows.len() as f32);
    let (rect, r) = ui.allocate_exact_size(area, Sense::click());
    r.widget_info(|| {
        let text: Vec<&str> = words.iter().map(|w| w.text.as_str()).collect();
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text.join(" "))
    });
    let mut under = None;
    let p = ui.painter();
    for (k, (w, row)) in rows.iter().enumerate() {
        let mut x = rect.center().x - w * 0.5;
        let y = rect.top() + k as f32 * height;
        for &i in row {
            let (plain, sung) = &galleys[i];
            let at = Pos2::new(x, y);
            let (a, b) = (words[i].start, words[i].end);
            let done = ((pos - a) / (b - a).max(0.05)).clamp(0.0, 1.0) as f32;
            let edge = x + plain.size().x * done;
            let part =
                |x0: f32, x1: f32| Rect::from_min_max(Pos2::new(x0, y), Pos2::new(x1, y + height));
            let clip = ui.clip_rect();
            if done < 1.0 {
                p.with_clip_rect(part(edge, x + plain.size().x + 2.0).intersect(clip))
                    .galley(at, plain.clone(), t.text);
            }
            if done > 0.0 {
                p.with_clip_rect(part(x - 2.0, edge).intersect(clip))
                    .galley(at, sung.clone(), t.song);
            }
            let whole = part(x - gap * 0.5, x + plain.size().x + gap * 0.5);
            if r.hover_pos().is_some_and(|h| whole.contains(h)) {
                under = Some(i);
                let line = [
                    Pos2::new(x, y + height - 2.0),
                    Pos2::new(x + plain.size().x, y + height - 2.0),
                ];
                p.line_segment(line, Stroke::new(2.0, t.weak));
            }
            x += plain.size().x + gap;
        }
    }
    if under.is_some() {
        ui.ctx().set_cursor_icon(egui::CursorIcon::PointingHand);
    }
    under.filter(|_| r.clicked())
}
