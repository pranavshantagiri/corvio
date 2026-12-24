//! Keeps the music going: opens songs, gets the next one ready early and
//! hands it to the engine, and answers the media keys. It has a thread of its
//! own because a minimised window gets no frames.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

use corvio_core::audio::{
    buffer::SharedTrack,
    engine::{Command, Link},
};
use corvio_core::queue::Queue;

use crate::app::{load_song, LoadResult};

/// A song ready to be heard. Nothing to show if it is the one playing now.
struct Ready {
    path: PathBuf,
    track: SharedTrack,
    song: Option<Box<LoadResult>>,
}

#[derive(Default)]
pub struct State {
    pub queue: Queue,
    /// The engine, once there is one.
    link: Option<Link>,
    /// The song may not change by itself: someone is singing or practising.
    hold: bool,
    now: Option<(PathBuf, SharedTrack)>,
    ready: Option<Ready>,
    /// The engine has `ready` and goes on with it by itself.
    sent: bool,
    sent_at: Option<Instant>,
    /// Taken back from the engine, which may just have begun it.
    late: Option<Ready>,
    /// Open this.
    open: Option<PathBuf>,
    opening: bool,
    /// Play the song being opened. Pausing takes it back.
    play: bool,
    /// For the window to show.
    pub arrived: Option<Box<LoadResult>>,
    pub trouble: Option<String>,
    followed: u64,
    finished: u64,
    /// The song ended before the next was ready, which then plays at once.
    waiting: bool,
    #[cfg(windows)]
    media: Option<souvlaki::MediaControls>,
    told: (PathBuf, bool),
}

struct Shared {
    state: Mutex<State>,
    wake: Condvar,
    ctx: egui::Context,
}

#[derive(Clone)]
pub struct Playing(Arc<Shared>);

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Press {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
}

impl Playing {
    pub fn new(ctx: &egui::Context) -> Self {
        let shared = Arc::new(Shared {
            state: Default::default(),
            wake: Condvar::new(),
            ctx: ctx.clone(),
        });
        let weak = Arc::downgrade(&shared);
        std::thread::spawn(move || {
            // Ends with the app.
            while let Some(s) = weak.upgrade() {
                s.turn();
                let state = s.state.lock().unwrap();
                if state.open.is_none() {
                    let _ = s.wake.wait_timeout(state, Duration::from_millis(200));
                }
            }
        });
        Self(shared)
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.0.state.lock().unwrap()
    }

    /// Play through this engine from now on.
    pub fn set_engine(&self, link: Link) {
        let mut s = self.state();
        s.followed = link.status().followed();
        s.finished = link.status().segments_finished();
        s.sent = false;
        s.link = Some(link);
    }

    pub fn open(&self, path: PathBuf, play: bool) {
        let mut s = self.state();
        s.open = Some(path);
        s.play = play;
        drop(s);
        self.0.wake.notify_one();
    }

    pub fn opening(&self) -> bool {
        let s = self.state();
        s.opening || s.open.is_some()
    }

    /// While held, the song ends without another one following.
    pub fn hold(&self, on: bool) {
        let mut s = self.state();
        if on == s.hold {
            return;
        }
        s.hold = on;
        if on && std::mem::take(&mut s.sent) {
            if let Some(l) = &s.link {
                l.follow(None);
            }
        }
    }

    pub fn press(&self, what: Press) {
        self.0.press(what);
    }

    /// Answer the media keys and show the song in Windows' own controls.
    #[cfg(windows)]
    pub fn listen_to_media_keys(&self, window: *mut std::ffi::c_void) {
        use souvlaki::MediaControlEvent as E;
        let config = souvlaki::PlatformConfig {
            dbus_name: "corvio",
            display_name: "Corvio",
            hwnd: Some(window),
        };
        let Ok(mut media) = souvlaki::MediaControls::new(config) else {
            return;
        };
        let weak = Arc::downgrade(&self.0);
        let _ = media.attach(move |e| {
            let what = match e {
                E::Play => Press::Play,
                E::Pause | E::Stop => Press::Pause,
                E::Toggle => Press::Toggle,
                E::Next => Press::Next,
                E::Previous => Press::Previous,
                _ => return,
            };
            // Not from in here: answering can lead back into Windows.
            if let Some(s) = weak.upgrade() {
                std::thread::spawn(move || s.press(what));
            }
        });
        self.state().media = Some(media);
    }
}

