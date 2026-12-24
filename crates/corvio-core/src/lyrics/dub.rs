//! Your own words to somebody else's tune: how many syllables they have,
//! when each is sung, and how they are saved.

use super::sounds::{sounds, Kind, Language};
use crate::practice::coach::WordTick;

/// Syllables of each word, at least one. A guess from the spelling.
fn syllables(text: &str, lang: Language) -> Vec<(String, usize)> {
    let words = text.split_whitespace();
    let words = words.filter(|w| w.chars().any(char::is_alphanumeric));
    words
        .map(|w| {
            let vowels = sounds(w, lang)
                .iter()
                .filter(|s| s.1 == Kind::Vowel)
                .count();
            (w.to_string(), vowels.max(1))
        })
        .collect()
}

/// One line is too short to tell its language by, so say it.
pub fn count(text: &str, lang: Language) -> usize {
    syllables(text, lang).iter().map(|w| w.1).sum()
}

/// Give new words the times of the old ones. With as many syllables, each
/// falls on the note of the one it replaces; otherwise they are spread evenly
/// over the same stretch of singing.
pub fn retime(old: &[WordTick], text: &str, lang: Language) -> Vec<WordTick> {
    let new = syllables(text, lang);
    // The time of every old syllable. Pauses between words stay pauses.
    let mut beats: Vec<(f64, f64)> = Vec::new();
    for w in old {
        let n = count(&w.text, lang).max(1);
        let long = (w.end - w.start) / n as f64;
        beats.extend((0..n).map(|k| {
            let from = w.start + long * k as f64;
            (from, from + long)
        }));
    }
    let total: usize = new.iter().map(|w| w.1).sum();
    if beats.is_empty() || total == 0 {
        return Vec::new();
    }
    let part = beats.len() as f64 / total as f64;
    let at = |x: f64, end: bool| {
        // An end that falls on a border belongs to the syllable before it.
        let x = x.min(beats.len() as f64);
        let i = if end {
            (x - 1e-9).ceil() - 1.0
        } else {
            (x + 1e-9).floor()
        };
        let i = (i.max(0.0) as usize).min(beats.len() - 1);
        let (a, b) = beats[i];
        a + (b - a) * (x - i as f64).clamp(0.0, 1.0)
    };
    let mut done = 0;
    new.into_iter()
        .map(|(text, n)| {
            let (from, to) = (done, done + n);
            done = to;
            WordTick {
                start: at(from as f64 * part, false),
                end: at(to as f64 * part, true),
                text,
                estimated: true,
                sure: 1.0,
                note: None,
            }
        })
        .collect()
}

/// Subtitles in the form every video player and editor reads.
pub fn srt<'a>(lines: impl Iterator<Item = (f64, f64, &'a str)>) -> String {
    let clock = |t: f64| {
        let ms = (t.max(0.0) * 1000.0).round() as u64;
        let (s, ms) = (ms / 1000, ms % 1000);
        format!("{:02}:{:02}:{:02},{ms:03}", s / 3600, s / 60 % 60, s % 60)
    };
    let shown = lines.filter(|l| !l.2.trim().is_empty());
    shown
        .enumerate()
        .map(|(i, (a, b, text))| {
            let (a, b) = (clock(a), clock(b));
            format!("{}\r\n{a} --> {b}\r\n{}\r\n\r\n", i + 1, text.trim())
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Language::English;

    fn tick(text: &str, start: f64, end: f64) -> WordTick {
        WordTick {
            start,
            end,
            text: text.into(),
            estimated: false,
            sure: 1.0,
            note: None,
        }
    }

    #[test]
    fn as_many_syllables_keep_every_time() {
        let old = [tick("Slowly", 1.0, 2.0), tick("line", 3.0, 3.5)];
        let new = retime(&old, "Get up slowly", English);
        assert_eq!(count("Slowly line", English), 3);
        assert_eq!(count("Get up slowly", English), 4);
        // Four for three: still inside, in order, over the whole stretch.
        assert_eq!((new[0].start, new[2].end), (1.0, 3.5));
        assert!(new.windows(2).all(|w| w[0].end <= w[1].start + 1e-6));
        let new = retime(&old, "Get up now!", English);
        let times: Vec<_> = new.iter().map(|w| (w.start, w.end)).collect();
        assert_eq!(times, [(1.0, 1.5), (1.5, 2.0), (3.0, 3.5)]);
        assert!(retime(&old, " - ", English).is_empty() && retime(&[], "Hey", English).is_empty());
    }

    #[test]
    fn subtitles_are_numbered_and_timed() {
        let s = srt([(1.5, 3.25, "One"), (4.0, 5.0, " "), (3661.0, 3662.0, "Two")].into_iter());
        assert_eq!(
            s,
            "1\r\n00:00:01,500 --> 00:00:03,250\r\nOne\r\n\r\n\
             2\r\n01:01:01,000 --> 01:01:02,000\r\nTwo\r\n\r\n"
        );
    }
}
