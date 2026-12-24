//! Several recordings of yours over one backing: which there are, how loud
//! each is, and the mix of them all. Mixing runs beside the window, one mix
//! at a time.

use super::sing::{recordings_dir, Finished};
use super::*;
use corvio_core::audio::buffer::AudioBuffer;
use corvio_core::practice::keep::Kept;
use corvio_core::practice::take::{self, Take};

/// More than this is a crowd to manage, and a lot of memory.
pub(super) const MOST: usize = 8;

/// All voices together, and what part of the song they cover.
pub(super) struct Mix {
    pub track: SharedTrack,
    pub start: f64,
    pub end: f64,
    pub speed: f64,
}

/// The backing in the time and key of the recordings. Slow to make.
#[derive(Clone)]
struct Bed {
    start: f64,
    end: f64,
    speed: f64,
    key: i32,
    sound: Arc<AudioBuffer>,
}

/// A voice that was taken away, to be put back.
struct Gone {
    at: usize,
    voice: Finished,
    /// Another was recorded in its place.
    replaced: bool,
}

#[derive(Default)]
pub(super) struct Voices {
    pub all: Vec<Finished>,
    /// The one whose line, score and delay are shown.
    pub now: usize,
    pub mix: Option<Mix>,
    rx: Option<Receiver<(Mix, Bed)>>,
    /// Changed since the mix being made was begun.
    stale: bool,
    bed: Option<Bed>,
    pub saved: bool,
    /// The last few taken away, newest last.
    gone: Vec<Gone>,
    /// The recording that an undo took back out.
    redo: Option<(usize, Finished)>,
    pub keep: super::keep::Keep,
    /// How many rows were drawn, and in what room, to scroll to the one shown.
    listed: (usize, f32),
    /// Taken away in the last days, and how many seconds ago.
    pub removed: Vec<(Kept, i64)>,
}

impl Voices {
    pub fn get(&self) -> Option<&Finished> {
        self.all.get(self.now)
    }

    pub fn get_mut(&mut self) -> Option<&mut Finished> {
        self.all.get_mut(self.now)
    }

    /// Speed and key of all, once there is one.
    pub fn pace(&self) -> Option<(f64, i32)> {
        self.all.first().map(|f| (f.take.speed, f.take.key))
    }

    /// The mix is there and up to date.
    pub fn ready(&self) -> bool {
        self.mix.is_some() && self.rx.is_none()
    }

    /// A name that is not taken.
    fn new_name(&self) -> String {
        let taken = |n: &String| self.all.iter().any(|f| f.name == *n);
        let mut names = (1..).map(|i| format!("Voice {i}"));
        names.find(|n| !taken(n)).unwrap_or_default()
    }

    /// A finished recording: a further voice, or in place of the one shown.
    pub fn put(&mut self, mut new: Finished, add: bool) {
        self.mix = None;
        match self.all.get_mut(self.now).filter(|_| !add) {
            Some(old) => {
                new.name = old.name.clone();
                (new.volume, new.mute) = (old.volume, old.mute);
                let voice = std::mem::replace(old, new);
                self.away(self.now, voice, true);
            }
            None => {
                // The kept ones came while it was being sung, at another pace.
                if !self.goes_with(new.take.speed, new.take.key) {
                    self.all.clear();
                }
                new.name = self.new_name();
                self.all.push(new);
                self.now = self.all.len() - 1;
                // Only places at or behind the new one would have moved.
                self.redo = None;
                // One at another speed or key no longer goes with the rest.
                let pace = self.pace();
                self.gone
                    .retain(|g| Some((g.voice.take.speed, g.voice.take.key)) == pace);
            }
        }
    }

    pub fn delete(&mut self, at: usize) {
        if self.all.len() < 2 || at >= self.all.len() {
            return;
        }
        let voice = self.all.remove(at);
        if self.now > at || self.now == self.all.len() {
            self.now -= 1;
        }
        self.away(at, voice, false);
    }

    fn away(&mut self, at: usize, voice: Finished, replaced: bool) {
        self.redo = None;
        if self.gone.len() == 3 {
            self.gone.remove(0);
        }
        self.gone.push(Gone {
            at,
            voice,
            replaced,
        });
    }

    /// A part of the voice shown is about to be replaced: only the last such
    /// change can be undone, so the others need not be kept.
    pub fn touched(&mut self) {
        self.redo = None;
        for f in &mut self.all {
            f.before = None;
        }
    }

