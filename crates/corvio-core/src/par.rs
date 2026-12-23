//! Share work that has many independent parts among a few processor cores.

use std::ops::Range;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Half the cores at most: music may be playing, and people do other things.
fn hands() -> usize {
    std::thread::available_parallelism().map_or(1, |n| (n.get() / 2).clamp(1, 8))
}

/// Do `n` jobs and give their results in order.
pub fn jobs<T: Send>(n: usize, job: impl Fn(usize) -> T + Sync) -> Vec<T> {
    let hands = hands().min(n);
    if hands < 2 {
        return (0..n).map(job).collect();
    }
    let next = AtomicUsize::new(0);
    let work = || {
        let mut done = Vec::new();
        loop {
            let i = next.fetch_add(1, Ordering::Relaxed);
            if i >= n {
                return done;
            }
            done.push((i, job(i)));
        }
    };
    let mut all: Vec<(usize, T)> = std::thread::scope(|s| {
        let others: Vec<_> = (1..hands).map(|_| s.spawn(work)).collect();
        let mut all = work();
        for o in others {
            match o.join() {
                Ok(d) => all.extend(d),
                Err(e) => std::panic::resume_unwind(e),
            }
        }
        all
    });
    all.sort_by_key(|x| x.0);
    all.into_iter().map(|x| x.1).collect()
}

/// Work out `n` values, `size` at a time. The pieces are the same on every
/// computer, and so is the result.
pub fn pieces<T: Send>(
    n: usize,
    size: usize,
    job: impl Fn(Range<usize>) -> Vec<T> + Sync,
) -> Vec<T> {
    let one = |i: usize| job(i * size..((i + 1) * size).min(n));
    let mut all = Vec::with_capacity(n);
    for p in jobs(n.div_ceil(size), one) {
        all.extend(p);
    }
    all
}

#[cfg(test)]
mod tests {
    #[test]
    fn results_come_in_order() {
        for n in [0, 1, 7, 1000] {
            let all = super::pieces(n, 3, |r| r.map(|i| i * 2).collect());
            assert_eq!(all, (0..n).map(|i| i * 2).collect::<Vec<_>>());
        }
    }
}
