//! Keeps recordings on the disk. A thread of its own writes and reads them;
//! what cannot be written stays in memory and is tried again.

use std::collections::HashMap;
use std::sync::mpsc::{RecvTimeoutError, Sender};
use std::time::Instant;

use super::sing::Finished;
use super::*;
use corvio_core::practice::keep::{self, Kept};
use corvio_core::practice::take::Take;

/// A voice that was taken away can still be found in the folder this long.
const DAYS: i64 = 7;

type Sound = (Arc<Vec<f32>>, u32);

/// All voices of a song as they are now.
struct Save {
    voices: Vec<(Kept, Sound)>,
    gone: Vec<String>,
    /// Not in the last save: new, or put back.
    back: Vec<String>,
}

enum Job {
    Save(SongId, Save),
    Load(SongId),
    /// Answer once everything before this is done, or why it is not.
    Flush(Sender<Result<(), String>>),
}

enum Reply {
    Loaded(SongId, Vec<(Kept, Sound)>),
    Trouble(String),
    /// Something could not be saved, or now it is.
    Unkept(Option<String>),
}

pub(super) struct Keeper {
    tx: Sender<Job>,
    rx: Receiver<Reply>,
}

#[derive(Default, PartialEq)]
enum State {
    /// Not read yet: nobody has opened Karaoke with this song.
    #[default]
    Unread,
    Reading,
    Read,
}

/// How far the voices of the open song are kept.
#[derive(Default)]
pub(super) struct Keep {
    state: State,
    /// What was last sent to be saved.
    sent: Vec<Kept>,
    changed: Option<Instant>,
}

/// Corvio is to close, but first the recordings go to the disk.
#[derive(Default)]
pub(super) enum Closing {
    #[default]
    No,
    Saving(Receiver<Result<(), String>>),
    /// They could not be saved. Ask.
    Failed(String),
    Now,
}

