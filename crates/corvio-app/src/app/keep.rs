//! Keeps recordings on the disk. A thread of its own writes and reads them;
//! what cannot be written stays in memory and is tried again.

use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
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
#[derive(Default)]
pub(super) struct Save {
    voices: Vec<(Kept, Sound)>,
    gone: Vec<String>,
    /// Not in the last save: new, or put back.
    back: Vec<String>,
    cuts: Vec<PathBuf>,
    /// What voices taken away are listed as.
    names: Vec<(String, String)>,
    /// Left over from a save that failed, and taken away since. They go to
    /// the disk like the others.
    lost: Vec<(Kept, Sound)>,
}

pub(super) enum Job {
    Save(SongId, Save),
    Load(SongId),
    /// Read a voice that was taken away.
    Fetch(SongId, Kept),
    /// Delete the file of a try that is not kept.
    Discard(PathBuf),
    /// Answer once everything before this is done, or why it is not.
    Flush(Sender<Result<(), String>>),
}

enum Reply {
    Loaded(SongId, Vec<(Kept, Sound)>),
    Trouble(String),
    /// What was taken away from this song, and how many seconds ago.
    Removed(SongId, Vec<(Kept, i64)>),
    Fetched(SongId, Kept, Sound),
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
    /// Files written while singing. Not needed once the voices are saved.
    pub(super) cuts: Vec<PathBuf>,
    pub(super) names: Vec<(String, String)>,
    changed: Option<Instant>,
}

/// Corvio is to close, but first the recordings go to the disk.
#[derive(Default)]
pub(super) enum Closing {
    #[default]
    No,
    Saving(Receiver<Result<(), String>>, Instant),
    /// They could not be saved. Ask.
    Failed(String),
    Now,
}

