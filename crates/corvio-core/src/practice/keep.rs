//! Recordings kept between sessions: one file for each, written once and
//! never changed, and what the library knows about it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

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
    patiently(|| std::fs::rename(&part, path))?;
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

/// What must be known to use a recording that was cut off by a crash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub song: i64,
    pub sr: u32,
    pub key: i32,
    pub part: Part,
    pub start: f64,
    pub speed: f64,
    pub delay: f64,
    pub shift: f64,
}

const CUT: &[u8; 8] = b"CorvioC1";
const CUT_HEAD: usize = 64;

/// A recording on its way to the disk. It is deleted once the finished voice
/// is saved, so one that is found later was cut off.
pub struct CutFile {
    file: File,
    pub path: PathBuf,
    /// Not written yet.
    wait: Vec<u8>,
    written: usize,
}

impl CutFile {
    pub fn create(dir: &Path, c: &Cut) -> Result<Self> {
        std::fs::create_dir_all(dir)?;
        let path = dir.join(new_file()).with_extension("cut");
        let mut new = std::fs::OpenOptions::new();
        new.write(true).create_new(true);
        // Nobody else can open it while it is being written.
        #[cfg(windows)]
        std::os::windows::fs::OpenOptionsExt::share_mode(&mut new, 0);
        let mut file = new.open(&path)?;
        let mut head = Vec::with_capacity(CUT_HEAD);
        head.extend(CUT);
        head.extend(c.shift.to_le_bytes());
        head.extend(c.song.to_le_bytes());
        head.extend(c.sr.to_le_bytes());
        head.extend(c.key.to_le_bytes());
        head.extend((c.part as u32).to_le_bytes());
        head.extend(0u32.to_le_bytes());
        head.extend(c.start.to_le_bytes());
        head.extend(c.speed.to_le_bytes());
        head.extend(c.delay.to_le_bytes());
        file.write_all(&head)?;
        Ok(Self {
            file,
            path,
            wait: Vec::new(),
            written: 0,
        })
    }

    /// Add samples. `shift` is the best guess so far.
    pub fn push(&mut self, x: &[f32], shift: f64) -> Result<()> {
        x.iter().for_each(|x| self.wait.extend(x.to_le_bytes()));
        // Four times a second or so.
        if self.wait.len() < 40_000 {
            return Ok(());
        }
        self.file.write_all(&self.wait)?;
        self.file.seek(SeekFrom::Start(CUT.len() as u64))?;
        self.file.write_all(&shift.to_le_bytes())?;
        self.file.seek(SeekFrom::End(0))?;
        // Against a power cut as well, but not as often.
        self.written += self.wait.len();
        if self.written > 1_000_000 {
            self.written = 0;
            self.file.sync_data()?;
        }
        self.wait.clear();
        Ok(())
    }
}

/// Virus scanners hold a new file for a moment, so try for half a second.
fn patiently<T>(what: impl Fn() -> std::io::Result<T>) -> std::io::Result<T> {
    for _ in 0..10 {
        match what() {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => {}
            done => return done,
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    what()
}

/// Delete a file that is no longer needed. One left behind would be taken for
/// a recording that was cut off.
pub fn remove(path: &Path) {
    let _ = patiently(|| std::fs::remove_file(path));
}

/// Which song a recording that was cut off is of.
pub fn cut_song(path: &Path) -> Result<i64> {
    let mut x = [0; 24];
    patiently(|| File::open(path))?.read_exact(&mut x)?;
    if &x[..8] != CUT {
        bail!("not a recording of Corvio's");
    }
    Ok(i64::from_le_bytes(x[16..].try_into()?))
}

/// Read a recording that was cut off. Fails while it is still being made.
pub fn read_cut(path: &Path) -> Result<(Cut, Vec<f32>)> {
    let mut x = Vec::new();
    patiently(|| File::open(path))?.read_to_end(&mut x)?;
    if x.len() < CUT_HEAD || &x[..8] != CUT {
        bail!("not a recording of Corvio's");
    }
    let eight = |i: usize| <[u8; 8]>::try_from(&x[i..i + 8]).unwrap();
    let four = |i: usize| <[u8; 4]>::try_from(&x[i..i + 4]).unwrap();
    let c = Cut {
        shift: f64::from_le_bytes(eight(8)),
        song: i64::from_le_bytes(eight(16)),
        sr: u32::from_le_bytes(four(24)),
        key: i32::from_le_bytes(four(28)),
        part: match u32::from_le_bytes(four(32)) {
            1 => Part::Above,
            2 => Part::Below,
            _ => Part::Lead,
        },
        start: f64::from_le_bytes(eight(40)),
        speed: f64::from_le_bytes(eight(48)),
        delay: f64::from_le_bytes(eight(56)),
    };
    let sane = [c.shift, c.start, c.delay].iter().all(|v| v.is_finite());
    if !sane || !(0.1..=4.0).contains(&c.speed) || !(4000..=768_000).contains(&c.sr) {
        bail!("the recording is damaged");
    }
    let samples = x[CUT_HEAD..].chunks_exact(4);
    let samples = samples.map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let tidy = |v: f32| if v.is_finite() { v } else { 0.0 };
    Ok((c, samples.map(tidy).collect()))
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

    #[test]
    fn a_cut_off_recording_can_be_read() {
        let dir = std::env::temp_dir().join(format!("corvio-cut-{}", std::process::id()));
        let mut c = Cut {
            song: 42,
            sr: 48_000,
            key: -3,
            part: Part::Below,
            start: 12.5,
            speed: 0.8,
            delay: 0.03,
            shift: 0.0,
        };
        let mut f = CutFile::create(&dir, &c).unwrap();
        for i in 0..25 {
            f.push(&[i as f32; 1000], 0.1 + i as f64 / 100.0).unwrap();
        }
        #[cfg(windows)]
        assert!(read_cut(&f.path).is_err(), "it is still being recorded");
        let path = f.path.clone();
        drop(f);
        let (back, x) = read_cut(&path).unwrap();
        c.shift = back.shift;
        assert_eq!(back, c);
        assert!((0.1..0.4).contains(&back.shift));
        // What waited to be written is lost, but no more.
        assert_eq!((x.len(), x[0], x[19_999]), (20_000, 0.0, 19.0));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
