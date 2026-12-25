//! Parts of the Player in small windows of their own, which stick to each
//! other and to the edge of the screen. Closing one puts it back into the
//! Player screen. Each redraws only when its own content moves.

use super::*;
use crate::snap;
use egui::{pos2, vec2, Rect, Sense, ViewportBuilder, ViewportCommand, ViewportId};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Pane {
    Song,
    Lyrics,
    Queue,
    Eq,
}

const ALL: [(Pane, &str, [f32; 2], [f32; 2]); 4] = [
    // Name, first size, smallest size.
    (Pane::Song, "Player", [470.0, 166.0], [430.0, 166.0]),
    (Pane::Lyrics, "Lyrics", [470.0, 260.0], [200.0, 90.0]),
    (Pane::Queue, "Queue", [320.0, 446.0], [200.0, 90.0]),
    (Pane::Eq, "Equaliser", [470.0, 156.0], [430.0, 156.0]),
];

const BAR: f32 = 24.0;

pub struct Win {
    pub pane: Pane,
    open: bool,
    rect: Rect,
    /// Its height when it is not rolled up.
    full: f32,
    /// Where it was when it opened; from then on it is told to move.
    born: Rect,
    /// What the system was last told.
    placed: Rect,
    /// Where on the title bar it is held.
    grab: Option<Vec2>,
}

pub fn read(text: &str) -> Vec<Win> {
    let mut all: Vec<Win> = Vec::new();
    // Where they go the first time: together, like one player.
    let mut at = pos2(120.0, 120.0);
    for (pane, _, size, _) in ALL {
        let place = match pane {
            Pane::Queue => pos2(120.0 + 470.0, 120.0),
            _ => at,
        };
        if pane != Pane::Queue {
            at.y += size[1];
        }
        let rect = Rect::from_min_size(place, size.into());
        all.push(Win {
            pane,
            open: false,
            rect,
            full: size[1],
            born: rect,
            placed: rect,
            grab: None,
        });
    }
    for (w, part) in all.iter_mut().zip(text.split(';')) {
        let n: Vec<f32> = part.split(',').filter_map(|x| x.parse().ok()).collect();
        if let [open, x, y, wide, tall, full] = n[..] {
            if n.iter().all(|x| x.is_finite() && x.abs() < 30_000.0) {
                let i = ALL.iter().position(|a| a.0 == w.pane).unwrap_or(0);
                let least = ALL[i].3;
                let size = vec2(wide.max(least[0]), tall.max(BAR));
                w.open = open == 1.0;
                w.rect = Rect::from_min_size(pos2(x, y), size);
                w.full = full.max(least[1]);
                (w.born, w.placed) = (w.rect, w.rect);
            }
        }
    }
    all
}

pub fn write(all: &[Win]) -> String {
    let one = |w: &Win| {
        let (r, open) = (w.rect, w.open as u8);
        let (x, y, wide, tall) = (r.left(), r.top(), r.width(), r.height());
        format!("{open},{x},{y},{wide},{tall},{}", w.full)
    };
    all.iter().map(one).collect::<Vec<_>>().join(";")
}

/// The usable part of the screen that is nearest to `at`, in pixels.
#[cfg(windows)]
fn screen_near(at: Rect) -> Rect {
    #[repr(C)]
    #[derive(Default)]
    struct Info {
        size: u32,
        all: [i32; 4],
        work: [i32; 4],
        flags: u32,
    }
    #[link(name = "user32")]
    extern "system" {
        fn MonitorFromRect(r: *const [i32; 4], flags: u32) -> isize;
        fn GetMonitorInfoW(monitor: isize, info: *mut Info) -> i32;
    }
    let r = [at.left(), at.top(), at.right(), at.bottom()].map(|x| x as i32);
    let mut info = Info {
        size: std::mem::size_of::<Info>() as u32,
        ..Default::default()
    };
    const NEAREST: u32 = 2;
    // Both only read and fill in the values they are given.
    let found = unsafe { GetMonitorInfoW(MonitorFromRect(&r, NEAREST), &mut info) };
    if found == 0 {
        return Rect::EVERYTHING;
    }
    let [a, b, c, d] = info.work.map(|x| x as f32);
    Rect::from_min_max(pos2(a, b), pos2(c, d))
}

