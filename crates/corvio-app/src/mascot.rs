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
const HELLO: &str = "Hey, I'm Crovious! Got a song for me? Drop it right here.";

/// How he greets someone he knows.
const BACK: &[&str] = &[
    "Hey, you're back! I saved your seat. I also sat in it.",
    "Oh good, it's you. The pigeon was about to sing.",
    "Hey hey. What are we singing today?",
    "There you are! I've been humming the same four notes since you left.",
    "Hi! I practised while you were out. Don't ask the neighbours.",
    "You came back! Did you bring a song? Or bread? Either's fine.",
    "Hey, you. Pick something loud. I'm in a mood.",
];

const LINES: &[&str] = &[
    "Okay, hear me out. What if the whole song was caw?",
    "Guess who got a record deal? The pigeon. It's a paper plate. He's so happy.",
    "I stole a tambourine once. Worst getaway of my life.",
    "Want to hear my impression of a crow? Caw. Thank you, thank you.",
    "I used to be in a band. We split up over bread. There was one bread.",
    "I'd sing you a high note, but last time we lost a window.",
    "I auditioned for a choir! They had lovely windows. Had.",
    "My agent is a seagull. He takes ninety percent. Of my chips.",
    "People keep calling me a raven. It's fine. I'm fine. I'm a crow.",
    "See my eye? It's a record. Please don't spin it. I get dizzy.",
    "I buried a chorus in the garden and now I can't find it. Can you hum it?",
    "I told a scarecrow my best joke. Nothing. Not even a smile.",
    "The metronome and I had a fight. It kept bringing up time.",
    "I followed a busker home once. Great voice. Even better sandwich.",
    "Hey, did you lose something shiny? No? Great. Forget I asked.",
    "Be honest. Is it a good song, or do you just like the drums?",
    "I know every word of this one! Just not in that order.",
    "I can do backing vocals. I'll just be doing them in front.",
    "Somebody left bread on the piano. Best concert I've ever been to.",
    "I sang to an egg once. It cracked. I'm choosing to be proud.",
    "If you forget the words, just go caw. Works for me every time.",
    "I have a solo coming up. Nobody asked for it, but it's coming.",
    "My voice is like honey. Bees also run when they hear it.",
    "I tried whistling. Turns out you need lips. Nobody told me.",
    "You sing, I'll nod. I've been told I'm a very good nodder.",
    "I wrote you a song! It goes caw. The second verse is a surprise. It's caw.",
    "I'm sitting on a really good joke. No, wait. That's the shelf.",
];

const LATE: &[&str] = &[
    "Oh, you're up too? Shh. The owl thinks he's the only one.",
    "Hey, night bird. One quiet song? Two? Okay, five.",
    "Can't sleep? I'll count worms for you. One. Oops, ate it.",
    "Sing softly. The pigeon next door goes to bed at six.",
];

const POKED: &[&str] = &[
    "Hey! Mind the feathers.",
    "Hehe. Okay. That tickles.",
    "Are you petting me or pressing me?",
    "Again? You know I'm not a button, right?",
    "Fine, I'm a button. Caw. Happy?",
    "I'm telling the pigeon about this.",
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

    /// Different each time the app starts.
    pub fn start(&self) -> usize {
        self.seed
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
            0 => pick(BACK, 0),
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
        assert!(BACK.contains(&Talk::new(3, false, 14).line()));
    }
}
