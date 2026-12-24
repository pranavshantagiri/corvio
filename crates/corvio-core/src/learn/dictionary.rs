//! Offline dictionary built from Wiktionary.
//!
//! Load a per-language JSONL dump from https://kaikki.org (machine-readable
//! Wiktionary; e.g. "Spanish words"). Each line is one entry:
//! `{"word": "...", "pos": "noun", "senses": [{"glosses": ["..."]}], ...}`.
//! No AI: lookups are exact, with case-folding and a few cheap fallbacks.

use std::collections::HashMap;
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::path::Path;

use anyhow::{Context, Result};
use serde::Deserialize;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug, Clone)]
pub struct Entry {
    pub word: String,
    pub pos: String,
    pub glosses: Vec<String>,
    /// How it is spoken, in phonetic letters.
    pub ipa: Option<String>,
}

#[derive(Deserialize)]
struct RawSound {
    #[serde(default)]
    ipa: Option<String>,
}

#[derive(Deserialize)]
struct RawSense {
    #[serde(default)]
    glosses: Vec<String>,
}

#[derive(Deserialize)]
struct RawEntry {
    word: String,
    #[serde(default)]
    pos: String,
    #[serde(default)]
    senses: Vec<RawSense>,
    #[serde(default)]
    sounds: Vec<RawSound>,
}

#[derive(Default)]
pub struct Dictionary {
    entries: HashMap<String, Vec<Entry>>,
    pub source: String,
}

impl Dictionary {
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn load_kaikki(path: &Path) -> Result<Self> {
        let f = File::open(path).with_context(|| format!("opening {}", path.display()))?;
        let mut dict = Dictionary {
            source: path.display().to_string(),
            ..Default::default()
        };
        for line in BufReader::new(f).lines() {
            let line = line?;
            // Skip malformed lines rather than failing a 500 MB import.
            let Ok(raw) = serde_json::from_str::<RawEntry>(&line) else {
                continue;
            };
            let glosses: Vec<String> = raw
                .senses
                .into_iter()
                .flat_map(|s| s.glosses)
                .take(5)
                .collect();
            if glosses.is_empty() {
                continue;
            }
            dict.insert(Entry {
                word: raw.word,
                pos: raw.pos,
                glosses,
                ipa: raw.sounds.into_iter().find_map(|s| s.ipa),
            });
        }
        Ok(dict)
    }

    pub fn insert(&mut self, e: Entry) {
        self.entries
            .entry(e.word.to_lowercase())
            .or_default()
            .push(e);
    }

    /// Exact (case-folded) match, then with apostrophes/elision stripped
    /// (French "l'amour" → "amour", English "dreamin'" → "dreamin"/"dreaming").
    pub fn lookup(&self, word: &str) -> Vec<&Entry> {
        let w = word.to_lowercase();
        let mut tries = vec![w.clone()];
        if let Some((_, rest)) = w.split_once(['\'', '’']) {
            if !rest.is_empty() {
                tries.push(rest.to_string());
            }
        }
        let trimmed = w.trim_end_matches(['\'', '’']);
        if trimmed != w {
            tries.push(trimmed.to_string());
            tries.push(format!("{trimmed}g"));
        }
        for t in tries {
            if let Some(v) = self.entries.get(&t) {
                return v.iter().collect();
            }
        }
        Vec::new()
    }
}

/// Split a lyric line into words (Unicode-aware; keeps apostrophes inside
/// words). Languages without spaces (Japanese, Chinese) come out as one
/// token per run of script; a proper segmenter is a later plugin.
pub fn tokenize(line: &str) -> Vec<String> {
    line.unicode_words().map(str::to_string).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lookup_with_fallbacks() {
        let mut d = Dictionary::default();
        d.insert(Entry {
            word: "amour".into(),
            pos: "noun".into(),
            glosses: vec!["love".into()],
            ipa: Some("/a.muʁ/".into()),
        });
        d.insert(Entry {
            word: "dreaming".into(),
            pos: "verb".into(),
            glosses: vec!["having dreams".into()],
            ipa: None,
        });
        assert_eq!(d.lookup("Amour")[0].glosses[0], "love");
        assert_eq!(d.lookup("l'amour")[0].glosses[0], "love");
        assert_eq!(d.lookup("dreamin'")[0].word, "dreaming");
        assert!(d.lookup("nope").is_empty());
    }

    #[test]
    fn parses_kaikki_jsonl() {
        let dir = std::env::temp_dir().join("corvio_dict_test.jsonl");
        std::fs::write(
            &dir,
            "{\"word\":\"corazón\",\"pos\":\"noun\",\"senses\":[{\"glosses\":[\"heart\"]}],\"sounds\":[{\"audio\":\"x\"},{\"ipa\":\"/koɾaˈθon/\"}]}\nnot json\n",
        )
        .unwrap();
        let d = Dictionary::load_kaikki(&dir).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d.lookup("corazón")[0].ipa.as_deref(), Some("/koɾaˈθon/"));
        assert_eq!(d.lookup("Corazón")[0].glosses, vec!["heart".to_string()]);
    }

    #[test]
    fn tokenizes_words() {
        assert_eq!(
            tokenize("Don't stop, me now!"),
            vec!["Don't", "stop", "me", "now"]
        );
    }
}
