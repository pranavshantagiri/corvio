//! Crovious, the crow. Only his face, only on the start screen.
//!
//! This drawing stands in until his real parts arrive (`docs/CROW_PARTS.md`).

use egui::{Color32, Painter, Pos2, Rect, Shape, Stroke, Vec2};

const HEAD: Color32 = Color32::from_rgb(59, 61, 69);
const SHEEN: Color32 = Color32::from_rgb(154, 143, 196);
const BEAK: Color32 = Color32::from_rgb(242, 184, 75);
const BEAK_LOW: Color32 = Color32::from_rgb(201, 143, 46);
const RECORD: Color32 = Color32::from_rgb(11, 11, 12);
const RIM: Color32 = Color32::from_rgb(154, 154, 158);
const LABEL: Color32 = Color32::from_rgb(236, 227, 220);

/// Drawn on a 100 x 100 grid, facing left, towards his text box.
pub fn face(painter: &Painter, rect: Rect) {
    let unit = rect.width().min(rect.height()) / 100.0;
    let at = |x: f32, y: f32| -> Pos2 { rect.left_top() + Vec2::new(100.0 - x, y) * unit };
    let poly = |pts: &[(f32, f32)], c: Color32| {
        let pts = pts.iter().map(|&(x, y)| at(x, y)).collect();
        painter.add(Shape::convex_polygon(pts, c, Stroke::NONE));
    };
    // Throat, crest, head.
    for y in [66.0, 74.0, 82.0] {
        poly(
            &[
                (12.0, y),
                (58.0, y - 8.0),
                (52.0, y + 14.0),
                (16.0, y + 12.0),
            ],
            HEAD,
        );
        poly(&[(50.0, y - 6.0), (64.0, y + 8.0), (44.0, y + 8.0)], HEAD);
    }
    poly(&[(18.0, 78.0), (30.0, 74.0), (24.0, 92.0)], SHEEN);
    poly(&[(4.0, 12.0), (30.0, 14.0), (18.0, 36.0)], HEAD);
    poly(&[(12.0, 3.0), (40.0, 12.0), (24.0, 26.0)], HEAD);
    poly(&[(56.0, 45.0), (92.0, 49.0), (58.0, 60.0)], BEAK_LOW);
    poly(
        &[
            (58.0, 26.0),
            (76.0, 31.0),
            (92.0, 41.0),
            (98.0, 53.0),
            (88.0, 48.0),
            (56.0, 48.0),
        ],
        BEAK,
    );
    painter.circle_filled(at(37.0, 41.0), 32.0 * unit, HEAD);
    // His eye is the record from the logo.
    let eye = at(44.0, 38.0);
    painter.circle(eye, 17.0 * unit, RECORD, Stroke::new(1.6 * unit, RIM));
    for r in [13.6, 10.8] {
        let s = Stroke::new(0.8 * unit, Color32::from_gray(58));
        painter.circle_stroke(eye, r * unit, s);
    }
    painter.circle_filled(eye, 7.0 * unit, LABEL);
    painter.circle_filled(eye, 1.7 * unit, RECORD);
    // A half-shut lid: he has heard better.
    let lid: Vec<_> = (0..=20)
        .map(|i| {
            let a = (200.0 + 140.0 * i as f32 / 20.0).to_radians();
            (44.0 + 18.6 * a.cos(), 38.0 + 18.6 * a.sin())
        })
        .collect();
    poly(&lid, HEAD);
}
