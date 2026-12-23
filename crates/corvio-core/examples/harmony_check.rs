//! How well do the harmony parts fit real songs? For every song in a folder:
//! the key, and how strongly the song itself plays the notes of each part.

use corvio_core::audio::decode::decode_file;
use corvio_core::dsp::karaoke;
use corvio_core::lyrics::align::vocal_envelope;
use corvio_core::par;
use corvio_core::practice::harmony::{chroma, part, Key, Part};
use corvio_core::practice::take::{melody, Note};

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let dir = args.next().expect("a folder of songs");
    let most: usize = args.next().map_or(Ok(usize::MAX), |n| n.parse())?;
    let mut files = Vec::new();
    let mut dirs = vec![std::path::PathBuf::from(dir)];
    while let Some(d) = dirs.pop() {
        for p in std::fs::read_dir(d)?.flatten().map(|e| e.path()) {
            match p.is_dir() {
                true => dirs.push(p),
                false => files.push(p),
            }
        }
    }
    files.retain(|p| {
        p.extension()
            .is_some_and(|e| e == "mp3" || e == "wav" || e == "flac")
    });
    files.sort();
    files.truncate(most);
    let mut sums = [0f64; 6];
    let mut n = 0.0;
    let rows = par::jobs(files.len(), |i| {
        let (buf, _) = decode_file(&files[i]).ok()?;
        let guide = karaoke::vocal_guide(&buf);
        let lead = melody(&guide, buf.sample_rate, &vocal_envelope(&buf));
        let c = chroma(&buf);
        let key = Key::find(&c, &lead);
        let secs: f64 = lead.iter().map(|n| n.end - n.start).sum();
        // Average over the notes, by length.
        let mean = |notes: &[Note], f: &dyn Fn(&Note) -> f64| {
            notes.iter().map(|n| f(n) * (n.end - n.start)).sum::<f64>() / secs.max(1e-9)
        };
        let sounds = |n: &Note| {
            let i = ((n.start + n.end) * 5.0) as usize;
            c.get(i).map_or(0.0, |c| c[n.midi.rem_euclid(12) as usize]) as f64
        };
        let scale = |n: &Note| key.has(n.midi) as u8 as f64;
        let above = part(&lead, key, &c, Part::Above);
        let below = part(&lead, key, &c, Part::Below);
        // What a part would be without looking at the chords.
        let plain: Vec<Note> = lead
            .iter()
            .map(|n| Note {
                midi: n.midi + if key.has(n.midi + 4) { 4 } else { 3 },
                ..*n
            })
            .collect();
        Some((
            key,
            [
                mean(&lead, &scale),
                mean(&above, &scale),
                mean(&lead, &sounds),
                mean(&above, &sounds),
                mean(&below, &sounds),
                mean(&plain, &sounds),
            ],
        ))
    });
    for (key, row) in rows.into_iter().flatten() {
        n += 1.0;
        sums.iter_mut().zip(row).for_each(|(s, r)| *s += r);
        if files.len() < 10 {
            println!("{:10} {row:.2?}", key.name());
        }
    }
    let [lead, above, l, a, b, p] = sums.map(|s| s / n * 100.0);
    println!("{n} songs. In the scale: lead {lead:.0}%, part above {above:.0}%");
    println!("How strongly the song plays them: lead {l:.0}%, above {a:.0}%, below {b:.0}%, plain thirds {p:.0}%");
    Ok(())
}
