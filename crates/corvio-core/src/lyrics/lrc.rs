//! LRC lyric files: parsing and writing.
//!
//! Supports
//! - standard line timestamps `[mm:ss.xx]text`, including several per line
//!   (`[00:12.00][01:30.00]chorus`)
//! - enhanced/word-level timestamps `[00:12.00]<00:12.00>word <00:12.40>word`
//! - header tags `[ti:]`, `[ar:]`, `[al:]`, `[offset:+/-ms]`
//! - plain text without any timestamps (lines get `time = None`; the user can
//!   then tap-sync them).

use std::fmt::Write as _;

#[derive(Debug, Clone, PartialEq)]
pub struct Word {
    pub start: f64,
    /// When it is let go, if the lyrics say.
    pub end: Option<f64>,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LyricLine {
    /// Start time in seconds, or `None` if not yet synced.
    pub start: Option<f64>,
    /// End time in seconds (start of the next line, or song end).
    pub end: Option<f64>,
    pub text: String,
    /// Word timings when the file uses enhanced LRC.
    pub words: Vec<Word>,
}

impl LyricLine {
    pub fn unsynced(text: impl Into<String>) -> Self {
        Self {
            start: None,
            end: None,
            text: text.into(),
            words: Vec::new(),
        }
    }

    pub fn is_synced(&self) -> bool {
        self.start.is_some()
    }
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Lyrics {
    pub title: Option<String>,
    pub artist: Option<String>,
    pub album: Option<String>,
    pub lines: Vec<LyricLine>,
}

impl Lyrics {
    pub fn is_synced(&self) -> bool {
        !self.lines.is_empty() && self.lines.iter().all(LyricLine::is_synced)
    }

    /// Index of the line playing at `t` seconds.
    pub fn line_at(&self, t: f64) -> Option<usize> {
        // Lines are sorted, so the last line whose start <= t is the current one.
        let idx = self
            .lines
            .partition_point(|l| l.start.is_some_and(|s| s <= t));
        if idx == 0 {
            return None;
        }
        let line = &self.lines[idx - 1];
        match line.end {
            Some(e) if t >= e => None,
            _ => Some(idx - 1),
        }
    }

    /// Fill a missing `end` of every synced line from the next line's start.
    /// The last line ends at `song_end`, capped to 8 s past its start so an
    /// outro doesn't turn into a three-minute "line". With an infinite
    /// `song_end` the last line is left open.
    pub fn compute_ends(&mut self, song_end: f64) {
        let n = self.lines.len();
        for i in 0..n {
            let Some(start) = self.lines[i].start else {
                continue;
            };
            if self.lines[i].end.is_some() {
                continue;
            }
            let next = self.lines[i + 1..].iter().find_map(|l| l.start);
            let end = match next {
                Some(n) => n,
                None if song_end.is_finite() => song_end.min(start + 8.0),
                None => continue,
            };
            self.lines[i].end = Some(end.max(start));
        }
    }

    /// Recompute every end from scratch (after tap-syncing).
    pub fn recompute_ends(&mut self, song_end: f64) {
        for l in &mut self.lines {
            l.end = None;
        }
        self.compute_ends(song_end);
    }

    /// Time the lines a tap-sync never reached, so none are lost: use their
    /// time from `old` if it still fits, otherwise space them out evenly.
    /// Returns how many lines that was.
    pub fn fill_untimed(&mut self, old: &Lyrics, song_end: f64) -> usize {
        let missing = self.lines.iter().filter(|l| l.start.is_none()).count();
        let mut left = missing;
        let mut prev = 0.0f64;
        for (i, line) in self.lines.iter_mut().enumerate() {
            if let Some(s) = line.start {
                prev = s;
                continue;
            }
            let before = old
                .lines
                .get(i)
                .filter(|o| o.text == line.text)
                .and_then(|o| o.start)
                .filter(|&t| t > prev);
            let room = if song_end.is_finite() {
                (song_end - prev).max(0.0) / (left + 1) as f64
            } else {
                4.0
            };
            prev = before.unwrap_or(prev + room.min(4.0));
            line.start = Some(prev);
            left -= 1;
        }
        missing
    }

    /// `(start, end)` of line `i` if synced and bounded.
    pub fn span(&self, i: usize) -> Option<(f64, f64)> {
        let l = self.lines.get(i)?;
        Some((l.start?, l.end?))
    }

