//! Corvio: karaoke-style shadowing practice for learning songs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod mascot;
mod practice;
mod widgets;

use std::sync::Arc;

/// A font whose capitals sit in the middle of its line. Windows fonts leave
/// their spare space below the letters, so labels ride high in buttons.
/// `down` is the correction, as a part of the font size.
fn centred(bytes: Vec<u8>, down: f32) -> Arc<egui::FontData> {
    Arc::new(egui::FontData::from_owned(bytes).tweak(egui::FontTweak {
        y_offset_factor: down,
        ..Default::default()
    }))
}

/// egui's built-in font covers Latin, Greek and Cyrillic only. Lyrics come in
/// every script, so add the operating system's fonts as fallbacks: anything
/// the default font lacks (Japanese, Chinese, Korean, Hindi, Arabic, Thai,
/// arrows and symbols) is drawn from these instead of as empty boxes.
fn install_fallback_fonts(ctx: &egui::Context) {
    const CANDIDATES: &[&str] = &[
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
    let mut fonts = egui::FontDefinitions::default();
    for path in CANDIDATES {
        if let Ok(bytes) = std::fs::read(path) {
            let name = path.to_string();
            fonts
                .font_data
                .insert(name.clone(), Arc::new(egui::FontData::from_owned(bytes)));
            for family in [egui::FontFamily::Proportional, egui::FontFamily::Monospace] {
                fonts.families.entry(family).or_default().push(name.clone());
            }
        }
    }
    // Interface: Bahnschrift. Lyrics: Candara, a warmer face for sung words.
    // Both come with Windows; elsewhere egui's own font is used.
    let mut lyrics = fonts.families[&egui::FontFamily::Proportional].clone();
    if let Ok(b) = std::fs::read("C:/Windows/Fonts/Candarab.ttf") {
        let data = centred(b, 0.205);
        fonts.font_data.insert("lyrics".into(), data);
        lyrics.insert(0, "lyrics".into());
    }
    fonts
        .families
        .insert(egui::FontFamily::Name("lyrics".into()), lyrics);
    if let Ok(b) = std::fs::read("C:/Windows/Fonts/bahnschrift.ttf") {
        let data = centred(b, 0.161);
        fonts.font_data.insert("interface".into(), data);
        let f = fonts
            .families
            .entry(egui::FontFamily::Proportional)
            .or_default();
        f.insert(0, "interface".into());
    }
    ctx.set_fonts(fonts);
}

fn main() -> eframe::Result<()> {
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the icon is built in");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Corvio")
            .with_icon(icon)
            .with_inner_size([1200.0, 760.0])
            .with_min_inner_size([900.0, 560.0])
            .with_maximized(true),
        ..Default::default()
    };
    eframe::run_native(
        "Corvio",
        options,
        Box::new(|cc| {
            install_fallback_fonts(&cc.egui_ctx);
            widgets::theme(&cc.egui_ctx);
            let mut app = app::App::new(cc);
            // "Open with", or a file dropped on the exe.
            if let Some(path) = std::env::args_os().nth(1) {
                app.open_song(path.into());
            }
            Ok(Box::new(app))
        }),
    )
}
