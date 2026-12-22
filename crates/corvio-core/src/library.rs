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
    let mut batch = Vec::new();
    for (path, size, modified) in files {
        if progress.cancel.load(Ordering::Relaxed) {
            break;
        }
        let key = path.to_string_lossy().into_owned();
        if known.remove(&key) != Some((size, modified)) {
            let (meta, duration) = read_meta(&path).unwrap_or_default();
            let (artist, title) = crate::audio::decode::guess_from_filename(&path);
            batch.push(TrackRow {
                path: key,
                title: meta.title.unwrap_or(title),
                artist: meta.artist.unwrap_or(artist),
                album: meta.album.unwrap_or_default(),
                duration: duration.unwrap_or(0.0),
                size,
                modified,
            });
            stats.added += 1;
            if batch.len() >= 100 {
                store.save_tracks(&batch)?;
                batch.clear();
            }
        }
        progress.done.fetch_add(1, Ordering::Relaxed);
    }
    store.save_tracks(&batch)?;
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
}
