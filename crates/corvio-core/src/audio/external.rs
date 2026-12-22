//! Fallback decoder for formats Symphonia does not handle (Opus, WMA,
//! WavPack, APE, AC3, DSD, ...). Uses the `ffmpeg`/`ffprobe` executables
//! when they are on PATH; nothing is bundled and nothing is required.
//! FFmpeg streams raw 32-bit float PCM to us over a pipe, so there is no
//! temporary file and memory use is the same as the native path.

use std::io::Read;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::OnceLock;

use anyhow::{anyhow, bail, Context, Result};

use super::decode::TrackMeta;

/// Above this, FFmpeg resamples while decoding (cheaper than doing it after).
const MAX_RATE: u32 = 48_000;

fn command(program: &str) -> Command {
    let mut c = Command::new(program);
    c.stdin(Stdio::null());
    #[cfg(windows)]
    {
        // Don't flash a console window from the GUI app.
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        c.creation_flags(CREATE_NO_WINDOW);
    }
    c
}

/// Whether `ffmpeg` and `ffprobe` can be run. Checked once per process.
pub fn available() -> bool {
    static OK: OnceLock<bool> = OnceLock::new();
    *OK.get_or_init(|| {
        ["ffmpeg", "ffprobe"].iter().all(|p| {
            command(p)
                .arg("-version")
                .stdout(Stdio::null())
                .stderr(Stdio::null())
                .status()
                .is_ok_and(|s| s.success())
        })
    })
}

struct Probe {
    rate: u32,
    channels: usize,
    duration: Option<f64>,
    meta: TrackMeta,
}

fn probe(path: &Path) -> Result<Probe> {
    if !available() {
        bail!("FFmpeg is not installed");
    }
    let out = command("ffprobe")
        .args(["-v", "error", "-select_streams", "a:0", "-show_entries"])
        .arg("stream=sample_rate,channels:stream_tags:format=duration:format_tags")
        .args(["-of", "json"])
        .arg(path)
        .output()
        .context("running ffprobe")?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    let v: serde_json::Value =
        serde_json::from_slice(&out.stdout).context("reading ffprobe output")?;
    let stream = v["streams"]
        .get(0)
        .ok_or_else(|| anyhow!("no audio track found"))?;
    let rate = stream["sample_rate"]
        .as_str()
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| anyhow!("unknown sample rate"))?;
    let channels = stream["channels"].as_u64().unwrap_or(2).clamp(1, 2) as usize;
    let duration = v["format"]["duration"]
        .as_str()
        .and_then(|s| s.parse().ok());

    // Ogg/Opus keep tags on the stream, most containers on the format.
    let mut meta = TrackMeta::default();
    for tags in [&v["format"]["tags"], &stream["tags"]] {
        let Some(obj) = tags.as_object() else {
            continue;
        };
        for (k, val) in obj {
            let Some(val) = val.as_str() else { continue };
            let k = k.to_ascii_lowercase();
            let slot = match k.as_str() {
                "title" => &mut meta.title,
                "artist" => &mut meta.artist,
                "album" => &mut meta.album,
                _ if k.starts_with("lyrics") || k == "unsyncedlyrics" => &mut meta.lyrics,
                _ => continue,
            };
            if slot.is_none() && !val.trim().is_empty() {
                *slot = Some(val.to_string());
            }
        }
    }
    Ok(Probe {
        rate,
        channels,
        duration,
        meta,
    })
}

pub fn read_meta(path: &Path) -> Result<(TrackMeta, Option<f64>)> {
    let p = probe(path)?;
    Ok((p.meta, p.duration))
}

/// Decode the first audio stream to planar f32 (at most 2 channels, at most 48 kHz).
pub fn decode(path: &Path) -> Result<(u32, Vec<Vec<f32>>, TrackMeta)> {
    let p = probe(path)?;
    let mut rate = p.rate;
    while rate > MAX_RATE {
        rate /= 2;
    }
    let ch = p.channels;
    let mut child = command("ffmpeg")
        .args(["-nostdin", "-v", "error", "-i"])
        .arg(path)
        .args([
            "-map",
            "0:a:0",
            "-vn",
            "-ac",
            &ch.to_string(),
            "-ar",
            &rate.to_string(),
            "-f",
            "f32le",
            "-",
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .context("running ffmpeg")?;

    let mut stdout = child.stdout.take().expect("piped");
    let cap = p
        .duration
        .map_or(0, |d| (d * rate as f64) as usize + rate as usize);
    let mut planes: Vec<Vec<f32>> = (0..ch).map(|_| Vec::with_capacity(cap)).collect();
    let mut buf = vec![0u8; 1 << 16];
    let mut carry: Vec<u8> = Vec::new();
    let frame_bytes = 4 * ch;
    loop {
        let n = stdout.read(&mut buf).context("reading from ffmpeg")?;
        if n == 0 {
            break;
        }
        carry.extend_from_slice(&buf[..n]);
        let whole = carry.len() / frame_bytes * frame_bytes;
        for frame in carry[..whole].chunks_exact(frame_bytes) {
            for (c, s) in frame.chunks_exact(4).enumerate() {
                planes[c].push(f32::from_le_bytes([s[0], s[1], s[2], s[3]]));
            }
        }
        carry.drain(..whole);
    }
    let mut err = String::new();
    if let Some(mut e) = child.stderr.take() {
        let _ = e.read_to_string(&mut err);
    }
    let status = child.wait().context("waiting for ffmpeg")?;
    if planes[0].is_empty() {
        bail!(
            "{}",
            if err.trim().is_empty() {
                format!("ffmpeg exited with {status}")
            } else {
                err.trim().to_string()
            }
        );
    }
    Ok((rate, planes, p.meta))
}
