//! Decode audio files. Symphonia (pure Rust, built in) handles MP3, MP2, FLAC,
//! WAV, AIFF, CAF, Ogg Vorbis, AAC and ALAC (in M4A/MP4/MKA). Anything else
//! (Opus, WMA, WavPack, APE, AC3, DSD, ...) is handed to FFmpeg if it is
//! installed; see `external`.

use std::fs::File;
use std::path::Path;

use anyhow::{anyhow, Context, Result};
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::*;
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, Packet};
use symphonia::core::io::MediaSourceStream;
use symphonia::core::meta::{MetadataOptions, StandardTagKey};
use symphonia::core::probe::Hint;

use super::buffer::AudioBuffer;
use crate::par;

/// Tags read from the file, used for lyric lookup and the library.
#[derive(Debug, Clone, Default)]
pub struct TrackMeta {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub album_artist: Option<String>,
    /// Place on the album: 1000 for each disc, plus the track.
    pub number: i64,
    pub genre: Option<String>,
    /// 0 if the file does not say.
    pub year: i64,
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

/// "1973-03-01" is 1973.
fn year_in(s: &str) -> Option<i64> {
    let y = s.trim().get(..4)?.parse().ok()?;
    (1000..=2999).contains(&y).then_some(y)
}

/// The first of several genres. Old MP3 tags hold numbers: "(17)" or "17".
fn genre_name(s: &str) -> String {
    #[rustfmt::skip]
    const OLD: [&str; 80] = [
        "Blues", "Classic Rock", "Country", "Dance", "Disco", "Funk", "Grunge", "Hip-Hop",
        "Jazz", "Metal", "New Age", "Oldies", "Other", "Pop", "R&B", "Rap", "Reggae", "Rock",
        "Techno", "Industrial", "Alternative", "Ska", "Death Metal", "Pranks", "Soundtrack",
        "Euro-Techno", "Ambient", "Trip-Hop", "Vocal", "Jazz+Funk", "Fusion", "Trance",
        "Classical", "Instrumental", "Acid", "House", "Game", "Sound Clip", "Gospel", "Noise",
        "Alternative Rock", "Bass", "Soul", "Punk", "Space", "Meditative", "Instrumental Pop",
        "Instrumental Rock", "Ethnic", "Gothic", "Darkwave", "Techno-Industrial", "Electronic",
        "Pop-Folk", "Eurodance", "Dream", "Southern Rock", "Comedy", "Cult", "Gangsta", "Top 40",
        "Christian Rap", "Pop/Funk", "Jungle", "Native American", "Cabaret", "New Wave",
        "Psychedelic", "Rave", "Showtunes", "Trailer", "Lo-Fi", "Tribal", "Acid Punk",
        "Acid Jazz", "Polka", "Retro", "Musical", "Rock & Roll", "Hard Rock",
    ];
    let s = s.split([';', '\0']).next().unwrap_or("").trim();
    let number = s.strip_prefix('(').and_then(|x| x.split_once(')'));
    let (number, rest) = number.unwrap_or((s, ""));
    if !rest.trim().is_empty() {
        return rest.trim().into();
    }
    let old = number.parse::<usize>().ok().and_then(|n| OLD.get(n));
    old.map_or(s, |g| g).to_string()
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
            Some(StandardTagKey::Genre) => {
                meta.genre = Some(genre_name(&tag.value.to_string())).filter(|g| !g.is_empty());
            }
            // The first release says more than a remaster's date.
            Some(StandardTagKey::OriginalDate) => {
                meta.year = year_in(&tag.value.to_string()).unwrap_or(meta.year);
            }
            Some(StandardTagKey::Date | StandardTagKey::ReleaseDate) if meta.year == 0 => {
                meta.year = year_in(&tag.value.to_string()).unwrap_or(0);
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
    let params = track.codec_params.clone();
    let (lead, tail) = (params.delay, params.padding);

    let mut packets = Vec::new();
    loop {
        match format.next_packet() {
            Ok(p) if p.track_id() == track_id => packets.push(p),
            Ok(_) => {}
            Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(SymError::ResetRequired) => break,
            Err(e) => return Err(e.into()),
        }
    }
    let (rate, mut channels) = decode_packets(&params, &packets, PIECE)?;
    if rate > 0 {
        sample_rate = rate;
    }

    if channels.is_empty() || channels[0].is_empty() {
        return Err(anyhow!("file decoded to zero samples"));
    }
    if sample_rate == 0 {
        return Err(anyhow!("unknown sample rate"));
    }
    let secs = |n: Option<u32>| n.unwrap_or(0) as f64 / sample_rate as f64;
    meta.cut = (secs(lead), secs(tail));
    if params.codec == CODEC_TYPE_AAC && meta.cut == (0.0, 0.0) {
        if let Some((from, long)) = super::mp4::silence(path) {
            meta.cut = trim(&mut channels, sample_rate, from, long);
        }
    }
    Ok((sample_rate, channels, meta))
}

/// Leave out the silence at both ends. Gives the seconds that went.
fn trim(x: &mut [Vec<f32>], sr: u32, from: f64, long: Option<f64>) -> (f64, f64) {
    let all = x.first().map_or(0, Vec::len);
    let frames = |s: f64| (s * sr as f64).round() as usize;
    // Encoders add less than this. More is somebody's edit, and stays.
    let most = frames(0.2);
    let from = Some(frames(from))
        .filter(|n| *n < most.min(all))
        .unwrap_or(0);
    let end = long.map_or(all, |s| (from + frames(s)).min(all));
    let end = if all - end < most { end } else { all };
    for c in x {
        c.truncate(end);
        c.drain(..from.min(c.len()));
    }
    (from as f64 / sr as f64, (all - end) as f64 / sr as f64)
}

/// Packets decoded in one go, 13 to 40 seconds of music in most formats.
const PIECE: usize = 1500;

/// Decode packets, on several cores where the format allows it. Gives the
/// sample rate, 0 if there was nothing.
fn decode_packets(
    params: &CodecParameters,
    packets: &[Packet],
    piece: usize,
) -> Result<(u32, Vec<Vec<f32>>)> {
    // How many packets back the sound of one can reach. An MP3 frame borrows
    // room from up to 511 bytes before it, which is many small frames.
    let back = match params.codec {
        CODEC_TYPE_MP3 | CODEC_TYPE_MP2 | CODEC_TYPE_MP1 => 40,
        CODEC_TYPE_AAC | CODEC_TYPE_VORBIS => 4,
        CODEC_TYPE_FLAC | CODEC_TYPE_ALAC => 0,
        _ => usize::MAX,
    };
    let piece = if back == usize::MAX {
        packets.len()
    } else {
        piece
    };
    let piece = piece.max(1);
    let parts = par::jobs(packets.len().div_ceil(piece), |i| {
        let start = i * piece;
        let first = start.saturating_sub(back);
        let end = (start + piece).min(packets.len());
        decode_piece(params, &packets[first..end], start - first)
    });
    let mut parts = parts.into_iter().collect::<Result<Vec<_>>>()?;
    parts.retain(|p| !p.1.is_empty());
    let Some(first) = parts.first() else {
        return Ok((0, Vec::new()));
    };
    let (rate, n) = (first.0, first.1.len());
    if parts.len() == 1 {
        return Ok((rate, parts.remove(0).1));
    }
    let channels = par::jobs(n, |c| {
        let of = || parts.iter().filter_map(|p| p.1.get(c));
        let mut all = Vec::with_capacity(of().map(Vec::len).sum());
        of().for_each(|x| all.extend_from_slice(x));
        all
    });
    Ok((rate, channels))
}

/// Decode these packets in turn; the first `skip` only lead up to the rest.
fn decode_piece(
    params: &CodecParameters,
    packets: &[Packet],
    skip: usize,
) -> Result<(u32, Vec<Vec<f32>>)> {
    let mut decoder = symphonia::default::get_codecs()
        .make(params, &DecoderOptions::default())
        .context("no decoder for this codec")?;
    let mut rate = 0;
    let mut channels: Vec<Vec<f32>> = Vec::new();
    let mut sample_buf: Option<SampleBuffer<f32>> = None;
    for (i, packet) in packets.iter().enumerate() {
        let decoded = match decoder.decode(packet) {
            Ok(d) => d,
            // A corrupt frame shouldn't kill the whole song.
            Err(SymError::DecodeError(_)) => continue,
            Err(e) => return Err(e.into()),
        };
        if i < skip || decoded.frames() == 0 {
            continue;
        }
        let spec = *decoded.spec();
        if channels.is_empty() {
            rate = spec.rate;
            channels = vec![Vec::new(); spec.channels.count()];
        }
        let room = decoded.capacity() * spec.channels.count();
        if sample_buf.as_ref().is_none_or(|b| b.capacity() < room) {
            sample_buf = Some(SampleBuffer::new(decoded.capacity() as u64, spec));
        }
        let (Some(buf), frames) = (&mut sample_buf, decoded.frames()) else {
            continue;
        };
        buf.copy_planar_ref(decoded);
        for (c, x) in channels.iter_mut().zip(buf.samples().chunks_exact(frames)) {
            c.extend_from_slice(x);
        }
    }
    Ok((rate, channels))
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
    let one = |o: usize| {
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
    };
    par::pieces(x.len() / 2, 1 << 18, |r| r.map(one).collect())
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

    /// `CORVIO_SONGS=folder cargo test pieces_join -- --ignored --nocapture`
    #[test]
    #[ignore = "needs a folder of songs"]
    fn pieces_join_exactly() {
        let dir = std::env::var("CORVIO_SONGS").unwrap();
        for p in std::fs::read_dir(dir).unwrap().flatten().map(|e| e.path()) {
            let Ok(file) = File::open(&p) else { continue };
            let mss = MediaSourceStream::new(Box::new(file), Default::default());
            let probe = symphonia::default::get_probe();
            let got = probe.format(&Hint::new(), mss, &cut_silence(), &Default::default());
            let Ok(mut f) = got.map(|g| g.format) else {
                continue;
            };
            let params = f.default_track().unwrap().codec_params.clone();
            let mut packets = Vec::new();
            while let Ok(p) = f.next_packet() {
                packets.push(p);
            }
            let whole = decode_packets(&params, &packets, usize::MAX).unwrap();
            let parts = decode_packets(&params, &packets, 97).unwrap();
            let name = p.file_name().unwrap();
            assert_eq!(whole.0, parts.0);
            let mut off = 0f32;
            for (a, b) in whole.1.iter().zip(&parts.1) {
                assert_eq!(a.len(), b.len(), "{name:?}");
                off = a.iter().zip(b).fold(off, |m, (a, b)| m.max((a - b).abs()));
            }
            println!("{name:?}: {} packets, off by {off}", packets.len());
            // AAC fills bands with noise that is random by design.
            assert!(off < 1e-6 || params.codec == CODEC_TYPE_AAC, "{name:?}");
        }
    }

    #[test]
    fn only_as_much_silence_goes_as_an_encoder_adds() {
        let song = || vec![(0..88_200).map(|i| i as f32).collect::<Vec<f32>>(); 2];
        let mut x = song();
        let cut = trim(&mut x, 44_100, 1024.0 / 44_100.0, Some(1.95));
        assert_eq!((x[0][0], x[1].len()), (1024.0, 85_995));
        assert!((cut.0 + cut.1 - 0.05).abs() < 1e-6);
        let mut x = song();
        assert_eq!(trim(&mut x, 44_100, 0.5, Some(1.0)), (0.0, 0.0));
        assert_eq!(x, song());
    }

    /// `CORVIO_M4A`: a file of 3 s with a click at sample 5000.
    #[test]
    #[ignore = "needs a file made with FFmpeg"]
    fn m4a_starts_on_time() {
        let path = std::env::var("CORVIO_M4A").unwrap();
        let (b, meta) = decode_file(Path::new(&path)).unwrap();
        let first = b.channels[0].iter().position(|x| x.abs() > 0.1);
        println!(
            "{} samples, click at {first:?}, cut {:?}",
            b.len(),
            meta.cut
        );
        assert_eq!(b.len(), 132_300);
        assert!((4980..5010).contains(&first.unwrap()));
    }

    #[test]
    fn genres_and_years_are_tidied() {
        let g = ["(17)", "17", "(4)Eurodisco", "Rock; Pop", " Folk ", ""].map(genre_name);
        assert_eq!(g, ["Rock", "Rock", "Eurodisco", "Rock", "Folk", ""]);
        let y = ["1973-03-01", "1999", "99", "Unknown", "2004\u{e9}"].map(year_in);
        assert_eq!(y, [Some(1973), Some(1999), None, None, Some(2004)]);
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
