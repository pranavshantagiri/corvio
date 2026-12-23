//! How far are estimated word times from the real ones? The real word times
//! are hidden from the estimator, which sees only when each line starts, as in
//! ordinary synced lyrics.
//!
//! `word_check song.wav` needs an .lrc with word times beside the song.
//! `word_check bench/jamendo` runs the JamendoLyrics songs
//! (`python tools/get_jamendo.py` fetches them).
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use corvio_core::audio::decode::decode_file;
use corvio_core::lyrics::words::{self, Placed, Tuning, Voice};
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
    sure: f32,
    group: String,
    song: String,
    first: bool,
    off: f64,
    off_end: f64,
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
        if audio.extension().is_none_or(|e| e != "mp3") {
            continue;
        }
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

/// Lyrics from the internet are rarely exact: move line `i` by up to `most`.
fn wobble(i: usize, most: f64) -> f64 {
    most * ((i as f64 * 0.618_034).fract() * 2.0 - 1.0)
}

struct Heard {
    song: Song,
    voice: Voice,
    env: Vec<f32>,
    secs: f64,
}

/// Reading 79 songs takes half a minute, so what was heard is kept beside
/// them. `--fresh` hears them again; use it after changing `words::listen`.
fn hear(song: Song, fresh: bool) -> anyhow::Result<Heard> {
    let kept = song.audio.with_extension("heard");
    if let Some((voice, env, secs)) = (!fresh).then(|| recall(&kept)).flatten() {
        return Ok(Heard {
            song,
            voice,
            env,
            secs,
        });
    }
    let (buf, _) = decode_file(&song.audio)?;
    let h = Heard {
        voice: words::listen(&buf),
        env: align::vocal_envelope(&buf),
        secs: buf.duration_secs(),
        song,
    };
    if h.song.group != "demo" {
        let v = &h.voice;
        let sizes = [v.frames.len() as f32, h.env.len() as f32, h.secs as f32];
        let all = sizes.iter().chain(v.frames.iter().flatten());
        let all = all.chain(&v.onset).chain(&v.loud).chain(&h.env);
        std::fs::write(kept, all.flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>())?;
    }
    Ok(h)
}

fn recall(file: &Path) -> Option<(Voice, Vec<f32>, f64)> {
    let bytes = std::fs::read(file).ok()?;
    let x: Vec<f32> = bytes
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes(b.try_into().unwrap()))
        .collect();
    let (n, m) = (*x.first()? as usize, *x.get(1)? as usize);
    if x.len() != 3 + n * (words::DIM + 2) + m {
        return None;
    }
    let (frames, rest) = x[3..].split_at(n * words::DIM);
    let voice = Voice {
        frames: frames
            .chunks_exact(words::DIM)
            .map(|f| f.try_into().unwrap())
            .collect(),
        onset: rest[..n].to_vec(),
        loud: rest[n..2 * n].to_vec(),
    };
    Some((voice, rest[2 * n..].to_vec(), x[2] as f64))
}

