//! The front page: covers of different sizes in one wall, a coloured block
//! before each group, filters at the right, and Crovious on top of it.

use super::*;
use crate::hud;
use crate::theme::{on, shade};
use egui::{pos2, vec2, Align2, FontId, Rect, Stroke};

#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Group {
    #[default]
    Artist,
    Genre,
    Decade,
}

/// What the library is narrowed down to.
#[derive(Default, Clone, PartialEq)]
pub(super) struct Sieve {
    pub genre: Option<String>,
    pub decade: Option<i64>,
    pub format: Option<String>,
}

impl Sieve {
    fn any(&self) -> bool {
        *self != Self::default()
    }

    pub(super) fn lets(&self, t: &corvio_core::library::TrackRow) -> bool {
        self.genre.as_ref().is_none_or(|g| *g == t.genre)
            && self.decade.is_none_or(|d| d == t.year / 10 * 10)
            && self
                .format
                .as_ref()
                .is_none_or(|f| *f == format_of(&t.path))
    }
}

fn format_of(path: &str) -> String {
    let x = Path::new(path).extension().and_then(|x| x.to_str());
    x.unwrap_or_default().to_ascii_uppercase()
}

/// How many songs there are of each kind, the largest first.
#[derive(Default)]
pub(super) struct Kinds {
    genre: Vec<(String, usize)>,
    decade: Vec<(i64, usize)>,
    format: Vec<(String, usize)>,
}

impl Kinds {
    pub(super) fn count<'a>(
        tracks: impl Iterator<Item = &'a corvio_core::library::TrackRow>,
    ) -> Self {
        use std::collections::HashMap;
        let (mut g, mut d, mut f) = (HashMap::new(), HashMap::new(), HashMap::new());
        for t in tracks {
            if !t.genre.is_empty() {
                *g.entry(t.genre.clone()).or_insert(0) += 1;
            }
            if t.year > 0 {
                *d.entry(t.year / 10 * 10).or_insert(0) += 1;
            }
            *f.entry(format_of(&t.path)).or_insert(0) += 1;
        }
        let mut k = Self {
            genre: g.into_iter().collect(),
            decade: d.into_iter().collect(),
            format: f.into_iter().collect(),
        };
        k.genre.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        k.format.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
        k.decade.sort();
        k
    }
}

#[derive(Clone)]
enum What {
    /// The block before a group: its name, what is in it, and whether it
    /// leads anywhere.
    Head(String, String, bool),
    /// Position in the list of albums.
    Album(usize),
    /// Position in the list of opened songs.
    Song(usize),
    Open,
    Demo,
    Folder,
}

#[derive(Clone)]
struct Tile {
    what: What,
    color: Color32,
    /// Column, row, and how many of each.
    at: [usize; 4],
}

#[derive(Default)]
pub(super) struct Wall {
    pub(super) group: Group,
    pub(super) sieve: Sieve,
    pub(super) kinds: Kinds,
    tiles: Vec<Tile>,
    /// What the tiles were laid out for.
    made_for: Option<(usize, u64, Color32)>,
    /// Goes up when the songs change.
    pub(super) edition: u64,
    /// The tile Crovious sits on, how often he has moved, where he was last
    /// seen, and what he left when.
    perch: Option<usize>,
    hops: usize,
    seat: Option<Rect>,
    left: Option<(egui::Pos2, f64)>,
}

fn hash(s: &str) -> u32 {
    let s = s.to_lowercase();
    s.bytes().fold(2_166_136_261, |h, b| {
        (h ^ b as u32).wrapping_mul(16_777_619)
    })
}

/// The colour of an artist or group: always the same one.
pub(super) fn colour_of(name: &str) -> Color32 {
    hue(((hash(name) >> 7) % 14) as f32 / 14.0)
}

/// A colour for one of several groups, `h` from 0 to 1.
pub(super) fn hue(h: f32) -> Color32 {
    let (s, v) = if th().is_light() {
        (0.55, 0.72)
    } else {
        (0.62, 0.70)
    };
    egui::ecolor::HsvaGamma { h, s, v, a: 1.0 }.into()
}

