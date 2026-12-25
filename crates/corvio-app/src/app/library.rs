//! The library: songs, albums, artists and playlists.

use super::*;
pub(super) use corvio_core::library::Album;
use corvio_core::library::{self, Column};
use corvio_core::playlist;
use std::collections::HashMap;
use std::sync::mpsc::Sender;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum View {
    /// Covers of different sizes: the front page.
    Covers,
    Songs,
    Artists,
    Playlists,
    /// Songs with notes or progress.
    Opened,
    Recordings,
}

/// Something opened from one of the views.
pub(super) enum Page {
    Album(Album),
    Artist(String),
    List(i64),
}

pub(super) struct Shelf {
    pub(super) view: View,
    pub(super) page: Option<Page>,
    pub(super) wall: wall::Wall,
    sort: Option<(Column, bool)>,
    pub(super) albums: Vec<Album>,
    artists: Vec<(String, usize)>,
    playlists: Vec<(i64, String)>,
    /// The songs of the playlist that is open.
    list: Vec<PathBuf>,
    /// The playlist's name while it is being typed.
    naming: Option<String>,
    pub(super) covers: Covers,
}

impl Shelf {
    pub(super) fn new(ctx: &egui::Context) -> Self {
        Self {
            view: View::Covers,
            page: None,
            wall: Default::default(),
            sort: None,
            albums: Vec::new(),
            artists: Vec::new(),
            playlists: Vec::new(),
            list: Vec::new(),
            naming: None,
            covers: Covers::new(ctx),
        }
    }

    /// Whether what is shown can be filtered.
    pub(super) fn has_rail(&self) -> bool {
        self.page.is_none() && matches!(self.view, View::Covers | View::Songs | View::Artists)
    }
}

/// Small covers, read on a thread of their own and only when they come into
/// view.
pub(super) struct Covers {
    ask: Sender<String>,
    got: Receiver<(String, Option<egui::ColorImage>)>,
    /// None while it is being read, or if there is none.
    have: HashMap<String, Option<egui::TextureHandle>>,
}

impl Covers {
    /// Enough for a few screens; more would only take memory.
    const MOST: usize = 240;

