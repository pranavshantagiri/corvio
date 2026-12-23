use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use egui::{Align, Color32, RichText, Vec2};

use corvio_core::audio::buffer::{Quiet, SharedTrack, Track};
use corvio_core::audio::decode::{decode_file, guess_from_filename, TrackMeta};
use corvio_core::audio::devices::{self, Names};
use corvio_core::audio::engine::{Command, Engine, Region, RegionMode, VocalMode};
use corvio_core::audio::input::Recorder;
use corvio_core::dsp::{fingerprint, karaoke};
use corvio_core::learn::dictionary::{tokenize, Dictionary};
use corvio_core::learn::srs;
use corvio_core::library::{self, Index, ScanProgress, ScanStats};
use corvio_core::lyrics::align;
use corvio_core::lyrics::auto::{self, OnlineMatch, Query};
use corvio_core::lyrics::lrc::{self, Lyrics};
use corvio_core::lyrics::words::{self, Voice};
use corvio_core::practice::coach::{self, Focus, WordTick};
use corvio_core::practice::plan::{PracticeOrder, Unit};
use corvio_core::practice::score::AttemptScore;
use corvio_core::practice::session::{PracticeConfig, Stage, Turn, UnitResult};
use corvio_core::practice::take::LivePitch;
use corvio_core::queue::Repeat;
use corvio_core::store::{
    Annotation, Card, Lamps, LineProgress, SongId, SongRow, Store, ANNOTATION_KINDS,
};

use crate::controls::{section, well, Controls, Icon, Key};
use crate::keys::{self, Act, Keys};
use crate::playing::{Playing, Press};
use crate::practice::Practice;
use crate::settings::Settings;
use crate::theme::{self, th, Theme};
use crate::widgets::{self, fmt_time};

mod by_hand;
mod options;
mod player;
mod screen;
mod sing;
use sing::{Finished, Singing, SongMap, Way};

/// Formats offered in the Open dialog. Opus/WMA/WavPack/APE/AC3/DSD and the
/// video containers decode through FFmpeg when it is installed.
const AUDIO_EXTS: &[&str] = &[
    "mp3", "mp2", "flac", "wav", "aif", "aiff", "caf", "ogg", "oga", "m4a", "m4b", "mp4", "aac",
    "alac", "mka", "opus", "webm", "wma", "wv", "ape", "ac3", "eac3", "dts", "dsf", "dff", "tta",
    "mpc", "amr", "mkv", "mov",
];

/// Everything computed off the UI thread when a song is opened.
pub struct LoadResult {
    pub path: PathBuf,
    pub meta: TrackMeta,
    pub track: SharedTrack,
    fp: Vec<u32>,
    guide: Vec<f32>,
    peaks: Vec<(f32, f32)>,
    karaoke_ok: bool,
    centre: f32,
    vocal_env: Vec<f32>,
    voice: Voice,
    cover: Option<Cover>,
    format: String,
}

/// The cover, and a small blurred copy to stretch behind the song name.
struct Cover {
    large: egui::ColorImage,
    art: egui::ColorImage,
    back: egui::ColorImage,
}

struct Song {
    track: SharedTrack,
    id: Option<SongId>,
    path: PathBuf,
    title: String,
    artist: String,
    album: Option<String>,
    guide: Arc<Vec<f32>>,
    sample_rate: u32,
    duration: f64,
    peaks: Vec<(f32, f32)>,
    karaoke_ok: bool,
    centre: f32,
    /// Vocal-presence envelope (100 Hz), for lyric timing and word ticks.
    vocal_env: Arc<Vec<f32>>,
    /// What the word finder heard.
    voice: Arc<Voice>,
    cover: Option<egui::TextureHandle>,
    large: Option<egui::TextureHandle>,
    backdrop: Option<egui::TextureHandle>,
    /// "FLAC  44.1 kHz  stereo  912 kbps"
    format: String,
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Player,
    Practice,
    Words,
    Recordings,
    Review,
    Library,
    Settings,
}

/// Something that differs each time, for shuffling.
fn seed() -> u64 {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    now.map_or(1, |d| d.as_nanos() as u64)
}

/// Can this line be sung? Some lyrics mark an instrumental part with a note.
fn has_words(line: &str) -> bool {
    line.chars().any(char::is_alphanumeric)
}

struct DueLineView {
    song: SongRow,
    line: i64,
    text: String,
    progress: LineProgress,
}

/// The lines shown in the coach's lane, and what they looked like when their
/// word ticks were worked out (editing or shifting lyrics changes this).
#[derive(Default)]
struct LaneState {
    unit: Option<(usize, usize)>,
    start: f64,
    end: f64,
    text: String,
    words: Vec<WordTick>,
    rx: Option<Receiver<Vec<WordTick>>>,
}

pub struct App {
    engine: Option<Engine>,
    store: Option<Store>,
    song: Option<Song>,
    lyrics: Lyrics,
    annotations: Vec<Annotation>,
    progress: std::collections::HashMap<i64, LineProgress>,
    lamps: std::collections::HashMap<i64, Lamps>,

    selected: Option<usize>,
    pending_select: Option<usize>,
    /// Lyric row under the mouse last frame (its buttons are shown).
    hover_line: Option<usize>,
    speed: f64,
    /// Transpose in semitones.
    pitch: i32,
    vocal: VocalMode,
    loop_line: bool,
    tab: Tab,

    pub playing: Playing,
    /// Tracks in `index` by their file, to name what is in the queue.
    by_path: std::collections::HashMap<PathBuf, usize>,
    eq_open: bool,
    /// Background automatic-lyrics job, tagged with the song it belongs to.
    lyrics_rx: Option<(u64, Receiver<Result<Option<OnlineMatch>, String>>)>,
    lyrics_job: u64,
    lyrics_source: String,
    search_open: bool,
    search_title: String,
    search_artist: String,
    search_rx: Option<Receiver<Result<Vec<OnlineMatch>, String>>>,
    search_results: Vec<OnlineMatch>,
    /// The microphone stream is opened once and never dropped: on some
    /// Windows drivers, closing a WASAPI input stream that never delivered
    /// audio blocks forever, which would freeze the UI.
    mic: Option<ManuallyDrop<Recorder>>,
    dict: Option<Arc<Dictionary>>,
    dict_rx: Option<Receiver<Result<Dictionary, String>>>,

    paste_open: bool,
    paste_text: String,
    tap_sync: Option<usize>,
    word_taps: Option<by_hand::WordTaps>,
    delay_taps: Option<by_hand::DelayTaps>,

    lookup_word: Option<String>,
    note_kind: String,
    note_word: String,
    note_text: String,
    card_front: String,
    card_back: String,

    practice: Option<Practice>,
    turn: Turn,
    practice_order: PracticeOrder,
    last_results: Vec<UnitResult>,

    due_lines: Vec<DueLineView>,
    due_cards: Vec<Card>,
    card_revealed: bool,
    library: Vec<SongRow>,
    index: Index,
    /// Tracks matching the search box, as positions in `index`.
    found: Vec<usize>,
    search: String,
    /// Put the cursor in the search box on the next frame.
    focus_search: bool,
    /// Show songs with notes or progress instead of the whole library.
    practised_only: bool,
    folders: Vec<String>,
    scan_rx: Option<Receiver<Result<ScanStats, String>>>,
    scan: Arc<ScanProgress>,
    /// Lyrics as they were before tap-to-sync, for undoing it.
    before_tap: Lyrics,
    /// The song is held by hand: where, and whether to play on afterwards.
    scrub: Option<(f64, bool)>,
    /// A loop from A to B, in seconds.
    ab: [Option<f64>; 2],
    pads: [Option<f64>; 8],
    visual: crate::visual::Visual,

    way: Way,
    map: SongMap,
    singing: Option<Singing>,
    finished_take: Option<Finished>,
    /// The engine is playing the recording, not the song.
    hearing_take: bool,
    only_me: bool,
    /// "Check my pitch" is on.
    checking: Option<LivePitch>,
    /// Line last scrolled to in the list.
    listed_line: Option<usize>,
    /// The last try in Learn and the lines it was for.
    last_score: Option<(AttemptScore, Unit)>,

    set: Settings,
    /// The settings as they are in the database.
    saved: Settings,
    settings_page: usize,
    /// The shortcut keys, and the setting they were read from.
    keys: (String, Keys),
    /// Waiting for a new key for this.
    new_key: Option<Act>,
    /// What is connected, as last looked up.
    devices: Names,
    devices_rx: Option<Receiver<Names>>,
    /// The output and microphone in the settings when they were last opened.
    devices_set: (String, String),
    crow: Option<egui::TextureHandle>,
    /// Simple themes put some controls away; this brings them out.
    extras: bool,
    /// The picture behind the window, and where it came from.
    picture: Option<egui::TextureHandle>,
    picture_from: (crate::theme::Picture, String),
    picture_rx: Option<Receiver<Option<egui::ColorImage>>>,
    /// What moves behind the notes.
    board: Option<crate::scene::Board>,
    /// The same for the choices in Learn.
    learn_extras: bool,
    talk: crate::mascot::Talk,
    /// Themes the user has saved.
    themes: Vec<(String, Theme)>,
    theme_name: String,
    fonts_in_use: Option<(String, String)>,
    look_in_use: Option<(Theme, f32, bool)>,
    /// Songs opened last, newest first, as positions in `library`.
    recent: Vec<usize>,
    ctx: egui::Context,
    lane: LaneState,

    status: String,
}

/// Where the library database lives. Portable mode: if a folder named
/// `CorvioData` (or a file named `portable`) sits next to the executable,
/// everything is kept there, so the app runs from a USB stick or any folder
/// without touching the user profile.
fn data_dir() -> PathBuf {
    #[cfg(test)]
    return crate::look::data_dir();
    #[cfg(not(test))]
    own_data_dir()
}

#[cfg_attr(test, allow(dead_code))]
fn own_data_dir() -> PathBuf {
    if let Some(dir) = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().map(Path::to_path_buf))
    {
        let data = dir.join("CorvioData");
        if data.is_dir() || dir.join("portable").exists() {
            return data;
        }
    }
    if let Ok(appdata) = std::env::var("APPDATA") {
        return PathBuf::from(appdata).join("Corvio");
    }
    if let Ok(home) = std::env::var("HOME") {
        return PathBuf::from(home).join(".local/share/corvio");
    }
    PathBuf::from(".")
}

fn db_path() -> PathBuf {
    data_dir().join("corvio.db")
}

/// Libraries saved while the app was still called Echoline.
fn old_db_paths() -> Vec<PathBuf> {
    let dir = data_dir();
    let Some(parent) = dir.parent() else {
        return Vec::new();
    };
    ["EcholineData", "Echoline"]
        .into_iter()
        // Only look beside the new folder, so a portable copy never pulls in
        // the installed app's library.
        .map(|d| parent.join(d).join("echoline.db"))
        .collect()
}

