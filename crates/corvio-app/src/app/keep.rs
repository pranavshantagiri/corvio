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
}

enum Job {
    Save(SongId, Save),
    Load(SongId),
    /// Answer once everything before this is done.
    Flush(Sender<()>),
}

enum Reply {
    Loaded(SongId, Vec<(Kept, Sound)>),
    Trouble(String),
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

impl Keeper {
    fn new(db: PathBuf, dir: PathBuf, ctx: egui::Context) -> Self {
        let (tx, jobs) = channel();
        let (reply, rx) = channel();
        std::thread::spawn(move || {
            let store = Store::open(&db);
            let store = match store {
                Ok(s) => s,
                Err(e) => {
                    let _ = reply.send(Reply::Trouble(format!("Recordings are not kept: {e}")));
                    return;
                }
            };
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
                        }
                        w.left.insert(song, save);
                        if let Err(e) = w.save(song) {
                            tell(Reply::Trouble(format!(
                                "Could not keep the recording, trying again: {e:#}"
                            )));
                        }
                    }
                    Ok(Job::Load(song)) => {
                        let (voices, trouble) = w.load(song);
                        tell(Reply::Loaded(song, voices));
                        trouble.into_iter().for_each(|t| tell(Reply::Trouble(t)));
                    }
                    Ok(Job::Flush(done)) => {
                        let _ = done.send(());
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        for song in w.left.keys().copied().collect::<Vec<_>>() {
                            if w.save(song).is_ok() {
                                tell(Reply::Trouble("The recording is kept now".into()));
                            }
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
        self.store.set_voices(song, &rows, &gone)?;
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

    /// Before recording: the voices there are decide speed and key.
    pub(super) fn wait_for_voices(&mut self) {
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
    }

    fn take_in_reply(&mut self, r: Reply) {
        match r {
            Reply::Trouble(t) => self.status = t,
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
        let sent = std::mem::replace(&mut self.voices.keep.sent, now.clone());
        self.voices.keep.changed = None;
        let gone = sent.into_iter().map(|k| k.file);
        let gone = gone.filter(|f| now.iter().all(|k| k.file != *f)).collect();
        let sound = |f: &Finished| (f.take.voice.clone(), f.take.voice_sr);
        let sounds: Vec<Sound> = self.voices.all.iter().map(sound).collect();
        let voices = now.into_iter().zip(sounds).collect();
        if let Some(k) = self.keeper() {
            if k.tx.send(Job::Save(id, Save { voices, gone })).is_err() {
                self.status = "Recordings are not kept: the library cannot be opened".into();
            }
        }
    }

    /// Corvio is about to close: keep what is being sung, and wait until all
    /// is on the disk.
    pub(super) fn keep_before_closing(&mut self) {
        self.stop_singing();
        self.keep_voices();
        if let Some(k) = &self.keeper {
            let (tx, rx) = channel();
            if k.tx.send(Job::Flush(tx)).is_ok() {
                let _ = rx.recv_timeout(Duration::from_secs(20));
            }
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
            app.keep_before_closing();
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
}
