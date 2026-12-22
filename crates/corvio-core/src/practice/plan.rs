//! Which lines to practise, in which order.
//!
//! A *unit* is an inclusive range of lyric lines practised as one piece.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PracticeOrder {
    /// Line 1, line 2, line 3, …
    Sequential,
    /// Backchaining (from music pedagogy): learn the *last* line first, then
    /// prepend one line at a time, always ending on already-known material.
    Backchain,
    /// Learn `n` lines individually, then sing them together; repeat.
    Chunks(usize),
}

pub type Unit = (usize, usize);

/// Units for `lines` (a sub-range of the song, inclusive).
pub fn units(lines: (usize, usize), order: PracticeOrder) -> Vec<Unit> {
    let (first, last) = lines;
    if last < first {
        return Vec::new();
    }
    match order {
        PracticeOrder::Sequential => (first..=last).map(|i| (i, i)).collect(),
        PracticeOrder::Backchain => {
            let mut out = Vec::new();
            for k in (first..=last).rev() {
                out.push((k, k));
                // Join the new line onto the next one or two already learned.
                if k < last {
                    out.push((k, (k + 2).min(last)));
                }
            }
            out
        }
        PracticeOrder::Chunks(n) => {
            let n = n.max(1);
            let mut out = Vec::new();
            let mut s = first;
            while s <= last {
                let e = (s + n - 1).min(last);
                out.extend((s..=e).map(|i| (i, i)));
                if e > s {
                    out.push((s, e));
                }
                s = e + 1;
            }
            out
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sequential() {
        assert_eq!(
            units((0, 2), PracticeOrder::Sequential),
            vec![(0, 0), (1, 1), (2, 2)]
        );
    }

    #[test]
    fn backchain_ends_on_known_material() {
        let u = units((0, 3), PracticeOrder::Backchain);
        assert_eq!(
            u,
            vec![(3, 3), (2, 2), (2, 3), (1, 1), (1, 3), (0, 0), (0, 2)]
        );
    }

    #[test]
    fn chunks() {
        let u = units((0, 4), PracticeOrder::Chunks(2));
        assert_eq!(
            u,
            vec![(0, 0), (1, 1), (0, 1), (2, 2), (3, 3), (2, 3), (4, 4)]
        );
    }
}
