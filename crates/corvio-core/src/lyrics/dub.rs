//! Your own words to somebody else's tune: how many syllables they have,
//! when each is sung, and how they are saved.

use std::collections::BTreeMap;

use super::sounds::{sounds, Kind, Language};
use crate::practice::coach::WordTick;

/// Syllables of words where the guess from the spelling was corrected.
#[derive(Clone, Default, Debug, PartialEq)]
pub struct Counts(BTreeMap<String, usize>);

/// No word is sung on more than this.
pub const MOST: usize = 9;

impl Counts {
    /// As saved: a word and its number on each line.
    pub fn read(text: &str) -> Self {
        let line = |l: &str| {
            let (word, n) = l.rsplit_once(' ')?;
            let n = n.parse().ok().filter(|n| (1..=MOST).contains(n))?;
            Some((word.to_string(), n))
        };
        Self(text.lines().filter_map(line).collect())
    }

    pub fn write(&self) -> String {
        self.0.iter().map(|(w, n)| format!("{w} {n}\n")).collect()
    }

    pub fn of(&self, word: &str, lang: Language) -> usize {
        let own = self.0.get(&bare(word)).copied();
        own.unwrap_or_else(|| guess(word, lang))
    }

    /// The guess itself needs no note.
    pub fn set(&mut self, word: &str, n: usize, lang: Language) {
        if n == guess(word, lang) {
            self.0.remove(&bare(word));
        } else {
            self.0.insert(bare(word), n.clamp(1, MOST));
        }
    }
}

/// The word without what stands around it.
fn bare(word: &str) -> String {
    word.trim_matches(|c: char| !c.is_alphanumeric())
        .to_lowercase()
}

fn guess(word: &str, lang: Language) -> usize {
    let sounds = sounds(word, lang);
    let vowels = sounds.iter().filter(|s| s.1 == Kind::Vowel).count();
    vowels.clamp(1, MOST)
}

/// Syllables of each word, at least one.
pub fn syllables<'a>(text: &'a str, lang: Language, own: &Counts) -> Vec<(&'a str, usize)> {
    let words = text.split_whitespace();
    let words = words.filter(|w| w.chars().any(char::is_alphanumeric));
    words.map(|w| (w, own.of(w, lang))).collect()
}

/// One line is too short to tell its language by, so say it.
pub fn count(text: &str, lang: Language, own: &Counts) -> usize {
    syllables(text, lang, own).iter().map(|w| w.1).sum()
}

/// Give new words the times of the old ones. With as many syllables, each
/// falls on the note of the one it replaces; otherwise they are spread evenly
/// over the same stretch of singing.
pub fn retime(old: &[WordTick], text: &str, lang: Language, own: &Counts) -> Vec<WordTick> {
    let new = syllables(text, lang, own);
    // The time of every old syllable. Pauses between words stay pauses.
    let mut beats: Vec<(f64, f64)> = Vec::new();
    for w in old {
        let n = count(&w.text, lang, own).max(1);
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
                text: text.to_string(),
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
        let no = Counts::default();
        let old = [tick("Slowly", 1.0, 2.0), tick("line", 3.0, 3.5)];
        let new = retime(&old, "Get up slowly", English, &no);
        assert_eq!(count("Slowly line", English, &no), 3);
        assert_eq!(count("Get up slowly", English, &no), 4);
        // Four for three: still inside, in order, over the whole stretch.
        assert_eq!((new[0].start, new[2].end), (1.0, 3.5));
        assert!(new.windows(2).all(|w| w[0].end <= w[1].start + 1e-6));
        let new = retime(&old, "Get up now!", English, &no);
        let times: Vec<_> = new.iter().map(|w| (w.start, w.end)).collect();
        assert_eq!(times, [(1.0, 1.5), (1.5, 2.0), (3.0, 3.5)]);
        assert!(
            retime(&old, " - ", English, &no).is_empty()
                && retime(&[], "Hey", English, &no).is_empty()
        );
    }

    #[test]
    fn a_corrected_word_counts_everywhere() {
        let mut own = Counts::default();
        assert_eq!(count("by the fire", English, &own), 3);
        own.set("Fire,", 2, English);
        assert_eq!(count("by the FIRE!", English, &own), 4);
        let old = [
            tick("a", 0.0, 1.0),
            tick("b", 1.0, 2.0),
            tick("c", 2.0, 3.0),
            tick("d", 5.0, 6.0),
        ];
        let new = retime(&old, "by the fire", English, &own);
        assert_eq!((new[2].start, new[2].end), (2.0, 6.0));
        assert_eq!(Counts::read(&own.write()), own);
        own.set("fire", 1, English);
        assert_eq!(own, Counts::default(), "back to the guess");
        assert_eq!(Counts::read("fire 0\nx\n 3 y\n"), Counts::default());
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
