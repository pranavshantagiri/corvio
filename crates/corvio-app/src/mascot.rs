//! The crow: Corvio's mascot and practice coach.
//!
//! It is drawn from a handful of shapes and a small [`Pose`], not from image
//! files, so it can follow what the app is doing: its eye is a record that
//! turns at the playback speed, it nods to the music's level, and its beak
//! opens on the singer's cue. Every movement means something; when nothing is
//! happening it stands still and costs nothing.

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

use crate::widgets::ACCENT;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Mood {
    /// Nothing loaded or nothing playing.
    Rest,
    /// Music is playing: nod with it.
    Groove,
    /// "Listen": beak shut, head cocked towards the sound.
    Attend,
    /// The line is about to start: crouch, wing up, like a conductor.
    Ready,
    /// The singer's turn: beak open, moving with their voice.
    Sing,
    /// Working something out (scoring, loading, searching).
    Think,
    /// Passed the step: a hop with the wing up.
    Pass,
    /// Not yet: a small shake of the head.
    Miss,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Pose {
    /// Head rotation in radians, positive = beak down.
    head: f32,
    /// Body rotation around the feet, positive = forward.
    lean: f32,
    /// 0 shut, 1 wide open.
    beak: f32,
    /// 0 folded, 1 raised.
    wing: f32,
    /// Height above the ground, in drawing units.
    hop: f32,
    /// Vertical squash, positive = crouched.
    squash: f32,
    /// Eyelid: 0 open, 1 shut.
    lid: f32,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Show {
    Animated,
    Still,
    Hidden,
}

impl Show {
    pub const ALL: [Show; 3] = [Show::Animated, Show::Still, Show::Hidden];
    pub fn label(self) -> &'static str {
        match self {
            Show::Animated => "Animated",
            Show::Still => "Still",
            Show::Hidden => "Hidden",
        }
    }
}

/// How long Pass and Miss play before the crow returns to what it was doing.
const REACTION_SECS: f32 = 1.3;
/// A 33 1/3 rpm record, in radians per second.
const RECORD_SPEED: f32 = 3.49;

pub struct Crow {
    pose: Pose,
    mood: Mood,
    /// Seconds in the current mood.
    t: f32,
    reaction: Option<Mood>,
    disc: f32,
    pub show: Show,
}

impl Crow {
    pub fn new(show: Show) -> Self {
        Self {
            pose: Pose::default(),
            mood: Mood::Rest,
            t: 0.0,
            reaction: None,
            disc: 0.6,
            show,
        }
    }

    /// Play a one-off reaction on top of whatever is going on.
    pub fn react(&mut self, passed: bool) {
        self.reaction = Some(if passed { Mood::Pass } else { Mood::Miss });
    }

    /// True while a reaction needs frames even if nothing else does.
    pub fn busy(&self) -> bool {
        self.show == Show::Animated && self.reaction.is_some()
    }

    /// `level`: 0..1 loudness of the music or the singer. `disc_speed`: how
    /// fast the record turns, 1 = normal playback, 0 = stopped.
    pub fn update(&mut self, dt: f32, base: Mood, level: f32, disc_speed: f32) {
        // After a long pause (idle repaint), don't leap ahead.
        let dt = dt.clamp(0.0, 0.05);
        let mood = self.reaction.unwrap_or(base);
        if mood != self.mood {
            self.mood = mood;
            self.t = 0.0;
        }
        self.t += dt;
        if self.reaction.is_some() && self.t > REACTION_SECS {
            self.reaction = None;
        }
        if self.show != Show::Animated {
            self.pose = target(mood, 0.35, 0.0);
            return;
        }
        self.disc = (self.disc + dt * RECORD_SPEED * disc_speed) % std::f32::consts::TAU;
        let goal = target(mood, self.t, level.clamp(0.0, 1.0));
        // Frame-rate independent smoothing: fast enough to land on a cue.
        let k = 1.0 - (-dt * 16.0).exp();
        let p = &mut self.pose;
        for (v, g) in [
            (&mut p.head, goal.head),
            (&mut p.lean, goal.lean),
            (&mut p.beak, goal.beak),
            (&mut p.wing, goal.wing),
            (&mut p.hop, goal.hop),
            (&mut p.squash, goal.squash),
            (&mut p.lid, goal.lid),
        ] {
            *v += (g - *v) * k;
        }
    }

    pub fn paint(&self, painter: &Painter, rect: Rect) {
        paint(painter, rect, &self.pose, self.disc);
    }
}

fn target(mood: Mood, t: f32, level: f32) -> Pose {
    let base = Pose::default();
    match mood {
        Mood::Rest => Pose { lid: 0.25, ..base },
        Mood::Groove => Pose {
            head: 0.02 + 0.22 * level,
            squash: 0.05 * level,
            ..base
        },
        Mood::Attend => Pose {
            head: -0.24 + 0.08 * level,
            lean: 0.05,
            ..base
        },
        Mood::Ready => Pose {
            head: 0.10,
            lean: 0.08,
            wing: 0.55,
            squash: 0.10,
            ..base
        },
        Mood::Sing => Pose {
            head: -0.16,
            beak: 0.45 + 0.55 * level,
            wing: 0.12,
            ..base
        },
        Mood::Think => Pose {
            head: 0.16 + 0.05 * (t * 3.0).sin(),
            lid: 0.45,
            ..base
        },
        Mood::Pass => {
            // Two hops, the second one smaller.
            let up = (t * std::f32::consts::TAU / 0.9).sin().max(0.0);
            Pose {
                head: -0.18,
                beak: 0.7,
                wing: 1.0,
                hop: up * if t < 0.6 { 12.0 } else { 6.0 },
                ..base
            }
        }
        Mood::Miss => Pose {
            head: 0.14 + 0.16 * (t * 13.0).sin() * (1.0 - t / REACTION_SECS).max(0.0),
            lean: -0.05,
            squash: 0.05,
            lid: 0.35,
            ..base
        },
    }
}

const BODY: Color32 = Color32::from_rgb(74, 84, 108);
const WING: Color32 = Color32::from_rgb(48, 55, 74);
const LID: Color32 = Color32::from_rgb(60, 69, 91);
const TAIL: Color32 = Color32::from_rgb(40, 46, 62);
const BEAK: Color32 = Color32::from_rgb(178, 172, 160);
const BEAK_LOW: Color32 = Color32::from_rgb(138, 132, 122);
const RECORD: Color32 = Color32::from_rgb(14, 15, 20);

fn rot(p: Vec2, c: Vec2, a: f32) -> Vec2 {
    let (s, k) = a.sin_cos();
    let d = p - c;
    c + Vec2::new(d.x * k - d.y * s, d.x * s + d.y * k)
}

/// Drawn on a 100 x 100 grid, y down, facing right.
fn paint(painter: &Painter, rect: Rect, pose: &Pose, disc: f32) {
    // The margin leaves room for leaning and hopping.
    let unit = rect.width().min(rect.height()) / 112.0;
    let origin = rect.center() - Vec2::new(52.0, 48.0) * unit;
    let to_screen = |p: Vec2| -> Pos2 { origin + p * unit };
    let v = Vec2::new;
    let feet = v(47.0, 92.0);
    // Body parts lean, squash and hop; the head also turns about the neck.
    let body = |p: Vec2| {
        let q = v(
            feet.x + (p.x - feet.x) * (1.0 + 0.5 * pose.squash),
            feet.y + (p.y - feet.y) * (1.0 - pose.squash),
        );
        to_screen(rot(q, feet, pose.lean) - v(0.0, pose.hop))
    };
    let neck = v(60.0, 40.0);
    let head = |p: Vec2| body(rot(p, neck, pose.head));
    let shoulder = v(54.0, 52.0);
    let wing = |p: Vec2| body(rot(p, shoulder, pose.wing * 1.15));

    let poly = |pts: &[Vec2], f: &dyn Fn(Vec2) -> Pos2, c: Color32| {
        painter.add(Shape::convex_polygon(
            pts.iter().map(|&p| f(p)).collect(),
            c,
            Stroke::NONE,
        ));
    };
    let oval = |c: Vec2, rx: f32, ry: f32, a: f32, f: &dyn Fn(Vec2) -> Pos2, col: Color32| {
        let pts: Vec<Vec2> = (0..36)
            .map(|i| {
                let (s, k) = (i as f32 / 36.0 * std::f32::consts::TAU).sin_cos();
                rot(c + v(rx * k, ry * s), c, a)
            })
            .collect();
        poly(&pts, f, col);
    };

    // Legs stay on the ground unless the crow hops.
    let leg = Stroke::new(2.4 * unit, BEAK_LOW);
    for x in [42.0, 52.0] {
        let foot = to_screen(v(x + 1.0, 92.0 - pose.hop));
        painter.line_segment([body(v(x, 74.0)), foot], leg);
        for toe in [-5.0, 6.0] {
            painter.line_segment([foot, foot + v(toe, 2.0) * unit], leg);
        }
    }
    // Tail, body, neck.
    poly(
        &[v(4.0, 74.0), v(9.0, 83.0), v(36.0, 72.0), v(28.0, 58.0)],
        &body,
        TAIL,
    );
    oval(v(43.0, 60.0), 26.0, 17.5, -0.45, &body, BODY);
    poly(
        &[v(40.0, 45.0), v(50.0, 28.0), v(76.0, 36.0), v(66.0, 62.0)],
        &body,
        BODY,
    );
    // Throat feathers.
    for (x, y) in [(68.0, 44.0), (66.0, 51.0), (62.0, 58.0)] {
        poly(
            &[
                v(x - 12.0, y - 8.0),
                v(x + 7.0, y + 6.0),
                v(x - 12.0, y + 8.0),
            ],
            &body,
            BODY,
        );
    }
    // Wing: three long feathers over a rounded shoulder.
    for (tip, back) in [
        (v(10.0, 76.0), 66.0),
        (v(15.0, 81.0), 71.0),
        (v(23.0, 83.0), 75.0),
    ] {
        poly(
            &[tip, v(28.0, back - 9.0), v(50.0, 50.0), v(46.0, back)],
            &wing,
            TAIL,
        );
    }
    oval(v(41.0, 61.0), 17.0, 10.0, -0.5, &wing, WING);

    // Beak behind the head so the joint is hidden.
    let hinge = v(76.0, 31.0);
    let low = |p: Vec2| head(rot(p, hinge, 0.42 * pose.beak));
    let high = |p: Vec2| head(rot(p, hinge, -0.20 * pose.beak));
    poly(
        &[v(70.0, 30.0), v(93.0, 32.5), v(72.0, 39.0)],
        &low,
        BEAK_LOW,
    );
    poly(
        &[v(72.0, 19.0), v(86.0, 23.0), v(98.0, 33.0), v(72.0, 32.0)],
        &high,
        BEAK,
    );
    oval(v(63.0, 28.0), 16.0, 15.0, 0.0, &head, BODY);

    // The eye is a record.
    let c = v(66.0, 26.0);
    let centre = head(c);
    painter.circle(
        centre,
        9.0 * unit,
        RECORD,
        Stroke::new(1.0 * unit, Color32::from_gray(150)),
    );
    for r in [7.2, 5.6] {
        painter.circle_stroke(
            centre,
            r * unit,
            Stroke::new(0.5 * unit, Color32::from_gray(62)),
        );
    }
    painter.circle_filled(centre, 3.6 * unit, ACCENT);
    painter.circle_filled(centre, 0.9 * unit, RECORD);
    // Light catching the grooves, which is what shows the disc turning.
    for a in [disc, disc + std::f32::consts::PI] {
        let ray = |r: f32| head(c + v(a.cos(), a.sin()) * r);
        painter.line_segment(
            [ray(4.6), ray(8.2)],
            Stroke::new(1.3 * unit, Color32::from_gray(190)),
        );
    }
    if pose.lid > 0.03 {
        // Upper eyelid: the part of the eye above a falling line.
        let half = (1.0 - pose.lid.min(1.0) * 1.1).clamp(-1.0, 1.0).acos();
        let top = -std::f32::consts::FRAC_PI_2;
        let pts: Vec<Vec2> = (0..=20)
            .map(|i| {
                let a = top - half + 2.0 * half * i as f32 / 20.0;
                c + v(a.cos(), a.sin()) * 10.2
            })
            .collect();
        poly(&pts, &head, LID);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(crow: &mut Crow, mood: Mood, secs: f32, level: f32) {
        for _ in 0..(secs * 60.0) as usize {
            crow.update(1.0 / 60.0, mood, level, 1.0);
        }
    }

    #[test]
    fn beak_opens_on_the_cue_within_a_tenth_of_a_second() {
        let mut c = Crow::new(Show::Animated);
        run(&mut c, Mood::Ready, 1.0, 0.0);
        assert!(c.pose.beak < 0.05 && c.pose.wing > 0.5);
        run(&mut c, Mood::Sing, 0.1, 0.5);
        assert!(c.pose.beak > 0.5, "{}", c.pose.beak);
    }

    #[test]
    fn reactions_end_by_themselves() {
        let mut c = Crow::new(Show::Animated);
        c.react(true);
        run(&mut c, Mood::Rest, 0.2, 0.0);
        assert!(c.busy() && c.pose.hop > 3.0);
        run(&mut c, Mood::Rest, 2.5, 0.0);
        assert!(!c.busy() && c.pose.hop.abs() < 0.1);
    }

    #[test]
    fn record_follows_playback_and_still_mode_does_not_move() {
        let mut c = Crow::new(Show::Animated);
        let d = c.disc;
        c.update(0.02, Mood::Rest, 0.0, 0.0);
        assert_eq!(c.disc, d);
        c.update(0.02, Mood::Groove, 0.0, 0.5);
        assert!(c.disc > d);
        let mut s = Crow::new(Show::Still);
        run(&mut s, Mood::Groove, 0.5, 0.0);
        let p = s.pose;
        run(&mut s, Mood::Groove, 0.5, 1.0);
        assert_eq!((s.pose, s.disc), (p, 0.6));
        s.react(true);
        assert!(!s.busy());
    }
}
