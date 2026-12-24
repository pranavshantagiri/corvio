//! What a word roughly sounds like, from its spelling.
//!
//! The word finder only needs the same sound to get the same name throughout
//! a song, so rough rules are enough. Languages without rules of their own
//! use their letters, which works for any alphabet.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Vowel,
    Consonant,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Language {
    English,
    French,
    German,
    Spanish,
    Other,
}

/// Guess the language from its commonest words.
pub fn language<'a>(words: impl Iterator<Item = &'a str>) -> Language {
    use Language::*;
    let lists = [
        (
            English,
            " the you and i my to of is it me your that i'm don't we for with be on ",
        ),
        (
            French,
            " le la les je tu et est pas que de des un une mon dans pour c'est nous qui ",
        ),
        (
            German,
            " der die das ich du und ist nicht ein eine mein wir zu mit auf den es dich mich ",
        ),
        (
            Spanish,
            " el la los que de y en un una mi no se tu por con te es lo yo para ",
        ),
    ];
    let (mut hits, mut total) = ([0usize; 4], 0usize);
    for w in words {
        let w = w.to_lowercase().replace('’', "'");
        let w = format!(" {} ", w.trim_matches(|c: char| !c.is_alphanumeric()));
        total += 1;
        for (h, l) in hits.iter_mut().zip(&lists) {
            *h += l.1.contains(&w) as usize;
        }
    }
    let best = (0..4).max_by_key(|&i| hits[i]).unwrap_or(0);
    if hits[best] * 10 > total {
        lists[best].0
    } else {
        Other
    }
}

/// Spellings and their sounds, longest first where one contains another.
/// `$` marks the end of the word and `^` its start. Sounds are split by
/// spaces; those that start with a vowel are vowels.
type Rules = &'static [(&'static str, &'static str)];

const ENGLISH_WORDS: Rules = &[
    ("the", "th uh"),
    ("a", "uh"),
    ("i", "ai"),
    ("you", "y uu"),
    ("to", "t uu"),
    ("too", "t uu"),
    ("two", "t uu"),
    ("do", "d uu"),
    ("who", "h uu"),
    ("of", "uh v"),
    ("was", "w uh z"),
    ("what", "w uh t"),
    ("one", "w uh n"),
    ("once", "w uh n s"),
    ("love", "l uh v"),
    ("come", "k uh m"),
    ("some", "s uh m"),
    ("done", "d uh n"),
    ("me", "m ii"),
    ("we", "w ii"),
    ("he", "h ii"),
    ("she", "sh ii"),
    ("be", "b ii"),
    ("no", "n ou"),
    ("go", "g ou"),
    ("so", "s ou"),
    ("know", "n ou"),
    ("have", "h ae v"),
    ("give", "g ih v"),
    ("live", "l ih v"),
    ("are", "ar"),
    ("were", "w er"),
    ("your", "y or"),
    ("there", "th eh r"),
    ("their", "th eh r"),
    ("where", "w eh r"),
    ("they", "th ei"),
    ("said", "s eh d"),
    ("been", "b ih n"),
    ("eyes", "ai z"),
    ("heart", "h ar t"),
    ("could", "k uu d"),
    ("would", "w uu d"),
    ("should", "sh uu d"),
    ("through", "th r uu"),
    ("though", "th ou"),
    ("our", "au er"),
    ("don't", "d ou n t"),
    ("won't", "w ou n t"),
    ("every", "eh v r ii"),
    ("people", "p ii p l"),
    ("world", "w er l d"),
    ("again", "uh g eh n"),
    ("says", "s eh z"),
    ("any", "eh n ii"),
    ("many", "m eh n ii"),
];

const ENGLISH: Rules = &[
    ("tion", "sh uh n"),
    ("ought", "oo t"),
    ("aught", "oo t"),
    ("ough", "uh f"),
    ("igh", "ai"),
    ("eigh", "ei"),
    ("^kn", "n"),
    ("^wr", "r"),
    ("wh", "w"),
    ("gh", ""),
    ("mb$", "m"),
    ("dge", "j"),
    ("tch", "ch"),
    ("ch", "ch"),
    ("sh", "sh"),
    ("th", "th"),
    ("ph", "f"),
    ("ck", "k"),
    ("ng", "ng"),
    ("qu", "k w"),
    ("ee", "ii"),
    ("ea", "ii"),
    ("ie", "ii"),
    ("ai", "ei"),
    ("ay", "ei"),
    ("ey$", "ii"),
    ("oa", "ou"),
    ("oo", "uu"),
    ("ou", "au"),
    ("ow$", "ou"),
    ("ow", "au"),
    ("oi", "oi"),
    ("oy", "oi"),
    ("ew", "uu"),
    ("ue", "uu"),
    ("au", "oo"),
    ("aw", "oo"),
    ("all", "oo l"),
    ("alk", "oo k"),
    ("ar", "ar"),
    ("er", "er"),
    ("ir", "er"),
    ("ur", "er"),
    ("or", "or"),
    ("ce", "s eh"),
    ("ci", "s ih"),
    ("cy", "s ii"),
    ("ge$", "j"),
    ("ed$", "d"),
    ("es$", "z"),
    ("e$", ""),
    ("^y", "y"),
    ("y$", "ii"),
    ("a", "ae"),
    ("e", "eh"),
    ("i", "ih"),
    ("o", "o"),
    ("u", "uh"),
    ("y", "ih"),
    ("c", "k"),
    ("x", "k s"),
];