impl State {
    /// Seconds into the song.
    fn at(&self) -> f64 {
        match (&self.link, &self.now) {
            (Some(l), Some((_, t))) => t.original.frame_to_secs(l.status().position()),
            _ => 0.0,
        }
    }

    /// The engine begins `r` now.
    fn begin(&mut self, r: Ready) {
        self.now = Some((r.path, r.track));
        if r.song.is_some() {
            self.arrived = r.song;
        }
    }

    /// Get `path` out of what is ready, if it is there.
    fn take_ready(&mut self, path: &Path) -> Option<Ready> {
        let fits = |r: &Ready| r.path == path && r.song.is_some();
        if !self.ready.as_ref().is_some_and(fits) {
            return None;
        }
        self.sent = false;
        self.ready.take()
    }

    #[cfg(windows)]
    fn tell_windows(&mut self) {
        let (Some((path, track)), Some(link)) = (&self.now, &self.link) else {
            return;
        };
        let playing = link.status().is_playing();
        let new_song = self.told.0 != *path;
        if !new_song && self.told.1 == playing {
            return;
        }
        let at = Some(souvlaki::MediaPosition(Duration::from_secs_f64(self.at())));
        let Some(m) = &mut self.media else { return };
        if new_song {
            let (artist, title) = corvio_core::audio::decode::guess_from_filename(path);
            let song = self.arrived.as_ref().filter(|s| s.path == *path);
            let tags = song.map(|s| &s.meta);
            let _ = m.set_metadata(souvlaki::MediaMetadata {
                title: Some(tags.and_then(|t| t.title.as_deref()).unwrap_or(&title)),
                artist: Some(tags.and_then(|t| t.artist.as_deref()).unwrap_or(&artist)),
                album: tags.and_then(|t| t.album.as_deref()),
                cover_url: None,
                duration: Some(Duration::from_secs_f64(track.original.duration_secs())),
            });
        }
        let _ = m.set_playback(if playing {
            souvlaki::MediaPlayback::Playing { progress: at }
        } else {
            souvlaki::MediaPlayback::Paused { progress: at }
        });
        self.told = (path.clone(), playing);
    }
}

impl Shared {
    fn press(&self, what: Press) {
        let mut s = self.state.lock().unwrap();
        let Some(link) = s.link.clone().filter(|_| !s.hold) else {
            return;
        };
        let playing = link.status().is_playing();
        if s.opening || s.open.is_some() {
            let play = match what {
                Press::Play => true,
                Press::Pause => false,
                Press::Toggle => !s.play,
                Press::Next | Press::Previous => s.play,
            };
            s.play = play;
        }
        match what {
            Press::Pause => link.send(Command::Pause),
            Press::Toggle if playing => link.send(Command::Pause),
            Press::Play | Press::Toggle if s.now.is_some() && !s.opening => {
                let end = s.now.as_ref().map_or(0.0, |n| n.1.original.duration_secs());
                if s.at() > end - 0.2 {
                    link.send(Command::Seek(0));
                }
                link.send(Command::Play);
            }
            Press::Play | Press::Toggle => {}
            // Like every player: back to the start first, then to the last song.
            Press::Previous if s.at() > 3.0 => link.send(Command::Seek(0)),
            Press::Next | Press::Previous => {
                let to = if what == Press::Next {
                    s.queue.next(true)
                } else {
                    s.queue.previous()
                };
                match to.map(Path::to_path_buf) {
                    Some(p) => {
                        s.open = Some(p);
                        s.play = true;
                    }
                    None if what == Press::Previous => link.send(Command::Seek(0)),
                    None => {}
                }
            }
        }
        drop(s);
        self.wake.notify_one();
        self.ctx.request_repaint();
    }

