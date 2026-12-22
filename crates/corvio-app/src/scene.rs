//! The moving pictures behind the notes. Everything is placed by the song's
//! position, so a paused song is a still picture and nothing extra is
//! repainted. Who drew the layers: `docs/CREDITS.md`.

use egui::{Color32, Painter, Pos2, Rect, TextureHandle, Vec2};

use crate::theme::{th, Picture, Theme};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Scene {
    Off,
    Evening,
    EndCredits,
    TokyoNight,
}

/// The setting that leaves the choice to the theme.
pub const BY_THEME: &str = "By theme";

impl Scene {
    pub const NAMES: [(&'static str, Self); 4] = [
        ("Off", Self::Off),
        ("Evening", Self::Evening),
        ("End credits", Self::EndCredits),
        ("Tokyo night", Self::TokyoNight),
    ];

    pub fn chosen(name: &str, t: Theme) -> Self {
        let named = Self::NAMES.iter().find(|x| x.0 == name);
        named.map_or_else(
            || match t.picture {
                Picture::EndCredits => Self::EndCredits,
                Picture::TokyoNight => Self::TokyoNight,
                Picture::None if t.simple => Self::Evening,
                Picture::None => Self::Off,
            },
            |x| x.1,
        )
    }

    fn stages(self) -> &'static [Stage] {
        match self {
            Self::Off | Self::Evening => &[],
            Self::EndCredits => &[DAY, SUNSET, FOREST, TOWN],
            Self::TokyoNight => &[CITY],
        }
    }
}

struct Layer {
    file: &'static [u8],
    /// How far down the stage it starts, in its own pixels.
    top: f32,
    /// Pixels it moves in a second of song.
    speed: f32,
    tint: Color32,
}

struct Stage {
    /// In its own pixels.
    height: f32,
    layers: &'static [Layer],
}

const PLAIN: Color32 = Color32::WHITE;
const NIGHT: Color32 = Color32::from_rgb(96, 104, 178);

macro_rules! layer {
    ($file:literal, $top:expr, $speed:expr, $tint:expr) => {
        Layer {
            file: include_bytes!(concat!("../assets/scenes/", $file, ".png")),
            top: $top,
            speed: $speed,
            tint: $tint,
        }
    };
}

const DAY: Stage = Stage {
    height: 127.0,
    layers: &[
        layer!("day_sky", 0.0, 1.5, PLAIN),
        layer!("day_clouds", 0.0, 5.0, PLAIN),
        layer!("day_sea", 105.0, 14.0, PLAIN),
    ],
};
const SUNSET: Stage = Stage {
    height: 127.0,
    layers: &[
        layer!("sunset_sky", 0.0, 1.5, PLAIN),
        layer!("sunset_clouds", 0.0, 5.0, PLAIN),
        layer!("sunset_sea", 105.0, 14.0, PLAIN),
    ],
};
const FOREST: Stage = Stage {
    height: 160.0,
    layers: &[
        layer!("forest_sky", 0.0, 0.5, NIGHT),
        layer!("forest_far", 0.0, 2.0, NIGHT),
        layer!("forest_mountains", 0.0, 4.0, NIGHT),
        layer!("forest_trees", 0.0, 10.0, NIGHT),
        layer!("forest_near", 0.0, 20.0, NIGHT),
    ],
};
const TOWN: Stage = Stage {
    height: 170.0,
    layers: &[
        layer!("city_night", 0.0, 0.0, PLAIN),
        layer!("city_stars", 0.0, 0.5, PLAIN),
        layer!("city_back_blue", 0.0, 2.0, PLAIN),
        layer!("city_front", 0.0, 6.0, PLAIN),
        layer!("city_water_blue", 0.0, 6.0, PLAIN),
    ],
};
const CITY: Stage = Stage {
    height: 170.0,
    layers: &[
        layer!("city_neon", 0.0, 0.0, PLAIN),
        layer!("city_stars", 0.0, 0.5, PLAIN),
        layer!("city_back_neon", 0.0, 3.0, PLAIN),
        layer!("city_front", 0.0, 9.0, PLAIN),
        layer!("city_water_neon", 0.0, 9.0, PLAIN),
    ],
};

