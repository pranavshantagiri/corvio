//! Measure automatic lyric sync on real files: fetch each song's synced
//! lyrics, shift them by known amounts, and check the estimator undoes it.
//! Usage: sync_check <folder or file>...
use std::path::{Path, PathBuf};

use corvio_core::audio::decode::{decode_file, read_meta};
use corvio_core::lyrics::{align, auto, lrc};

const SHIFTS: [f64; 5] = [0.0, 1.5, -2.5, 4.0, -0.8];

fn files(p: &Path, out: &mut Vec<PathBuf>) {
    if p.is_dir() {
        let mut v: Vec<_> = std::fs::read_dir(p)
            .unwrap()
            .flatten()
            .map(|e| e.path())
            .collect();
        v.sort();
        for e in v {
            files(&e, out);
        }
    } else if matches!(
        p.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("flac" | "mp3" | "m4a" | "ogg" | "wav")
    ) {
        out.push(p.to_path_buf());
    }
}

fn main() {
    let mut list = Vec::new();
    for a in std::env::args().skip(1) {
        files(Path::new(&a), &mut list);
    }
    let (mut tried, mut right, mut wrong, mut abstain, mut zero_ok) = (0, 0, 0, 0, 0);
    let mut songs = 0;
    for path in &list {
        let Ok((meta, dur)) = read_meta(path) else {
            continue;
        };
        let title = meta.title.clone().unwrap_or_default();
        let text = auto::from_embedded(meta.lyrics.as_deref())
            .map(|f| f.text)
            .or_else(|| {
                let q = auto::Query {
                    title: title.clone(),
                    artist: meta.artist.clone().unwrap_or_default(),
                    album: meta.album.clone(),
                    duration: dur,
                };
                auto::find_online(&q)
                    .ok()
                    .flatten()
                    .filter(|m| m.track.is_synced() && !m.track.instrumental)
                    .and_then(|m| m.track.best_text().map(str::to_string))
            });
        let Some(text) = text else { continue };
        let base = lrc::parse(&text);
        if !base.is_synced() {
            continue;
        }
        let Ok((buf, _)) = decode_file(path) else {
            continue;
        };
        let t0 = std::time::Instant::now();
        let env = align::vocal_envelope(&buf);
        let env_ms = t0.elapsed().as_millis();
        songs += 1;
        // The downloaded timing may itself be off; measure against it.
        let Some(r0) = align::estimate_offset(&env, &base) else {
            continue;
        };
        let mut row = format!(
            "{:<44} native {:+.2}s ({:+.1},{:+.1}){} |",
            title.chars().take(40).collect::<String>(),
            r0.offset,
            r0.halves.0,
            r0.halves.1,
            if r0.confident { "!" } else { "" }
        );
        for &s in &SHIFTS {
            let mut l = base.clone();
            align::shift(&mut l, s);
            let t1 = std::time::Instant::now();
            let r = align::estimate_offset(&env, &l).unwrap();
            let ms = t1.elapsed().as_millis();
            // What a correct estimator returns: undo our shift, plus whatever the native error was.
            let want = if r0.confident { -s + r0.offset } else { -s };
            let ok = (r.offset - want).abs() < 0.25;
            if s == 0.0 {
                if !r.confident {
                    zero_ok += 1
                }
            } else if s.abs() >= 1.0 {
                tried += 1;
                match (r.confident, ok) {
                    (true, true) => right += 1,
                    (true, false) => wrong += 1,
                    (false, _) => abstain += 1,
                }
            }
            row += &format!(
                " {:+.1}>{:+.2}{}{}",
                s,
                r.offset,
                if r.confident { "" } else { "?" },
                if ok { "" } else { "X" }
            );
            let _ = ms;
        }
        println!("{row}  ({env_ms} ms env)");
    }
    println!("\n{songs} songs. Shifted tests: {tried}; corrected right {right}, corrected WRONG {wrong}, left alone {abstain}. Unshifted left OK: {zero_ok}/{songs}");
}