    /// What `undo` would do.
    pub fn undo_name(&self) -> Option<&'static str> {
        self.gone.last().map(|g| match g.replaced {
            true => "Undo record",
            false => "Undo delete",
        })
    }

    pub fn undo(&mut self) {
        let Some(g) = self.gone.pop() else { return };
        let at = g.at.min(self.all.len());
        self.redo = None;
        match self.all.get_mut(at).filter(|_| g.replaced) {
            Some(f) => self.redo = Some((at, std::mem::replace(f, g.voice))),
            None => self.all.insert(at, g.voice),
        }
        self.now = at;
    }

    /// A voice read back from the disk. One at another speed or key takes the
    /// place of all the others. False if there is no room, or it is there.
    pub fn restore(&mut self, mut voice: Finished) -> bool {
        if self.all.iter().any(|f| f.file == voice.file) {
            return false;
        }
        if !self.goes_with(voice.take.speed, voice.take.key) {
            self.all.clear();
            self.gone.clear();
        } else if self.all.len() >= MOST {
            return false;
        }
        self.redo = None;
        self.mix = None;
        self.gone.retain(|g| g.voice.file != voice.file);
        self.removed.retain(|(k, _)| k.file != voice.file);
        if self.all.iter().any(|f| f.name == voice.name) {
            voice.name = self.new_name();
        }
        self.all.push(voice);
        self.now = self.all.len() - 1;
        true
    }

    /// An older voice beside these, if it goes with them.
    pub fn join(&mut self, mut voice: Finished) -> bool {
        if !self.goes_with(voice.take.speed, voice.take.key) || self.all.len() >= MOST {
            return false;
        }
        if self.all.iter().any(|f| f.name == voice.name) {
            voice.name = self.new_name();
        }
        self.all.push(voice);
        true
    }

    fn goes_with(&self, speed: f64, key: i32) -> bool {
        self.pace().is_none_or(|p| p == (speed, key))
    }

    pub fn can_redo(&self) -> bool {
        self.redo.is_some()
    }

    pub fn redo(&mut self) {
        let Some((at, new)) = self.redo.take() else {
            return;
        };
        if let Some(f) = self.all.get_mut(at) {
            let old = std::mem::replace(f, new);
            self.now = at;
            self.away(at, old, true);
        }
    }
}

