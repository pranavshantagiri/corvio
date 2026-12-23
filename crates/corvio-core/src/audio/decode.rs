//! Decode audio files. Symphonia (pure Rust, built in) handles MP3, MP2, FLAC,
//! WAV, AIFF, CAF, Ogg Vorbis, AAC and ALAC (in M4A/MP4/MKA). Anything else
//! (Opus, WMA, WavPack, APE, AC3, DSD, ...) is handed to FFmpeg if it is
//! installed; see `external`.

use std::fs::File;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{DecoderOptions, CODEC_TYPE_NULL};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::FormatOptions;
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, StandardTagKey};
use symphonia::core::probe::Hint;

use super::buffer::AudioBuffer;

/// Tags read from the file, used for lyric lookup and the library.
#[derive(Debug, Clone, Default)]
pub struct TrackMeta {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    /// Place on the album: 1000 for each disc, plus the track.
    pub number: i64,
    /// Lyrics embedded in the tags (ID3 USLT, Vorbis LYRICS/UNSYNCEDLYRICS,
    /// MP4 ©lyr). May be LRC-formatted.
    pub lyrics: Option<String>,
    /// Seconds of silence, added by the encoder, that were left out at the
    /// start and at the end.
    pub cut: (f64, f64),
}

/// Encoders add silence at both ends and note how much. Without it, the songs
/// of an album follow each other without a gap.
fn cut_silence() -> FormatOptions {
    FormatOptions {
        enable_gapless: true,
        ..Default::default()
    }
}

/// "Artist - Title.mp3" to ("Artist", "Title") when tags are missing.
pub fn guess_from_filename(path: &Path) -> (String, String) {
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string();
    match stem.split_once(" - ") {
        Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
        None => (String::new(), stem),
    }
}

/// Tags and duration only, without decoding audio (milliseconds per file).
pub fn read_meta(path: &Path) -> Result<(TrackMeta, Option<f64>)> {
    read_meta_native(path).or_else(|e| super::external::read_meta(path).map_err(|_| e))
}

fn read_meta_native(path: &Path) -> Result<(TrackMeta, Option<f64>)> {
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }
    let mut probed = symphonia::default::get_probe()
        .format(&hint, mss, &cut_silence(), &MetadataOptions::default())
        .context("unsupported or corrupt audio file")?;
    let mut meta = TrackMeta::default();
    if let Some(rev) = probed.metadata.get().as_ref().and_then(|m| m.current()) {
        apply_tags(&mut meta, rev);
    }
    if let Some(rev) = probed.format.metadata().current() {
        apply_tags(&mut meta, rev);
    }
    let duration = probed.format.default_track().and_then(|t| {
        let p = &t.codec_params;
        Some(p.n_frames? as f64 / p.sample_rate? as f64)
    });
    Ok((meta, duration))
}

/// "3/12" is 3.
fn first_number(s: &str) -> i64 {
    let s = s.trim();
    let end = s.find(|c: char| !c.is_ascii_digit()).unwrap_or(s.len());
    s[..end].parse().unwrap_or(0).min(999)
}

fn apply_tags(meta: &mut TrackMeta, rev: &symphonia::core::meta::MetadataRevision) {
    for tag in rev.tags() {
        match tag.std_key {
            Some(StandardTagKey::TrackTitle) => meta.title = Some(tag.value.to_string()),
            Some(StandardTagKey::Artist) => meta.artist = Some(tag.value.to_string()),
            Some(StandardTagKey::Album) => meta.album = Some(tag.value.to_string()),
            Some(StandardTagKey::AlbumArtist) => meta.album_artist = Some(tag.value.to_string()),
            Some(StandardTagKey::TrackNumber) => {
                meta.number = meta.number / 1000 * 1000 + first_number(&tag.value.to_string());
            }
            Some(StandardTagKey::DiscNumber) => {
                let disc = first_number(&tag.value.to_string());
                meta.number = disc * 1000 + meta.number % 1000;
            }
            Some(StandardTagKey::Lyrics) => meta.lyrics = Some(tag.value.to_string()),
            _ => {
                let k = tag.key.to_ascii_uppercase();
                if meta.lyrics.is_none()
                    && (k.contains("LYRICS") || k == "USLT" || k == "\u{a9}LYR")
                {
                    meta.lyrics = Some(tag.value.to_string());
                }
            }
        }
    }
}

