//! The Sing screen: listen, sing along with live pitch, or learn by line.
//!
//! One rule runs through it: yellow is the song, teal is you.

use super::*;
use corvio_core::practice::coach::note_name;
use corvio_core::practice::take::{self, LineScore, LivePitch, Note, Point, Take};

use crate::widgets::{MISS, SONG, YOU};

#[derive(PartialEq, Clone, Copy)]
pub(super) enum Way {
    Listen,
    Along,
    Learn,
}

/// The melody and word times of the whole song.
#[derive(Default)]
pub(super) struct SongMap {
    notes: Vec<Note>,
    notes_rx: Option<Receiver<Vec<Note>>>,
    words: Vec<WordTick>,
    /// The lines `words` was made from.
    made_from: Vec<lrc::LyricLine>,
}

/// A recording in progress.
pub(super) struct Singing {
    mic: ManuallyDrop<Recorder>,
    rec: Vec<f32>,
    live: LivePitch,
    trace: Vec<Point>,
    start: f64,
    speed: f64,
    started: std::time::Instant,
    /// Seconds recorded minus seconds played, sampled every frame.
    lead: Vec<f64>,
    seen: u64,
    heard: bool,
}

pub(super) struct Finished {
    take: Take,
    trace: Vec<Point>,
    lines: Vec<LineScore>,
    mix: Option<SharedTrack>,
    rx: Option<Receiver<Analysis>>,
    saved: Option<PathBuf>,
}

type Analysis = (Vec<Point>, Vec<LineScore>, SharedTrack);

/// Microphone and playback delay that can't be measured, in seconds.
const DEVICE_DELAY: f64 = 0.04;
/// Hear this much of the song before the line you start from.
const RUN_UP: f64 = 3.0;

/// "2 lower", "Original", "1 higher".
fn key_text(k: i32) -> String {
    match k {
        0 => "Original".into(),
        k if k < 0 => format!("{} lower", -k),
        k => format!("{k} higher"),
    }
}

fn score_color(s: f32) -> Color32 {
    if s >= 65.0 {
        YOU
    } else {
        MISS
    }
}

impl SongMap {
    pub(super) fn busy(&self) -> bool {
        self.notes_rx.is_some()
    }
}

impl Finished {
    pub(super) fn end(&self) -> f64 {
        self.take.end
    }
}

impl Singing {
    pub(super) fn level(&self) -> f32 {
        self.mic.level()
    }
}

impl App {
    // ---- the song's melody and words -----------------------------------------------

    pub(super) fn start_song_map(&mut self) {
        let Some(s) = &self.song else { return };
        let (tx, rx) = channel();
        let (guide, env, sr) = (s.guide.clone(), s.vocal_env.clone(), s.sample_rate);
        std::thread::spawn(move || {
            let _ = tx.send(take::melody(&guide, sr, &env));
        });
        self.map = SongMap {
            notes_rx: Some(rx),
            ..Default::default()
        };
        self.finished_take = None;
        self.hearing_take = false;
    }

    pub(super) fn update_song_map(&mut self) {
        if let Some(Ok(n)) = self.map.notes_rx.as_ref().map(|rx| rx.try_recv()) {
            self.map.notes = n;
            self.map.notes_rx = None;
        }
        let Some(s) = &self.song else { return };
        if self.map.made_from != self.lyrics.lines {
            self.map.made_from = self.lyrics.lines.clone();
            self.map.words = self
                .lyrics
                .lines
                .iter()
                .flat_map(|l| coach::word_ticks(l, &s.vocal_env))
                .collect();
        }
    }

    // ---- microphone ----------------------------------------------------------------

    pub(super) fn open_mic(&mut self) -> Option<ManuallyDrop<Recorder>> {
        if let Some(m) = self.mic.take() {
            return Some(m);
        }
        // Testing without a device: "hear" a recording instead.
        if let Some(p) = std::env::var_os("CORVIO_TEST_MIC") {
            let (b, _) = decode_file(Path::new(&p)).ok()?;
            return Some(ManuallyDrop::new(Recorder::simulated(
                b.to_mono(),
                b.sample_rate,
            )));
        }
        match Recorder::new() {
            Ok(r) => Some(ManuallyDrop::new(r)),
            Err(e) => {
                self.status = format!("Can't use the microphone: {e:#}. Plug one in, or check Windows Settings > Privacy > Microphone.");
                None
            }
        }
    }

    fn set_checking(&mut self, on: bool) {
        self.checking = None;
        if on {
            if let Some(mut m) = self.open_mic() {
                m.clear();
                self.checking = Some(LivePitch::new(m.sample_rate()));
                self.mic = Some(m);
            }
        }
    }

    // ---- singing along -------------------------------------------------------------

    pub(super) fn start_singing(&mut self, from: f64) {
        let Some(duration) = self.song.as_ref().map(|s| s.duration) else {
            return;
        };
        self.leave_take();
        if self.engine.is_none() {
            self.status =
                "No speakers or headphones found, so there is nothing to sing along to.".into();
            return;
        }
        let Some(mut mic) = self.open_mic() else {
            return;
        };
        self.checking = None;
        self.finished_take = None;
        self.loop_line = false;
        let start = from.max(0.0);
        let region = Region {
            start: self.secs_to_frame(start),
            end: self.secs_to_frame(duration),
            mode: RegionMode::Once,
        };
        let seen = self
            .engine
            .as_ref()
            .map_or(0, |e| e.status().segments_finished());
        mic.clear();
        self.send(Command::PlayRegion(region));
        self.singing = Some(Singing {
            live: LivePitch::new(mic.sample_rate()),
            mic,
            rec: Vec::new(),
            trace: Vec::new(),
            start,
            speed: self.speed,
            started: std::time::Instant::now(),
            lead: Vec::new(),
            seen,
            heard: false,
        });
        self.status = "Recording. Use headphones, so the microphone hears only you.".into();
    }