impl App {
    /// Mix the voices again after a change.
    pub(super) fn mix_voices(&mut self) {
        let v = &mut self.voices;
        v.saved = false;
        if v.rx.is_some() {
            v.stale = true;
            return;
        }
        v.stale = false;
        let (Some((speed, key)), Some(song)) = (v.pace(), &self.song) else {
            return;
        };
        let voices: Vec<(Take, f32)> = v
            .all
            .iter()
            .map(|f| (f.take.clone(), if f.mute { 0.0 } else { f.volume }))
            .collect();
        let start = voices.iter().map(|t| t.0.start).fold(f64::MAX, f64::min);
        let end = voices.iter().map(|t| t.0.end).fold(0.0, f64::max);
        let fits = |b: &&Bed| (b.start, b.end, b.speed, b.key) == (start, end, speed, key);
        let bed = v.bed.as_ref().filter(fits).cloned();
        let (track, quiet) = (song.track.clone(), song.karaoke_ok);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let bed = bed.unwrap_or_else(|| {
                // The quiet-singer version, where there is one.
                let made = quiet.then(|| karaoke::make_karaoke(&track.original).0);
                let song = made.as_ref().unwrap_or(&track.original);
                Bed {
                    start,
                    end,
                    speed,
                    key,
                    sound: Arc::new(take::backing(song, start, end, speed, key)),
                }
            });
            let mix = Mix {
                track: Arc::new(take::sum(&bed.sound, start, &voices)),
                start,
                end,
                speed,
            };
            let _ = tx.send((mix, bed));
        });
        v.rx = Some(rx);
    }

    /// Take in a finished mix. While listening, carry on with the new one.
    pub(super) fn take_in_mix(&mut self) {
        let done = self.voices.rx.as_ref().map(|r| r.try_recv());
        let (mix, bed) = match done {
            Some(Ok(done)) => done,
            Some(Err(std::sync::mpsc::TryRecvError::Disconnected)) => {
                self.voices.rx = None;
                self.status = "Could not mix the recording".into();
                return;
            }
            _ => return,
        };
        self.voices.rx = None;
        self.voices.bed = Some(bed);
        if self.voices.stale {
            self.mix_voices();
            return;
        }
        // The new one may begin elsewhere in the song.
        let (at, playing) = (self.position_secs(), self.is_playing());
        let track = mix.track.clone();
        self.voices.mix = Some(mix);
        if self.hearing_take {
            if let Some(e) = &mut self.engine {
                e.load(track);
            }
            self.hummed = None;
            self.seek_secs(at);
            if playing {
                self.send(Command::Play);
            }
        }
    }

    pub(super) fn save_take(&mut self) {
        let (Some(mix), Some(song)) = (&self.voices.mix, &self.song) else {
            return;
        };
        let path = sing::free_name(&song.title, "take", "wav");
        let res = std::fs::create_dir_all(recordings_dir())
            .map_err(Into::into)
            .and_then(|()| take::write_wav(&path, &mix.track.original));
        self.status = match res {
            Ok(()) => {
                self.voices.saved = true;
                format!("Saved {}", path.display())
            }
            Err(e) => format!("Could not save the recording: {e}"),
        };
    }

    /// One row for each voice.
    pub(super) fn voice_rows(&mut self, ui: &mut egui::Ui) {
        let t = th();
        let tall = if t.simple { 34.0 } else { 28.0 };
        // A small window needs the room for the notes.
        let small = ui.ctx().screen_rect().height() < 640.0;
        let shown = if small { 2.0 } else { 3.0 };
        let pass = self.set.pass_score;
        let (mut pick, mut delete, mut changed) = (None, None, false);
        let now = self.voices.now;
        let listed = (self.voices.all.len(), ui.ctx().screen_rect().height());
        let moved = self.voices.listed != listed;
        self.voices.listed = listed;
        let mut area = egui::ScrollArea::vertical().id_salt("voices");
        if moved {
            // In whole rows, with the one that is shown the last of them.
            area = area.vertical_scroll_offset((now as f32 + 1.0 - shown).max(0.0) * tall);
        }
        area.max_height(tall * shown)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, f) in self.voices.all.iter_mut().enumerate() {
                    let size = Vec2::new(ui.available_width(), tall);
                    let row = egui::Layout::left_to_right(Align::Center);
                    ui.allocate_ui_with_layout(size, row, |ui| {
                        ui.set_min_height(tall);
                        let k = Key::new(format!("{}", i + 1)).on(i == now);
                        let k = k.min_size(Vec2::new(26.0, 0.0));
                        if ui.add(k).on_hover_text("Show this voice").clicked() {
                            pick = Some(i);
                        }
                        let name = egui::TextEdit::singleline(&mut f.name)
                            .char_limit(24)
                            .desired_width(130.0);
                        ui.add(name);
                        let n = f.lines.len().max(1) as f32;
                        let score = f.lines.iter().map(|l| l.score).sum::<f32>() / n;
                        ui.allocate_ui_with_layout(Vec2::new(34.0, tall), row, |ui| {
                            ui.set_min_width(34.0);
                            if !f.lines.is_empty() {
                                let c = if score as f64 >= pass { t.you } else { t.miss };
                                ui.label(RichText::new(format!("{score:.0}")).strong().color(c));
                            }
                        });
                        changed |= ui.switch(&mut f.mute, "Mute").changed();
                        ui.spacing_mut().slider_width = 120.0;
                        let v = egui::Slider::new(&mut f.volume, 0.0..=1.5).show_value(false);
                        let r = ui.add_enabled(!f.mute, v).on_hover_text("Volume");
                        // Once it is let go: every mix costs work.
                        changed |= r.drag_stopped() || r.changed() && !r.dragged();
                        if ui.key("Delete").clicked() {
                            delete = Some(i);
                        }
                    });
                }
            });
        if let Some(i) = pick {
            self.voices.now = i;
        }
        if let Some(i) = delete {
            self.voices.delete(i);
            changed = true;
        }
        if changed {
            self.mix_voices();
        }
    }

    /// Voices that were taken away, and a key to put each back.
    pub(super) fn removed_rows(&mut self, ui: &mut egui::Ui) {
        let t = th();
        let tall = if t.simple { 34.0 } else { 28.0 };
        let full = self.voices.all.len() >= MOST;
        let mut fetch = None;
        egui::ScrollArea::vertical()
            .id_salt("removed")
            .max_height(tall * 2.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (k, ago) in &self.voices.removed {
                    let size = Vec2::new(ui.available_width(), tall);
                    let row = egui::Layout::left_to_right(Align::Center);
                    ui.allocate_ui_with_layout(size, row, |ui| {
                        ui.set_min_height(tall);
                        let fits = self.voices.goes_with(k.speed, k.key);
                        let r = ui.add_enabled(!(full && fits), Key::new("Restore"));
                        let r = match fits {
                            true => r,
                            false => r.on_hover_text(
                                "Other speed or key: takes the place of the voices above",
                            ),
                        };
                        if r.clicked() {
                            fetch = Some(k.clone());
                        }
                        ui.label(&k.name);
                        let time = |s: f64| format!("{}:{:02}", s as i64 / 60, s as i64 % 60);
                        let from_to = format!("{} to {}", time(k.start), time(k.end));
                        ui.label(RichText::new(from_to).weak());
                        if !fits {
                            let pace = format!("{:.0}%  key {:+}", k.speed * 100.0, k.key);
                            ui.label(RichText::new(pace).weak());
                        }
                        ui.label(RichText::new(since(*ago)).weak());
                    });
                }
            });
        if let Some(k) = fetch {
            self.fetch_voice(k);
        }
    }
}

