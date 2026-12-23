//! Microphone diagnostic: lists input devices and records 2 s from the default one.
//! `cargo run -p corvio-core --example mic_check`
use corvio_core::audio::input::Recorder;
use cpal::traits::{DeviceTrait, HostTrait};

fn main() -> anyhow::Result<()> {
    let host = cpal::default_host();
    println!("host: {:?}", host.id());
    for d in host.input_devices()? {
        let cfg = d.default_input_config().map(|c| {
            format!(
                "{} Hz, {} ch, {:?}",
                c.sample_rate().0,
                c.channels(),
                c.sample_format()
            )
        });
        println!("input: {} -> {:?}", d.name().unwrap_or_default(), cfg);
    }
    println!(
        "default: {:?}",
        host.default_input_device().and_then(|d| d.name().ok())
    );
    let mut rec = Recorder::new("")?;
    let mut buf = Vec::new();
    for i in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        rec.drain(&mut buf);
        let peak = buf.iter().fold(0.0f32, |m, x| m.max(x.abs()));
        println!(
            "t={:.1}s samples={} peak={peak:.4}",
            (i + 1) as f32 * 0.2,
            buf.len()
        );
    }
    println!("dropping recorder...");
    drop(rec);
    println!("dropped");
    Ok(())
}
