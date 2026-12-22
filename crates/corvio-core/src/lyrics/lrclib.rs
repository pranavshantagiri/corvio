//! LRCLIB (https://lrclib.net): a free, open, community lyrics database with
//! a public API and no key. Blocking: call from a worker thread.
//!
//! TLS uses the operating system's certificate store (`native-certs`), so it
//! works behind antivirus/corporate HTTPS inspection that installs its own
//! root certificate — a bundled root list would reject those connections.

use anyhow::{Context, Result};
use serde::Deserialize;

const UA: &str = "Corvio/0.1 (open-source lyrics practice app)";

#[derive(Debug, Clone, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LrclibTrack {
    pub track_name: Option<String>,
    pub artist_name: Option<String>,
    pub album_name: Option<String>,
    pub duration: Option<f64>,
    #[serde(default)]
    pub instrumental: bool,
    pub plain_lyrics: Option<String>,
    pub synced_lyrics: Option<String>,
}

impl LrclibTrack {
    /// Best available text: synced if present, else plain.
    pub fn best_text(&self) -> Option<&str> {
        self.synced_lyrics
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .or(self.plain_lyrics.as_deref())
            .filter(|s| !s.trim().is_empty())
    }

    pub fn is_synced(&self) -> bool {
        self.synced_lyrics
            .as_deref()
            .is_some_and(|s| !s.trim().is_empty())
    }
}

fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout(std::time::Duration::from_secs(15))
        .user_agent(UA)
        .build()
}

/// Exact lookup. `Ok(None)` when LRCLIB has no such track.
pub fn get(
    title: &str,
    artist: &str,
    album: Option<&str>,
    duration_secs: Option<f64>,
) -> Result<Option<LrclibTrack>> {
    let mut req = agent()
        .get("https://lrclib.net/api/get")
        .query("track_name", title)
        .query("artist_name", artist);
    let dur;
    if let Some(d) = duration_secs {
        dur = format!("{}", d.round() as i64);
        req = req.query("duration", &dur);
    }
    if let Some(a) = album.filter(|a| !a.is_empty()) {
        req = req.query("album_name", a);
    }
    match req.call() {
        Ok(resp) => Ok(Some(resp.into_json().context("bad LRCLIB response")?)),
        Err(ureq::Error::Status(404, _)) => Ok(None),
        Err(e) => Err(e).context("contacting LRCLIB"),
    }
}

/// Field search (`track_name` + optional `artist_name`).
pub fn search(title: &str, artist: Option<&str>) -> Result<Vec<LrclibTrack>> {
    let mut req = agent()
        .get("https://lrclib.net/api/search")
        .query("track_name", title);
    if let Some(a) = artist.filter(|a| !a.is_empty()) {
        req = req.query("artist_name", a);
    }
    req.call()
        .context("searching LRCLIB")?
        .into_json()
        .context("bad LRCLIB search response")
}

/// Free-text search over title/artist/album.
pub fn search_text(q: &str) -> Result<Vec<LrclibTrack>> {
    agent()
        .get("https://lrclib.net/api/search")
        .query("q", q)
        .call()
        .context("searching LRCLIB")?
        .into_json()
        .context("bad LRCLIB search response")
}

/// Kept for callers that want the simple one-shot behaviour.
pub fn fetch(title: &str, artist: &str, duration_secs: Option<f64>) -> Result<Option<LrclibTrack>> {
    crate::lyrics::auto::find_online(&crate::lyrics::auto::Query {
        title: title.into(),
        artist: artist.into(),
        album: None,
        duration: duration_secs,
    })
    .map(|r| r.map(|m| m.track))
}
