//! How far are estimated word times from the real ones? The real word times
//! are hidden from the estimator, which sees only when each line starts, as in
//! ordinary synced lyrics.
//!
//! `word_check song.wav` needs an .lrc with word times beside the song.
//! `word_check bench/jamendo` runs the JamendoLyrics songs
//! (`python tools/get_jamendo.py` fetches them).
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use corvio_core::audio::decode::decode_file;
use corvio_core::lyrics::{align, lrc};
use corvio_core::practice::coach;

struct Song {
    group: String,
    audio: PathBuf,
    /// Line start, text, and the true start and end of each word. Words
    /// without a known end repeat their start.
    lines: Vec<(f64, String, Vec<(f64, f64)>)>,
}

struct Word {
    group: String,
    first: bool,
    off: f64,
    length: f64,
}

fn from_lrc(audio: PathBuf) -> anyhow::Result<Song> {
    let l = lrc::parse(&std::fs::read_to_string(audio.with_extension("lrc"))?);
    let lines = l
        .lines
        .iter()
        .filter(|x| !x.words.is_empty())
        .filter_map(|x| {
            let words = x.words.iter().map(|w| (w.start, w.start)).collect();
            Some((x.start?, x.text.clone(), words))
        })
        .collect();
    let group = "demo".into();
    Ok(Song {
        group,
        audio,
        lines,
    })
}

/// Songs of the dataset: a list, a file of lines and a file of words each.
fn jamendo(dir: &Path) -> anyhow::Result<Vec<Song>> {
    let list = std::fs::read_to_string(dir.join("JamendoLyrics.csv"))?;
    let mut out = Vec::new();
    for audio in std::fs::read_dir(dir.join("mp3"))? {
        let audio = audio?.path();
        let name = audio.file_name().unwrap().to_string_lossy().into_owned();
        let group = ["English", "French", "German", "Spanish"]
            .into_iter()
            .find(|g| {
                list.lines()
                    .any(|l| l.contains(&name) && l.contains(&format!(",{g},")))
            })
            .unwrap_or("other");
        let csv = Path::new(&name).with_extension("csv");
        let read =
            |kind: &str| std::fs::read_to_string(dir.join("annotations").join(kind).join(&csv));
        let words = read("words")?;
        let mut words = words.lines().skip(1).map(|l| {
            let mut f = l.split(',').map(|x| x.parse::<f64>().unwrap_or(f64::NAN));
            (f.next().unwrap(), f.next().unwrap(), f.next().unwrap())
        });
        let mut lines = Vec::new();
        for l in read("lines")?.lines().skip(1) {
            let mut f = l.splitn(3, ',');
            let start: f64 = f.next().unwrap().parse()?;
            let text = f.nth(1).unwrap_or("").trim_matches('"').to_string();
            // A line's last word is the one that carries a line end.
            let mut own = Vec::new();
            for (s, e, line_end) in words.by_ref() {
                own.push((s, e));
                if !line_end.is_nan() {
                    break;
                }
            }
            lines.push((start, text, own));
        }
        let group = group.to_string();
        out.push(Song {
            group,
            audio,
            lines,
        });
    }
    Ok(out)
}

/// Returns the words, and how many lines could not be compared.
fn check(song: &Song) -> anyhow::Result<(Vec<Word>, usize)> {
    let (buf, _) = decode_file(&song.audio)?;
    let env = align::vocal_envelope(&buf);
    let blind: String = song
        .lines
        .iter()
        .map(|(s, t, _)| format!("[{:02}:{:06.3}]{t}\n", *s as u64 / 60, s % 60.0))
        .collect();
    let mut blind = lrc::parse(&blind);
    blind.compute_ends(buf.duration_secs());
    let (mut out, mut skipped) = (Vec::new(), 0);
    for (start, text, truth) in &song.lines {
        let ticks = blind
            .lines
            .iter()
            .find(|l| l.text == *text && l.start.is_some_and(|s| (s - start).abs() < 0.02))
            .map(|l| coach::word_ticks(l, &env))
            .unwrap_or_default();
        if ticks.len() != truth.len() {
            skipped += 1;
            continue;
        }
        for (i, (guess, (s, e))) in ticks.iter().zip(truth).enumerate() {
            out.push(Word {
                group: song.group.clone(),
                first: i == 0,
                off: guess.start - s,
                length: e - s,
            });
        }
    }
    Ok((out, skipped))
}

fn report(name: &str, words: &[&Word]) {
    if words.is_empty() {
        return;
    }
    let mut size: Vec<f64> = words.iter().map(|w| w.off.abs()).collect();
    size.sort_by(f64::total_cmp);
    let n = size.len();
    let within = |s: f64| 100 * size.iter().filter(|x| **x <= s).count() / n;
    println!(
        "{name:<22}{n:>6} words  median {:.2} s  mean {:.2} s  90% under {:.2} s  within 0.1 s {:>2}%  within 0.3 s {:>2}%  late {:>2}%",
        size[n / 2],
        size.iter().sum::<f64>() / n as f64,
        size[n * 9 / 10],
        within(0.1),
        within(0.3),
        100 * words.iter().filter(|w| w.off > 0.1).count() / n,
    );
}

fn main() -> anyhow::Result<()> {
    let mut songs = Vec::new();
    for arg in std::env::args().skip(1).map(PathBuf::from) {
        if arg.is_dir() {
            songs.extend(jamendo(&arg)?);
        } else {
            songs.push(from_lrc(arg)?);
        }
    }
    let total = songs.len();
    let (queue, done) = (Mutex::new(songs), Mutex::new((Vec::new(), 0, 0)));
    // Whole songs sit in memory, so only a few at a time.
    std::thread::scope(|s| {
        for _ in 0..6 {
            s.spawn(|| loop {
                let Some(song) = queue.lock().unwrap().pop() else {
                    break;
                };
                let r = check(&song);
                let mut d = done.lock().unwrap();
                match r {
                    Ok((w, skipped)) => {
                        d.0.extend(w);
                        d.1 += skipped;
                    }
                    Err(e) => {
                        eprintln!("{}: {e}", song.audio.display());
                        d.2 += 1;
                    }
                }
            });
        }
    });
    let (words, skipped, failed) = done.into_inner().unwrap();
    // The first word of a line is given by the lyrics, so it is not a guess.
    let guessed: Vec<&Word> = words.iter().filter(|w| !w.first).collect();
    report("all guessed words", &guessed);
    for g in ["English", "French", "German", "Spanish"] {
        let own: Vec<_> = guessed.iter().copied().filter(|w| w.group == g).collect();
        report(g, &own);
    }
    let held: Vec<_> = guessed
        .iter()
        .copied()
        .filter(|w| w.length >= 1.0)
        .collect();
    report("held 1 s or longer", &held);
    let held_any = words.iter().filter(|w| w.length >= 1.0).count();
    println!(
        "{total} songs, {failed} failed, {skipped} lines skipped, {held_any} of {} words held 1 s or longer",
        words.len()
    );
    Ok(())
}