/// Fill a grid from the top left without holes. Each tile gets the size it
/// wants, or the largest one that fits where its turn comes.
fn pack(wanted: &[(usize, usize)], columns: usize) -> Vec<[usize; 4]> {
    let mut full: Vec<Vec<bool>> = Vec::new();
    let mut out = Vec::with_capacity(wanted.len());
    let mut from = 0;
    for &(w, h) in wanted {
        let (x, y) = loop {
            if full.len() <= from {
                full.push(vec![false; columns]);
            }
            match full[from].iter().position(|f| !f) {
                Some(x) => break (x, from),
                None => from += 1,
            }
        };
        while full.len() < y + 2 {
            full.push(vec![false; columns]);
        }
        let free = |w: usize, h: usize| {
            x + w <= columns && (y..y + h).all(|r| full[r][x..x + w].iter().all(|f| !f))
        };
        let sizes = [(w, h), (1, h), (w, 1), (1, 1)];
        let (w, h) = sizes.into_iter().find(|s| free(s.0, s.1)).unwrap();
        for r in &mut full[y..y + h] {
            r[x..x + w].fill(true);
        }
        out.push([x, y, w, h]);
    }
    // What is over at the end of a row goes to its last tile.
    for (y, row) in full.iter().enumerate() {
        let Some(x) = row.iter().rposition(|f| *f).map(|x| x + 1) else {
            continue;
        };
        let room = columns - x;
        let last = out
            .iter_mut()
            .find(|t| t[1] == y && t[3] == 1 && t[0] + t[2] == x);
        if let Some(t) = last.filter(|_| room > 0) {
            t[2] += room.min(2);
        }
    }
    out
}

/// The part of a square picture that fills a rectangle.
fn part(r: Rect) -> Rect {
    let s = r.size() / r.width().max(r.height());
    let m = pos2(0.5, 0.5);
    Rect::from_min_max(m - s * 0.5, m + s * 0.5)
}

impl App {
    /// The tiles, laid out once for each width and choice of songs.
    fn lay_out(&mut self, columns: usize) {
        let w = &self.shelf.wall;
        let key = (columns, w.edition, th().key);
        if w.made_for == Some(key) {
            return;
        }
        let mut list: Vec<(What, Color32, (usize, usize))> = Vec::new();
        let narrowed = w.sieve.any() || !self.search.is_empty();
        if !self.recent.is_empty() && !narrowed {
            list.push((
                What::Head("Recent".into(), String::new(), false),
                th().key,
                (1, 1),
            ));
            for (n, &i) in self.recent.iter().take(7).enumerate() {
                let Some(s) = self.library.get(i) else {
                    continue;
                };
                let size = if n == 0 { (2, 2) } else { (1, 1) };
                list.push((What::Song(i), colour_of(&s.artist), size));
            }
        }
        let albums = &self.shelf.albums;
        let name = |a: &library::Album| {
            let t = &self.index.tracks[a.tracks[0]];
            match w.group {
                Group::Artist => a.artist.clone(),
                Group::Genre if t.genre.is_empty() => "Other".into(),
                Group::Genre => t.genre.clone(),
                Group::Decade if t.year == 0 => "No year".into(),
                Group::Decade => format!("{}s", t.year / 10 * 10),
            }
        };
        let mut groups: std::collections::BTreeMap<String, Vec<usize>> = Default::default();
        for (i, a) in albums.iter().enumerate() {
            groups.entry(name(a)).or_default().push(i);
        }
        // Those with one album would be as many blocks as covers.
        let (mut groups, alone): (Vec<_>, Vec<_>) = groups.into_iter().partition(|g| g.1.len() > 1);
        let alone: Vec<usize> = alone.into_iter().flat_map(|g| g.1).collect();
        if !alone.is_empty() {
            groups.push((String::new(), alone));
        }
        let only = groups.len() == 1;
        for (name, all) in groups {
            let c = colour_of(&name);
            let n = library::count(all.len(), "album");
            if !name.is_empty() {
                list.push((What::Head(name, n, true), c, (1, 1)));
            } else if !only {
                list.push((What::Head("More".into(), n, false), th().key, (1, 1)));
            }
            for (k, i) in all.iter().enumerate() {
                let a = &albums[*i];
                let h = hash(&a.name) >> 5;
                // The first of a larger group is big; some others are tall or
                // wide, always the same ones.
                let size = match (k, h % 6) {
                    (0, _) if all.len() > 2 => (2, 2),
                    (_, 0) => (1, 2),
                    (_, 1) => (2, 1),
                    (0, 2) => (2, 2),
                    _ => (1, 1),
                };
                list.push((What::Album(*i), colour_of(&a.artist), size));
            }
        }
        if list.is_empty() && !narrowed {
            let t = th();
            list = vec![
                (What::Open, t.song, (2, 2)),
                (What::Folder, t.key, (1, 1)),
                (What::Demo, t.you, (2, 1)),
            ];
        }
        let sizes: Vec<_> = list.iter().map(|l| l.2).collect();
        let places = pack(&sizes, columns);
        let tiles = list.into_iter().zip(places);
        let tiles = tiles.map(|((what, color, _), at)| Tile { what, color, at });
        self.shelf.wall.tiles = tiles.collect();
        self.shelf.wall.made_for = Some(key);
    }

