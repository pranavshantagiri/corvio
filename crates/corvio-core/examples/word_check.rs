//! How far are estimated word times from the real ones? Needs an .lrc with
//! word times beside the song; they are hidden from the estimator.
//! `cargo run -p corvio-core --example word_check -- song.wav`
use corvio_core::audio::decode::decode_file;
use corvio_core::lyrics::{align, lrc};
use corvio_core::practice::coach;

fn main() -> anyhow::Result<()> {
    let mut all = Vec::new();
    for song in std::env::args().skip(1).map(std::path::PathBuf::from) {
        let (buf, _) = decode_file(&song)?;
        let env = align::vocal_envelope(&buf);
        let mut l = lrc::parse(&std::fs::read_to_string(song.with_extension("lrc"))?);
        l.compute_ends(buf.duration_secs());
        for line in l.lines.iter().filter(|x| !x.words.is_empty()) {
            let mut blind = line.clone();
            blind.words.clear();
            for (guess, truth) in coach::word_ticks(&blind, &env).iter().zip(&line.words) {
                let off = guess.start - truth.start;
                print!("{} {off:+.2}  ", truth.text.trim());
                all.push(off);
            }
            println!();
        }
    }
    let mut size: Vec<f64> = all.iter().map(|x| x.abs()).collect();
    size.sort_by(f64::total_cmp);
    let n = size.len().max(1);
    let within = |s: f64| 100 * size.iter().filter(|x| **x <= s).count() / n;
    println!(
        "{n} words: median error {:.2} s, mean {:.2} s, {}% within 0.1 s, {}% within 0.3 s",
        size.get(n / 2).unwrap_or(&0.0),
        size.iter().sum::<f64>() / n as f64,
        within(0.1),
        within(0.3)
    );
    Ok(())
}