pub fn decode_file(path: &Path) -> Result<(AudioBuffer, TrackMeta)> {
    let (sample_rate, channels, meta) = match decode_native(path) {
        Ok(r) => r,
        Err(native_err) => match super::external::decode(path) {
            Ok(r) => r,
            Err(ext_err) if super::external::available() => {
                return Err(native_err.context(format!("FFmpeg could not decode it either: {ext_err:#}")))
            }
            Err(_) => {
                return Err(native_err.context(
                    "this format needs FFmpeg (install it, e.g. `winget install ffmpeg`, and reopen the file)",
                ))
            }
        },
    };
    finish(sample_rate, channels, meta)
}

type Decoded = (u32, Vec<Vec<f32>>, TrackMeta);

fn decode_native(path: &Path) -> Result<Decoded> {
    let file = File::open(path).with_context(|| format!("opening {}", path.display()))?;
    let mss = MediaSourceStream::new(Box::new(file), Default::default());

    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
        hint.with_extension(ext);
    }

    let mut probed = symphonia::default::get_probe()
        .format(&hint, mss, &cut_silence(), &MetadataOptions::default())
        .context("unsupported or corrupt audio file")?;

    let mut meta = TrackMeta::default();
    if let Some(rev) = probed.metadata.get().as_ref().and_then(|m| m.current()) {
        apply_tags(&mut meta, rev);
    }
    if let Some(rev) = probed.format.metadata().current() {
        apply_tags(&mut meta, rev);
    }

    let mut format = probed.format;
    let track = format
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or_else(|| anyhow!("no audio track found"))?;
    let track_id = track.id;
    // The container's rate is only a fallback: MP4 stores it in a 16-bit
    // field, so 88.2/96/192 kHz files report the wrong value there. The rate
    // the decoder reports for each decoded packet is authoritative.
    let mut sample_rate = track.codec_params.sample_rate.unwrap_or(0);
    let mut decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .context("no decoder for this codec")?;
    let (lead, tail) = (track.codec_params.delay, track.codec_params.padding);

    let mut channels: Vec<Vec<f32>> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;

    loop {
        let packet = match format.next_packet() {
            Ok(p) => p,
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(e.into()),
        };
        if packet.track_id() != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(d) => d,
            // A corrupt frame shouldn't kill the whole song.
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        let spec = *decoded.spec();
        let n_ch = spec.channels.count();
        if channels.is_empty() {
            sample_rate = spec.rate;
            channels = vec![Vec::new(); n_ch];
        }
        let buf =
            sample_buf.get_or_insert_with(|| SampleBuffer::new(decoded.capacity() as u64, spec));
        if buf.capacity() < decoded.capacity() {
            *buf = SampleBuffer::new(decoded.capacity() as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        for frame in buf.samples().chunks_exact(n_ch) {
            for (c, &s) in frame.iter().enumerate() {
                channels[c].push(s);
            }
        }
    }

    if channels.is_empty() || channels[0].is_empty() {
        return Err(anyhow!("file decoded to zero samples"));
    }
    if sample_rate == 0 {
        return Err(anyhow!("unknown sample rate"));
    }
    let secs = |n: Option<u32>| n.unwrap_or(0) as f64 / sample_rate as f64;
    meta.cut = (secs(lead), secs(tail));
    Ok((sample_rate, channels, meta))
}

fn finish(
    sample_rate: u32,
    mut channels: Vec<Vec<f32>>,
    meta: TrackMeta,
) -> Result<(AudioBuffer, TrackMeta)> {
    // Keep at most stereo; the engine and karaoke logic assume 1 or 2 channels.
    channels.truncate(2);
    // 88.2/96/176.4/192 kHz files: halve to <= 48 kHz. Nothing audible is
    // lost for practice, and memory and time-stretch cost drop 2-4x.
    let mut sample_rate = sample_rate;
    while sample_rate > 48000 && sample_rate % 2 == 0 {
        channels = channels.iter().map(|c| halve(c)).collect();
        sample_rate /= 2;
    }
    Ok((AudioBuffer::new(sample_rate, channels), meta))
}

/// Decimate by 2: 63-tap windowed-sinc low-pass at 0.45 of the new Nyquist,
/// then keep every other sample.
fn halve(x: &[f32]) -> Vec<f32> {
    const TAPS: usize = 63;
    let fc = 0.225f32; // cycles/sample at the *old* rate (new Nyquist = 0.25)
    let mid = (TAPS / 2) as isize;
    let h: Vec<f32> = (0..TAPS)
        .map(|i| {
            let n = i as isize - mid;
            let sinc = if n == 0 {
                2.0 * fc
            } else {
                (2.0 * std::f32::consts::PI * fc * n as f32).sin()
                    / (std::f32::consts::PI * n as f32)
            };
            let w = 0.42 - 0.5 * (2.0 * std::f32::consts::PI * i as f32 / (TAPS - 1) as f32).cos()
                + 0.08 * (4.0 * std::f32::consts::PI * i as f32 / (TAPS - 1) as f32).cos();
            sinc * w
        })
        .collect();
    (0..x.len() / 2)
        .map(|o| {
            let c = (2 * o) as isize;
            h.iter()
                .enumerate()
                .map(|(k, hk)| {
                    let i = c + k as isize - mid;
                    if i >= 0 && (i as usize) < x.len() {
                        hk * x[i as usize]
                    } else {
                        0.0
                    }
                })
                .sum()
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Minimal 16-bit PCM WAV writer for tests.
    fn write_wav(path: &Path, sr: u32, channels: &[Vec<f32>]) {
        let n = channels[0].len();
        let ch = channels.len() as u16;
        let data_len = (n * channels.len() * 2) as u32;
        let mut b = Vec::new();
        b.extend_from_slice(b"RIFF");
        b.extend_from_slice(&(36 + data_len).to_le_bytes());
        b.extend_from_slice(b"WAVEfmt ");
        b.extend_from_slice(&16u32.to_le_bytes());
        b.extend_from_slice(&1u16.to_le_bytes());
        b.extend_from_slice(&ch.to_le_bytes());
        b.extend_from_slice(&sr.to_le_bytes());
        b.extend_from_slice(&(sr * ch as u32 * 2).to_le_bytes());
        b.extend_from_slice(&(ch * 2).to_le_bytes());
        b.extend_from_slice(&16u16.to_le_bytes());
        b.extend_from_slice(b"data");
        b.extend_from_slice(&data_len.to_le_bytes());
        for i in 0..n {
            for c in channels {
                b.extend_from_slice(&((c[i].clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
            }
        }
        std::fs::write(path, b).unwrap();
    }

    #[test]
    fn decodes_stereo_wav() {
        let sr = 22050;
        let l: Vec<f32> = (0..sr).map(|i| (i as f32 * 0.05).sin() * 0.5).collect();
        let r: Vec<f32> = l.iter().map(|x| -x).collect();
        let path = std::env::temp_dir().join("corvio_decode_test.wav");
        write_wav(&path, sr as u32, &[l.clone(), r]);
        let (buf, _) = decode_file(&path).unwrap();
        assert_eq!(buf.sample_rate, sr as u32);
        assert_eq!(buf.num_channels(), 2);
        assert_eq!(buf.len(), sr as usize);
        assert!((buf.channels[0][100] - l[100]).abs() < 1e-3);
        assert!((buf.channels[1][100] + l[100]).abs() < 1e-3);
    }

    #[test]
    fn high_rate_files_are_halved_without_aliasing() {
        let sr = 96000u32;
        let n = sr as usize / 2;
        // 1 kHz (keep) + 30 kHz (must be filtered, it would alias to 18 kHz).
        let x: Vec<f32> = (0..n)
            .map(|i| {
                let t = i as f32 / sr as f32;
                0.5 * (2.0 * std::f32::consts::PI * 1000.0 * t).sin()
                    + 0.3 * (2.0 * std::f32::consts::PI * 30000.0 * t).sin()
            })
            .collect();
        let path = std::env::temp_dir().join("corvio_96k_test.wav");
        write_wav(&path, sr, &[x]);
        let (buf, _) = decode_file(&path).unwrap();
        assert_eq!(buf.sample_rate, 48000);
        assert_eq!(buf.len(), n / 2);
        let y = &buf.channels[0][200..buf.len() - 200];
        let rms = (y.iter().map(|v| v * v).sum::<f32>() / y.len() as f32).sqrt();
        // Pure 0.5-amplitude sine has RMS 0.354; the 30 kHz part must be gone.
        assert!((rms - 0.354).abs() < 0.02, "rms {rms}");
    }

    #[test]
    fn rejects_garbage() {
        let path = std::env::temp_dir().join("corvio_garbage.mp3");
        std::fs::write(&path, b"definitely not audio").unwrap();
        assert!(decode_file(&path).is_err());
    }
}