    /// The front page.
    pub(super) fn wall_view(&mut self, ui: &mut egui::Ui) {
        const GAP: f32 = 8.0;
        let room = ui.available_rect_before_wrap();
        let width = room.width() - 12.0;
        // Few covers are large, many are small.
        let many = self.shelf.albums.len() * 2 + self.recent.len().min(8) + 2;
        let side = (width * room.height() / many as f32).sqrt();
        let side = side.clamp(112.0, 190.0);
        let columns = ((width + GAP) / (side + GAP)).round().max(2.0) as usize;
        let side = (width + GAP) / columns as f32 - GAP;
        self.lay_out(columns);
        let tiles = std::mem::take(&mut self.shelf.wall.tiles);
        let rows = tiles.iter().map(|t| t.at[1] + t.at[3]).max().unwrap_or(0);
        let mut did = None;
        egui::ScrollArea::vertical()
            .id_salt("wall")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let size = vec2(width, rows as f32 * (side + GAP));
                let (all, _) = ui.allocate_exact_size(size, egui::Sense::hover());
                let place = |t: &Tile| {
                    let [x, y, w, h] = t.at.map(|n| n as f32);
                    let step = side + GAP;
                    let at = all.min + vec2(x * step, y * step);
                    Rect::from_min_size(at, vec2(w * step - GAP, h * step - GAP))
                };
                for (i, t) in tiles.iter().enumerate() {
                    let r = place(t);
                    if !ui.is_rect_visible(r) {
                        continue;
                    }
                    if let Some(k) = self.tile(ui, i, r, t) {
                        did = Some((i, k));
                    }
                }
                if self.set.crovious {
                    let seats: Vec<Rect> = tiles.iter().map(place).collect();
                    self.crovious(ui, &seats, room);
                }
            });
        let what = did.map(|(i, k)| (tiles[i].what.clone(), k));
        // A new layout may have been asked for meanwhile.
        self.shelf.wall.tiles = tiles;
        match what {
            Some((What::Open, _)) => {
                self.open_song_dialog();
                if self.tab == Tab::Library && self.playing.opening() {
                    self.go_to(Tab::Player);
                }
            }
            Some((What::Demo, _)) => {
                self.open_demo();
                if self.tab == Tab::Library {
                    self.go_to(Tab::Player);
                }
            }
            Some((What::Folder, _)) => self.add_folder(),
            Some((What::Song(i), _)) => {
                let p = PathBuf::from(&self.library[i].path);
                if !p.exists() {
                    self.status = format!("File not found: {}", p.display());
                } else if self.tab == Tab::Library {
                    self.go_to(Tab::Player);
                    self.open_list(vec![p], 0, true);
                } else {
                    self.open_song(p);
                }
            }
            Some((What::Album(i), play)) => {
                let a = self.shelf.albums[i].clone();
                if play {
                    self.play_tracks(&a.tracks, 0);
                } else {
                    self.go_to(Tab::Library);
                    self.shelf.page = Some(library::Page::Album(a));
                }
            }
            Some((What::Head(name, ..), _)) => match self.shelf.wall.group {
                Group::Artist => {
                    self.go_to(Tab::Library);
                    self.shelf.page = Some(library::Page::Artist(name));
                }
                Group::Genre if name != "Other" => {
                    self.shelf.wall.sieve.genre = Some(name);
                    self.search_again();
                }
                Group::Decade => {
                    let year = name.trim_end_matches('s').parse().ok();
                    self.shelf.wall.sieve.decade = year.or(Some(0));
                    self.search_again();
                }
                _ => {}
            },
            None => {}
        }
    }

    /// One tile. Some(true) to play it, Some(false) to open it.
    fn tile(&mut self, ui: &mut egui::Ui, i: usize, r: Rect, tile: &Tile) -> Option<bool> {
        let t = th();
        let id = ui.id().with(("tile", i));
        let head = matches!(tile.what, What::Head(_, _, false));
        let sense = if head {
            egui::Sense::hover()
        } else {
            egui::Sense::click()
        };
        let resp = ui.interact(r, id, sense);
        let (name, sub, song) = match &tile.what {
            What::Head(name, n, _) => (name.clone(), n.clone(), None),
            What::Album(i) => {
                let a = &self.shelf.albums[*i];
                let first = self.index.tracks[a.tracks[0]].path.clone();
                (a.name.clone(), a.artist.clone(), Some(first))
            }
            What::Song(i) => {
                let s = &self.library[*i];
                (s.title.clone(), s.artist.clone(), Some(s.path.clone()))
            }
            What::Open => ("Open file".into(), String::new(), None),
            What::Demo => ("Demo song".into(), String::new(), None),
            What::Folder => ("Add folder".into(), String::new(), None),
        };
        if !head {
            let kind = egui::WidgetType::Button;
            resp.widget_info(|| egui::WidgetInfo::labeled(kind, true, &name));
        }
        let near = resp.hovered() || resp.has_focus();
        let art = song.as_ref().and_then(|s| self.shelf.covers.get(s));
        let art = art.map(|a| a.id());
        let p = ui.painter();
        let lean = if head {
            Vec2::ZERO
        } else {
            hud::lean(ui, id, &resp)
        };
        let block = song.is_none();
        let plain = if block {
            tile.color
        } else {
            shade(tile.color, -0.62)
        };
        if t.simple {
            let round = t.corner.min(14);
            p.rect_filled(r, round, plain);
            if let Some(a) = art {
                let s = egui::epaint::RectShape::filled(r, round, Color32::WHITE);
                p.add(s.with_texture(a, part(r)));
            }
        } else {
            p.rect_filled(r, 0.0, t.well);
            let face = art.map(|a| (a, part(r))).ok_or(plain);
            let corners = hud::plate(p, r.shrink(lean.length() * 3.0), lean, face);
            if near && !head {
                hud::outline(p, corners, Stroke::new(1.5, tile.color));
            }
        }
        let large = r.height() > 220.0;
        let shift = lean * 5.0;
        let clip = p.with_clip_rect(r);
        if art.is_none() && !block {
            let first = name.chars().next().unwrap_or(' ').to_uppercase();
            let font = FontId::proportional(r.height() * 0.42);
            let at = r.center() - vec2(0.0, 12.0) + shift;
            let ink = shade(tile.color, -0.15);
            clip.text(at, Align2::CENTER_CENTER, first.to_string(), font, ink);
        }
        let write = |y: f32, text: &str, size: f32, ink: Color32| {
            let font = FontId::proportional(size);
            let mut job = egui::text::LayoutJob::simple_singleline(text.into(), font, ink);
            job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 20.0);
            clip.galley(pos2(r.left() + 10.0, y) + shift, clip.layout_job(job), ink);
        };
        if block {
            let ink = on(tile.color);
            let size = if large { 24.0 } else { 17.0 };
            let font = FontId::proportional(size);
            let g = clip.layout(name.clone(), font, ink, r.width() - 20.0);
            let at = r.left_top() + vec2(10.0, 10.0) + shift;
            clip.with_clip_rect(r.with_max_y(r.bottom() - 26.0))
                .galley(at, g, ink);
            write(r.bottom() - 24.0, &sub, 12.0, ink);
        } else {
            let (a, b) = if large { (18.0, 13.0) } else { (13.5, 11.5) };
            let tall = a + b + 20.0;
            let foot = r.with_min_y(r.bottom() - tall - 24.0);
            let dark = Color32::from_black_alpha(215);
            if !t.simple {
                hud::fade(&clip, foot, Color32::TRANSPARENT, dark);
            } else {
                let c = t.corner.min(14);
                let low = egui::CornerRadius {
                    sw: c,
                    se: c,
                    ..Default::default()
                };
                let foot = r.with_min_y(r.bottom() - tall);
                clip.rect_filled(foot, low, dark);
            }
            write(r.bottom() - tall + 4.0, &name, a, Color32::WHITE);
            let pale = Color32::from_gray(200);
            write(r.bottom() - b - 9.0, &sub, b, pale);
            // The artist's colour, always at the same place.
            let bar = Rect::from_min_size(
                r.left_bottom() - vec2(0.0, tall - 6.0),
                vec2(4.0, tall - 14.0),
            );
            clip.rect_filled(bar.translate(shift), 0.0, tile.color);
        }
        let mut did = None;
        if let (true, What::Album(i)) = (near, &tile.what) {
            let c = r.right_top() + vec2(-24.0, 24.0);
            let over = ui.input(|x| x.pointer.hover_pos());
            let over = over.is_some_and(|m| m.distance(c) < 17.0);
            let fill = if over { t.lit } else { t.song };
            clip.circle_filled(c, 16.0, fill);
            crate::controls::symbol(ui, Icon::Play, c, 12.0, on(fill));
            let tracks = self.shelf.albums[*i].tracks.clone();
            let mut to = None;
            resp.context_menu(|ui| {
                if ui.button("Play").clicked() {
                    did = Some(true);
                    ui.close_menu();
                }
                to = self.track_menu(ui, &tracks);
            });
            if let Some(to) = to {
                self.keep(to, &tracks);
            }
            if resp.clicked() && over {
                return Some(true);
            }
        }
        if resp.double_clicked() && matches!(tile.what, What::Album(_)) {
            return Some(true);
        }
        did.or(resp.clicked().then_some(false))
    }

    /// He sits on the edge of a cover, and hops to another when clicked or
    /// when his own goes out of sight.
    fn crovious(&mut self, ui: &mut egui::Ui, tiles: &[Rect], view: Rect) {
        let tall = if th().simple { 128.0 } else { 104.0 };
        let size = crate::mascot::size(tall);
        let now = ui.input(|i| i.time);
        let above = |r: &Rect| {
            let at = pos2(r.center().x - size.x * 0.5, r.top() - tall + 1.0);
            Rect::from_min_size(at, size)
        };
        // Where all of him is in sight, with room for what he says.
        let seen = |s: &Rect| s.top() > view.top() + 4.0 && s.bottom() < view.bottom() - 30.0;
        let good = tiles.iter().map(above).enumerate();
        let good: Vec<(usize, Rect)> = good.filter(|s| seen(&s.1)).collect();
        let roomy = |s: &&(usize, Rect)| s.1.left() > view.left() + 340.0;
        let best: Vec<_> = good.iter().filter(roomy).copied().collect();
        let all = if best.is_empty() { good.clone() } else { best };
        // With nothing to sit on, the floor will do.
        let floor = Rect::from_min_size(view.right_bottom() - size - vec2(24.0, 0.0), size);
        let start = self.talk.start();
        let w = &mut self.shelf.wall;
        let choose = |n: usize| {
            let k = (start + n * 7) % all.len().max(1);
            all.get(k).map(|s| s.0)
        };
        let place = |k: Option<usize>| {
            let own = good.iter().find(|s| Some(s.0) == k);
            own.map_or(floor, |s| s.1)
        };
        // His own tile may have gone out of sight, or come back into it.
        if !good.iter().any(|s| Some(s.0) == w.perch) && (w.perch.is_some() || !all.is_empty()) {
            if let Some(old) = w.seat {
                w.left = Some((old.min, now));
            }
            w.perch = choose(w.hops);
        }
        let seat = place(w.perch);
        w.seat = Some(seat);
        // A hop: along, and up and down again.
        let mut at = seat;
        if let Some((from, since)) = w.left {
            let f = ((now - since) / 0.45) as f32;
            if f < 1.0 {
                let ease = f * f * (3.0 - 2.0 * f);
                let up = vec2(0.0, -70.0 * (f * std::f32::consts::PI).sin());
                at = Rect::from_min_size(from + (seat.min - from) * ease + up, size);
                ui.ctx().request_repaint();
            } else {
                w.left = None;
            }
        }
        let r = ui.interact(at, ui.id().with("crovious"), egui::Sense::click());
        r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, "Crovious"));
        if r.clicked() {
            if self.set.crovious_box {
                self.talk.poke();
                w.hops += 1;
                w.perch = choose(w.hops);
                w.left = Some((at.min, now));
            }
            self.set.crovious_box = true;
        }
        if self.crow.is_none() {
            self.crow = crate::mascot::load(ui.ctx(), th());
        }
        if let Some(crow) = &self.crow {
            crate::mascot::sit(ui, at, crow);
        }
        if self.set.crovious_box && self.shelf.wall.left.is_none() {
            self.bubble(ui, seat, view);
        }
    }

    /// What he says, with the tail of the box at his beak.
    fn bubble(&mut self, ui: &mut egui::Ui, seat: Rect, view: Rect) {
        let text = self.talk.line();
        let font = FontId::proportional(14.0);
        let room = (seat.left() - view.left() - 30.0).clamp(160.0, 330.0);
        let g = ui
            .painter()
            .layout(text.into(), font, th().text, room - 58.0);
        let size = g.size() + vec2(58.0, 22.0);
        let mid = crate::mascot::beak(seat);
        let right = seat.left() - 8.0;
        let rect = Rect::from_min_size(pos2(right - size.x, mid - size.y * 0.5), size);
        let p = ui.painter();
        let line = Stroke::new(1.0, shade(th().key, 0.2));
        let inside = egui::StrokeKind::Inside;
        p.rect_filled(rect.translate(vec2(0.0, 3.0)), th().corner, th().edge);
        p.rect(rect, th().corner, th().well, line, inside);
        let tail = |x: f32, y: f32| rect.right_center() + vec2(x, y);
        p.add(egui::Shape::convex_polygon(
            vec![tail(-1.5, -7.0), tail(9.0, 0.0), tail(-1.5, 7.0)],
            th().well,
            Stroke::NONE,
        ));
        p.line_segment([tail(-0.5, -7.0), tail(9.0, 0.0)], line);
        p.line_segment([tail(9.0, 0.0), tail(-0.5, 7.0)], line);
        p.galley(rect.left_top() + vec2(12.0, 11.0), g, th().text);
        let x = Rect::from_center_size(rect.right_center() - vec2(22.0, 0.0), vec2(26.0, 22.0));
        if ui.put(x, Key::icon(Icon::Close, "Close")).clicked() {
            self.set.crovious_box = false;
        }
    }

    /// Filters and grouping, at the right of the library.
    pub(super) fn rail(&mut self, ui: &mut egui::Ui) {
        let before = (self.shelf.wall.sieve.clone(), self.shelf.wall.group);
        let (mut open, mut demo, mut folder) = (false, false, false);
        let foot = 116.0;
        let list = ui.available_height() - foot;
        let covers = self.shelf.view == library::View::Covers;
        egui::ScrollArea::vertical()
            .id_salt("rail")
            .max_height(list)
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                let w = &mut self.shelf.wall;
                let name = |ui: &mut egui::Ui, text: &str| {
                    ui.add_space(8.0);
                    ui.label(RichText::new(text).small().weak());
                    ui.add_space(2.0);
                };
                ui.spacing_mut().item_spacing.y = 1.0;
                if covers {
                    name(ui, "Group by");
                    for (g, n) in [
                        (Group::Artist, "Artist"),
                        (Group::Genre, "Genre"),
                        (Group::Decade, "Decade"),
                    ] {
                        if choice(ui, n, "", w.group == g, None) {
                            w.group = g;
                        }
                    }
                }
                let Kinds {
                    genre,
                    decade,
                    format,
                } = &w.kinds;
                let s = &mut w.sieve;
                if !genre.is_empty() {
                    name(ui, "Genre");
                    for (g, n) in genre.iter().take(14) {
                        let on = s.genre.as_ref() == Some(g);
                        if choice(ui, g, &n.to_string(), on, Some(colour_of(g))) {
                            s.genre = (!on).then(|| g.clone());
                        }
                    }
                }
                if !decade.is_empty() {
                    name(ui, "Decade");
                    for (d, n) in decade {
                        let on = s.decade == Some(*d);
                        if choice(ui, &format!("{d}s"), &n.to_string(), on, None) {
                            s.decade = (!on).then_some(*d);
                        }
                    }
                }
                if format.len() > 1 || s.format.is_some() {
                    name(ui, "Format");
                    for (f, n) in format {
                        let on = s.format.as_ref() == Some(f);
                        if choice(ui, f, &n.to_string(), on, None) {
                            s.format = (!on).then(|| f.clone());
                        }
                    }
                }
                if s.any() {
                    ui.add_space(8.0);
                    if ui.key("Clear filters").clicked() {
                        *s = Sieve::default();
                    }
                }
            });
        ui.add_space(6.0);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.add_enabled_ui(!self.playing.opening(), |ui| {
            let size = vec2(ui.available_width(), 32.0);
            let main = Key::new("Open file").fill(th().song).min_size(size);
            open = ui.add(main).clicked();
            folder = ui.add(Key::new("Add folder").min_size(size)).clicked();
            demo = ui.add(Key::new("Demo song").min_size(size)).clicked();
        });
        if before != (self.shelf.wall.sieve.clone(), self.shelf.wall.group) {
            self.search_again();
        }
        if open {
            self.open_song_dialog();
        }
        if folder {
            self.add_folder();
        }
        if demo {
            self.open_demo();
        }
        if (open || demo) && self.playing.opening() && self.tab == Tab::Library {
            self.go_to(Tab::Player);
        }
    }
}

