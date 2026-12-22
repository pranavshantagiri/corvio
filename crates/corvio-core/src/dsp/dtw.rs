//! Dynamic Time Warping: aligns two sequences that unfold at different
//! speeds (you sang it slower, rushed the second half, …) and returns the
//! cheapest monotonic alignment.

pub struct Alignment {
    /// Sum of local costs along the path.
    pub cost: f32,
    /// `(i, j)` index pairs from `(0,0)` to `(n-1, m-1)`.
    pub path: Vec<(usize, usize)>,
}

impl Alignment {
    pub fn mean_cost(&self) -> f32 {
        self.cost / self.path.len().max(1) as f32
    }
}

/// Standard DTW with steps (1,0), (0,1), (1,1). `O(n·m)` time and memory,
/// fine for a lyric line (a few hundred pitch frames each).
pub fn dtw<A, B>(a: &[A], b: &[B], cost: impl Fn(&A, &B) -> f32) -> Option<Alignment> {
    let (n, m) = (a.len(), b.len());
    if n == 0 || m == 0 {
        return None;
    }
    let idx = |i: usize, j: usize| i * m + j;
    let mut acc = vec![f32::INFINITY; n * m];
    for i in 0..n {
        for j in 0..m {
            let c = cost(&a[i], &b[j]);
            let prev = if i == 0 && j == 0 {
                0.0
            } else {
                let mut p = f32::INFINITY;
                if i > 0 {
                    p = p.min(acc[idx(i - 1, j)]);
                }
                if j > 0 {
                    p = p.min(acc[idx(i, j - 1)]);
                }
                if i > 0 && j > 0 {
                    p = p.min(acc[idx(i - 1, j - 1)]);
                }
                p
            };
            acc[idx(i, j)] = c + prev;
        }
    }
    // Backtrack.
    let (mut i, mut j) = (n - 1, m - 1);
    let mut path = vec![(i, j)];
    while i > 0 || j > 0 {
        let (ni, nj) = if i == 0 {
            (0, j - 1)
        } else if j == 0 {
            (i - 1, 0)
        } else {
            let diag = acc[idx(i - 1, j - 1)];
            let up = acc[idx(i - 1, j)];
            let left = acc[idx(i, j - 1)];
            if diag <= up && diag <= left {
                (i - 1, j - 1)
            } else if up <= left {
                (i - 1, j)
            } else {
                (i, j - 1)
            }
        };
        i = ni;
        j = nj;
        path.push((i, j));
    }
    path.reverse();
    Some(Alignment {
        cost: acc[idx(n - 1, m - 1)],
        path,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identical_sequences_cost_zero_diagonal() {
        let a = [1.0f32, 2.0, 3.0, 4.0];
        let al = dtw(&a, &a, |x, y| (x - y).abs()).unwrap();
        assert_eq!(al.cost, 0.0);
        assert_eq!(al.path, vec![(0, 0), (1, 1), (2, 2), (3, 3)]);
    }

    #[test]
    fn time_stretched_copy_aligns_at_zero_cost() {
        let a = [1.0f32, 2.0, 3.0];
        let b = [1.0f32, 1.0, 2.0, 2.0, 3.0, 3.0];
        let al = dtw(&a, &b, |x, y| (x - y).abs()).unwrap();
        assert_eq!(al.cost, 0.0);
        assert_eq!(al.path.first(), Some(&(0, 0)));
        assert_eq!(al.path.last(), Some(&(2, 5)));
    }
}
