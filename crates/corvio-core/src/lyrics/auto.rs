//! Automatic lyrics: find lyrics for a song with no user action.
//!
//! Modelled on how foobar2000's OpenLyrics and similar players do it: try
//! several *sources* in order, and for online sources try several cleaned-up
//! *queries*, then rank candidates by duration and title similarity.
//!
//! Source order (first hit wins, local before network):
//! 1. Your library (lyrics you saved or synced before) — handled by the app.
//! 2. Lyrics embedded in the file's tags (ID3 USLT/SYLT text, Vorbis
//!    `LYRICS`/`UNSYNCEDLYRICS`, MP4 `©lyr`).
//! 3. Sidecar files: `song.lrc`, `song.txt`, `Lyrics/song.lrc`, or any
//!    `.lrc` in the folder whose name contains the title.
//! 4. LRCLIB: exact `get` per cleaned title, then field search, then free
//!    text search; best candidate by synced > duration match > title match.

use std::path::{Path, PathBuf};

use anyhow::Result;

use super::lrclib::{self, LrclibTrack};

#[derive(Debug, Clone)]
pub struct Query {
    pub title: String,
    pub artist: String,
    pub album: Option<String>,
    pub duration: Option<f64>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Source {
    Embedded,
    Sidecar(PathBuf),
    Lrclib,
}

impl std::fmt::Display for Source {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Source::Embedded => write!(f, "embedded in the file"),
            Source::Sidecar(p) => write!(
                f,
                "{}",
                p.file_name()
                    .map(|n| n.to_string_lossy())
                    .unwrap_or_default()
            ),
            Source::Lrclib => write!(f, "LRCLIB"),
        }
    }
}

#[derive(Debug, Clone)]
pub struct Found {
    pub text: String,
    pub source: Source,
    pub synced: bool,
}

#[derive(Debug, Clone)]
pub struct OnlineMatch {
    pub track: LrclibTrack,
    pub score: f64,
}

// ---- title / artist normalisation -------------------------------------------

/// Words that mark a bracketed/dashed suffix as a *version tag*, not part of
/// the real title ("(Remastered 2004)", "- Live at …", "[Mono]").
const VERSION_WORDS: [&str; 22] = [
    "remaster",
    "version",
    "live",
    "mono",
    "stereo",
    "edit",
    "mix",
    "demo",
    "take",
    "deluxe",
    "bonus",
    "acoustic",
    "single",
    "explicit",
    "clean",
    "radio",
    "original",
    "anniversary",
    "session",
    "recording",
    "feat",
    "ft.",
];

fn is_version_tag(s: &str) -> bool {
    let l = s.to_lowercase();
    VERSION_WORDS.iter().any(|w| l.contains(w))
        || l.chars().all(|c| c.is_ascii_digit() || c.is_whitespace())
}

/// Remove `(…)`/`[…]` groups for which `pred` holds.
fn strip_groups(s: &str, pred: impl Fn(&str) -> bool) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find(['(', '[']) {
        let close = if rest[i..].starts_with('(') { ')' } else { ']' };
        match rest[i + 1..].find(close) {
            Some(j) => {
                let inner = &rest[i + 1..i + 1 + j];
                out.push_str(&rest[..i]);
                if !pred(inner) {
                    out.push_str(&rest[i..i + 2 + j]);
                }
                rest = &rest[i + 2 + j..];
            }
            None => break,
        }
    }
    out.push_str(rest);
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Candidate titles, most specific first, de-duplicated.
///
/// "Are You Lonesome Tonight_ (Remastered)" →
///   ["Are You Lonesome Tonight_ (Remastered)", "Are You Lonesome Tonight?",
///    "Are You Lonesome Tonight"]
pub fn title_candidates(title: &str) -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    let mut push = |s: String| {
        let s = s.trim().trim_end_matches(['-', ':']).trim().to_string();
        if !s.is_empty() && !v.iter().any(|x| x.eq_ignore_ascii_case(&s)) {
            v.push(s);
        }
    };
    let t = title.trim();
    push(t.to_string());
    // " - Remastered 2009", " - Live", " - From \"Film\"" style suffixes.
    let dash_stripped = match t.rsplit_once(" - ") {
        Some((head, tail)) if is_version_tag(tail) || tail.to_lowercase().starts_with("from ") => {
            head.to_string()
        }
        _ => t.to_string(),
    };
    let tagless = strip_groups(&dash_stripped, is_version_tag);
    // Filenames can't hold '?' or ':' on Windows; rippers substitute '_'.
    push(tagless.replace('_', "?"));
    push(tagless.replace('_', ""));
    push(strip_groups(&tagless, |_| true).replace('_', ""));
    v
}

