//! Japanese kana and Korean in Latin letters, by rule, close to how they are
//! sung. Kanji and Chinese need a dictionary of readings and stay as they are.

/// None if there is nothing to write differently.
pub fn romanise(text: &str) -> Option<String> {
    let c: Vec<char> = text.chars().collect();
    let mut out = String::new();
    let (mut i, mut found) = (0, false);
    while i < c.len() {
        let hangul = c[i..].iter().take_while(|c| is_hangul(**c)).count();
        let kana = c[i..].iter().take_while(|c| is_kana(**c)).count();
        if hangul > 0 {
            korean(&c[i..i + hangul], &mut out);
        } else if kana > 0 {
            japanese(&c[i..i + kana], &mut out);
        } else {
            out.push(c[i]);
        }
        found |= hangul + kana > 0;
        i += (hangul + kana).max(1);
    }
    found.then_some(out)
}

fn is_hangul(c: char) -> bool {
    ('가'..='힣').contains(&c)
}

fn is_kana(c: char) -> bool {
    ('ぁ'..='ゖ').contains(&c) || ('ァ'..='ヶ').contains(&c) || c == 'ー'
}

const KANA: &str = "あa いi うu えe おo かka きki くku けke こko がga ぎgi ぐgu げge ごgo \
    さsa しshi すsu せse そso ざza じji ずzu ぜze ぞzo たta ちchi つtsu てte とto \
    だda ぢji づzu でde どdo なna にni ぬnu ねne のno はha ひhi ふfu へhe ほho \
    ばba びbi ぶbu べbe ぼbo ぱpa ぴpi ぷpu ぺpe ぽpo まma みmi むmu めme もmo \
    やya ゆyu よyo らra りri るru れre ろro わwa ゐi ゑe をo んn ゔvu \
    ぁa ぃi ぅu ぇe ぉo ゃya ゅyu ょyo ゎwa ゕka ゖke";

fn japanese(text: &[char], out: &mut String) {
    let plain = |c: char| match c {
        'ァ'..='ヶ' => char::from_u32(c as u32 - 0x60).unwrap_or(c),
        _ => c,
    };
    let read = |c: char| {
        let mut all = KANA.split_whitespace();
        all.find_map(|k| k.strip_prefix(c)).unwrap_or_default()
    };
    let mut double = false;
    for (i, c) in text.iter().map(|c| plain(*c)).enumerate() {
        if c == 'っ' {
            double = true;
            continue;
        }
        if c == 'ー' {
            // The vowel before it goes on.
            if let Some(v) = out.chars().last().filter(|v| "aeiou".contains(*v)) {
                out.push(v);
            }
            continue;
        }
        let r = read(c);
        let small = "ぁぃぅぇぉゃゅょゎ".contains(c) && i > 0;
        if small && out.ends_with(['i', 'u', 'e', 'o']) {
            let before = out.pop().unwrap_or_default();
            let soft = out.ends_with("sh") || out.ends_with("ch") || out.ends_with('j');
            match (r.strip_prefix('y'), before) {
                // しゃ sha, but きゃ kya.
                (Some(v), 'i') if soft => out.push_str(v),
                // ヴァ va, ファ fa, ティ ti; ウィ wi.
                (None, 'u') if out.ends_with(|c: char| c.is_ascii_alphabetic()) => out.push_str(r),
                (None, 'u') => {
                    out.push('w');
                    out.push_str(r);
                }
                _ => out.push_str(r),
            }
            continue;
        }
        if std::mem::take(&mut double) {
            // まっちゃ matcha.
            let first = if r.starts_with("ch") {
                "t"
            } else {
                r.get(..1).unwrap_or("")
            };
            if !first.is_empty() && !"aeiou".contains(first) {
                out.push_str(first);
            }
        }
        // しんよう shin'you is not しにょう.
        if i > 0 && plain(text[i - 1]) == 'ん' && r.starts_with(['a', 'i', 'u', 'e', 'o', 'y']) {
            out.push('\'');
        }
        out.push_str(r);
    }
}