    pub(super) fn tick_singing(&mut self) {
        if let (Some(live), Some(m)) = (&mut self.checking, &mut self.mic) {
            let mut buf = Vec::new();
            m.drain(&mut buf);
            live.feed(&buf);
        }
        let pos = self.position_secs();
        let playing = self.is_playing();
        let ended = match (&mut self.singing, &self.engine) {
            (Some(s), Some(e)) => {
                let n = s.rec.len();
                s.mic.drain(&mut s.rec);
                s.live.feed(&s.rec[n..]);
                s.heard |= s.mic.level() > 0.02;
                if playing && pos > s.start {
                    if let Some(p) = s.live.midi {
                        s.trace.push((pos - 0.05 * s.speed, p));
                    }
                    let recorded = s.rec.len() as f64 / s.mic.sample_rate() as f64;
                    s.lead.push(recorded - (pos - s.start) / s.speed);
                }
                e.status().segments_finished() > s.seen
            }
            _ => false,
        };
        if ended {
            self.stop_singing();
        }
        let done = self
            .finished_take
            .as_ref()
            .and_then(|f| f.rx.as_ref()?.try_recv().ok());
        if let (Some((trace, lines, mix)), Some(f)) = (done, &mut self.finished_take) {
            f.trace = trace;
            f.lines = lines;
            f.mix = Some(mix.clone());
            f.rx = None;
            if self.hearing_take {
                // Re-timed while listening: carry on with the new version.
                if let Some(e) = &mut self.engine {
                    let at = e.status().position();
                    e.load(mix);
                    e.send(Command::Seek(at));
                    e.send(Command::Play);
                }
            }
        }
    }

    pub(super) fn stop_singing(&mut self) {
        let Some(mut s) = self.singing.take() else {
            return;
        };
        let end = self.position_secs();
        self.send(Command::Pause);
        self.send(Command::SetRegion(None));
        s.lead.sort_by(f64::total_cmp);
        let lead = s.lead.get(s.lead.len() / 2).copied().unwrap_or(0.0);
        let sr = s.mic.sample_rate();
        self.mic = Some(s.mic);
        if s.rec.len() < sr as usize || end - s.start < 1.0 {
            self.status = "Too short to keep. Press Record and sing at least one line.".into();
            return;
        }
        self.finished_take = Some(Finished {
            take: Take {
                voice: Arc::new(s.rec),
                voice_sr: sr,
                start: s.start,
                end,
                speed: s.speed,
                key: self.pitch,
                shift: lead + DEVICE_DELAY + self.my_delay,
            },
            trace: s.trace,
            lines: Vec::new(),
            mix: None,
            rx: None,
            saved: None,
        });
        self.analyse_take();
        self.status = "Take finished.".into();
    }

    fn analyse_take(&mut self) {
        let (Some(f), Some(song)) = (&mut self.finished_take, &self.song) else {
            return;
        };
        let (tx, rx) = channel();
        let (t, notes, track) = (f.take.clone(), self.map.notes.clone(), song.track.clone());
        let spans: Vec<_> = (0..self.lyrics.lines.len())
            .map(|i| self.lyrics.span(i).unwrap_or((-1.0, -1.0)))
            .collect();
        let quiet = song.karaoke_ok;
        std::thread::spawn(move || {
            let pitch = t.pitch();
            let lines = t.score(&pitch, &notes, &spans);
            // Your own voice over the quiet-singer version, where there is one.
            let backing = if quiet {
                &track.karaoke
            } else {
                &track.original
            };
            let mix = Arc::new(t.mix(backing));
            let _ = tx.send((pitch, lines, mix));
        });
        f.rx = Some(rx);
        f.saved = None;
    }

    pub(super) fn hear_take(&mut self, from: f64) {
        let Some(mix) = self.finished_take.as_ref().and_then(|f| f.mix.clone()) else {
            return;
        };
        if !self.hearing_take {
            self.hearing_take = true;
            if let Some(e) = &mut self.engine {
                e.load(mix);
            }
            self.send(Command::SetSpeed(1.0));
            self.send(Command::SetPitch(0.0));
            self.send(Command::SetVocal(if self.only_me {
                VocalMode::Karaoke
            } else {
                VocalMode::Original
            }));
        }
        self.seek_secs(from);
        self.send(Command::Play);
    }

    /// Go back from the recording to the song itself.
    pub(super) fn leave_take(&mut self) {
        if !std::mem::take(&mut self.hearing_take) {
            return;
        }
        let track = self.song.as_ref().map(|s| s.track.clone());
        if let (Some(e), Some(t)) = (&mut self.engine, track) {
            e.load(t);
        }
        self.send(Command::SetSpeed(self.speed));
        self.send(Command::SetPitch(self.pitch as f64));
        self.send(Command::SetVocal(self.vocal));
        self.apply_loop();
    }

    /// Song time and speed of the recording being played back, if any.
    pub(super) fn take_clock(&self) -> Option<(f64, f64)> {
        let f = self.finished_take.as_ref().filter(|_| self.hearing_take)?;
        Some((f.take.start, f.take.speed))
    }

