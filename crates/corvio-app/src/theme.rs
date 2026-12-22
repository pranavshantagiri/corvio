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

/// A picture behind the whole window. Who made them: `docs/CREDITS.md`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Picture {
    None,
    EndCredits,
    TokyoNight,
}

impl Picture {
    const NAMES: [(&'static str, Self); 3] = [
        ("none", Self::None),
        ("end credits", Self::EndCredits),
        ("tokyo night", Self::TokyoNight),
    ];

    pub fn file(self) -> Option<&'static [u8]> {
        match self {
            Self::None => None,
            Self::EndCredits => Some(include_bytes!("../assets/end_credits.png")),
            Self::TokyoNight => Some(include_bytes!("../assets/tokyo_sky.png")),
        }
    }
}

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
    /// Crovious: feathers, throat, beak.
    pub crow: Color32,
    pub throat: Color32,
    pub beak: Color32,
    pub corner: u8,
    /// Buttons have a lit top edge and sink when pressed.
    pub bevel: bool,
    /// Chunky buttons, and controls few people need are put away.
    pub simple: bool,
    pub picture: Picture,
    /// How far a picture shows through panels, 0 to 1. It is 0 without a
    /// picture. Set from the settings, not by theme files.
    pub glass: f32,
}

const fn c(hex: u32) -> Color32 {
    Color32::from_rgb((hex >> 16) as u8, (hex >> 8) as u8, hex as u8)
}

/// The largest corner a theme can have.
pub const MOST_ROUND: u8 = 16;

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
    crow: c(0x3A4056),
    throat: c(0x872BE9),
    beak: c(0xFFAE36),
    corner: 3,
    bevel: true,
    simple: false,
    picture: Picture::None,
    glass: 0.0,
};

/// Simple and playful: evening colours, chunky buttons and fewer controls.
const DUSK: Theme = Theme {
    case: c(0x2A2C5E),
    panel: c(0x383B78),
    well: c(0x1F2150),
    key: c(0x5A5FB0),
    edge: c(0x1C1E45),
    text: c(0xF7F5FF),
    weak: c(0xB9BCEB),
    lit: c(0xFFD166),
    select: c(0x6A5FC0),
    song: c(0xFFC857),
    you: c(0x5FE0B7),
    miss: c(0xFF8C94),
    crow: c(0x1B1D44),
    throat: c(0xFF7DA6),
    beak: c(0xFFB93B),
    corner: 16,
    bevel: true,
    simple: true,
    picture: Picture::None,
    glass: 0.0,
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
    crow: c(0x4A4170),
    throat: c(0xC79BF0),
    beak: c(0xFFB45A),
    corner: 3,
    bevel: true,
    simple: false,
    picture: Picture::None,
    glass: 0.0,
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
    crow: c(0x292D3B),
    throat: c(0x00796A),
    beak: c(0xE08A1E),
    corner: 3,
    bevel: true,
    simple: false,
    picture: Picture::None,
    glass: 0.0,
};

/// Pixel art of a sunset over the sea.
const END_CREDITS: Theme = Theme {
    case: c(0x2E2A44),
    panel: c(0x3B3351),
    well: c(0x272239),
    key: c(0x80577A),
    edge: c(0x1D1930),
    text: c(0xFFF6E6),
    weak: c(0xD9C3CF),
    lit: c(0xFFC574),
    select: c(0x7A5573),
    song: c(0xFFC574),
    you: c(0x86DBD0),
    miss: c(0xFF9A90),
    crow: c(0x2A2640),
    throat: c(0xE4706E),
    beak: c(0xFFB545),
    corner: 6,
    bevel: true,
    simple: true,
    picture: Picture::EndCredits,
    glass: 0.0,
};