pub fn load_song(path: PathBuf) -> Result<LoadResult> {
    let (buf, meta) = decode_file(&path)?;
    // None of these needs another, so they run at the same time.
    let (guide, fp, vocal_env, voice, gain, cover) = std::thread::scope(|s| {
        let guide = s.spawn(|| karaoke::vocal_guide(&buf));
        let fp = s.spawn(|| fingerprint::fingerprint(&buf));
        let env = s.spawn(|| align::vocal_envelope(&buf));
        let voice = s.spawn(|| words::listen(&buf));
        let gain = s.spawn(|| corvio_core::dsp::loudness::gain(&buf));
        let cover = s.spawn(|| {
            let bytes = corvio_core::audio::cover::find(&path)?;
            read_cover(&bytes)
        });
        let failed = |_| anyhow::anyhow!("The song could not be analysed");
        anyhow::Ok((
            guide.join().map_err(failed)?,
            fp.join().map_err(failed)?,
            env.join().map_err(failed)?,
            voice.join().map_err(failed)?,
            gain.join().map_err(failed)?,
            // A bad picture is no reason to refuse the song.
            cover.join().unwrap_or_default(),
        ))
    })?;
    let centre = karaoke::centre_ratio(&buf);
    let peaks = buf.peaks(4000);
    let karaoke_ok = karaoke::can_cancel(&buf);
    let quiet = if karaoke_ok {
        Quiet::Cancel
    } else {
        Quiet::Same
    };
    let format = describe(&path, &buf);
    let track = Arc::new(Track {
        gain,
        ..Track::new(buf, quiet)
    });
    Ok(LoadResult {
        path,
        meta,
        track,
        fp,
        guide,
        peaks,
        karaoke_ok,
        centre,
        vocal_env,
        voice,
        cover,
        format,
    })
}

/// A picture of any size, made no larger than a window needs.
fn read_picture(bytes: &[u8]) -> Option<egui::ColorImage> {
    let pic = decode_picture(bytes)?;
    let pic = if pic.width().max(pic.height()) > 2560 {
        pic.resize(2560, 2560, image::imageops::FilterType::Triangle)
    } else {
        pic
    };
    let pic = pic.to_rgb8();
    let size = [pic.width() as usize, pic.height() as usize];
    Some(egui::ColorImage::from_rgb(size, pic.as_raw()))
}

fn decode_picture(bytes: &[u8]) -> Option<image::DynamicImage> {
    let mut reader = image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?;
    // A broken or hostile file must not take all the memory.
    let mut limits = image::Limits::default();
    limits.max_image_width = Some(8000);
    limits.max_image_height = Some(8000);
    reader.limits(limits);
    reader.decode().ok()
}

fn read_cover(bytes: &[u8]) -> Option<Cover> {
    use image::imageops::{blur, FilterType};
    let pic = decode_picture(bytes)?;
    let to_egui = |p: &image::RgbImage| {
        let size = [p.width() as usize, p.height() as usize];
        egui::ColorImage::from_rgb(size, p.as_raw())
    };
    let large = pic.resize_to_fill(640, 640, FilterType::Triangle).to_rgb8();
    let art = pic.resize_to_fill(256, 256, FilterType::Triangle).to_rgb8();
    let small = pic.resize_to_fill(96, 96, FilterType::Triangle).to_rgb8();
    Some(Cover {
        large: to_egui(&large),
        art: to_egui(&art),
        back: to_egui(&blur(&small, 3.0)),
    })
}

