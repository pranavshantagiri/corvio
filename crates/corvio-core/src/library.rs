//! The music library: which audio files exist, and their tags.
//!
//! A scan only reads tags (no decoding) and skips files whose size and date
//! have not changed, so a rescan of a large collection is quick.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::UNIX_EPOCH;

use anyhow::Result;

use crate::audio::decode::read_meta;
use crate::store::Store;

const MUSIC_EXTS: &[&str] = &[
    "mp3", "mp2", "flac", "wav", "aif", "aiff", "caf", "ogg", "oga", "m4a", "m4b", "aac", "alac",
    "mka", "opus", "wma", "wv", "ape", "ac3", "dsf", "dff", "tta", "mpc",
];

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrackRow {
    pub path: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    /// Empty when the file does not say.
    pub album_artist: String,
    /// See [`crate::audio::decode::TrackMeta::number`].
    pub number: i64,
    pub genre: String,
    /// 0 if the file does not say.
    pub year: i64,
    pub duration: f64,
    pub size: i64,
    pub modified: i64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScanStats {
    pub added: usize,
    pub removed: usize,
    pub total: usize,
}

/// Shared with the UI while a scan runs.
#[derive(Default)]
pub struct ScanProgress {
    pub done: AtomicUsize,
    pub total: AtomicUsize,
    pub cancel: AtomicBool,
}

fn walk(dir: &Path, out: &mut Vec<(PathBuf, i64, i64)>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        // `file_type` does not follow links, so a loop of links can't trap us.
        let Ok(kind) = e.file_type() else { continue };
        let path = e.path();
        if kind.is_dir() {
            walk(&path, out);
        } else if kind.is_file() {
            let music = path
                .extension()
                .and_then(|x| x.to_str())
                .is_some_and(|x| MUSIC_EXTS.contains(&x.to_ascii_lowercase().as_str()));
            if let (true, Ok(m)) = (music, e.metadata()) {
                let modified = m
                    .modified()
                    .ok()
                    .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                    .map_or(0, |d| d.as_secs() as i64);
                out.push((path, m.len() as i64, modified));
            }
        }
    }
}

fn read_row((path, size, modified): &(PathBuf, i64, i64)) -> TrackRow {
    let (meta, duration) = read_meta(path).unwrap_or_default();
    let (artist, title) = crate::audio::decode::guess_from_filename(path);
    TrackRow {
        path: path.to_string_lossy().into_owned(),
        title: meta.title.unwrap_or(title),
        artist: meta.artist.unwrap_or(artist),
        album: meta.album.unwrap_or_default(),
        album_artist: meta.album_artist.unwrap_or_default(),
        number: meta.number,
        genre: meta.genre.unwrap_or_default(),
        year: meta.year,
        duration: duration.unwrap_or(0.0),
        size: *size,
        modified: *modified,
    }
}

/// Bring the stored track list up to date with the library's folders.
pub fn scan(store: &mut Store, progress: &ScanProgress) -> Result<ScanStats> {
    let mut known: HashMap<String, (i64, i64)> = store
        .tracks()?
        .into_iter()
        .map(|t| (t.path, (t.size, t.modified)))
        .collect();
    let mut files = Vec::new();
    let mut offline = Vec::new();
    let folders = store.folders()?;
    for f in &folders {
        if Path::new(f).is_dir() {
            walk(Path::new(f), &mut files);
        } else {
            // An unplugged drive is not a deleted collection.
            offline.push(PathBuf::from(f));
        }
    }
    files.sort();
    files.dedup();
    progress.total.store(files.len(), Ordering::Relaxed);

    let mut stats = ScanStats {
        total: files.len(),
        ..Default::default()
    };
    let old = |(p, size, modified): &(PathBuf, i64, i64)| {
        let key = p.to_string_lossy();
        known.get(key.as_ref()) == Some(&(*size, *modified))
    };
    let (same, new): (Vec<_>, Vec<_>) = files.iter().cloned().partition(old);
    progress.done.store(same.len(), Ordering::Relaxed);
    for (p, ..) in &files {
        known.remove(p.to_string_lossy().as_ref());
    }
    // Most of the time goes into waiting for the disk, so several at once.
    let hands = std::thread::available_parallelism().map_or(2, |n| n.get().clamp(2, 6));
    for part in new.chunks(120) {
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        let read = |files: &[(PathBuf, i64, i64)]| {
            let row = |f| {
                let row = read_row(f);
                progress.done.fetch_add(1, Ordering::Relaxed);
                row
            };
            files.iter().map(row).collect::<Vec<_>>()
        };
        let batch: Vec<TrackRow> = std::thread::scope(|s| {
            let jobs = part.chunks(part.len().div_ceil(hands));
            let jobs: Vec<_> = jobs.map(|f| s.spawn(move || read(f))).collect();
            jobs.into_iter()
                .flat_map(|j| j.join().unwrap_or_default())
                .collect()
        });
        stats.added += batch.len();
        store.save_tracks(&batch)?;
    }
    if !progress.cancel.load(Ordering::Relaxed) {
        let gone: Vec<String> = known
            .into_keys()
            .filter(|p| !offline.iter().any(|f| Path::new(p).starts_with(f)))
            .collect();
        stats.removed = gone.len();
        store.remove_tracks(&gone)?;
    }
    Ok(stats)
}