#[cfg(not(windows))]
fn screen_near(_: Rect) -> Rect {
    Rect::EVERYTHING
}

fn screen(ctx: &egui::Context, at: Rect) -> Rect {
    let scale = ctx.pixels_per_point();
    let s = screen_near(at * scale);
    if s.is_finite() {
        s / scale
    } else {
        s
    }
}

fn id(pane: Pane) -> ViewportId {
    ViewportId::from_hash_of(("pane", pane as u8))
}

impl App {
    pub(super) fn popped(&self, pane: Pane) -> bool {
        self.panes.iter().any(|w| w.pane == pane && w.open)
    }

    /// The button in a panel's title that gives it a window.
    pub(super) fn pop_key(ui: &mut egui::Ui, out: &mut Option<Pane>, pane: Pane) {
        let k = Key::icon(Icon::PopOut, "Own window").min_size(vec2(26.0, 18.0));
        if ui.add(k).on_hover_text("Own window").clicked() {
            *out = Some(pane);
        }
    }

    pub(super) fn pop_out(&mut self, pane: Pane) {
        let ctx = self.ctx.clone();
        if let Some(w) = self.panes.iter_mut().find(|w| w.pane == pane) {
            // The screen it was on may be gone.
            w.rect = snap::keep_on(screen(&ctx, w.rect), w.rect);
            (w.born, w.placed) = (w.rect, w.rect);
            w.open = true;
        }
        self.set.panes = write(&self.panes);
    }

    /// The windows that should be open, for the main window to keep open.
    pub fn open_panes(&self) -> Vec<(Pane, ViewportId, ViewportBuilder)> {
        let open = self.panes.iter().filter(|w| w.open);
        open.map(|w| {
            let name = ALL.iter().find(|a| a.0 == w.pane).map_or("", |a| a.1);
            let b = ViewportBuilder::default()
                .with_title(format!("Corvio {name}"))
                .with_decorations(false)
                .with_resizable(false)
                .with_taskbar(w.pane == Pane::Song)
                .with_position(w.born.min)
                .with_inner_size(w.born.size());
            (w.pane, id(w.pane), b)
        })
        .collect()
    }