    /// Plain lyrics text (one line per lyric line, no timestamps).
    pub fn plain_text(&self) -> String {
        self.lines
            .iter()
            .map(|l| l.text.as_str())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Serialise back to LRC. Unsynced lines are written without timestamps.
    pub fn to_lrc(&self) -> String {
        let mut out = String::new();
        if let Some(t) = &self.title {
            let _ = writeln!(out, "[ti:{t}]");
        }
        if let Some(a) = &self.artist {
            let _ = writeln!(out, "[ar:{a}]");
        }
        if let Some(a) = &self.album {
            let _ = writeln!(out, "[al:{a}]");
        }
        for line in &self.lines {
            if let Some(s) = line.start {
                out.push_str(&format_ts(s));
            }
            if line.words.is_empty() {
                out.push_str(&line.text);
            } else {
                let ts = |t: f64| format!("<{}>", format_ts(t).trim_matches(['[', ']']));
                // Keep what stands between the words: not every language
                // puts spaces there.
                let mut rest = line.text.as_str();
                for (i, w) in line.words.iter().enumerate() {
                    match rest.split_once(w.text.as_str()) {
                        Some((gap, after)) => {
                            out.push_str(gap);
                            rest = after;
                        }
                        None if i > 0 => out.push(' '),
                        None => {}
                    }
                    let _ = write!(out, "{}{}", ts(w.start), w.text);
                    if let Some(e) = w.end {
                        out.push_str(&ts(e));
                    }
                }
            }
            out.push('\n');
        }
        out
    }
}

/// `[mm:ss.xx]`
pub fn format_ts(secs: f64) -> String {
    let cs = (secs.max(0.0) * 100.0).round() as u64;
    format!("[{:02}:{:02}.{:02}]", cs / 6000, (cs / 100) % 60, cs % 100)
}

/// Parse `mm:ss`, `mm:ss.xx`, `mm:ss:xx`, `mm:ss.xxx` into seconds.
fn parse_ts(s: &str) -> Option<f64> {
    let s = s.trim();
    let (min, rest) = s.split_once(':')?;
    let min: f64 = min.trim().parse().ok()?;
    // Some files use a colon before the hundredths.
    let rest = rest.replacen(':', ".", 1);
    let sec: f64 = rest.trim().parse().ok()?;
    if !(0.0..60.0 + 1e-9).contains(&sec) || min < 0.0 {
        return None;
    }
    Some(min * 60.0 + sec)
}

/// Parse LRC (or plain) text. Never fails: unknown tags are ignored and lines
/// without timestamps are kept as unsynced.
pub fn parse(text: &str) -> Lyrics {
    let mut lyrics = Lyrics::default();
    let mut offset = 0.0f64;
    let mut timed: Vec<LyricLine> = Vec::new();
    let mut untimed: Vec<LyricLine> = Vec::new();

    for raw in text.lines() {
        let mut rest = raw.trim_start_matches('\u{feff}').trim();
        if rest.is_empty() {
            continue;
        }
        let mut stamps: Vec<f64> = Vec::new();
        let mut is_tag = false;

        while let Some(inner_end) = rest.strip_prefix('[').and_then(|r| r.find(']')) {
            let inner = &rest[1..=inner_end];
            if let Some(t) = parse_ts(inner) {
                stamps.push(t);
            } else if let Some((key, val)) = inner.split_once(':') {
                let val = val.trim().to_string();
                match key.trim().to_ascii_lowercase().as_str() {
                    "ti" => lyrics.title = Some(val),
                    "ar" => lyrics.artist = Some(val),
                    "al" => lyrics.album = Some(val),
                    "offset" => offset = val.parse::<f64>().unwrap_or(0.0) / 1000.0,
                    _ => {}
                }
                is_tag = true;
            } else {
                break; // literal bracket in lyric text
            }
            rest = rest[inner_end + 2..].trim_start();
        }

        if stamps.is_empty() {
            if !is_tag {
                untimed.push(LyricLine::unsynced(rest));
            }
            continue;
        }

        let (text, words) = parse_words(rest);
        for s in stamps {
            timed.push(LyricLine {
                start: Some(s),
                end: None,
                text: text.clone(),
                words: words.clone(),
            });
        }
    }

    if timed.is_empty() {
        lyrics.lines = untimed;
        return lyrics;
    }

    // LRC `offset` is positive when lyrics should appear *earlier*.
    for l in &mut timed {
        l.start = l.start.map(|s| (s - offset).max(0.0));
        for w in &mut l.words {
            w.start = (w.start - offset).max(0.0);
        }
    }
    timed.sort_by(|a, b| a.start.partial_cmp(&b.start).unwrap());
    // Blank timestamped lines are "end of previous line" markers: keep them as
    // boundaries for `compute_ends`, then drop them.
    lyrics.lines = timed;
    lyrics.compute_ends(f64::INFINITY);
    lyrics.lines.retain(|l| !l.text.trim().is_empty());
    lyrics
}

/// Split `<mm:ss.xx>word <mm:ss.xx>word` into plain text + word timings.
fn parse_words(s: &str) -> (String, Vec<Word>) {
    if !s.contains('<') {
        return (s.trim().to_string(), Vec::new());
    }
    let mut words = Vec::new();
    let mut plain = String::new();
    let mut rest = s;
    let mut pending_start: Option<f64> = None;
    loop {
        match rest.find('<') {
            Some(i) => {
                let before = &rest[..i];
                push_word(&mut words, &mut plain, pending_start.take(), before);
                let after = &rest[i + 1..];
                match after
                    .find('>')
                    .and_then(|j| parse_ts(&after[..j]).map(|t| (j, t)))
                {
                    Some((j, t)) => {
                        pending_start = Some(t);
                        rest = &after[j + 1..];
                    }
                    None => {
                        plain.push('<');
                        rest = after;
                    }
                }
            }
            None => {
                push_word(&mut words, &mut plain, pending_start.take(), rest);
                break;
            }
        }
    }
    (
        plain.split_whitespace().collect::<Vec<_>>().join(" "),
        words,
    )
}

fn push_word(words: &mut Vec<Word>, plain: &mut String, start: Option<f64>, text: &str) {
    plain.push_str(text);
    let t = text.trim();
    if let (Some(start), false) = (start, t.is_empty()) {
        words.push(Word {
            start,
            end: None,
            text: t.to_string(),
        });
    } else if let (Some(end), Some(w)) = (start, words.last_mut()) {
        // A time with no word after it ends the word before.
        w.end = w.end.or(Some(end));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_ends_are_saved() {
        let text = "[00:01.00]<00:01.00>One<00:01.40> <00:01.50>two<00:02.75>\n";
        let l = parse(text);
        assert_eq!(l.lines[0].text, "One two");
        let w = &l.lines[0].words;
        assert_eq!(
            (w[0].end, w[1].start, w[1].end),
            (Some(1.4), 1.5, Some(2.75))
        );
        assert_eq!(l.to_lrc(), text);
        // Without spaces between words, none are added.
        let text = "[00:01.00]<00:01.00>\u{4f60}<00:01.50>\u{597d}\n";
        let l = parse(text);
        assert_eq!(l.lines[0].text, "\u{4f60}\u{597d}");
        assert_eq!(l.to_lrc(), text);
    }

    #[test]
    fn parses_basic_lrc() {
        let l = parse("[ti:Song]\n[ar:Someone]\n[00:01.00]Hello\n[00:03.50]World\n");
        assert_eq!(l.title.as_deref(), Some("Song"));
        assert_eq!(l.lines.len(), 2);
        assert_eq!(l.lines[0].start, Some(1.0));
        assert_eq!(l.lines[0].end, Some(3.5));
        assert_eq!(l.lines[1].text, "World");
    }

    #[test]
    fn multiple_stamps_and_sorting() {
        let l = parse("[00:10.00][00:02.00]Chorus\n[00:05.00]Verse");
        let starts: Vec<_> = l.lines.iter().map(|x| x.start.unwrap()).collect();
        assert_eq!(starts, vec![2.0, 5.0, 10.0]);
    }

    #[test]
    fn offset_shifts_earlier() {
        let l = parse("[offset:500]\n[00:02.00]a");
        assert!((l.lines[0].start.unwrap() - 1.5).abs() < 1e-9);
    }

    #[test]
    fn enhanced_words() {
        let l = parse("[00:01.00]<00:01.00>Hel <00:01.50>lo <00:02.00>there");
        assert_eq!(l.lines[0].text, "Hel lo there");
        assert_eq!(l.lines[0].words.len(), 3);
        assert_eq!(l.lines[0].words[2].start, 2.0);
    }

    #[test]
    fn blank_line_ends_previous() {
        let l = parse("[00:01.00]one\n[00:04.00]\n[00:09.00]two");
        assert_eq!(l.lines.len(), 2);
        assert_eq!(l.lines[0].end, Some(4.0));
    }

    #[test]
    fn plain_text_is_unsynced() {
        let l = parse("line one\nline two");
        assert_eq!(l.lines.len(), 2);
        assert!(!l.is_synced());
    }

    #[test]
    fn round_trip() {
        let src = "[00:01.25]Hello\n[01:03.00]World\n";
        let l = parse(src);
        let again = parse(&l.to_lrc());
        assert_eq!(l.lines, again.lines);
    }

    #[test]
    fn line_lookup() {
        let l = parse("[00:01.00]a\n[00:03.00]b");
        assert_eq!(l.line_at(0.5), None);
        assert_eq!(l.line_at(1.0), Some(0));
        assert_eq!(l.line_at(2.9), Some(0));
        assert_eq!(l.line_at(3.1), Some(1));
    }

    #[test]
    fn unfinished_tap_sync_keeps_every_line() {
        let old = parse("[00:01.00]a\n[00:05.00]b\n[00:09.00]c");
        let mut new = old.clone();
        for l in &mut new.lines {
            l.start = None;
        }
        new.lines[0].start = Some(2.0);
        assert_eq!(new.fill_untimed(&old, 20.0), 2);
        let t: Vec<_> = new.lines.iter().map(|l| l.start.unwrap()).collect();
        assert_eq!(t, [2.0, 5.0, 9.0]);
        // Never timed before: spread over what is left of the song.
        let mut p = parse("a\nb\nc");
        p.lines[0].start = Some(2.0);
        p.fill_untimed(&Lyrics::default(), 8.0);
        assert_eq!(p.lines[2].start, Some(6.0));
        assert_eq!(parse(&p.to_lrc()).lines.len(), 3);
    }
}