const FRENCH: Rules = &[
    ("eau", "o"),
    ("aux", "o"),
    ("au", "o"),
    ("oin", "w in"),
    ("ien", "y in"),
    ("oi", "w a"),
    ("oy", "w a"),
    ("ouille", "u y"),
    ("eille", "eh y"),
    ("aille", "a y"),
    ("ille", "i y"),
    ("oeu", "eu"),
    ("œu", "eu"),
    ("ou", "u"),
    ("eu", "eu"),
    ("ain", "in"),
    ("ein", "in"),
    ("aient$", "eh"),
    ("ai", "eh"),
    ("ei", "eh"),
    ("ent$", ""),
    ("tion", "s y on"),
    ("er$", "e"),
    ("ez$", "e"),
    ("es$", ""),
    ("e$", ""),
    ("gn", "n y"),
    ("ch", "sh"),
    ("ph", "f"),
    ("th", "t"),
    ("qu", "k"),
    ("gu", "g"),
    ("ge", "j e"),
    ("gi", "j i"),
    ("ce", "s e"),
    ("ci", "s i"),
    ("ann", "a n"),
    ("enn", "eh n"),
    ("onn", "o n"),
    ("omm", "o m"),
    ("an", "an"),
    ("am", "an"),
    ("en", "an"),
    ("em", "an"),
    ("on", "on"),
    ("om", "on"),
    ("in", "in"),
    ("im", "in"),
    ("un", "in"),
    ("u", "ü"),
    ("y", "i"),
    ("h", ""),
    ("c", "k"),
    ("s$", ""),
    ("t$", ""),
    ("d$", ""),
    ("x$", ""),
    ("p$", ""),
];

const GERMAN: Rules = &[
    ("tsch", "ch"),
    ("sch", "sh"),
    ("^st", "sh t"),
    ("^sp", "sh p"),
    ("ch", "ch"),
    ("ck", "k"),
    ("ph", "f"),
    ("qu", "k v"),
    ("ng", "ng"),
    ("ei", "ai"),
    ("ai", "ai"),
    ("ie", "i"),
    ("eu", "oi"),
    ("äu", "oi"),
    ("au", "au"),
    ("ah", "a"),
    ("eh", "e"),
    ("ih", "i"),
    ("oh", "o"),
    ("uh", "u"),
    ("er$", "ar"),
    ("ä", "e"),
    ("w", "v"),
    ("v", "f"),
    ("z", "t s"),
    ("y", "ü"),
    ("ß", "s"),
];

const SPANISH: Rules = &[
    ("que", "k e"),
    ("qui", "k i"),
    ("gue", "g e"),
    ("gui", "g i"),
    ("ch", "ch"),
    ("ll", "y"),
    ("ñ", "n y"),
    ("ce", "s e"),
    ("ci", "s i"),
    ("ge", "j e"),
    ("gi", "j i"),
    ("y$", "i"),
    ("^y", "y"),
    ("z", "s"),
    ("v", "b"),
    ("h", ""),
    ("c", "k"),
    ("x", "k s"),
];

const OTHER: Rules = &[
    ("sch", "sh"),
    ("sh", "sh"),
    ("ch", "ch"),
    ("th", "th"),
    ("ph", "f"),
    ("ck", "k"),
    ("qu", "k"),
    ("c", "k"),
];

fn plain(c: char, german: bool) -> char {
    match c {
        '’' => '\'',
        'á' | 'à' | 'â' | 'ã' | 'å' => 'a',
        'é' | 'è' | 'ê' | 'ë' => 'e',
        'í' | 'ì' | 'î' | 'ï' => 'i',
        'ó' | 'ò' | 'ô' | 'õ' => 'o',
        'ú' | 'ù' | 'û' => 'u',
        'ü' if !german => 'u',
        'ç' => 's',
        c => c,
    }
}

