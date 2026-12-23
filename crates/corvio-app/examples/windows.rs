//! What do separate windows cost? Opens some, all moving, for six seconds and
//! prints the processor time they take; with `stay` they stay. Drag a title bar; double-click rolls it up.
//!
//! `windows one` one large window, `windows split 4` four windows drawn
//! together, `windows alone 4` four that redraw by themselves, and
//! `windows alone 4 quiet` the same with only the first one moving.

#[path = "../src/snap.rs"]
#[allow(dead_code)]
mod snap;

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Vec2, ViewportBuilder, ViewportCommand};

const BAR: f32 = 26.0;

struct Win {
    rect: Rect,
    full: f32,
    grab: Option<Vec2>,
    placed: Rect,
    frames: u32,
}

/// Write to the file named in `WINDOWS_LOG`, for testing.
fn log(line: &str) {
    if let Some(f) = std::env::var_os("WINDOWS_LOG") {
        let f = std::fs::OpenOptions::new()
            .append(true)
            .create(true)
            .open(f);
        let _ =
            f.and_then(|mut f| std::io::Write::write_all(&mut f, format!("{line}\n").as_bytes()));
    }
}

/// Processor time this program has used.
fn cpu_secs() -> f32 {
    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentProcess() -> isize;
        fn GetProcessTimes(p: isize, a: *mut u64, b: *mut u64, c: *mut u64, d: *mut u64) -> i32;
    }
    let mut t = [0u64; 4];
    let [a, b, kernel, user] = &mut t;
    unsafe { GetProcessTimes(GetCurrentProcess(), a, b, kernel, user) };
    (t[2] + t[3]) as f32 / 1e7
}

struct Demo {
    all: Arc<Mutex<Vec<Win>>>,
    alone: bool,
    /// All but the first draw four times a second only.
    quiet: bool,
    began: Instant,
    /// When measuring began, and the processor time used until then.
    start: Option<(f32, f32)>,
    quit: bool,
}

fn body(ui: &mut egui::Ui, n: usize) {
    let t = ui.input(|i| i.time) as f32;
    let r = ui.max_rect();
    let p = ui.painter();
    for k in 0..n {
        let x = r.left() + (k as f32 * 37.0 + t * 60.0).rem_euclid(r.width());
        let y = r.top() + (k as f32 * 53.0).rem_euclid(r.height());
        let bar = Rect::from_min_size(Pos2::new(x, y), Vec2::new(30.0, 8.0));
        p.rect_filled(bar, 2.0, Color32::from_rgb(255, 170, 60));
        if k % 6 == 0 {
            let font = egui::FontId::proportional(14.0);
            p.text(
                bar.min,
                egui::Align2::LEFT_BOTTOM,
                "word",
                font,
                Color32::GRAY,
            );
        }
    }
}

fn window(ctx: &egui::Context, all: &Mutex<Vec<Win>>, i: usize) {
    let frame = egui::Frame::new().fill(Color32::from_gray(18));
    egui::CentralPanel::default().frame(frame).show(ctx, |ui| {
        let mut all = all.lock().unwrap();
        all[i].frames += 1;
        let r = ui.max_rect();
        let bar = Rect::from_min_size(r.min, Vec2::new(r.width(), BAR));
        ui.painter().rect_filled(bar, 0.0, Color32::from_gray(45));
        let font = egui::FontId::proportional(14.0);
        let at = bar.left_center() + Vec2::new(8.0, 0.0);
        ui.painter().text(
            at,
            egui::Align2::LEFT_CENTER,
            format!("Window {i}"),
            font,
            Color32::WHITE,
        );
        let hand = ui.interact(bar, ui.id().with("bar"), Sense::click_and_drag());
        let (outer, screen) = ctx.input(|x| (x.viewport().outer_rect, x.viewport().monitor_size));
        if let (true, Some(p)) = (hand.drag_started(), hand.interact_pointer_pos()) {
            all[i].grab = Some(p.to_vec2());
            log(&format!("{i} taken at {p:?}, window {outer:?}"));
        }
        if let (Some(grab), Some(p), Some(o)) = (all[i].grab, hand.interact_pointer_pos(), outer) {
            let to = o.min + p.to_vec2() - grab;
            let screen = Rect::from_min_size(Pos2::ZERO, screen.unwrap_or(Vec2::splat(1e4)));
            let mut others: Vec<Rect> = all.iter().map(|w| w.rect).collect();
            // The first window takes the ones docked to it along.
            let along = if i == 0 {
                snap::group(&others, 0)
            } else {
                vec![i]
            };
            let size = others[i].size();
            let free: Vec<Rect> = (0..others.len())
                .filter(|k| !along.contains(k))
                .map(|k| others[k])
                .collect();
            let new = snap::snap(Rect::from_min_size(to, size), &free, screen);
            let by = new.min - others[i].min;
            for k in along {
                others[k] = others[k].translate(by);
                all[k].rect = others[k];
            }
        }
        if !hand.dragged() {
            all[i].grab = None;
        }
        if hand.double_clicked() {
            let mut rects: Vec<Rect> = all.iter().map(|w| w.rect).collect();
            let up = rects[i].height() > BAR + 1.0;
            let to = if up { BAR } else { all[i].full };
            snap::resize(&mut rects, i, to);
            all.iter_mut().zip(rects).for_each(|(w, r)| w.rect = r);
        }
        drop(all);
        let rest = Rect::from_min_max(Pos2::new(r.left(), bar.bottom()), r.max);
        if rest.height() > 5.0 {
            body(
                &mut ui.new_child(egui::UiBuilder::new().max_rect(rest)),
                120,
            );
        }
    });
}