fn describe(path: &Path, buf: &corvio_core::audio::buffer::AudioBuffer) -> String {
    let ext = path.extension().unwrap_or_default().to_string_lossy();
    let secs = buf.duration_secs().max(0.1);
    let size = path.metadata().map_or(0, |m| m.len());
    let channels = match buf.num_channels() {
        1 => "mono",
        _ => "stereo",
    };
    format!(
        "{}   {} kHz   {channels}   {:.0} kbps   {}",
        ext.to_uppercase(),
        buf.sample_rate as f64 / 1000.0,
        size as f64 * 8.0 / secs / 1000.0,
        widgets::fmt_clock(secs),
    )
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        let mut status = String::new();
        let db = db_path();
        for old in old_db_paths() {
            if let Err(e) = Store::adopt(&old, &db) {
                eprintln!("could not copy the old library: {e}");
            }
        }
        let store = match Store::open(&db) {
            Ok(s) => Some(s),
            Err(e) => {
                status = format!("Could not open library database: {e}");
                None
            }
        };
        let mut app = Self {
            engine: None,
            store,
            song: None,
            lyrics: Lyrics::default(),
            annotations: Vec::new(),
            progress: Default::default(),
            lamps: Default::default(),
            selected: None,
            hover_line: None,
            pending_select: None,
            speed: 1.0,
            pitch: 0,
            vocal: VocalMode::Original,
            loop_line: false,
            tab: Tab::Practice,
            playing: Playing::new(&cc.egui_ctx),
            by_path: Default::default(),
            eq_open: false,
            lyrics_rx: None,
            lyrics_job: 0,
            lyrics_source: String::new(),
            search_open: false,
            search_title: String::new(),
            search_artist: String::new(),
            search_rx: None,
            search_results: Vec::new(),
            mic: None,
            dict: None,
            dict_rx: None,
            paste_open: false,
            paste_text: String::new(),
            tap_sync: None,
            word_taps: None,
            delay_taps: None,
            lookup_word: None,
            note_kind: ANNOTATION_KINDS[0].to_string(),
            note_word: String::new(),
            note_text: String::new(),
            card_front: String::new(),
            card_back: String::new(),
            practice: None,
            turn: Turn::Over,
            practice_order: PracticeOrder::Sequential,
            last_results: Vec::new(),
            due_lines: Vec::new(),
            due_cards: Vec::new(),
            card_revealed: false,
            library: Vec::new(),
            index: Index::default(),
            found: Vec::new(),
            search: String::new(),
            focus_search: false,
            practised_only: false,
            folders: Vec::new(),
            scan_rx: None,
            scan: Default::default(),
            before_tap: Lyrics::default(),
            way: Way::Listen,
            map: SongMap::default(),
            singing: None,
            finished_take: None,
            hearing_take: false,
            only_me: false,
            checking: None,
            listed_line: None,
            scrub: None,
            ab: [None; 2],
            pads: [None; 8],
            visual: Default::default(),
            last_score: None,
            set: Settings::default(),
            saved: Settings::default(),
            settings_page: 0,
            keys: Default::default(),
            new_key: None,
            devices: Names::default(),
            devices_rx: None,
            devices_set: Default::default(),
            crow: None,
            extras: false,
            picture: None,
            picture_from: (crate::theme::Picture::None, String::new()),
            picture_rx: None,
            board: None,
            learn_extras: false,
            talk: crate::mascot::Talk::new(0, true, 12),
            themes: theme::saved(&options::themes_dir()),
            theme_name: String::new(),
            fonts_in_use: None,
            look_in_use: None,
            recent: Vec::new(),
            ctx: cc.egui_ctx.clone(),
            lane: LaneState::default(),
            status,
        };
        if let Some(st) = &app.store {
            app.set = Settings::load(st);
            app.saved = app.set.clone();
        }
        app.devices_set = (app.set.output.clone(), app.set.mic.clone());
        app.open_output();
        {
            let mut s = app.playing.state();
            s.queue.repeat = match app.set.repeat.as_str() {
                "All" => Repeat::All,
                "One" => Repeat::One,
                _ => Repeat::Off,
            };
            let on = app.set.shuffle;
            s.queue.shuffle(on, 1);
        }
        #[cfg(windows)]
        if let Ok(w) = raw_window_handle::HasWindowHandle::window_handle(cc) {
            if let raw_window_handle::RawWindowHandle::Win32(w) = w.as_raw() {
                app.playing.listen_to_media_keys(w.hwnd.get() as *mut _);
            }
        }
        app.apply_look(&cc.egui_ctx);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
        let seed = now.map_or(0, |d| d.as_secs() as usize);
        let first = app.set.last_song.is_empty();
        let hour = app
            .store
            .as_ref()
            .and_then(|s| s.local_hour())
            .unwrap_or(12);
        app.talk = crate::mascot::Talk::new(seed, first, hour);
        if app.set.start_library {
            app.tab = Tab::Library;
        }
        // Re-load the last dictionary in the background.
        if let Some(path) = app
            .store
            .as_ref()
            .and_then(|s| s.setting("dictionary_path").ok().flatten())
        {
            app.start_dict_load(PathBuf::from(path));
        }
        app.refresh_review();
        app.reload_tracks();
        if app.set.scan {
            app.start_scan();
        }
        app
    }

    /// Play through the chosen device from now on, carrying on where the song
    /// is.
    fn open_output(&mut self) {
        self.stop_singing();
        self.stop_practice();
        self.leave_take();
        let new = if std::env::var_os("CORVIO_TEST_MIC").is_some() {
            Ok(Engine::silent())
        } else {
            Engine::new(&self.set.output)
        };
        let new = match new {
            Ok(e) => e,
            Err(e) => {
                self.status = format!("Can't play sound: {e:#}");
                return;
            }
        };
        let want = &self.set.output;
        if !want.is_empty() && !new.device.is_empty() && *want != new.device {
            self.status = format!("{want} is not connected. Playing on {}", new.device);
        }
        let at = self
            .engine
            .as_ref()
            .map(|e| (e.status().position(), self.is_playing()));
        if let Some(s) = &self.song {
            new.load(s.track.clone());
        }
        self.playing.set_engine(new.link());
        self.engine = Some(new);
        self.send(Command::SetVolume(self.set.volume as f32));
        self.send_sound();
        self.send(Command::SetSpeed(self.speed));
        self.send(Command::SetPitch(self.pitch as f64));
        self.send(Command::SetVocal(self.vocal));
        if let (Some((frame, playing)), true) = (at, self.song.is_some()) {
            self.apply_loop();
            self.send(Command::Seek(frame));
            if playing {
                self.send(Command::Play);
            }
        }
    }

    /// Forget the open microphone, so the chosen one is opened next time.
    fn change_mic(&mut self) {
        self.stop_singing();
        self.stop_practice();
        if let Some(m) = self.mic.take() {
            m.rest();
        }
        if self.checking.is_some() {
            self.set_checking(true);
        }
    }

    /// Tests ask nobody else for anything.
    #[cfg(test)]
    pub fn offline(&mut self) {
        self.set.auto_lyrics = false;
    }

    /// Open the last song again, if the user wants that.
    pub fn reopen_last(&mut self) {
        let p = PathBuf::from(&self.set.last_song);
        if self.set.reopen && p.is_file() {
            self.open_song(p);
        }
    }

    fn send(&mut self, cmd: Command) {
        if let Some(e) = &mut self.engine {
            e.send(cmd);
        }
    }

    fn position_secs(&self) -> f64 {
        if let Some((at, _)) = self.scrub {
            return at;
        }
        match (&self.engine, &self.song) {
            (Some(e), Some(s)) => {
                let mut t = e.status().position() as f64 / s.sample_rate as f64;
                if e.status().is_playing() {
                    // What the device can't know about, such as Bluetooth.
                    let speed = if self.hearing_take { 1.0 } else { self.speed };
                    t = (t - self.set.sound_delay * speed).max(0.0);
                }
                // A recording plays in its own time; show where that is in the song.
                self.take_clock()
                    .map_or(t, |(start, speed)| start + t * speed)
            }
            _ => 0.0,
        }
    }

    fn is_playing(&self) -> bool {
        self.engine
            .as_ref()
            .is_some_and(|e| e.status().is_playing())
    }

    fn secs_to_frame(&self, secs: f64) -> usize {
        let secs = self
            .take_clock()
            .map_or(secs, |(start, speed)| (secs - start) / speed);
        self.song
            .as_ref()
            .map_or(0, |s| (secs.max(0.0) * s.sample_rate as f64) as usize)
    }

    // ---- loading ---------------------------------------------------------------

    fn open_song_dialog(&mut self) {
        if let Some(path) = rfd::FileDialog::new()
            .add_filter("Audio", AUDIO_EXTS)
            .pick_file()
        {
            self.open_song(path);
        }
    }

    /// Open one song, and nothing after it.
    pub fn open_song(&mut self, path: PathBuf) {
        self.open_list(vec![path], 0, false);
    }

    /// Open number `first` of these, with the rest to follow.
    pub fn open_list(&mut self, list: Vec<PathBuf>, first: usize, play: bool) {
        self.leave_song();
        self.status = format!("Loading {}", list[first].display());
        let path = list[first].clone();
        self.playing.state().queue.set(list, first, seed());
        self.playing.open(path, play);
    }

    /// Stop everything that belongs to the song that is open.
    fn leave_song(&mut self) {
        self.stop_practice();
        self.stop_singing();
        self.checking = None;
    }

    fn finish_load(&mut self, r: LoadResult) {
        let (fa, ft) = guess_from_filename(&r.path);
        let title = r.meta.title.clone().unwrap_or(ft);
        let artist = r.meta.artist.clone().unwrap_or(fa);
        let duration = r.track.original.duration_secs();
        let id = self.store.as_ref().and_then(|st| {
            st.identify_song(&r.fp, &title, &artist, &r.path.to_string_lossy(), duration)
                .ok()
        });
        self.set.last_song = r.path.to_string_lossy().into_owned();
        let sample_rate = r.track.original.sample_rate;
        // It may have begun by itself.
        self.leave_song();
        self.send(Command::SetSpeed(self.speed));
        self.send(Command::SetPitch(self.pitch as f64));
        self.send(Command::SetVocal(self.vocal));
        self.send(Command::SetVolume(self.set.volume as f32));
        self.hearing_take = false;
        let (mut art, mut back, mut large) = (None, None, None);
        if let Some(c) = r.cover {
            let load = |n: &str, i| self.ctx.load_texture(n, i, egui::TextureOptions::LINEAR);
            art = Some(load("cover", c.art));
            back = Some(load("backdrop", c.back));
            large = Some(load("large cover", c.large));
        }
        self.song = Some(Song {
            track: r.track.clone(),
            id,
            path: r.path.clone(),
            title: title.clone(),
            artist: artist.clone(),
            album: r.meta.album.clone(),
            guide: Arc::new(r.guide),
            sample_rate,
            duration,
            peaks: r.peaks,
            karaoke_ok: r.karaoke_ok,
            centre: r.centre,
            vocal_env: Arc::new(r.vocal_env),
            voice: Arc::new(r.voice),
            cover: art,
            large,
            backdrop: back,
            format: r.format,
        });
        self.start_song_map();
        self.selected = self.pending_select.take();
        self.tap_sync = None;
        self.word_taps = None;
        self.last_score = None;
        self.lookup_word = None;
        self.last_results.clear();

        // Automatic lyrics, local sources first (no network):
        // library -> tags embedded in the file -> .lrc/.txt next to it.
        self.lyrics = Lyrics::default();
        self.lyrics_source.clear();
        self.lyrics_job += 1;
        self.lyrics_rx = None;
        let saved = id
            .and_then(|id| self.store.as_ref()?.lyrics(id).ok().flatten())
            .map(|t| (t, "your library".to_string()));
        let local = saved
            .or_else(|| {
                auto::from_embedded(r.meta.lyrics.as_deref())
                    .map(|f| (f.text, f.source.to_string()))
            })
            .or_else(|| {
                auto::find_sidecar(&r.path, &title).map(|f| (f.text, f.source.to_string()))
            });
        match local {
            Some((text, source)) => {
                let from_library = source == "your library";
                self.set_lyrics_text(&text, true);
                self.lyrics_source = source;
                // Lyrics in your library were already checked (or hand-tuned).
                let note = if from_library || !self.set.check_timing {
                    None
                } else {
                    self.auto_sync(false)
                };
                self.status = format!(
                    "Loaded \"{title}\". Lyrics from {}.{}",
                    self.lyrics_source,
                    note.map(|n| format!(" {n}")).unwrap_or_default()
                );
            }
            None if self.set.auto_lyrics => {
                self.status = format!("Loaded \"{title}\". Searching for lyrics online");
                self.start_auto_lyrics();
            }
            None => self.status = format!("Loaded \"{title}\". No lyrics found."),
        }
        if self.lyrics.lines.is_empty() {
            self.lyrics.title = Some(title);
            self.lyrics.artist = Some(artist);
        }
        self.ab = [None; 2];
        self.reload_song_data();
        self.apply_loop();
    }

    fn reload_song_data(&mut self) {
        let id = self.song.as_ref().and_then(|s| s.id);
        if let (Some(st), Some(id)) = (&self.store, id) {
            self.annotations = st.annotations(id).unwrap_or_default();
            self.progress = st.line_progress(id).unwrap_or_default();
            self.lamps = st.lamps(id).unwrap_or_default();
            let pads = st.setting(&format!("pads_{id}")).ok().flatten();
            let mut pads = pads
                .iter()
                .flat_map(|p| p.split(','))
                .map(|x| x.parse().ok());
            self.pads = std::array::from_fn(|_| pads.next().flatten());
        } else {
            self.annotations.clear();
            self.progress.clear();
            self.lamps.clear();
            self.pads = [None; 8];
        }
    }

    fn set_lyrics_text(&mut self, text: &str, quiet: bool) {
        let mut l = lrc::parse(text);
        let dur = self.song.as_ref().map_or(f64::INFINITY, |s| s.duration);
        l.compute_ends(dur);
        self.lyrics = l;
        self.selected = self.selected.filter(|&i| i < self.lyrics.lines.len());
        self.save_lyrics();
        if !quiet {
            self.status = if self.lyrics.is_synced() {
                format!("{} synced lines loaded.", self.lyrics.lines.len())
            } else {
                format!(
                    "{} lines loaded without timings. Use Lyrics > Tap to sync to time them.",
                    self.lyrics.lines.len()
                )
            };
        }
    }

    fn save_lyrics(&mut self) {
        let id = self.song.as_ref().and_then(|s| s.id);
        if let (Some(st), Some(id)) = (&self.store, id) {
            if !self.lyrics.lines.is_empty() {
                let _ = st.set_lyrics(id, &self.lyrics.to_lrc());
            }
        }
        // Notes and scores may have moved with their lines.
        self.reload_song_data();
    }

    fn start_dict_load(&mut self, path: PathBuf) {
        let (tx, rx) = channel();
        self.status = format!("Loading dictionary {}...", path.display());
        std::thread::spawn(move || {
            let _ = tx.send(Dictionary::load_kaikki(&path).map_err(|e| format!("{e:#}")));
        });
        self.dict_rx = Some(rx);
    }

    fn query(&self) -> Option<Query> {
        let song = self.song.as_ref()?;
        Some(Query {
            title: song.title.clone(),
            artist: song.artist.clone(),
            album: song.album.clone(),
            duration: Some(song.duration),
        })
    }

    /// Online lookup (LRCLIB) in the background. Sends only title, artist,
    /// album and duration.
    fn start_auto_lyrics(&mut self) {
        let Some(q) = self.query() else { return };
        let (tx, rx) = channel();
        let job = self.lyrics_job;
        std::thread::spawn(move || {
            let _ = tx.send(auto::find_online(&q).map_err(|e| format!("{e:#}")));
        });
        self.lyrics_rx = Some((job, rx));
    }

    fn start_search(&mut self) {
        let Some(mut q) = self.query() else { return };
        q.title = self.search_title.clone();
        q.artist = self.search_artist.clone();
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = tx.send(auto::search_candidates(&q).map_err(|e| format!("{e:#}")));
        });
        self.search_results.clear();
        self.search_rx = Some(rx);
    }

    fn apply_online(&mut self, m: &OnlineMatch) {
        let text = m.track.best_text().unwrap_or_default().to_string();
        self.set_lyrics_text(&text, true);
        self.lyrics_source = format!(
            "LRCLIB ({}{})",
            if m.track.is_synced() {
                "synced"
            } else {
                "plain text, use Lyrics > Tap to sync"
            },
            m.track
                .album_name
                .as_deref()
                .map(|a| format!(", {a}"))
                .unwrap_or_default()
        );
        self.status = format!("Lyrics from {}.", self.lyrics_source);
        if let Some(note) = self.auto_sync(false) {
            self.status = format!("{} {note}", self.status);
        }
    }

    /// Compare lyric timing with the vocals in this recording and shift the
    /// lyrics if they are clearly early or late (see `lyrics::align`).
    /// `report` also explains when nothing was changed.
    fn auto_sync(&mut self, report: bool) -> Option<String> {
        let env = &self.song.as_ref()?.vocal_env;
        if !self.lyrics.is_synced() {
            return report.then(|| "These lyrics have no timestamps to check.".to_string());
        }
        let Some(r) = align::estimate_offset(env, &self.lyrics) else {
            return report
                .then(|| "Not enough timed lines to check against the audio.".to_string());
        };
        if !r.confident {
            return report.then(|| {
                if r.offset.abs() < 1.0 {
                    format!(
                        "Timing looks right (best match {:+.1} s, within normal slack).",
                        r.offset
                    )
                } else {
                    "Could not tell for sure from the audio, so the timing was left as is."
                        .to_string()
                }
            });
        }
        align::shift(&mut self.lyrics, r.offset);
        let dur = self.song.as_ref().map_or(f64::INFINITY, |s| s.duration);
        self.lyrics.recompute_ends(dur);
        self.save_lyrics();
        self.apply_loop();
        self.lyrics_source = format!(
            "{}, shifted {:+.1} s to match this recording",
            self.lyrics_source, r.offset
        );
        Some(format!(
            "Timing shifted {:+.1} s to match this recording.",
            r.offset
        ))
    }

    /// Shift every timestamp (for lyrics synced to a slightly different edit).
    fn shift_lyrics(&mut self, secs: f64) {
        for l in &mut self.lyrics.lines {
            l.start = l.start.map(|t| (t + secs).max(0.0));
            for w in &mut l.words {
                w.start = (w.start + secs).max(0.0);
            }
        }
        let dur = self.song.as_ref().map_or(f64::INFINITY, |s| s.duration);
        self.lyrics.recompute_ends(dur);
        self.save_lyrics();
        self.apply_loop();
        self.status = format!("Lyrics shifted {:+.2} s.", secs);
    }

    fn poll_background(&mut self) {
        let (arrived, trouble) = {
            let mut p = self.playing.state();
            (p.arrived.take(), p.trouble.take())
        };
        if let Some(r) = arrived {
            self.finish_load(*r);
        }
        if let Some(t) = trouble {
            self.status = t;
        }
        if let Some((job, rx)) = &self.lyrics_rx {
            if let Ok(res) = rx.try_recv() {
                let stale = *job != self.lyrics_job;
                self.lyrics_rx = None;
                if !stale {
                    match res {
                        Ok(Some(m)) if m.track.instrumental => {
                            self.status = "LRCLIB lists this track as instrumental, so it has no lyrics.".into();
                        }
                        Ok(Some(m)) => self.apply_online(&m),
                        Ok(None) => {
                            self.status = "No lyrics found online. Try Lyrics > Search online with a different spelling, or paste them.".into()
                        }
                        Err(e) => self.status = format!("Could not reach LRCLIB: {e}"),
                    }
                }
            }
        }
        if let Some(rx) = &self.search_rx {
            if let Ok(res) = rx.try_recv() {
                self.search_rx = None;
                match res {
                    Ok(v) => {
                        if v.is_empty() {
                            self.status = "No results.".into();
                        }
                        self.search_results = v;
                    }
                    Err(e) => self.status = format!("Could not reach LRCLIB: {e}"),
                }
            }
        }
        if let Some(rx) = &self.scan_rx {
            if let Ok(res) = rx.try_recv() {
                self.scan_rx = None;
                match res {
                    Ok(s) => {
                        if s.added + s.removed > 0 {
                            self.status = format!(
                                "Library updated: {} new or changed, {} removed, {} in total.",
                                s.added, s.removed, s.total
                            );
                        }
                    }
                    Err(e) => self.status = format!("Library scan failed: {e}"),
                }
                self.reload_tracks();
            }
        }
        if let Some(rx) = &self.dict_rx {
            if let Ok(res) = rx.try_recv() {
                self.dict_rx = None;
                match res {
                    Ok(d) => {
                        self.status = format!("Dictionary loaded: {} words.", d.len());
                        if let Some(st) = &self.store {
                            let _ = st.set_setting("dictionary_path", &d.source);
                        }
                        self.dict = Some(Arc::new(d));
                    }
                    Err(e) => self.status = format!("Dictionary error: {e}"),
                }
            }
        }
    }

    // ---- transport -------------------------------------------------------------

    fn toggle_play(&mut self) {
        if self.song.is_none() {
            return;
        }
        if self.is_playing() {
            self.send(Command::Pause);
        } else {
            let end = match &self.finished_take {
                Some(f) if self.hearing_take => f.end(),
                _ => self.song.as_ref().map_or(0.0, |s| s.duration),
            };
            // A single line or word may have been played; go on past it.
            self.apply_loop();
            if self.position_secs() > end - 0.2 {
                self.seek_secs(self.take_clock().map_or(0.0, |c| c.0));
            }
            self.send(Command::Play);
        }
    }

    fn seek_secs(&mut self, secs: f64) {
        let f = self.secs_to_frame(secs);
        self.send(Command::Seek(f));
    }

    /// Move the song by hand. It stands still while it is held.
    fn scrub_by(&mut self, secs: f64) {
        let Some(end) = self.song.as_ref().map(|s| s.duration) else {
            return;
        };
        let (at, playing) = self
            .scrub
            .unwrap_or_else(|| (self.position_secs(), self.is_playing()));
        if self.scrub.is_none() && playing {
            self.send(Command::Pause);
        }
        self.scrub = Some(((at + secs).clamp(0.0, end), playing));
    }

    /// The hand let go: carry on from there.
    fn end_scrub(&mut self) {
        if let Some((at, playing)) = self.scrub.take() {
            self.seek_secs(at);
            if let Some(i) = self.lyrics.line_at(at) {
                self.selected = Some(i);
            }
            self.apply_loop();
            if playing {
                self.send(Command::Play);
            }
        }
    }

    /// An empty pad remembers this moment; a full one goes back to it.
    fn press_pad(&mut self, i: usize) {
        match self.pads[i] {
            Some(t) => {
                self.seek_secs(t);
                self.send(Command::Play);
            }
            None => self.set_pad(i, Some(self.position_secs())),
        }
    }

    fn set_pad(&mut self, i: usize, to: Option<f64>) {
        self.pads[i] = to;
        let show = |p: &Option<f64>| p.map_or(String::new(), |t| format!("{t:.2}"));
        let text: Vec<String> = self.pads.iter().map(show).collect();
        let id = self.song.as_ref().and_then(|s| s.id);
        if let (Some(st), Some(id)) = (&self.store, id) {
            let _ = st.set_setting(&format!("pads_{id}"), &text.join(","));
        }
    }

    /// Set or clear the start (0) or end (1) of the loop.
    fn set_ab(&mut self, k: usize, to: Option<f64>) {
        self.ab[k] = to;
        if let [Some(a), Some(b)] = self.ab {
            if b < a {
                self.ab = [Some(b), Some(a)];
            }
            self.loop_line = false;
        }
        self.apply_loop();
    }

    fn hear_note(&mut self, midi: i32) {
        let hz = 440.0 * 2f32.powf((midi - 69) as f32 / 12.0);
        self.send(Command::Strike(hz));
    }

    fn select_line(&mut self, i: usize, seek: bool) {
        self.selected = Some(i);
        self.lookup_word = None;
        if seek {
            if let Some((s, _)) = self.lyrics.span(i) {
                self.seek_secs(s);
            }
        }
        self.apply_loop();
    }

    fn apply_loop(&mut self) {
        if self.practice.is_some() {
            return;
        }
        if let [Some(a), Some(b)] = self.ab {
            if b - a > 0.1 && !self.loop_line {
                let region = Region {
                    start: self.secs_to_frame(a),
                    end: self.secs_to_frame(b),
                    mode: RegionMode::Loop,
                };
                self.send(Command::SetRegion(Some(region)));
                return;
            }
        }
        let region = match (
            self.loop_line,
            self.selected.and_then(|i| self.lyrics.span(i)),
        ) {
            (true, Some((s, e))) => Some(Region {
                start: self.secs_to_frame(s),
                end: self.secs_to_frame(e),
                mode: RegionMode::Loop,
            }),
            _ => None,
        };
        self.send(Command::SetRegion(region));
    }

    fn play_line(&mut self, i: usize) {
        if let Some((s, e)) = self.lyrics.span(i) {
            let mode = if self.loop_line {
                RegionMode::Loop
            } else {
                RegionMode::Once
            };
            let r = Region {
                start: self.secs_to_frame(s),
                end: self.secs_to_frame(e),
                mode,
            };
            self.send(Command::PlayRegion(r));
        }
    }

    // ---- practice ----------------------------------------------------------------

    /// Learn from line `i`: on through the song, or that line alone.
    fn drill_line(&mut self, i: usize) {
        let last = self.lyrics.lines.len().saturating_sub(1);
        let lines = if self.practice_order != PracticeOrder::Sequential {
            (0, last)
        } else if self.set.auto_next {
            (i, last)
        } else {
            (i, i)
        };
        self.selected = Some(i);
        self.start_practice(lines);
    }

    /// Loop one line at half speed so every syllable can be heard.
    fn slow_loop_line(&mut self, i: usize) {
        self.select_line(i, false);
        self.speed = 0.5;
        self.send(Command::SetSpeed(0.5));
        self.loop_line = true;
        self.play_line(i);
        self.status = "Looping line at 50%".into();
    }

    fn start_practice(&mut self, lines: (usize, usize)) {
        self.stop_singing();
        self.leave_take();
        self.tab = Tab::Practice;
        self.way = Way::Learn;
        if !self.lyrics.is_synced() {
            self.status = "Lyrics have no times".into();
            return;
        }
        if self.song.is_none() {
            return;
        }
        if self.engine.is_none() {
            self.status = "No audio output device.".into();
            return;
        }
        let Some(mic) = self.open_mic() else { return };
        self.checking = None;
        let spans = self
            .lyrics
            .lines
            .iter()
            .map(|l| {
                let start = l.start.unwrap_or(0.0);
                let sung = l.end.filter(|_| has_words(&l.text));
                (start, sung.unwrap_or(start))
            })
            .collect();
        let cfg = PracticeConfig {
            focus: self.exercise(),
            turn: self.turn,
            order: self.practice_order,
            slow_first: self.set.slow_first,
            pass_score: self.set.pass_score as f32,
            misses: self.set.tries as u32,
            ..Default::default()
        };
        let sr = self.song.as_ref().unwrap().sample_rate;
        let engine = self.engine.as_mut().unwrap();
        let mut p = Practice::start(cfg, spans, lines, sr, engine, mic);
        p.transpose = self.pitch as f32;
        p.delay = self.set.sound_delay + self.set.voice_delay + sing::MIC_DELAY;
        self.practice = Some(p);
        self.last_results.clear();
        self.tap_sync = None;
        self.status = "Practice started. Use headphones.".into();
    }

    fn exercise(&self) -> Focus {
        if self.set.tune {
            Focus::Tune
        } else {
            Focus::Timing
        }
    }

    fn stop_practice(&mut self) {
        if let Some(mut p) = self.practice.take() {
            self.last_score = p.last_score.take().zip(p.scored_unit);
            if let Some(e) = &mut self.engine {
                p.stop(e);
            }
            self.mic = Some(p.into_recorder());
            // Restore the user's own playback settings.
            self.send(Command::SetSpeed(self.speed));
            self.send(Command::SetVocal(self.vocal));
            self.apply_loop();
            self.refresh_review();
        }
    }

    fn tick_practice(&mut self) {
        let (Some(p), Some(engine), Some(song)) =
            (&mut self.practice, &mut self.engine, &self.song)
        else {
            return;
        };
        let results = p.tick(engine, &song.guide, song.sample_rate, &self.lane.words);
        if let Some((a, _)) = p.session.current_unit() {
            if self.set.follow {
                self.selected = Some(a);
            }
        }
        let finished = p.finished;
        self.record_results(results);
        if finished {
            self.stop_practice();
            let passed = self.last_results.iter().filter(|r| r.passed).count();
            self.status = format!("Passed {passed} of {}", self.last_results.len());
        }
    }

    fn record_results(&mut self, results: Vec<UnitResult>) {
        let id = self.song.as_ref().and_then(|s| s.id);
        for r in &results {
            if let (Some(st), Some(id), true) = (&self.store, id, r.passed) {
                for line in r.unit.0..=r.unit.1 {
                    let _ = st.light(id, line as i64, r.focus);
                }
            }
            // Never sung at full speed: that says nothing about how well the
            // line is known, so leave its review schedule alone.
            if r.focus == Focus::Timing || r.best_score == 0.0 {
                continue;
            }
            if let (Some(st), Some(id)) = (&self.store, id) {
                for line in r.unit.0..=r.unit.1 {
                    let _ = st.record_line_result(id, line as i64, r.best_score, srs::now());
                }
            }
        }
        if !results.is_empty() {
            self.last_results.extend(results);
            self.reload_song_data();
        }
    }

    // ---- review ------------------------------------------------------------------

    fn refresh_review(&mut self) {
        let Some(st) = &self.store else { return };
        let now = srs::now();
        self.due_cards = st.due_cards(now, 200).unwrap_or_default();
        self.card_revealed = false;
        self.library = st.songs().unwrap_or_default();
        self.recent = (0..self.library.len()).collect();
        self.recent
            .sort_by_key(|&i| std::cmp::Reverse(self.library[i].id));
        let mut cache: std::collections::HashMap<SongId, Lyrics> = Default::default();
        self.due_lines = st
            .due_lines(now, 200)
            .unwrap_or_default()
            .into_iter()
            .map(|(song, line, progress)| {
                let lyr = cache.entry(song.id).or_insert_with(|| {
                    st.lyrics(song.id)
                        .ok()
                        .flatten()
                        .map(|t| lrc::parse(&t))
                        .unwrap_or_default()
                });
                let text = lyr
                    .lines
                    .get(line as usize)
                    .map(|l| l.text.clone())
                    .unwrap_or_default();
                DueLineView {
                    song,
                    line,
                    text,
                    progress,
                }
            })
            .collect();
    }

    // ---- input -------------------------------------------------------------------

    fn handle_keys(&mut self, ctx: &egui::Context) {
        // Choosing a new key for something: the next press is the answer.
        if let Some(act) = self.new_key {
            if let Some(got) = keys::listen(ctx) {
                self.new_key = None;
                if let Some(k) = got {
                    let mut all = Keys::parse(&self.set.keys);
                    all.set(act, k);
                    self.set.keys = all.text();
                }
            }
            return;
        }
        if let Some(p) = ctx.input(|i| i.raw.dropped_files.first().and_then(|f| f.path.clone())) {
            self.tab = Tab::Practice;
            self.open_song(p);
        }
        if self.keys.0 != self.set.keys {
            self.keys = (self.set.keys.clone(), Keys::parse(&self.set.keys));
        }
        // Space belongs to the taps, whatever has the focus.
        if self.delay_taps.is_some() {
            if ctx.input(|i| i.key_pressed(egui::Key::Space)) {
                self.tap_delay();
            }
            return;
        }
        if self.word_taps.is_some() {
            return self.tick_word_taps(ctx);
        }
        let typing = ctx.wants_keyboard_input();
        let acts = self.keys.1.pressed(ctx, typing);
        if typing {
            for act in acts {
                self.go_by_key(act);
            }
            return;
        }
        let (space, back) = ctx.input(|i| {
            (
                i.key_pressed(egui::Key::Space),
                i.key_pressed(egui::Key::Backspace),
            )
        });
        if let Some(next) = self.tap_sync {
            if space {
                let t = (self.position_secs() - 0.1).max(0.0); // reaction-time nudge
                if let Some(l) = self.lyrics.lines.get_mut(next) {
                    l.start = Some(t);
                    l.words.clear();
                }
                self.selected = Some(next);
                if next + 1 >= self.lyrics.lines.len() {
                    self.finish_tap_sync();
                } else {
                    self.tap_sync = Some(next + 1);
                }
            } else if back && next > 0 {
                self.tap_sync = Some(next - 1);
                let back_to = self.lyrics.lines[next - 1].start.unwrap_or(0.0) - 2.0;
                self.lyrics.lines[next - 1].start = None;
                self.seek_secs(back_to);
            }
            return;
        }
        if self.song.is_some() && self.singing.is_none() && self.practice.is_none() {
            use egui::Key::*;
            let pads = [Num1, Num2, Num3, Num4, Num5, Num6, Num7, Num8];
            for (i, k) in pads.into_iter().enumerate() {
                if ctx.input(|x| x.key_pressed(k) && x.modifiers.is_none()) {
                    self.press_pad(i);
                }
            }
        }
        // A focused button takes Enter and Space for itself.
        let held = ctx.memory(|m| m.focused().is_some());
        let own = |s: Option<keys::Shortcut>| {
            s.is_some_and(|s| matches!(s.key, egui::Key::Enter | egui::Key::Space))
        };
        for act in acts {
            if !(held && own(self.keys.1.get(act)) && act != Act::Play) {
                self.go_by_key(act);
            }
        }
    }

    /// Do what a shortcut key stands for.
    fn go_by_key(&mut self, act: Act) {
        match act {
            Act::Find => {
                self.tab = Tab::Library;
                self.practised_only = false;
                self.focus_search = true;
                return;
            }
            Act::Settings => {
                self.stop_singing();
                self.tab = Tab::Settings;
                return;
            }
            Act::NextSong => return self.playing.press(Press::Next),
            Act::PreviousSong => return self.playing.press(Press::Previous),
            Act::Play if self.tab == Tab::Practice => return self.main_action(),
            Act::Play => return self.toggle_play(),
            Act::Louder | Act::Quieter => {
                let by = if act == Act::Louder { 0.05 } else { -0.05 };
                self.set.volume = (self.set.volume + by).clamp(0.0, 1.5);
                self.send(Command::SetVolume(self.set.volume as f32));
                return;
            }
            _ => {}
        }
        // The rest would spoil a recording or an exercise.
        if self.singing.is_some() || self.practice.is_some() || self.song.is_none() {
            return;
        }
        let lines = self.lyrics.lines.len();
        match act {
            Act::Back => self.seek_secs(self.position_secs() - self.set.step),
            Act::Forward => self.seek_secs(self.position_secs() + self.set.step),
            Act::LineUp | Act::LineDown if lines > 0 => {
                let i = match self.selected {
                    Some(i) if act == Act::LineUp => i.saturating_sub(1),
                    Some(i) => (i + 1).min(lines - 1),
                    None => 0,
                };
                self.select_line(i, true);
            }
            Act::PlayLine => {
                if let Some(i) = self.selected {
                    self.play_line(i);
                }
            }
            Act::Loop => {
                self.loop_line ^= true;
                self.apply_loop();
            }
            Act::Learn => self.drill_line(self.selected.unwrap_or(0)),
            Act::ToListen => self.go_way(Way::Listen),
            Act::ToKaraoke => self.go_way(Way::Along),
            Act::ToLearn => self.go_way(Way::Learn),
            // The recording has its own speed, key and voice.
            _ if self.hearing_take => {}
            Act::Slower => self.change_speed(self.speed - 0.05),
            Act::Faster => self.change_speed(self.speed + 0.05),
            Act::KeyDown => self.change_key(self.pitch - 1),
            Act::KeyUp => self.change_key(self.pitch + 1),
            Act::Singer => {
                let quiet_ok = self.song.as_ref().is_some_and(|s| s.karaoke_ok);
                if quiet_ok {
                    self.vocal = match self.vocal {
                        VocalMode::Original => VocalMode::Karaoke,
                        VocalMode::Karaoke => VocalMode::Original,
                    };
                    self.send(Command::SetVocal(self.vocal));
                }
            }
            _ => {}
        }
    }

    /// Tell the engine how the songs should sound.
    fn send_sound(&mut self) {
        self.send(Command::Crossfade(self.set.crossfade as f32));
        self.send(Command::Level(self.set.level));
        let on = self.set.eq_on;
        let eq = self.set.eq();
        self.send(Command::Equalise(if on { eq } else { [0.0; 10] }));
    }

    fn change_speed(&mut self, to: f64) {
        self.speed = (to.clamp(0.5, 1.25) * 20.0).round() / 20.0;
        self.send(Command::SetSpeed(self.speed));
    }

    fn change_key(&mut self, to: i32) {
        self.pitch = to.clamp(-6, 6);
        self.send(Command::SetPitch(self.pitch as f64));
    }

    fn start_tap_sync(&mut self) {
        if self.lyrics.lines.is_empty() {
            self.status = "Load or paste lyrics first.".into();
            return;
        }
        self.stop_practice();
        self.stop_singing();
        self.leave_take();
        self.before_tap = self.lyrics.clone();
        for l in &mut self.lyrics.lines {
            l.start = None;
            l.end = None;
            l.words.clear();
        }
        self.tap_sync = Some(0);
        self.loop_line = false;
        self.send(Command::SetRegion(None));
        self.send(Command::SetSpeed(self.speed));
        self.seek_secs(0.0);
        self.send(Command::Play);
        self.status = "Tap-sync: press Space as each highlighted line begins. Backspace = undo. Tip: slow the song down.".into();
    }

    fn finish_tap_sync(&mut self) {
        self.tap_sync = None;
        let dur = self.song.as_ref().map_or(f64::INFINITY, |s| s.duration);
        let guessed = self.lyrics.fill_untimed(&self.before_tap, dur);
        // Keep order sane even if the user tapped out of order.
        self.lyrics.lines.sort_by(|a, b| {
            a.start
                .partial_cmp(&b.start)
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        self.lyrics.recompute_ends(dur);
        self.save_lyrics();
        self.status = if guessed == 0 {
            "Lyrics synced and saved to your library.".into()
        } else {
            format!("Saved. {guessed} lines were not tapped, so their times are the old ones or a guess.")
        };
    }

    fn cancel_tap_sync(&mut self) {
        self.tap_sync = None;
        self.lyrics = std::mem::take(&mut self.before_tap);
        self.status = "Tap-sync cancelled. Your lyrics are as they were.".into();
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        if let Some(e) = &mut self.engine {
            e.collect_garbage();
        }
        self.poll_background();
        self.update_song_map();
        self.tick_singing();
        self.tick_delay_taps();
        if self.scrub.is_some() && !ctx.input(|i| i.pointer.any_down()) {
            self.end_scrub();
        }
        self.update_lane();
        self.tick_practice();
        self.handle_keys(ctx);
        self.apply_look(ctx);
        // The song may only change by itself while someone just listens.
        let busy = self.way != Way::Listen && self.tab == Tab::Practice
            || self.practice.is_some()
            || self.singing.is_some()
            || self.hearing_take
            || self.checking.is_some()
            || self.scrub.is_some()
            || self.tap_sync.is_some()
            || self.word_taps.is_some()
            || self.delay_taps.is_some();
        self.playing.hold(busy);

        self.paint_picture(ctx);
        self.top_bar(ctx);
        egui::TopBottomPanel::bottom("status").show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(RichText::new(&self.status).weak());
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                    if let Some(d) = self.dict.as_ref().filter(|_| self.tab == Tab::Words) {
                        ui.label(RichText::new(format!("Dictionary: {} words", d.len())).weak());
                    }
                });
            });
        });

        match self.tab {
            Tab::Player => self.player_screen(ctx),
            Tab::Practice => {
                self.sing_screen(ctx);
            }
            Tab::Words => {
                self.side_panel(ctx);
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(th().back()).inner_margin(6))
                    .show(ctx, |ui| {
                        section(ui, "Lyrics", |_| {}, |ui| self.lyrics_view(ui))
                    });
            }
            Tab::Recordings => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(th().back()).inner_margin(6))
                    .show(ctx, |ui| self.recordings_view(ui));
            }
            Tab::Review => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(th().back()).inner_margin(6))
                    .show(ctx, |ui| self.review_view(ui));
            }
            Tab::Settings => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(th().back()).inner_margin(6))
                    .show(ctx, |ui| self.settings_view(ui));
            }
            Tab::Library => {
                egui::CentralPanel::default()
                    .frame(egui::Frame::new().fill(th().back()).inner_margin(6))
                    .show(ctx, |ui| {
                        section(ui, "Library", |_| {}, |ui| self.library_view(ui))
                    });
            }
        }
        self.windows(ctx);
        self.save_settings(ctx);

        // Showing a frame costs far more than drawing it (graphics drivers can
        // use half a core at 60 a second), so show only as many as help.
        let singing = self.practice.is_some()
            || self.singing.is_some()
            || self.checking.is_some()
            || self.tap_sync.is_some()
            || self.word_taps.is_some()
            || self.delay_taps.is_some();
        let waiting = self.playing.opening()
            || self.map.busy()
            || self.lyrics_rx.is_some()
            || self.scan_rx.is_some();
        let song_shown = matches!(self.tab, Tab::Practice | Tab::Words);
        let looking = ctx.input(|i| i.focused);
        let falling =
            self.tab == Tab::Practice && self.set.visual == "Bars" && self.visual.settling();
        let fps = if singing {
            self.set.fps_sing
        } else if song_shown && (self.is_playing() || falling) {
            if looking {
                self.set.fps
            } else {
                self.set.fps_away
            }
        } else if self.tab == Tab::Player && self.is_playing() && looking {
            // A clock and a line of lyrics need no more.
            self.set.fps.min(15.0)
        } else if waiting {
            15.0
        } else {
            4.0
        };
        // egui takes one predicted frame off any delay, so add it back.
        ctx.request_repaint_after(Duration::from_secs_f64(1.0 / fps + 1.0 / 60.0));
    }
}