fn since(secs: i64) -> String {
    match secs {
        ..60 => "just now".into(),
        60..3600 => format!("{} min ago", secs / 60),
        3600..86_400 => format!("{} h ago", secs / 3600),
        86_400..172_800 => "1 day ago".into(),
        _ => format!("{} days ago", secs / 86_400),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Look;

    fn voice(start: f64, end: f64) -> Finished {
        let sing = |i: usize| (i as f32 * 0.17).sin() * 0.3;
        Finished {
            take: Take {
                voice: Arc::new((0..((end - start) * 8000.0) as usize).map(sing).collect()),
                voice_sr: 8000,
                start,
                end,
                speed: 1.0,
                key: 0,
                shift: 0.0,
            },
            trace: Vec::new(),
            lines: Vec::new(),
            moves: Vec::new(),
            part: corvio_core::practice::harmony::Part::Lead,
            rx: None,
            name: String::new(),
            volume: 1.0,
            mute: false,
            delay: 0.0,
            before: None,
            file: corvio_core::practice::keep::new_file(),
            due: false,
        }
    }

    #[test]
    fn voices_come_and_go() {
        let mut v = Voices::default();
        for add in [false, true, true] {
            v.put(voice(0.0, 1.0), add);
        }
        let names = |v: &Voices| v.all.iter().map(|f| f.name.clone()).collect::<Vec<_>>();
        assert_eq!(names(&v), ["Voice 1", "Voice 2", "Voice 3"]);
        assert_eq!(v.now, 2);
        v.delete(0);
        assert_eq!(
            (names(&v), v.now),
            (vec!["Voice 2".into(), "Voice 3".into()], 1)
        );
        v.undo();
        assert_eq!((names(&v).len(), v.now), (3, 0));
        // Recording again keeps the old one within reach.
        v.put(voice(0.5, 1.0), false);
        assert_eq!(
            (v.all[0].take.start, v.all[0].name.as_str()),
            (0.5, "Voice 1")
        );
        v.undo();
        assert_eq!(v.all[0].take.start, 0.0);
        v.redo();
        assert_eq!(v.all[0].take.start, 0.5);
        // Two tries later the first is still there.
        v.put(voice(0.7, 1.0), false);
        v.undo();
        v.undo();
        assert_eq!(v.all[0].take.start, 0.0);
        v.delete(1);
        v.put(voice(0.0, 1.0), true);
        assert_eq!(names(&v), ["Voice 1", "Voice 3", "Voice 2"]);
        v.delete(2);
        assert_eq!(v.now, 1, "the last was shown");
        v.delete(1);
        v.delete(0);
        assert_eq!(v.all.len(), 1, "the last one stays");
    }

    #[test]
    fn the_mix_covers_every_voice() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = demo.join("Corvio Demo - Line by Line.wav");
        let mut look = Look::new();
        look.run(&format!("open:{};click:Sing;click:Karaoke", demo.display()));
        let mixed = |look: &mut Look| {
            for _ in 0..200 {
                look.wait(0.05);
                let state = look.app.state();
                let app = state.app();
                if app.voices.ready() {
                    let m = app.voices.mix.as_ref().unwrap();
                    assert!((m.track.original.duration_secs() - (m.end - m.start)).abs() < 0.01);
                    return (m.start, m.end);
                }
            }
            panic!("no mix");
        };
        {
            let mut app = look.app.state_mut().app();
            app.voices.put(voice(4.0, 9.0), true);
            app.voices.put(voice(2.0, 6.0), true);
            app.analyse_take();
        }
        assert_eq!(mixed(&mut look), (2.0, 9.0));
        look.run("click:Play take;wait:0.6");
        {
            let state = look.app.state();
            let app = state.app();
            assert!(app.hearing_take && app.position_secs() >= 2.0);
        }
        // The song time stays where it was when the mix begins elsewhere.
        look.app.state().app().seek_secs(5.0);
        look.wait(0.3);
        look.app.state().app().voices.delete(1);
        look.app.state().app().mix_voices();
        assert_eq!(mixed(&mut look), (4.0, 9.0));
        look.wait(0.2);
        let at = look.app.state().app().position_secs();
        assert!((5.0..8.0).contains(&at), "{at}");
        assert!(look.shows("Undo delete"));
    }
}
