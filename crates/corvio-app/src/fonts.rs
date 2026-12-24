//! Fonts come from the operating system; none are shipped.

use std::path::Path;
use std::sync::Arc;

use egui::{FontData, FontDefinitions, FontFamily, FontTweak};

const DIR: &str = "C:/Windows/Fonts/";

/// Name in Settings, file.
const CHOICES: &[(&str, &str)] = &[
    ("Bahnschrift", "bahnschrift.ttf"),
    ("Segoe UI", "segoeui.ttf"),
    ("Segoe UI Semibold", "seguisb.ttf"),
    ("Tahoma", "tahoma.ttf"),
    ("Verdana", "verdana.ttf"),
    ("Consolas", "consola.ttf"),
    ("Cascadia Mono", "CascadiaMono.ttf"),
    ("Candara Bold", "Candarab.ttf"),
    ("Trebuchet Bold", "trebucbd.ttf"),
    ("Georgia", "georgia.ttf"),
];
pub const PLAIN: &str = "Built in";
/// Whatever suits the theme.
pub const BY_THEME: &str = "Theme font";

/// Lyrics come in every script, so add the system's fonts as fallbacks:
/// anything the chosen font lacks (Japanese, Chinese, Korean, Hindi, Arabic,
/// Thai, symbols) is drawn from these instead of as empty boxes.
const FALLBACK: &[&str] = &[
    // Windows
    "C:/Windows/Fonts/segoeui.ttf",
    "C:/Windows/Fonts/seguisym.ttf",
    "C:/Windows/Fonts/YuGothM.ttc",
    "C:/Windows/Fonts/msyh.ttc",
    "C:/Windows/Fonts/malgun.ttf",
    "C:/Windows/Fonts/Nirmala.ttc",
    "C:/Windows/Fonts/Nirmala.ttf",
    "C:/Windows/Fonts/tahoma.ttf",
    // macOS
    "/System/Library/Fonts/Hiragino Sans GB.ttc",
    "/System/Library/Fonts/AppleSDGothicNeo.ttc",
    "/System/Library/Fonts/Kohinoor.ttc",
    // Linux (Noto)
    "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc",
    "/usr/share/fonts/truetype/noto/NotoSansDevanagari-Regular.ttf",
    "/usr/share/fonts/truetype/noto/NotoSansArabic-Regular.ttf",
];

/// Fonts on this computer that can be chosen.
pub fn available() -> Vec<&'static str> {
    let here = |f: &str| Path::new(&format!("{DIR}{f}")).exists();
    let found = CHOICES.iter().filter(|c| here(c.1)).map(|c| c.0);
    [BY_THEME].into_iter().chain(found).chain([PLAIN]).collect()
}

/// How far to move a font down, as a part of its size, so that capitals sit
/// in the middle of the line. Most fonts leave their spare space below the
/// letters, which makes labels ride high in buttons.
fn drop_to_centre(font: &[u8]) -> Option<f32> {
    let u16_at = |i: usize| Some(u16::from_be_bytes([*font.get(i)?, *font.get(i + 1)?]));
    let i16_at = |i: usize| u16_at(i).map(|v| v as i16 as f32);
    // A collection (.ttc) says where its first font begins.
    let first = match font.get(..4)? {
        b"ttcf" => ((u16_at(12)? as usize) << 16) | u16_at(14)? as usize,
        _ => 0,
    };
    let table = |tag: &[u8; 4]| -> Option<usize> {
        (0..u16_at(first + 4)? as usize).find_map(|k| {
            let at = first + 12 + 16 * k;
            (font.get(at..at + 4)? == tag).then_some(())?;
            Some(((u16_at(at + 8)? as usize) << 16) | u16_at(at + 10)? as usize)
        })
    };
    let (head, hhea, os2) = (table(b"head")?, table(b"hhea")?, table(b"OS/2")?);
    let em = u16_at(head + 18)? as f32;
    // Fonts can ask for their typographic metrics to be used instead.
    let from = if u16_at(os2 + 62)? & 0x80 != 0 {
        os2 + 68
    } else {
        hhea + 4
    };
    let (up, down, gap) = (i16_at(from)?, i16_at(from + 2)?, i16_at(from + 4)?);
    let capital = i16_at(os2 + 88)?;
    let off = ((up - down + gap) / 2.0 - (up - capital / 2.0)) / em;
    (off.abs() < 0.5).then_some(off)
}

pub fn install(ctx: &egui::Context, interface: &str, lyrics: &str) {
    let mut fonts = FontDefinitions::default();
    let read = |path: &str| -> Option<Arc<FontData>> {
        let bytes = std::fs::read(path).ok()?;
        let down = drop_to_centre(&bytes).unwrap_or(0.0);
        Some(Arc::new(FontData::from_owned(bytes).tweak(FontTweak {
            y_offset_factor: down,
            ..Default::default()
        })))
    };
    for path in FALLBACK {
        if let Some(data) = read(path) {
            fonts.font_data.insert(path.to_string(), data);
            for family in [FontFamily::Proportional, FontFamily::Monospace] {
                fonts
                    .families
                    .entry(family)
                    .or_default()
                    .push(path.to_string());
            }
        }
    }
    let base = fonts.families[&FontFamily::Proportional].clone();
    for (family, name) in [
        (FontFamily::Proportional, interface),
        (FontFamily::Name("lyrics".into()), lyrics),
    ] {
        let mut list = base.clone();
        let file = CHOICES.iter().find(|c| c.0 == name);
        if let Some(data) = file.and_then(|c| read(&format!("{DIR}{}", c.1))) {
            fonts.font_data.insert(name.to_string(), data);
            list.insert(0, name.to_string());
        }
        fonts.families.insert(family, list);
    }
    ctx.set_fonts(fonts);
}