// ---- panels ------------------------------------------------------------------------

impl App {
    fn top_bar(&mut self, ctx: &egui::Context) {
        egui::TopBottomPanel::top("top").show(ctx, |ui| {
            ui.add_space(6.0);
            egui::menu::bar(ui, |ui| {
                // egui squeezes menu bars to 2 px of padding. One size and one
                // gap for menus and tabs, so the row reads as a row.
                ui.spacing_mut().button_padding = Vec2::new(12.0, 6.0);
                let simple = th().simple;
                ui.spacing_mut().item_spacing.x = if simple { 8.0 } else { 2.0 };
                if !simple {
                    self.file_menu(ui);
                    self.lyrics_menu(ui);
                    ui.add(egui::Separator::default().spacing(17.0));
                }
                for (tab, label) in [
                    (Tab::Library, "Library"),
                    (Tab::Player, "Player"),
                    (Tab::Practice, "Sing"),
                    (Tab::Words, "Words"),
                    (Tab::Recordings, "Recordings"),
                    (Tab::Review, "Review"),
                    (Tab::Settings, "Settings"),
                ] {
                    if simple && matches!(tab, Tab::Words | Tab::Review) {
                        continue;
                    }
                    if ui.add(Key::new(label).on(self.tab == tab)).clicked() {
                        self.go_to(tab);
                    }
                }
                if simple {
                    ui.menu_button("More", |ui| {
                        self.file_menu(ui);
                        self.lyrics_menu(ui);
                        for (tab, label) in [(Tab::Words, "Words"), (Tab::Review, "Review")] {
                            if ui.button(label).clicked() {
                                ui.close_menu();
                                self.go_to(tab);
                            }
                        }
                    });
                }
                if self.playing.opening()
                    || self.lyrics_rx.is_some()
                    || self.search_rx.is_some()
                    || self.dict_rx.is_some()
                {
                    ui.spinner();
                }
            });

            ui.add_space(6.0);
        });
    }

