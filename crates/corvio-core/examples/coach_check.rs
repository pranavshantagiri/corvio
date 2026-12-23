//! Show the coach's word ticks and notes for a song, without the GUI:
//! `cargo run -p corvio-core --example coach_check -- song.wav [song.lrc [voice.wav]]`
//! With a voice, that is what gets scored; otherwise the song's own.
use corvio_core::audio::buffer::AudioBuffer;
use corvio_core::audio::decode::decode_file;
use corvio_core::dsp::karaoke;
use corvio_core::lyrics::{lrc, words};
use corvio_core::practice::coach;

fn main() -> anyhow::Result<()> {
    let mut args = std::env::args().skip(1);
    let song = std::path::PathBuf::from(args.next().expect("song path"));
    let lyrics = args.next().map_or(song.with_extension("lrc"), Into::into);
    let (buf, _) = decode_file(&song)?;
    let guide = karaoke::vocal_guide(&buf);
    let sung = match args.next() {
        Some(p) => decode_file(p.as_ref())?.0,
        None => AudioBuffer::mono(buf.sample_rate, guide.clone()),
    };
    let (user, sr) = (sung.to_mono(), sung.sample_rate);
    let voice = words::listen(&buf);
    let mut l = lrc::parse(&std::fs::read_to_string(lyrics)?);
    l.compute_ends(buf.duration_secs());
    for (line, mut words) in l.lines.iter().zip(coach::find_words(&l.lines, &voice)) {
        coach::add_notes(&mut words, &guide, buf.sample_rate);
        for w in &words {
            let n = w.note.map_or("-".into(), coach::note_name);
            print!("{:.2}-{:.2} {} {n} | ", w.start, w.end, w.text);
        }
        // The song's own voice should pass its own Timing exercise.
        let (a, b) = (line.start.unwrap_or(0.0), line.end.unwrap_or(0.0));
        let at = |t: f64| ((t * sr as f64) as usize).min(user.len());
        let t = coach::score_timing(&words, &user[at(a)..at(b)], sr, 0.0, 1.0);
        println!(
            "timing {:.0} starts {:.0} lengths {:?} offset {:+.2}",
            t.score, t.starts, t.lengths, t.offset
        );
    }
    // Every line against the singing of every other: only the diagonal should
    // pass.
    let all = coach::find_words(&l.lines, &voice);
    for words in &all {
        for line in &l.lines {
            let at = |t: f64| ((t * sr as f64) as usize).min(user.len());
            let (a, b) = (line.start.unwrap_or(0.0), line.end.unwrap_or(0.0));
            let t = coach::score_timing(words, &user[at(a)..at(b)], sr, 0.0, 1.0);
            print!("{:4.0} ({:.0})", t.score, t.offset * 100.0);
        }
        println!();
    }
    Ok(())
}
