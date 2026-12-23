//! What plays next. Holds only paths, so it knows nothing of files or sound.

use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Repeat {
    #[default]
    Off,
    All,
    One,
}

#[derive(Debug, Clone, Default)]
pub struct Queue {
    list: Vec<PathBuf>,
    /// Positions in `list` in the order they play. The same as the list
    /// unless shuffled.
    order: Vec<usize>,
    /// Where in `order` we are.
    at: Option<usize>,
    pub repeat: Repeat,
    shuffled: bool,
}

/// A small random number generator: the order of a playlist needs no better.
fn random(seed: &mut u64) -> usize {
    *seed ^= *seed << 13;
    *seed ^= *seed >> 7;
    *seed ^= *seed << 17;
    (*seed >> 16) as usize
}

impl Queue {
    /// Play these from now on, starting with number `first`.
    pub fn set(&mut self, list: Vec<PathBuf>, first: usize, seed: u64) {
        self.order = (0..list.len()).collect();
        self.at = (first < list.len()).then_some(first);
        self.list = list;
        if self.shuffled {
            self.shuffled = false;
            self.shuffle(true, seed);
        }
    }

    pub fn list(&self) -> &[PathBuf] {
        &self.list
    }

    /// The position in the list of what plays now.
    pub fn now(&self) -> Option<usize> {
        self.order.get(self.at?).copied()
    }

    pub fn shuffled(&self) -> bool {
        self.shuffled
    }

    /// Mix the order, or put it back. What plays now stays where it is, and
    /// every other track comes once.
    pub fn shuffle(&mut self, on: bool, seed: u64) {
        if on == self.shuffled {
            return;
        }
        self.shuffled = on;
        let now = self.now();
        self.order = (0..self.list.len()).collect();
        if !on {
            self.at = now;
            return;
        }
        if let Some(n) = now {
            self.order.swap(0, n);
            self.at = Some(0);
        }
        let first = now.is_some() as usize;
        let mut seed = seed | 1;
        for i in (first + 1..self.order.len()).rev() {
            let j = first + random(&mut seed) % (i - first + 1);
            self.order.swap(i, j);
        }
    }

    /// What comes after this track. `asked`: someone pressed Next, so
    /// "repeat one" does not hold them back.
    pub fn after(&self, asked: bool) -> Option<usize> {
        let at = self.at?;
        if self.repeat == Repeat::One && !asked {
            return Some(at);
        }
        match at + 1 {
            n if n < self.order.len() => Some(n),
            _ if self.repeat != Repeat::Off => Some(0),
            _ => None,
        }
    }

    /// The file that comes next, to get it ready early.
    pub fn peek(&self) -> Option<&Path> {
        let n = self.after(false)?;
        Some(&self.list[*self.order.get(n)?])
    }

    fn go(&mut self, to: Option<usize>) -> Option<&Path> {
        self.at = Some(to?);
        self.now().map(|i| self.list[i].as_path())
    }

    pub fn next(&mut self, asked: bool) -> Option<&Path> {
        let to = self.after(asked);
        self.go(to)
    }

    pub fn previous(&mut self) -> Option<&Path> {
        let to = match self.at? {
            0 if self.repeat != Repeat::Off => Some(self.order.len() - 1),
            0 => None,
            n => Some(n - 1),
        };
        self.go(to)
    }

    /// Go to number `i` of the list.
    pub fn jump(&mut self, i: usize) -> Option<&Path> {
        let to = self.order.iter().position(|k| *k == i);
        self.go(to)
    }

    /// Put a track at the end, or right after what plays now.
    pub fn add(&mut self, path: PathBuf, soon: bool) {
        let place = match self.now() {
            Some(n) if soon => n + 1,
            _ => self.list.len(),
        };
        self.list.insert(place, path);
        for k in &mut self.order {
            *k += (*k >= place) as usize;
        }
        let turn = match self.at {
            Some(a) if soon => a + 1,
            _ => self.order.len(),
        };
        self.order.insert(turn, place);
    }

