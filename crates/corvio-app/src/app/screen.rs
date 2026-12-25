//! What the Sing screen looks like. What it does is in `sing.rs`.
//!
//! Two colours carry meaning everywhere: the song's and the singer's.

use super::sing::recordings_dir;
use super::*;
use crate::widgets::Touch;
use corvio_core::practice::coach::note_name;
use corvio_core::practice::harmony::{self, Part};
use corvio_core::practice::take::Point;

const NO_MIC: &str = "No signal from the microphone. Windows Settings > Privacy > Microphone";

/// Which voice to sing, right to left. The part is locked while recording.
fn part_keys(
    ui: &mut egui::Ui,
    song_key: Option<String>,
    locked: bool,
    chosen: &mut Part,
    hum: &mut bool,
) {
    ui.switch(hum, "Guide")
        .on_hover_text("Hums the notes to sing");
    ui.add_space(6.0);
    for (part, name) in [
        (Part::Below, "Below"),
        (Part::Above, "Above"),
        (Part::Lead, "Lead"),
    ] {
        let on = *chosen == part;
        if ui
            .add_enabled(on || !locked, Key::new(name).on(on))
            .clicked()
        {
            *chosen = part;
        }
    }
    if let Some(k) = song_key {
        ui.add_space(6.0);
        ui.label(RichText::new(k).small().weak());
    }
}

fn score_color(s: f32, pass: f64) -> Color32 {
    if s as f64 >= pass {
        th().you
    } else {
        th().miss
    }
}

fn number(s: f32, pass: f64) -> RichText {
    RichText::new(format!("{s:.0}"))
        .size(32.0)
        .color(score_color(s, pass))
}