/// Search-as-you-type over the whole library, held in memory.
#[derive(Default)]
pub struct Index {
    pub tracks: Vec<TrackRow>,
    keys: Vec<String>,
}

impl Index {
    pub fn new(tracks: Vec<TrackRow>) -> Self {
        let keys = tracks
            .iter()
            .map(|t| {
                let file = Path::new(&t.path)
                    .file_name()
                    .unwrap_or_default()
                    .to_string_lossy();
                format!("{} {} {} {file}", t.title, t.artist, t.album).to_lowercase()
            })
            .collect();
        Self { tracks, keys }
    }

    /// Indices of tracks containing every word of `query`, in library order.
    pub fn search(&self, query: &str) -> Vec<usize> {
        let q = query.to_lowercase();
        let words: Vec<&str> = q.split_whitespace().collect();
        (0..self.tracks.len())
            .filter(|&i| words.iter().all(|w| self.keys[i].contains(w)))
            .collect()
    }

    /// Put `found` in order. Tracks that are equal keep the order of their
    /// album.
    pub fn sort(&self, found: &mut [usize], by: Column, backwards: bool) {
        let t = &self.tracks;
        found.sort_by_cached_key(|&i| {
            let r = &t[i];
            let text = match by {
                Column::Title => r.title.to_lowercase(),
                Column::Artist => r.artist.to_lowercase(),
                Column::Album => r.album.to_lowercase(),
                Column::Time => format!("{:08.0}", r.duration),
            };
            // Without a name goes last.
            (text.is_empty(), text, r.album.to_lowercase(), r.number, i)
        });
        if backwards {
            found.reverse();
        }
    }

    /// The albums among `found`, by artist and then name.
    pub fn albums(&self, found: &[usize]) -> Vec<Album> {
        let mut by_key: HashMap<(String, String), Vec<usize>> = HashMap::new();
        for &i in found {
            let r = &self.tracks[i];
            if r.album.is_empty() {
                continue;
            }
            // Two artists can have an album of one name. Without an album
            // artist, the folder tells them apart.
            let who = if r.album_artist.is_empty() {
                let dir = Path::new(&r.path).parent();
                dir.map_or(String::new(), |d| d.to_string_lossy().into_owned())
            } else {
                r.album_artist.to_lowercase()
            };
            by_key
                .entry((r.album.to_lowercase(), who))
                .or_default()
                .push(i);
        }
        let album = |mut tracks: Vec<usize>| {
            tracks.sort_by_key(|&i| (self.tracks[i].number, i));
            let first = &self.tracks[tracks[0]];
            let same = tracks
                .iter()
                .all(|&i| self.tracks[i].artist == first.artist);
            Album {
                name: first.album.clone(),
                artist: match () {
                    _ if !first.album_artist.is_empty() => first.album_artist.clone(),
                    _ if same => first.artist.clone(),
                    _ => "Various artists".into(),
                },
                tracks,
            }
        };
        let mut all: Vec<Album> = by_key.into_values().map(album).collect();
        all.sort_by_cached_key(|a| (a.artist.to_lowercase(), a.name.to_lowercase(), a.tracks[0]));
        all
    }