/// Returns the words, and how many lines could not be compared.
fn check(h: &Heard, tune: Option<&Tuning>, jitter: f64) -> (Vec<Word>, usize) {
    let blind: String = h
        .song
        .lines
        .iter()
        .map(|(s, t, _)| format!("[{:02}:{:06.3}]{t}\n", *s as u64 / 60, s % 60.0))
        .collect();
    let mut blind = lrc::parse(&blind);
    blind.compute_ends(h.secs);
    let guesses: Vec<Vec<Placed>> = match tune {
        None => blind
            .lines
            .iter()
            .map(|l| {
                let t = coach::word_ticks(l, &h.env);
                t.iter()
                    .map(|w| Placed {
                        start: w.start,
                        end: w.end,
                        sure: 1.0,
                    })
                    .collect()
            })
            .collect(),
        Some(t) => {
            let lines: Vec<words::Line> = blind
                .lines
                .iter()
                .enumerate()
                .map(|(i, l)| words::Line {
                    start: (l.start.unwrap_or(0.0) + wobble(i, jitter)).max(0.0),
                    end: l.end.unwrap_or(0.0) + wobble(i + 1, jitter),
                    words: coach::pieces(&l.text),
                })
                .collect();
            words::find(&lines, &h.voice, t)
        }
    };
    let (mut out, mut skipped) = (Vec::new(), 0);
    for (start, text, truth) in &h.song.lines {
        let found = blind
            .lines
            .iter()
            .position(|l| l.text == *text && l.start.is_some_and(|s| (s - start).abs() < 0.02))
            .map(|i| guesses[i].as_slice())
            .unwrap_or_default();
        if found.len() != truth.len() {
            skipped += 1;
            continue;
        }
        for (i, (guess, (s, e))) in found.iter().zip(truth).enumerate() {
            out.push(Word {
                group: h.song.group.clone(),
                song: h.song.audio.file_stem().unwrap().to_string_lossy().into(),
                first: i == 0,
                sure: guess.sure,
                off: guess.start - s,
                off_end: guess.end - e,
                length: e - s,
            });
        }
    }
    (out, skipped)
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

/// The way papers report it: every song counts the same, however many words
/// it has. The range holds the true average 95 times in 100, judged by drawing
/// songs again at random.
fn by_song(name: &str, words: &[&Word]) {
    let mut songs: HashMap<&str, Vec<f64>> = HashMap::new();
    for w in words {
        songs.entry(&w.song).or_default().push(w.off.abs());
    }
    let mut songs: Vec<(&str, Vec<f64>)> = songs.into_iter().collect();
    songs.sort_by_key(|s| s.0);
    let n = songs.len();
    let part = |e: &[f64], f: &dyn Fn(f64) -> f64| e.iter().map(|x| f(*x)).sum::<f64>();
    let averages = |f: &dyn Fn(f64) -> f64| -> (f64, f64, f64) {
        let own: Vec<f64> = songs
            .iter()
            .map(|(_, e)| part(e, f) / e.len() as f64)
            .collect();
        let mut seed = 1u64;
        let mut drawn: Vec<f64> = (0..2000)
            .map(|_| {
                let pick = (0..n).map(|_| {
                    seed ^= seed << 13;
                    seed ^= seed >> 7;
                    seed ^= seed << 17;
                    own[(seed % n as u64) as usize]
                });
                pick.sum::<f64>() / n as f64
            })
            .collect();
        drawn.sort_by(f64::total_cmp);
        (own.iter().sum::<f64>() / n as f64, drawn[50], drawn[1949])
    };
    if n == 0 {
        return;
    }
    let (e, e0, e1) = averages(&|x| x);
    let (p, p0, p1) = averages(&|x| if x <= 0.3 { 100.0 } else { 0.0 });
    println!("{name:<22}{n:>6} songs  mean {e:.2} s ({e0:.2} to {e1:.2})  within 0.3 s {p:.0}% ({p0:.0} to {p1:.0})");
}

/// Do `f` to every item on all but two of the processor's threads.
fn spread<T: Send, R: Send>(items: Vec<T>, threads: usize, f: impl Fn(T) -> R + Sync) -> Vec<R> {
    let (queue, done) = (Mutex::new(items), Mutex::new(Vec::new()));
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| loop {
                let Some(x) = queue.lock().unwrap().pop() else {
                    break;
                };
                let r = f(x);
                done.lock().unwrap().push(r);
            });
        }
    });
    done.into_inner().unwrap()
}

/// One number to make small: typical and average error, and misses.
fn cost(w: &[&Word]) -> f64 {
    let mut e: Vec<f64> = w.iter().map(|w| w.off.abs()).collect();
    e.sort_by(f64::total_cmp);
    let n = e.len().max(1) as f64;
    let mean = e.iter().map(|x| x.min(3.0)).sum::<f64>() / n;
    let miss = e.iter().filter(|x| **x > 0.3).count() as f64 / n;
    e.get(e.len() / 2).copied().unwrap_or(9.0) + 0.5 * mean + miss
}