impl Keeper {
    fn new(db: PathBuf, dir: PathBuf, ctx: egui::Context) -> Self {
        let (tx, jobs) = channel();
        let (reply, rx) = channel();
        std::thread::spawn(move || {
            let store = loop {
                match Store::open(&db) {
                    Ok(s) => break s,
                    Err(e) => {
                        // Jobs wait in the channel meanwhile.
                        let why = format!("The library cannot be opened: {e}");
                        if reply.send(Reply::Unkept(Some(why))).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                        std::thread::sleep(Duration::from_secs(5));
                    }
                }
            };
            let _ = reply.send(Reply::Unkept(None));
            clean(&store, &dir);
            let mut w = Worker {
                store,
                dir,
                left: HashMap::new(),
            };
            let tell = |r: Reply| {
                let _ = reply.send(r);
                ctx.request_repaint();
            };
            loop {
                let wait = Duration::from_secs(if w.left.is_empty() { 3600 } else { 5 });
                match jobs.recv_timeout(wait) {
                    Ok(Job::Save(song, mut save)) => {
                        // An older one that failed is replaced, but not what
                        // it wanted taken away.
                        if let Some(old) = w.left.remove(&song) {
                            save.gone.extend(old.gone);
                            save.back.extend(old.back);
                        }
                        w.left.insert(song, save);
                        tell(Reply::Unkept(w.save_all().err()));
                    }
                    Ok(Job::Load(song)) => {
                        let (voices, trouble) = w.load(song);
                        tell(Reply::Loaded(song, voices));
                        trouble.into_iter().for_each(|t| tell(Reply::Trouble(t)));
                    }
                    Ok(Job::Flush(done)) => {
                        let _ = done.send(w.save_all());
                        ctx.request_repaint();
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if !w.left.is_empty() {
                            tell(Reply::Unkept(w.save_all().err()));
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
        });
        Self { tx, rx }
    }
}

struct Worker {
    store: Store,
    dir: PathBuf,
    /// Not saved yet.
    left: HashMap<SongId, Save>,
}

impl Worker {
    /// Save what is left. The error is that of the last that failed.
    fn save_all(&mut self) -> Result<(), String> {
        let mut all = Ok(());
        for song in self.left.keys().copied().collect::<Vec<_>>() {
            if let Err(e) = self.save(song) {
                all = Err(format!("{e:#}"));
            }
        }
        all
    }

    fn save(&mut self, song: SongId) -> Result<()> {
        let Some(s) = self.left.get(&song) else {
            return Ok(());
        };
        // First the sound, then the note that it is there.
        for (k, (voice, sr)) in &s.voices {
            keep::write(&self.dir.join(&k.file), voice, *sr)?;
        }
        let rows: Vec<Kept> = s.voices.iter().map(|v| v.0.clone()).collect();
        let mut gone = s.gone.clone();
        gone.retain(|g| rows.iter().all(|r| r.file != *g));
        let mut back = s.back.clone();
        back.retain(|b| rows.iter().any(|r| r.file == *b));
        self.store.set_voices(song, &rows, &gone, &back)?;
        self.left.remove(&song);
        Ok(())
    }

    fn load(&mut self, song: SongId) -> (Vec<(Kept, Sound)>, Option<String>) {
        if self.save(song).is_err() {
            // Still only in memory.
            let voices = self.left.get(&song).map(|s| s.voices.clone());
            return (voices.unwrap_or_default(), None);
        }
        let rows = match self.store.voices(song) {
            Ok(r) => r,
            Err(e) => {
                let why = format!("Could not read the recordings: {e}");
                return (Vec::new(), Some(why));
            }
        };
        let (mut voices, mut trouble) = (Vec::new(), None);
        for k in rows {
            let path = self.dir.join(&k.file);
            match keep::read(&path) {
                Ok((x, sr)) => voices.push((k, (Arc::new(x), sr))),
                // The note about it stays, in case the file comes back.
                Err(e) => trouble = Some(format!("Could not read {}: {e:#}", path.display())),
            }
        }
        (voices, trouble)
    }
}

/// Delete the files of voices taken away long ago.
fn clean(store: &Store, dir: &Path) {
    for file in store.old_voices(DAYS).unwrap_or_default() {
        let path = dir.join(&file);
        if !path.exists() || std::fs::remove_file(&path).is_ok() {
            let _ = store.forget_voice(&file);
        }
    }
}

fn kept(f: &Finished) -> Kept {
    let t = &f.take;
    Kept {
        file: f.file.clone(),
        start: t.start,
        end: t.end,
        speed: t.speed,
        key: t.key,
        shift: t.shift,
        delay: f.delay,
        part: f.part,
        name: f.name.clone(),
        volume: f.volume,
        mute: f.mute,
    }
}

fn finished((k, (voice, voice_sr)): (Kept, Sound)) -> Finished {
    Finished {
        take: Take {
            voice,
            voice_sr,
            start: k.start,
            end: k.end,
            speed: k.speed,
            key: k.key,
            shift: k.shift,
        },
        file: k.file,
        delay: k.delay,
        part: k.part,
        name: k.name,
        volume: k.volume,
        mute: k.mute,
        due: true,
        trace: Vec::new(),
        lines: Vec::new(),
        moves: Vec::new(),
        rx: None,
        before: None,
    }
}

impl App {
    fn keeper(&mut self) -> Option<&Keeper> {
        self.store.as_ref()?;
        if self.keeper.is_none() {
            let dir = data_dir().join("Voices");
            self.keeper = Some(Keeper::new(db_path(), dir, self.ctx.clone()));
        }
        self.keeper.as_ref()
    }

    /// Read the voices of this song when Karaoke is first shown, and save
    /// what has changed.
    pub(super) fn tick_keep(&mut self) {
        let shown = self.way == Way::Along && self.tab == Tab::Practice;
        if shown {
            self.read_voices();
        }
        while let Some(r) = self.keeper.as_ref().and_then(|k| k.rx.try_recv().ok()) {
            self.take_in_reply(r);
        }
        let now: Vec<Kept> = self.voices.all.iter().map(kept).collect();
        if now == self.voices.keep.sent {
            self.voices.keep.changed = None;
            return;
        }
        let files = |k: &[Kept]| k.iter().map(|k| k.file.clone()).collect::<Vec<_>>();
        // A recording at once; a name or a volume when it is left alone.
        let new = files(&now) != files(&self.voices.keep.sent);
        let since = *self.voices.keep.changed.get_or_insert_with(Instant::now);
        if new || since.elapsed().as_secs_f64() > 1.0 {
            self.keep_voices();
        } else {
            self.ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn read_voices(&mut self) {
        let id = self.song.as_ref().and_then(|s| s.id);
        if self.voices.keep.state != State::Unread || id.is_none() {
            return;
        }
        if let (Some(k), Some(id)) = (self.keeper(), id) {
            let _ = k.tx.send(Job::Load(id));
            self.voices.keep.state = State::Reading;
        }
    }

    /// Before recording: the voices there are decide speed and key. True if
    /// that brought some in.
    pub(super) fn wait_for_voices(&mut self) -> bool {
        let none = self.voices.all.is_empty();
        self.read_voices();
        let until = Instant::now() + Duration::from_secs(5);
        while self.voices.keep.state == State::Reading {
            let left = until.saturating_duration_since(Instant::now());
            let r = self.keeper.as_ref().map(|k| k.rx.recv_timeout(left));
            match r {
                Some(Ok(r)) => self.take_in_reply(r),
                _ => {
                    self.voices.keep.state = State::Read;
                    self.status = "Could not read the recordings".into();
                }
            }
        }
        none && !self.voices.all.is_empty()
    }

    fn take_in_reply(&mut self, r: Reply) {
        match r {
            Reply::Trouble(t) => self.status = t,
            Reply::Unkept(why) => self.unkept = why,
            Reply::Loaded(id, voices) => {
                let open = self.song.as_ref().and_then(|s| s.id) == Some(id);
                if !open || self.voices.keep.state != State::Reading {
                    return;
                }
                self.voices.keep.state = State::Read;
                self.voices.keep.sent = voices.iter().map(|v| v.0.clone()).collect();
                if !voices.is_empty() {
                    self.voices.all = voices.into_iter().map(finished).collect();
                    self.voices.now = 0;
                    self.mix_voices();
                }
            }
        }
    }

    /// Hand all voices over to be saved.
    pub(super) fn keep_voices(&mut self) {
        let now: Vec<Kept> = self.voices.all.iter().map(kept).collect();
        let Some(id) = self.song.as_ref().and_then(|s| s.id) else {
            return;
        };
        if now == self.voices.keep.sent {
            return;
        }
        let sent = &self.voices.keep.sent;
        let missing = |from: &[Kept], of: &[Kept]| -> Vec<String> {
            let files = from.iter().map(|k| k.file.clone());
            files.filter(|f| of.iter().all(|k| k.file != *f)).collect()
        };
        let (gone, back) = (missing(sent, &now), missing(&now, sent));
        let sound = |f: &Finished| (f.take.voice.clone(), f.take.voice_sr);
        let sounds: Vec<Sound> = self.voices.all.iter().map(sound).collect();
        let voices = now.iter().cloned().zip(sounds).collect();
        let Some(k) = self.keeper() else { return };
        if k.tx
            .send(Job::Save(id, Save { voices, gone, back }))
            .is_ok()
        {
            self.voices.keep.sent = now;
            self.voices.keep.changed = None;
        } else {
            // Begin another one.
            self.keeper = None;
        }
    }

    /// Why the voices of this song are not on the disk.
    pub(super) fn not_kept(&self) -> Option<String> {
        if self.voices.all.is_empty() {
            return None;
        }
        let id = self.song.as_ref().and_then(|s| s.id);
        match (&self.store, id) {
            (None, _) => Some("The library cannot be opened".into()),
            (_, None) => Some("The song is not in the library".into()),
            _ => self.unkept.clone(),
        }
    }

    /// The window is to close: keep what is being sung, and see that all is
    /// on the disk first.
    pub(super) fn close_when_kept(&mut self, ctx: &egui::Context) {
        let asked = ctx.input(|i| i.viewport().close_requested());
        if asked && matches!(self.closing, Closing::No | Closing::Failed(_)) {
            self.save_dub();
            self.stop_singing();
            self.keep_voices();
            self.closing = match (self.not_kept(), &self.keeper) {
                (Some(why), None) => Closing::Failed(why),
                (_, None) => Closing::Now,
                (_, Some(k)) => {
                    let (tx, rx) = channel();
                    let _ = k.tx.send(Job::Flush(tx));
                    // Mostly it is done at once. A window that is minimised may
                    // not be drawn again, so it is worth a short wait.
                    match rx.recv_timeout(Duration::from_secs(2)) {
                        Ok(done) => self.closed(done),
                        Err(RecvTimeoutError::Timeout) => Closing::Saving(rx),
                        Err(_) => Closing::Failed("The recordings cannot be saved".into()),
                    }
                }
            };
            if !matches!(self.closing, Closing::Now) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        } else if asked && matches!(self.closing, Closing::Saving(_)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if let Closing::Saving(rx) = &self.closing {
            if let Ok(done) = rx.try_recv() {
                self.closing = self.closed(done);
                if matches!(self.closing, Closing::Now) {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Close);
                }
            }
        }
    }

    fn closed(&self, done: Result<(), String>) -> Closing {
        match done.err().or_else(|| self.not_kept_here()) {
            Some(why) => Closing::Failed(why),
            None => Closing::Now,
        }
    }

    /// Voices without a place in the library, whatever the keeper says.
    fn not_kept_here(&self) -> Option<String> {
        let id = self.song.as_ref().and_then(|s| s.id);
        self.not_kept()
            .filter(|_| self.store.is_none() || id.is_none())
    }

    /// While closing: what is going on, or the question.
    pub(super) fn closing_window(&mut self, ctx: &egui::Context) {
        let failed = match &self.closing {
            Closing::Saving(_) => None,
            Closing::Failed(why) => Some(why.clone()),
            _ => return,
        };
        let (mut stay, mut go) = (false, false);
        egui::Window::new("Recordings")
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
            .show(ctx, |ui| match failed {
                None => {
                    ui.label("Saving");
                }
                Some(why) => {
                    ui.label(format!("Not saved. {why}"));
                    ui.add_space(6.0);
                    ui.horizontal(|ui| {
                        stay = ui.key("Back").clicked();
                        go = ui.key("Close without saving").clicked();
                    });
                }
            });
        if stay {
            self.closing = Closing::No;
        }
        if go {
            self.closing = Closing::Now;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Look;

    #[test]
    fn voices_are_there_again() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = demo.join("Corvio Demo - Line by Line.wav");
        let open = format!("open:{};click:Sing;click:Karaoke;wait:0.2", demo.display());
        let voice = |name: &str| {
            let k = Kept {
                file: keep::new_file(),
                start: 2.0,
                end: 6.0,
                speed: 1.0,
                key: 0,
                shift: 0.1,
                delay: 0.0,
                part: Default::default(),
                name: name.into(),
                volume: 1.0,
                mute: false,
            };
            finished((k, (Arc::new(vec![0.2; 40_000]), 8000)))
        };
        {
            let mut look = Look::new();
            look.run(&open);
            let mut app = look.app.state_mut().app();
            app.voices.all = vec![voice("One"), voice("Two"), voice("Three")];
            app.keep_voices();
            app.voices.delete(1);
            app.voices.all[1].name = "Last".into();
            app.keep_voices();
            let (tx, rx) = channel();
            let k = app.keeper.as_ref().unwrap();
            k.tx.send(Job::Flush(tx)).unwrap();
            rx.recv().unwrap().unwrap();
        }
        // Listening does not read them; Karaoke does.
        let mut look = Look::new();
        look.run(&format!("open:{};wait:0.3", demo.display()));
        assert!(look.app.state().app().voices.all.is_empty());
        look.run("click:Sing;click:Karaoke;wait:0.2");
        for _ in 0..200 {
            look.wait(0.05);
            let state = look.app.state();
            let v = &state.app().voices;
            if v.ready() && v.all.iter().all(|f| f.rx.is_none() && !f.due) {
                break;
            }
        }
        {
            let state = look.app.state();
            let app = state.app();
            let names: Vec<_> = app.voices.all.iter().map(|f| f.name.as_str()).collect();
            assert_eq!(names, ["One", "Last"]);
            assert_eq!(app.voices.all[0].take.voice.len(), 40_000);
            assert!(app.voices.ready());
        }
        // The one that was deleted is still on the disk.
        let files = std::fs::read_dir(data_dir().join("Voices"))
            .unwrap()
            .count();
        assert_eq!(files, 3);
    }
    #[test]
    fn what_cannot_be_written_is_tried_again() {
        let dir = data_dir();
        std::fs::create_dir_all(&dir).unwrap();
        let db = dir.join("keep.db");
        let st = Store::open(&db).unwrap();
        let id = st
            .identify_song(&[7; 200], "T", "A", "t.wav", 60.0)
            .unwrap();
        // A file where the folder should be: nothing can be written.
        let place = dir.join("Blocked");
        std::fs::write(&place, b"x").unwrap();
        let keeper = Keeper::new(db, place.clone(), egui::Context::default());
        let k = Kept {
            file: keep::new_file(),
            start: 0.0,
            end: 1.0,
            speed: 1.0,
            key: 0,
            shift: 0.0,
            delay: 0.0,
            part: Default::default(),
            name: "One".into(),
            volume: 1.0,
            mute: false,
        };
        let voices = vec![(k.clone(), (Arc::new(vec![0.1; 100]), 8000))];
        let (gone, back) = (Vec::new(), Vec::new());
        keeper
            .tx
            .send(Job::Save(id, Save { voices, gone, back }))
            .unwrap();
        let flush = || {
            let (tx, rx) = channel();
            keeper.tx.send(Job::Flush(tx)).unwrap();
            rx.recv().unwrap()
        };
        assert!(flush().is_err(), "a failure must be told before closing");
        assert!(st.voices(id).unwrap().is_empty());
        std::fs::remove_file(&place).unwrap();
        assert_eq!(flush(), Ok(()));
        assert_eq!(st.voices(id).unwrap(), [k]);
    }
}