    fn save_take(&mut self) {
        let (Some(f), Some(song)) = (&mut self.finished_take, &self.song) else {
            return;
        };
        let Some(mix) = &f.mix else { return };
        let dir = recordings_dir();
        let clean: String = song
            .title
            .chars()
            .map(|c| if "<>:\"/\\|?*".contains(c) { '_' } else { c })
            .collect();
        let path = (1..)
            .map(|n| dir.join(format!("{clean} (take {n}).wav")))
            .find(|p| !p.exists())
            .unwrap();
        let res = std::fs::create_dir_all(&dir)
            .map_err(Into::into)
            .and_then(|()| take::write_wav(&path, &mix.original));
        self.status = match res {
            Ok(()) => {
                let s = format!("Saved {}", path.display());
                f.saved = Some(path);
                s
            }
            Err(e) => format!("Could not save the recording: {e}"),
        };
    }

    /// What Space and the big button do.
    pub(super) fn main_action(&mut self) {
        if self.song.is_none() || self.practice.is_some() {
            return;
        }
        match self.way {
            Way::Along if self.singing.is_some() => self.stop_singing(),
            Way::Along if self.hearing_take => self.toggle_play(),
            Way::Along => self.start_singing(0.0),
            Way::Learn => self.drill_line(self.selected.unwrap_or(0)),
            Way::Listen => self.toggle_play(),
        }
    }

    // ---- the screen ----------------------------------------------------------------

