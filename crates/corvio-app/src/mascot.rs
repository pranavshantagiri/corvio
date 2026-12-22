//! Crovious, the crow. He sits on the start screen and nowhere else, and
//! holds still. His parts and joints for moving later are in `art/crovious`.

use egui::{Color32, Pos2, Rect, TextureHandle, Ui, Vec2};

/// Where the ledge he grips crosses the picture, from its top.
const LEDGE: f32 = 0.941;
/// How far down his beak is.
const BEAK: f32 = 0.369;
/// Width over height.
const SHAPE: f32 = 0.927;

pub fn load(ctx: &egui::Context) -> Option<TextureHandle> {
    let bytes = include_bytes!("../assets/crovious.png");
    let pic = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [pic.width() as usize, pic.height() as usize];
    let options = egui::TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..egui::TextureOptions::LINEAR
    };
    let pic = egui::ColorImage::from_rgba_unmultiplied(size, pic.as_raw());
    Some(ctx.load_texture("crovious", pic, options))
}

/// His size when `height` is what shows above the ledge.
pub fn size(height: f32) -> Vec2 {
    Vec2::new(height / LEDGE * SHAPE, height)
}

/// The height of his beak in the space from `size`.
pub fn beak(space: Rect) -> f32 {
    space.top() + space.height() * BEAK / LEDGE
}

/// Paint him gripping the lower edge of `space`. Paint the ledge first.
pub fn sit(ui: &Ui, space: Rect, picture: &TextureHandle) {
    let all = Rect::from_min_size(space.min, Vec2::new(space.width(), space.height() / LEDGE));
    let whole = Rect::from_min_max(Pos2::ZERO, Pos2::new(1.0, 1.0));
    ui.painter().image(picture.id(), all, whole, Color32::WHITE);
}

/// What he says the first time.
const HELLO: &str = "I'm Crovious. Open a song or drop one here.";

const LINES: &[&str] = &[
    "Caw. That was a B flat.",
    "I know one song. It's caw.",
    "My left eye is a record. Don't scratch it.",
    "I collect shiny things. And choruses.",
    "Do you take requests? I request worms.",
    "I'd sing with you, but the neighbours moved out.",
    "Psst. Drop a song here. I'll catch it.",
    "I'm not a raven. We've talked about this.",
    "One caw for yes. Two caws for the chorus.",
    "I was in a band once. We were a murder.",
    "Headphones on. Feathers down.",
    "I heard that song from three roofs away.",
    "Is it karaoke or is it crow-ke?",
    "I'd turn the page for you, but: wings.",
    "Somebody left bread on the piano. It's gone now.",
    "I only skip when I'm happy.",
    "The vinyl is real. The monocle is a rumour.",
    "If you hear cawing in the backing track, no you don't.",
    "I've been practising my caw. Listen. Caw.",
    "Any song is a duet if I'm near a window.",
    "Don't tell the pigeons about this place.",
    "I put the crow in microphone. Look closely. It's not there.",
];

const LATE: &[&str] = &[
    "It's late. I sing quietly after midnight. Caw.",
    "You're up. I'm up. The owls are smug about it.",
    "Night shift. I brought snacks. They're beetles.",
];

const POKED: &[&str] = &[
    "Hey. Mind the feathers.",
    "That tickles.",
    "I'm working. This is me working.",
    "Poke me again and I'll sing.",
    "Caw.",
];

/// His lines, in a different order every time the app starts.
pub struct Talk {
    seed: usize,
    turn: usize,
    first: bool,
    late: bool,
}

impl Talk {
    /// `hour` is the local time, 0 to 23.
    pub fn new(seed: usize, first: bool, hour: u32) -> Self {
        let late = hour < 5;
        Self {
            seed,
            turn: 0,
            first,
            late,
        }
    }

    /// Someone clicked him.
    pub fn poke(&mut self) {
        self.turn += 1;
    }

    pub fn line(&self) -> &'static str {
        let pick = |l: &[&'static str], n: usize| l[(self.seed + n) % l.len()];
        match self.turn {
            0 if self.first => HELLO,
            0 if self.late => pick(LATE, 0),
            // Every fourth poke he notices.
            n if n % 4 == 3 => pick(POKED, n / 4),
            // 5 shares no factor with the number of lines, so all of them
            // come round before one repeats.
            n => pick(LINES, (n - (n + 1) / 4) * 5),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn he_introduces_himself_and_does_not_repeat_at_once() {
        let mut t = Talk::new(7, true, 14);
        assert_eq!(t.line(), HELLO);
        let mut seen = Vec::new();
        for _ in 0..LINES.len() {
            t.poke();
            assert_ne!(Some(&t.line()), seen.last());
            seen.push(t.line());
        }
        seen.sort();
        seen.dedup();
        assert!(seen.len() >= LINES.len() - 4, "{}", seen.len());
        assert!(LATE.contains(&Talk::new(3, false, 2).line()));
        assert!(LINES.contains(&Talk::new(3, false, 14).line()));
    }
}
