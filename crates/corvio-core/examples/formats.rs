//! Try to decode every file given on the command line and report the result.
use corvio_core::audio::decode::decode_file;
fn main() {
    for p in std::env::args().skip(1) {
        let t = std::time::Instant::now();
        match decode_file(std::path::Path::new(&p)) {
            Ok((b, _)) => println!(
                "OK    {:<14} {:.2} s, {} Hz, {} ch, decoded in {} ms",
                p.rsplit(['/', '\\']).next().unwrap(),
                b.duration_secs(),
                b.sample_rate,
                b.num_channels(),
                t.elapsed().as_millis()
            ),
            Err(e) => println!("FAIL  {:<14} {e:#}", p.rsplit(['/', '\\']).next().unwrap()),
        }
    }
}
