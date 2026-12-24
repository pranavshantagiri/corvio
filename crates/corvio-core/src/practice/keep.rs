//! Recordings kept between sessions: one file for each, written once and
//! never changed, and what the library knows about it.

use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;

use anyhow::{bail, Context, Result};

use super::harmony::Part;

/// What is known of a kept voice. The sound is in the file called this.
#[derive(Clone, Debug, PartialEq)]
pub struct Kept {
    pub file: String,
    pub start: f64,
    pub end: f64,
    pub speed: f64,
    pub key: i32,
    pub shift: f64,
    pub delay: f64,
    pub part: Part,
    pub name: String,
    pub volume: f32,
    pub mute: bool,
}

/// A name no other recording has.
pub fn new_file() -> String {
    use std::sync::atomic::{AtomicU32, Ordering};
    static N: AtomicU32 = AtomicU32::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    let ms = now.map_or(0, |t| t.as_millis());
    let (id, n) = (std::process::id(), N.fetch_add(1, Ordering::Relaxed));
    format!("{ms}-{id}-{n}.wav")
}

const HEAD: usize = 44;

/// Save a voice as it was recorded: 32-bit float, so nothing is cut off. The
/// file has its name only once it is complete and on the disk.
pub fn write(path: &Path, voice: &[f32], sr: u32) -> Result<()> {
    if path.exists() {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let bytes = u32::try_from(voice.len() * 4).context("too long")?;
    let mut out = Vec::with_capacity(HEAD + voice.len() * 4);
    out.extend(b"RIFF");
    out.extend((36 + bytes).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(3u16.to_le_bytes()); // floats
    out.extend(1u16.to_le_bytes());
    out.extend(sr.to_le_bytes());
    out.extend((sr * 4).to_le_bytes());
    out.extend(4u16.to_le_bytes());
    out.extend(32u16.to_le_bytes());
    out.extend(b"data");
    out.extend(bytes.to_le_bytes());
    voice.iter().for_each(|x| out.extend(x.to_le_bytes()));
    let part = path.with_extension("part");
    let mut f = File::create(&part)?;
    f.write_all(&out)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&part, path)?;
    Ok(())
}

/// Read what [`write`] wrote.
pub fn read(path: &Path) -> Result<(Vec<f32>, u32)> {
    let mut x = Vec::new();
    File::open(path)?.read_to_end(&mut x)?;
    let u32_at = |i: usize| u32::from_le_bytes([x[i], x[i + 1], x[i + 2], x[i + 3]]);
    if x.len() < HEAD || &x[..4] != b"RIFF" || &x[36..40] != b"data" || x[20] != 3 {
        bail!("not a recording of Corvio's");
    }
    if u32_at(40) as usize != x.len() - HEAD || !(4000..=768_000).contains(&u32_at(24)) {
        bail!("the recording is damaged");
    }
    let sr = u32_at(24);
    let sample = |b: &[u8]| f32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let tidy = |v: f32| if v.is_finite() { v } else { 0.0 };
    Ok((
        x[HEAD..].chunks_exact(4).map(|b| tidy(sample(b))).collect(),
        sr,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_voice_comes_back_as_it_was() {
        let dir = std::env::temp_dir().join(format!("corvio-keep-{}", std::process::id()));
        let path = dir.join(new_file());
        let voice = [0.0, 1.7, -2.5, 1e-7];
        write(&path, &voice, 48_000).unwrap();
        assert_eq!(read(&path).unwrap(), (voice.to_vec(), 48_000));
        // What is there is never written over.
        write(&path, &[0.5], 8000).unwrap();
        assert_eq!(read(&path).unwrap().0.len(), 4);
        // Cut short, as by a full disk.
        let all = std::fs::read(&path).unwrap();
        std::fs::write(&path, &all[..all.len() - 2]).unwrap();
        assert!(read(&path).is_err());
        std::fs::write(&path, b"RIFF").unwrap();
        assert!(read(&path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