    /// Take number `i` out of the list.
    pub fn remove(&mut self, i: usize) {
        let Some(turn) = self.order.iter().position(|k| *k == i) else {
            return;
        };
        self.list.remove(i);
        self.order.remove(turn);
        for k in &mut self.order {
            *k -= (*k > i) as usize;
        }
        // If it was playing, the one that follows takes its place when asked.
        self.at = match self.at {
            Some(a) if turn < a || turn == a && a == self.order.len() => a.checked_sub(1),
            a => a,
        };
    }

    /// Move number `from` of the list to place `to`.
    pub fn shift(&mut self, from: usize, to: usize) {
        if from >= self.list.len() || to >= self.list.len() || from == to {
            return;
        }
        let track = self.list.remove(from);
        self.list.insert(to, track);
        let moved = |k: usize| match k {
            k if k == from => to,
            k if from < k && k <= to => k - 1,
            k if to <= k && k < from => k + 1,
            k => k,
        };
        if self.shuffled {
            self.order.iter_mut().for_each(|k| *k = moved(*k));
        } else {
            self.at = self.at.map(moved);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn q(n: usize, first: usize) -> Queue {
        let mut q = Queue::default();
        q.set((0..n).map(|i| i.to_string().into()).collect(), first, 7);
        q
    }

    fn name(p: Option<&Path>) -> String {
        p.map_or("-".into(), |p| p.display().to_string())
    }

    #[test]
    fn plays_to_the_end_and_repeats() {
        let mut a = q(3, 1);
        assert_eq!(name(a.next(false)), "2");
        assert_eq!(name(a.next(false)), "-");
        assert_eq!(a.now(), Some(2));
        a.repeat = Repeat::All;
        assert_eq!(name(a.peek()), "0");
        assert_eq!(name(a.next(false)), "0");
        assert_eq!(name(a.previous()), "2");
        a.repeat = Repeat::One;
        assert_eq!(name(a.next(false)), "2");
        assert_eq!(name(a.next(true)), "0");
        let mut none = Queue::default();
        assert_eq!(name(none.next(true)), "-");
        assert_eq!(name(none.previous()), "-");
    }

    #[test]
    fn shuffle_plays_everything_once() {
        let mut a = q(20, 5);
        a.shuffle(true, 99);
        assert_eq!(a.now(), Some(5));
        let mut seen = vec![5];
        while a.next(false).is_some() {
            seen.push(a.now().unwrap());
        }
        assert_ne!(seen[1..6], [0, 1, 2, 3, 4]);
        seen.sort();
        assert_eq!(seen, (0..20).collect::<Vec<_>>());
        let last = a.now().unwrap();
        a.shuffle(false, 0);
        assert_eq!(a.now(), Some(last));
    }

    #[test]
    fn changes_keep_the_place() {
        for shuffled in [false, true] {
            let mut a = q(4, 1);
            a.shuffle(shuffled, 3);
            a.add("soon".into(), true);
            assert_eq!(name(a.peek()), "soon");
            assert_eq!(a.now(), Some(1));
            a.add("last".into(), false);
            assert_eq!(a.list().len(), 6);
            a.remove(0);
            assert_eq!(a.now(), Some(0));
            assert_eq!(a.list()[0], Path::new("1"));
            a.shift(0, 3);
            assert_eq!(a.now(), Some(3));
            assert_eq!(a.list()[3], Path::new("1"));
            assert_eq!(name(a.jump(0)), "soon");
            // Each still comes exactly once.
            let mut o = a.order.clone();
            o.sort();
            assert_eq!(o, [0, 1, 2, 3, 4]);
        }
        let mut a = q(2, 1);
        a.remove(1);
        assert_eq!(a.now(), Some(0));
        a.remove(0);
        assert_eq!(a.now(), None);
    }
}