/// Which stage `part` (0 to 1) of the song is in, and how much of the next
/// one shows. The change takes the last tenth of a stage.
fn stage_at(part: f64, count: usize) -> (usize, f32) {
    let at = part.clamp(0.0, 1.0) * count as f64;
    let now = (at as usize).min(count - 1);
    let into = ((at - now as f64 - 0.9) / 0.1).clamp(0.0, 1.0) as f32;
    (now, if now + 1 < count { into } else { 0.0 })
}

/// A scene with its layers ready to draw.
pub struct Board {
    pub scene: Scene,
    layers: Vec<Vec<TextureHandle>>,
}

impl Board {
    pub fn load(ctx: &egui::Context, scene: Scene) -> Self {
        let options = egui::TextureOptions {
            wrap_mode: egui::TextureWrapMode::Repeat,
            ..egui::TextureOptions::NEAREST
        };
        let load = |l: &Layer| {
            let pic = image::load_from_memory(l.file).expect("built in");
            let pic = pic.to_rgba8();
            let size = [pic.width() as usize, pic.height() as usize];
            let pic = egui::ColorImage::from_rgba_unmultiplied(size, pic.as_raw());
            ctx.load_texture("scene", pic, options)
        };
        let stages = scene.stages().iter();
        let layers = stages.map(|s| s.layers.iter().map(load).collect());
        Self {
            scene,
            layers: layers.collect(),
        }
    }

    /// Fill `rect` for `pos` seconds into a song, `part` (0 to 1) of the way
    /// through. `dark` is how much of it the notes' own background covers.
    pub fn paint(&self, p: &Painter, rect: Rect, pos: f64, part: f64, dark: f32) {
        match self.scene {
            Scene::Off => return,
            // Already dark enough.
            Scene::Evening => return crate::widgets::evening(p, rect, pos as f32),
            _ => {}
        }
        let (now, next) = stage_at(part, self.layers.len());
        self.stage(p, rect, now, pos, 1.0);
        if next > 0.0 {
            self.stage(p, rect, now + 1, pos, next);
        }
        p.rect_filled(rect, 0.0, th().well.gamma_multiply(dark));
        // The words run along the foot.
        let foot = Rect::from_min_max(Pos2::new(rect.left(), rect.bottom() - 34.0), rect.max);
        p.rect_filled(foot, 0.0, th().well.gamma_multiply(0.6));
    }

    /// Whether it is a picture, which can hide notes in its own colours.
    pub fn busy(&self) -> bool {
        !self.layers.is_empty()
    }

    fn stage(&self, p: &Painter, rect: Rect, n: usize, pos: f64, show: f32) {
        let stage = &self.scene.stages()[n];
        // Whole screen pixels for each of its own keep pixel art even.
        let dots = p.ctx().pixels_per_point();
        let scale = (rect.height() * dots / stage.height).ceil().max(1.0) / dots;
        let top = rect.bottom() - stage.height * scale;
        for (l, pic) in stage.layers.iter().zip(&self.layers[n]) {
            let size = pic.size_vec2();
            let y = top + l.top * scale;
            let area = Rect::from_x_y_ranges(rect.x_range(), y..=y + size.y * scale);
            let moved = (pos * l.speed as f64 * (scale * dots) as f64).round();
            let moved = moved / (scale * dots) as f64 / size.x as f64;
            let left = moved.fract() as f32;
            let uv = Rect::from_min_size(
                Pos2::new(left, 0.0),
                Vec2::new(rect.width() / (size.x * scale), 1.0),
            );
            p.image(pic.id(), area, uv, l.tint.gamma_multiply(show));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_song_travels_through_every_stage() {
        assert_eq!(stage_at(0.0, 4), (0, 0.0));
        assert_eq!(stage_at(0.3, 4), (1, 0.0));
        let (now, next) = stage_at(0.2375, 4);
        assert!(now == 0 && (next - 0.5).abs() < 0.01, "{now} {next}");
        // The last one stays to the end, and past it.
        assert_eq!(stage_at(1.0, 4), (3, 0.0));
        assert_eq!(stage_at(7.0, 1), (0, 0.0));
    }

    #[test]
    fn layers_fill_their_stage() {
        for (name, s) in Scene::NAMES {
            for l in s.stages().iter().flat_map(|s| s.layers) {
                assert!(image::load_from_memory(l.file).is_ok(), "{name}");
            }
            for s in s.stages() {
                let ends = |l: &Layer| {
                    let pic = image::load_from_memory(l.file).unwrap();
                    l.top + pic.height() as f32 == s.height
                };
                assert!(s.layers.iter().any(ends), "{name}");
            }
        }
    }
}