impl Keeper {
    fn new(db: PathBuf, dir: PathBuf, ctx: egui::Context) -> Self {
        let (tx, jobs) = channel();
        let (reply, rx) = channel();
        std::thread::spawn(move || {
            // What was asked while the library could not be opened.
            let mut early = VecDeque::new();
            let store = loop {
                match Store::open(&db) {
                    Ok(s) => break s,
                    Err(e) => {
                        let why = format!("The library cannot be opened: {e}");
                        if reply.send(Reply::Unkept(Some(why.clone()))).is_err() {
                            return;
                        }
                        ctx.request_repaint();
                        let until = Instant::now() + Duration::from_secs(5);
                        loop {
                            let left = until.saturating_duration_since(Instant::now());
                            match jobs.recv_timeout(left) {
                                Ok(Job::Flush(done)) => {
                                    let save = |j: &Job| matches!(j, Job::Save(..));
                                    let _ = done.send(match early.iter().any(save) {
                                        true => Err(why.clone()),
                                        false => Ok(()),
                                    });
                                }
                                Ok(job) => early.push_back(job),
                                Err(RecvTimeoutError::Timeout) => break,
                                Err(RecvTimeoutError::Disconnected) => return,
                            }
                        }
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
                let next = early.pop_front().map(Ok);
                match next.unwrap_or_else(|| jobs.recv_timeout(wait)) {
                    Ok(Job::Discard(file)) => keep::remove(&file),
                    Ok(Job::Save(song, mut save)) => {
                        // An older one that failed is replaced, but not what
                        // it wanted taken away, nor voices only it has.
                        if let Some(old) = w.left.remove(&song) {
                            save.gone.extend(old.gone);
                            save.back.extend(old.back);
                            save.cuts.extend(old.cuts);
                            save.names.extend(old.names);
                            let new = |k: &Kept| save.voices.iter().any(|v| v.0.file == k.file);
                            let lost = old.voices.into_iter().chain(old.lost);
                            let lost: Vec<_> = lost.filter(|v| !new(&v.0)).collect();
                            save.lost = lost;
                        }
                        w.left.insert(song, save);
                        tell(Reply::Unkept(w.save_all().err()));
                        tell(w.removed(song));
                    }
                    Ok(Job::Fetch(song, k)) => tell(match keep::read(&w.dir.join(&k.file)) {
                        Ok((x, sr)) => Reply::Fetched(song, k, (Arc::new(x), sr)),
                        Err(e) => Reply::Trouble(format!("Could not read {}: {e:#}", k.name)),
                    }),
                    Ok(Job::Load(song)) => {
                        let (voices, trouble) = w.load(song);
                        tell(Reply::Loaded(song, voices));
                        tell(w.removed(song));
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
        for (k, (voice, sr)) in s.voices.iter().chain(&s.lost) {
            keep::write(&self.dir.join(&k.file), voice, *sr)?;
        }
        let rows: Vec<Kept> = s.voices.iter().map(|v| v.0.clone()).collect();
        let lost: Vec<Kept> = s.lost.iter().map(|v| v.0.clone()).collect();
        self.store.set_voices(song, &lost, &[], &[])?;
        let mut gone = s.gone.clone();
        gone.extend(lost.into_iter().map(|k| k.file));
        gone.retain(|g| rows.iter().all(|r| r.file != *g));
        let mut back = s.back.clone();
        back.retain(|b| rows.iter().any(|r| r.file == *b));
        self.store.set_voices(song, &rows, &gone, &back)?;
        for (file, name) in &s.names {
            self.store.name_removed(file, name)?;
        }
        for c in &s.cuts {
            keep::remove(c);
        }
        self.left.remove(&song);
        Ok(())
    }

    fn removed(&self, song: SongId) -> Reply {
        Reply::Removed(song, self.store.removed_voices(song).unwrap_or_default())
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
        let (found, aside) = self.find_cut(song, &rows);
        if aside {
            trouble = Some("A recording that was cut off is under Removed".into());
        }
        if !found.is_empty() {
            trouble = Some("A recording that was cut off is back".into());
        }
        let rows = rows.into_iter().chain(found);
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

impl Worker {
    /// Recordings of this song that a crash cut off, saved like the others.
    /// True if one was put among those taken away.
    fn find_cut(&self, song: SongId, rows: &[Kept]) -> (Vec<Kept>, bool) {
        let (mut found, mut aside) = (Vec::<Kept>::new(), false);
        let files = std::fs::read_dir(&self.dir).into_iter().flatten().flatten();
        for path in files.map(|f| f.path()) {
            if path.extension().is_none_or(|e| e != "cut") {
                continue;
            }
            // One that cannot be opened is being recorded by another Corvio.
            if keep::cut_song(&path).ok() != Some(song) {
                continue;
            }
            // Saved, but Corvio ended before it deleted this one.
            let wav = path.with_extension("wav");
            let file = wav.file_name().unwrap_or_default().to_string_lossy();
            match self.store.has_voice(&file) {
                Ok(false) => {}
                Ok(true) => {
                    keep::remove(&path);
                    continue;
                }
                Err(_) => continue,
            }
            let Ok((c, voice)) = keep::read_cut(&path) else {
                continue;
            };
            let secs = voice.len() as f64 / c.sr as f64 - c.shift;
            if secs < 1.0 {
                keep::remove(&path);
                continue;
            }
            // All voices of a song have one speed and key.
            let first = rows.first().or(found.first());
            let odd = first.is_some_and(|k| (k.speed, k.key) != (c.speed, c.key));
            // A voice whose note was never made. It may hold more than this.
            if wav.exists() {
                keep::remove(&wav);
            }
            let k = Kept {
                file: file.into_owned(),
                start: c.start,
                end: c.start + secs * c.speed,
                speed: c.speed,
                key: c.key,
                shift: c.shift,
                delay: c.delay,
                part: c.part,
                name: "Recovered".into(),
                volume: 1.0,
                mute: false,
            };
            let mut all: Vec<Kept> = rows.iter().chain(&found).cloned().collect();
            all.push(k.clone());
            let saved = keep::write(&self.dir.join(&k.file), &voice, c.sr)
                .and_then(|()| self.store.set_voices(song, &all, &[], &[]))
                .and_then(|()| match odd {
                    true => self.store.set_voices(song, rows, &[k.file.clone()], &[]),
                    false => Ok(()),
                });
            if saved.is_ok() {
                keep::remove(&path);
                match odd {
                    true => aside = true,
                    false => found.push(k),
                }
            }
        }
        (found, aside)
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
    /// Have the microphone taken in, and written to the disk as it comes.
    pub(super) fn start_tape(
        &mut self,
        mic: &mut Recorder,
        start: f64,
        speed: f64,
        key: i32,
    ) -> (Option<PathBuf>, Arc<AtomicU64>) {
        let shift = Arc::new(AtomicU64::new(0f64.to_bits()));
        let id = self.song.as_ref().and_then(|s| s.id);
        let fixed = sing::MIC_DELAY + self.set.voice_delay;
        let mut file = id.filter(|_| self.store.is_some()).and_then(|song| {
            let c = keep::Cut {
                song,
                sr: mic.sample_rate(),
                key,
                part: self.part,
                start,
                speed,
                delay: self.set.voice_delay,
                shift: fixed,
            };
            // Without it, singing goes on; it is only less safe.
            keep::CutFile::create(&data_dir().join("Voices"), &c).ok()
        });
        let path = file.as_ref().map(|f| f.path.clone());
        let lead = shift.clone();
        mic.start_tape(move |x| {
            let shift = f64::from_bits(lead.load(Relaxed)) + fixed;
            if file.as_mut().is_some_and(|f| f.push(x, shift).is_err()) {
                file = None;
            }
        });
        (path, shift)
    }

    /// Have the file of a try deleted, before Corvio closes.
    pub(super) fn discard(&mut self, cut: Option<PathBuf>) {
        if let (Some(c), Some(k)) = (cut, self.keeper()) {
            let _ = k.tx.send(Job::Discard(c));
        }
    }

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
            // They come when it can be opened.
            if self.unkept.is_some() {
                return false;
            }
            let left = until.saturating_duration_since(Instant::now());
            let r = self.keeper.as_ref().map(|k| k.rx.recv_timeout(left));
            match r {
                Some(Ok(r)) => self.take_in_reply(r),
                _ => {
                    self.status = "The recordings are still being read".into();
                    return false;
                }
            }
        }
        none && !self.voices.all.is_empty()
    }

    fn take_in_reply(&mut self, r: Reply) {
        match r {
            Reply::Trouble(t) => self.status = t,
            Reply::Unkept(why) => self.unkept = why,
            Reply::Removed(id, list) => {
                if self.song.as_ref().and_then(|s| s.id) == Some(id) {
                    self.voices.removed = list;
                }
            }
            Reply::Fetched(id, k, sound) => {
                let open = self.song.as_ref().and_then(|s| s.id) == Some(id);
                // A recording that has begun goes by the voices there were.
                if open && self.singing.is_none() && self.voices.restore(finished((k, sound))) {
                    self.leave_take();
                    self.mix_voices();
                }
            }
            Reply::Loaded(id, voices) => {
                let open = self.song.as_ref().and_then(|s| s.id) == Some(id);
                if !open || self.voices.keep.state != State::Reading {
                    return;
                }
                self.voices.keep.state = State::Read;
                self.voices.keep.sent = voices.iter().map(|v| v.0.clone()).collect();
                if voices.is_empty() {
                    return;
                }
                // Something may have been recorded before they came. Then they
                // go beside it, or under Removed if they do not fit it.
                let first = self.voices.all.is_empty();
                for f in voices.into_iter().map(finished) {
                    if first {
                        self.voices.all.push(f);
                    } else if !self.voices.join(f) {
                        self.status = "Older voices are under Removed".into();
                    }
                }
                if let Some(s) = self.singing.as_mut().filter(|_| first) {
                    s.add = true;
                }
                self.mix_voices();
            }
        }
    }

    /// Hand all voices over to be saved.
    /// Put a voice back that was taken away.
    pub(super) fn fetch_voice(&mut self, k: Kept) {
        // Else it could be on its way out still.
        self.keep_voices();
        let id = self.song.as_ref().and_then(|s| s.id);
        if let (Some(id), Some(keeper)) = (id, self.keeper()) {
            let _ = keeper.tx.send(Job::Fetch(id, k));
        }
    }

    pub(super) fn keep_voices(&mut self) {
        let now: Vec<Kept> = self.voices.all.iter().map(kept).collect();
        if now == self.voices.keep.sent {
            return;
        }
        if let (Some(st), Some(s)) = (&self.store, &mut self.song) {
            if s.id.is_none() {
                let path = s.path.to_string_lossy();
                let id = st.identify_song(&s.print, &s.title, &s.artist, &path, s.duration);
                s.id = id.ok();
            }
        }
        let Some(id) = self.song.as_ref().and_then(|s| s.id) else {
            return;
        };
        let sent = &self.voices.keep.sent;
        let missing = |from: &[Kept], of: &[Kept]| -> Vec<String> {
            let files = from.iter().map(|k| k.file.clone());
            files.filter(|f| of.iter().all(|k| k.file != *f)).collect()
        };
        let (gone, back) = (missing(sent, &now), missing(&now, sent));
        let sound = |f: &Finished| (f.take.voice.clone(), f.take.voice_sr);
        let sounds: Vec<Sound> = self.voices.all.iter().map(sound).collect();
        let voices = now.iter().cloned().zip(sounds).collect();
        let cuts = self.voices.keep.cuts.clone();
        let save = Save {
            voices,
            gone,
            back,
            cuts,
            names: self.voices.keep.names.clone(),
            lost: Vec::new(),
        };
        let Some(k) = self.keeper() else { return };
        if k.tx.send(Job::Save(id, save)).is_ok() {
            self.voices.keep.cuts.clear();
            self.voices.keep.names.clear();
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
                        Err(RecvTimeoutError::Timeout) => Closing::Saving(rx, Instant::now()),
                        Err(_) => Closing::Failed("The recordings cannot be saved".into()),
                    }
                }
            };
            if !matches!(self.closing, Closing::Now) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            }
        } else if asked && matches!(self.closing, Closing::Saving(..)) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
        if let Closing::Saving(rx, _) = &self.closing {
            ctx.request_repaint_after(Duration::from_millis(500));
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
    pub(super) fn not_kept_here(&self) -> Option<String> {
        let id = self.song.as_ref().and_then(|s| s.id);
        self.not_kept()
            .filter(|_| self.store.is_none() || id.is_none())
    }

    /// While closing: what is going on, or the question.
    pub(super) fn closing_window(&mut self, ctx: &egui::Context) {
        let failed = match &self.closing {
            Closing::Saving(_, since) if since.elapsed().as_secs() < 5 => None,
            Closing::Saving(..) => Some("The disk does not answer.".into()),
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
        // The one that was deleted is still on the disk, and can come back.
        let until = |look: &mut Look, done: &dyn Fn(&App) -> bool| {
            for _ in 0..200 {
                if done(&look.app.state().app()) {
                    return;
                }
                look.wait(0.05);
            }
            panic!("waited in vain");
        };
        until(&mut look, &|a| a.voices.removed.len() == 1);
        look.run("click:Removed (1);wait:0.2;click:Restore");
        until(&mut look, &|a| a.voices.all.len() == 3);
        {
            let state = look.app.state();
            let v = &state.app().voices;
            assert_eq!(v.all[v.now].name, "Two");
            assert!(v.removed.is_empty());
        }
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
        let save = |voices| Save {
            voices,
            ..Default::default()
        };
        keeper.tx.send(Job::Save(id, save(voices))).unwrap();
        let flush = || {
            let (tx, rx) = channel();
            keeper.tx.send(Job::Flush(tx)).unwrap();
            rx.recv().unwrap()
        };
        assert!(flush().is_err(), "a failure must be told before closing");
        assert!(st.voices(id).unwrap().is_empty());
        // Deleted before it could be saved: it is written all the same.
        let two = Kept {
            file: keep::new_file(),
            ..k.clone()
        };
        let sound = (Arc::new(vec![0.1; 100]), 8000);
        let next = save(vec![(two.clone(), sound)]);
        keeper.tx.send(Job::Save(id, next)).unwrap();
        assert!(flush().is_err());
        std::fs::remove_file(&place).unwrap();
        assert_eq!(flush(), Ok(()));
        assert_eq!(st.voices(id).unwrap(), [two]);
        let removed = st.removed_voices(id).unwrap();
        assert!(removed.len() == 1 && removed[0].0 == k);
        assert!(place.join(&k.file).exists());
    }

    #[test]
    fn a_crash_while_singing_loses_little() {
        let dir = data_dir().join("Crash");
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("cut.db")).unwrap();
        let id = store
            .identify_song(&[7; 300], "T", "A", "t.wav", 60.0)
            .unwrap();
        let c = keep::Cut {
            song: id,
            sr: 8000,
            key: 1,
            part: Default::default(),
            start: 10.0,
            speed: 0.5,
            delay: 0.0,
            shift: 0.5,
        };
        // Four seconds, two, and one of another song.
        for (secs, song) in [(4, id), (1, id), (4, id + 1)] {
            let mut f = keep::CutFile::create(&dir, &keep::Cut { song, ..c }).unwrap();
            (0..secs * 2).for_each(|_| f.push(&[0.3; 4000], 0.5).unwrap());
            f.push(&[0.3; 10_000], 0.5).unwrap();
        }
        let left = HashMap::new();
        let mut w = Worker {
            store,
            dir: dir.clone(),
            left,
        };
        let (voices, told) = w.load(id);
        assert!(told.is_some());
        assert_eq!(voices.len(), 2);
        let ends: Vec<f64> = voices.iter().map(|v| v.0.end).collect();
        assert!(ends.iter().all(|e| (10.5..13.0).contains(e)), "{ends:?}");
        // Found once, then kept like any other.
        let (again, told) = w.load(id);
        assert!(told.is_none() && again.len() == 2);
        let odd = keep::Cut { speed: 1.0, ..c };
        let mut f = keep::CutFile::create(&dir, &odd).unwrap();
        f.push(&[0.3; 40_000], 0.5).unwrap();
        drop(f);
        assert_eq!(w.load(id).0.len(), 2);
        let removed = w.store.removed_voices(id).unwrap();
        assert!(removed.len() == 1 && removed[0].0.speed == 1.0);
        let left = std::fs::read_dir(&dir).unwrap().flatten();
        let cut = |f: &std::fs::DirEntry| f.path().extension().is_some_and(|e| e == "cut");
        assert_eq!(left.filter(cut).count(), 1, "the other song's");
    }

    #[test]
    fn a_library_that_cannot_be_opened_does_not_hold_up_closing() {
        let dir = data_dir().join("NoLibrary");
        std::fs::create_dir_all(&dir).unwrap();
        // A folder is no library.
        let keeper = Keeper::new(dir.clone(), dir, egui::Context::default());
        let flush = || {
            let (tx, rx) = channel();
            keeper.tx.send(Job::Flush(tx)).unwrap();
            rx.recv_timeout(Duration::from_secs(20)).unwrap()
        };
        assert_eq!(flush(), Ok(()), "there is nothing to lose");
        keeper.tx.send(Job::Save(1, Save::default())).unwrap();
        assert!(flush().is_err());
    }

    #[test]
    fn a_saved_voice_does_not_come_back_twice() {
        let dir = data_dir().join("Twice");
        std::fs::create_dir_all(&dir).unwrap();
        let store = Store::open(&dir.join("twice.db")).unwrap();
        let id = store
            .identify_song(&[7; 300], "T", "A", "t.wav", 60.0)
            .unwrap();
        let c = keep::Cut {
            song: id,
            sr: 8000,
            key: 0,
            part: Default::default(),
            start: 0.0,
            speed: 1.0,
            delay: 0.0,
            shift: 0.0,
        };
        let mut f = keep::CutFile::create(&dir, &c).unwrap();
        f.push(&[0.3; 40_000], 0.0).unwrap();
        let cut = f.path.clone();
        drop(f);
        let mut w = Worker {
            store,
            dir,
            left: HashMap::new(),
        };
        assert_eq!(w.load(id).0.len(), 1);
        // As if Corvio had ended before it was deleted.
        let mut f = std::fs::File::create(&cut).unwrap();
        let mut head = b"CorvioC1".to_vec();
        head.extend(0f64.to_le_bytes());
        head.extend(id.to_le_bytes());
        head.extend([0; 40]);
        std::io::Write::write_all(&mut f, &head).unwrap();
        drop(f);
        assert_eq!(w.load(id).0.len(), 1);
        assert!(!cut.exists());
    }
}
