use std::mem::ManuallyDrop;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver};
use std::sync::Arc;
use std::time::Duration;

use anyhow::Result;
use egui::{Align, Color32, Key, RichText, Vec2};

use corvio_core::audio::buffer::{SharedTrack, Track};
use corvio_core::audio::decode::{decode_file, guess_from_filename, TrackMeta};
use corvio_core::audio::engine::{Command, Engine, Region, RegionMode, VocalMode};
use corvio_core::audio::input::Recorder;
use corvio_core::dsp::{fingerprint, karaoke};
use corvio_core::learn::dictionary::{tokenize, Dictionary};
use corvio_core::learn::srs;
use corvio_core::library::{self, Index, ScanProgress, ScanStats};
use corvio_core::lyrics::align;
use corvio_core::lyrics::auto::{self, OnlineMatch, Query};
use corvio_core::lyrics::lrc::{self, Lyrics};
use corvio_core::practice::coach::{self, Focus, WordTick};
use corvio_core::practice::plan::PracticeOrder;
use corvio_core::practice::score::AttemptScore;
use corvio_core::practice::session::{EchoMode, PracticeConfig, Stage, UnitResult};
use corvio_core::practice::take::LivePitch;
use corvio_core::store::{
    Annotation, Card, LineProgress, SongId, SongRow, Store, ANNOTATION_KINDS,
};

use crate::mascot::{Crow, Mood, Show};
use crate::practice::Practice;
use crate::widgets::{self, fmt_time, ACCENT, SELECT};

mod sing;
use sing::{Finished, Singing, SongMap, Way};

/// Formats offered in the Open dialog. Opus/WMA/WavPack/APE/AC3/DSD and the
/// video containers decode through FFmpeg when it is installed.
const AUDIO_EXTS: &[&str] = &[
    "mp3", "mp2", "flac", "wav", "aif", "aiff", "caf", "ogg", "oga", "m4a", "m4b", "mp4", "aac",
    "alac", "mka", "opus", "webm", "wma", "wv", "ape", "ac3", "eac3", "dts", "dsf", "dff", "tta",
    "mpc", "amr", "mkv", "mov",
];

/// Tries per step before the coach moves on.
const MAX_ATTEMPTS: u32 = 4;

/// Everything computed off the UI thread when a song is opened.
struct LoadResult {
    path: PathBuf,
    meta: TrackMeta,
    track: SharedTrack,
    fp: Vec<u32>,
    guide: Vec<f32>,
    peaks: Vec<(f32, f32)>,
    karaoke_ok: bool,
    centre: f32,
    vocal_env: Vec<f32>,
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
}

#[derive(PartialEq, Clone, Copy)]
enum Tab {
    Practice,
    Words,
    Recordings,
    Review,
    Library,
}

#[derive(PartialEq, Clone, Copy)]
enum LadderPreset {
    Gentle,
    Quick,
    FullSpeed,
}

impl LadderPreset {
    fn speeds(self) -> Vec<f64> {
        match self {
            Self::Gentle => vec![0.6, 0.8, 1.0],
            Self::Quick => vec![0.75, 1.0],
            Self::FullSpeed => vec![1.0],
        }
    }
    fn label(self) -> &'static str {
        match self {
            Self::Gentle => "60%, 80%, 100%",
            Self::Quick => "75%, 100%",
            Self::FullSpeed => "100% only",
        }
    }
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

    selected: Option<usize>,
    pending_select: Option<usize>,
    /// Lyric row under the mouse last frame (its buttons are shown).
    hover_line: Option<usize>,
    speed: f64,
    /// Transpose in semitones.
    pitch: i32,
    vocal: VocalMode,
    volume: f32,
    loop_line: bool,
    follow: bool,
    tab: Tab,

    loading: Option<Receiver<Result<LoadResult, String>>>,
    /// Background automatic-lyrics job, tagged with the song it belongs to.
    lyrics_rx: Option<(u64, Receiver<Result<Option<OnlineMatch>, String>>)>,
    lyrics_job: u64,
    lyrics_source: String,
    auto_lyrics: bool,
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

    lookup_word: Option<String>,
    note_kind: String,
    note_word: String,
    note_text: String,
    card_front: String,
    card_back: String,

    practice: Option<Practice>,
    practice_mode: EchoMode,
    practice_order: PracticeOrder,
    ladder: LadderPreset,
    pass_score: f32,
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
    /// Start playing when the song being loaded is ready.
    play_on_load: bool,
    /// Lyrics as they were before tap-to-sync, for undoing it.
    before_tap: Lyrics,

    way: Way,
    map: SongMap,
    singing: Option<Singing>,
    finished_take: Option<Finished>,
    /// The engine is playing the recording, not the song.
    hearing_take: bool,
    only_me: bool,
    /// "Check my pitch" is on.
    checking: Option<LivePitch>,
    /// The singer's own correction for headphone and microphone delay.
    my_delay: f64,
    /// Line last scrolled to in the list.
    listed_line: Option<usize>,
    last_score: Option<AttemptScore>,

    crow: Crow,
    /// Slow average of the output level, so the crow nods to changes in it.
    level_avg: f32,
    /// Attempts the crow has already reacted to.
    seen_scores: u32,
    lane: LaneState,

    status: String,
}

