//! Lists the sound devices Corvio can see, and plays silence for a moment
//! through the one named, or the default. `cargo run -p corvio-core --example devices -- "name"`
use corvio_core::audio::{devices, engine::Engine};

fn main() {
    let n = devices::names();
    println!("outputs {:#?}\nmicrophones {:#?}", n.outputs, n.inputs);
    let name = std::env::args().nth(1).unwrap_or_default();
    match Engine::new(&name) {
        Ok(e) => println!("playing on {:?} at {} Hz", e.device, e.device_rate()),
        Err(e) => println!("no output: {e:#}"),
    }
}