/// A letter without its accent, for comparing.
pub(crate) fn unaccented(c: char) -> char {
    match c {
        'ä' => 'a',
        'ö' => 'o',
        'ñ' => 'n',
        'ç' => 'c',
        c => plain(c, false),
    }
}

fn is_vowel(c: char) -> bool {
    "aeiouäöüœæ".contains(c) || (!c.is_ascii_alphabetic() && c != 'ß' && c != 'ñ')
}

/// The sounds of a word, in order. Never empty.
pub fn sounds(word: &str, language: Language) -> Vec<(String, Kind)> {
    let lower = word.to_lowercase();
    let text: Vec<char> = lower
        .chars()
        .map(|c| plain(c, language == Language::German))
        .filter(|c| c.is_alphanumeric() || *c == '\'')
        .collect();
    let mut found: Vec<String> = Vec::new();
    let add = |s: &str, found: &mut Vec<String>| {
        found.extend(s.split(' ').filter(|x| !x.is_empty()).map(String::from))
    };
    let whole: String = text.iter().collect();
    let whole = whole.trim_matches('\'');
    let known = ENGLISH_WORDS.iter().find(|(w, _)| *w == whole);
    if let Some((_, s)) = known.filter(|_| language == Language::English) {
        add(s, &mut found);
    } else {
        let rules = match language {
            Language::English => ENGLISH,
            Language::French => FRENCH,
            Language::German => GERMAN,
            Language::Spanish => SPANISH,
            Language::Other => OTHER,
        };
        let w: Vec<char> = text.iter().copied().filter(|c| *c != '\'').collect();
        let mut i = 0;
        while i < w.len() {
            // "time", "alone": the last e makes the vowel before it long.
            if language == Language::English
                && i + 3 == w.len()
                && w[i + 2] == 'e'
                && is_vowel(w[i])
                && !is_vowel(w[i + 1])
                && w[i + 1] != 'r'
                && (i == 0 || !is_vowel(w[i - 1]))
            {
                let long = match w[i] {
                    'a' => "ei",
                    'i' => "ai",
                    'o' => "ou",
                    'e' => "ii",
                    _ => "uu",
                };
                found.push(long.into());
                i += 1;
                continue;
            }
            let hit = rules.iter().find_map(|(from, to)| {
                let (body, start) = match from.strip_prefix('^') {
                    Some(b) => (b, true),
                    None => (*from, false),
                };
                let (body, end) = match body.strip_suffix('$') {
                    Some(b) => (b, true),
                    None => (body, false),
                };
                let n = body.chars().count();
                let fits = i + n <= w.len()
                    && (!start || i == 0)
                    && (!end || i + n == w.len() && i > 0)
                    && body.chars().zip(&w[i..]).all(|(a, b)| a == *b);
                fits.then_some((n, *to))
            });
            match hit {
                Some((n, to)) => {
                    add(to, &mut found);
                    i += n;
                }
                None => {
                    found.push(w[i].to_string());
                    i += 1;
                }
            }
        }
    }
    // A doubled letter is one sound.
    found.dedup();
    if found.is_empty() {
        found.push("?".into());
    }
    found
        .into_iter()
        .map(|s| {
            let vowel = s.chars().next().is_some_and(is_vowel);
            (s, if vowel { Kind::Vowel } else { Kind::Consonant })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn say(word: &str, l: Language) -> String {
        let s: Vec<String> = sounds(word, l).into_iter().map(|x| x.0).collect();
        s.join(" ")
    }

    #[test]
    fn spells_words_out() {
        use Language::*;
        assert_eq!(say("Night,", English), "n ai t");
        assert_eq!(say("time", English), "t ai m");
        assert_eq!(say("don’t", English), "d ou n t");
        assert_eq!(say("through", English), "th r uu");
        assert_eq!(say("beaux", French), "b o");
        assert_eq!(say("Schweigen", German), "sh v ai g e n");
        assert_eq!(say("llueve", Spanish), "y u e b e");
        assert_eq!(say("любовь", Other).split(' ').count(), 6);
        assert_eq!(say("愛", Other), "愛");
        assert_eq!(say("...", Other), "?");
    }

    #[test]
    fn tells_languages_apart() {
        let guess = |t: &str| language(t.split_whitespace());
        assert_eq!(guess("You and I, we don't know the way"), Language::English);
        assert_eq!(guess("je ne sais pas que tu es la"), Language::French);
        assert_eq!(
            guess("ich will nicht mit dir und der Nacht"),
            Language::German
        );
        assert_eq!(guess("yo no se que te dije en la noche"), Language::Spanish);
        assert_eq!(guess("minä rakastan sinua aina"), Language::Other);
        assert_eq!(guess(""), Language::Other);
    }
}