fn fields(t: &mut Tuning) -> Vec<(&'static str, &mut f32)> {
    vec![
        ("rounds", &mut t.rounds),
        ("sound", &mut t.sound),
        ("onset", &mut t.onset),
        ("vowel_onset", &mut t.vowel_onset),
        ("hold_c", &mut t.hold_c),
        ("hold_v", &mut t.hold_v),
        ("hold_gap", &mut t.hold_gap),
        ("gap", &mut t.gap),
        ("skip", &mut t.skip),
        ("prior", &mut t.prior),
        ("loud", &mut t.loud),
        ("syllable", &mut t.syllable),
        ("own", &mut t.own),
        ("own_rounds", &mut t.own_rounds),
        ("gaps", &mut t.gaps),
        ("late", &mut t.late),
        ("starts", &mut t.starts),
        ("vote", &mut t.vote),
        ("early", &mut t.early),
        ("drop", &mut t.drop),
    ]
}

fn main() -> anyhow::Result<()> {
    let mut songs = Vec::new();
    let mut tune = Tuning::default();
    let (mut old, mut fresh, mut each, mut search) = (false, false, false, 0u64);
    let mut jitter = 0.0;
    let mut tries: Vec<Vec<(String, f32)>> = Vec::new();
    for arg in std::env::args().skip(1) {
        if arg == "--old" {
            old = true;
        } else if arg == "--each" {
            each = true;
        } else if let Some(s) = arg.strip_prefix("--jitter=") {
            jitter = s.parse()?;
        } else if arg == "--fresh" {
            fresh = true;
        } else if let Some(s) = arg.strip_prefix("--search=") {
            search = s.parse()?;
        } else if let Some(list) = arg.strip_prefix("try=") {
            for one in list.split(',') {
                let set = one.split('+').filter_map(|x| x.split_once(':'));
                let set = set.map(|(k, v)| Ok((k.to_string(), v.parse()?)));
                tries.push(set.collect::<anyhow::Result<_>>()?);
            }
        } else if let Some(n) = arg.strip_prefix("lines=") {
            // Only the start of each song: how little is enough?
            let n: usize = n.parse()?;
            songs
                .iter_mut()
                .for_each(|s: &mut Song| s.lines.truncate(n));
        } else if let Some((k, v)) = arg.split_once('=') {
            let v = v.parse()?;
            for (name, x) in fields(&mut tune) {
                if name == k {
                    *x = v;
                }
            }
        } else if Path::new(&arg).is_dir() {
            songs.extend(jamendo(Path::new(&arg))?);
        } else {
            songs.push(from_lrc(arg.into())?);
        }
    }
    let total = songs.len();
    let threads = std::thread::available_parallelism()?.get();
    // Whole songs sit in memory while they are read, so only a few at a time.
    let heard: Vec<Heard> = spread(songs, (threads / 2).clamp(1, 8), |s| {
        let name = s.audio.display().to_string();
        hear(s, fresh).map_err(|e| eprintln!("{name}: {e}")).ok()
    })
    .into_iter()
    .flatten()
    .collect();
    let threads = threads.saturating_sub(2).max(1);
    let run = |t: Option<&Tuning>, blind: bool| {
        let mut words = Vec::new();
        let mut skipped = 0;
        let part = heard.iter().filter(|h| !blind || h.song.group != "English");
        for (w, s) in spread(part.collect(), threads, |h| check(h, t, jitter)) {
            words.extend(w);
            skipped += s;
        }
        (words, skipped)
    };

    // Try random changes for `search` seconds, judged without the English.
    if search > 0 {
        let began = std::time::Instant::now();
        let score = |t: &Tuning| {
            let (w, _) = run(Some(t), true);
            let own: Vec<_> = w.iter().filter(|w| !w.first).collect();
            cost(&own)
        };
        let mut best = score(&tune);
        println!("start {best:.4}");
        let mut seed = 0x9E37_79B9_7F4A_7C15u64 ^ began.elapsed().subsec_nanos() as u64;
        let mut random = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed >> 11) as f32 / (1u64 << 53) as f32
        };
        while began.elapsed().as_secs() < search {
            let mut t = tune.clone();
            for (name, x) in fields(&mut t) {
                if !name.ends_with("rounds")
                    && name != "gaps"
                    && name != "starts"
                    && name != "vote"
                    && name != "early"
                    && random() < 0.3
                {
                    *x *= (1.6 * (random() - 0.5)).exp();
                }
            }
            let c = score(&t);
            if c < best {
                (best, tune) = (c, t);
                println!("{best:.4} {tune:?}");
            }
        }
    }

    // Several settings to compare in one go: `try=own:0,own:200`.
    for t in &tries {
        let mut own = tune.clone();
        for (k, v) in t {
            for (name, x) in fields(&mut own) {
                if name == k {
                    *x = *v;
                }
            }
        }
        let began = std::time::Instant::now();
        let (w, _) = run(Some(&own), true);
        let w: Vec<_> = w.iter().filter(|w| !w.first).collect();
        let t: Vec<_> = t.iter().map(|(k, v)| format!("{k}={v}")).collect();
        println!(
            "{:.4}  {:.1} s  {}",
            cost(&w),
            began.elapsed().as_secs_f32(),
            t.join(" ")
        );
    }
    let (words, skipped) = run((!old).then_some(&tune), false);
    // The first word of a line is given by the lyrics, so it is not a guess.
    let guessed: Vec<&Word> = words.iter().filter(|w| !w.first).collect();
    report("all guessed words", &guessed);
    for g in ["English", "French", "German", "Spanish"] {
        let own: Vec<_> = guessed.iter().copied().filter(|w| w.group == g).collect();
        report(g, &own);
    }
    by_song("by song, guessed", &guessed);
    by_song("by song, every word", &words.iter().collect::<Vec<_>>());
    if each {
        let mut names: Vec<_> = guessed.iter().map(|w| (&w.group, &w.song)).collect();
        names.sort();
        names.dedup();
        for (g, n) in names {
            let own: Vec<_> = guessed.iter().copied().filter(|w| w.song == *n).collect();
            report(&format!("{g:.2} {n:.18}"), &own);
        }
    }
    let long = |w: &&Word| w.length >= 1.0;
    let held: Vec<_> = guessed.iter().copied().filter(long).collect();
    report("held 1 s or longer", &held);
    // Does the finder know when it is wrong?
    for (name, lo, hi) in [
        ("sure", 0.99, 2.0),
        ("half sure", 0.01, 0.99),
        ("not sure", -1.0, 0.01),
    ] {
        let own = guessed.iter().copied();
        let own: Vec<_> = own.filter(|w| (lo..hi).contains(&w.sure)).collect();
        report(name, &own);
    }
    let firsts: Vec<_> = words.iter().filter(|w| w.first).collect();
    report("first words", &firsts);
    let mut ends: Vec<f64> = words.iter().filter(long).map(|w| w.off_end.abs()).collect();
    ends.sort_by(f64::total_cmp);
    if !ends.is_empty() {
        let early = words.iter().filter(long).filter(|w| w.off_end < -0.1);
        println!(
            "letting go of those    median {:.2} s  too early {}%",
            ends[ends.len() / 2],
            100 * early.count() / ends.len()
        );
    }
    println!(
        "{total} songs, {} failed, {skipped} lines skipped, {} words",
        total - heard.len(),
        words.len()
    );
    Ok(())
}
