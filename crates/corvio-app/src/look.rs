//! Drives the whole app without a window, for tests and for looking at
//! screens. Nothing appears on the desktop and no library is opened but an
//! empty one of its own.
//!
//! `CORVIO_STEPS="click:Sing;wait:1;shot:sing" cargo test look -- --ignored --nocapture`
//! writes `sing.png` into `target/look`. Steps, separated by `;`:
//! `click:name`, `right:name`, `tap:x,y`, `drag:x,y,x,y`, `wheel:x,y,by`,
//! `key:name`, `hold:key,ms`, `type:text`, `wait:secs`, `size:w,h`,
//! `text:part` (prints matching labels), `cost:secs`, `shot:file`.

use std::path::PathBuf;
use std::time::{Duration, Instant};

use egui::{pos2, vec2, Event, Key, Modifiers, PointerButton, Pos2, Vec2};
use egui_kittest::{kittest::Queryable, Harness};

use crate::app::App;

pub struct Look<'a> {
    pub app: Harness<'a, App>,
    /// How long working out each frame took.
    frames: Vec<Duration>,
}

/// Each run gets a folder of its own, never the user's library.
pub fn data_dir() -> PathBuf {
    thread_local! {
        static DIR: PathBuf = {
            use std::sync::atomic::{AtomicU32, Ordering};
            static N: AtomicU32 = AtomicU32::new(0);
            let n = N.fetch_add(1, Ordering::Relaxed);
            let name = format!("corvio-test-{}-{n}", std::process::id());
            let dir = std::env::temp_dir().join(name);
            let _ = std::fs::create_dir_all(&dir);
            dir
        };
    }
    DIR.with(Clone::clone)
}

