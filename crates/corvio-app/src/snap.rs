//! How separate windows stick to each other and to the edge of the screen.

use egui::{Rect, Vec2};

/// How near an edge has to be to pull a window in, in points.
pub const PULL: f32 = 10.0;

/// Where a window dragged to `moved` should go: against the nearest edge of
/// another window or of the screen, separately across and down.
pub fn snap(moved: Rect, others: &[Rect], screen: Rect) -> Rect {
    let across = |from: f32, to: f32, a: (f32, f32), b: (f32, f32)| {
        // Edges only pull windows that are beside each other.
        (a.0 < b.1 + PULL && b.0 < a.1 + PULL).then_some(to - from)
    };
    let (mut x, mut y) = (Vec::new(), Vec::new());
    let (h, v) = ((moved.left(), moved.right()), (moved.top(), moved.bottom()));
    for o in others {
        let (oh, ov) = ((o.left(), o.right()), (o.top(), o.bottom()));
        for (from, to) in [(h.0, oh.1), (h.1, oh.0), (h.0, oh.0), (h.1, oh.1)] {
            x.extend(across(from, to, v, ov));
        }
        for (from, to) in [(v.0, ov.1), (v.1, ov.0), (v.0, ov.0), (v.1, ov.1)] {
            y.extend(across(from, to, h, oh));
        }
    }
    x.extend([screen.left() - h.0, screen.right() - h.1]);
    y.extend([screen.top() - v.0, screen.bottom() - v.1]);
    let nearest = |all: Vec<f32>| {
        let near = all.into_iter().filter(|d| d.abs() <= PULL);
        near.min_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(0.0)
    };
    moved.translate(Vec2::new(nearest(x), nearest(y)))
}

/// Do these windows share an edge?
fn docked(a: Rect, b: Rect) -> bool {
    let near = |x: f32, y: f32| (x - y).abs() < 1.5;
    let beside = a.top() < b.bottom() && b.top() < a.bottom();
    let above = a.left() < b.right() && b.left() < a.right();
    beside && (near(a.left(), b.right()) || near(a.right(), b.left()))
        || above && (near(a.top(), b.bottom()) || near(a.bottom(), b.top()))
}

/// The windows docked to window `i`, directly or through others, with itself.
pub fn group(all: &[Rect], i: usize) -> Vec<usize> {
    let mut found = vec![i];
    let mut k = 0;
    while k < found.len() {
        let a = all[found[k]];
        for (j, b) in all.iter().enumerate() {
            if !found.contains(&j) && docked(a, *b) {
                found.push(j);
            }
        }
        k += 1;
    }
    found
}

/// Change the height of window `i` and move what is docked below it.
pub fn resize(all: &mut [Rect], i: usize, height: f32) {
    let old = all[i];
    let by = height - old.height();
    // Everything that hangs from its lower edge, and from those in turn.
    let mut below = vec![i];
    let mut k = 0;
    while k < below.len() {
        let a = all[below[k]];
        for (j, b) in all.iter().enumerate() {
            let hangs =
                (b.top() - a.bottom()).abs() < 1.5 && a.left() < b.right() && b.left() < a.right();
            if hangs && !below.contains(&j) {
                below.push(j);
            }
        }
        k += 1;
    }
    for &j in &below[1..] {
        all[j] = all[j].translate(Vec2::new(0.0, by));
    }
    all[i].max.y = old.top() + height;
}

/// Bring a window back if too little of it is on the screen to take hold of.
pub fn keep_on(screen: Rect, w: Rect) -> Rect {
    let seen = w.intersect(screen);
    let title = w.top() >= screen.top() - 1.0 && w.top() < screen.bottom() - 20.0;
    if title && seen.width() > 60.0 {
        return w;
    }
    let max = (screen.max - w.size()).max(screen.min);
    Rect::from_min_size(w.min.clamp(screen.min, max), w.size())
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::pos2;

    fn r(x: f32, y: f32, w: f32, h: f32) -> Rect {
        Rect::from_min_size(pos2(x, y), Vec2::new(w, h))
    }
    const SCREEN: Rect = Rect {
        min: pos2(0.0, 0.0),
        max: pos2(1920.0, 1040.0),
    };

    #[test]
    fn windows_snap_to_each_other_and_the_screen() {
        let player = r(500.0, 300.0, 400.0, 200.0);
        // Below, a little off in both directions.
        let list = snap(r(494.0, 507.0, 400.0, 300.0), &[player], SCREEN);
        assert_eq!(list.min, pos2(500.0, 500.0));
        // Too far to be pulled.
        let far = r(520.0, 530.0, 400.0, 300.0);
        assert_eq!(snap(far, &[player], SCREEN), far);
        // In line with it but far below: only the screen counts.
        let low = snap(r(505.0, 735.0, 400.0, 300.0), &[player], SCREEN);
        assert_eq!(low.min, pos2(505.0, 740.0));
        assert_eq!(
            snap(r(-7.0, 4.0, 50.0, 50.0), &[], SCREEN).min,
            pos2(0.0, 0.0)
        );
    }

    #[test]
    fn docked_windows_go_together() {
        let all = [
            r(0.0, 0.0, 100.0, 50.0),
            r(0.0, 50.0, 100.0, 50.0),
            r(100.0, 60.0, 100.0, 50.0),
            r(300.0, 0.0, 50.0, 50.0),
        ];
        let mut g = group(&all, 0);
        g.sort();
        assert_eq!(g, [0, 1, 2]);
        assert_eq!(group(&all, 3), [3]);
    }

    #[test]
    fn rolling_up_pulls_up_what_hangs_below() {
        let mut all = [
            r(0.0, 0.0, 100.0, 200.0),
            r(0.0, 200.0, 100.0, 50.0),
            r(0.0, 250.0, 100.0, 50.0),
            r(100.0, 0.0, 100.0, 50.0),
        ];
        resize(&mut all, 0, 20.0);
        assert_eq!(all.map(|w| w.top()), [0.0, 20.0, 70.0, 0.0]);
        resize(&mut all, 0, 200.0);
        assert_eq!(all.map(|w| w.top()), [0.0, 200.0, 250.0, 0.0]);
    }

    #[test]
    fn lost_windows_come_back() {
        let lost = keep_on(SCREEN, r(2500.0, 200.0, 400.0, 300.0));
        assert_eq!(lost.min, pos2(1520.0, 200.0));
        let fine = r(1800.0, 200.0, 400.0, 300.0);
        assert_eq!(keep_on(SCREEN, fine), fine);
        let above = keep_on(SCREEN, r(100.0, -100.0, 400.0, 300.0));
        assert_eq!(above.min, pos2(100.0, 0.0));
    }
}
