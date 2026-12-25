//! Corvio: karaoke-style shadowing practice for learning songs.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod controls;
mod fonts;
mod hud;
#[cfg(windows)]
mod install;
mod keys;
#[cfg(test)]
mod look;
mod mascot;
#[cfg(windows)]
mod one;
mod playing;
mod practice;
mod scene;
mod settings;
mod shared;
mod snap;
mod theme;
mod visual;
mod widgets;

fn main() -> eframe::Result<()> {
    // "Open with", or a file dropped on the exe.
    let song = std::env::args_os().nth(1).map(std::path::PathBuf::from);
    #[cfg(windows)]
    let Some(bell) = one::first(&app::own_data_dir(), song.as_deref()) else {
        return Ok(());
    };
    let icon = eframe::icon_data::from_png_bytes(include_bytes!("../assets/icon.png"))
        .expect("the icon is built in");
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default()
            .with_title("Corvio")
            .with_icon(icon)
            .with_inner_size([1200.0, 760.0])
            .with_min_inner_size([860.0, 540.0])
            .with_maximized(true),
        ..Default::default()
    };
    eframe::run_native(
        "Corvio",
        options,
        Box::new(move |cc| {
            let mut app = app::App::new(cc);
            #[cfg(windows)]
            {
                let ctx = cc.egui_ctx.clone();
                app.called = Some(bell.listen(move || ctx.request_repaint()));
            }
            if let Some(path) = song {
                app.open_song(path);
            } else {
                app.reopen_last();
            }
            Ok(Box::new(shared::Shared::new(app)))
        }),
    )
}