impl Look<'_> {
    pub fn new() -> Self {
        // A silent engine and a microphone that hears nothing.
        if std::env::var_os("CORVIO_TEST_MIC").is_none() {
            std::env::set_var("CORVIO_TEST_MIC", "none");
        }
        let app = Harness::builder()
            .with_size(vec2(1200.0, 760.0))
            .with_step_dt(1.0 / 60.0)
            .wgpu()
            .build_eframe(|cc| App::new(cc));
        let mut look = Self {
            app,
            frames: Vec::new(),
        };
        look.wait(0.1);
        look
    }

    fn step(&mut self, events: Vec<Event>) {
        self.app.input_mut().events.extend(events);
        let t = Instant::now();
        self.app.step();
        self.frames.push(t.elapsed());
    }

    pub fn wait(&mut self, secs: f64) {
        let until = Instant::now() + Duration::from_secs_f64(secs);
        loop {
            self.step(Vec::new());
            if Instant::now() >= until {
                return;
            }
            std::thread::sleep(Duration::from_millis(12));
        }
    }

    /// Names on the screen that `fits` accepts, with where they are.
    fn names(&self, fits: impl Fn(&str) -> bool) -> Vec<(String, Pos2)> {
        let all = self.app.query_all_by(|_| true);
        all.filter_map(|n| {
            let name = n.label().or_else(|| n.value())?;
            let r = n.raw_bounds()?;
            let at = pos2((r.x0 + r.x1) as f32 * 0.5, (r.y0 + r.y1) as f32 * 0.5);
            fits(&name).then_some((name, at))
        })
        .collect()
    }

    pub fn shows(&self, part: &str) -> bool {
        !self.names(|n| n.contains(part)).is_empty()
    }

    pub fn press(&mut self, at: Pos2, button: PointerButton) {
        let click = |pressed| Event::PointerButton {
            pos: at,
            button,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.step(vec![Event::PointerMoved(at)]);
        self.step(vec![click(true)]);
        self.step(vec![click(false)]);
        self.step(Vec::new());
    }

    pub fn drag(&mut self, a: Pos2, b: Pos2) {
        let click = |pos, pressed| Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        };
        self.step(vec![Event::PointerMoved(a)]);
        self.step(vec![click(a, true)]);
        for k in 1..=8 {
            self.step(vec![Event::PointerMoved(a + (b - a) * k as f32 / 8.0)]);
        }
        self.step(vec![click(b, false)]);
        self.step(Vec::new());
    }

    /// Click what has this name, waiting a little for it to appear.
    pub fn click(&mut self, name: &str) -> bool {
        self.click_with(name, PointerButton::Primary)
    }

    fn click_with(&mut self, name: &str, button: PointerButton) -> bool {
        for _ in 0..40 {
            if let Some((_, at)) = self.names(|n| n == name).into_iter().next() {
                self.press(at, button);
                return true;
            }
            self.wait(0.1);
        }
        false
    }

    pub fn key(&mut self, key: Key, pressed: bool, modifiers: Modifiers) {
        self.app.input_mut().modifiers = modifiers;
        self.step(vec![Event::Key {
            key,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        }]);
        self.app.input_mut().modifiers = Modifiers::NONE;
    }

    pub fn shot(&mut self, file: &str) {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/look");
        let _ = std::fs::create_dir_all(&dir);
        match self.app.render() {
            Ok(i) => i.save(dir.join(format!("{file}.png"))).unwrap(),
            Err(e) => println!("no picture: {e}"),
        }
    }

    pub fn run(&mut self, steps: &str) {
        for s in steps.split(';').filter(|s| !s.is_empty()) {
            let (what, arg) = s.split_once(':').unwrap_or((s, ""));
            let n: Vec<f32> = arg.split(',').filter_map(|x| x.parse().ok()).collect();
            match what {
                "click" if !self.click(arg) => println!("MISSING {arg}"),
                "right" if !self.click_with(arg, PointerButton::Secondary) => {
                    println!("MISSING {arg}");
                }
                "click" | "right" => {}
                "tap" => self.press(pos2(n[0], n[1]), PointerButton::Primary),
                "drag" => self.drag(pos2(n[0], n[1]), pos2(n[2], n[3])),
                "wheel" => {
                    self.step(vec![Event::PointerMoved(pos2(n[0], n[1]))]);
                    self.step(vec![Event::MouseWheel {
                        unit: egui::MouseWheelUnit::Point,
                        delta: vec2(0.0, n[2]),
                        modifiers: Modifiers::NONE,
                    }]);
                    self.wait(0.2);
                }
                "key" => {
                    let mut m = Modifiers::NONE;
                    let mut parts = arg.split('+').collect::<Vec<_>>();
                    let name = parts.pop().unwrap_or_default();
                    m.ctrl = parts.contains(&"Ctrl");
                    m.command = m.ctrl;
                    m.shift = parts.contains(&"Shift");
                    let key = Key::from_name(name).expect("no such key");
                    self.key(key, true, m);
                    self.key(key, false, m);
                }
                "hold" => {
                    let (name, ms) = arg.split_once(',').expect("hold:key,ms");
                    let key = Key::from_name(name).expect("no such key");
                    self.key(key, true, Modifiers::NONE);
                    self.wait(ms.parse::<f64>().unwrap() / 1000.0);
                    self.key(key, false, Modifiers::NONE);
                }
                "type" => self.step(vec![Event::Text(arg.into())]),
                "wait" => self.wait(n[0] as f64),
                "size" => {
                    self.app.set_size(Vec2::new(n[0], n[1]));
                    self.wait(0.05);
                }
                "text" => {
                    let found = self.names(|x| x.contains(arg));
                    let found: Vec<String> = found.into_iter().map(|x| x.0).collect();
                    println!("{arg}: {found:?}");
                }
                "cost" => {
                    self.frames.clear();
                    self.wait(n[0] as f64);
                    self.frames.sort();
                    let ms = |k: usize| self.frames[k].as_secs_f64() * 1000.0;
                    let len = self.frames.len();
                    println!(
                        "a frame takes {:.2} ms, the slowest 1% {:.2} ms",
                        ms(len / 2),
                        ms(len * 99 / 100)
                    );
                }
                "shot" => self.shot(arg),
                _ => println!("no such step: {what}"),
            }
        }
    }
}

#[test]
#[ignore = "for looking at screens, see the top of this file"]
fn look() {
    let steps = std::env::var("CORVIO_STEPS").unwrap_or_default();
    Look::new().run(&steps);
}

#[test]
fn every_screen_opens() {
    let mut app = Look::new();
    for (tab, shows) in [
        ("Library", "No music folders"),
        ("Sing", "Open file"),
        ("Words", "Words"),
        ("Recordings", "Recordings"),
        ("Review", "Review"),
        ("Settings", "Theme"),
    ] {
        assert!(app.click(tab), "no button {tab}");
        app.wait(0.05);
        assert!(app.shows(shows), "{tab} shows no {shows}");
    }
}