/// A dark sky full of stars, and the city behind the notes.
const TOKYO_NIGHT: Theme = Theme {
    case: c(0x0B0C18),
    panel: c(0x14162A),
    well: c(0x0A0B15),
    key: c(0x2C3050),
    edge: c(0x05060C),
    text: c(0xE6E8F5),
    weak: c(0x989CBC),
    lit: c(0xFFE3C2),
    select: c(0x3A3F6B),
    song: c(0xFF9F5E),
    you: c(0x62D0F0),
    miss: c(0xFF7385),
    crow: c(0x46507E),
    throat: c(0xFF6B5E),
    beak: c(0xFFB347),
    corner: 5,
    bevel: true,
    simple: false,
    picture: Picture::TokyoNight,
    glass: 0.0,
};

pub const BUILT_IN: [(&str, Theme); 6] = [
    ("Black", BLACK),
    ("Lavender", LAVENDER),
    ("Dusk", DUSK),
    ("Cream", CREAM),
    ("End credits", END_CREDITS),
    ("Tokyo night", TOKYO_NIGHT),
];

thread_local!(static NOW: Cell<Theme> = const { Cell::new(BLACK) });

/// The theme in use. The interface runs on one thread, so no lock is needed.
pub fn th() -> Theme {
    NOW.get()
}

impl Theme {
    /// File key, name in Settings, value.
    pub fn colours(&mut self) -> [(&'static str, &'static str, &mut Color32); 15] {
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
            ("crow", "Crovious", &mut self.crow),
            ("throat", "His throat", &mut self.throat),
            ("beak", "His beak", &mut self.beak),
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
                "corner" => t.corner = v.parse().unwrap_or(t.corner).min(MOST_ROUND),
                "bevel" => t.bevel = v == "yes",
                "simple" => t.simple = v == "yes",
                "picture" => {
                    let known = Picture::NAMES.iter().find(|x| x.0 == v);
                    t.picture = known.map_or(Picture::None, |x| x.1);
                }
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
        let word = |on: bool| if on { "yes" } else { "no" };
        let (bevel, simple) = (word(self.bevel), word(self.simple));
        let picture = Picture::NAMES.iter().find(|x| x.1 == self.picture);
        let picture = picture.map_or("none", |x| x.0);
        out + &format!(
            "corner = {}\nbevel = {bevel}\nsimple = {simple}\npicture = {picture}\n",
            self.corner
        )
    }

    /// A surface, see-through when there is a picture behind it.
    pub fn over(self, surface: Color32) -> Color32 {
        surface.gamma_multiply(1.0 - self.glass)
    }

    /// Behind the panels: the picture, or the window colour.
    pub fn back(self) -> Color32 {
        if self.glass > 0.0 {
            Color32::TRANSPARENT
        } else {
            self.case
        }
    }

    pub fn is_light(self) -> bool {
        brightness(self.panel) > 0.5
    }

    /// The font that suits it, for those who have not chosen one.
    pub fn font(self) -> &'static str {
        if self.simple {
            "Trebuchet Bold"
        } else {
            "Bahnschrift"
        }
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
        let (text_size, roomy) = if self.simple {
            (text_size + 2.0, true)
        } else {
            (text_size, roomy)
        };
        let edge = Stroke::new(1.0, self.edge);
        v.panel_fill = self.over(self.case);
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
        v.handle_shape = if self.simple {
            egui::style::HandleShape::Circle
        } else {
            egui::style::HandleShape::Rect { aspect_ratio: 0.55 }
        };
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
            let gap = if self.simple { 8.0 } else { 6.0 };
            s.spacing.item_spacing = Vec2::new(gap, 4.0 + more * 0.5);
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
        assert_eq!(
            (t.panel, t.corner, t.song),
            (BLACK.panel, MOST_ROUND, c(0x123456))
        );
        assert_eq!(t.you, BLACK.you);
    }

    /// Crovious must not sink into the wall behind him.
    #[test]
    fn crovious_stands_out() {
        for (name, t) in BUILT_IN {
            // In a simple theme the moon is behind him.
            let back = match t.picture {
                // The sky at the upper right of the picture.
                Picture::EndCredits => c(0x8CA8B3),
                _ if t.simple => crate::mascot::moon(t),
                _ => t.case,
            };
            let (a, b) = (brightness(t.crow), brightness(back));
            assert!((a - b).abs() > 0.13, "{name}: {a:.2} on {b:.2}");
        }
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
