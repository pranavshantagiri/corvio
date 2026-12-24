//! Learning the words of a line: some are hidden, and you fill them in.

/// How much of a line is hidden, from easy to hard.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Hide {
    /// Every few words.
    #[default]
    Gaps,
    /// The second half.
    End,
    All,
}

impl Hide {
    pub fn harder(self) -> Option<Self> {
        match self {
            Hide::Gaps => Some(Hide::End),
            Hide::End => Some(Hide::All),
            Hide::All => None,
        }
    }
}

/// One line with words to fill in, from left to right.
#[derive(Debug, Clone, Default)]
pub struct Gaps {
    pub words: Vec<String>,
    /// Which words are still hidden.
    pub hidden: Vec<bool>,
    /// Words that were shown instead of filled in.
    pub shown: usize,
    pub wrong: usize,
}

impl Gaps {
    /// `turn` picks other gaps each time.
    pub fn new(line: &str, hide: Hide, turn: usize) -> Self {
        let words: Vec<String> = line.split_whitespace().map(String::from).collect();
        // "-" and "(" are no words.
        let real: Vec<usize> = (0..words.len())
            .filter(|&i| !letters(&words[i]).is_empty())
            .collect();
        let n = real.len();
        let mut hidden = vec![false; words.len()];
        for (k, &i) in real.iter().enumerate() {
            hidden[i] = match hide {
                Hide::Gaps if n < 3 => k + 1 == n,
                Hide::Gaps => k % 3 == (turn + 1) % 3,
                Hide::End => k >= n / 2,
                Hide::All => true,
            };
        }
        Self {
            words,
            hidden,
            ..Self::default()
        }
    }

    /// The word to fill in now.
    pub fn next(&self) -> Option<usize> {
        self.hidden.iter().position(|h| *h)
    }

    pub fn done(&self) -> bool {
        self.next().is_none()
    }

    /// Try a word. `typed` words may have one slip, unless that makes them
    /// another word of the song.
    pub fn fill(&mut self, word: &str, typed: bool, song: &str) -> bool {
        let Some(i) = self.next() else { return false };
        let (a, b) = (letters(word), letters(&self.words[i]));
        let slip = || {
            let other = || song.split_whitespace().any(|w| letters(w) == a);
            b.len() > 4 && slips(&a, &b) == 1 && !other()
        };
        let right = a == b || typed && slip();
        if right {
            self.hidden[i] = false;
        } else {
            self.wrong += 1;
        }
        right
    }

    /// Show the next word instead.
    pub fn show(&mut self) {
        if let Some(i) = self.next() {
            self.hidden[i] = false;
            self.shown += 1;
        }
    }

    /// Words to choose from: the hidden ones and some of `others`, mixed so
    /// that their order gives nothing away.
    pub fn choices(&self, others: &str, extra: usize) -> Vec<String> {
        let tidy = |w: &str| {
            let w = w.trim_matches(|c: char| !c.is_alphanumeric());
            w.to_lowercase()
        };
        let mut out: Vec<String> = Vec::new();
        let hidden = self.words.iter().zip(&self.hidden).filter(|w| *w.1);
        for w in hidden.map(|w| tidy(w.0)) {
            if !out.contains(&w) {
                out.push(w);
            }
        }
        let most = out.len() + extra;
        let line: Vec<String> = self.words.iter().map(|w| letters(w)).collect();
        for w in others.split_whitespace().map(tidy) {
            if out.len() == most {
                break;
            }
            let own = letters(&w);
            if !own.is_empty() && !line.contains(&own) && !out.contains(&w) {
                out.push(w);
            }
        }
        out.sort();
        out
    }
}

/// The same words, whatever their capitals and punctuation.
pub fn same_line(a: &str, b: &str) -> bool {
    letters(a) == letters(b)
}

/// A word as it is compared: no capitals, accents or punctuation.
fn letters(word: &str) -> String {
    let lower = word.chars().flat_map(char::to_lowercase);
    lower
        .filter(|c| c.is_alphanumeric())
        .map(crate::lyrics::sounds::unaccented)
        .collect()
}

/// Letters to add, drop or change to make `a` into `b`.
fn slips(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let change = corner + (x != *y) as usize;
            corner = row[j + 1];
            row[j + 1] = change.min(row[j] + 1).min(corner + 1);
        }
    }
    row[b.len()]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hides_more_as_it_gets_harder() {
        let line = "Hello darkness, my old friend - again";
        let count = |h, turn| {
            let g = Gaps::new(line, h, turn);
            assert!(!g.hidden[5], "a dash is no word");
            g.hidden.iter().filter(|x| **x).count()
        };
        for turn in 0..3 {
            assert_eq!(count(Hide::Gaps, turn), 2);
        }
        assert_eq!((count(Hide::End, 0), count(Hide::All, 0)), (3, 6));
        for short in ["Hey", "Oh no"] {
            let g = Gaps::new(short, Hide::Gaps, 1);
            assert_eq!(g.hidden.iter().filter(|x| **x).count(), 1);
        }
        assert!(Gaps::new("...", Hide::All, 0).done());
    }

    #[test]
    fn forgives_spelling_but_not_other_words() {
        let mut g = Gaps::new("Dónde está l'amour, tomorrow", Hide::All, 0);
        assert!(g.fill("donde", true, ""));
        assert!(!g.fill("es", true, "") && g.wrong == 1);
        assert!(g.fill("ESTA", false, "") && g.fill("lamour", false, ""));
        assert!(!g.fill("tommorow", true, ""), "two slips");
        assert!(!g.fill("tomorow", false, ""), "clicked, not typed");
        assert!(g.fill("tomorow", true, "") && g.done());
        let mut g = Gaps::new("over there", Hide::End, 0);
        assert!(!g.fill("where", true, "Where are you"), "another word");
        assert!(g.fill("theer", true, "") || g.fill("thee", true, ""));
        assert!(same_line("Oh, baby!", "oh baby") && !same_line("Oh", "No"));
    }

    #[test]
    fn choices_hold_every_hidden_word() {
        let mut g = Gaps::new("Slowly, line by line", Hide::All, 0);
        let c = g.choices("Every word you learn line", 3);
        assert_eq!(c, ["by", "every", "line", "slowly", "word", "you"]);
        g.show();
        assert!(g.shown == 1 && !g.choices("", 3).contains(&"slowly".into()));
    }
}