    fn new(ctx: &egui::Context) -> Self {
        let (ask, asked) = channel::<String>();
        let (tx, got) = channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let mut todo = Vec::new();
            loop {
                if todo.is_empty() {
                    let Ok(p) = asked.recv() else { return };
                    todo.push(p);
                }
                todo.extend(asked.try_iter());
                // What came into view last is what is being looked at.
                let Some(path) = todo.pop() else { continue };
                let pic = corvio_core::audio::cover::find(Path::new(&path));
                let pic = pic.and_then(|b| decode_picture(&b)).map(|p| {
                    let p = p.resize_to_fill(256, 256, image::imageops::FilterType::Triangle);
                    let p = p.to_rgb8();
                    egui::ColorImage::from_rgb([256, 256], p.as_raw())
                });
                if tx.send((path, pic)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self {
            ask,
            got,
            have: HashMap::new(),
        }
    }

    pub(super) fn take_in(&mut self, ctx: &egui::Context) {
        for (path, pic) in self.got.try_iter() {
            let tex = pic.map(|p| ctx.load_texture(&path, p, egui::TextureOptions::LINEAR));
            self.have.insert(path, tex);
        }
        if self.have.len() > Self::MOST {
            self.have.clear();
        }
    }

    pub(super) fn get(&mut self, song: &str) -> Option<&egui::TextureHandle> {
        if !self.have.contains_key(song) {
            self.have.insert(song.into(), None);
            let _ = self.ask.send(song.into());
        }
        self.have[song].as_ref()
    }
}

/// What someone wants with a row of a list.
#[derive(Default)]
pub(super) struct Wish {
    pub play: Option<usize>,
    pub remove: Option<usize>,
    pub shift: Option<(usize, usize)>,
}

pub(super) fn count(n: usize, what: &str) -> String {
    let s = if n == 1 { "" } else { "s" };
    format!("{n} {what}{s}")
}

fn long(secs: f64) -> String {
    let min = (secs / 60.0).round() as u64;
    match min / 60 {
        0 => format!("{min} min"),
        h => format!("{h} h {} min", min % 60),
    }
}

impl App {
    pub(super) fn reload_tracks(&mut self) {
        let Some(st) = &self.store else { return };
        self.folders = st.folders().unwrap_or_default();
        self.index = Index::new(st.tracks().unwrap_or_default());
        self.shelf.playlists = st.playlists().unwrap_or_default();
        let paths = self.index.tracks.iter().enumerate();
        self.by_path = paths.map(|(i, t)| (PathBuf::from(&t.path), i)).collect();
        self.shelf.wall.kinds = wall::Kinds::count(self.index.tracks.iter());
        // Positions in the old index mean nothing now.
        if matches!(self.shelf.page, Some(Page::Album(_))) {
            self.shelf.page = None;
        }
        self.search_again();
    }

    pub(super) fn search_again(&mut self) {
        self.found = self.index.search(&self.search);
        let sieve = &self.shelf.wall.sieve;
        self.found.retain(|&i| sieve.lets(&self.index.tracks[i]));
        self.shelf.wall.edition += 1;
        self.shelf.albums = self.index.albums(&self.found);
        self.add_loose_songs();
        self.shelf.artists = self.index.artists(&self.found);
        if let Some((by, back)) = self.shelf.sort {
            self.index.sort(&mut self.found, by, back);
        }
    }

    /// Songs without an album get a cover of their own, one for each artist.
    fn add_loose_songs(&mut self) {
        let mut by: HashMap<String, Vec<usize>> = HashMap::new();
        for &i in &self.found {
            let t = &self.index.tracks[i];
            if t.album.is_empty() {
                by.entry(t.artist.to_lowercase()).or_default().push(i);
            }
        }
        let albums = &mut self.shelf.albums;
        albums.extend(by.into_values().map(|tracks| {
            let t = &self.index.tracks[tracks[0]];
            let one = tracks.len() == 1;
            Album {
                name: if one { t.title.clone() } else { "Songs".into() },
                artist: t.artist.clone(),
                tracks,
            }
        }));
        albums
            .sort_by_cached_key(|a| (a.artist.to_lowercase(), a.name.to_lowercase(), a.tracks[0]));
    }

    /// Look for new, changed and deleted files in the background.
    pub(super) fn start_scan(&mut self) {
        if self.folders.is_empty() || self.scan_rx.is_some() {
            return;
        }
        let (tx, rx) = channel();
        self.scan = Default::default();
        let progress = self.scan.clone();
        let db = db_path();
        std::thread::spawn(move || {
            let res = Store::open(&db).and_then(|mut st| library::scan(&mut st, &progress));
            let _ = tx.send(res.map_err(|e| format!("{e:#}")));
        });
        self.scan_rx = Some(rx);
    }

    pub(super) fn add_folder(&mut self) {
        if let Some(dir) = rfd::FileDialog::new().pick_folder() {
            self.add_music(&dir);
        }
    }

    pub fn add_music(&mut self, dir: &Path) {
        if let Some(st) = &self.store {
            let _ = st.add_folder(&dir.to_string_lossy());
            self.reload_tracks();
            self.start_scan();
        }
    }

    /// Play these tracks, beginning with number `first`.
    pub(super) fn play_tracks(&mut self, tracks: &[usize], first: usize) {
        let path = |i: &usize| PathBuf::from(&self.index.tracks[*i].path);
        self.play_paths(tracks.iter().map(path).collect(), first);
    }

    fn play_paths(&mut self, paths: Vec<PathBuf>, first: usize) {
        match paths.get(first) {
            Some(p) if p.exists() => {
                self.go_to(Tab::Player);
                self.open_list(paths, first, true);
            }
            Some(p) => self.status = format!("File not found: {}", p.display()),
            None => {}
        }
    }

    pub(super) fn library_view(&mut self, ui: &mut egui::Ui) {
        use std::sync::atomic::Ordering::Relaxed;
        self.shelf.covers.take_in(ui.ctx());
        let mut import = false;
        ui.horizontal(|ui| {
            let before = self.shelf.view;
            let v = &mut self.shelf.view;
            for (view, name) in [
                (View::Covers, "Covers"),
                (View::Songs, "Songs"),
                (View::Artists, "Artists"),
                (View::Playlists, "Playlists"),
                (View::Opened, "Opened songs"),
                (View::Recordings, "Recordings"),
            ] {
                if ui.pick(v, view, name).clicked() {
                    self.shelf.page = None;
                }
            }
            if self.shelf.view != before {
                self.shelf.naming = None;
            }
            ui.add_space(8.0);
            if self.shelf.view == View::Playlists {
                if ui.key("New playlist").clicked() {
                    self.new_playlist(&[]);
                }
                import = ui.key("Import").clicked();
            }
            if self.shelf.has_rail() {
                self.search_box(ui);
            }
            if self.scan_rx.is_some() {
                ui.spinner();
                ui.label(format!(
                    "{} of {}",
                    self.scan.done.load(Relaxed),
                    self.scan.total.load(Relaxed)
                ));
                if ui.key("Stop").clicked() {
                    self.scan.cancel.store(true, Relaxed);
                }
            }
        });
        if import {
            self.import_playlist();
        }
        ui.add_space(4.0);
        match self.shelf.page.take() {
            Some(page) => {
                if self.page_view(ui, &page) && self.shelf.page.is_none() {
                    self.shelf.page = Some(page);
                }
            }
            None => match self.shelf.view {
                View::Opened => self.practised_view(ui),
                View::Playlists => self.playlists_view(ui),
                View::Recordings => self.recordings_view(ui),
                View::Covers => {
                    if self.index.tracks.is_empty() && self.recent.is_empty() {
                        ui.label(RichText::new("No music folders").weak());
                        ui.add_space(6.0);
                    }
                    self.wall_view(ui)
                }
                View::Songs => {
                    let found = std::mem::take(&mut self.found);
                    let sorted = self.shelf.sort;
                    let play = self.table(ui, &found, true);
                    self.found = found;
                    if self.shelf.sort != sorted {
                        self.search_again();
                    }
                    if let Some(i) = play {
                        let found = self.found.clone();
                        self.play_tracks(&found, i);
                    }
                }
                View::Artists => {
                    let mut open = None;
                    let height = ui.spacing().interact_size.y + 2.0;
                    ui.spacing_mut().item_spacing.y = 0.0;
                    egui::ScrollArea::vertical()
                        .auto_shrink([false; 2])
                        .show_rows(ui, height, self.shelf.artists.len(), |ui, rows| {
                            for (name, n) in &self.shelf.artists[rows] {
                                if widgets::row(ui, name, &n.to_string(), false).clicked() {
                                    open = Some(name.clone());
                                }
                            }
                        });
                    if let Some(name) = open {
                        self.shelf.page = Some(Page::Artist(name));
                    }
                }
            },
        }
    }

    fn search_box(&mut self, ui: &mut egui::Ui) {
        let play;
        {
            let room = ui.available_width();
            let tight = room < 230.0;
            let wide = if tight {
                (room - 6.0).max(56.0)
            } else {
                (room - 130.0).min(260.0)
            };
            let r = ui.add(
                egui::TextEdit::singleline(&mut self.search)
                    .hint_text("Search")
                    .desired_width(wide),
            );
            if std::mem::take(&mut self.focus_search) {
                r.request_focus();
            }
            if r.changed() {
                self.search_again();
            }
            play = r.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let (n, all) = (self.found.len(), self.index.tracks.len());
            let count = match self.shelf.view {
                View::Artists => count(self.shelf.artists.len(), "artist"),
                _ if n == all => count(n, "track"),
                _ => format!("{n} of {all} tracks"),
            };
            if !tight {
                ui.label(RichText::new(count).small().weak());
            }
        }
        if play && !self.found.is_empty() {
            let found = self.found.clone();
            self.play_tracks(&found, 0);
        }
    }

    /// A list of tracks with columns. Gives the row to play.
    fn table(&mut self, ui: &mut egui::Ui, tracks: &[usize], can_sort: bool) -> Option<usize> {
        let mut play = None;
        let width = ui.available_width() - 16.0;
        let cols = [width * 0.38, width * 0.25, width * 0.28, width * 0.09];
        let height = ui.spacing().interact_size.y;
        let tall = height + 6.0;
        let (head, _) = ui.allocate_exact_size(Vec2::new(width, height), egui::Sense::hover());
        let mut x = head.left() + 6.0;
        let names = [
            (Column::Title, "Title"),
            (Column::Artist, "Artist"),
            (Column::Album, "Album"),
            (Column::Time, "Time"),
        ];
        for ((column, name), w) in names.into_iter().zip(cols) {
            let on = self.shelf.sort.filter(|s| can_sort && s.0 == column);
            let mut color = if on.is_some() { th().text } else { th().weak };
            if can_sort {
                let area = head.with_min_x(x - 6.0).with_max_x(x + w - 6.0);
                let r = ui.interact(area, ui.id().with(name), egui::Sense::click());
                let kind = egui::WidgetType::Button;
                r.widget_info(|| egui::WidgetInfo::labeled(kind, true, format!("Sort by {name}")));
                if r.hovered() {
                    color = th().text;
                }
                if r.clicked() {
                    // Up, down, and back to how the library is.
                    self.shelf.sort = match on {
                        None => Some((column, false)),
                        Some((_, false)) => Some((column, true)),
                        Some(_) => None,
                    };
                }
            }
            let time = column == Column::Time;
            let (at, align) = if time {
                (x + w - 24.0, egui::Align2::RIGHT_CENTER)
            } else {
                (x, egui::Align2::LEFT_CENTER)
            };
            let end = ui.painter().text(
                egui::pos2(at, head.center().y),
                align,
                name,
                egui::TextStyle::Small.resolve(ui.style()),
                color,
            );
            if let Some((_, down)) = on {
                let c = egui::pos2(end.right() + 9.0, head.center().y);
                let d = if down { 2.5 } else { -2.5 };
                let tip = [(-4.0, -d), (4.0, -d), (0.0, d)];
                let tip = tip.map(|(x, y)| c + Vec2::new(x, y)).to_vec();
                let line = egui::Stroke::NONE;
                let shape = egui::Shape::convex_polygon(tip, color, line);
                ui.painter().add(shape);
            }
            x += w;
        }
        ui.painter().hline(
            head.x_range(),
            head.bottom(),
            egui::Stroke::new(1.0, th().edge),
        );
        let now = self.song.as_ref().map(|s| s.path.clone());
        let mut keep = None;
        // Only visible rows are laid out, so library size doesn't matter.
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show_rows(ui, tall, tracks.len(), |ui, rows| {
                for row in rows {
                    let i = tracks[row];
                    let t = &self.index.tracks[i];
                    let size = Vec2::new(width, tall);
                    let (rect, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                    let kind = egui::WidgetType::SelectableLabel;
                    resp.widget_info(|| egui::WidgetInfo::labeled(kind, true, &t.title));
                    let playing = now.as_deref() == Some(Path::new(&t.path));
                    widgets::row_back(ui, rect, row, playing, resp.hovered());
                    if playing {
                        let bar = rect.with_max_x(rect.left() + 3.0);
                        ui.painter().rect_filled(bar, 0.0, th().song);
                    }
                    let art = egui::Rect::from_min_size(
                        rect.min + Vec2::new(6.0, 2.0),
                        Vec2::splat(tall - 4.0),
                    );
                    player::cover(ui.painter(), art, self.shelf.covers.get(&t.path), &t.title);
                    let mut x = rect.left() + 6.0;
                    let secs = t.duration.round() as u64;
                    let len = format!("{}:{:02}", secs / 60, secs % 60);
                    let cells = [&t.title, &t.artist, &t.album, &len];
                    for (k, (text, w)) in cells.into_iter().zip(cols).enumerate() {
                        let mut cell = egui::Rect::from_min_size(
                            egui::pos2(x, rect.top()),
                            Vec2::new(w - 10.0, tall),
                        );
                        if k == 0 {
                            cell.min.x = art.right() + 8.0;
                        }
                        let layout = if k == 3 {
                            egui::Layout::right_to_left(Align::Center)
                        } else {
                            egui::Layout::left_to_right(Align::Center)
                        };
                        let mut text = RichText::new(text);
                        if k > 0 {
                            text = text.color(ui.visuals().text_color().gamma_multiply(0.75));
                        }
                        let label = egui::Label::new(text)
                            .truncate()
                            .selectable(false)
                            .sense(egui::Sense::hover());
                        let mut child =
                            ui.new_child(egui::UiBuilder::new().max_rect(cell).layout(layout));
                        child.add(label);
                        x += w;
                    }
                    if resp.double_clicked() {
                        play = Some(row);
                    }
                    resp.context_menu(|ui| {
                        if ui.button("Play").clicked() {
                            play = Some(row);
                            ui.close_menu();
                        }
                        if let Some(to) = self.track_menu(ui, &[i]) {
                            keep = Some((to, vec![i]));
                        }
                    });
                }
            });
        if let Some((to, tracks)) = keep {
            self.keep(to, &tracks);
        }
        play
    }

    /// Menu entries for some tracks. Gives the playlist to add them to; None
    /// in it means a new one.
    pub(super) fn track_menu(&self, ui: &mut egui::Ui, tracks: &[usize]) -> Option<Option<i64>> {
        for (name, soon) in [("Play next", true), ("Add to queue", false)] {
            if ui.button(name).clicked() {
                let mut s = self.playing.state();
                let path = |i: &usize| PathBuf::from(&self.index.tracks[*i].path);
                let mut paths: Vec<_> = tracks.iter().map(path).collect();
                if soon {
                    // Each goes right after the song, so the last one first.
                    paths.reverse();
                }
                paths.into_iter().for_each(|p| s.queue.add(p, soon));
                ui.close_menu();
            }
        }
        let mut to = None;
        ui.menu_button("Add to playlist", |ui| {
            if ui.button("New playlist").clicked() {
                to = Some(None);
                ui.close_menu();
            }
            for (id, name) in &self.shelf.playlists {
                if ui.button(name).clicked() {
                    to = Some(Some(*id));
                    ui.close_menu();
                }
            }
        });
        to
    }

    pub(super) fn keep(&mut self, to: Option<i64>, tracks: &[usize]) {
        let paths = tracks.iter().map(|i| self.index.tracks[*i].path.clone());
        let paths: Vec<String> = paths.collect();
        match (to, &self.store) {
            (Some(id), Some(st)) => {
                let mut all = st.playlist(id).unwrap_or_default();
                all.extend(paths);
                let _ = st.set_playlist(id, &all);
            }
            _ => self.new_playlist(&paths),
        }
    }

    fn album_cell(&mut self, ui: &mut egui::Ui, a: &Album, side: f32) {
        let first = &self.index.tracks[a.tracks[0]].path;
        let r = player::tile(ui, self.shelf.covers.get(first), &a.name, &a.artist, side);
        if r.clicked() {
            self.shelf.page = Some(Page::Album(a.clone()));
        }
        let (mut play, mut to) = (false, None);
        r.context_menu(|ui| {
            if ui.button("Play").clicked() {
                play = true;
                ui.close_menu();
            }
            to = self.track_menu(ui, &a.tracks);
        });
        if play {
            self.play_tracks(&a.tracks, 0);
        }
        if let Some(to) = to {
            self.keep(to, &a.tracks);
        }
    }

    /// One album, artist or playlist. False when it should close.
    fn page_view(&mut self, ui: &mut egui::Ui, page: &Page) -> bool {
        let tracks = match page {
            Page::List(id) => return self.playlist_view(ui, *id),
            Page::Album(a) => a.tracks.clone(),
            Page::Artist(name) => {
                let name = name.to_lowercase();
                let all = self.index.tracks.iter().enumerate();
                let own = all.filter(|(_, t)| t.artist.to_lowercase() == name);
                own.map(|(i, _)| i).collect()
            }
        };
        let (mut back, mut play, mut mixed) = (false, None, false);
        let secs: f64 = tracks.iter().map(|&i| self.index.tracks[i].duration).sum();
        let about = format!("{}   {}", count(tracks.len(), "track"), long(secs));
        ui.horizontal(|ui| {
            if let Page::Album(a) = page {
                let (art, _) = ui.allocate_exact_size(Vec2::splat(120.0), egui::Sense::hover());
                let first = &self.index.tracks[a.tracks[0]].path;
                player::cover(ui.painter(), art, self.shelf.covers.get(first), &a.name);
                ui.add_space(8.0);
            }
            ui.vertical(|ui| {
                let (name, by) = match page {
                    Page::Album(a) => (&a.name, Some(&a.artist)),
                    Page::Artist(name) => (name, None),
                    Page::List(_) => return,
                };
                ui.label(RichText::new(name).size(21.0));
                if let Some(by) = by {
                    ui.label(by);
                }
                ui.label(RichText::new(about).small().weak());
                ui.add_space(4.0);
                ui.horizontal(|ui| {
                    if ui.add(Key::new("Play").fill(th().song)).clicked() {
                        play = Some(0);
                    }
                    mixed = ui.key("Shuffle").clicked();
                    back = ui.key("Back").clicked();
                });
            });
        });
        ui.add_space(8.0);
        if let Page::Artist(_) = page {
            let albums = self.index.albums(&tracks);
            if !albums.is_empty() {
                egui::ScrollArea::horizontal().show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 12.0;
                        for a in &albums {
                            self.album_cell(ui, a, 110.0);
                        }
                    });
                });
                ui.add_space(8.0);
            }
        }
        play = self.table(ui, &tracks, false).or(play);
        if mixed && !tracks.is_empty() {
            self.set.shuffle = true;
            self.playing.state().queue.shuffle(true, 1);
            play = Some(seed() as usize / 1000 % tracks.len());
        }
        if let Some(i) = play {
            self.play_tracks(&tracks, i);
        }
        !back
    }

    // ---- playlists ---------------------------------------------------------

    /// Make a playlist and open it, with its name ready to be typed.
    pub(super) fn new_playlist(&mut self, paths: &[String]) {
        let Some(st) = &self.store else { return };
        let Ok(id) = st.add_playlist("New playlist") else {
            return;
        };
        let _ = st.set_playlist(id, paths);
        self.open_playlist(id);
        self.shelf.naming = Some(String::new());
        self.go_to(Tab::Library);
    }

    fn open_playlist(&mut self, id: i64) {
        let Some(st) = &self.store else { return };
        self.shelf.playlists = st.playlists().unwrap_or_default();
        let list = st.playlist(id).unwrap_or_default();
        self.shelf.list = list.into_iter().map(PathBuf::from).collect();
        self.shelf.naming = None;
        self.shelf.view = View::Playlists;
        self.shelf.page = Some(Page::List(id));
    }

    fn import_playlist(&mut self) {
        let dialog = rfd::FileDialog::new().add_filter("Playlist", &["m3u", "m3u8"]);
        let Some(file) = dialog.pick_file() else {
            return;
        };
        match playlist::read(&file) {
            Ok(paths) => {
                let paths: Vec<String> = paths
                    .iter()
                    .map(|p| p.to_string_lossy().into_owned())
                    .collect();
                self.new_playlist(&paths);
                let name = file.file_stem().unwrap_or_default().to_string_lossy();
                if let (Some(st), Some(Page::List(id))) = (&self.store, &self.shelf.page) {
                    let _ = st.rename_playlist(*id, &name);
                    self.shelf.playlists = st.playlists().unwrap_or_default();
                }
                self.shelf.naming = None;
            }
            Err(e) => self.status = format!("Could not read the playlist: {e}"),
        }
    }

    fn playlists_view(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        ui.spacing_mut().item_spacing.y = 0.0;
        if self.shelf.playlists.is_empty() {
            ui.label(RichText::new("No playlists").weak());
        }
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for (id, name) in &self.shelf.playlists {
                    if widgets::row(ui, name, "", false).clicked() {
                        open = Some(*id);
                    }
                }
            });
        if let Some(id) = open {
            self.open_playlist(id);
        }
    }

    fn playlist_view(&mut self, ui: &mut egui::Ui, id: i64) -> bool {
        let all = &self.shelf.playlists;
        let Some(name) = all.iter().find(|p| p.0 == id).map(|p| p.1.clone()) else {
            return false;
        };
        let (mut stay, mut play, mut save) = (true, None, false);
        ui.horizontal(|ui| match &mut self.shelf.naming {
            Some(text) => {
                let r = ui.add(
                    egui::TextEdit::singleline(text)
                        .hint_text(&name)
                        .desired_width(300.0),
                );
                if !r.has_focus() && !r.lost_focus() {
                    r.request_focus();
                }
                save = ui.key("Save").clicked() || r.lost_focus();
            }
            None => {
                ui.label(RichText::new(&name).size(21.0));
            }
        });
        if save {
            let text = self.shelf.naming.take().unwrap_or_default();
            if let (false, Some(st)) = (text.trim().is_empty(), &self.store) {
                let _ = st.rename_playlist(id, text.trim());
                self.shelf.playlists = st.playlists().unwrap_or_default();
            }
        }
        ui.add_space(4.0);
        let (mut export, mut delete) = (false, false);
        ui.horizontal(|ui| {
            let some = !self.shelf.list.is_empty();
            if ui
                .add_enabled(some, Key::new("Play").fill(th().song))
                .clicked()
            {
                play = Some(0);
            }
            if ui.key("Rename").clicked() {
                self.shelf.naming = Some(name.clone());
            }
            export = ui.add_enabled(some, Key::new("Export")).clicked();
            ui.menu_button("Delete", |ui| {
                if ui.button("Delete this playlist").clicked() {
                    delete = true;
                    ui.close_menu();
                }
            });
            if ui.key("Back").clicked() {
                stay = false;
            }
        });
        ui.add_space(6.0);
        let list = std::mem::take(&mut self.shelf.list);
        let now = self.song.as_ref().map(|s| s.path.clone());
        let now = now.and_then(|n| list.iter().position(|p| *p == n));
        let wish = self.path_list(ui, list.len(), now, |r| list[r].to_vec());
        self.shelf.list = list;
        if let Some(i) = wish.play.or(play) {
            self.play_paths(self.shelf.list.clone(), i);
        }
        let list = &mut self.shelf.list;
        if let Some(i) = wish.remove {
            list.remove(i);
        }
        if let Some((a, b)) = wish.shift {
            let p = list.remove(a);
            list.insert(b, p);
        }
        if wish.remove.is_some() || wish.shift.is_some() {
            let paths = list.iter().map(|p| p.to_string_lossy().into_owned());
            let paths: Vec<String> = paths.collect();
            if let Some(st) = &self.store {
                let _ = st.set_playlist(id, &paths);
            }
        }
        if export {
            self.export_playlist(&name);
        }
        if delete {
            if let Some(st) = &self.store {
                let _ = st.delete_playlist(id);
                self.shelf.playlists = st.playlists().unwrap_or_default();
            }
            stay = false;
        }
        stay
    }

    fn export_playlist(&mut self, name: &str) {
        let safe = name.replace(|c: char| r#"\/:*?"<>|"#.contains(c), " ");
        let dialog = rfd::FileDialog::new()
            .add_filter("Playlist", &["m3u8"])
            .set_file_name(format!("{safe}.m3u8"));
        let Some(file) = dialog.save_file() else {
            return;
        };
        let song = |p: &PathBuf| match self.by_path.get(p).map(|i| &self.index.tracks[*i]) {
            Some(t) => {
                let name = format!("{} - {}", t.artist, t.title);
                (p.clone(), name, t.duration)
            }
            None => {
                let (artist, title) = guess_from_filename(p);
                (p.clone(), format!("{artist} - {title}"), -1.0)
            }
        };
        let songs: Vec<_> = self.shelf.list.iter().map(song).collect();
        self.status = match playlist::write(&file, &songs) {
            Ok(()) => format!("Saved {}", file.display()),
            Err(e) => format!("Could not save the playlist: {e}"),
        };
    }

    /// Songs in an order of someone's own: double-click plays, dragging
    /// moves, a right-click removes. `get` gives the paths of some rows.
    pub(super) fn path_list(
        &self,
        ui: &mut egui::Ui,
        len: usize,
        now: Option<usize>,
        get: impl Fn(std::ops::Range<usize>) -> Vec<PathBuf>,
    ) -> Wish {
        let mut wish = Wish::default();
        ui.spacing_mut().item_spacing.y = 0.0;
        let height = ui.spacing().interact_size.y + 2.0;
        let area = egui::ScrollArea::vertical().auto_shrink([false; 2]);
        area.show_rows(ui, height, len, |ui, rows| {
            let top = ui.cursor().top();
            for (i, path) in rows.clone().zip(get(rows.clone())) {
                let (name, details) = self.name_of(&path);
                let r = widgets::row(ui, &name, &details, now == Some(i));
                let r = r.interact(egui::Sense::click_and_drag());
                if r.double_clicked() {
                    wish.play = Some(i);
                }
                let held = r.dragged() || r.drag_stopped();
                if let (true, Some(p)) = (held, r.interact_pointer_pos()) {
                    let to = rows.start as f32 + (p.y - top) / height;
                    let to = (to.max(0.0) as usize).min(len - 1);
                    let y = top + (to as f32 - rows.start as f32) * height;
                    let y = if to > i { y + height } else { y };
                    let line = egui::Stroke::new(2.0, th().song);
                    ui.painter().hline(r.rect.x_range(), y, line);
                    if r.drag_stopped() && to != i {
                        wish.shift = Some((i, to));
                    }
                }
                r.context_menu(|ui| {
                    if ui.button("Play").clicked() {
                        wish.play = Some(i);
                        ui.close_menu();
                    }
                    if ui.button("Remove").clicked() {
                        wish.remove = Some(i);
                        ui.close_menu();
                    }
                });
            }
        });
        wish
    }

    fn practised_view(&mut self, ui: &mut egui::Ui) {
        let mut open = None;
        let mut remove = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            egui::Grid::new("lib")
                .striped(true)
                .num_columns(4)
                .show(ui, |ui| {
                    for s in &self.library {
                        ui.label(RichText::new(&s.title).strong());
                        ui.label(&s.artist);
                        ui.label(fmt_time(s.duration));
                        ui.horizontal(|ui| {
                            if ui.key("Open").clicked() {
                                open = Some(s.clone());
                            }
                            if ui
                                .key("Remove")
                                .on_hover_text("Deletes notes and progress, not the file")
                                .clicked()
                            {
                                remove = Some(s.id);
                            }
                        });
                        ui.end_row();
                    }
                });
        });
        if let Some(s) = open {
            if Path::new(&s.path).exists() {
                self.tab = Tab::Practice;
                self.open_song(PathBuf::from(&s.path));
            } else {
                self.status = format!("File not found: {}", s.path);
            }
        }
        if let (Some(id), Some(st)) = (remove, &self.store) {
            let _ = st.delete_song(id);
            self.refresh_review();
        }
    }
}