    fn turn(&self) {
        let mut s = self.state.lock().unwrap();
        let Some(link) = s.link.clone() else { return };
        link.collect_garbage();

        // The engine went on by itself.
        let followed = link.status().followed();
        if followed != s.followed {
            s.followed = followed;
            s.sent = false;
            if let Some(r) = s.ready.take().or(s.late.take()) {
                if s.queue.peek() == Some(&r.path) {
                    s.queue.next(false);
                } else if let Some(i) = s.queue.list().iter().position(|p| *p == r.path) {
                    s.queue.jump(i);
                }
                s.begin(r);
                self.ctx.request_repaint();
            }
        }
        s.late = None;
        let finished = link.status().segments_finished();
        if finished != s.finished {
            s.finished = finished;
            // A single line can end too; that is not the end of the song.
            let end = s.now.as_ref().map_or(0.0, |n| n.1.original.duration_secs());
            // Handed over a moment ago, the next song may have come too late: a
            // stopped engine does not go on. Handed over long ago, it was only
            // a line that ended.
            let just_now = |t: Instant| t.elapsed() < Duration::from_secs(2);
            let late = !s.sent || s.sent_at.is_some_and(just_now);
            s.waiting = !s.hold && late && s.at() > end - 0.3;
            if s.waiting && std::mem::take(&mut s.sent) {
                link.follow(None);
            }
        }
        if link.status().is_playing() || s.hold {
            s.waiting = false;
        }

        // Someone wants a song.
        if let Some(path) = s.open.take() {
            let song = match s.take_ready(&path) {
                Some(r) => Ok(r),
                None => {
                    s.opening = true;
                    drop(s);
                    let r = load(&path);
                    s = self.state.lock().unwrap();
                    s.opening = false;
                    r
                }
            };
            // Another was asked for in the meantime.
            if s.open.is_some() {
                return;
            }
            // The device may have changed while the song was read.
            let link = s.link.clone().unwrap_or(link);
            match song {
                Ok(r) => {
                    link.load(r.track.clone());
                    if s.play {
                        link.send(Command::Play);
                    }
                    s.sent = false;
                    s.followed = link.status().followed();
                    s.begin(r);
                }
                Err(e) => s.trouble = Some(e),
            }
            self.ctx.request_repaint();
            #[cfg(windows)]
            s.tell_windows();
            return;
        }

        // Get the next one ready while this one plays.
        let want = s.now.is_some().then(|| s.queue.peek()).flatten();
        let want = want.map(Path::to_path_buf);
        if s.ready.as_ref().map(|r| &r.path) != want.as_ref() {
            if std::mem::take(&mut s.sent) {
                link.follow(None);
                s.late = s.ready.take();
            }
            s.ready = None;
        }
        let wanted = s.waiting || link.status().is_playing();
        if let (Some(path), None, true) = (want, &s.ready, wanted) {
            let same = s.now.as_ref().filter(|n| n.0 == path);
            if let Some((_, track)) = same {
                let track = track.clone();
                let song = None;
                s.ready = Some(Ready { path, track, song });
            } else {
                drop(s);
                let r = load(&path);
                s = self.state.lock().unwrap();
                if s.queue.peek() != Some(&path) || s.open.is_some() {
                    return;
                }
                match r {
                    Ok(r) => s.ready = Some(r),
                    Err(e) => {
                        // Go on with the one after it.
                        s.trouble = Some(e);
                        if let Some(i) = s.queue.list().iter().position(|p| *p == path) {
                            s.queue.remove(i);
                        }
                    }
                }
            }
        }
        if s.waiting && !s.sent {
            if let Some(r) = s.ready.take() {
                link.load(r.track.clone());
                link.send(Command::Play);
                s.waiting = false;
                s.queue.next(false);
                s.begin(r);
                self.ctx.request_repaint();
            }
        }
        if !s.sent && !s.hold {
            if let (Some(r), Some(link)) = (&s.ready, &s.link) {
                link.follow(Some(r.track.clone()));
                s.sent = true;
                s.sent_at = Some(Instant::now());
            }
        }
        #[cfg(windows)]
        s.tell_windows();
    }
}

fn load(path: &Path) -> Result<Ready, String> {
    let song = load_song(path.to_path_buf())
        .map_err(|e| format!("Could not open {}: {e:#}", path.display()))?;
    Ok(Ready {
        path: path.to_path_buf(),
        track: song.track.clone(),
        song: Some(Box::new(song)),
    })
}
