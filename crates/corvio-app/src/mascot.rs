//! Crovious, the crow. He sits on the start screen and nowhere else, and
//! holds still. His parts and joints for moving later are in `art/crovious`.

use egui::{Color32, Pos2, Rect, TextureHandle, Ui, Vec2};

use crate::theme::{shade, Theme};

/// Where the ledge he grips crosses the picture, from its top.
const LEDGE: f32 = 0.941;
/// How far down his beak is.
const BEAK: f32 = 0.369;
/// Width over height.
const SHAPE: f32 = 0.927;

/// The colours his picture is drawn in: feathers, wing, throat, shoulder,
/// beak, lower beak.
const DRAWN: [[u8; 3]; 6] = [
    [0x29, 0x2D, 0x3B],
    [0x16, 0x18, 0x20],
    [0x87, 0x2B, 0xE9],
    [0x1D, 0x20, 0x2B],
    [0xFF, 0xAE, 0x36],
    [0xCD, 0x84, 0x1B],
];

/// Crovious in the colours of a theme. The file holds three pictures, one
/// above the other: him, and two maps of how much of each pixel is which
/// part (red, green, blue). `tools/make_crovious.py` draws it.
fn dressed(sheet: &[u8], t: Theme) -> Vec<u8> {
    let new = [
        t.crow,
        shade(t.crow, -0.45),
        t.throat,
        shade(t.crow, -0.28),
        t.beak,
        shade(t.beak, -0.2),
    ];
    let change: [[f32; 3]; 6] = std::array::from_fn(|part| {
        std::array::from_fn(|i| new[part][i] as f32 - DRAWN[part][i] as f32)
    });
    let third = sheet.len() / 3;
    let (mut him, maps) = (sheet[..third].to_vec(), &sheet[third..]);
    for (at, px) in him.chunks_exact_mut(4).enumerate() {
        for (part, by) in change.iter().enumerate() {
            let share = maps[(part / 3) * third + at * 4 + part % 3] as f32 / 255.0;
            for i in 0..3 {
                px[i] = (px[i] as f32 + share * by[i]).round().clamp(0.0, 255.0) as u8;
            }
        }
    }
    him
}

pub fn load(ctx: &egui::Context, t: Theme) -> Option<TextureHandle> {
    let bytes = include_bytes!("../assets/crovious.png");
    let sheet = image::load_from_memory(bytes).ok()?.to_rgba8();
    let size = [sheet.width() as usize, sheet.height() as usize / 3];
    let options = egui::TextureOptions {
        mipmap_mode: Some(egui::TextureFilter::Linear),
        ..egui::TextureOptions::LINEAR
    };
    let him = dressed(sheet.as_raw(), t);
    let pic = egui::ColorImage::from_rgba_unmultiplied(size, &him);
    Some(ctx.load_texture("crovious", pic, options))
}

/// The colour of the moon in simple themes.
pub fn moon(t: Theme) -> Color32 {
    let mix = |a: u8, b: u8| ((a as u16 * 3 + b as u16 * 2) / 5) as u8;
    let (a, b) = (t.lit, t.text);
    Color32::from_rgb(mix(a.r(), b.r()), mix(a.g(), b.g()), mix(a.b(), b.b()))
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
    "Caw is a complete sentence.",
    "The pigeon got a record deal. It's a paper plate.",
    "I stole a tambourine once. Worst getaway of my life.",
    "Swans sing once and get a whole saying.",
    "I was in a band. We were a murder.",
    "The band split up. I wanted bread. They also wanted the bread.",
    "Nightingales? Overproduced.",
    "I hold grudges and long notes. The grudges last longer.",
    "Owls know one word and people call it wise.",
    "I auditioned for a choir. They had windows. Had.",
    "My agent is a seagull. He takes ninety percent. Of the chips.",
    "I do two impressions. Crow, and crow with a cold.",
    "I'm not a raven. Ravens have a publicist.",
    "My left eye is a record. Side B is mostly crying.",
    "I buried a chorus in the garden. Can't find it now.",
    "A scarecrow is just a tough crowd.",
    "The metronome and I aren't speaking. It keeps bringing up time.",
    "I followed a busker for a mile. Great voice. Better sandwich.",
    "Cuckoos get a clock. I get a man made of straw.",
    "That shiny thing you lost? Awful. Anyway.",
    "I don't hum. I loom.",
    "I was the original black album.",
    "I have perfect pitch. The songs keep missing it.",
    "The pigeon says he's a producer now. He coos over a beat.",
    "They asked for my range. Two gardens and a car park.",
    "I know every word of this one. Not the order.",
    "I'd do backing vocals, but the front is right there.",
    "Somebody left bread on the piano. I left a review.",
];

const LATE: &[&str] = &[
    "You're up. I'm up. The owl thinks this is his shift.",
    "This hour is for crimes and ballads.",
    "Can't sleep? I'll count worms for you. One. Gone.",
    "Sing quietly. The pigeon next door files complaints.",
];

const POKED: &[&str] = &[
    "Mind the feathers.",
    "I felt that. It's been written down.",
    "There's a list. You're on it twice.",
    "I know where you keep your snacks.",
    "Fine. Caw. Happy?",
    "The list is now a book.",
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
            // Every fourth poke he notices, and it builds up.
            n if n % 4 == 3 => POKED[(n / 4) % POKED.len()],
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
    fn he_wears_the_theme() {
        use crate::theme::BUILT_IN;
        let bytes = include_bytes!("../assets/crovious.png");
        let sheet = image::load_from_memory(bytes).unwrap().to_rgba8();
        for (name, t) in BUILT_IN {
            let him = dressed(sheet.as_raw(), t);
            let count = |c: Color32| {
                let near = |p: &&[u8]| p[3] == 255 && (0..3).all(|i| p[i].abs_diff(c[i]) < 4);
                him.chunks_exact(4).filter(near).count()
            };
            assert!(count(t.crow) > 20_000, "{name}: {}", count(t.crow));
            assert!(count(t.throat) > 1_000, "{name}: {}", count(t.throat));
            assert!(count(t.beak) > 3_000, "{name}: {}", count(t.beak));
        }
    }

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