const FIRST: [&str; 19] = [
    "g", "kk", "n", "d", "tt", "r", "m", "b", "pp", "s", "ss", "", "j", "jj", "ch", "k", "t", "p",
    "h",
];
const VOWEL: [&str; 21] = [
    "a", "ae", "ya", "yae", "eo", "e", "yeo", "ye", "o", "wa", "wae", "oe", "yo", "u", "wo", "we",
    "wi", "yu", "eu", "ui", "i",
];
/// For each final: what is heard at the end of a syllable, what is left of it
/// before a vowel, and which first consonant the next syllable then gets.
const LAST: [(&str, &str, usize); 28] = [
    ("", "", 11),
    ("k", "", 0),
    ("k", "", 1),
    ("k", "k", 9),
    ("n", "", 2),
    ("n", "n", 12),
    ("n", "", 2),
    ("t", "", 3),
    ("l", "", 5),
    ("k", "l", 0),
    ("m", "l", 6),
    ("l", "l", 7),
    ("l", "l", 9),
    ("l", "l", 16),
    ("p", "l", 17),
    ("l", "", 5),
    ("m", "", 6),
    ("p", "", 7),
    ("p", "p", 9),
    ("t", "", 9),
    ("t", "", 10),
    ("ng", "ng", 11),
    ("t", "", 12),
    ("t", "", 14),
    ("t", "", 15),
    ("t", "", 16),
    ("p", "", 17),
    ("", "", 11),
];
// Numbers of consonants, as first of a syllable.
const G: usize = 0;
const N: usize = 2;
const D: usize = 3;
const R: usize = 5;
const M: usize = 6;
const S: usize = 9;
const SS: usize = 10;
const NONE: usize = 11;
const J: usize = 12;
const CH: usize = 14;
const K: usize = 15;
const T: usize = 16;
const P: usize = 17;
const H: usize = 18;

fn korean(text: &[char], out: &mut String) {
    let mut parts: Vec<[usize; 3]> = text
        .iter()
        .map(|c| {
            let n = *c as usize - '가' as usize;
            [n / 588, n % 588 / 28, n % 28]
        })
        .collect();
    for i in 0..parts.len() {
        let [first, vowel, last] = parts[i];
        let after_l = out.ends_with('l') && i > 0 && first == R;
        out.push_str(if after_l { "l" } else { FIRST[first] });
        out.push_str(VOWEL[vowel]);
        let Some(next) = parts.get_mut(i + 1) else {
            out.push_str(LAST[last].0);
            continue;
        };
        let (mut end, left, moved) = LAST[last];
        // ㅎ alone or behind ㄴ and ㄹ.
        let breath = matches!(last, 6 | 15 | 27);
        match (end, next[0]) {
            _ if last == 0 => {}
            (_, NONE) if last != 21 => {
                end = left;
                // 같이 gachi, 굳이 guji.
                next[0] = match (moved, next[1]) {
                    (D, 20) => J,
                    (T, 20) => CH,
                    _ => moved,
                };
            }
            (_, G) if breath => next[0] = K,
            (_, D) if breath => next[0] = T,
            (_, J) if breath => next[0] = CH,
            (_, S) if breath => next[0] = SS,
            ("", N) => end = "n",
            ("k", H) => (end, next[0]) = ("", K),
            ("p", H) => (end, next[0]) = ("", P),
            ("t", H) => (end, next[0]) = ("", if last == 22 { CH } else { T }),
            ("k", N | M) => end = "ng",
            ("t", N | M) => end = "n",
            ("p", N | M) => end = "m",
            ("n", R) => end = "l",
            ("l", N) => next[0] = R,
            ("k", R) => (end, next[0]) = ("ng", N),
            ("t", R) => (end, next[0]) = ("n", N),
            ("p", R) => (end, next[0]) = ("m", N),
            ("m" | "ng", R) => next[0] = N,
            _ => {}
        }
        out.push_str(end);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kana_and_hangul_are_written_as_sung() {
        for (from, to) in [
            ("さくら", "sakura"),
            ("きって", "kitte"),
            ("まっちゃ", "matcha"),
            ("きょう", "kyou"),
            ("しゃしん", "shashin"),
            ("しんよう", "shin'you"),
            ("コーヒー", "koohii"),
            ("ファイト", "faito"),
            ("パーティー", "paatii"),
            ("ウィンク", "winku"),
            ("愛してる", "愛shiteru"),
            ("사랑해", "saranghae"),
            ("안녕하세요", "annyeonghaseyo"),
            ("감사합니다", "gamsahamnida"),
            ("한국어", "hangugeo"),
            ("신라", "silla"),
            ("설날", "seollal"),
            ("독립문", "dongnimmun"),
            ("좋아", "joa"),
            ("좋다", "jota"),
            ("않고", "anko"),
            ("같이", "gachi"),
            ("읽어", "ilgeo"),
            ("없어", "eopseo"),
            ("축하", "chuka"),
            ("별 love", "byeol love"),
        ] {
            assert_eq!(romanise(from).as_deref(), Some(to), "{from}");
        }
        assert_eq!(romanise("Bonjour 你好"), None);
    }
}