    /// The artists among `found`, with how many tracks each has.
    pub fn artists(&self, found: &[usize]) -> Vec<(String, usize)> {
        let mut all: HashMap<String, (String, usize)> = HashMap::new();
        for r in found.iter().map(|&i| &self.tracks[i]) {
            if !r.artist.is_empty() {
                let one = all.entry(r.artist.to_lowercase());
                one.or_insert_with(|| (r.artist.clone(), 0)).1 += 1;
            }
        }
        let mut all: Vec<_> = all.into_iter().collect();
        all.sort();
        all.into_iter().map(|a| a.1).collect()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Column {
    Title,
    Artist,
    Album,
    Time,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Album {
    pub name: String,
    pub artist: String,
    /// Positions in the index, in the album's order.
    pub tracks: Vec<usize>,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wav(path: &Path) {
        let data = [0u8; 8000];
        let mut b = Vec::new();
        b.extend(b"RIFF");
        b.extend((36 + data.len() as u32).to_le_bytes());
        b.extend(b"WAVEfmt ");
        b.extend(16u32.to_le_bytes());
        for v in [1u16, 1] {
            b.extend(v.to_le_bytes());
        }
        b.extend(8000u32.to_le_bytes());
        b.extend(16000u32.to_le_bytes());
        for v in [2u16, 16] {
            b.extend(v.to_le_bytes());
        }
        b.extend(b"data");
        b.extend((data.len() as u32).to_le_bytes());
        b.extend(data);
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn scan_adds_skips_and_removes() {
        let dir = std::env::temp_dir().join(format!("corvio_scan_{}", std::process::id()));
        let sub = dir.join("Album");
        std::fs::create_dir_all(&sub).unwrap();
        wav(&dir.join("Elvis - Blue Moon.wav"));
        wav(&sub.join("Second.wav"));
        std::fs::write(dir.join("cover.jpg"), b"x").unwrap();
        let mut st = Store::open_in_memory().unwrap();
        st.add_folder(&dir.to_string_lossy()).unwrap();
        let go = |st: &mut Store| scan(st, &ScanProgress::default()).unwrap();

        let s = go(&mut st);
        assert_eq!((s.added, s.removed, s.total), (2, 0, 2));
        let t = st.tracks().unwrap();
        let blue = t.iter().find(|t| t.title == "Blue Moon").unwrap();
        assert_eq!(blue.artist, "Elvis");
        assert!((blue.duration - 0.5).abs() < 0.01);
        assert_eq!(go(&mut st).added, 0, "unchanged files are skipped");

        std::fs::remove_file(sub.join("Second.wav")).unwrap();
        assert_eq!(go(&mut st).removed, 1);
        // The whole folder vanishing means a missing drive, not deletion.
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(go(&mut st).removed, 0);
        assert_eq!(st.tracks().unwrap().len(), 1);
        st.remove_folder(&dir.to_string_lossy()).unwrap();
        assert!(st.tracks().unwrap().is_empty());
    }

    #[test]
    fn search_matches_all_words_in_any_field() {
        let t = |title: &str, artist: &str| TrackRow {
            title: title.into(),
            artist: artist.into(),
            path: format!("/m/{title}.mp3"),
            ..Default::default()
        };
        let ix = Index::new(vec![
            t("Blue Moon", "Elvis"),
            t("Blue", "Joni"),
            t("Évasion", "X"),
        ]);
        assert_eq!(ix.search("blue"), [0, 1]);
        assert_eq!(ix.search("ELV blu"), [0]);
        assert_eq!(ix.search("éva"), [2]);
        assert_eq!(ix.search(""), [0, 1, 2]);
    }

    #[test]
    fn albums_and_order() {
        let t = |title: &str, artist: &str, album: &str, by: &str, dir: &str, n: i64| TrackRow {
            title: title.into(),
            artist: artist.into(),
            album: album.into(),
            album_artist: by.into(),
            path: format!("/{dir}/{title}.mp3"),
            number: n,
            ..Default::default()
        };
        let ix = Index::new(vec![
            t("b", "X", "Hits", "", "x", 2),
            t("a", "X", "Hits", "", "x", 1),
            t("c", "Y", "Hits", "", "y", 1),
            t("d", "Y", "Mix", "All", "one", 1002),
            t("e", "Z", "mix", "all", "two", 1001),
            t("f", "Z", "", "", "z", 0),
        ]);
        let all: Vec<usize> = (0..6).collect();
        let albums = ix.albums(&all);
        let short: Vec<_> = albums
            .iter()
            .map(|a| (a.artist.as_str(), a.tracks.clone()))
            .collect();
        assert_eq!(
            short,
            [("all", vec![4, 3]), ("X", vec![1, 0]), ("Y", vec![2])]
        );
        assert_eq!(ix.artists(&all)[2], ("Z".to_string(), 2));
        let mut found = all.clone();
        ix.sort(&mut found, Column::Album, false);
        assert_eq!(found, [1, 2, 0, 4, 3, 5]);
        ix.sort(&mut found, Column::Title, true);
        assert_eq!(found, [5, 4, 3, 2, 0, 1]);
    }
}