    fn go_to(&mut self, tab: Tab) {
        if self.tab == tab {
            return;
        }
        self.tab = tab;
        self.stop_singing();
        if matches!(tab, Tab::Review | Tab::Library) {
            self.refresh_review();
        }
    }

    fn file_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("File", |ui| {
            if ui.button("Open song...").clicked() {
                ui.close_menu();
                self.open_song_dialog();
            }
            if ui.button("Load dictionary...").clicked() {
                ui.close_menu();
                self.load_dictionary_dialog();
            }
            if ui.button("Send feedback...").clicked() {
                ui.close_menu();
                self.settings_page = options::FEEDBACK_PAGE;
                self.go_to(Tab::Settings);
            }
        });
    }

    fn lyrics_menu(&mut self, ui: &mut egui::Ui) {
        ui.menu_button("Lyrics", |ui| {
            let has_song = self.song.is_some();
            if ui
                .add_enabled(has_song, egui::Button::new("Search online..."))
                .clicked()
            {
                ui.close_menu();
                self.open_lyrics_search();
            }
            if ui
                .add_enabled(has_song, egui::Button::new("Open .lrc / .txt file..."))
                .clicked()
            {
                ui.close_menu();
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("Lyrics", &["lrc", "txt"])
                    .pick_file()
                {
                    match std::fs::read_to_string(&p) {
                        Ok(t) => self.set_lyrics_text(&t, false),
                        Err(e) => self.status = format!("Could not read lyrics: {e}"),
                    }
                }
            }
            if ui
                .add_enabled(has_song, egui::Button::new("Paste lyrics..."))
                .clicked()
            {
                ui.close_menu();
                self.paste_text = self.lyrics.plain_text();
                self.paste_open = true;
            }
            ui.separator();
            let synced = self.lyrics.is_synced();
            if ui
                .add_enabled(synced, egui::Button::new("Check timing against the audio"))
                .clicked()
            {
                ui.close_menu();
                if let Some(msg) = self.auto_sync(true) {
                    self.status = msg;
                }
            }
            ui.horizontal(|ui| {
                ui.label("Timing:");
                if ui
                    .add_enabled(synced, egui::Button::new("0.25 s earlier"))
                    .clicked()
                {
                    self.shift_lyrics(-0.25);
                }
                if ui
                    .add_enabled(synced, egui::Button::new("0.25 s later"))
                    .clicked()
                {
                    self.shift_lyrics(0.25);
                }
            });
            if ui
                .add_enabled(
                    has_song && !self.lyrics.lines.is_empty(),
                    egui::Button::new("Tap to sync (re-time lines)"),
                )
                .clicked()
            {
                ui.close_menu();
                self.start_tap_sync();
            }
            if ui
                .add_enabled(
                    !self.lyrics.lines.is_empty(),
                    egui::Button::new("Export as .lrc..."),
                )
                .clicked()
            {
                ui.close_menu();
                let name = self
                    .song
                    .as_ref()
                    .and_then(|s| s.path.file_stem())
                    .map(|s| format!("{}.lrc", s.to_string_lossy()))
                    .unwrap_or_else(|| "lyrics.lrc".into());
                if let Some(p) = rfd::FileDialog::new()
                    .add_filter("LRC", &["lrc"])
                    .set_file_name(name)
                    .save_file()
                {
                    if let Err(e) = std::fs::write(&p, self.lyrics.to_lrc()) {
                        self.status = format!("Could not save: {e}");
                    } else {
                        self.status = format!("Saved {}", p.display());
                    }
                }
            }
        });
    }

    /// A word list from kaikki.org, made from Wiktionary.
    fn load_dictionary_dialog(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .add_filter("Wiktionary JSONL", &["jsonl", "json"])
            .pick_file()
        {
            self.start_dict_load(p);
        }
    }

    fn open_lyrics_search(&mut self) {
        let Some(s) = &self.song else { return };
        self.search_title = auto::title_candidates(&s.title)
            .last()
            .cloned()
            .unwrap_or_default();
        self.search_artist = auto::primary_artist(&s.artist);
        self.search_open = true;
        self.start_search();
    }

    fn tap_banner(&mut self, ui: &mut egui::Ui, next: usize) {
        egui::Frame::new()
            .fill(th().song.gamma_multiply(0.25))
            .inner_margin(8.0)
            .corner_radius(th().corner)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Line {} of {}", next + 1, self.lyrics.lines.len()))
                            .strong(),
                    );
                    ui.label("Press Space when this starts:");
                    ui.label(RichText::new(&self.lyrics.lines[next].text).strong());
                    if ui.key("Finish now").clicked() {
                        self.finish_tap_sync();
                    }
                    if ui.key("Cancel").clicked() {
                        self.cancel_tap_sync();
                    }
                });
            });
    }

    fn lyrics_view(&mut self, ui: &mut egui::Ui) {
        if self.song.is_none() {
            ui.label(RichText::new("No song open").weak());
            return;
        }
        if let Some(next) = self.tap_sync {
            self.tap_banner(ui, next);
        }
        if self.lyrics.lines.is_empty() {
            let msg = if self.lyrics_rx.is_some() {
                "Looking for lyrics online..."
            } else {
                "No lyrics"
            };
            ui.label(RichText::new(msg).weak());
            return;
        }
        if !self.lyrics_source.is_empty() {
            ui.label(
                RichText::new(format!("Lyrics: {}", self.lyrics_source))
                    .small()
                    .weak(),
            );
        }

        let pos = self.position_secs();
        let playing_line = self.lyrics.line_at(pos);
        let follow_target = if self.tap_sync.is_some() {
            self.tap_sync
        } else if self.is_playing() {
            playing_line
        } else {
            None
        };
        let mut clicked: Option<(usize, bool)> = None;
        let mut action: Option<(usize, bool)> = None; // (line, drill?) else slow loop
        let mut hovered: Option<usize> = None;
        let can_act = self.practice.is_none() && self.tap_sync.is_none() && self.lyrics.is_synced();

        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.add_space(8.0);
                for (i, line) in self.lyrics.lines.iter().enumerate() {
                    let is_now = playing_line == Some(i);
                    let is_sel = self.selected == Some(i);
                    let fill = if is_sel {
                        th().select.gamma_multiply(0.18)
                    } else {
                        Color32::TRANSPARENT
                    };
                    let notes = self
                        .annotations
                        .iter()
                        .filter(|a| a.line_index == i as i64)
                        .count();
                    let prog = self.progress.get(&(i as i64)).copied();

                    let row = ui.horizontal(|ui| {
                        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                            // Fixed-width slot so rows don't shift when buttons appear.
                            ui.allocate_ui_with_layout(
                                Vec2::new(150.0, 24.0),
                                egui::Layout::right_to_left(Align::Center),
                                |ui| {
                                    ui.set_min_width(150.0);
                                    if can_act && (self.hover_line == Some(i) || is_sel) {
                                        if ui
                                            .key("Practice")
                                            .on_hover_text("Learn this line")
                                            .clicked()
                                        {
                                            action = Some((i, true));
                                        }
                                        if ui
                                            .key("Slow")
                                            .on_hover_text("Loop this line at 50% speed")
                                            .clicked()
                                        {
                                            action = Some((i, false));
                                        }
                                    }
                                },
                            );
                            let resp = egui::Frame::new()
                                .fill(fill)
                                .inner_margin(egui::Margin::symmetric(8, 4))
                                .corner_radius(th().corner)
                                .show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    // Explicit: the row around this runs right to left, which
                                    // would also reverse the words.
                                    ui.with_layout(
                                        egui::Layout::left_to_right(Align::Center)
                                            .with_main_wrap(true),
                                        |ui| {
                                            let ts = line
                                                .start
                                                .map(fmt_time)
                                                .unwrap_or_else(|| "--:--".into());
                                            ui.label(RichText::new(ts).monospace().weak().small());
                                            let size = if is_now { 22.0 } else { 17.0 };
                                            if is_now && !line.words.is_empty() {
                                                // Word-level karaoke fill.
                                                for w in &line.words {
                                                    let sung = w.start <= pos;
                                                    let c = if sung {
                                                        th().song
                                                    } else {
                                                        ui.visuals().text_color()
                                                    };
                                                    ui.label(
                                                        RichText::new(&w.text)
                                                            .size(size)
                                                            .color(c)
                                                            .strong(),
                                                    );
                                                }
                                            } else {
                                                let mut rt = RichText::new(&line.text).size(size);
                                                if is_now {
                                                    rt = rt.color(th().song).strong();
                                                }
                                                ui.label(rt);
                                            }
                                            if notes > 0 {
                                                ui.label(
                                                    RichText::new(format!(
                                                        "{notes} note{}",
                                                        if notes == 1 { "" } else { "s" }
                                                    ))
                                                    .small()
                                                    .color(th().lit),
                                                );
                                            }
                                            if let Some(p) = prog {
                                                let c =
                                                    if p.best_score >= self.set.pass_score as f32 {
                                                        th().you
                                                    } else {
                                                        th().miss
                                                    };
                                                ui.label(
                                                    RichText::new(format!(
                                                        "best {:.0}",
                                                        p.best_score
                                                    ))
                                                    .small()
                                                    .color(c),
                                                );
                                            }
                                        },
                                    );
                                });
                            let r = resp.response.interact(egui::Sense::click());
                            if r.clicked() {
                                clicked = Some((i, false));
                            }
                            if r.double_clicked() {
                                clicked = Some((i, true));
                            }
                            r
                        })
                        .inner
                    });
                    let r = row.inner;
                    if row.response.contains_pointer() {
                        hovered = Some(i);
                    }
                    if self.set.follow && follow_target == Some(i) {
                        r.scroll_to_me(Some(Align::Center));
                    }
                }
                ui.add_space(120.0);
            });

        self.hover_line = hovered;
        match action {
            Some((i, true)) => self.drill_line(i),
            Some((i, false)) => self.slow_loop_line(i),
            None => {}
        }
        if let Some((i, play)) = clicked {
            if self.practice.is_none() && self.tap_sync.is_none() {
                self.select_line(i, true);
                if play {
                    self.play_line(i);
                }
            }
        }
    }

    fn side_panel(&mut self, ctx: &egui::Context) {
        egui::SidePanel::right("side")
            .default_width(340.0)
            .resizable(true)
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        let Some(i) = self.selected.filter(|&i| i < self.lyrics.lines.len()) else {
                            ui.label(RichText::new("No line selected").weak());
                            return;
                        };
                        let line = self.lyrics.lines[i].clone();
                        ui.heading(format!("Line {}", i + 1));
                        if let (Some(s), Some(e)) = (line.start, line.end) {
                            ui.label(
                                RichText::new(format!("{} - {}", fmt_time(s), fmt_time(e)))
                                    .weak()
                                    .monospace(),
                            );
                        }
                        ui.label(RichText::new(&line.text).size(18.0).strong());
                        ui.horizontal(|ui| {
                            let can = self.practice.is_none() && line.start.is_some();
                            if ui.add_enabled(can, Key::new("Play line")).clicked() {
                                self.play_line(i);
                            }
                            if ui.add_enabled(can, Key::new("Play at 70%")).clicked() {
                                self.speed = 0.7;
                                self.send(Command::SetSpeed(0.7));
                                self.play_line(i);
                            }
                        });

                        ui.separator();
                        ui.label(RichText::new("Dictionary").small().weak());
                        ui.horizontal_wrapped(|ui| {
                            for w in tokenize(&line.text) {
                                let sel = self.lookup_word.as_deref() == Some(w.as_str());
                                if ui.selectable_label(sel, &w).clicked() {
                                    self.note_word = w.clone();
                                    self.card_front = w.clone();
                                    self.lookup_word = Some(w);
                                }
                            }
                        });
                        if let Some(w) = self.lookup_word.clone() {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(&w).strong().size(16.0));
                                match &self.dict {
                                    Some(d) => {
                                        let entries = d.lookup(&w);
                                        if entries.is_empty() {
                                            ui.label(RichText::new("Not in dictionary").weak());
                                        }
                                        for e in entries.iter().take(4) {
                                            ui.label(RichText::new(&e.pos).italics().weak());
                                            for (k, g) in e.glosses.iter().take(3).enumerate() {
                                                ui.label(format!("{}. {g}", k + 1));
                                            }
                                        }
                                        if let Some(g) =
                                            entries.first().and_then(|e| e.glosses.first())
                                        {
                                            if ui.key("Make card").clicked() {
                                                self.card_front = w.clone();
                                                self.card_back = g.clone();
                                            }
                                        }
                                    }
                                    None => {
                                        ui.label(RichText::new("No dictionary loaded").weak());
                                    }
                                }
                            });
                        }

                        ui.separator();
                        ui.label(RichText::new("Notes").strong());
                        let mut delete = None;
                        for a in self.annotations.iter().filter(|a| a.line_index == i as i64) {
                            egui::Frame::group(ui.style()).show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.horizontal(|ui| {
                                    let head = match &a.word {
                                        Some(w) if !w.is_empty() => {
                                            format!("{}: \"{}\"", a.kind, w)
                                        }
                                        _ => a.kind.clone(),
                                    };
                                    ui.label(RichText::new(head).small().color(th().lit));
                                    ui.with_layout(
                                        egui::Layout::right_to_left(Align::Center),
                                        |ui| {
                                            if ui
                                                .key("Delete")
                                                .on_hover_text("Delete note")
                                                .clicked()
                                            {
                                                delete = Some(a.id);
                                            }
                                        },
                                    );
                                });
                                ui.label(&a.text);
                            });
                        }
                        if let (Some(id), Some(st)) = (delete, &self.store) {
                            let _ = st.delete_annotation(id);
                            self.reload_song_data();
                        }

                        let song_id = self.song.as_ref().and_then(|s| s.id);
                        ui.add_space(4.0);
                        ui.horizontal(|ui| {
                            egui::ComboBox::from_id_salt("note_kind")
                                .selected_text(&self.note_kind)
                                .show_ui(ui, |ui| {
                                    for k in ANNOTATION_KINDS {
                                        ui.selectable_value(&mut self.note_kind, k.to_string(), k);
                                    }
                                });
                            ui.add(
                                egui::TextEdit::singleline(&mut self.note_word)
                                    .hint_text("Word")
                                    .desired_width(120.0),
                            );
                        });
                        ui.add(
                            egui::TextEdit::multiline(&mut self.note_text)
                                .hint_text("Note")
                                .desired_rows(3)
                                .desired_width(f32::INFINITY),
                        );
                        if ui
                            .add_enabled(
                                song_id.is_some() && !self.note_text.trim().is_empty(),
                                Key::new("Save note"),
                            )
                            .clicked()
                        {
                            if let (Some(st), Some(id)) = (&self.store, song_id) {
                                let word = Some(self.note_word.trim()).filter(|w| !w.is_empty());
                                let _ = st.add_annotation(
                                    id,
                                    i as i64,
                                    word,
                                    &self.note_kind,
                                    self.note_text.trim(),
                                );
                                self.note_text.clear();
                                self.reload_song_data();
                            }
                        }

                        ui.separator();
                        ui.label(RichText::new("Flashcard").strong());
                        ui.add(
                            egui::TextEdit::singleline(&mut self.card_front)
                                .hint_text("Front")
                                .desired_width(f32::INFINITY),
                        );
                        ui.add(
                            egui::TextEdit::singleline(&mut self.card_back)
                                .hint_text("Back")
                                .desired_width(f32::INFINITY),
                        );
                        ui.horizontal(|ui| {
                            if ui.key("Whole line").clicked() {
                                self.card_front = line.text.clone();
                            }
                            let ok = !self.card_front.trim().is_empty()
                                && !self.card_back.trim().is_empty();
                            if ui.add_enabled(ok, Key::new("Add card")).clicked() {
                                if let Some(st) = &self.store {
                                    let _ = st.add_card(
                                        song_id,
                                        self.card_front.trim(),
                                        self.card_back.trim(),
                                    );
                                    self.status =
                                        format!("Flashcard added: {}", self.card_front.trim());
                                    self.card_front.clear();
                                    self.card_back.clear();
                                }
                            }
                        });
                    });
            });
    }

    fn review_view(&mut self, ui: &mut egui::Ui) {
        ui.columns(2, |cols| {
            let mut open: Option<(SongRow, usize)> = None;
            section(
                &mut cols[0],
                &format!("Lines due: {}", self.due_lines.len()),
                |_| {},
                |ui| {
                    egui::ScrollArea::vertical()
                        .id_salt("due_lines")
                        .show(ui, |ui| {
                            for d in &self.due_lines {
                                egui::Frame::group(ui.style()).show(ui, |ui| {
                                    ui.set_width(ui.available_width());
                                    ui.label(
                                        RichText::new(format!(
                                            "{} - {}",
                                            d.song.artist, d.song.title
                                        ))
                                        .small()
                                        .weak(),
                                    );
                                    ui.label(RichText::new(&d.text).size(16.0));
                                    ui.horizontal(|ui| {
                                        ui.label(
                                            RichText::new(format!(
                                                "best {:.0} | {} attempts",
                                                d.progress.best_score, d.progress.attempts
                                            ))
                                            .small(),
                                        );
                                        if ui.key("Practice").clicked() {
                                            open = Some((d.song.clone(), d.line as usize));
                                        }
                                    });
                                });
                            }
                            if self.due_lines.is_empty() {
                                ui.label(RichText::new("None").weak());
                            }
                        });
                },
            );
            if let Some((song, line)) = open {
                self.tab = Tab::Practice;
                if self.song.as_ref().and_then(|s| s.id) == Some(song.id) {
                    self.select_line(line, true);
                } else if Path::new(&song.path).exists() {
                    self.pending_select = Some(line);
                    self.open_song(PathBuf::from(&song.path));
                } else {
                    self.status = format!(
                        "File not found: {}. Open it again from its new location.",
                        song.path
                    );
                }
            }

            section(
                &mut cols[1],
                &format!("Flashcards due: {}", self.due_cards.len()),
                |_| {},
                |ui| {
                    if let Some(card) = self.due_cards.first().cloned() {
                        egui::Frame::group(ui.style())
                            .inner_margin(16.0)
                            .show(ui, |ui| {
                                ui.set_width(ui.available_width());
                                ui.label(RichText::new(&card.front).size(24.0).strong());
                                ui.add_space(8.0);
                                if self.card_revealed {
                                    ui.label(RichText::new(&card.back).size(18.0));
                                    ui.add_space(8.0);
                                    ui.horizontal(|ui| {
                                        for (label, q) in
                                            [("Again", 1u8), ("Hard", 3), ("Good", 4), ("Easy", 5)]
                                        {
                                            if ui.key(label).clicked() {
                                                if let Some(st) = &self.store {
                                                    let _ = st.review_card(&card, q, srs::now());
                                                }
                                                self.due_cards.remove(0);
                                                self.card_revealed = false;
                                            }
                                        }
                                        if ui.key("Delete").on_hover_text("Delete card").clicked() {
                                            if let Some(st) = &self.store {
                                                let _ = st.delete_card(card.id);
                                            }
                                            self.due_cards.remove(0);
                                            self.card_revealed = false;
                                        }
                                    });
                                } else if ui.key("Show answer").clicked() {
                                    self.card_revealed = true;
                                }
                            });
                    } else {
                        let total = self
                            .store
                            .as_ref()
                            .and_then(|s| s.card_count().ok())
                            .unwrap_or(0);
                        ui.label(format!("None due, {total} in deck"));
                    }
                    if ui.key("Refresh").clicked() {
                        self.refresh_review();
                    }
                },
            );
        });
    }

    fn reload_tracks(&mut self) {
        let Some(st) = &self.store else { return };
        self.folders = st.folders().unwrap_or_default();
        self.index = Index::new(st.tracks().unwrap_or_default());
        self.found = self.index.search(&self.search);
        let paths = self.index.tracks.iter().enumerate();
        self.by_path = paths.map(|(i, t)| (PathBuf::from(&t.path), i)).collect();
    }

    /// Look for new, changed and deleted files in the background.
    fn start_scan(&mut self) {
        if self.folders.is_empty() || self.scan_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.scan = Default::default();
        let progress = self.scan.clone();
        std::thread::spawn(move || {
            let res = Store::open(&db_path()).and_then(|mut st| library::scan(&mut st, &progress));
            let _ = tx.send(res.map_err(|e| format!("{e:#}")));
        });
        self.scan_rx = Some(rx);
    }

    fn add_folder(&mut self) {
        if let (Some(dir), Some(st)) = (rfd::FileDialog::new().pick_folder(), &self.store) {
            let _ = st.add_folder(&dir.to_string_lossy());
            self.reload_tracks();
            self.start_scan();
        }
    }

    /// Play this track, and then the rest of the list on screen.
    fn play_track(&mut self, i: usize) {
        let path = PathBuf::from(&self.index.tracks[i].path);
        if !path.exists() {
            self.status = format!("File not found: {}", path.display());
            return;
        }
        let list = |k: &usize| PathBuf::from(&self.index.tracks[*k].path);
        let all: Vec<PathBuf> = self.found.iter().map(list).collect();
        let first = self.found.iter().position(|k| *k == i);
        self.go_to(Tab::Player);
        match first {
            Some(first) => self.open_list(all, first, true),
            None => self.open_list(vec![path], 0, true),
        }
    }

    fn library_view(&mut self, ui: &mut egui::Ui) {
        use std::sync::atomic::Ordering::Relaxed;
        ui.horizontal(|ui| {
            ui.pick(&mut self.practised_only, false, "All music");
            ui.pick(&mut self.practised_only, true, "Opened songs");
            ui.add_space(8.0);
            if ui.key("Add folder").clicked() {
                self.add_folder();
            }
            if self.scan_rx.is_some() {
                ui.spinner();
                ui.label(format!(
                    "{} of {}",
                    self.scan.done.load(Relaxed),
                    self.scan.total.load(Relaxed)
                ));
                if ui.key("Stop").clicked() {
                    self.scan.cancel.store(true, Relaxed);
                }
            }
        });
        ui.add_space(4.0);
        if self.practised_only {
            self.practised_view(ui);
            return;
        }

        let mut play = None;
        ui.horizontal(|ui| {
            let hint = "Search";
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text(hint)
                    .desired_width(420.0),
            );
            if std::mem::take(&mut self.focus_search) {
                r.request_focus();
            }
            if r.changed() {
                self.found = self.index.search(&self.search);
            }
            if r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                play = self.found.first().copied();
            }
            ui.label(
                RichText::new(format!(
                    "{} of {} tracks",
                    self.found.len(),
                    self.index.tracks.len()
                ))
                .weak(),
            );
        });
        ui.add_space(4.0);
        if self.index.tracks.is_empty() {
            ui.label(RichText::new("No music folders").weak());
        }

        let width = ui.available_width() - 16.0;
        let cols = [width * 0.38, width * 0.25, width * 0.28, width * 0.09];
        let height = ui.spacing().interact_size.y;
        let (head, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
        let mut x = head.left() + 6.0;
        for (name, w) in ["Title", "Artist", "Album", "Time"].into_iter().zip(cols) {
            ui.painter().text(
                egui::pos2(x, head.center().y),
                egui::Align2::LEFT_CENTER,
                name,
                egui::TextStyle::Small.resolve(ui.style()),
                th().weak,
            );
            x += w;
        }
        ui.painter().hline(
            head.x_range(),
            head.bottom(),
            egui::Stroke::new(1.0, th().edge),
        );
        // Only visible rows are laid out, so library size doesn't matter.
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show_rows(ui, height, self.found.len(), |ui, rows| {
                for row in rows {
                    let i = self.found[row];
                    let t = &self.index.tracks[i];
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
                    let playing = self
                        .song
                        .as_ref()
                        .is_some_and(|s| s.path == Path::new(&t.path));
                    widgets::row_back(ui, rect, row, playing, resp.hovered());
                    let mut x = rect.left() + 6.0;
                    let secs = t.duration.round() as u64;
                    let len = format!("{}:{:02}", secs / 60, secs % 60);
                    let cells = [&t.title, &t.artist, &t.album, &len];
                    for (k, (text, w)) in cells.into_iter().zip(cols).enumerate() {
                        let cell = egui::Rect::from_min_size(
                            egui::pos2(x, rect.top()),
                            Vec2::new(w - 10.0, height),
                        );
                        let mut text = RichText::new(text);
                        if k > 0 {
                            text = text.color(ui.visuals().text_color().gamma_multiply(0.75));
                        }
                        let label = egui::Label::new(text)
                            .truncate()
                            .selectable(false)
                            .sense(egui::Sense::hover());
                        let mut child = ui.new_child(
                            egui::UiBuilder::new()
                                .max_rect(cell)
                                .layout(egui::Layout::left_to_right(Align::Center)),
                        );
                        child.add(label);
                        x += w;
                    }
                    if resp.double_clicked() {
                        play = Some(i);
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Play").clicked() {
                            play = Some(i);
                            ui.close_menu();
                        }
                        for (name, soon) in [("Play next", true), ("Add to queue", false)] {
                            if ui.button(name).clicked() {
                                self.playing.state().queue.add(PathBuf::from(&t.path), soon);
                                ui.close_menu();
                            }
                        }
                    });
                }
            });
        if let Some(i) = play {
            self.play_track(i);
        }
    }

    fn practised_view(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        let mut remove = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("lib")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    for s in &self.library {
                        ui.label(RichText::new(&s.title).strong());
                        ui.label(&s.artist);
                        ui.label(fmt_time(s.duration));
                        ui.horizontal(|ui| {
                            if ui.key("Open").clicked() {
                                open = Some(s.clone());
                            }
                            if ui
                                .key("Remove")
                                .on_hover_text("Deletes notes and progress, not the file")
                                .clicked()
                            {
                                remove = Some(s.id);
                            }
                        });
                        ui.end_row();
                    }
                });
        });
        if let Some(s) = open {
            if Path::new(&s.path).exists() {
                self.tab = Tab::Practice;
                self.open_song(PathBuf::from(&s.path));
            } else {
                self.status = format!("File not found: {}", s.path);
            }
        }
        if let (Some(id), Some(st)) = (remove, &self.store) {
            let _ = st.delete_song(id);
            self.refresh_review();
        }
    }

    fn windows(&mut self, ctx: &egui::Context) {
        if self.paste_open {
            let mut open = true;
            let mut apply = false;
            egui::Window::new("Paste lyrics")
                .open(&mut open)
                .default_size([420.0, 480.0])
                .show(ctx, |ui| {
                    ui.label(RichText::new("Plain text or LRC").small().weak());
                    egui::ScrollArea::vertical()
                        .max_height(380.0)
                        .show(ui, |ui| {
                            ui.add(
                                egui::TextEdit::multiline(&mut self.paste_text)
                                    .desired_rows(18)
                                    .desired_width(f32::INFINITY)
                                    .code_editor(),
                            );
                        });
                    apply = ui.key("Use these lyrics").clicked();
                });
            if apply {
                let t = std::mem::take(&mut self.paste_text);
                self.set_lyrics_text(&t, false);
                open = false;
            }
            self.paste_open = open;
        }

        if self.search_open {
            let mut open = true;
            let mut go = false;
            let mut chosen: Option<usize> = None;
            let song_dur = self.song.as_ref().map(|s| s.duration);
            egui::Window::new("Search lyrics online")
                .open(&mut open)
                .default_size([640.0, 420.0])
                .show(ctx, |ui| {
                    ui.label(
                        RichText::new("lrclib.net receives the title and artist")
                            .small()
                            .weak(),
                    );
                    ui.horizontal(|ui| {
                        ui.label("Title");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.search_title).desired_width(220.0),
                        );
                        ui.label("Artist");
                        ui.add(
                            egui::TextEdit::singleline(&mut self.search_artist)
                                .desired_width(160.0),
                        );
                        go = ui.key("Search").clicked();
                        if self.search_rx.is_some() {
                            ui.spinner();
                        }
                    });
                    ui.separator();
                    egui::ScrollArea::vertical().show(ui, |ui| {
                        egui::Grid::new("search_results")
                            .striped(true)
                            .num_columns(5)
                            .show(ui, |ui| {
                                ui.label(RichText::new("Title").strong());
                                ui.label(RichText::new("Artist / album").strong());
                                ui.label(RichText::new("Length").strong());
                                ui.label(RichText::new("Type").strong());
                                ui.label("");
                                ui.end_row();
                                for (i, m) in self.search_results.iter().enumerate() {
                                    let t = &m.track;
                                    ui.label(t.track_name.as_deref().unwrap_or(""));
                                    ui.label(format!(
                                        "{} / {}",
                                        t.artist_name.as_deref().unwrap_or(""),
                                        t.album_name.as_deref().unwrap_or("")
                                    ));
                                    let len = t.duration.map(fmt_time).unwrap_or_default();
                                    let diff = match (t.duration, song_dur) {
                                        (Some(a), Some(b)) => format!(" ({:+.0} s)", a - b),
                                        _ => String::new(),
                                    };
                                    ui.label(format!("{len}{diff}"));
                                    ui.label(if t.is_synced() { "synced" } else { "plain" });
                                    if ui.key("Use").clicked() {
                                        chosen = Some(i);
                                    }
                                    ui.end_row();
                                }
                            });
                    });
                });
            if go {
                self.start_search();
            }
            if let Some(i) = chosen {
                let m = self.search_results[i].clone();
                self.lyrics_job += 1; // cancel any automatic result still in flight
                self.lyrics_rx = None;
                self.apply_online(&m);
                open = false;
            }
            self.search_open = open;
        }
    }
}

