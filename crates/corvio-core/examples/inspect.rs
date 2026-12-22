//! Headless pipeline check: `cargo run -p corvio-core --example inspect -- song.wav [song.lrc]`
//! Decodes the song, builds the karaoke track and fingerprint, time-stretches
//! it, and scores each lyric line's vocal guide against itself slowed down
//! (a sanity check: a perfect "singer" should score high).

use std::path::PathBuf;
use std::time::Instant;

use corvio_core::audio::decode::decode_file;
use corvio_core::dsp::{fingerprint, karaoke, wsola};
use corvio_core::lyrics::lrc;
use corvio_core::practice::score::score_attempt;

fn main() -> anyhow::Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = PathBuf::from(args.first().expect("usage: inspect <audio> [lyrics.lrc]"));
    let t = Instant::now();
    let (buf, meta) = decode_file(&path)?;
    println!(
        "decoded {:.1}s @ {} Hz, {} ch in {:?} ({meta:?})",
        buf.duration_secs(),
        buf.sample_rate,
        buf.num_channels(),
        t.elapsed()
    );

    let t = Instant::now();
    let (k, ok) = karaoke::make_karaoke(&buf);
    // How much the mid (where the lead vocal sits) drops in karaoke mode.
    let mid_db = |b: &corvio_core::audio::buffer::AudioBuffer| {
        corvio_core::dsp::vad::rms_db(&karaoke::vocal_guide(b))
    };
    println!(
        "vocal-band level: original {:.1} dB, karaoke {:.1} dB",
        mid_db(&buf),
        mid_db(&k)
    );
    println!(
        "karaoke available={ok} centre-ratio={:.2} in {:?}",
        karaoke::centre_ratio(&buf),
        t.elapsed()
    );

    let t = Instant::now();
    let fp = fingerprint::fingerprint(&buf);
    println!("fingerprint {} frames in {:?}", fp.len(), t.elapsed());

    let t = Instant::now();
    let slow = wsola::stretch(&buf, 0.7);
    let rt = buf.duration_secs() / 0.7 / t.elapsed().as_secs_f64();
    println!(
        "WSOLA 0.7x -> {:.1}s in {:?} ({rt:.0}x faster than real time)",
        slow.duration_secs(),
        t.elapsed()
    );

    // Second arg: a .lrc path, or `fetch:<out.lrc>` to download from LRCLIB.
    let lyrics_text = match args.get(1).map(String::as_str) {
        Some(a) if a.starts_with("fetch:") => {
            let (title, artist) = (
                meta.title.clone().unwrap_or_default(),
                meta.artist.clone().unwrap_or_default(),
            );
            let t = Instant::now();
            let found =
                corvio_core::lyrics::lrclib::fetch(&title, &artist, Some(buf.duration_secs()))?;
            match found.as_ref().and_then(|f| f.best_text()) {
                Some(text) => {
                    println!(
                        "LRCLIB: found {} lyrics for {artist} - {title} in {:?}",
                        if found.as_ref().unwrap().synced_lyrics.is_some() {
                            "synced"
                        } else {
                            "plain"
                        },
                        t.elapsed()
                    );
                    std::fs::write(&a[6..], text)?;
                    Some(text.to_string())
                }
                None => {
                    println!("LRCLIB: nothing found for {artist} - {title}");
                    None
                }
            }
        }
        Some(p) => std::fs::read_to_string(p).ok(),
        None => std::fs::read_to_string(path.with_extension("lrc")).ok(),
    };
    if let Some(text) = lyrics_text {
        let mut lyrics = lrc::parse(&text);
        lyrics.compute_ends(buf.duration_secs());
        let guide = karaoke::vocal_guide(&buf);
        let guide_slow = wsola::stretch(
            &corvio_core::audio::buffer::AudioBuffer::mono(buf.sample_rate, guide.clone()),
            0.8,
        );
        for (i, l) in lyrics.lines.iter().enumerate() {
            let Some((s, e)) = lyrics.span(i) else {
                continue;
            };
            let (a, b) = (buf.secs_to_frame(s), buf.secs_to_frame(e));
            let (sa, sb) = (
                (a as f64 / 0.8) as usize,
                ((b as f64 / 0.8) as usize).min(guide_slow.len()),
            );
            let t = Instant::now();
            let sc = score_attempt(
                &guide[a..b],
                buf.sample_rate,
                &guide_slow.channels[0][sa..sb],
                buf.sample_rate,
            );
            println!(
                "line {:>2} {:<28} self-score {:>5.1} (melody {:.0}, coverage {:.0}) in {:?}",
                i + 1,
                l.text,
                sc.total,
                sc.pitch,
                sc.coverage,
                t.elapsed()
            );
        }
    }
    Ok(())
}