    pub(super) fn sing_screen(&mut self, ctx: &egui::Context) {
        if self.song.is_none() {
            egui::CentralPanel::default().show(ctx, |ui| self.welcome(ui));
            return;
        }
        egui::TopBottomPanel::bottom("player")
            .frame(
                egui::Frame::new()
                    .fill(widgets::PANEL)
                    .inner_margin(egui::Margin::symmetric(20, 12)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| self.player_bar(ui));
        egui::SidePanel::left("lines")
            .default_width(300.0)
            .width_range(220.0..=460.0)
            .frame(
                egui::Frame::new()
                    .fill(widgets::PANEL)
                    .inner_margin(egui::Margin::same(14)),
            )
            .show_separator_line(false)
            .show(ctx, |ui| self.line_list(ui));
        egui::CentralPanel::default()
            .frame(
                egui::Frame::new()
                    .fill(widgets::BACK)
                    .inner_margin(egui::Margin::symmetric(24, 18)),
            )
            .show(ctx, |ui| {
                self.ways(ui);
                ui.add_space(14.0);
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        self.stage(ui);
                    });
            });
    }

    fn welcome(&mut self, ui: &mut egui::Ui) {
        let side = (ui.available_height() * 0.42).clamp(120.0, 320.0);
        ui.vertical_centered(|ui| {
            ui.add_space(ui.available_height() * 0.07);
            if self.crow.show != Show::Hidden {
                let (r, p) = ui.allocate_painter(Vec2::splat(side), egui::Sense::hover());
                self.crow.paint(&p, r.rect);
            }
            ui.label(RichText::new("Everyone starts with a caw.").font(widgets::lyric_font(34.0)));
            ui.add_space(6.0);
            ui.label("Pick a song, sing along, and see how close you were.");
            ui.add_space(18.0);
            if self.loading.is_some() {
                ui.spinner();
                return;
            }
            let size = Vec2::new(230.0, 44.0);
            if ui
                .add(widgets::main_button("Open a song", SONG).min_size(size))
                .clicked()
            {
                self.open_song_dialog();
            }
            ui.add_space(4.0);
            if ui
                .add(egui::Button::new("Try the demo song").min_size(size))
                .clicked()
            {
                self.open_demo();
            }
            ui.add_space(4.0);
            if ui
                .add(egui::Button::new("Choose from my library").min_size(size))
                .clicked()
            {
                self.tab = Tab::Library;
            }
        });
    }

    fn open_demo(&mut self) {
        let dir = data_dir().join("Demo");
        let song = dir.join("Corvio Demo - Line by Line.flac");
        let res = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&song, include_bytes!("../../assets/demo.flac")))
            .and_then(|()| {
                let words = include_bytes!("../../../../demo/Corvio Demo - Line by Line.lrc");
                std::fs::write(song.with_extension("lrc"), words)
            });
        match res {
            Ok(()) => self.open_song(song),
            Err(e) => self.status = format!("Could not unpack the demo song: {e}"),
        }
    }

    /// The three things you can do with a song.
    fn ways(&mut self, ui: &mut egui::Ui) {
        let busy = self.singing.is_some() || self.practice.is_some();
        let before = self.way;
        // In a short window, give the room to the melody and the words.
        let short = ui.available_height() < 420.0;
        ui.columns(3, |c| {
            for (ui, (way, name, about)) in c.iter_mut().zip([
                (Way::Listen, "Listen", "Play the song and follow the words"),
                (
                    Way::Along,
                    "Sing along",
                    "Karaoke: record yourself, see your pitch",
                ),
                (
                    Way::Learn,
                    "Learn by line",
                    "The crow teaches you one line at a time",
                ),
            ]) {
                let on = self.way == way;
                let size = Vec2::new(ui.available_width(), if short { 38.0 } else { 58.0 });
                let r = ui
                    .add_enabled_ui(on || !busy, |ui| {
                        let (rect, r) = ui.allocate_exact_size(size, egui::Sense::click());
                        r.widget_info(|| {
                            egui::WidgetInfo::selected(
                                egui::WidgetType::RadioButton,
                                true,
                                on,
                                name,
                            )
                        });
                        let color = if way == Way::Listen { SONG } else { YOU };
                        let p = ui.painter();
                        let fill = if on || r.hovered() {
                            widgets::RAISED
                        } else {
                            widgets::PANEL
                        };
                        p.rect_filled(rect, 8.0, fill);
                        if on {
                            let bar =
                                egui::Rect::from_min_size(rect.left_top(), Vec2::new(5.0, size.y));
                            p.rect_filled(
                                bar,
                                egui::CornerRadius {
                                    nw: 8,
                                    sw: 8,
                                    ne: 0,
                                    se: 0,
                                },
                                color,
                            );
                        }
                        if r.has_focus() {
                            p.rect_stroke(
                                rect,
                                8.0,
                                egui::Stroke::new(2.0, color),
                                egui::StrokeKind::Inside,
                            );
                        }
                        let text = ui.visuals().text_color();
                        let weak = ui.visuals().weak_text_color();
                        let at = rect.left_top() + Vec2::new(18.0, 10.0);
                        let dim = if ui.is_enabled() { 1.0 } else { 0.4 };
                        p.text(
                            at,
                            egui::Align2::LEFT_TOP,
                            name,
                            egui::FontId::proportional(18.0),
                            text.gamma_multiply(dim),
                        );
                        if !short {
                            let p = p.with_clip_rect(rect.shrink(8.0));
                            p.text(
                                at + Vec2::new(0.0, 23.0),
                                egui::Align2::LEFT_TOP,
                                about,
                                egui::FontId::proportional(13.0),
                                weak.gamma_multiply(dim),
                            );
                        }

                        r
                    })
                    .inner;
                if r.clicked() {
                    self.way = way;
                }
            }
        });
        if self.way != before {
            self.leave_take();
            self.set_checking(false);
            self.send(Command::Pause);
        }
    }

    fn stage(&mut self, ui: &mut egui::Ui) {
        if let Some(next) = self.tap_sync {
            self.tap_banner(ui, next);
        }
        let coaching = self.way == Way::Learn;
        // Instruction, with the crow saying it.
        let bird = (ui.available_height() * 0.17).clamp(52.0, 92.0);
        ui.horizontal(|ui| {
            if self.crow.show != Show::Hidden {
                let (r, p) = ui.allocate_painter(Vec2::splat(bird), egui::Sense::hover());
                self.crow.paint(&p, r.rect);
            }
            ui.vertical(|ui| {
                ui.add_space((bird - 52.0) * 0.5);
                let (head, sub) = self.crow_says();
                ui.label(RichText::new(head).size(20.0));
                ui.label(RichText::new(sub).weak());
            });
        });
        ui.add_space(8.0);

        let height = (ui.available_height() * 0.45).clamp(130.0, 340.0);
        let size = Vec2::new(ui.available_width(), height);
        if coaching {
            self.coach_lane(ui, size);
            self.coach_controls(ui);
            return;
        }
        if self.way == Way::Along {
            self.take_panel(ui);
        }
        self.melody_lane(ui, size);
        ui.add_space(12.0);
        self.big_words(ui);
    }

    fn crow_says(&self) -> (String, String) {
        if self.way == Way::Learn {
            let sub = match &self.practice {
                Some(p) => {
                    let (step, steps) = p.session.step_progress();
                    let (u, n) = p.session.unit_progress();
                    let mut s = format!(
                        "Step {} of {steps}, at {:.0}% speed. Try {}.",
                        step + 1,
                        p.session.speed() * 100.0,
                        p.session.attempts() + 1
                    );
                    if n > 1 {
                        s = format!("Line {} of {n}. {s}", u + 1);
                    }
                    s
                }
                None => "First say it in rhythm, then hold one note, then sing the tune.".into(),
            };
            return (self.coach_text(), sub);
        }
        if self.way == Way::Listen {
            let next = "When you know how it goes, choose Sing along.";
            return ("Listen, and follow the yellow notes.".into(), next.into());
        }
        if let Some(s) = &self.singing {
            if s.rec.is_empty() && s.started.elapsed() > Duration::from_millis(1500) {
                return (
                    "No sound is coming from your microphone.".into(),
                    "Check Windows Settings > Privacy > Microphone, and that the right one is the default.".into(),
                );
            }
            let head = if !s.heard && s.started.elapsed() > Duration::from_secs(8) {
                "I can hardly hear you. Move closer to the microphone."
            } else {
                "Recording. Keep the teal line on the yellow notes."
            };
            return (
                head.into(),
                "Any octave counts. Press Stop when you have had enough.".into(),
            );
        }
        if let Some(live) = &self.checking {
            return match live.midi {
                Some(p) => (
                    format!("That was {}.", note_name(p.round() as i32)),
                    "Your microphone works. The teal line shows the pitch you are singing.".into(),
                ),
                None => (
                    "Sing or hum any note.".into(),
                    "I'll tell you which one it is.".into(),
                ),
            };
        }
        match &self.finished_take {
            Some(f) if f.rx.is_some() => ("Listening back to that.".into(), String::new()),
            Some(f) if f.lines.is_empty() => (
                "Got it. There is no line score for this one.".into(),
                "A line is scored when you sing all of it and its melody could be found.".into(),
            ),
            Some(f) => {
                let avg = f.lines.iter().map(|l| l.score).sum::<f32>() / f.lines.len() as f32;
                let head = match avg {
                    a if a >= 85.0 => "That was the song.",
                    a if a >= 65.0 => "Good. Most of it was on the tune.",
                    a if a >= 40.0 => "The tune is coming through.",
                    _ => "Everyone starts with a caw. Go again.",
                };
                (
                    head.into(),
                    "Play it back, or work on the line that needs it most.".into(),
                )
            }
            None => (
                "Press Record and sing.".into(),
                "Wear headphones. Yellow is the song's tune and teal is your voice.".into(),
            ),
        }
    }

    /// The song's melody scrolling by, with your pitch drawn over it.
    fn melody_lane(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let pos = self.position_secs();
        let trace: &[Point] = match (&self.singing, &self.finished_take) {
            (Some(s), _) => &s.trace,
            (None, Some(f)) if self.way == Way::Along => &f.trace,
            _ => &[],
        };
        let key = self
            .finished_take
            .as_ref()
            .filter(|_| self.hearing_take)
            .map_or(self.pitch, |f| f.take.key);
        let live = match (&self.singing, &self.checking) {
            (Some(s), _) => s.live.midi,
            (_, Some(c)) => c.midi,
            _ => None,
        };
        let empty = if self.map.notes_rx.is_some() {
            "Finding the melody..."
        } else {
            "No clear melody found in this song. You can still record and hear yourself."
        };
        widgets::melody(
            ui,
            &widgets::Melody {
                notes: &self.map.notes,
                words: &self.map.words,
                trace,
                key,
                pos,
                live,
                empty,
            },
            size,
        );
    }

    /// The line being sung, large, and the one after it.
    fn big_words(&mut self, ui: &mut egui::Ui) {
        if self.lyrics.lines.is_empty() {
            let looking = self.lyrics_rx.is_some();
            ui.vertical_centered(|ui| {
                ui.label(if looking {
                    "Looking for the words online..."
                } else {
                    "No words for this song yet."
                });
                if !looking {
                    ui.horizontal(|ui| {
                        ui.add_space((ui.available_width() - 270.0).max(0.0) / 2.0);
                        if ui.button("Search online").clicked() {
                            self.open_lyrics_search();
                        }
                        if ui.button("Paste them").clicked() {
                            self.paste_open = true;
                        }
                    });
                }
            });
            return;
        }
        let pos = self.position_secs();
        let synced = self.lyrics.is_synced();
        let now = if synced {
            self.lyrics.line_at(pos)
        } else {
            self.selected
        };
        let next = match now {
            Some(i) => i + 1,
            None if synced => self
                .lyrics
                .lines
                .iter()
                .position(|l| l.start.is_some_and(|s| s > pos))
                .unwrap_or(usize::MAX),
            None => 0,
        };
        let text = ui.visuals().text_color();
        ui.vertical_centered(|ui| {
            let mut job = egui::text::LayoutJob::default();
            job.halign = Align::Center;
            let mut add = |t: &str, c: Color32| {
                let format = egui::TextFormat {
                    font_id: widgets::lyric_font(36.0),
                    color: c,
                    ..Default::default()
                };
                job.append(t, 0.0, format);
            };
            match now.and_then(|i| self.lyrics.lines.get(i)) {
                Some(l) if l.words.is_empty() => add(&l.text, if synced { SONG } else { text }),
                Some(l) => {
                    for (k, w) in l.words.iter().enumerate() {
                        if k > 0 {
                            add(" ", text);
                        }
                        add(w.text.trim(), if w.start <= pos { SONG } else { text });
                    }
                }
                None => add(" ", text),
            }
            ui.label(job);
            let after = self.lyrics.lines.get(next).map_or(" ", |l| l.text.as_str());
            ui.label(RichText::new(after).font(widgets::lyric_font(22.0)).weak());
        });
    }

    fn take_panel(&mut self, ui: &mut egui::Ui) {
        let Some(f) = &self.finished_take else { return };
        if self.singing.is_some() {
            return;
        }
        let worst = f
            .lines
            .iter()
            .min_by(|a, b| a.score.total_cmp(&b.score))
            .copied();
        let (ready, saved, start) = (f.mix.is_some(), f.saved.is_some(), f.take.start);
        let average = f.lines.iter().map(|l| l.score).sum::<f32>() / f.lines.len().max(1) as f32;
        let mut hear = None;
        let (mut save, mut nudge, mut solo) = (false, 0.0, false);
        let mut drill = None;
        egui::Frame::new().fill(widgets::PANEL).corner_radius(8.0).inner_margin(16.0).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 10.0;
                if worst.is_some() {
                    ui.label(RichText::new(format!("{average:.0}")).font(widgets::lyric_font(40.0)).color(score_color(average)))
                        .on_hover_text("Out of 100: how much of the melody you sang on the right note, in any octave.");
                }
                let playing = self.hearing_take && self.is_playing();
                let label = if playing { "Pause my take" } else { "Play my take" };
                if ui.add_enabled(ready, widgets::main_button(label, YOU).min_size(Vec2::new(130.0, 36.0))).clicked() {
                    hear = Some(start);
                }
                solo = ui.checkbox(&mut self.only_me, "Only my voice").changed();
                if ui.add_enabled(ready && !saved, egui::Button::new(if saved { "Saved" } else { "Save recording" })).clicked() {
                    save = true;
                }
                ui.add_space(12.0);
                ui.add(egui::Label::new(RichText::new("My voice sounds").weak()).extend());
                if ui.button("Too early").on_hover_text("Moves your voice slightly later. Corvio remembers this for your headphones.").clicked() {
                    nudge = -0.03;
                }
                if ui.button("Too late").on_hover_text("Moves your voice slightly earlier. Corvio remembers this for your headphones.").clicked() {
                    nudge = 0.03;
                }
            });
            if let Some(w) = worst.filter(|w| w.score < 80.0) {
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new("Work on").weak());
                    ui.label(RichText::new(self.lyrics.lines.get(w.line).map_or("", |l| l.text.as_str())).strong());
                    ui.label(RichText::new(format!("{}.", w.advice())).color(score_color(w.score)));
                    if ui.button("Practise this line").clicked() {
                        drill = Some(w.line);
                    }
                });
            }
        });
        ui.add_space(12.0);
        if solo && self.hearing_take {
            let v = if self.only_me {
                VocalMode::Karaoke
            } else {
                VocalMode::Original
            };
            self.send(Command::SetVocal(v));
        }
        if let Some(from) = hear {
            if self.hearing_take {
                self.toggle_play();
            } else {
                self.hear_take(from);
            }
        }
        if save {
            self.save_take();
        }
        if nudge != 0.0 {
            self.my_delay = (self.my_delay + nudge).clamp(-0.5, 0.5);
            if let Some(f) = &mut self.finished_take {
                f.take.shift += nudge;
            }
            if let Some(st) = &self.store {
                let _ = st.set_setting("voice_delay", &format!("{:.3}", self.my_delay));
            }
            self.analyse_take();
        }
        if let Some(i) = drill {
            self.leave_take();
            self.way = Way::Learn;
            self.drill_line(i);
        }
    }

    // ---- learn by line -------------------------------------------------------------

    fn coach_lane(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let pos = self.position_secs();
        let (playhead, cue, flat) = match &self.practice {
            None => (self.is_playing().then_some(pos), false, false),
            Some(p) => {
                let turn = p.session.stage() == Stage::YourTurn;
                (
                    (self.is_playing() && (!turn || p.has_backing())).then_some(pos),
                    turn && p.has_backing(),
                    turn && p.session.focus() != Focus::Melody,
                )
            }
        };
        let lane = widgets::Lane {
            words: &self.lane.words,
            start: self.lane.start,
            end: self.lane.end,
            transpose: self.pitch,
            playhead,
            cue,
            flat,
        };
        widgets::lane(ui, &lane, size);
    }

    fn coach_controls(&mut self, ui: &mut egui::Ui) {
        ui.add_space(12.0);
        if let Some(p) = &self.practice {
            let (silent, level) = (p.mic_silent, p.mic_level());
            let hearing = p.live.midi.filter(|_| p.session.stage() == Stage::YourTurn);
            let mut skip = false;
            let mut stop = false;
            ui.horizontal(|ui| {
                stop = ui
                    .add(egui::Button::new("Stop").min_size(Vec2::new(90.0, 36.0)))
                    .clicked();
                skip = ui
                    .add(egui::Button::new("Skip this step").min_size(Vec2::new(120.0, 36.0)))
                    .clicked();
                ui.add_space(10.0);
                ui.label(RichText::new("Your voice").weak());
                ui.add(
                    egui::ProgressBar::new((level * 3.0).min(1.0))
                        .desired_width(160.0)
                        .fill(YOU),
                );
                if let Some(n) = hearing {
                    ui.label(
                        RichText::new(note_name(n.round() as i32))
                            .size(22.0)
                            .color(YOU),
                    );
                }
            });
            if silent {
                ui.label(RichText::new("No sound is coming from the microphone. Check Windows Settings > Privacy > Microphone, and that the right one is the default.").color(MISS));
            }
            if skip {
                if let (Some(p), Some(e)) = (&mut self.practice, &mut self.engine) {
                    let r = p.skip(e);
                    self.record_results(r);
                }
            }
            if stop {
                self.stop_practice();
                self.status = "Practice stopped.".into();
            }
        } else {
            self.coach_options(ui);
        }
        ui.add_space(14.0);
        let Some(s) = self
            .practice
            .as_ref()
            .map_or(self.last_score.as_ref(), |p| p.last_score.as_ref())
        else {
            return;
        };
        egui::Frame::new()
            .fill(widgets::PANEL)
            .corner_radius(8.0)
            .inner_margin(16.0)
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let c = if s.total >= self.pass_score {
                        YOU
                    } else {
                        MISS
                    };
                    ui.label(
                        RichText::new(format!("{:.0}", s.total))
                            .font(widgets::lyric_font(40.0))
                            .color(c),
                    );
                    ui.label(RichText::new(&s.message).size(17.0));
                });
                if !s.ref_curve.is_empty() {
                    let height = (ui.available_height() - 24.0).clamp(90.0, 180.0);
                    widgets::pitch_plot(
                        ui,
                        &s.ref_curve,
                        &s.user_curve,
                        Vec2::new(ui.available_width(), height),
                    );
                    let target = if s.rhythm.is_some() {
                        "the note you held"
                    } else {
                        "the song"
                    };
                    ui.label(
                        RichText::new(format!("Yellow is {target}. Teal is you."))
                            .small()
                            .weak(),
                    );
                }
            });
    }

    fn coach_options(&mut self, ui: &mut egui::Ui) {
        let synced = self.lyrics.is_synced();
        if !synced {
            ui.label("Learning by line needs lyrics with times. Use Lyrics > Tap to sync at the top right.");
            return;
        }
        let i = self.selected.unwrap_or(0);
        let n = self.lyrics.lines.len();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            let start = widgets::main_button(&format!("Teach me line {}", i + 1), YOU);
            if ui.add(start.min_size(Vec2::new(170.0, 40.0))).clicked() {
                self.drill_line(i);
            }
            if ui
                .add(egui::Button::new("Hear it slowly").min_size(Vec2::new(120.0, 40.0)))
                .clicked()
            {
                self.slow_loop_line(i);
            }
            if ui
                .add(egui::Button::new("Teach me the whole song").min_size(Vec2::new(180.0, 40.0)))
                .clicked()
            {
                self.start_practice((0, n - 1));
            }
        });
        ui.add_space(6.0);
        ui.label(RichText::new("Pick a different line on the left.").weak());
        ui.add_space(6.0);
        ui.collapsing("Whole-song options", |ui| {
            egui::Grid::new("coach_options")
                .num_columns(2)
                .spacing([16.0, 8.0])
                .show(ui, |ui| {
                    ui.label("Each line");
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.practice_mode,
                            EchoMode::Guided,
                            "Rhythm, one note, tune",
                        );
                        ui.selectable_value(
                            &mut self.practice_mode,
                            EchoMode::CallAndResponse,
                            "Hear it, sing it back",
                        );
                    });
                    ui.end_row();
                    ui.label("Order");
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.practice_order,
                            PracticeOrder::Sequential,
                            "First to last",
                        );
                        ui.selectable_value(
                            &mut self.practice_order,
                            PracticeOrder::Backchain,
                            "Last to first",
                        );
                        ui.selectable_value(
                            &mut self.practice_order,
                            PracticeOrder::Chunks(2),
                            "Two at a time",
                        );
                        ui.selectable_value(
                            &mut self.practice_order,
                            PracticeOrder::Chunks(4),
                            "Four at a time",
                        );
                    });
                    ui.end_row();
                    ui.label("Speeds");
                    ui.horizontal(|ui| {
                        for p in [
                            LadderPreset::Gentle,
                            LadderPreset::Quick,
                            LadderPreset::FullSpeed,
                        ] {
                            ui.selectable_value(&mut self.ladder, p, p.label());
                        }
                    });
                    ui.end_row();
                    ui.label("Score to move on");
                    ui.add(egui::Slider::new(&mut self.pass_score, 30.0..=95.0).fixed_decimals(0));
                    ui.end_row();
                });
        });
    }

    // ---- bottom bar and line list --------------------------------------------------

    fn player_bar(&mut self, ui: &mut egui::Ui) {
        let song = self.song.as_ref().unwrap();
        let (duration, quiet_ok, centre) = (song.duration, song.karaoke_ok, song.centre);
        let pos = self.position_secs();
        let busy = self.practice.is_some() || self.singing.is_some();
        let spans: Vec<(f64, f64)> = self
            .lyrics
            .lines
            .iter()
            .filter_map(|l| Some((l.start?, l.end?)))
            .collect();
        let peaks = &self.song.as_ref().unwrap().peaks;
        if let Some(frac) = widgets::waveform(ui, peaks, duration, &spans, self.selected, pos, 40.0)
        {
            if !busy {
                self.seek_secs(frac * duration);
                if let Some(i) = self.lyrics.line_at(frac * duration) {
                    self.selected = Some(i);
                    self.apply_loop();
                }
            }
        }
        ui.add_space(8.0);
        let wide = ui.available_width() > 1230.0;
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            self.main_controls(ui);
            ui.label(
                RichText::new(format!(
                    "{} / {}",
                    widgets::fmt_clock(pos),
                    widgets::fmt_clock(duration)
                ))
                .weak(),
            );
            ui.add_space(14.0);
            if wide {
                self.song_settings(ui, busy, quiet_ok, centre);
            }
            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                ui.spacing_mut().slider_width = 80.0;
                if ui
                    .add(egui::Slider::new(&mut self.volume, 0.0..=1.5).show_value(false))
                    .changed()
                {
                    self.send(Command::SetVolume(self.volume));
                }
                ui.label("Volume");
            });
        });
        if !wide {
            ui.add_space(6.0);
            ui.horizontal(|ui| self.song_settings(ui, busy, quiet_ok, centre));
        }
    }

    fn song_settings(&mut self, ui: &mut egui::Ui, busy: bool, quiet_ok: bool, centre: f32) {
        ui.add_enabled_ui(!busy && !self.hearing_take, |ui| {
                ui.label("Singer's voice");
                let before = self.vocal;
                ui.selectable_value(&mut self.vocal, VocalMode::Original, "On");
                let off = ui.add_enabled(quiet_ok, egui::SelectableLabel::new(self.vocal == VocalMode::Karaoke, "Off"));
                let off = off.on_hover_text(if centre > 0.9 {
                    "Turns the singer down so you can take over. In this song it will take some instruments with it."
                } else {
                    "Turns the singer down so you can take over. A faint echo of them may stay."
                }).on_disabled_hover_text("Not possible for this song: it is a mono recording, so the voice can't be told apart from the band.");
                if off.clicked() {
                    self.vocal = VocalMode::Karaoke;
                }
                if before != self.vocal {
                    self.send(Command::SetVocal(self.vocal));
                }
                ui.add_space(14.0);

                ui.label("Key");
                let mut key = self.pitch;
                if ui.button("Lower").on_hover_text("Too high for you? Moves the whole song down a step. The speed stays the same.").clicked() {
                    key -= 1;
                }
                if ui.selectable_label(false, key_text(self.pitch)).on_hover_text("Click to go back to the original key").clicked() {
                    key = 0;
                }
                if ui.button("Higher").on_hover_text("Too low for you? Moves the whole song up a step. The speed stays the same.").clicked() {
                    key += 1;
                }
                key = key.clamp(-6, 6);
                if key != self.pitch {
                    self.pitch = key;
                    self.send(Command::SetPitch(key as f64));
                }
                ui.add_space(14.0);

                ui.label("Speed");
                let mut speed = self.speed;
                let slider = egui::Slider::new(&mut speed, 0.5..=1.25).show_value(false);
                if ui.add(slider).changed() {
                    self.speed = (speed * 20.0).round() / 20.0;
                    self.send(Command::SetSpeed(self.speed));
                }
                ui.label(format!("{:.0}%", self.speed * 100.0));
            });
    }

    fn main_controls(&mut self, ui: &mut egui::Ui) {
        let size = Vec2::new(130.0, 40.0);
        let play = if self.is_playing() { "Pause" } else { "Play" };
        match self.way {
            Way::Listen => {
                if ui
                    .add(widgets::main_button(play, SONG).min_size(size))
                    .clicked()
                {
                    self.toggle_play();
                }
                if ui.checkbox(&mut self.loop_line, "Repeat line").changed() {
                    self.apply_loop();
                }
            }
            Way::Along if self.singing.is_some() => {
                if ui
                    .add(widgets::main_button("Stop", MISS).min_size(size))
                    .clicked()
                {
                    self.stop_singing();
                }
            }
            Way::Along => {
                let again = self.finished_take.is_some();
                let label = if again { "Record again" } else { "Record" };
                if ui
                    .add(widgets::main_button(label, YOU).min_size(size))
                    .on_hover_text("Plays the song from the start and records you")
                    .clicked()
                {
                    self.start_singing(0.0);
                }
                if let Some((i, (s, _))) = self
                    .selected
                    .filter(|&i| i > 0)
                    .and_then(|i| Some((i, self.lyrics.span(i)?)))
                {
                    let b = egui::Button::new(format!("From line {}", i + 1))
                        .min_size(Vec2::new(0.0, 40.0));
                    if ui
                        .add(b)
                        .on_hover_text("Starts three seconds before that line")
                        .clicked()
                    {
                        self.start_singing(s - RUN_UP * self.speed);
                    }
                }
                let on = self.checking.is_some();
                let b = egui::Button::new(if on {
                    "Stop checking"
                } else {
                    "Check my pitch"
                })
                .min_size(Vec2::new(0.0, 40.0));
                if ui.add(b).on_hover_text("Turns the microphone on without recording, to see which note you are singing").clicked() {
                    self.set_checking(!on);
                }
            }
            Way::Learn => {
                let b = egui::Button::new(play).min_size(Vec2::new(90.0, 40.0));
                if ui.add_enabled(self.practice.is_none(), b).clicked() {
                    self.toggle_play();
                }
            }
        }
    }

    fn line_list(&mut self, ui: &mut egui::Ui) {
        let song = self.song.as_ref().unwrap();
        ui.add(egui::Label::new(RichText::new(&song.title).size(22.0)).truncate());
        ui.add(egui::Label::new(RichText::new(&song.artist).weak()).truncate());
        ui.add_space(10.0);
        let pos = self.position_secs();
        let now = self.lyrics.line_at(pos);
        let scroll_to = if self.is_playing() && self.follow {
            now
        } else {
            None
        };
        let moved = scroll_to != self.listed_line;
        self.listed_line = scroll_to;
        let mut picked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for (i, l) in self.lyrics.lines.iter().enumerate() {
                    let take = self
                        .finished_take
                        .as_ref()
                        .filter(|_| self.way == Way::Along);
                    let score = match take {
                        Some(f) => f.lines.iter().find(|s| s.line == i).map(|s| s.score),
                        None => self.progress.get(&(i as i64)).map(|p| p.best_score),
                    };
                    let on = self.selected == Some(i);
                    let color = if now == Some(i) {
                        SONG
                    } else {
                        ui.visuals().text_color()
                    };
                    let width = ui.available_width() - 8.0;
                    let galley = ui.painter().layout(
                        l.text.clone(),
                        widgets::lyric_font(17.0),
                        color,
                        width - 58.0,
                    );
                    let (rect, r) = ui.allocate_exact_size(
                        Vec2::new(width, galley.size().y + 14.0),
                        egui::Sense::click(),
                    );
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            on,
                            &l.text,
                        )
                    });
                    if on || r.hovered() || r.has_focus() {
                        ui.painter().rect_filled(rect, 6.0, widgets::RAISED);
                    }
                    ui.painter()
                        .galley(rect.left_top() + Vec2::new(10.0, 7.0), galley, color);
                    if let Some(s) = score {
                        ui.painter().text(
                            rect.right_center() - Vec2::new(10.0, 0.0),
                            egui::Align2::RIGHT_CENTER,
                            format!("{s:.0}"),
                            egui::FontId::proportional(16.0),
                            score_color(s),
                        );
                    }
                    if r.clicked() {
                        picked = Some((i, false));
                    }
                    if r.double_clicked() {
                        picked = Some((i, true));
                    }
                    if moved && scroll_to == Some(i) {
                        r.scroll_to_me(Some(Align::Center));
                    }
                }
            });
        if let (Some((i, play)), None, None, None) =
            (picked, &self.practice, &self.singing, self.tap_sync)
        {
            self.select_line(i, true);
            if play {
                self.play_line(i);
            }
        }
    }

    // ---- recordings ----------------------------------------------------------------

    pub(super) fn recordings_view(&mut self, ui: &mut egui::Ui) {
        ui.heading("Recordings");
        let dir = recordings_dir();
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "wav"))
            .collect();
        files.sort();
        if files.is_empty() {
            ui.label("Nothing saved yet. Open a song, choose Sing along, press Record, then Save recording.");
            return;
        }
        ui.label(RichText::new(dir.display().to_string()).weak());
        ui.add_space(8.0);
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for f in files {
                    ui.horizontal(|ui| {
                        if ui
                            .button("Play")
                            .on_hover_text("Opens in your default player")
                            .clicked()
                        {
                            let _ = std::process::Command::new("explorer").arg(&f).spawn();
                        }
                        ui.label(f.file_stem().unwrap_or_default().to_string_lossy());
                    });
                }
            });
    }
}

fn recordings_dir() -> PathBuf {
    data_dir().join("Recordings")
}
