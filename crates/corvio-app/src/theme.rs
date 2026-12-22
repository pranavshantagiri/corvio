//! Colours and shape of the interface. A theme is a small text file:
//!
//! ```text
//! panel = #242424
//! corner = 3
//! ```
//!
//! Anything left out comes from Black. Files ending in `.theme` in the
//! `Themes` folder of the data folder are listed in Settings.

use std::cell::Cell;
use std::path::Path;

use egui::{Color32, Stroke, Vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Theme {
    /// Behind everything.
    pub case: Color32,
    pub panel: Color32,
    /// Sunken areas: lists, displays, the waveform.
    pub well: Color32,
    /// The face of a button.
    pub key: Color32,
    pub edge: Color32,
    pub text: Color32,
    pub weak: Color32,
    /// Controls that are switched on.
    pub lit: Color32,
    pub select: Color32,
    /// The song: its melody, words and playhead.
    pub song: Color32,
    /// The singer: their pitch, takes and record button.
    pub you: Color32,
    pub miss: Color32,
    pub corner: u8,
    /// Buttons have a lit top edge and sink when pressed.
    pub bevel: bool,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

pub const BLACK: Theme = Theme {
    case: c(0x141414),
    panel: c(0x1E1E1E),
    well: c(0x0B0B0C),
    key: c(0x323232),
    edge: c(0x000000),
    text: c(0xDADADA),
    weak: c(0x929292),
    lit: c(0xECE3DC),
    select: c(0x3A3A42),
    song: c(0xFFAA3C),
    you: c(0x4FD1B5),
    miss: c(0xF07F6A),
    corner: 3,
    bevel: true,
};

/// The look of the first alpha.
const DUSK: Theme = Theme {
    case: c(0x1D2433),
    panel: c(0x273043),
    well: c(0x151B27),
    key: c(0x37435D),
    edge: c(0x1A2130),
    text: c(0xE8ECF3),
    weak: c(0x95A0B8),
    lit: c(0xAFC2EC),
    select: c(0x465882),
    song: c(0xF2B84B),
    you: c(0x4FD1B5),
    miss: c(0xF07F6A),
    corner: 5,
    bevel: false,
};

const LAVENDER: Theme = Theme {
    case: c(0x15141B),
    panel: c(0x201E29),
    well: c(0x0D0C12),
    key: c(0x353243),
    edge: c(0x060509),
    text: c(0xDEDBE6),
    weak: c(0x9490A3),
    lit: c(0xB9ADE4),
    select: c(0x3F3A55),
    song: c(0xC79BF0),
    you: c(0x63D6B8),
    miss: c(0xF07F6A),
    corner: 3,
    bevel: true,
};

const CREAM: Theme = Theme {
    case: c(0xD3CCC3),
    panel: c(0xE4DED6),
    well: c(0xF6F2EC),
    key: c(0xDAD3CA),
    edge: c(0x9E968B),
    text: c(0x1C1A18),
    weak: c(0x5A544E),
    lit: c(0x1C1A18),
    select: c(0xC4BBAF),
    song: c(0x964800),
    you: c(0x006458),
    miss: c(0xA5301C),
    corner: 3,
    bevel: true,
};

pub const BUILT_IN: [(&str, Theme); 4] = [
    ("Black", BLACK),
    ("Lavender", LAVENDER),
    ("Dusk", DUSK),
    ("Cream", CREAM),
];

thread_local!(static NOW: Cell<Theme> = const { Cell::new(BLACK) });

/// The theme in use. The interface runs on one thread, so no lock is needed.
pub fn th() -> Theme {
    NOW.get()
}

impl Theme {
    /// File key, name in Settings, value.
    pub fn colours(&mut self) -> [(&'static str, &'static str, &mut Color32); 12] {
        [
            ("case", "Window", &mut self.case),
            ("panel", "Panels", &mut self.panel),
            ("well", "Lists and displays", &mut self.well),
            ("key", "Buttons", &mut self.key),
            ("edge", "Edges", &mut self.edge),
            ("text", "Text", &mut self.text),
            ("weak", "Secondary text", &mut self.weak),
            ("lit", "Switched on", &mut self.lit),
            ("select", "Selection", &mut self.select),
            ("song", "Song", &mut self.song),
            ("you", "Singer", &mut self.you),
            ("miss", "Missed, stop", &mut self.miss),
        ]
    }

    pub fn parse(text: &str) -> Self {
        let mut t = BLACK;
        for line in text.lines() {
            let Some((k, v)) = line.split_once('=') else {
                continue;
            };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "corner" => t.corner = v.parse().unwrap_or(t.corner).min(12),
                "bevel" => t.bevel = v == "yes",
                _ => {
                    let hex = v.strip_prefix('#').filter(|h| h.len() == 6);
                    let hex = hex.and_then(|h| u32::from_str_radix(h, 16).ok());
                    if let (Some(hex), Some(slot)) =
                        (hex, t.colours().into_iter().find(|x| x.0 == k))
                    {
                        *slot.2 = c(hex);
                    }
                }
            }
        }
        t
    }

    pub fn to_text(mut self) -> String {
        let mut out = String::new();
        for (k, _, v) in self.colours() {
            out += &format!("{k} = #{:02X}{:02X}{:02X}\n", v.r(), v.g(), v.b());
        }
        let bevel = if self.bevel { "yes" } else { "no" };
        out + &format!("corner = {}\nbevel = {bevel}\n", self.corner)
    }

    pub fn is_light(self) -> bool {
        brightness(self.panel) > 0.5
    }

    /// Make this the theme in use.
    pub fn apply(self, ctx: &egui::Context, text_size: f32, roomy: bool) {
        use egui::{FontId, TextStyle, Visuals};
        NOW.set(self);
        let mut v = if self.is_light() {
            Visuals::light()
        } else {
            Visuals::dark()
        };
        let edge = Stroke::new(1.0, self.edge);
        v.panel_fill = self.case;
        v.window_fill = self.panel;
        v.window_stroke = edge;
        v.window_corner_radius = self.corner.into();
        v.menu_corner_radius = self.corner.into();
        v.extreme_bg_color = self.well;
        v.faint_bg_color = self.text.gamma_multiply(0.03);
        v.selection.bg_fill = self.select;
        v.selection.stroke = Stroke::new(1.0, self.text);
        v.hyperlink_color = self.song;
        v.slider_trailing_fill = true;
        v.handle_shape = egui::style::HandleShape::Rect { aspect_ratio: 0.55 };
        v.widgets.noninteractive.fg_stroke.color = self.text;
        // egui mixes text halfway to this colour for secondary text.
        let far = |t: u8, w: u8| (2 * w as i32 - t as i32).clamp(0, 255) as u8;
        v.widgets.noninteractive.weak_bg_fill = Color32::from_rgb(
            far(self.text.r(), self.weak.r()),
            far(self.text.g(), self.weak.g()),
            far(self.text.b(), self.weak.b()),
        );
        v.widgets.noninteractive.bg_stroke = edge;
        for (w, face) in [
            (&mut v.widgets.inactive, self.key),
            (&mut v.widgets.hovered, shade(self.key, 0.08)),
            (&mut v.widgets.active, shade(self.key, -0.2)),
            (&mut v.widgets.open, shade(self.key, -0.1)),
        ] {
            w.weak_bg_fill = face;
            w.bg_fill = face;
            w.fg_stroke = Stroke::new(1.0, self.text);
            w.bg_stroke = edge;
            w.corner_radius = self.corner.into();
            w.expansion = 0.0;
        }
        ctx.set_theme(if self.is_light() {
            egui::Theme::Light
        } else {
            egui::Theme::Dark
        });
        ctx.set_visuals(v);
        ctx.style_mut(|s| {
            for (style, size) in [
                (TextStyle::Body, text_size),
                (TextStyle::Button, text_size),
                (TextStyle::Small, text_size - 1.0),
                (TextStyle::Heading, text_size + 7.0),
            ] {
                s.text_styles.insert(style, FontId::proportional(size));
            }
            s.text_styles
                .insert(TextStyle::Monospace, FontId::monospace(text_size));
            let more = if roomy { 4.0 } else { 0.0 };
            s.spacing.interact_size.y = text_size + 11.0 + more;
            s.spacing.icon_width = text_size + 3.0;
            s.spacing.button_padding = Vec2::new(10.0, 4.0 + more * 0.5);
            s.spacing.item_spacing = Vec2::new(6.0, 4.0 + more * 0.5);
            s.animation_time = 0.0;
        });
    }
}

/// Lighter (up to 1) or darker (down to -1).
pub fn shade(c: Color32, by: f32) -> Color32 {
    let to = if by > 0.0 { 255.0 } else { 0.0 };
    let f = |x: u8| (x as f32 + (to - x as f32) * by.abs()).round() as u8;
    Color32::from_rgb(f(c.r()), f(c.g()), f(c.b()))
}

/// How bright a colour looks, 0 to 1.
fn brightness(c: Color32) -> f32 {
    (0.3 * c.r() as f32 + 0.59 * c.g() as f32 + 0.11 * c.b() as f32) / 255.0
}

/// Black or white, whichever reads better on `c`.
pub fn on(c: Color32) -> Color32 {
    if brightness(c) > 0.45 {
        Color32::from_gray(12)
    } else {
        Color32::WHITE
    }
}

/// Theme files the user has saved, by name.
pub fn saved(dir: &Path) -> Vec<(String, Theme)> {
    let mut out: Vec<_> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "theme"))
        .filter_map(|p| {
            let text = std::fs::read_to_string(&p).ok()?;
            let name = p.file_stem()?.to_string_lossy().into_owned();
            Some((name, Theme::parse(&text)))
        })
        .collect();
    out.sort_by(|a, b| a.0.cmp(&b.0));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_survive_a_round_trip() {
        for (name, t) in BUILT_IN {
            assert_eq!(Theme::parse(&t.to_text()), t, "{name}");
        }
    }

    #[test]
    fn bad_lines_keep_the_default() {
        let t = Theme::parse("panel = red\nnonsense\ncorner = 99\nsong = #123456\nyou = #12");
        assert_eq!((t.panel, t.corner, t.song), (BLACK.panel, 12, c(0x123456)));
        assert_eq!(t.you, BLACK.you);
    }

    /// Text must stay readable on every surface it is drawn on.
    #[test]
    fn built_in_themes_are_readable() {
        let lum = |c: Color32| {
            let r = egui::Rgba::from(c);
            0.2126 * r.r() + 0.7152 * r.g() + 0.0722 * r.b()
        };
        for (name, t) in BUILT_IN {
            for (what, front) in [
                ("text", t.text),
                ("weak", t.weak),
                ("song", t.song),
                ("you", t.you),
                ("miss", t.miss),
            ] {
                for back in [t.case, t.panel, t.well] {
                    let (a, b) = (lum(front), lum(back));
                    let ratio = (a.max(b) + 0.05) / (a.min(b) + 0.05);
                    let need = if what == "text" { 7.0 } else { 3.0 };
                    assert!(ratio >= need, "{name}: {what} on {back:?} is {ratio:.1}");
                }
            }
        }
    }
}
