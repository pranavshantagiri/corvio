//! Show the coach's word ticks and notes for a song, without the GUI:
//! `cargo run -p corvio-core --example coach_check -- song.wav [song.lrc]`
use corvio_core::audio::decode::decode_file;
use corvio_core::dsp::karaoke;
use corvio_core::lyrics::{align, lrc};
use corvio_core::practice::coach;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let song = std::path::PathBuf::from(args.next().expect("song path"));
    let lyrics = args.next().map_or(song.with_extension("lrc"), Into::into);
    let (buf, _) = decode_file(&song)?;
    let guide = karaoke::vocal_guide(&buf);
    let env = align::vocal_envelope(&buf);
    let mut l = lrc::parse(&std::fs::read_to_string(lyrics)?);
    l.compute_ends(buf.duration_secs());
    for line in &l.lines {
        let mut words = coach::word_ticks(line, &env);
        coach::add_notes(&mut words, &guide, buf.sample_rate);
        for w in &words {
            let n = w.note.map_or("-".into(), coach::note_name);
            print!("{:.2} {} {n} | ", w.start, w.text);
        }
        // The song's own voice should pass its own rhythm test.
        let (a, b) = (line.start.unwrap_or(0.0), line.end.unwrap_or(0.0));
        let sr = buf.sample_rate as f64;
        let voice = &guide[(a * sr) as usize..((b * sr) as usize).min(guide.len())];
        let t = coach::score_timing(&words, voice, buf.sample_rate, 0.0, 1.0);
        println!("rhythm {:.0} offset {:+.2}", t.score, t.offset);
    }
    Ok(())
}