/// Where the library database lives. Portable mode: if a folder named
/// `CorvioData` (or a file named `portable`) sits next to the executable,
/// everything is kept there, so the app runs from a USB stick or any folder
/// without touching the user profile.
fn data_dir() -> PathBuf {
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

fn load_song(path: PathBuf) -> Result<LoadResult> {
    let (buf, meta) = decode_file(&path)?;
    let (karaoke_buf, karaoke_ok) = karaoke::make_karaoke(&buf);
    let centre = karaoke::centre_ratio(&buf);
    let guide = karaoke::vocal_guide(&buf);
    let fp = fingerprint::fingerprint(&buf);
    let peaks = buf.peaks(4000);
    let vocal_env = align::vocal_envelope(&buf);
    let track = Arc::new(Track {
        original: buf,
        karaoke: karaoke_buf,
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
    })
}

impl App {
    pub fn new(_cc: &eframe::CreationContext<'_>) -> Self {
        let mut status = String::new();
        let engine = if std::env::var_os("CORVIO_TEST_MIC").is_some() {
            Ok(Engine::silent())
        } else {
            Engine::new()
        };
        let engine = match engine {
            Ok(e) => Some(e),
            Err(e) => {
                status = format!("Audio output unavailable: {e}");
                None
            }
        };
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
            engine,
            store,
            song: None,
            lyrics: Lyrics::default(),
            annotations: Vec::new(),
            progress: Default::default(),
            selected: None,
            hover_line: None,
            pending_select: None,
            speed: 1.0,
            pitch: 0,
            vocal: VocalMode::Original,
            volume: 1.0,
            loop_line: false,
            follow: true,
            tab: Tab::Practice,
            loading: None,
            lyrics_rx: None,
            lyrics_job: 0,
            lyrics_source: String::new(),
            auto_lyrics: true,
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
            lookup_word: None,
            note_kind: ANNOTATION_KINDS[0].to_string(),
            note_word: String::new(),
            note_text: String::new(),
            card_front: String::new(),
            card_back: String::new(),
            practice: None,
            practice_mode: EchoMode::Guided,
            practice_order: PracticeOrder::Sequential,
            ladder: LadderPreset::Gentle,
            pass_score: 65.0,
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
            play_on_load: false,
            before_tap: Lyrics::default(),
            way: Way::Listen,
            map: SongMap::default(),
            singing: None,
            finished_take: None,
            hearing_take: false,
            only_me: false,
            checking: None,
            my_delay: 0.0,
            listed_line: None,
            last_score: None,
            crow: Crow::new(Show::Animated),
            level_avg: 0.0,
            seen_scores: 0,
            lane: LaneState::default(),
            status,
        };
        app.auto_lyrics = app
            .store
            .as_ref()
            .and_then(|s| s.setting("auto_lyrics_online").ok().flatten())
            .as_deref()
            != Some("0");
        app.my_delay = app
            .store
            .as_ref()
            .and_then(|s| s.setting("voice_delay").ok().flatten())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0);
        if let Some(v) = app
            .store
            .as_ref()
            .and_then(|s| s.setting("crow").ok().flatten())
        {
            if let Some(show) = Show::ALL.into_iter().find(|x| x.label() == v) {
                app.crow.show = show;
            }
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
        app.start_scan();
        app
    }

    fn send(&mut self, cmd: Command) {
        if let Some(e) = &mut self.engine {
            e.send(cmd);
        }
    }

    fn position_secs(&self) -> f64 {
        match (&self.engine, &self.song) {
            (Some(e), Some(s)) => {
                let t = e.status().position() as f64 / s.sample_rate as f64;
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

    pub fn open_song(&mut self, path: PathBuf) {
        self.stop_practice();
        self.stop_singing();
        self.checking = None;
        let (tx, rx) = channel();
        self.status = format!("Loading {}...", path.display());
        std::thread::spawn(move || {
            let _ = tx.send(load_song(path).map_err(|e| format!("{e:#}")));
        });
        self.loading = Some(rx);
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
        let sample_rate = r.track.original.sample_rate;
        if let Some(e) = &mut self.engine {
            e.load(r.track.clone());
        }
        self.send(Command::SetSpeed(self.speed));
        self.send(Command::SetPitch(self.pitch as f64));
        self.send(Command::SetVocal(self.vocal));
        self.send(Command::SetVolume(self.volume));
        self.hearing_take = false;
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
        });
        self.start_song_map();
        self.selected = self.pending_select.take();
        self.tap_sync = None;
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
                let note = if from_library {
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
            None if self.auto_lyrics => {
                self.status = format!("Loaded \"{title}\". Looking for lyrics online...");
                self.start_auto_lyrics();
            }
            None => {
                self.status =
                    format!("Loaded \"{title}\". No lyrics found. Use Lyrics > Search online.")
            }
        }
        if self.lyrics.lines.is_empty() {
            self.lyrics.title = Some(title);
            self.lyrics.artist = Some(artist);
        }
        self.reload_song_data();
        self.apply_loop();
        if std::mem::take(&mut self.play_on_load) {
            self.send(Command::Play);
        }
    }

    fn reload_song_data(&mut self) {
        let id = self.song.as_ref().and_then(|s| s.id);
        if let (Some(st), Some(id)) = (&self.store, id) {
            self.annotations = st.annotations(id).unwrap_or_default();
            self.progress = st.line_progress(id).unwrap_or_default();
        } else {
            self.annotations.clear();
            self.progress.clear();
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
        if let Some(rx) = &self.loading {
            if let Ok(res) = rx.try_recv() {
                self.loading = None;
                match res {
                    Ok(r) => self.finish_load(r),
                    Err(e) => {
                        self.play_on_load = false;
                        self.status = format!("Could not open song: {e}");
                    }
                }
            }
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

    fn start_practice(&mut self, lines: (usize, usize)) {
        let cfg = PracticeConfig {
            mode: self.practice_mode,
            order: self.practice_order,
            speeds: self.ladder.speeds(),
            pass_score: self.pass_score,
            max_attempts: MAX_ATTEMPTS,
        };
        self.start_practice_with(lines, cfg);
    }

    /// One line with the coach: say it in rhythm at half speed, sing it on one
    /// note, then the melody at 50%, 75% and full speed.
    fn drill_line(&mut self, i: usize) {
        let cfg = PracticeConfig {
            mode: EchoMode::Guided,
            order: PracticeOrder::Sequential,
            speeds: vec![0.5, 0.75, 1.0],
            pass_score: self.pass_score,
            max_attempts: MAX_ATTEMPTS,
        };
        self.selected = Some(i);
        self.tab = Tab::Practice;
        self.start_practice_with((i, i), cfg);
    }

    /// Loop one line at half speed so every syllable can be heard.
    fn slow_loop_line(&mut self, i: usize) {
        self.select_line(i, false);
        self.speed = 0.5;
        self.send(Command::SetSpeed(0.5));
        self.loop_line = true;
        self.play_line(i);
        self.status = "Looping this line at 50%. Press Space to stop, or untick Loop line.".into();
    }

    fn start_practice_with(&mut self, lines: (usize, usize), cfg: PracticeConfig) {
        self.stop_singing();
        self.leave_take();
        self.tab = Tab::Practice;
        self.way = Way::Learn;
        if !self.lyrics.is_synced() {
            self.status = "Practice needs synced lyrics (timestamps). Tap-sync them first.".into();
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
            .map(|l| (l.start.unwrap_or(0.0), l.end.unwrap_or(0.0)))
            .collect();
        let sr = self.song.as_ref().unwrap().sample_rate;
        let engine = self.engine.as_mut().unwrap();
        let mut p = Practice::start(cfg, spans, lines, sr, engine, mic);
        p.transpose = self.pitch as f32;
        self.practice = Some(p);
        self.last_results.clear();
        self.tap_sync = None;
        self.seen_scores = 0;
        self.status = "Practice started. Use headphones, so the mic hears only you.".into();
    }

    fn stop_practice(&mut self) {
        if let Some(mut p) = self.practice.take() {
            self.last_score = p.last_score.clone();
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
        if p.scored != self.seen_scores {
            self.seen_scores = p.scored;
            let passed = p
                .last_score
                .as_ref()
                .is_some_and(|s| s.total >= p.session.config().pass_score);
            self.crow.react(passed);
        }
        if let Some((a, _)) = p.session.current_unit() {
            if self.follow {
                self.selected = Some(a);
            }
        }
        let finished = p.finished;
        self.record_results(results);
        if finished {
            self.status = "Practice session complete.".into();
            self.stop_practice();
        }
    }

    fn record_results(&mut self, results: Vec<UnitResult>) {
        let id = self.song.as_ref().and_then(|s| s.id);
        for r in &results {
            // Skipped before the melody was sung: that says nothing about how
            // well the line is known, so leave its review schedule alone.
            if !r.passed && r.best_score == 0.0 && r.attempts < MAX_ATTEMPTS {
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
        if ctx.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, Key::F)) {
            self.tab = Tab::Library;
            self.practised_only = false;
            self.focus_search = true;
        }
        if ctx.wants_keyboard_input() {
            return;
        }
        let (space, back, left, right, up, down) = ctx.input(|i| {
            (
                i.key_pressed(Key::Space),
                i.key_pressed(Key::Backspace),
                i.key_pressed(Key::ArrowLeft),
                i.key_pressed(Key::ArrowRight),
                i.key_pressed(Key::ArrowUp),
                i.key_pressed(Key::ArrowDown),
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
        if space {
            if self.tab == Tab::Practice {
                self.main_action();
            } else {
                self.toggle_play();
            }
        }
        if self.singing.is_some() {
            return;
        }
        if left || right {
            let t = self.position_secs() + if left { -5.0 } else { 5.0 };
            self.seek_secs(t);
        }
        if (up || down) && !self.lyrics.lines.is_empty() {
            let n = self.lyrics.lines.len();
            let i = match (self.selected, up) {
                (Some(i), true) => i.saturating_sub(1),
                (Some(i), false) => (i + 1).min(n - 1),
                (None, _) => 0,
            };
            self.select_line(i, true);
        }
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
        self.update_lane();
        self.tick_practice();
        self.update_crow(ctx.input(|i| i.unstable_dt));
        self.handle_keys(ctx);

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
            Tab::Practice => {
                self.sing_screen(ctx);
            }
            Tab::Words => {
                self.side_panel(ctx);
                egui::CentralPanel::default().show(ctx, |ui| self.lyrics_view(ui));
            }
            Tab::Recordings => {
                egui::CentralPanel::default().show(ctx, |ui| self.recordings_view(ui));
            }
            Tab::Review => {
                egui::CentralPanel::default().show(ctx, |ui| self.review_view(ui));
            }
            Tab::Library => {
                egui::CentralPanel::default().show(ctx, |ui| self.library_view(ui));
            }
        }
        self.windows(ctx);

        // Showing a frame costs far more than drawing it (graphics drivers can
        // use half a core at 60 a second), so show only as many as help.
        let singing = self.practice.is_some()
            || self.singing.is_some()
            || self.checking.is_some()
            || self.tap_sync.is_some();
        let waiting = self.loading.is_some()
            || self.map.busy()
            || self.lyrics_rx.is_some()
            || self.scan_rx.is_some();
        let song_shown = matches!(self.tab, Tab::Practice | Tab::Words);
        let looking = ctx.input(|i| i.focused);
        let fps = if singing {
            60.0
        } else if song_shown && (self.is_playing() || self.crow.busy()) {
            if looking {
                30.0
            } else {
                10.0
            }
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
                ui.spacing_mut().item_spacing.x = 2.0;
                ui.menu_button("File", |ui| {
                    if ui.button("Open song...").clicked() {
                        ui.close_menu();
                        self.open_song_dialog();
                    }
                    if ui
                        .button("Load dictionary (kaikki.org .jsonl)...")
                        .clicked()
                    {
                        ui.close_menu();
                        if let Some(p) = rfd::FileDialog::new()
                            .add_filter("Wiktionary JSONL", &["jsonl", "json"])
                            .pick_file()
                        {
                            self.start_dict_load(p);
                        }
                    }
                });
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
                    if ui
                        .checkbox(&mut self.auto_lyrics, "Find lyrics online automatically")
                        .changed()
                    {
                        if let Some(st) = &self.store {
                            let _ = st.set_setting(
                                "auto_lyrics_online",
                                if self.auto_lyrics { "1" } else { "0" },
                            );
                        }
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
                ui.menu_button("View", |ui| {
                    ui.label("Crow");
                    for show in Show::ALL {
                        if ui
                            .radio_value(&mut self.crow.show, show, show.label())
                            .changed()
                        {
                            if let Some(st) = &self.store {
                                let _ = st.set_setting("crow", show.label());
                            }
                        }
                    }
                });
                ui.add(egui::Separator::default().spacing(17.0));
                for (tab, label) in [
                    (Tab::Library, "Library"),
                    (Tab::Practice, "Sing"),
                    (Tab::Words, "Words"),
                    (Tab::Recordings, "Recordings"),
                    (Tab::Review, "Review"),
                ] {
                    if ui.selectable_label(self.tab == tab, label).clicked() && self.tab != tab {
                        self.tab = tab;
                        self.stop_singing();
                        if matches!(tab, Tab::Review | Tab::Library) {
                            self.refresh_review();
                        }
                    }
                }
                if self.loading.is_some()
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
            .fill(ACCENT.gamma_multiply(0.25))
            .inner_margin(8.0)
            .corner_radius(6.0)
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Line {} of {}", next + 1, self.lyrics.lines.len()))
                            .strong(),
                    );
                    ui.label("Press Space when this line starts:");
                    ui.label(RichText::new(&self.lyrics.lines[next].text).strong());
                    if ui.button("Finish now").clicked() {
                        self.finish_tap_sync();
                    }
                    if ui.button("Cancel").clicked() {
                        self.cancel_tap_sync();
                    }
                });
            });
    }

    fn lyrics_view(&mut self, ui: &mut egui::Ui) {
        if self.song.is_none() {
            ui.label("Open a song first. Its words, their meanings and your notes appear here.");
            return;
        }
        if let Some(next) = self.tap_sync {
            self.tap_banner(ui, next);
        }
        if self.lyrics.lines.is_empty() {
            let msg = if self.lyrics_rx.is_some() {
                "Looking for lyrics online..."
            } else {
                "No lyrics. Use the Lyrics menu: search online, open a .lrc file, or paste text."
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

        egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
            ui.add_space(8.0);
            for (i, line) in self.lyrics.lines.iter().enumerate() {
                let is_now = playing_line == Some(i);
                let is_sel = self.selected == Some(i);
                let fill = if is_sel { SELECT.gamma_multiply(0.18) } else { Color32::TRANSPARENT };
                let notes = self.annotations.iter().filter(|a| a.line_index == i as i64).count();
                let prog = self.progress.get(&(i as i64)).copied();

                let row = ui.horizontal(|ui| {
                ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                // Fixed-width slot so rows don't shift when buttons appear.
                ui.allocate_ui_with_layout(Vec2::new(150.0, 24.0), egui::Layout::right_to_left(Align::Center), |ui| {
                    ui.set_min_width(150.0);
                    if can_act && (self.hover_line == Some(i) || is_sel) {
                        if ui.small_button("Practice").on_hover_text("Hear it slowly, repeat it, then speed up as you pass").clicked() {
                            action = Some((i, true));
                        }
                        if ui.small_button("Slow").on_hover_text("Loop this line at 50% speed").clicked() {
                            action = Some((i, false));
                        }
                    }
                });
                let resp = egui::Frame::new().fill(fill).inner_margin(egui::Margin::symmetric(8, 4)).corner_radius(6.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    // Explicit: the row around this runs right to left, which
                    // would also reverse the words.
                    ui.with_layout(egui::Layout::left_to_right(Align::Center).with_main_wrap(true), |ui| {
                        let ts = line.start.map(fmt_time).unwrap_or_else(|| "--:--".into());
                        ui.label(RichText::new(ts).monospace().weak().small());
                        let size = if is_now { 22.0 } else { 17.0 };
                        if is_now && !line.words.is_empty() {
                            // Word-level karaoke fill.
                            for w in &line.words {
                                let sung = w.start <= pos;
                                let c = if sung { ACCENT } else { ui.visuals().text_color() };
                                ui.label(RichText::new(&w.text).size(size).color(c).strong());
                            }
                        } else {
                            let mut rt = RichText::new(&line.text).size(size);
                            if is_now {
                                rt = rt.color(ACCENT).strong();
                            }
                            ui.label(rt);
                        }
                        if notes > 0 {
                            ui.label(RichText::new(format!("{notes} note{}", if notes == 1 { "" } else { "s" })).small().color(SELECT));
                        }
                        if let Some(p) = prog {
                            let c = if p.best_score >= self.pass_score { Color32::from_rgb(90, 200, 120) } else { Color32::from_rgb(220, 120, 90) };
                            ui.label(RichText::new(format!("best {:.0}", p.best_score)).small().color(c));
                        }
                    });
                });
                let r = resp.response.interact(egui::Sense::click());
                if r.clicked() {
                    clicked = Some((i, false));
                }
                if r.double_clicked() {
                    clicked = Some((i, true));
                }
                r
                }).inner
                });
                let r = row.inner;
                if row.response.contains_pointer() {
                    hovered = Some(i);
                }
                if self.follow && follow_target == Some(i) {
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
        egui::SidePanel::right("side").default_width(340.0).resizable(true).show(ctx, |ui| {
            egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                let Some(i) = self.selected.filter(|&i| i < self.lyrics.lines.len()) else {
                    ui.heading("Line details");
                    ui.label(RichText::new("Click a lyric line to see its words, meaning and your notes.").weak());
                    return;
                };
                let line = self.lyrics.lines[i].clone();
                ui.heading(format!("Line {}", i + 1));
                if let (Some(s), Some(e)) = (line.start, line.end) {
                    ui.label(RichText::new(format!("{} - {}", fmt_time(s), fmt_time(e))).weak().monospace());
                }
                ui.label(RichText::new(&line.text).size(18.0).strong());
                ui.horizontal(|ui| {
                    let can = self.practice.is_none() && line.start.is_some();
                    if ui.add_enabled(can, egui::Button::new("Play line")).clicked() {
                        self.play_line(i);
                    }
                    if ui.add_enabled(can, egui::Button::new("Play at 70%")).clicked() {
                        self.speed = 0.7;
                        self.send(Command::SetSpeed(0.7));
                        self.play_line(i);
                    }
                });

                ui.separator();
                ui.label(RichText::new("Words (click to look up)").small().weak());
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
                                    ui.label(RichText::new("Not in dictionary. Add your own meaning below.").weak());
                                }
                                for e in entries.iter().take(4) {
                                    ui.label(RichText::new(&e.pos).italics().weak());
                                    for (k, g) in e.glosses.iter().take(3).enumerate() {
                                        ui.label(format!("{}. {g}", k + 1));
                                    }
                                }
                                if let Some(g) = entries.first().and_then(|e| e.glosses.first()) {
                                    if ui.small_button("Make flashcard from this meaning").clicked() {
                                        self.card_front = w.clone();
                                        self.card_back = g.clone();
                                    }
                                }
                            }
                            None => {
                                ui.label(RichText::new("No dictionary loaded. Use File > Load dictionary, using a free Wiktionary dump from kaikki.org.").weak());
                            }
                        }
                    });
                }

                ui.separator();
                ui.label(RichText::new("Meaning & notes").strong());
                let mut delete = None;
                for a in self.annotations.iter().filter(|a| a.line_index == i as i64) {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.horizontal(|ui| {
                            let head = match &a.word {
                                Some(w) if !w.is_empty() => format!("{}: \"{}\"", a.kind, w),
                                _ => a.kind.clone(),
                            };
                            ui.label(RichText::new(head).small().color(SELECT));
                            ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
                                if ui.small_button("Delete").on_hover_text("Delete note").clicked() {
                                    delete = Some(a.id);
                                }
                            });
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
                    egui::ComboBox::from_id_salt("note_kind").selected_text(&self.note_kind).show_ui(ui, |ui| {
                        for k in ANNOTATION_KINDS {
                            ui.selectable_value(&mut self.note_kind, k.to_string(), k);
                        }
                    });
                    ui.add(egui::TextEdit::singleline(&mut self.note_word).hint_text("word (optional)").desired_width(120.0));
                });
                ui.add(egui::TextEdit::multiline(&mut self.note_text).hint_text("What does this line mean? Slang, idiom, translation, pronunciation tips...").desired_rows(3).desired_width(f32::INFINITY));
                if ui.add_enabled(song_id.is_some() && !self.note_text.trim().is_empty(), egui::Button::new("Save note")).clicked() {
                    if let (Some(st), Some(id)) = (&self.store, song_id) {
                        let word = Some(self.note_word.trim()).filter(|w| !w.is_empty());
                        let _ = st.add_annotation(id, i as i64, word, &self.note_kind, self.note_text.trim());
                        self.note_text.clear();
                        self.reload_song_data();
                    }
                }

                ui.separator();
                ui.label(RichText::new("Flashcard").strong());
                ui.add(egui::TextEdit::singleline(&mut self.card_front).hint_text("front (word or phrase)").desired_width(f32::INFINITY));
                ui.add(egui::TextEdit::singleline(&mut self.card_back).hint_text("back (meaning)").desired_width(f32::INFINITY));
                ui.horizontal(|ui| {
                    if ui.small_button("Use whole line as front").clicked() {
                        self.card_front = line.text.clone();
                    }
                    let ok = !self.card_front.trim().is_empty() && !self.card_back.trim().is_empty();
                    if ui.add_enabled(ok, egui::Button::new("Add card")).clicked() {
                        if let Some(st) = &self.store {
                            let _ = st.add_card(song_id, self.card_front.trim(), self.card_back.trim());
                            self.status = format!("Flashcard added: {}", self.card_front.trim());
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
            let ui = &mut cols[0];
            ui.heading(format!("Lines due ({})", self.due_lines.len()));
            ui.label(RichText::new("Lines come back on a spaced-repetition schedule (SM-2) based on how well you sang them.").small().weak());
            let mut open: Option<(SongRow, usize)> = None;
            egui::ScrollArea::vertical().id_salt("due_lines").show(ui, |ui| {
                for d in &self.due_lines {
                    egui::Frame::group(ui.style()).show(ui, |ui| {
                        ui.set_width(ui.available_width());
                        ui.label(RichText::new(format!("{} - {}", d.song.artist, d.song.title)).small().weak());
                        ui.label(RichText::new(&d.text).size(16.0));
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(format!("best {:.0} | {} attempts", d.progress.best_score, d.progress.attempts)).small());
                            if ui.button("Practice").clicked() {
                                open = Some((d.song.clone(), d.line as usize));
                            }
                        });
                    });
                }
                if self.due_lines.is_empty() {
                    ui.label("Nothing due.");
                }
            });
            if let Some((song, line)) = open {
                self.tab = Tab::Practice;
                if self.song.as_ref().and_then(|s| s.id) == Some(song.id) {
                    self.select_line(line, true);
                } else if Path::new(&song.path).exists() {
                    self.pending_select = Some(line);
                    self.open_song(PathBuf::from(&song.path));
                } else {
                    self.status = format!("File not found: {}. Open it again from its new location.", song.path);
                }
            }

            let ui = &mut cols[1];
            ui.heading(format!("Flashcards due ({})", self.due_cards.len()));
            if let Some(card) = self.due_cards.first().cloned() {
                egui::Frame::group(ui.style()).inner_margin(16.0).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.label(RichText::new(&card.front).size(24.0).strong());
                    ui.add_space(8.0);
                    if self.card_revealed {
                        ui.label(RichText::new(&card.back).size(18.0));
                        ui.add_space(8.0);
                        ui.horizontal(|ui| {
                            for (label, q) in [("Again", 1u8), ("Hard", 3), ("Good", 4), ("Easy", 5)] {
                                if ui.button(label).clicked() {
                                    if let Some(st) = &self.store {
                                        let _ = st.review_card(&card, q, srs::now());
                                    }
                                    self.due_cards.remove(0);
                                    self.card_revealed = false;
                                }
                            }
                            if ui.small_button("Delete").on_hover_text("Delete card").clicked() {
                                if let Some(st) = &self.store {
                                    let _ = st.delete_card(card.id);
                                }
                                self.due_cards.remove(0);
                                self.card_revealed = false;
                            }
                        });
                    } else if ui.button("Show answer").clicked() {
                        self.card_revealed = true;
                    }
                });
            } else {
                let total = self.store.as_ref().and_then(|s| s.card_count().ok()).unwrap_or(0);
                ui.label(format!("No cards due ({total} in deck). Add cards from the line panel."));
            }
            if ui.button("Refresh").clicked() {
                self.refresh_review();
            }
        });
    }

    fn reload_tracks(&mut self) {
        let Some(st) = &self.store else { return };
        self.folders = st.folders().unwrap_or_default();
        self.index = Index::new(st.tracks().unwrap_or_default());
        self.found = self.index.search(&self.search);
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

    fn play_track(&mut self, i: usize) {
        let path = PathBuf::from(&self.index.tracks[i].path);
        if !path.exists() {
            self.status = format!("File not found: {}", path.display());
            return;
        }
        self.tab = Tab::Practice;
        self.open_song(path);
        self.play_on_load = true;
    }

    fn library_view(&mut self, ui: &mut egui::Ui) {
        use std::sync::atomic::Ordering::Relaxed;
        let mut rescan = false;
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.practised_only, false, "All music");
            ui.selectable_value(&mut self.practised_only, true, "Opened songs");
            ui.separator();
            if ui.button("Add music folder...").clicked() {
                if let (Some(dir), Some(st)) = (rfd::FileDialog::new().pick_folder(), &self.store) {
                    let _ = st.add_folder(&dir.to_string_lossy());
                    rescan = true;
                }
            }
            let mut forget = None;
            ui.add_enabled_ui(!self.folders.is_empty() && self.scan_rx.is_none(), |ui| {
                ui.menu_button("Folders", |ui| {
                    for f in &self.folders {
                        ui.horizontal(|ui| {
                            ui.label(f);
                            if ui
                                .small_button("Forget")
                                .on_hover_text("Stop listing this folder. No files are deleted.")
                                .clicked()
                            {
                                forget = Some(f.clone());
                                ui.close_menu();
                            }
                        });
                    }
                    ui.separator();
                    if ui.button("Check for changes now").clicked() {
                        rescan = true;
                        ui.close_menu();
                    }
                });
            });
            if let (Some(f), Some(st)) = (forget, &self.store) {
                let _ = st.remove_folder(&f);
                self.reload_tracks();
            }
            if self.scan_rx.is_some() {
                ui.spinner();
                ui.label(format!(
                    "{} of {}",
                    self.scan.done.load(Relaxed),
                    self.scan.total.load(Relaxed)
                ));
                if ui.small_button("Stop").clicked() {
                    self.scan.cancel.store(true, Relaxed);
                }
            }
        });
        if rescan {
            self.reload_tracks();
            self.start_scan();
        }
        ui.add_space(4.0);
        if self.practised_only {
            self.practised_view(ui);
            return;
        }

        let mut play = None;
        ui.horizontal(|ui| {
            let hint = "Search title, artist, album or file name";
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
            if r.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter)) {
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
            ui.label(RichText::new("Add the folder where you keep your music. Corvio reads the tags and never changes your files.").weak());
        }

        let width = ui.available_width() - 16.0;
        let cols = [width * 0.38, width * 0.25, width * 0.28, width * 0.09];
        let height = 22.0;
        // Only visible rows are laid out, so library size doesn't matter.
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show_rows(ui, height, self.found.len(), |ui, rows| {
                for row in rows {
                    let i = self.found[row];
                    let t = &self.index.tracks[i];
                    let (rect, resp) =
                        ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::click());
                    if resp.hovered() {
                        ui.painter()
                            .rect_filled(rect, 3.0, SELECT.gamma_multiply(0.18));
                    } else if row % 2 == 1 {
                        ui.painter()
                            .rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
                    }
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
                }
            });
        if let Some(i) = play {
            self.play_track(i);
        }
    }

    fn practised_view(&mut self, ui: &mut egui::Ui) {
        ui.label(RichText::new("Songs are recognised by acoustic fingerprint, so notes and progress survive moving or re-encoding files.").small().weak());
        let mut open = None;
        let mut remove = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("lib").striped(true).num_columns(4).show(ui, |ui| {
                for s in &self.library {
                    ui.label(RichText::new(&s.title).strong());
                    ui.label(&s.artist);
                    ui.label(fmt_time(s.duration));
                    ui.horizontal(|ui| {
                        if ui.button("Open").clicked() {
                            open = Some(s.clone());
                        }
                        if ui.small_button("Remove").on_hover_text("Remove from library (deletes its notes and progress; the audio file is untouched)").clicked() {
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
            egui::Window::new("Paste lyrics").open(&mut open).default_size([420.0, 480.0]).show(ctx, |ui| {
                ui.label(RichText::new("Plain text (one line per lyric line) or LRC with [mm:ss.xx] timestamps.").small().weak());
                egui::ScrollArea::vertical().max_height(380.0).show(ui, |ui| {
                    ui.add(egui::TextEdit::multiline(&mut self.paste_text).desired_rows(18).desired_width(f32::INFINITY).code_editor());
                });
                apply = ui.button("Use these lyrics").clicked();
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
            egui::Window::new("Search lyrics online").open(&mut open).default_size([640.0, 420.0]).show(ctx, |ui| {
                ui.label(RichText::new("Searches lrclib.net (sends only the title and artist). Pick the version whose length matches your file.").small().weak());
                ui.horizontal(|ui| {
                    ui.label("Title");
                    ui.add(egui::TextEdit::singleline(&mut self.search_title).desired_width(220.0));
                    ui.label("Artist");
                    ui.add(egui::TextEdit::singleline(&mut self.search_artist).desired_width(160.0));
                    go = ui.button("Search").clicked();
                    if self.search_rx.is_some() {
                        ui.spinner();
                    }
                });
                ui.separator();
                egui::ScrollArea::vertical().show(ui, |ui| {
                    egui::Grid::new("search_results").striped(true).num_columns(5).show(ui, |ui| {
                        ui.label(RichText::new("Title").strong());
                        ui.label(RichText::new("Artist / album").strong());
                        ui.label(RichText::new("Length").strong());
                        ui.label(RichText::new("Type").strong());
                        ui.label("");
                        ui.end_row();
                        for (i, m) in self.search_results.iter().enumerate() {
                            let t = &m.track;
                            ui.label(t.track_name.as_deref().unwrap_or(""));
                            ui.label(format!("{} / {}", t.artist_name.as_deref().unwrap_or(""), t.album_name.as_deref().unwrap_or("")));
                            let len = t.duration.map(fmt_time).unwrap_or_default();
                            let diff = match (t.duration, song_dur) {
                                (Some(a), Some(b)) => format!(" ({:+.0} s)", a - b),
                                _ => String::new(),
                            };
                            ui.label(format!("{len}{diff}"));
                            ui.label(if t.is_synced() { "synced" } else { "plain" });
                            if ui.button("Use").clicked() {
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
            None => playing.or(self.selected).map_or((0, 0), |i| (i, i)),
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
        let lines = self.lyrics.lines[a..=b].to_vec();
        let (guide, env, sr) = (song.guide.clone(), song.vocal_env.clone(), song.sample_rate);
        std::thread::spawn(move || {
            let mut words: Vec<WordTick> = lines
                .iter()
                .flat_map(|l| coach::word_ticks(l, &env))
                .collect();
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

    fn update_crow(&mut self, dt: f32) {
        let playing = self.is_playing();
        let peak = self.engine.as_ref().map_or(0.0, |e| e.status().peak());
        self.level_avg += (peak - self.level_avg) * (dt.clamp(0.0, 0.05) * 2.0);
        // How far the music is above its own recent average.
        let beat = (peak / self.level_avg.max(0.02) - 0.8) * 1.5;
        let busy = self.loading.is_some() || self.lyrics_rx.is_some() || self.search_rx.is_some();
        let (mood, level, disc) = match &self.practice {
            Some(p) => {
                let speed = match p.session.stage() {
                    Stage::ListenOriginal => 1.0,
                    _ => p.session.speed(),
                };
                let disc = if playing { speed } else { 0.0 };
                match p.session.stage() {
                    Stage::ListenOriginal | Stage::ListenSlow => (Mood::Attend, beat, disc),
                    Stage::YourTurn
                        if p.has_backing() && self.position_secs() < self.lane.start =>
                    {
                        (Mood::Ready, 0.0, disc)
                    }
                    Stage::YourTurn => (Mood::Sing, p.mic_level() * 3.0, disc),
                    Stage::Scoring => (Mood::Think, 0.0, 0.0),
                    Stage::Finished => (Mood::Rest, 0.0, 0.0),
                }
            }
            None if self.singing.is_some() && playing => {
                let level = self.singing.as_ref().map_or(0.0, |s| s.level());
                (Mood::Sing, level * 3.0, self.speed)
            }
            None if playing => (Mood::Groove, beat, self.speed),
            None if busy => (Mood::Think, 0.0, 1.5),
            None => (Mood::Rest, 0.0, 0.0),
        };
        self.crow.update(dt, mood, level, disc as f32);
    }

    /// The one instruction that matters right now.
    fn coach_text(&self) -> String {
        let Some(p) = &self.practice else {
            return match self.lane.unit {
                Some((a, _)) => format!("Line {}. Shall we?", a + 1),
                None if self.lyrics.lines.is_empty() => "No lyrics yet.".into(),
                None => "These lyrics have no timing yet. Use Lyrics > Tap to sync.".into(),
            };
        };
        let missed = p
            .last_score
            .as_ref()
            .filter(|s| s.total < p.session.config().pass_score && p.session.attempts() > 0);
        match p.session.stage() {
            Stage::ListenOriginal | Stage::ListenSlow => match missed {
                Some(s) => format!("{} Listen again.", s.message),
                None if p.session.stage() == Stage::ListenSlow => {
                    "Same line, slower. Watch the words go by.".into()
                }
                None => "Listen first.".into(),
            },
            Stage::YourTurn => match (p.session.focus(), p.has_backing()) {
                (Focus::Rhythm, _) => "Say the words in rhythm. Don't sing yet.".into(),
                (Focus::OneNote, _) => "Same rhythm, sung on one comfortable note.".into(),
                (Focus::Melody, true) => "Sing each word as the line crosses it.".into(),
                (Focus::Melody, false) => "Your turn. Sing it back.".into(),
            },
            Stage::Scoring => "Checking.".into(),
            Stage::Finished => "Done.".into(),
        }
    }
}