/// Primary artist: "Elvis Presley feat. X" / "A & B" / "A, B" → "Elvis Presley".
pub fn primary_artist(artist: &str) -> String {
    let lower = artist.to_lowercase();
    let mut cut = artist.len();
    for sep in [
        " feat.",
        " feat ",
        " ft.",
        " featuring ",
        " & ",
        ", ",
        " x ",
        " with ",
        "; ",
        " / ",
    ] {
        if let Some(i) = lower.find(sep) {
            cut = cut.min(i);
        }
    }
    artist[..cut].trim().to_string()
}

/// Lowercase alphanumerics only, for fuzzy equality.
fn norm(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// Rank an LRCLIB candidate (higher is better). `None` = reject.
pub fn rank(q: &Query, t: &LrclibTrack) -> Option<f64> {
    if t.instrumental || t.best_text().is_none() {
        return None;
    }
    let mut score = 0.0;
    let qt = norm(&strip_groups(&q.title, |_| true));
    let tt = norm(&strip_groups(t.track_name.as_deref().unwrap_or(""), |_| {
        true
    }));
    if qt == tt {
        score += 40.0;
    } else if !qt.is_empty() && (tt.contains(&qt) || qt.contains(&tt)) {
        score += 20.0;
    } else {
        return None; // different song
    }
    let qa = norm(&primary_artist(&q.artist));
    let ta = norm(t.artist_name.as_deref().unwrap_or(""));
    if !qa.is_empty() {
        if ta.contains(&qa) || qa.contains(&ta) {
            score += 30.0;
        } else {
            score -= 30.0; // a cover by someone else: usable but last resort
        }
    }
    match (q.duration, t.duration) {
        (Some(a), Some(b)) => {
            let d = (a - b).abs();
            // Synced lyrics from a different edit are mistimed; penalise hard.
            score += if d <= 2.0 {
                25.0
            } else if d <= 5.0 {
                10.0
            } else {
                -(d.min(60.0))
            };
        }
        _ => {}
    }
    if t.is_synced() {
        score += 15.0;
    }
    Some(score)
}

fn best(q: &Query, cands: Vec<LrclibTrack>) -> Option<OnlineMatch> {
    cands
        .into_iter()
        .filter_map(|t| rank(q, &t).map(|score| OnlineMatch { track: t, score }))
        .max_by(|a, b| a.score.partial_cmp(&b.score).unwrap())
}

/// Good enough to stop searching: same song, same artist, synced, right length.
const CONFIDENT: f64 = 100.0;

/// All LRCLIB strategies, returning the best match found.
pub fn find_online(q: &Query) -> Result<Option<OnlineMatch>> {
    let artist = primary_artist(&q.artist);
    let titles = title_candidates(&q.title);
    let mut best_so_far: Option<OnlineMatch> = None;
    let consider = |m: Option<OnlineMatch>, best_so_far: &mut Option<OnlineMatch>| {
        if let Some(m) = m {
            if best_so_far.as_ref().is_none_or(|b| m.score > b.score) {
                *best_so_far = Some(m);
            }
        }
        best_so_far.as_ref().is_some_and(|b| b.score >= CONFIDENT)
    };
    let mut last_err = None;

    // 1. Exact gets (cheap, cached server-side).
    for t in &titles {
        match lrclib::get(t, &artist, q.album.as_deref(), q.duration) {
            Ok(Some(track)) => {
                // An exact match flagged instrumental is a definitive answer.
                if track.instrumental && best_so_far.is_none() {
                    return Ok(Some(OnlineMatch { track, score: 0.0 }));
                }
                if consider(best(q, vec![track]), &mut best_so_far) {
                    return Ok(best_so_far);
                }
            }
            Ok(None) => {}
            Err(e) => last_err = Some(e),
        }
    }
    // 2. Field search with the cleanest titles.
    for t in titles.iter().rev().take(2) {
        match lrclib::search(t, Some(&artist)) {
            Ok(c) => {
                if consider(best(q, c), &mut best_so_far) {
                    return Ok(best_so_far);
                }
            }
            Err(e) => last_err = Some(e),
        }
    }
    // 3. Free text (catches artist spelled differently, "The" prefixes…).
    if best_so_far.is_none() {
        let clean = titles.last().cloned().unwrap_or_default();
        match lrclib::search_text(&format!("{artist} {clean}")) {
            Ok(c) => {
                consider(best(q, c), &mut best_so_far);
            }
            Err(e) => last_err = Some(e),
        }
    }
    match (best_so_far, last_err) {
        (Some(b), _) => Ok(Some(b)),
        (None, Some(e)) => Err(e),
        (None, None) => Ok(None),
    }
}

/// All candidates for a manual "pick the right version" list, best first.
pub fn search_candidates(q: &Query) -> Result<Vec<OnlineMatch>> {
    let artist = primary_artist(&q.artist);
    let clean = title_candidates(&q.title)
        .last()
        .cloned()
        .unwrap_or_default();
    let mut all = lrclib::search(&clean, Some(&artist)).unwrap_or_default();
    all.extend(lrclib::search_text(&format!("{artist} {clean}"))?);
    let mut ranked: Vec<OnlineMatch> = all
        .into_iter()
        .map(|t| {
            let score = rank(q, &t).unwrap_or(-100.0);
            OnlineMatch { track: t, score }
        })
        .filter(|m| m.track.best_text().is_some())
        .collect();
    ranked.sort_by(|a, b| b.score.partial_cmp(&a.score).unwrap());
    ranked.dedup_by(|a, b| a.track == b.track);
    Ok(ranked)
}

// ---- local sources ---------------------------------------------------------------

/// Sidecar lyric files near the audio file.
pub fn find_sidecar(audio: &Path, title: &str) -> Option<Found> {
    let dir = audio.parent()?;
    let stem = audio.file_stem()?.to_string_lossy().to_string();
    let mut tries: Vec<PathBuf> = Vec::new();
    for ext in ["lrc", "txt"] {
        tries.push(dir.join(format!("{stem}.{ext}")));
        tries.push(dir.join("Lyrics").join(format!("{stem}.{ext}")));
        tries.push(dir.join("lyrics").join(format!("{stem}.{ext}")));
    }
    for p in tries {
        if let Ok(text) = std::fs::read_to_string(&p) {
            if !text.trim().is_empty() {
                let synced = super::lrc::parse(&text).is_synced();
                return Some(Found {
                    text,
                    source: Source::Sidecar(p),
                    synced,
                });
            }
        }
    }
    // Any .lrc in the folder whose name contains the cleaned title.
    let key = norm(title_candidates(title).last()?);
    if key.len() < 3 {
        return None;
    }
    let entries = std::fs::read_dir(dir).ok()?;
    for e in entries.flatten() {
        let p = e.path();
        let is_lrc = p.extension().is_some_and(|x| x.eq_ignore_ascii_case("lrc"));
        if is_lrc && norm(&p.file_stem()?.to_string_lossy()).contains(&key) {
            if let Ok(text) = std::fs::read_to_string(&p) {
                let synced = super::lrc::parse(&text).is_synced();
                return Some(Found {
                    text,
                    source: Source::Sidecar(p),
                    synced,
                });
            }
        }
    }
    None
}

/// Where foobar2000's lyrics components keep what they found. The last two are
/// for versions that keep everything beside the program.
pub fn foobar_folders() -> Vec<PathBuf> {
    let in_dir = |var: &str, rest: &str| Some(PathBuf::from(std::env::var_os(var)?).join(rest));
    let all = [
        in_dir("APPDATA", "foobar2000-v2/lyrics"),
        in_dir("APPDATA", "foobar2000/lyrics"),
        in_dir("ProgramFiles", "foobar2000/profile/lyrics"),
        in_dir("ProgramFiles(x86)", "foobar2000/profile/lyrics"),
    ];
    all.into_iter().flatten().filter(|d| d.is_dir()).collect()
}

/// Lyrics kept as "Artist - Title.lrc" in a folder of another player.
pub fn find_in_folders(dirs: &[PathBuf], artist: &str, title: &str) -> Option<Found> {
    let artists = [norm(artist), norm(&primary_artist(artist))];
    let titles: Vec<String> = title_candidates(title).iter().map(|t| norm(t)).collect();
    if artists[1].is_empty() || titles.iter().all(String::is_empty) {
        return None;
    }
    let mut best: Option<(bool, usize, PathBuf)> = None;
    let files = dirs.iter().filter_map(|d| std::fs::read_dir(d).ok());
    for p in files.flatten().flatten().map(|e| e.path()) {
        let is = |x: &str| p.extension().is_some_and(|e| e.eq_ignore_ascii_case(x));
        let Some(stem) = p.file_stem().map(|s| s.to_string_lossy()) else {
            continue;
        };
        let Some((by, name)) = stem.split_once(" - ").filter(|_| is("lrc") || is("txt")) else {
            continue;
        };
        if !artists.contains(&norm(by)) && !artists.contains(&norm(&primary_artist(by))) {
            continue;
        }
        // The full title before a shortened one, and timed before plain.
        let Some(k) = titles
            .iter()
            .position(|t| !t.is_empty() && *t == norm(name))
        else {
            continue;
        };
        let this = (is("txt"), k, p);
        if best.as_ref().is_none_or(|b| this < *b) {
            best = Some(this);
        }
    }
    let p = best?.2;
    let text = std::fs::read_to_string(&p).ok()?;
    let synced = super::lrc::parse(&text).is_synced();
    (!text.trim().is_empty()).then_some(Found {
        text,
        source: Source::Sidecar(p),
        synced,
    })
}

pub fn from_embedded(tag_text: Option<&str>) -> Option<Found> {
    let text = tag_text?.trim();
    if text.is_empty() {
        return None;
    }
    let synced = super::lrc::parse(text).is_synced();
    Some(Found {
        text: text.to_string(),
        source: Source::Embedded,
        synced,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_lyrics_of_other_players() {
        let dir = std::env::temp_dir().join(format!("corvio-lyrics-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for (name, text) in [
            ("Some Band - A Song.lrc", "[00:01.00]timed"),
            ("Some Band - A Song.txt", "plain"),
            ("Other Band - A Song.lrc", "[00:01.00]other"),
            ("Some Band - A Song Too.lrc", "[00:01.00]too"),
            ("notes.txt", "x"),
        ] {
            std::fs::write(dir.join(name), text).unwrap();
        }
        let find =
            |a: &str, t: &str| find_in_folders(&[dir.clone()], a, t).map(|f| (f.text, f.synced));
        let timed = Some(("[00:01.00]timed".to_string(), true));
        assert_eq!(find("Some Band", "A Song"), timed);
        assert_eq!(find("some band", "A Song (Remastered)"), timed);
        assert_eq!(find("Third Band", "A Song"), None);
        assert_eq!(find("Some Band", "Song"), None);
        assert_eq!(find("", "A Song"), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn cleans_titles() {
        let c = title_candidates("Are You Lonesome Tonight_ (Remastered)");
        assert!(
            c.contains(&"Are You Lonesome Tonight?".to_string()),
            "{c:?}"
        );
        assert_eq!(c.last().unwrap(), "Are You Lonesome Tonight");

        let c = title_candidates("Fever (Essential Elvis Version)");
        assert!(c.contains(&"Fever".to_string()));

        // A bracket that is part of the real title is kept in an early candidate.
        let c = title_candidates("(There'll Be) Peace In the Valley (For Me)");
        assert_eq!(c[0], "(There'll Be) Peace In the Valley (For Me)");
        assert!(c.contains(&"Peace In the Valley".to_string()));

        let c = title_candidates("Suspicious Minds - Remastered 2004");
        assert!(c.contains(&"Suspicious Minds".to_string()));

        let c = title_candidates("Hound Dog");
        assert_eq!(c, vec!["Hound Dog".to_string()]);
    }

    #[test]
    fn primary_artist_strips_features() {
        assert_eq!(primary_artist("Elvis Presley feat. JXL"), "Elvis Presley");
        assert_eq!(primary_artist("Simon & Garfunkel"), "Simon");
        assert_eq!(primary_artist("Elvis Presley"), "Elvis Presley");
    }

    fn t(title: &str, artist: &str, dur: f64, synced: bool) -> LrclibTrack {
        LrclibTrack {
            track_name: Some(title.into()),
            artist_name: Some(artist.into()),
            album_name: None,
            duration: Some(dur),
            instrumental: false,
            plain_lyrics: Some("words".into()),
            synced_lyrics: synced.then(|| "[00:01.00]words".into()),
        }
    }

    #[test]
    fn ranking_prefers_right_artist_duration_and_sync() {
        let q = Query {
            title: "All Shook Up (Remastered)".into(),
            artist: "Elvis Presley".into(),
            album: None,
            duration: Some(118.8),
        };
        let right = t("All Shook Up", "Elvis Presley", 119.0, true);
        let plain = t("All Shook Up", "Elvis Presley", 119.0, false);
        let cover = t("All Shook Up", "Billy Joel", 119.0, true);
        let live = t("All Shook Up - Live", "Elvis Presley", 75.0, true);
        let other = t("Hound Dog", "Elvis Presley", 119.0, true);
        let r = |x: &LrclibTrack| rank(&q, x);
        assert!(r(&right) > r(&plain));
        assert!(r(&right) > r(&cover));
        assert!(r(&right) > r(&live));
        assert_eq!(r(&other), None);
        assert!(r(&right).unwrap() >= CONFIDENT);
    }

    #[test]
    fn sidecar_lookup() {
        let dir = std::env::temp_dir().join("corvio_sidecar_test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("Lyrics")).unwrap();
        let audio = dir.join("Elvis Presley - Burning Love.flac");
        std::fs::write(
            dir.join("Lyrics").join("Elvis Presley - Burning Love.lrc"),
            "[00:01.00]Lord almighty",
        )
        .unwrap();
        let f = find_sidecar(&audio, "Burning Love").unwrap();
        assert!(f.synced);
        // Fuzzy: differently named .lrc in the folder.
        let audio2 = dir.join("05 - Hound Dog.flac");
        std::fs::write(
            dir.join("hound dog (lyrics).lrc"),
            "[00:01.00]You ain't nothin'",
        )
        .unwrap();
        assert!(find_sidecar(&audio2, "Hound Dog (Remastered)").is_some());
    }
}