impl App {
    pub(super) fn sing_screen(&mut self, ctx: &egui::Context) {
        let bare = |m: i8| egui::Frame::new().fill(th().back()).inner_margin(m);
        if self.song.is_none() {
            egui::CentralPanel::default()
                .frame(bare(6))
                .show(ctx, |ui| {
                    let name = if self.way == Way::Learn {
                        "Learn"
                    } else {
                        "Karaoke"
                    };
                    section(
                        ui,
                        name,
                        |_| {},
                        |ui| {
                            self.shelf.covers.take_in(ui.ctx());
                            self.wall_view(ui)
                        },
                    )
                });
            return;
        }
        if self.way == Way::Along {
            return self.karaoke_screen(ctx);
        }
        // A low window needs the room for the line.
        if ctx.screen_rect().height() > 640.0 {
            egui::TopBottomPanel::top("song")
                .frame(bare(0))
                .show_separator_line(false)
                .show(ctx, |ui| self.header(ui));
        }
        egui::TopBottomPanel::bottom("player")
            .frame(bare(6).fill(th().over(th().case)))
            .show_separator_line(false)
            .show(ctx, |ui| self.player_bar(ui));
        egui::SidePanel::left("lines")
            .default_width(300.0)
            .width_range(200.0..=(ctx.screen_rect().width() * 0.33).clamp(200.0, 560.0))
            .frame(bare(6))
            .show_separator_line(false)
            .show(ctx, |ui| {
                let lines = &self.lyrics.lines;
                let n = match self.way {
                    Way::Learn => lines.iter().filter(|l| has_words(&l.text)).count(),
                    _ => lines.len(),
                };
                let lit = |f: fn(&Lamps) -> bool| self.lamps.values().filter(|l| f(l)).count();
                let way = self.way;
                let (timing, tune) = (lit(|l| l.timing), lit(|l| l.tune));
                let (recall, known) = (self.recalling(), lit(|l| l.words));
                section(
                    ui,
                    "Lyrics",
                    |ui| {
                        let text = match way {
                            Way::Learn if recall => format!("Recall {known}/{n}"),
                            Way::Learn => format!("Timing {timing}/{n}   Tune {tune}/{n}"),
                            _ => n.to_string(),
                        };
                        ui.label(RichText::new(text).small().weak());
                    },
                    |ui| self.line_list(ui),
                );
            });
        egui::CentralPanel::default()
            .frame(bare(6))
            .show(ctx, |ui| {
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| self.stage(ui));
            });
    }

    pub(super) fn open_demo(&mut self) {
        let dir = data_dir().join("Demo");
        let song = dir.join("Corvio Demo - Line by Line.flac");
        let res = std::fs::create_dir_all(&dir)
            .and_then(|()| std::fs::write(&song, include_bytes!("../../assets/demo.flac")))
            .and_then(|()| {
                let words = include_bytes!("../../../../demo/Corvio Demo - Line by Line.lrc");
                std::fs::write(song.with_extension("lrc"), words)
            });
        match res {
            Ok(()) => self.open_song(song),
            Err(e) => self.status = format!("Could not unpack the demo song: {e}"),
        }
    }

    /// Cover, title and format over the cover art, with the visual at the right.
    fn header(&mut self, ui: &mut egui::Ui) {
        let t = th();
        let height = if ui.ctx().screen_rect().height() < 640.0 {
            64.0
        } else {
            92.0
        };
        let size = Vec2::new(ui.available_width(), height);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let song = self.song.as_ref().unwrap();
        let p = ui.painter().with_clip_rect(rect);
        p.rect_filled(rect, 0.0, t.over(t.panel));
        if let (Some(back), true) = (&song.backdrop, self.set.backdrop) {
            // Fill the width; show the middle of the picture.
            let part = (rect.height() / rect.width()).min(1.0) * 0.5;
            let uv = egui::Rect::from_min_max(
                egui::pos2(0.0, 0.42 - part.min(0.42)),
                egui::pos2(1.0, 0.42 + part),
            );
            p.image(back.id(), rect, uv, Color32::WHITE);
            let dark = t.panel.gamma_multiply(self.set.backdrop_dark as f32);
            p.rect_filled(rect, 0.0, dark);
        }
        p.hline(
            rect.x_range(),
            rect.bottom() - 0.5,
            egui::Stroke::new(1.0, t.edge),
        );

        let side = height - 16.0;
        let art = egui::Rect::from_min_size(rect.min + Vec2::splat(8.0), Vec2::splat(side));
        player::cover(&p, art, song.cover.as_ref(), &song.title);

        let modes = 8.0;
        let kind = self.set.visual.clone();
        let visual = match kind.as_str() {
            _ if rect.width() < 900.0 => 0.0,
            "Record" => side,
            _ => 200.0,
        };
        let mut words = rect.shrink2(Vec2::new(8.0, 8.0));
        words.min.x = art.right() + 12.0;
        words.max.x -= modes + visual + 12.0;
        let mut left = ui.new_child(
            egui::UiBuilder::new()
                .max_rect(words)
                .layout(egui::Layout::top_down(Align::Min)),
        );
        left.spacing_mut().item_spacing.y = 2.0;
        let line = |ui: &mut egui::Ui, text: RichText| {
            ui.add(egui::Label::new(text).truncate().selectable(false));
        };
        line(&mut left, RichText::new(&song.title).size(21.0));
        let mut by = song.artist.clone();
        if let Some(a) = song.album.as_ref().filter(|a| !a.is_empty()) {
            by += &format!("   {a}");
        }
        line(&mut left, RichText::new(by));
        if height > 80.0 && !t.simple {
            line(&mut left, RichText::new(&song.format).small());
        }

        if visual > 0.0 {
            let at = egui::pos2(rect.right() - modes - visual, rect.top() + 8.0);
            let area = egui::Rect::from_min_size(at, Vec2::new(visual, side));
            self.show_visual(ui, area);
        }
    }

    /// The bars, record or scope the user chose. A click shows the next.
    pub(super) fn show_visual(&mut self, ui: &mut egui::Ui, area: egui::Rect) {
        let Some(song) = &self.song else { return };
        let kind = self.set.visual.clone();
        let show = crate::visual::Show {
            kind: &kind,
            sound: &song.track.original,
            pos: self.position_secs(),
            playing: self.is_playing(),
            cover: song.cover.as_ref().map(|c| c.id()),
            free: self.singing.is_none() && self.practice.is_none(),
        };
        match self.visual.paint(ui, area, &show) {
            Some(crate::visual::Hand::Next) => {
                let all = crate::visual::KINDS;
                let i = all.iter().position(|k| *k == kind).unwrap_or(0);
                self.set.visual = all[(i + 1) % all.len()].into();
            }
            Some(crate::visual::Hand::Turn(by)) => self.scrub_by(by),
            None => {}
        }
    }

    pub(super) fn go_way(&mut self, way: Way) {
        if self.tab == Tab::Warm {
            self.stop_warm();
        }
        self.tab = Tab::Practice;
        if self.way != way {
            self.stop_singing();
            if self.practice.is_some() {
                self.stop_practice();
            }
            self.way = way;
            self.leave_take();
            self.set_checking(false);
            self.send(Command::Pause);
        }
    }

    pub(super) fn stage(&mut self, ui: &mut egui::Ui) {
        if let Some(next) = self.tap_sync {
            self.tap_banner(ui, next);
            ui.add_space(6.0);
        }
        let learn = self.way == Way::Learn;
        if self.way == Way::Along {
            self.take_panel(ui);
        }
        let (state, color) = self.state();
        let (mut part, mut hum) = (self.part, self.hum);
        let mut dub = self.dub.sing;
        let has_dub = self.has_dub();
        let (along, locked) = (self.way == Way::Along, self.singing.is_some());
        let known = self.map.key.filter(|_| !self.map.notes.is_empty());
        let roomy = ui.available_width() > 560.0;
        let song_key = known.filter(|_| roomy).map(|k| {
            let tonic = k.tonic + self.heard_pace().1;
            harmony::Key { tonic, ..k }.name()
        });
        let note = match (&self.singing, &self.checking, &self.practice) {
            (Some(s), ..) => s.live.midi,
            (_, Some(c), _) => c.midi,
            (.., Some(p)) if p.session.stage() == Stage::YourTurn => p.live.midi,
            _ => None,
        };
        let mut big_words = true;
        // The three exercises, in the bar above the line.
        let mut mode = (self.set.recall, self.set.tune);
        let was = mode;
        let choose = learn && self.practice.is_none();
        let height = if learn {
            // What the panels below leave free.
            let simple = th().simple;
            let options = self.learn_extras;
            let mut below = match (&self.practice, options) {
                (Some(_), _) => 76.0,
                _ if self.set.recall => 92.0,
                (_, true) => 178.0,
                _ => 84.0,
            };
            if simple {
                below += 40.0;
            }
            if self.shown_score().is_some() {
                below += 200.0;
            }
            (ui.available_height() - below - 48.0).clamp(130.0, 420.0)
        } else {
            // The words are on the notes; without any, this finds some.
            big_words = self.lyrics.lines.is_empty();
            let words = if big_words { 130.0 } else { 0.0 };
            (ui.available_height() - 44.0 - words).clamp(70.0, 640.0)
        };
        let title = match self.lane.unit {
            _ if self.recalling() => {
                format!("Line {}", self.selected.unwrap_or(0) + 1)
            }
            Some((a, _)) if learn => format!("Line {}", a + 1),
            _ if learn => "Line".into(),
            _ => "Melody".into(),
        };
        section(
            ui,
            &title,
            |ui| {
                if choose {
                    let (recall, tune) = mode;
                    for (name, on, to) in [
                        ("Recall", recall, (true, tune)),
                        ("Tune", !recall && tune, (false, true)),
                        ("Timing", !recall && !tune, (false, false)),
                    ] {
                        let k = Key::new(name).on(on).min_size(Vec2::new(72.0, 0.0));
                        if ui.add(k).clicked() {
                            mode = to;
                        }
                    }
                    ui.add_space(8.0);
                }
                // In Karaoke the board shows it.
                if let Some(n) = note.filter(|_| learn) {
                    let n = note_name(n.round() as i32);
                    ui.label(RichText::new(n).color(th().you));
                }
                ui.label(RichText::new(state).small().color(color));
                if along {
                    ui.add_space(8.0);
                    part_keys(ui, song_key, locked, &mut part, &mut hum);
                    if has_dub {
                        ui.add_space(6.0);
                        ui.switch(&mut dub, "Dub")
                            .on_hover_text("Your words instead of the song's");
                    }
                }
            },
            |ui| {
                let size = Vec2::new(ui.available_width(), height);
                if self.recalling() {
                    self.recall_board(ui, size);
                } else if learn {
                    self.coach_lane(ui, size);
                } else {
                    self.melody_lane(ui, size);
                }
            },
        );
        (self.part, self.hum) = (part, hum);
        if mode != was {
            (self.set.recall, self.set.tune) = mode;
            if mode.0 {
                self.send(Command::Pause);
            }
        }
        if dub != self.dub.sing {
            self.sing_dub(dub);
        }
        ui.add_space(6.0);
        if learn {
            self.coach_panel(ui);
        } else if big_words {
            section(ui, "Lyrics", |_| {}, |ui| self.big_words(ui));
        }
    }

    /// One short line on what is going on, and its colour.
    pub(super) fn state(&self) -> (String, Color32) {
        let t = th();
        if self.way == Way::Learn {
            return self.coach_state();
        }
        if let Some(s) = &self.singing {
            return if s.silent() {
                (NO_MIC.into(), t.miss)
            } else if s.quiet() {
                ("Recording. Voice too quiet".into(), t.miss)
            } else {
                ("Recording".into(), t.you)
            };
        }
        let text = match (self.voices.get(), &self.checking) {
            (_, Some(_)) => "Microphone on",
            (Some(f), _) if f.rx.is_some() || f.due => "Scoring",
            (Some(f), _) if f.lines.is_empty() => "No full line to score",
            _ if self.map.busy() => "Finding the melody",
            _ if self.map.notes.is_empty() => "No melody found",
            _ => "",
        };
        (text.into(), t.weak)
    }

    fn coach_state(&self) -> (String, Color32) {
        let t = th();
        let Some(p) = &self.practice else {
            let text = match self.lane.unit {
                Some(_) => String::new(),
                None if self.lyrics.lines.is_empty() => "No lyrics".into(),
                None => "Lyrics have no times".into(),
            };
            return (text, t.weak);
        };
        if p.mic_silent {
            return (NO_MIC.into(), t.miss);
        }
        let (unit, units) = p.session.unit_progress();
        let turn = p.session.stage() == Stage::YourTurn;
        let what = match p.session.stage() {
            Stage::ListenOriginal | Stage::ListenSlow => "Listen",
            Stage::YourTurn => match p.session.focus() {
                Focus::Timing => "Say or sing",
                Focus::Tune => "Sing",
            },
            Stage::Scoring => "Scoring",
            Stage::Finished => "Done",
        };
        let mut s = format!(
            "{what}   {:.0}%   Try {}",
            p.session.speed() * 100.0,
            p.session.attempts() + 1
        );
        if units > 1 {
            s += &format!("   Line {}/{units}", unit + 1);
        }
        (s, if turn { t.you } else { t.song })
    }

    /// The song's melody scrolling by, with your pitch drawn over it.
    fn melody_lane(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let pos = self.position_secs();
        let trace: &[Point] = match (&self.singing, self.voices.get()) {
            (Some(s), _) => &s.trace,
            (None, Some(f)) if self.way == Way::Along => &f.trace,
            _ => &[],
        };
        let key = self.heard_pace().1;
        let live = match (&self.singing, &self.checking) {
            (Some(s), _) => s.live.midi,
            (_, Some(c)) => c.midi,
            _ => None,
        };
        let scene = crate::scene::Scene::chosen(&self.set.scene, th());
        if self.board.as_ref().is_none_or(|b| b.scene != scene) {
            self.board = Some(crate::scene::Board::load(ui.ctx(), scene));
        }
        let board = self.board.as_ref().map(|b| (b, self.set.scene_dark as f32));
        let length = self.song.as_ref().map_or(1.0, |s| s.duration.max(1.0));
        let free = self.singing.is_none() && self.practice.is_none();
        let touch = widgets::melody(
            ui,
            &widgets::Melody {
                notes: self.target(),
                lead: if self.sung_part() == Part::Lead {
                    &[]
                } else {
                    &self.map.notes
                },
                moves: match self.voices.get() {
                    Some(f)
                        if self.singing.is_none() && !trace.is_empty() && f.part == self.part =>
                    {
                        &f.moves
                    }
                    _ => &[],
                },
                words: self.shown_words(),
                trace,
                key,
                pos,
                part: pos / length,
                scene: board,
                live,
                names: self.set.note_names,
                width: self.set.board_secs,
                free,
                any_octave: true,
                range: None,
                pale_notes: self.set.pale_notes,
                note_edge: self.set.note_edge,
            },
            size,
        );
        match touch {
            Some(Touch::Go(t)) => self.seek_secs(t),
            Some(Touch::Drag(by)) => self.scrub_by(by),
            Some(Touch::Hear(n)) => self.hear_note(n),
            Some(Touch::Zoom(by)) => {
                self.set.board_secs = (self.set.board_secs * by).clamp(2.0, 24.0);
            }
            None => {}
        }
    }

    /// The size of the sung line: as set, or smaller to fit a low window.
    fn words_size(&self, ui: &egui::Ui) -> f32 {
        let fits = ui.ctx().screen_rect().height() * 0.09 - 24.0;
        let size = (self.set.lyric_size as f32).min(fits.max(18.0));
        if self.take_shown() {
            size.min(22.0)
        } else {
            size
        }
    }

    /// Looking at a take: the notes get the room the words give up.
    fn take_shown(&self) -> bool {
        self.way == Way::Along && !self.voices.all.is_empty() && self.singing.is_none()
    }

    /// The line being sung, large, and the one after it.
    pub(super) fn big_words(&mut self, ui: &mut egui::Ui) {
        let t = th();
        if self.lyrics.lines.is_empty() {
            ui.horizontal(|ui| {
                if self.lyrics_rx.is_some() {
                    ui.spinner();
                    ui.label("Searching online");
                    return;
                }
                ui.label(RichText::new("No lyrics").weak());
                if ui.key("Search online").clicked() {
                    self.open_lyrics_search();
                }
                if ui.key("Paste").clicked() {
                    self.paste_open = true;
                }
            });
            return;
        }
        let pos = self.position_secs();
        let synced = self.lyrics.is_synced();
        let now = if synced {
            self.lyrics.line_at(pos)
        } else {
            self.selected
        };
        let next = match now {
            Some(i) => i + 1,
            None if synced => self
                .lyrics
                .lines
                .iter()
                .position(|l| l.start.is_some_and(|s| s > pos))
                .unwrap_or(usize::MAX),
            None => 0,
        };
        let size = self.words_size(ui);
        let mut go = None;
        ui.vertical_centered(|ui| {
            // Word times are known for every synced line: from the lyrics, or
            // worked out from the audio.
            let line = now.and_then(|i| self.lyrics.lines.get(i));
            let words: Vec<&WordTick> = line
                .filter(|_| synced)
                .and_then(|l| Some((l.start?, l.end?)))
                .map(|(a, b)| sing::words_between(self.shown_words(), a, b).collect())
                .unwrap_or_default();
            if words.is_empty() {
                let text = now.map_or(" ", |i| self.line_text(i));
                let c = if synced { t.song } else { t.text };
                ui.label(RichText::new(text).font(widgets::lyric_font(size)).color(c));
            } else {
                let hit = widgets::sung_line(ui, &words, pos, size);
                if let Some(w) = hit.filter(|_| self.singing.is_none()) {
                    go = Some(words[w].start);
                }
            }
            if self.take_shown() {
                return;
            }
            let after = if next < self.lyrics.lines.len() {
                self.line_text(next)
            } else {
                " "
            };
            let small = widgets::lyric_font(size * 0.62);
            ui.label(RichText::new(after).font(small).color(t.weak));
        });
        if let Some(at) = go {
            self.seek_secs(at);
        }
    }

    pub(super) fn take_panel(&mut self, ui: &mut egui::Ui) {
        let Some(f) = self.voices.get() else { return };
        if self.singing.is_some() {
            return;
        }
        let pass = self.set.pass_score;
        let worst = f
            .lines
            .iter()
            .min_by(|a, b| a.score.total_cmp(&b.score))
            .copied();
        let (ready, saved, start) = (self.voices.mix.is_some(), self.voices.saved, f.take.start);
        let average = f.lines.iter().map(|l| l.score).sum::<f32>() / f.lines.len().max(1) as f32;
        let mut hear = None;
        let name = match f.part {
            Part::Lead => "Lead",
            Part::Above => "Above",
            Part::Below => "Below",
        };
        let (mut save, mut nudge, mut solo) = (false, 0.0, false);
        let moves = (!f.moves.is_empty())
            .then(|| f.moves.iter().map(|m| m.score).sum::<f32>() / f.moves.len() as f32);
        let undo = f.before.is_some();
        let (delay, sure) = (f.delay, self.voices.ready());
        let several = self.voices.all.len() > 1;
        let room = self.voices.all.len() < voices::MOST;
        let gone = self.voices.undo_name();
        let not_kept = self.not_kept();
        let redo = self.voices.can_redo();
        // From the line that is chosen, or from the beginning.
        let chosen_line = self.selected.filter(|&i| i > 0);
        let from_line = chosen_line.and_then(|i| Some((i, self.lyrics.span(i)?.0)));
        let add_name = from_line.map_or("Add voice".into(), |(i, _)| {
            format!("Add voice from line {}", i + 1)
        });
        let (mut add, mut restore, mut forth) = (false, false, false);
        let mut open = self.voices_open;
        // Where there is little room, the rows are behind a key.
        let small = ui.ctx().screen_rect().height() < 640.0;
        let hide = th().simple || small;
        let rows = several && (open || !hide);
        let any_removed = !self.voices.removed.is_empty();
        let removed_name = format!("Removed ({})", self.voices.removed.len());
        let playing = self.hearing_take && self.is_playing();
        let icon = if playing { Icon::Pause } else { Icon::Play };
        let mut hear_top = false;
        let mut removed = self.removed_open && any_removed;
        let show_removed = removed;
        // And there they take the place of the other keys.
        let keys = !small || !(rows || removed);
        let chosen = self.selected.filter(|&i| self.retakeable(i).is_some());
        let (mut drill, mut again, mut back) = (None, None, false);
        section(
            ui,
            "Take",
            |ui| {
                if !keys {
                    let k = Key::icon(icon, "Play take").fill(th().you);
                    hear_top = ui.add_enabled(ready, k).clicked();
                }
                if let Some(why) = &not_kept {
                    ui.label(RichText::new("Not saved").color(th().miss))
                        .on_hover_text(why);
                }
                if any_removed {
                    ui.switch(&mut removed, &removed_name)
                        .on_hover_text("Kept for 7 days");
                }
                if several && hide {
                    ui.switch(&mut open, "Voices");
                }
            },
            |ui| {
                let mut keys_row = |ui: &mut egui::Ui| {
                    ui.set_min_height(32.0);
                    if worst.is_some() {
                        ui.label(RichText::new(name).weak());
                        ui.label(number(average, pass))
                            .on_hover_text("Part of the melody sung on the right note, any octave");
                        if let Some(m) = moves {
                            ui.label(RichText::new("Moves").weak());
                            ui.label(number(m, pass))
                                .on_hover_text("How cleanly you got from one note to the next");
                        }
                        ui.add_space(6.0);
                    }
                    let k = Key::icon(icon, "Play take")
                        .fill(th().you)
                        .min_size(Vec2::new(48.0, 32.0));
                    if ui.add_enabled(ready, k).clicked() {
                        hear = Some(start);
                    }
                    solo = ui.switch(&mut self.only_me, "Voice only").changed();
                    let k = Key::new(if saved { "Saved" } else { "Save WAV" });
                    save = ui.add_enabled(sure && !saved, k).clicked();
                    add = ui.add_enabled(room, Key::new(add_name.as_str())).clicked();
                    if let Some(name) = gone {
                        restore = ui.key(name).clicked();
                    }
                    if redo {
                        forth = ui.key("Redo record").clicked();
                    }
                    let low = worst.filter(|w| w.score < 80.0).map(|w| w.line);
                    if let Some(i) = chosen.or(low) {
                        if ui.key(format!("Learn line {}", i + 1)).clicked() {
                            drill = Some(i);
                        }
                        let k = Key::new(format!("Retake line {}", i + 1));
                        if ui.add_enabled(ready, k).clicked() {
                            again = Some(i);
                        }
                    }
                    if undo {
                        back = ui.add_enabled(ready, Key::new("Undo retake")).clicked();
                    }
                    ui.add_space(10.0);
                    // In one piece, also where the keys take two rows.
                    let row = egui::Layout::left_to_right(Align::Center);
                    ui.allocate_ui_with_layout(Vec2::new(200.0, 32.0), row, |ui| {
                        ui.label(RichText::new("Voice delay").weak());
                        if ui.key("-").on_hover_text("Voice sounds early").clicked() {
                            nudge = -0.03;
                        }
                        ui.label(format!("{:+.0} ms", delay * 1000.0));
                        if ui.key("+").on_hover_text("Voice sounds late").clicked() {
                            nudge = 0.03;
                        }
                    });
                };
                if keys {
                    ui.horizontal_wrapped(&mut keys_row);
                }
                if rows {
                    ui.add_space(4.0);
                    self.voice_rows(ui);
                }
                if show_removed {
                    ui.add_space(4.0);
                    self.removed_rows(ui);
                }
            },
        );
        ui.add_space(6.0);
        if small && removed && open {
            // One of them at a time: the one just switched on.
            (open, removed) = (!self.voices_open, self.voices_open);
        }
        self.voices_open = open;
        if any_removed {
            self.removed_open = removed;
        }
        if solo && self.hearing_take {
            let v = if self.only_me {
                VocalMode::Karaoke
            } else {
                VocalMode::Original
            };
            self.send(Command::SetVocal(v));
        }
        if let Some(from) = hear.or(hear_top.then_some(start)) {
            if self.hearing_take {
                self.toggle_play();
            } else {
                self.hear_take(from);
            }
        }
        if save {
            self.save_take();
        }
        if nudge != 0.0 {
            // The first voice tells how late this microphone is. Later ones may
            // be moved for other reasons.
            if !several {
                self.set.voice_delay = (delay + nudge).clamp(-0.5, 0.5);
            }
            if let Some(f) = self.voices.get_mut() {
                f.delay += nudge;
                f.take.shift += nudge;
                if let Some((b, _)) = &mut f.before {
                    b.shift += nudge;
                }
            }
            self.analyse_take();
        }
        if back {
            self.undo_retake();
        }
        if restore {
            self.voices.undo();
            self.mix_voices();
        }
        if forth {
            self.voices.redo();
            self.mix_voices();
        }
        if add {
            let run_up = self.set.run_up;
            self.sing_from(from_line.map_or(0.0, |(_, s)| s - run_up), true);
        }
        if let Some(i) = again {
            self.retake_line(i);
        }
        if let Some(i) = drill {
            self.leave_take();
            self.way = Way::Learn;
            self.drill_line(i);
        }
    }

    // ---- learn by line -------------------------------------------------------------

    /// The last try on the lines shown, if there was one.
    fn shown_score(&self) -> Option<(&AttemptScore, Unit)> {
        match &self.practice {
            Some(p) => p.last_score.as_ref().zip(p.scored_unit),
            None => self.last_score.as_ref().map(|(s, u)| (s, *u)),
        }
    }

    fn coach_lane(&mut self, ui: &mut egui::Ui, size: Vec2) {
        let pos = self.position_secs();
        let (playhead, cue) = match &self.practice {
            None => (self.is_playing().then_some(pos), false),
            Some(p) => {
                let turn = p.session.stage() == Stage::YourTurn;
                (
                    (self.is_playing() && (!turn || p.has_backing())).then_some(pos),
                    turn && p.has_backing(),
                )
            }
        };
        let flat = match &self.practice {
            Some(p) => p.session.focus() == Focus::Timing,
            None => !self.set.tune,
        };
        // A new try starts clean.
        let trying = self.practice.as_ref().is_some_and(|p| {
            p.session.stage() == Stage::YourTurn && playhead >= Some(self.lane.start)
        });
        let marks = self
            .shown_score()
            .filter(|(_, u)| Some(*u) == self.lane.unit && flat && !trying)
            .and_then(|(s, _)| s.timing.as_ref());
        let lane = widgets::Lane {
            words: &self.lane.words,
            start: self.lane.start,
            end: self.lane.end,
            transpose: self.pitch,
            playhead,
            cue,
            flat,
            marks,
            notes: &self.map.notes,
            free: self.practice.is_none() && self.word_taps.is_none(),
        };
        if let Some(t) = widgets::lane(ui, &lane, size) {
            self.touch_word(t);
        }
    }

    fn coach_panel(&mut self, ui: &mut egui::Ui) {
        if let Some(p) = &self.practice {
            let level = p.mic_level();
            let mut skip = false;
            section(
                ui,
                "Practice",
                |_| {},
                |ui| {
                    ui.horizontal(|ui| {
                        let size = Vec2::new(90.0, 32.0);
                        skip = ui.add(Key::new("Skip line").min_size(size)).clicked();
                        ui.add_space(8.0);
                        ui.label(RichText::new("Voice").weak());
                        widgets::meter(ui, level * 3.0, Vec2::new(200.0, 12.0));
                    });
                },
            );
            if skip {
                if let (Some(p), Some(e)) = (&mut self.practice, &mut self.engine) {
                    let r = p.skip(e);
                    self.record_results(r);
                }
            }
        } else {
            let mut next = self.set.auto_next;
            let (mut more, recall) = (self.learn_extras, self.set.recall);
            let options = |ui: &mut egui::Ui| {
                if recall {
                    ui.switch(&mut next, "Auto-next")
                        .on_hover_text("A pass goes on to the next line");
                } else {
                    ui.switch(&mut more, "Options");
                }
            };
            section(ui, "Practice", options, |ui| self.coach_options(ui));
            self.learn_extras = more;
            if recall {
                self.set.auto_next = next;
            }
        }
        let pass = self.set.pass_score;
        let Some((s, (a, b))) = self.shown_score() else {
            return;
        };
        ui.add_space(6.0);
        section(
            ui,
            "Result",
            |_| {},
            |ui| {
                ui.horizontal(|ui| {
                    ui.label(number(s.total, pass));
                    let line = if a == b {
                        format!("Line {}", a + 1)
                    } else {
                        format!("Lines {} to {}", a + 1, b + 1)
                    };
                    ui.label(RichText::new(line).weak());
                    ui.label(&s.message);
                });
                if !s.ref_curve.is_empty() {
                    let height = (ui.available_height() - 24.0).clamp(90.0, 180.0);
                    let size = Vec2::new(ui.available_width(), height);
                    widgets::pitch_plot(ui, &s.ref_curve, &s.user_curve, size);
                }
            },
        );
    }

    fn coach_options(&mut self, ui: &mut egui::Ui) {
        if !self.lyrics.is_synced() && !self.set.recall {
            ui.horizontal(|ui| {
                ui.label(RichText::new("Lyrics have no times").weak());
                let any = !self.lyrics.lines.is_empty();
                if ui.add_enabled(any, Key::new("Tap to sync")).clicked() {
                    self.start_tap_sync();
                }
            });
            return;
        }
        let i = self.selected.unwrap_or(0);
        ui.horizontal_wrapped(|ui| {
            let size = Vec2::new(98.0, 32.0);
            if self.set.recall {
                return self.recall_keys(ui, size);
            }
            if ui.add(Key::new("Loop at 50%").min_size(size)).clicked() {
                self.slow_loop_line(i);
            }
            ui.add_space(10.0);
            ui.switch(&mut self.set.auto_next, "Auto-next")
                .on_hover_text("A pass goes on to the next line");
        });
        if !self.learn_extras || self.set.recall {
            return;
        }
        ui.add_space(6.0);
        let wide = ui.available_width() > 780.0;
        egui::Grid::new("coach_options")
            .num_columns(if wide { 4 } else { 2 })
            .spacing([16.0, 6.0])
            .show(ui, |ui| {
                ui.label(RichText::new("Your turn").weak());
                ui.horizontal(|ui| {
                    ui.pick(&mut self.turn, Turn::Over, "With the backing");
                    ui.pick(&mut self.turn, Turn::After, "After the song");
                });
                if !wide {
                    ui.end_row();
                }
                ui.label(RichText::new("Order").weak());
                ui.horizontal(|ui| {
                    let o = &mut self.practice_order;
                    ui.pick(o, PracticeOrder::Sequential, "First to last");
                    ui.pick(o, PracticeOrder::Backchain, "Last to first");
                    ui.pick(o, PracticeOrder::Chunks(2), "In twos");
                    ui.pick(o, PracticeOrder::Chunks(4), "In fours");
                });
                ui.end_row();
                ui.label(RichText::new("First speed").weak());
                ui.horizontal(|ui| {
                    ui.pick(&mut self.set.slow_first, false, "100%");
                    ui.pick(&mut self.set.slow_first, true, "50%");
                });
                if !wide {
                    ui.end_row();
                }
                ui.label(RichText::new("Pass score").weak());
                ui.horizontal(|ui| {
                    let shown = format!("{:.0}", self.set.pass_score);
                    let d = crate::hud::Dial {
                        name: "Pass score",
                        shown: &shown,
                        range: (30.0, 95.0),
                        step: 1.0,
                        home: 65.0,
                        from: 30.0,
                    };
                    let size = Vec2::new(170.0, 20.0);
                    crate::hud::bar(ui, &mut self.set.pass_score, &d, size);
                    ui.label(&shown);
                });
                ui.end_row();
                ui.label(RichText::new("Words").weak());
                ui.horizontal(|ui| {
                    let size = Vec2::ZERO;
                    if ui
                        .add(Key::new("Tap words").min_size(size))
                        .on_hover_text("At half speed: hold Space for each word")
                        .clicked()
                    {
                        self.start_word_taps(i);
                    }
                    let own = self
                        .lyrics
                        .lines
                        .get(i)
                        .is_some_and(|l| !l.words.is_empty());
                    if ui
                        .add_enabled(own, Key::new("Reset words").min_size(size))
                        .on_hover_text("Find the times of this line's words again")
                        .clicked()
                    {
                        self.forget_words(i);
                    }
                });
                ui.end_row();
            });
    }

    // ---- bottom bar and line list --------------------------------------------------

    /// Below Learn: the waveform, and one large key in the middle to begin.
    fn player_bar(&mut self, ui: &mut egui::Ui) {
        const TALL: f32 = 72.0;
        let t = th();
        let duration = self.song.as_ref().unwrap().duration;
        self.wave_row(ui, 40.0);
        ui.add_space(6.0);
        let size = Vec2::new(ui.available_width(), TALL);
        let (rect, _) = ui.allocate_exact_size(size, egui::Sense::hover());
        let part = |r: egui::Rect, l| egui::UiBuilder::new().max_rect(r).layout(l);
        let going = self.practice.is_some();

        let mid = egui::Rect::from_center_size(rect.center(), Vec2::new(206.0, 50.0));
        let mut m = ui.new_child(egui::UiBuilder::new().max_rect(mid));
        if going {
            let k = Key::new("Stop").fill(t.miss).text(18.0);
            if m.add(k.min_size(mid.size())).clicked() {
                self.stop_practice();
                self.status = "Practice stopped".into();
            }
        } else if self.lyrics.is_synced() && !self.set.recall {
            let i = self.selected.unwrap_or(0);
            let name = if self.practice_order == PracticeOrder::Sequential {
                format!("Start line {}", i + 1)
            } else {
                "Start song".into()
            };
            let k = Key::new(name).fill(shell::learn_colour()).text(18.0);
            if m.add(k.min_size(mid.size())).clicked() {
                self.drill_line(i);
            }
        }

        let left = rect.with_max_x(mid.left() - 10.0);
        let mut l = ui.new_child(part(left, egui::Layout::left_to_right(Align::Center)));
        let play = if self.is_playing() {
            Key::icon(Icon::Pause, "Pause")
        } else {
            Key::icon(Icon::Play, "Play")
        };
        let play = play.min_size(Vec2::new(62.0, 42.0));
        if l.add_enabled(!going, play).clicked() {
            self.toggle_play();
        }
        l.add_space(4.0);
        let pos = self.position_secs();
        well(&mut l, |ui| {
            ui.set_height(30.0);
            widgets::clock(ui, pos, duration, 20.0);
            ui.label(RichText::new(widgets::fmt_clock(duration)).weak());
        });

        let right = rect.with_min_x(mid.right() + 10.0);
        let mut r = ui.new_child(part(right, egui::Layout::right_to_left(Align::Center)));
        // In the same order as elsewhere, though they are set from the right.
        let wide = 3.0 * 46.0;
        r.allocate_ui_with_layout(
            Vec2::new(wide, TALL),
            egui::Layout::left_to_right(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                self.sound_knobs(ui, 42.0);
            },
        );
        r.add_space(6.0);
        let can = self.song.as_ref().is_some_and(|s| s.karaoke_ok);
        let tip = self.singer_tip();
        let mut singer = self.vocal == VocalMode::Original;
        r.add_enabled_ui(can && !going && !self.hearing_take, |ui| {
            ui.switch(&mut singer, "Singer")
                .on_hover_text(tip)
                .on_disabled_hover_text("Mono recording: the singer can't be separated");
        });
        if !going {
            self.set_singer(singer);
        }
    }

    pub(super) fn line_list(&mut self, ui: &mut egui::Ui) {
        let t = th();
        let pos = self.position_secs();
        let now = self.lyrics.line_at(pos);
        let scroll_to = if self.is_playing() && self.set.follow {
            now
        } else {
            None
        };
        let moved = scroll_to != self.listed_line;
        self.listed_line = scroll_to;
        let mut picked = None;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing.y = 0.0;
                for (i, l) in self.lyrics.lines.iter().enumerate() {
                    let take = self.voices.get().filter(|_| self.way == Way::Along);
                    let live = self.singing.as_ref().filter(|s| s.retake.is_none());
                    let lines = live.map(|s| &s.scores).or(take.map(|f| &f.lines));
                    let sung = lines.and_then(|l| l.iter().find(|s| s.line == i));
                    let score = match lines {
                        Some(_) => sung.map(|s| s.score),
                        None => self.progress.get(&(i as i64)).map(|p| p.best_score),
                    };
                    let on = self.selected == Some(i);
                    let color = if now == Some(i) { t.song } else { t.text };
                    let width = ui.available_width() - 4.0;
                    let secret = self.is_secret(i);
                    let text = if secret { "____" } else { self.line_text(i) };
                    let galley = ui.painter().layout(
                        text.into(),
                        widgets::lyric_font(self.set.list_size as f32),
                        color,
                        width - 66.0,
                    );
                    let (rect, r) = ui.allocate_exact_size(
                        Vec2::new(width, galley.size().y + 8.0),
                        egui::Sense::click(),
                    );
                    r.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::WidgetType::SelectableLabel,
                            true,
                            on,
                            text,
                        )
                    });
                    widgets::row_back(ui, rect, i, on, r.hovered() || r.has_focus());
                    let p = ui.painter();
                    let small = egui::FontId::proportional(11.0);
                    p.text(
                        egui::pos2(rect.left() + 24.0, rect.center().y),
                        egui::Align2::RIGHT_CENTER,
                        (i + 1).to_string(),
                        small,
                        t.weak,
                    );
                    p.galley(rect.left_top() + Vec2::new(32.0, 4.0), galley, color);
                    if self.way == Way::Learn {
                        if has_words(&l.text) {
                            let lit = self.lamps.get(&(i as i64)).copied().unwrap_or_default();
                            let at = rect.right_center() - Vec2::new(12.0, 0.0);
                            if self.set.recall {
                                widgets::lamp(p, at, lit.words);
                            } else {
                                widgets::lamp(p, at - Vec2::new(14.0, 0.0), lit.timing);
                                widgets::lamp(p, at, lit.tune);
                            }
                            r.clone().on_hover_ui(|ui| {
                                let on = |x| if x { "passed" } else { "to do" };
                                ui.label(format!("Timing {}", on(lit.timing)));
                                ui.label(format!("Tune {}", on(lit.tune)));
                                ui.label(format!("Recall {}", on(lit.words)));
                            });
                        }
                    } else if let Some(s) = score {
                        if let Some(l) = sung.filter(|l| l.score < 80.0) {
                            r.clone().on_hover_text(l.advice());
                        }
                        p.text(
                            rect.right_center() - Vec2::new(8.0, 0.0),
                            egui::Align2::RIGHT_CENTER,
                            format!("{s:.0}"),
                            egui::FontId::proportional(13.0),
                            score_color(s, self.set.pass_score),
                        );
                    }
                    if r.clicked() {
                        picked = Some((i, false));
                    }
                    if r.double_clicked() {
                        picked = Some((i, true));
                    }
                    if moved && scroll_to == Some(i) {
                        r.scroll_to_me(Some(Align::Center));
                    }
                }
            });
        if let (Some((i, play)), None, None, None) =
            (picked, &self.practice, &self.singing, self.tap_sync)
        {
            self.select_line(i, true);
            if play {
                self.play_line(i);
            }
        }
    }

    // ---- recordings ----------------------------------------------------------------

    pub(super) fn recordings_view(&mut self, ui: &mut egui::Ui) {
        let dir = recordings_dir();
        let mut files: Vec<PathBuf> = std::fs::read_dir(&dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == "wav"))
            .collect();
        files.sort();
        let open = std::cell::RefCell::new(None);
        let go = std::cell::RefCell::new(None);
        let kept = self.store.as_ref().and_then(|s| s.voice_names().ok());
        let kept = kept.unwrap_or_default();
        let kept: Vec<(&SongRow, String)> = self
            .library
            .iter()
            .filter_map(|s| Some((s, kept.get(&s.id)?.join(", "))))
            .collect();
        section(
            ui,
            "Recordings",
            |ui| {
                if dir.is_dir() && ui.key("Folder").clicked() {
                    open.replace(Some(dir.clone()));
                }
            },
            |ui| {
                if files.is_empty() && kept.is_empty() {
                    ui.label(RichText::new("Empty").weak());
                }
                egui::ScrollArea::vertical()
                    .auto_shrink([false; 2])
                    .show(ui, |ui| {
                        for (n, (song, voices)) in kept.iter().enumerate() {
                            let size = Vec2::new(ui.available_width(), 42.0);
                            let (r, resp) = ui.allocate_exact_size(size, egui::Sense::click());
                            let kind = egui::WidgetType::Button;
                            resp.widget_info(|| egui::WidgetInfo::labeled(kind, true, &song.title));
                            let near = resp.hovered() || resp.has_focus();
                            widgets::row_back(ui, r, n, false, near);
                            let p = ui.painter().with_clip_rect(r);
                            let left = egui::Align2::LEFT_CENTER;
                            let font = egui::FontId::proportional;
                            let ink = if near { th().lit } else { th().text };
                            let at = r.left_top() + Vec2::new(10.0, 13.0);
                            p.text(at, left, &song.title, font(15.0), ink);
                            let at = r.left_top() + Vec2::new(10.0, 31.0);
                            p.text(at, left, &song.artist, font(12.0), th().weak);
                            let at = r.right_center() - Vec2::new(12.0, 0.0);
                            let right = egui::Align2::RIGHT_CENTER;
                            p.text(at, right, voices, font(13.0), th().you);
                            if resp.on_hover_text("Open in Karaoke").clicked() {
                                go.replace(Some(PathBuf::from(&song.path)));
                            }
                        }
                        if !files.is_empty() && !kept.is_empty() {
                            ui.add_space(10.0);
                            ui.label(RichText::new("Saved files").small().weak());
                        }
                        for f in files {
                            ui.horizontal(|ui| {
                                let k = Key::icon(Icon::Play, "Open in your player");
                                if ui.add(k).clicked() {
                                    open.replace(Some(f.clone()));
                                }
                                ui.label(f.file_stem().unwrap_or_default().to_string_lossy());
                            });
                        }
                    });
            },
        );
        drop(kept);
        if let Some(p) = go.into_inner() {
            if p.exists() {
                self.open_song(p);
                self.go_way(Way::Along);
            } else {
                self.status = format!("File not found: {}", p.display());
            }
        }
        if let Some(p) = open.into_inner() {
            let _ = std::process::Command::new("explorer").arg(p).spawn();
        }
    }
}
