//! Score a sung recording against a song, without the GUI:
//! `cargo run -p corvio-core --example take_check -- song.wav voice.wav`
//! The voice must start together with the song.
use corvio_core::audio::decode::decode_file;
use corvio_core::dsp::karaoke;
use corvio_core::lyrics::{align, lrc};
use corvio_core::practice::{coach::note_name, take};

fn main() -> anyhow::Result<()> {
    let a: Vec<std::path::PathBuf> = std::env::args().skip(1).map(Into::into).collect();
    let (song, _) = decode_file(&a[0])?;
    let (voice, _) = decode_file(&a[1])?;
    let mut l = lrc::parse(&std::fs::read_to_string(a[0].with_extension("lrc"))?);
    l.compute_ends(song.duration_secs());
    let t0 = std::time::Instant::now();
    let notes = take::melody(
        &karaoke::vocal_guide(&song),
        song.sample_rate,
        &align::vocal_envelope(&song),
    );
    println!("melody: {} notes in {:?}", notes.len(), t0.elapsed());
    for n in &notes {
        print!("{:.2}-{:.2} {} | ", n.start, n.end, note_name(n.midi));
    }
    let t = take::Take {
        voice: std::sync::Arc::new(voice.to_mono()),
        voice_sr: voice.sample_rate,
        start: 0.0,
        end: song.duration_secs(),
        speed: 1.0,
        key: 0,
        shift: 0.0,
    };
    let spans: Vec<_> = l
        .lines
        .iter()
        .map(|x| (x.start.unwrap(), x.end.unwrap()))
        .collect();
    println!();
    for s in t.score(&t.pitch(), &notes, &spans) {
        println!("{:.0} {} | {}", s.score, l.lines[s.line].text, s.advice());
    }
    Ok(())
}