    /// Draw one of the small windows.
    pub fn pane_window(&mut self, ctx: &egui::Context, pane: Pane) {
        // The main window may be minimised and get no frames.
        self.poll_background();
        self.update_song_map();
        let Some(i) = self.panes.iter().position(|w| w.pane == pane) else {
            return;
        };
        let t = th();
        let frame = egui::Frame::new()
            .fill(t.panel)
            .stroke(egui::Stroke::new(1.0, t.edge));
        egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
            let all = ui.max_rect();
            self.pane_bar(ui, i, all);
            let mut rest = all;
            rest.min.y += BAR;
            if rest.height() > 8.0 {
                let inside = rest.shrink(8.0);
                let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inside));
                match pane {
                    _ if self.song.is_none() => {
                        if ui.key("Open file").clicked() {
                            self.open_song_dialog();
                        }
                    }
                    Pane::Song => self.small_player(&mut ui),
                    Pane::Lyrics => self.words_view(&mut ui, inside, false),
                    Pane::Queue => self.queue_list(&mut ui),
                    Pane::Eq => {
                        let tall = ui.available_height().clamp(90.0, 260.0);
                        self.eq_body(&mut ui, tall)
                    },
                }
                self.pane_grip(&mut ui, i, all);
            }
        });
        self.place_panes(ctx);
        let moving = self.is_playing() && matches!(pane, Pane::Song | Pane::Lyrics);
        let fps = if moving { self.set.fps.min(10.0) } else { 2.0 };
        ctx.request_repaint_after(Duration::from_secs_f64(1.0 / fps));
    }

    fn pane_bar(&mut self, ui: &mut egui::Ui, i: usize, all: Rect) {
        let t = th();
        let bar = Rect::from_min_size(all.min, vec2(all.width(), BAR));
        let fill = if t.simple { t.key } else { t.over(t.key) };
        ui.painter().rect_filled(bar, 0.0, theme::shade(fill, -0.1));
        let name = ALL.iter().find(|a| a.0 == self.panes[i].pane);
        let mut name = name.map_or("", |a| a.1).to_string();
        // Rolled up, the player still tells what plays.
        if let (Some(s), true, Pane::Song) =
            (&self.song, all.height() < BAR + 8.0, self.panes[i].pane)
        {
            let at = widgets::fmt_clock(self.position_secs());
            name = format!("{at}   {}   {}", s.title, s.artist);
        }
        ui.painter()
            .with_clip_rect(bar.with_max_x(bar.right() - 30.0))
            .text(
                bar.left_center() + vec2(8.0, 0.0),
                egui::Align2::LEFT_CENTER,
                name,
                egui::FontId::proportional(12.0),
                t.text,
            );
        let hand = ui.interact(bar, ui.id().with("bar"), Sense::click_and_drag());
        let close = Rect::from_center_size(bar.right_center() - vec2(16.0, 0.0), vec2(26.0, 18.0));
        let k = Key::icon(Icon::Close, "Close window").min_size(close.size());
        ui.spacing_mut().button_padding = vec2(4.0, 1.0);
        ui.spacing_mut().interact_size.y = close.height();
        let closed = ui.put(close, k).clicked();
        ui.reset_style();
        if closed || ui.input(|x| x.viewport().close_requested()) {
            self.panes[i].open = false;
            self.set.panes = write(&self.panes);
            // The main window takes it back, but gets no frames while it is
            // minimised, so the small one is hidden first.
            ui.ctx().send_viewport_cmd(ViewportCommand::Visible(false));
            ui.ctx().request_repaint_of(ViewportId::ROOT);
        }

        let mut rects: Vec<Rect> = self.panes.iter().map(|w| w.rect).collect();
        let outer = ui.ctx().input(|x| x.viewport().outer_rect);
        if hand.drag_started() {
            // Where it was taken, not where it is by the time it counts as dragged.
            self.panes[i].grab = ui.input(|x| x.pointer.press_origin()).map(|p| p.to_vec2());
        }
        if let (Some(grab), Some(p), Some(o)) =
            (self.panes[i].grab, hand.interact_pointer_pos(), outer)
        {
            let to = Rect::from_min_size(o.min + p.to_vec2() - grab, rects[i].size());
            let open = |k: &usize| self.panes[*k].open;
            // The player takes along what is docked to it.
            let along = if self.panes[i].pane == Pane::Song {
                let shown: Vec<usize> = (0..rects.len()).filter(open).collect();
                let part: Vec<Rect> = shown.iter().map(|&k| rects[k]).collect();
                let me = shown.iter().position(|&k| k == i).unwrap_or(0);
                snap::group(&part, me).iter().map(|&k| shown[k]).collect()
            } else {
                vec![i]
            };
            let free = (0..rects.len()).filter(|k| !along.contains(k) && open(k));
            let free: Vec<Rect> = free.map(|k| rects[k]).collect();
            let by = snap::snap(to, &free, screen(ui.ctx(), to)).min - rects[i].min;
            for k in along {
                self.panes[k].rect = rects[k].translate(by);
            }
        }
        if !hand.dragged() && self.panes[i].grab.take().is_some() {
            self.set.panes = write(&self.panes);
        }
        if hand.double_clicked() {
            let up = rects[i].height() > BAR + 1.0;
            if up {
                self.panes[i].full = rects[i].height();
            }
            let to = if up { BAR } else { self.panes[i].full };
            snap::resize(&mut rects, i, to);
            for (w, r) in self.panes.iter_mut().zip(rects) {
                w.rect = r;
            }
            self.set.panes = write(&self.panes);
        }
    }

    /// The corner that makes a window bigger or smaller.
    fn pane_grip(&mut self, ui: &mut egui::Ui, i: usize, all: Rect) {
        let at = Rect::from_min_max(all.max - Vec2::splat(14.0), all.max);
        let r = ui.interact(at, ui.id().with("grip"), Sense::drag());
        let r = r.on_hover_cursor(egui::CursorIcon::ResizeNwSe);
        let line = egui::Stroke::new(1.0, th().weak);
        for d in [4.0, 8.0] {
            let c = all.max - Vec2::splat(3.0);
            ui.painter()
                .line_segment([c - vec2(d, 0.0), c - vec2(0.0, d)], line);
        }
        if let (true, Some(p)) = (r.dragged(), r.interact_pointer_pos()) {
            let least = ALL.iter().find(|a| a.0 == self.panes[i].pane);
            let least = least.map_or([200.0, 90.0], |a| a.3);
            let size = (p - all.min).max(least.into());
            let size = size.round();
            self.panes[i].rect.set_width(size.x);
            self.panes[i].rect.set_height(size.y);
            self.panes[i].full = size.y;
        }
        if r.drag_stopped() {
            self.set.panes = write(&self.panes);
        }
    }

    /// Tell the system where the windows belong now.
    fn place_panes(&mut self, ctx: &egui::Context) {
        for w in self
            .panes
            .iter_mut()
            .filter(|w| w.open && w.rect != w.placed)
        {
            if w.rect.min != w.placed.min {
                ctx.send_viewport_cmd_to(id(w.pane), ViewportCommand::OuterPosition(w.rect.min));
            }
            if w.rect.size() != w.placed.size() {
                ctx.send_viewport_cmd_to(id(w.pane), ViewportCommand::InnerSize(w.rect.size()));
            }
            w.placed = w.rect;
        }
    }

    /// Cover, names, waveform and buttons in little room.
    fn small_player(&mut self, ui: &mut egui::Ui) {
        let song = self.song.as_ref().unwrap();
        ui.spacing_mut().item_spacing.y = 6.0;
        ui.horizontal(|ui| {
            let (art, _) = ui.allocate_exact_size(Vec2::splat(44.0), Sense::hover());
            player::cover(ui.painter(), art, song.cover.as_ref(), &song.title);
            ui.vertical(|ui| {
                ui.spacing_mut().item_spacing.y = 1.0;
                for text in [
                    RichText::new(&song.title).size(17.0),
                    RichText::new(&song.artist),
                ] {
                    ui.add(egui::Label::new(text).truncate().selectable(false));
                }
            });
        });
        self.transport_body(ui);
    }
}

#[cfg(test)]
impl App {
    /// Open small windows without a system to open them.
    pub fn open_for_test(&mut self, open: &[Pane]) {
        for &p in open {
            self.pop_out(p);
        }
    }

    pub fn pane_rect(&self, pane: Pane) -> Rect {
        self.panes.iter().find(|w| w.pane == pane).unwrap().rect
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_remembered_and_nonsense_ignored() {
        let mut all = read("");
        all[2].open = true;
        all[2].rect = all[2].rect.translate(vec2(33.0, -7.0));
        let back = read(&write(&all));
        assert!(back[2].open && !back[0].open);
        assert_eq!(back[2].rect, all[2].rect);
        for bad in ["1,2", "1,NaN,1,1,1,1", "1,9e9,1,1,1,1", ";;;;;;;x"] {
            assert!(read(bad).iter().all(|w| !w.open), "{bad}");
        }
        // Too small to use.
        assert!(read("1,0,0,1,1,1")[0].rect.width() >= 200.0);
    }
}