fn id(i: usize) -> egui::ViewportId {
    if i == 0 {
        egui::ViewportId::ROOT
    } else {
        egui::ViewportId::from_hash_of(i)
    }
}

impl eframe::App for Demo {
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let n = {
            let mut all = self.all.lock().unwrap();
            for (i, w) in all.iter_mut().enumerate() {
                if w.rect != w.placed {
                    if w.rect.min != w.placed.min {
                        ctx.send_viewport_cmd_to(id(i), ViewportCommand::OuterPosition(w.rect.min));
                    }
                    if w.rect.size() != w.placed.size() {
                        ctx.send_viewport_cmd_to(id(i), ViewportCommand::InnerSize(w.rect.size()));
                    }
                    w.placed = w.rect;
                    log(&format!("{i} {:?}", w.rect));
                }
            }
            let secs = self.began.elapsed().as_secs_f32();
            if secs > 2.0 && self.start.is_none() {
                self.start = Some((secs, cpu_secs()));
                all.iter_mut().for_each(|w| w.frames = 0);
            }
            if let Some((from, used)) = self.start.filter(|s| self.quit && secs > s.0 + 4.0) {
                let len = secs - from;
                let fps = all.iter().map(|w| format!("{:.0}", w.frames as f32 / len));
                let fps = fps.collect::<Vec<_>>().join(" ");
                let used = (cpu_secs() - used) / len * 100.0;
                println!("{used:.0}% of a core, frames a second: {fps}");
                std::process::exit(0);
            }
            all.len()
        };
        let tick = Duration::from_secs_f64(1.0 / 30.0 + 1.0 / 60.0);
        for i in 1..n {
            let all = self.all.clone();
            let (at, size) = {
                let w = &all.lock().unwrap()[i];
                (w.rect.min, w.rect.size())
            };
            let first = ctx.cumulative_pass_nr() < 3;
            let mut b = ViewportBuilder::default()
                .with_title(format!("w{i}"))
                .with_decorations(false)
                .with_taskbar(false);
            if first {
                b = b.with_position(at).with_inner_size(size);
            }
            let tick = if self.quiet {
                Duration::from_millis(250)
            } else {
                tick
            };
            if self.alone {
                ctx.show_viewport_deferred(id(i), b, move |ctx, _| {
                    window(ctx, &all, i);
                    ctx.request_repaint_after(tick);
                });
            } else {
                ctx.show_viewport_immediate(id(i), b, |ctx, _| window(ctx, &all, i));
            }
        }
        window(ctx, &self.all, 0);
        ctx.request_repaint_after(tick);
    }
}

fn main() -> eframe::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let kind = args.first().map_or("split", |s| s.as_str());
    let n = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(4);
    let sizes: Vec<Vec2> = match kind {
        "one" => vec![Vec2::new(1200.0, 760.0)],
        _ => (0..n).map(|_| Vec2::new(560.0, 240.0)).collect(),
    };
    let mut wins = Vec::new();
    for (i, s) in sizes.iter().enumerate() {
        let at = Pos2::new(60.0 + (i % 2) as f32 * s.x, 60.0 + (i / 2) as f32 * s.y);
        let rect = Rect::from_min_size(at, *s);
        wins.push(Win {
            rect,
            full: s.y,
            grab: None,
            placed: rect,
            frames: 0,
        });
    }
    let first = wins[0].rect;
    let options = eframe::NativeOptions {
        viewport: ViewportBuilder::default()
            .with_decorations(false)
            .with_position(first.min)
            .with_inner_size(first.size()),
        vsync: !args.iter().any(|a| a == "free"),
        ..Default::default()
    };
    let demo = Demo {
        all: Arc::new(Mutex::new(wins)),
        alone: kind == "alone",
        quiet: args.iter().any(|a| a == "quiet"),
        began: Instant::now(),
        start: None,
        quit: !args.iter().any(|a| a == "stay") && std::env::var_os("WINDOWS_LOG").is_none(),
    };
    log("started");
    eframe::run_native("Corvio windows", options, Box::new(|_| Ok(Box::new(demo))))
}