// ---- coach -------------------------------------------------------------------------

impl App {
    /// Work out word ticks and notes for the lines in the lane, in the
    /// background, whenever those lines change.
    fn update_lane(&mut self) {
        if let Some(rx) = &self.lane.rx {
            if let Ok(words) = rx.try_recv() {
                self.lane.words = words;
                self.lane.rx = None;
            }
        }
        let Some(song) = &self.song else {
            self.lane = LaneState::default();
            return;
        };
        let playing = self
            .is_playing()
            .then(|| self.lyrics.line_at(self.position_secs()))
            .flatten();
        let (a, b) = match &self.practice {
            Some(p) => match p.session.current_unit() {
                Some(u) => u,
                None => return,
            },
            // Between lines, stay on the last one shown.
            None => match &self.word_taps {
                Some(t) => (t.line, t.line),
                None => playing.or(self.selected).map_or((0, 0), |i| (i, i)),
            },
        };
        let (Some((start, _)), Some((_, end))) = (self.lyrics.span(a), self.lyrics.span(b)) else {
            self.lane = LaneState::default();
            return;
        };
        let text = &self.lyrics.lines[a].text;
        let l = &self.lane;
        if l.unit == Some((a, b)) && l.start == start && l.end == end && l.text == *text {
            return;
        }
        let (tx, rx) = channel();
        let mut words = self.map.unit(a, b);
        let (guide, sr) = (song.guide.clone(), song.sample_rate);
        std::thread::spawn(move || {
            coach::add_notes(&mut words, &guide, sr);
            let _ = tx.send(words);
        });
        self.lane = LaneState {
            unit: Some((a, b)),
            start,
            end,
            text: text.clone(),
            words: Vec::new(),
            rx: Some(rx),
        };
    }
}
