//! Local-first persistence (SQLite, one file, no server).
//!
//! Songs are keyed by *acoustic fingerprint*, so moving or re-encoding a file
//! keeps its lyrics, annotations and progress.

use std::collections::HashMap;
use std::path::Path;

use anyhow::Result;
use rusqlite::{params, Connection, OptionalExtension};

use crate::dsp::fingerprint::{ber, from_bytes, to_bytes, MATCH_BER};
use crate::learn::srs::{quality_from_score, review, SrsState};
use crate::library::TrackRow;
use crate::lyrics::{align, lrc, remap};
use crate::practice::coach::Focus;
use crate::practice::harmony::Part;
use crate::practice::keep::Kept;

pub type SongId = i64;

#[derive(Debug, Clone)]
pub struct SongRow {
    pub id: SongId,
    pub title: String,
    pub artist: String,
    pub path: String,
    pub duration: f64,
}

pub const ANNOTATION_KINDS: [&str; 4] = ["Meaning", "Translation", "Pronunciation", "Note"];

#[derive(Debug, Clone)]
pub struct Annotation {
    pub id: i64,
    pub song_id: SongId,
    pub line_index: i64,
    pub word: Option<String>,
    pub kind: String,
    pub text: String,
}

#[derive(Debug, Clone, Copy)]
pub struct LineProgress {
    pub best_score: f32,
    pub attempts: u32,
    pub srs: SrsState,
}

/// Which exercises a line has passed. It is learned when both are.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Lamps {
    pub timing: bool,
    pub tune: bool,
    /// The words are known by heart. Not needed to have learned the line.
    pub words: bool,
}

#[derive(Debug, Clone)]
pub struct Card {
    pub id: i64,
    pub song_id: Option<SongId>,
    pub front: String,
    pub back: String,
    pub srs: SrsState,
}

pub struct Store {
    conn: Connection,
}

