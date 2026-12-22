//! Follow lines from one version of a song's lyrics to another, so notes and
//! progress stay on the words they belong to when the lyrics are replaced.

fn key(s: &str) -> String {
    s.chars()
        .filter(|c| c.is_alphanumeric())
        .flat_map(char::to_lowercase)
        .collect()
}

/// For each old line, its index in the new lyrics. Uses the longest common
/// subsequence, so a repeated chorus maps to the matching repeat.
pub fn line_map(old: &[&str], new: &[&str]) -> Vec<Option<usize>> {
    let a: Vec<String> = old.iter().map(|s| key(s)).collect();
    let b: Vec<String> = new.iter().map(|s| key(s)).collect();
    let (n, m) = (a.len(), b.len());
    let same = |i: usize, j: usize| !a[i].is_empty() && a[i] == b[j];
    // len[i][j] = longest match between a[i..] and b[j..]
    let mut len = vec![vec![0u32; m + 1]; n + 1];
    for i in (0..n).rev() {
        for j in (0..m).rev() {
            len[i][j] = if same(i, j) {
                len[i + 1][j + 1] + 1
            } else {
                len[i + 1][j].max(len[i][j + 1])
            };
        }
    }
    let mut out = vec![None; n];
    let (mut i, mut j) = (0, 0);
    while i < n && j < m {
        if same(i, j) {
            out[i] = Some(j);
            i += 1;
            j += 1;
        } else if len[i + 1][j] >= len[i][j + 1] {
            i += 1;
        } else {
            j += 1;
        }
    }
    out
}

/// Where to keep a note whose line is gone: right after the closest earlier
/// line that survived, so nothing the user wrote is lost.
pub fn nearest(map: &[Option<usize>], line: usize, new_len: usize) -> usize {
    let last = new_len.saturating_sub(1);
    let upto = line.min(map.len().saturating_sub(1));
    if map.is_empty() {
        return line.min(last);
    }
    (0..=upto)
        .rev()
        .find_map(|i| map[i].map(|j| (j + line - i).min(last)))
        .unwrap_or(line.min(last))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follows_lines_through_insertions_and_punctuation() {
        let old = ["Hello there", "Chorus", "Second verse", "Chorus"];
        let new = ["Intro", "hello, there!", "Chorus", "Other words", "Chorus"];
        let m = line_map(&old, &new);
        assert_eq!(m, [Some(1), Some(2), None, Some(4)]);
        assert_eq!(nearest(&m, 2, new.len()), 3);
        assert_eq!(nearest(&[None, None], 1, 1), 0);
    }
}