/// A row of the rail: a lamp, a name and a number.
fn choice(ui: &mut egui::Ui, name: &str, n: &str, on: bool, color: Option<Color32>) -> bool {
    let t = th();
    let size = vec2(ui.available_width(), 22.0);
    let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click());
    let kind = egui::WidgetType::SelectableLabel;
    resp.widget_info(|| egui::WidgetInfo::selected(kind, true, on, name));
    let p = ui.painter().with_clip_rect(r);
    if on || resp.hovered() || resp.has_focus() {
        let by = if on { 0.16 } else { 0.07 };
        p.rect_filled(r, t.corner.min(6), t.lit.gamma_multiply(by));
    }
    let lamp = Rect::from_center_size(r.left_center() + vec2(9.0, 0.0), vec2(6.0, 6.0));
    let c = color.unwrap_or(t.song);
    let dim = if on || color.is_some() { 1.0 } else { 0.25 };
    p.rect_filled(lamp, 1.0, c.gamma_multiply(dim));
    let ink = if on { t.lit } else { t.text };
    let small = FontId::proportional(13.0);
    let mut job = egui::text::LayoutJob::simple_singleline(name.into(), small, ink);
    job.wrap = egui::text::TextWrapping::truncate_at_width(r.width() - 60.0);
    let g = p.layout_job(job);
    p.galley(
        pos2(r.left() + 20.0, r.center().y - g.size().y * 0.5),
        g,
        ink,
    );
    let right = r.right_center() - vec2(6.0, 0.0);
    p.text(
        right,
        Align2::RIGHT_CENTER,
        n,
        FontId::proportional(11.0),
        t.weak,
    );
    resp.clicked()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wall_has_no_holes_and_nothing_overlaps() {
        for columns in 2..9 {
            let sizes = [(2, 2), (1, 1), (1, 2), (2, 1), (1, 1)];
            let wanted: Vec<_> = (0..40).map(|i| sizes[(i * 7 + i / 3) % 5]).collect();
            let all = pack(&wanted, columns);
            let rows = all.iter().map(|t| t[1] + t[3]).max().unwrap();
            let mut seen = vec![vec![0; columns]; rows];
            for [x, y, w, h] in all {
                for row in &mut seen[y..y + h] {
                    row[x..x + w].iter_mut().for_each(|c| *c += 1);
                }
            }
            assert!(seen.iter().flatten().all(|&c| c <= 1));
            // Only the end may be ragged.
            let whole = seen[..rows - 2].iter().flatten();
            assert!(whole.into_iter().all(|&c| c == 1), "{columns} columns");
        }
    }
}