const SCHEMA: &str = r#"
PRAGMA foreign_keys = ON;
PRAGMA journal_mode = WAL;
CREATE TABLE IF NOT EXISTS songs (
    id          INTEGER PRIMARY KEY,
    fingerprint BLOB NOT NULL,
    title       TEXT NOT NULL DEFAULT '',
    artist      TEXT NOT NULL DEFAULT '',
    path        TEXT NOT NULL DEFAULT '',
    duration    REAL NOT NULL DEFAULT 0,
    lrc         TEXT,
    added_at    INTEGER NOT NULL DEFAULT (strftime('%s','now'))
);
CREATE TABLE IF NOT EXISTS annotations (
    id         INTEGER PRIMARY KEY,
    song_id    INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    line_index INTEGER NOT NULL,
    word       TEXT,
    kind       TEXT NOT NULL,
    text       TEXT NOT NULL,
    created_at INTEGER NOT NULL DEFAULT (strftime('%s','now'))
);
CREATE INDEX IF NOT EXISTS annotations_song ON annotations(song_id, line_index);
CREATE TABLE IF NOT EXISTS line_progress (
    song_id       INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    line_index    INTEGER NOT NULL,
    best_score    REAL NOT NULL DEFAULT 0,
    attempts      INTEGER NOT NULL DEFAULT 0,
    ease          REAL NOT NULL DEFAULT 2.5,
    interval_days REAL NOT NULL DEFAULT 0,
    reps          INTEGER NOT NULL DEFAULT 0,
    due_at        INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (song_id, line_index)
);
CREATE TABLE IF NOT EXISTS lamps (
    song_id    INTEGER NOT NULL REFERENCES songs(id) ON DELETE CASCADE,
    line_index INTEGER NOT NULL,
    timing     INTEGER NOT NULL DEFAULT 0,
    tune       INTEGER NOT NULL DEFAULT 0,
    words      INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (song_id, line_index)
);
CREATE TABLE IF NOT EXISTS cards (
    id            INTEGER PRIMARY KEY,
    song_id       INTEGER REFERENCES songs(id) ON DELETE SET NULL,
    front         TEXT NOT NULL,
    back          TEXT NOT NULL,
    ease          REAL NOT NULL DEFAULT 2.5,
    interval_days REAL NOT NULL DEFAULT 0,
    reps          INTEGER NOT NULL DEFAULT 0,
    due_at        INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE IF NOT EXISTS folders (path TEXT PRIMARY KEY);
CREATE TABLE IF NOT EXISTS tracks (
    path     TEXT PRIMARY KEY,
    title    TEXT NOT NULL,
    artist   TEXT NOT NULL,
    album    TEXT NOT NULL,
    duration REAL NOT NULL,
    size     INTEGER NOT NULL,
    modified INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS playlists (id INTEGER PRIMARY KEY, name TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS playlist_tracks (
    list INTEGER NOT NULL REFERENCES playlists(id) ON DELETE CASCADE,
    place INTEGER NOT NULL,
    path TEXT NOT NULL,
    PRIMARY KEY (list, place)
);
CREATE TABLE IF NOT EXISTS voices (
    file    TEXT PRIMARY KEY,
    song_id INTEGER REFERENCES songs(id) ON DELETE SET NULL,
    place   INTEGER NOT NULL,
    start   REAL NOT NULL,
    stop    REAL NOT NULL,
    speed   REAL NOT NULL,
    pitch   INTEGER NOT NULL,
    shift   REAL NOT NULL,
    delay   REAL NOT NULL,
    part    INTEGER NOT NULL,
    name    TEXT NOT NULL,
    volume  REAL NOT NULL,
    mute    INTEGER NOT NULL,
    gone_at INTEGER
);
CREATE INDEX IF NOT EXISTS voices_song ON voices(song_id, place);
CREATE TABLE IF NOT EXISTS settings (key TEXT PRIMARY KEY, value TEXT NOT NULL);
"#;

fn srs_from(ease: f64, interval_days: f64, reps: i64, due_at: i64) -> SrsState {
    SrsState {
        ease,
        interval_days,
        reps: reps as u32,
        due_at,
    }
}

fn kept(r: &rusqlite::Row) -> rusqlite::Result<Kept> {
    Ok(Kept {
        file: r.get(0)?,
        start: r.get(1)?,
        end: r.get(2)?,
        speed: r.get(3)?,
        key: r.get(4)?,
        shift: r.get(5)?,
        delay: r.get(6)?,
        part: match r.get(7)? {
            1 => Part::Above,
            2 => Part::Below,
            _ => Part::Lead,
        },
        name: r.get(8)?,
        volume: r.get(9)?,
        mute: r.get(10)?,
    })
}

impl Store {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        Self::init(Connection::open(path)?)
    }

    pub fn open_in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    /// Copy a library kept under the app's old name, leaving the original
    /// untouched. Does nothing if `new` already exists.
    pub fn adopt(old: &Path, new: &Path) -> Result<bool> {
        if new.exists() || !old.exists() {
            return Ok(false);
        }
        if let Some(dir) = new.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Unlike a file copy, this includes changes still in the WAL file.
        Connection::open(old)?.execute("VACUUM INTO ?1", [new.to_string_lossy()])?;
        Ok(true)
    }

    /// The hour on the user's clock, 0 to 23.
    pub fn local_hour(&self) -> Option<u32> {
        let ask = "SELECT CAST(strftime('%H','now','localtime') AS INTEGER)";
        self.conn.query_row(ask, [], |r| r.get(0)).ok()
    }

    fn init(conn: Connection) -> Result<Self> {
        // The library scan writes from its own connection.
        conn.busy_timeout(std::time::Duration::from_secs(5))?;
        conn.execute_batch(SCHEMA)?;
        // Libraries from before December 2026 don't know these two. Every file
        // is read once more to fill them in.
        if conn.prepare("SELECT number FROM tracks LIMIT 0").is_err() {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE tracks ADD COLUMN album_artist TEXT NOT NULL DEFAULT '';
                 ALTER TABLE tracks ADD COLUMN number INTEGER NOT NULL DEFAULT 0;
                 UPDATE tracks SET modified = 0;
                 COMMIT;",
            )?;
        }
        if conn.prepare("SELECT genre FROM tracks LIMIT 0").is_err() {
            conn.execute_batch(
                "BEGIN;
                 ALTER TABLE tracks ADD COLUMN genre TEXT NOT NULL DEFAULT '';
                 ALTER TABLE tracks ADD COLUMN year INTEGER NOT NULL DEFAULT 0;
                 UPDATE tracks SET modified = 0;
                 COMMIT;",
            )?;
        }
        if conn.prepare("SELECT hidden FROM songs LIMIT 0").is_err() {
            conn.execute_batch("ALTER TABLE songs ADD COLUMN hidden INTEGER NOT NULL DEFAULT 0")?;
        }
        if conn.prepare("SELECT words FROM lamps LIMIT 0").is_err() {
            conn.execute_batch("ALTER TABLE lamps ADD COLUMN words INTEGER NOT NULL DEFAULT 0")?;
        }
        Ok(Self { conn })
    }

    /// Corvio used to play the silence that encoders add, so times saved then
    /// are late by the part at the start. Such a song is longer than now by
    /// exactly what is cut from it. Moves its lyrics, once.
    pub fn adjust_to_cut(&self, id: SongId, duration: f64, cut: (f64, f64)) -> Result<bool> {
        let ask = "SELECT duration FROM songs WHERE id = ?1";
        let old: f64 = self.conn.query_row(ask, [id], |r| r.get(0))?;
        let all = cut.0 + cut.1;
        if all < 0.001 || (old - duration - all).abs() > 0.0005 {
            return Ok(false);
        }
        let text = self.lyrics(id)?.map(|t| {
            let mut l = lrc::parse(&t);
            align::shift(&mut l, -cut.0);
            l.to_lrc()
        });
        self.conn.execute(
            "UPDATE songs SET duration = ?2, lrc = ?3 WHERE id = ?1",
            params![id, duration, text],
        )?;
        Ok(true)
    }

    /// Find the song with a matching fingerprint, or add it. Updates the
    /// stored path (the file may have moved) and fills in missing tags.
    pub fn identify_song(
        &self,
        fp: &[u32],
        title: &str,
        artist: &str,
        path: &str,
        duration: f64,
    ) -> Result<SongId> {
        let mut stmt = self
            .conn
            .prepare("SELECT id, fingerprint, duration FROM songs")?;
        let rows = stmt.query_map([], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, Vec<u8>>(1)?,
                r.get::<_, f64>(2)?,
            ))
        })?;
        let mut best: Option<(i64, f32)> = None;
        for row in rows {
            let (id, blob, dur) = row?;
            // Cheap pre-filter: durations must roughly agree.
            if (dur - duration).abs() > 5.0 {
                continue;
            }
            let b = ber(fp, &from_bytes(&blob));
            if b < MATCH_BER && best.is_none_or(|(_, x)| b < x) {
                best = Some((id, b));
            }
        }
        if let Some((id, _)) = best {
            self.conn.execute(
                "UPDATE songs SET path = ?2, hidden = 0,
                    title = CASE WHEN title = '' THEN ?3 ELSE title END,
                    artist = CASE WHEN artist = '' THEN ?4 ELSE artist END
                 WHERE id = ?1",
                params![id, path, title, artist],
            )?;
            return Ok(id);
        }
        self.conn.execute(
            "INSERT INTO songs (fingerprint, title, artist, path, duration) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![to_bytes(fp), title, artist, path, duration],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    fn song_from_row(r: &rusqlite::Row) -> rusqlite::Result<SongRow> {
        Ok(SongRow {
            id: r.get(0)?,
            title: r.get(1)?,
            artist: r.get(2)?,
            path: r.get(3)?,
            duration: r.get(4)?,
        })
    }

    pub fn songs(&self) -> Result<Vec<SongRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, title, artist, path, duration FROM songs WHERE hidden = 0
             ORDER BY artist, title",
        )?;
        let rows = stmt.query_map([], Self::song_from_row)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn song(&self, id: SongId) -> Result<Option<SongRow>> {
        Ok(self
            .conn
            .query_row(
                "SELECT id, title, artist, path, duration FROM songs WHERE id = ?1",
                [id],
                Self::song_from_row,
            )
            .optional()?)
    }

    pub fn set_song_tags(&self, id: SongId, title: &str, artist: &str) -> Result<()> {
        self.conn.execute(
            "UPDATE songs SET title = ?2, artist = ?3 WHERE id = ?1",
            params![id, title, artist],
        )?;
        Ok(())
    }

    /// Forget all about a song but the recordings of it, which are found again
    /// if it ever comes back. Its number is not given to another song.
    pub fn delete_song(&self, id: SongId) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for sql in [
            "DELETE FROM annotations WHERE song_id = ?1",
            "DELETE FROM line_progress WHERE song_id = ?1",
            "DELETE FROM lamps WHERE song_id = ?1",
            "UPDATE cards SET song_id = NULL WHERE song_id = ?1",
            "DELETE FROM settings WHERE key IN ('dub_' || ?1, 'pads_' || ?1)",
            "UPDATE songs SET hidden = 1, title = '', artist = '', path = '', lrc = NULL
             WHERE id = ?1",
        ] {
            self.conn.execute(sql, [id])?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Save lyrics. If their lines changed, notes and progress move with the
    /// words they belong to.
    pub fn set_lyrics(&self, id: SongId, text: &str) -> Result<()> {
        let old = self.lyrics(id)?.map(|t| lrc::parse(&t)).unwrap_or_default();
        let new = lrc::parse(text);
        let tx = self.conn.unchecked_transaction()?;
        self.conn
            .execute("UPDATE songs SET lrc = ?2 WHERE id = ?1", params![id, text])?;
        let words =
            |l: &lrc::Lyrics| -> Vec<String> { l.lines.iter().map(|x| x.text.clone()).collect() };
        let (a, b) = (words(&old), words(&new));
        if !a.is_empty() && !b.is_empty() && a != b {
            self.move_lines(id, &a, &b)?;
        }
        tx.commit()?;
        Ok(())
    }

    fn move_lines(&self, id: SongId, old: &[String], new: &[String]) -> Result<()> {
        let old: Vec<&str> = old.iter().map(String::as_str).collect();
        let new: Vec<&str> = new.iter().map(String::as_str).collect();
        let map = remap::line_map(&old, &new);
        for n in self.annotations(id)? {
            let i = n.line_index.max(0) as usize;
            let to = map
                .get(i)
                .copied()
                .flatten()
                .unwrap_or_else(|| remap::nearest(&map, i, new.len()));
            self.conn.execute(
                "UPDATE annotations SET line_index = ?2 WHERE id = ?1",
                params![n.id, to as i64],
            )?;
        }
        // Scores for a line that no longer exists mean nothing; drop them.
        // Go through negative numbers so lines never collide on the way.
        for table in ["line_progress", "lamps"] {
            let flip =
                format!("UPDATE {table} SET line_index = -1 - line_index WHERE song_id = ?1");
            self.conn.execute(&flip, [id])?;
            let place = format!(
                "UPDATE {table} SET line_index = ?3 WHERE song_id = ?1 AND line_index = ?2"
            );
            for (i, to) in map.iter().enumerate() {
                if let Some(to) = to {
                    let at = params![id, -1 - i as i64, *to as i64];
                    self.conn.execute(&place, at)?;
                }
            }
            let rest = format!("DELETE FROM {table} WHERE song_id = ?1 AND line_index < 0");
            self.conn.execute(&rest, [id])?;
        }
        let texts = self.dub(id)?;
        if !texts.is_empty() {
            self.set_dub(id, &remap::move_texts(&map, &texts, &new))?;
        }
        Ok(())
    }

    /// The user's own words for a song, line by line.
    pub fn dub(&self, id: SongId) -> Result<Vec<String>> {
        let text = self.setting(&format!("dub_{id}"))?.unwrap_or_default();
        Ok(text.lines().map(String::from).collect())
    }

    pub fn set_dub(&self, id: SongId, lines: &[String]) -> Result<()> {
        self.set_setting(&format!("dub_{id}"), &lines.join("\n"))
    }

    // ---- recordings -------------------------------------------------------

    /// The voices kept for a song, in their order.
    pub fn voices(&self, id: SongId) -> Result<Vec<Kept>> {
        let mut ask = self.conn.prepare(
            "SELECT file, start, stop, speed, pitch, shift, delay, part, name, volume, mute
             FROM voices WHERE song_id = ?1 AND gone_at IS NULL ORDER BY place, file",
        )?;
        let rows = ask.query_map([id], kept)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Voices of a song that were taken away, the last first, and how many
    /// seconds ago.
    /// The names of all voices kept, by song.
    pub fn voice_names(&self) -> Result<std::collections::HashMap<SongId, Vec<String>>> {
        let mut ask = self.conn.prepare(
            "SELECT song_id, name FROM voices
             WHERE gone_at IS NULL AND song_id IS NOT NULL ORDER BY song_id, place",
        )?;
        let mut all = std::collections::HashMap::<_, Vec<String>>::new();
        let mut rows = ask.query([])?;
        while let Some(r) = rows.next()? {
            all.entry(r.get(0)?).or_default().push(r.get(1)?);
        }
        Ok(all)
    }

    pub fn removed_voices(&self, id: SongId) -> Result<Vec<(Kept, i64)>> {
        let mut ask = self.conn.prepare(
            "SELECT file, start, stop, speed, pitch, shift, delay, part, name, volume, mute,
             strftime('%s','now') - gone_at
             FROM voices WHERE song_id = ?1 AND gone_at IS NOT NULL
             ORDER BY gone_at DESC, rowid DESC",
        )?;
        let rows = ask.query_map([id], |r| Ok((kept(r)?, r.get(11)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Note these voices, in this order, that `gone` were taken away, and that
    /// `back` were put back. Others kept for the song stay as they are, also
    /// what another Corvio took away in the meantime.
    pub fn set_voices(
        &self,
        id: SongId,
        voices: &[Kept],
        gone: &[String],
        back: &[String],
    ) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for f in gone {
            self.conn.execute(
                "UPDATE voices SET gone_at = strftime('%s','now') WHERE file = ?1",
                [f],
            )?;
        }
        for f in back {
            let sql = "UPDATE voices SET gone_at = NULL WHERE file = ?1";
            self.conn.execute(sql, [f])?;
        }
        for (place, v) in voices.iter().enumerate() {
            self.conn.execute(
                "INSERT INTO voices (file, song_id, place, start, stop, speed, pitch,
                 shift, delay, part, name, volume, mute)
                 VALUES (?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11,?12,?13)
                 ON CONFLICT(file) DO UPDATE SET place = ?3, start = ?4, stop = ?5, speed = ?6,
                 pitch = ?7, shift = ?8, delay = ?9, part = ?10, name = ?11, volume = ?12, mute = ?13",
                params![
                    v.file,
                    id,
                    place as i64,
                    v.start,
                    v.end,
                    v.speed,
                    v.key,
                    v.shift,
                    v.delay,
                    v.part as i64,
                    v.name,
                    v.volume,
                    v.mute
                ],
            )?;
        }
        tx.commit()?;
        Ok(())
    }

    /// Files of voices that were taken away more than `days` ago.
    pub fn old_voices(&self, days: i64) -> Result<Vec<String>> {
        let mut ask = self
            .conn
            .prepare("SELECT file FROM voices WHERE gone_at <= strftime('%s','now') - ?1")?;
        let rows = ask.query_map([days * 86_400], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Whether there is a note of this file, taken away or not.
    pub fn has_voice(&self, file: &str) -> Result<bool> {
        let mut ask = self.conn.prepare("SELECT 1 FROM voices WHERE file = ?1")?;
        Ok(ask.exists([file])?)
    }

    /// What a voice that was taken away is listed as.
    pub fn name_removed(&self, file: &str, name: &str) -> Result<()> {
        let sql = "UPDATE voices SET name = ?2 WHERE file = ?1 AND gone_at IS NOT NULL";
        self.conn.execute(sql, params![file, name])?;
        Ok(())
    }

    pub fn forget_voice(&self, file: &str) -> Result<()> {
        let sql = "DELETE FROM voices WHERE file = ?1 AND gone_at IS NOT NULL";
        self.conn.execute(sql, [file])?;
        Ok(())
    }

    // ---- music folders ----------------------------------------------------

    pub fn folders(&self) -> Result<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare("SELECT path FROM folders ORDER BY path")?;
        let rows = stmt.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_folder(&self, path: &str) -> Result<()> {
        self.conn
            .execute("INSERT OR IGNORE INTO folders VALUES (?1)", [path])?;
        Ok(())
    }

    /// Forget a folder and its tracks (files and practice data are kept).
    pub fn remove_folder(&self, path: &str) -> Result<()> {
        self.conn
            .execute("DELETE FROM folders WHERE path = ?1", [path])?;
        let left = self.folders()?;
        let gone: Vec<String> = self
            .tracks()?
            .into_iter()
            .map(|t| t.path)
            .filter(|p| !left.iter().any(|f| Path::new(p).starts_with(f)))
            .collect();
        self.remove_tracks(&gone)
    }

    pub fn tracks(&self) -> Result<Vec<TrackRow>> {
        let mut stmt = self.conn.prepare(
            "SELECT path, title, artist, album, duration, size, modified, album_artist, number,
                    genre, year
             FROM tracks
             ORDER BY artist COLLATE NOCASE, album COLLATE NOCASE, number, path COLLATE NOCASE",
        )?;
        let rows = stmt.query_map([], |r| {
            Ok(TrackRow {
                path: r.get(0)?,
                title: r.get(1)?,
                artist: r.get(2)?,
                album: r.get(3)?,
                duration: r.get(4)?,
                size: r.get(5)?,
                modified: r.get(6)?,
                album_artist: r.get(7)?,
                number: r.get(8)?,
                genre: r.get(9)?,
                year: r.get(10)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn save_tracks(&self, tracks: &[TrackRow]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for t in tracks {
            self.conn.execute(
                "INSERT OR REPLACE INTO tracks (path, title, artist, album, duration, size, modified, album_artist, number, genre, year)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)",
                params![t.path, t.title, t.artist, t.album, t.duration, t.size, t.modified, t.album_artist, t.number, t.genre, t.year],
            )?;
        }
        Ok(tx.commit()?)
    }

    pub fn remove_tracks(&self, paths: &[String]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        for p in paths {
            self.conn
                .execute("DELETE FROM tracks WHERE path = ?1", [p])?;
        }
        Ok(tx.commit()?)
    }

    pub fn playlists(&self) -> Result<Vec<(i64, String)>> {
        let sql = "SELECT id, name FROM playlists ORDER BY name COLLATE NOCASE";
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn playlist(&self, id: i64) -> Result<Vec<String>> {
        let sql = "SELECT path FROM playlist_tracks WHERE list = ?1 ORDER BY place";
        let mut stmt = self.conn.prepare(sql)?;
        let rows = stmt.query_map([id], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn add_playlist(&self, name: &str) -> Result<i64> {
        self.conn
            .execute("INSERT INTO playlists (name) VALUES (?1)", [name])?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn rename_playlist(&self, id: i64, name: &str) -> Result<()> {
        let sql = "UPDATE playlists SET name = ?2 WHERE id = ?1";
        self.conn.execute(sql, params![id, name])?;
        Ok(())
    }

    /// Replace what is in the list.
    pub fn set_playlist(&self, id: i64, paths: &[String]) -> Result<()> {
        let tx = self.conn.unchecked_transaction()?;
        self.conn
            .execute("DELETE FROM playlist_tracks WHERE list = ?1", [id])?;
        let mut add = self
            .conn
            .prepare("INSERT INTO playlist_tracks (list, place, path) VALUES (?1, ?2, ?3)")?;
        for (i, p) in paths.iter().enumerate() {
            add.execute(params![id, i as i64, p])?;
        }
        Ok(tx.commit()?)
    }

    /// The list only; the songs stay.
    pub fn delete_playlist(&self, id: i64) -> Result<()> {
        self.set_playlist(id, &[])?;
        self.conn
            .execute("DELETE FROM playlists WHERE id = ?1", [id])?;
        Ok(())
    }

    pub fn lyrics(&self, id: SongId) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT lrc FROM songs WHERE id = ?1", [id], |r| {
                r.get::<_, Option<String>>(0)
            })
            .optional()?
            .flatten())
    }

    // ---- annotations -----------------------------------------------------

    pub fn add_annotation(
        &self,
        song: SongId,
        line: i64,
        word: Option<&str>,
        kind: &str,
        text: &str,
    ) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO annotations (song_id, line_index, word, kind, text) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![song, line, word, kind, text],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn annotations(&self, song: SongId) -> Result<Vec<Annotation>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, song_id, line_index, word, kind, text FROM annotations
             WHERE song_id = ?1 ORDER BY line_index, id",
        )?;
        let rows = stmt.query_map([song], |r| {
            Ok(Annotation {
                id: r.get(0)?,
                song_id: r.get(1)?,
                line_index: r.get(2)?,
                word: r.get(3)?,
                kind: r.get(4)?,
                text: r.get(5)?,
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn delete_annotation(&self, id: i64) -> Result<()> {
        self.conn
            .execute("DELETE FROM annotations WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---- exercises passed, line by line -----------------------------------

    pub fn light(&self, song: SongId, line: i64, focus: Focus) -> Result<()> {
        self.light_as(
            song,
            line,
            match focus {
                Focus::Timing => "timing",
                Focus::Tune => "tune",
            },
        )
    }

    /// The words of this line were filled in without help.
    pub fn light_words(&self, song: SongId, line: i64) -> Result<()> {
        self.light_as(song, line, "words")
    }

    fn light_as(&self, song: SongId, line: i64, name: &str) -> Result<()> {
        self.conn.execute(
            &format!(
                "INSERT INTO lamps (song_id, line_index, {name}) VALUES (?1, ?2, 1)
                 ON CONFLICT(song_id, line_index) DO UPDATE SET {name} = 1"
            ),
            [song, line],
        )?;
        Ok(())
    }

    pub fn lamps(&self, song: SongId) -> Result<HashMap<i64, Lamps>> {
        let ask = "SELECT line_index, timing, tune, words FROM lamps WHERE song_id = ?1";
        let mut stmt = self.conn.prepare(ask)?;
        let rows = stmt.query_map([song], |r| {
            let (timing, tune, words) = (r.get(1)?, r.get(2)?, r.get(3)?);
            Ok((
                r.get(0)?,
                Lamps {
                    timing,
                    tune,
                    words,
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- line progress (SRS on sung lines) --------------------------------

    pub fn record_line_result(
        &self,
        song: SongId,
        line: i64,
        score: f32,
        now: i64,
    ) -> Result<LineProgress> {
        let prev = self.line_progress(song)?.remove(&line);
        let (best, attempts, srs) = match prev {
            Some(p) => (p.best_score.max(score), p.attempts + 1, p.srs),
            None => (score, 1, SrsState::default()),
        };
        let srs = review(srs, quality_from_score(score), now);
        self.conn.execute(
            "INSERT INTO line_progress (song_id, line_index, best_score, attempts, ease, interval_days, reps, due_at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
             ON CONFLICT(song_id, line_index) DO UPDATE SET
               best_score = excluded.best_score, attempts = excluded.attempts, ease = excluded.ease,
               interval_days = excluded.interval_days, reps = excluded.reps, due_at = excluded.due_at",
            params![song, line, best, attempts, srs.ease, srs.interval_days, srs.reps, srs.due_at],
        )?;
        Ok(LineProgress {
            best_score: best,
            attempts,
            srs,
        })
    }

    pub fn line_progress(&self, song: SongId) -> Result<HashMap<i64, LineProgress>> {
        let mut stmt = self.conn.prepare(
            "SELECT line_index, best_score, attempts, ease, interval_days, reps, due_at
             FROM line_progress WHERE song_id = ?1",
        )?;
        let rows = stmt.query_map([song], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                LineProgress {
                    best_score: r.get::<_, f64>(1)? as f32,
                    attempts: r.get::<_, i64>(2)? as u32,
                    srs: srs_from(r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?),
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// Lines due for review across the library, most overdue first.
    pub fn due_lines(&self, now: i64, limit: usize) -> Result<Vec<(SongRow, i64, LineProgress)>> {
        let mut stmt = self.conn.prepare(
            "SELECT s.id, s.title, s.artist, s.path, s.duration,
                    p.line_index, p.best_score, p.attempts, p.ease, p.interval_days, p.reps, p.due_at
             FROM line_progress p JOIN songs s ON s.id = p.song_id
             WHERE p.due_at <= ?1 ORDER BY p.due_at LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![now, limit as i64], |r| {
            Ok((
                Self::song_from_row(r)?,
                r.get::<_, i64>(5)?,
                LineProgress {
                    best_score: r.get::<_, f64>(6)? as f32,
                    attempts: r.get::<_, i64>(7)? as u32,
                    srs: srs_from(r.get(8)?, r.get(9)?, r.get(10)?, r.get(11)?),
                },
            ))
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    // ---- flashcards --------------------------------------------------------

    pub fn add_card(&self, song: Option<SongId>, front: &str, back: &str) -> Result<i64> {
        self.conn.execute(
            "INSERT INTO cards (song_id, front, back, due_at) VALUES (?1, ?2, ?3, 0)",
            params![song, front, back],
        )?;
        Ok(self.conn.last_insert_rowid())
    }

    pub fn due_cards(&self, now: i64, limit: usize) -> Result<Vec<Card>> {
        let mut stmt = self.conn.prepare(
            "SELECT id, song_id, front, back, ease, interval_days, reps, due_at FROM cards
             WHERE due_at <= ?1 ORDER BY due_at LIMIT ?2",
        )?;
        let rows = stmt.query_map(params![now, limit as i64], |r| {
            Ok(Card {
                id: r.get(0)?,
                song_id: r.get(1)?,
                front: r.get(2)?,
                back: r.get(3)?,
                srs: srs_from(r.get(4)?, r.get(5)?, r.get(6)?, r.get(7)?),
            })
        })?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    /// What is written on the front of every card.
    pub fn card_fronts(&self) -> Result<std::collections::HashSet<String>> {
        let mut all = self.conn.prepare("SELECT front FROM cards")?;
        let rows = all.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    pub fn card_count(&self) -> Result<i64> {
        Ok(self
            .conn
            .query_row("SELECT COUNT(*) FROM cards", [], |r| r.get(0))?)
    }

    pub fn review_card(&self, card: &Card, quality: u8, now: i64) -> Result<SrsState> {
        let s = review(card.srs, quality, now);
        self.conn.execute(
            "UPDATE cards SET ease = ?2, interval_days = ?3, reps = ?4, due_at = ?5 WHERE id = ?1",
            params![card.id, s.ease, s.interval_days, s.reps, s.due_at],
        )?;
        Ok(s)
    }

    pub fn delete_card(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM cards WHERE id = ?1", [id])?;
        Ok(())
    }

    // ---- settings ------------------------------------------------------------

    pub fn setting(&self, key: &str) -> Result<Option<String>> {
        Ok(self
            .conn
            .query_row("SELECT value FROM settings WHERE key = ?1", [key], |r| {
                r.get(0)
            })
            .optional()?)
    }

    pub fn set_setting(&self, key: &str, value: &str) -> Result<()> {
        self.conn.execute(
            "INSERT INTO settings (key, value) VALUES (?1, ?2) ON CONFLICT(key) DO UPDATE SET value = excluded.value",
            params![key, value],
        )?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_are_kept_until_taken_away() {
        let st = Store::open_in_memory().unwrap();
        let id = st.identify_song(&fp(1), "T", "A", "t.wav", 60.0).unwrap();
        let voice = |n: &str| Kept {
            file: format!("{n}.wav"),
            start: 1.0,
            end: 9.0,
            speed: 0.75,
            key: -2,
            shift: 0.12,
            delay: 0.03,
            part: Part::Below,
            name: n.into(),
            volume: 0.5,
            mute: true,
        };
        let (a, b, c) = (voice("a"), voice("b"), voice("c"));
        st.set_voices(id, &[a.clone(), b.clone()], &[], &[])
            .unwrap();
        assert_eq!(st.voices(id).unwrap(), [a.clone(), b.clone()]);
        // One not mentioned is not lost.
        st.set_voices(id, &[b.clone(), c.clone()], &[], &[])
            .unwrap();
        assert_eq!(st.voices(id).unwrap().len(), 3);
        st.set_voices(id, &[c.clone(), b.clone()], &["a.wav".into()], &[])
            .unwrap();
        assert_eq!(st.voices(id).unwrap(), [c.clone(), b.clone()]);
        // Another Corvio still shows it; only an undo brings it back.
        st.set_voices(id, &[a.clone()], &[], &[]).unwrap();
        assert_eq!(st.voices(id).unwrap(), [c.clone(), b.clone()]);
        st.set_voices(id, &[a.clone()], &[], &["a.wav".into()])
            .unwrap();
        assert_eq!(st.voices(id).unwrap().len(), 3);
        st.set_voices(id, &[c.clone(), b.clone()], &["a.wav".into()], &[])
            .unwrap();
        assert!(st.old_voices(7).unwrap().is_empty());
        assert_eq!(st.old_voices(0).unwrap(), ["a.wav"]);
        let removed = st.removed_voices(id).unwrap();
        assert!(removed.len() == 1 && removed[0].0 == a && removed[0].1 < 60);
        st.forget_voice("b.wav").unwrap();
        st.forget_voice("a.wav").unwrap();
        assert!(st.old_voices(0).unwrap().is_empty());
        // Taken out of the library and added again.
        st.set_lyrics(id, "[00:01.00]Hello").unwrap();
        st.delete_song(id).unwrap();
        assert!(st.songs().unwrap().is_empty() && st.lyrics(id).unwrap().is_none());
        let other = st.identify_song(&fp(2), "O", "A", "o.wav", 60.0).unwrap();
        assert!(other != id && st.voices(other).unwrap().is_empty());
        let again = st.identify_song(&fp(1), "T", "A", "t.wav", 60.0).unwrap();
        assert_eq!(st.voices(again).unwrap(), [c, b]);
        assert_eq!(st.songs().unwrap().len(), 2);
    }

    fn fp(seed: u32) -> Vec<u32> {
        let mut s = seed;
        (0..1000)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                s
            })
            .collect()
    }

    #[test]
    fn same_fingerprint_same_song_new_path() {
        let st = Store::open_in_memory().unwrap();
        let a = st
            .identify_song(&fp(1), "T", "A", "/old.mp3", 200.0)
            .unwrap();
        // Slightly corrupted copy (re-encode) at a new path.
        let mut f2 = fp(1);
        for v in f2.iter_mut().step_by(10) {
            *v ^= 0b1011;
        }
        let b = st.identify_song(&f2, "", "", "/new.flac", 200.5).unwrap();
        assert_eq!(a, b);
        assert_eq!(st.song(a).unwrap().unwrap().path, "/new.flac");
        let c = st
            .identify_song(&fp(2), "Other", "B", "/x.mp3", 200.0)
            .unwrap();
        assert_ne!(a, c);
        assert_eq!(st.songs().unwrap().len(), 2);
    }

    #[test]
    fn times_saved_with_the_silence_move_once() {
        let st = Store::open_in_memory().unwrap();
        let (cut, now) = ((0.025, 0.017), 100.0);
        let old = st
            .identify_song(&fp(5), "T", "A", "/a.mp3", now + 0.042)
            .unwrap();
        let text = "[00:01.00]<00:01.00>one <00:01.50>more\n[00:02.00]two";
        st.set_lyrics(old, text).unwrap();
        assert!(st.adjust_to_cut(old, now, cut).unwrap());
        assert!(!st.adjust_to_cut(old, now, cut).unwrap());
        let l = lrc::parse(&st.lyrics(old).unwrap().unwrap());
        assert!((l.lines[0].start.unwrap() - 0.975).abs() < 0.0051);
        assert!((l.lines[0].words[1].start - 1.475).abs() < 0.0051);
        assert!((l.lines[1].start.unwrap() - 1.975).abs() < 0.0051);
        // Another file of the song, such as a FLAC, never had it.
        let flac = st.identify_song(&fp(6), "F", "A", "/a.flac", now).unwrap();
        st.set_lyrics(flac, text).unwrap();
        assert!(!st.adjust_to_cut(flac, now, cut).unwrap());
        assert_eq!(st.lyrics(flac).unwrap().unwrap(), text);
    }

    #[test]
    fn notes_and_scores_follow_their_words() {
        let st = Store::open_in_memory().unwrap();
        let s = st.identify_song(&fp(4), "T", "A", "/a.mp3", 100.0).unwrap();
        st.set_lyrics(s, "[00:01.00]one\n[00:02.00]two\n[00:03.00]three")
            .unwrap();
        st.add_annotation(s, 1, None, "Note", "about two").unwrap();
        for (line, score) in [(0, 50.0), (1, 60.0), (2, 70.0)] {
            st.record_line_result(s, line, score, 0).unwrap();
        }
        st.light(s, 0, Focus::Tune).unwrap();
        st.light(s, 1, Focus::Timing).unwrap();
        st.light(s, 1, Focus::Tune).unwrap();
        st.light(s, 2, Focus::Timing).unwrap();
        // Another version: an extra first line, and "three" is missing.
        st.set_lyrics(s, "[00:00.50]intro\n[00:01.00]One,\n[00:02.00]Two")
            .unwrap();
        assert_eq!(st.annotations(s).unwrap()[0].line_index, 2);
        let p = st.line_progress(s).unwrap();
        assert_eq!(p.len(), 2);
        assert_eq!((p[&1].best_score, p[&2].best_score), (50.0, 60.0));
        let l = st.lamps(s).unwrap();
        assert_eq!(l.len(), 2);
        assert_eq!((l[&1].timing, l[&1].tune), (false, true));
        assert_eq!((l[&2].timing, l[&2].tune), (true, true));
    }

    #[test]
    fn adopts_a_library_from_the_old_name_once() {
        let dir = std::env::temp_dir().join(format!("corvio_adopt_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (old, new) = (dir.join("old.db"), dir.join("sub").join("new.db"));
        Store::open(&old)
            .unwrap()
            .add_card(None, "caw", "crow")
            .unwrap();
        assert!(Store::adopt(&old, &new).unwrap());
        assert_eq!(Store::open(&new).unwrap().card_count().unwrap(), 1);
        assert!(!Store::adopt(&old, &new).unwrap());
        assert!(old.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn lyrics_annotations_progress_cards() {
        let st = Store::open_in_memory().unwrap();
        let s = st.identify_song(&fp(3), "T", "A", "/a.mp3", 100.0).unwrap();
        st.set_lyrics(s, "[00:01.00]hi").unwrap();
        assert_eq!(st.lyrics(s).unwrap().as_deref(), Some("[00:01.00]hi"));

        let id = st
            .add_annotation(s, 0, Some("hi"), "Meaning", "greeting")
            .unwrap();
        assert_eq!(st.annotations(s).unwrap().len(), 1);
        st.delete_annotation(id).unwrap();
        assert!(st.annotations(s).unwrap().is_empty());

        let p = st.record_line_result(s, 2, 40.0, 1000).unwrap();
        assert_eq!(p.attempts, 1);
        let p = st.record_line_result(s, 2, 90.0, 2000).unwrap();
        assert_eq!((p.attempts, p.best_score), (2, 90.0));
        assert!(st.due_lines(2000, 10).unwrap().is_empty());
        assert_eq!(st.due_lines(i64::MAX, 10).unwrap().len(), 1);

        st.add_card(Some(s), "corazón", "heart").unwrap();
        let due = st.due_cards(0, 10).unwrap();
        assert_eq!(due.len(), 1);
        st.review_card(&due[0], 5, 0).unwrap();
        assert!(st.due_cards(0, 10).unwrap().is_empty());

        st.set_setting("dict", "/d.jsonl").unwrap();
        assert_eq!(st.setting("dict").unwrap().as_deref(), Some("/d.jsonl"));
    }

    #[test]
    fn playlists_keep_their_order() {
        let st = Store::open_in_memory().unwrap();
        let id = st.add_playlist("Evening").unwrap();
        let paths = ["b", "a", "b"].map(String::from);
        st.set_playlist(id, &paths).unwrap();
        assert_eq!(st.playlist(id).unwrap(), paths);
        st.rename_playlist(id, "Night").unwrap();
        assert_eq!(st.playlists().unwrap(), [(id, "Night".to_string())]);
        st.delete_playlist(id).unwrap();
        assert!(st.playlists().unwrap().is_empty());
        assert!(st.playlist(id).unwrap().is_empty());
    }

    #[test]
    fn an_old_library_gets_the_new_columns() {
        let conn = Connection::open_in_memory().unwrap();
        conn.execute_batch(SCHEMA).unwrap();
        let sql = "INSERT INTO tracks VALUES ('p', 't', 'a', 'l', 1.0, 5, 6)";
        conn.execute(sql, []).unwrap();
        let st = Store::init(conn).unwrap();
        let t = &st.tracks().unwrap()[0];
        assert_eq!((t.title.as_str(), t.number, t.modified), ("t", 0, 0));
    }
}
