//! Measure automatic-lyrics hit rate over a folder:
//! `cargo run --release -p corvio-core --example lyrics_batch -- <folder>`
use corvio_core::audio::decode::read_meta;
use corvio_core::lyrics::auto::{find_online, find_sidecar, from_embedded, Query};

fn main() -> anyhow::Result<()> {
    let dir = std::env::args().nth(1).expect("folder");
    let mut files: Vec<_> = std::fs::read_dir(&dir)?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|x| {
                ["flac", "mp3", "m4a", "ogg", "wav"]
                    .contains(&x.to_string_lossy().to_lowercase().as_str())
            })
        })
        .collect();
    files.sort();
    let (mut synced, mut plain, mut instr, mut none) = (0, 0, 0, 0);
    for f in &files {
        let (meta, dur) = read_meta(f)?;
        let stem = f.file_stem().unwrap().to_string_lossy().to_string();
        let title = meta.title.clone().unwrap_or_else(|| stem.clone());
        let artist = meta.artist.clone().unwrap_or_default();
        let local = from_embedded(meta.lyrics.as_deref()).or_else(|| find_sidecar(f, &title));
        let (kind, how) = if let Some(l) = local {
            (
                if l.synced { "synced" } else { "plain" },
                l.source.to_string(),
            )
        } else {
            let q = Query {
                title: title.clone(),
                artist,
                album: meta.album.clone(),
                duration: dur,
            };
            match find_online(&q) {
                Ok(Some(m)) if m.track.instrumental => {
                    ("instr", "LRCLIB: instrumental".to_string())
                }
                Ok(Some(m)) => (
                    if m.track.is_synced() {
                        "synced"
                    } else {
                        "plain"
                    },
                    format!(
                        "LRCLIB \"{}\" score {:.0} ({:+.1}s)",
                        m.track.track_name.clone().unwrap_or_default(),
                        m.score,
                        m.track.duration.unwrap_or(0.0) - dur.unwrap_or(0.0)
                    ),
                ),
                Ok(None) => ("none", String::new()),
                Err(e) => ("none", format!("error: {e:#}")),
            }
        };
        match kind {
            "synced" => synced += 1,
            "plain" => plain += 1,
            "instr" => instr += 1,
            _ => none += 1,
        }
        println!("{kind:<6} {title:<55} {how}");
    }
    println!(
        "\n{} files: {synced} synced, {plain} plain only, {instr} instrumental, {none} not found",
        files.len()
    );
    Ok(())
}
