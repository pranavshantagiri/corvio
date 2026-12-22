//! Cover art: the picture inside the file, or one beside it.

use std::fs::File;
use std::path::Path;

use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, MetadataRevision, StandardVisualKey};
use symphonia::core::probe::Hint;

/// Anything larger is not a cover worth loading.
const MAX_BYTES: u64 = 30_000_000;

/// The encoded picture (JPEG or PNG, usually), undecoded.
pub fn find(song: &Path) -> Option<Vec<u8>> {
    embedded(song).or_else(|| beside(song))
}

fn embedded(song: &Path) -> Option<Vec<u8>> {
    let mss = MediaSourceStream::new(Box::new(File::open(song).ok()?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = song.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut probed = symphonia::default::get_probe()
        .format(
            &hint,
            mss,
            &FormatOptions::default(),
            &MetadataOptions::default(),
        )
        .ok()?;
    let from = |rev: &MetadataRevision| {
        let v = rev.visuals();
        v.iter()
            .find(|v| v.usage == Some(StandardVisualKey::FrontCover))
            .or(v.first())
            .map(|v| v.data.to_vec())
    };
    let outside = probed
        .metadata
        .get()
        .as_ref()
        .and_then(|m| m.current())
        .and_then(from);
    outside.or_else(|| probed.format.metadata().current().and_then(from))
}

fn beside(song: &Path) -> Option<Vec<u8>> {
    let dir = song.parent()?;
    let own = song.file_stem()?.to_string_lossy().to_lowercase();
    let mut best: Option<(usize, std::path::PathBuf)> = None;
    for e in std::fs::read_dir(dir).ok()?.flatten() {
        let p = e.path();
        let ext = p.extension().map(|x| x.to_string_lossy().to_lowercase());
        if !matches!(ext.as_deref(), Some("jpg" | "jpeg" | "png")) {
            continue;
        }
        let name = p.file_stem()?.to_string_lossy().to_lowercase();
        let rank = [own.as_str(), "cover", "folder", "front", "album"]
            .iter()
            .position(|n| *n == name);
        if let Some(rank) = rank {
            if best.as_ref().is_none_or(|b| rank < b.0) {
                best = Some((rank, p));
            }
        }
    }
    let p = best?.1;
    (p.metadata().ok()?.len() <= MAX_BYTES)
        .then(|| std::fs::read(p).ok())
        .flatten()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn picks_the_best_picture_beside_the_song() {
        let dir = std::env::temp_dir().join(format!("corvio-cover-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let song = dir.join("Song.flac");
        std::fs::write(&song, b"not audio").unwrap();
        assert_eq!(find(&song), None);
        std::fs::write(dir.join("holiday.jpg"), b"no").unwrap();
        assert_eq!(find(&song), None);
        std::fs::write(dir.join("Folder.jpg"), b"folder").unwrap();
        assert_eq!(find(&song).unwrap(), b"folder");
        std::fs::write(dir.join("cover.PNG"), b"cover").unwrap();
        assert_eq!(find(&song).unwrap(), b"cover");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
