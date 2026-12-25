//! Your own words under each line of the song, to sing in Karaoke. The song's
//! own lyrics are never changed.

use super::sing::recordings_dir;
use super::*;
use corvio_core::lyrics::{dub, sounds};

#[derive(Default)]
pub(super) struct Dub {
    /// The Words screen shows this instead of the lyrics.
    /// Karaoke shows these words instead of the song's.
    pub sing: bool,
    /// Your words, line by line.
    lines: Vec<String>,
    /// The same with times, and what they were made from.
    words: Vec<WordTick>,
    made: Option<(u64, usize)>,
    /// Corrected syllables, and the language they are of.
    counts: dub::Counts,
    counts_of: Option<sounds::Language>,
    /// The line whose words are shown with their syllables.
    counting: Option<usize>,
    /// Goes up with every change.
    edits: u64,
    /// The saved words could not be read, so they must not be written over.
    unread: bool,
    /// Changed, and not yet saved, since then.
    unsaved: Option<std::time::Instant>,
}

impl App {
    /// Read the words saved for this song.
    pub(super) fn load_dub(&mut self) {
        self.dub = Dub {
            edits: self.dub.edits + 1,
            ..Dub::default()
        };
        let id = self.song.as_ref().and_then(|s| s.id);
        if let (Some(st), Some(id)) = (&self.store, id) {
            match st.dub(id) {
                Ok(lines) => self.dub.lines = lines,
                Err(_) => self.dub.unread = true,
            }
        }
    }

    /// The lyrics were replaced, and the saved words moved with their lines.
    pub(super) fn follow_lyrics(&mut self) {
        let id = self.song.as_ref().and_then(|s| s.id);
        let (Some(st), Some(id)) = (&self.store, id) else {
            return;
        };
        if let (Ok(lines), None) = (st.dub(id), self.dub.unsaved) {
            self.dub.lines = lines;
            self.dub.edits += 1;
        }
    }

    pub(super) fn save_dub(&mut self) {
        if self.dub.unsaved.is_none() || self.dub.unread {
            return;
        }
        let id = self.song.as_ref().and_then(|s| s.id);
        if let (Some(st), Some(id)) = (&self.store, id) {
            match st.set_dub(id, &self.dub.lines) {
                Ok(()) => self.dub.unsaved = None,
                Err(e) => {
                    // Try again in a second.
                    self.dub.unsaved = Some(std::time::Instant::now());
                    self.status = format!("Could not save your words: {e}");
                }
            }
        }
    }

    pub(super) fn has_dub(&self) -> bool {
        self.dub.lines.iter().any(|l| !l.trim().is_empty())
    }

    /// What you wrote for a line that is sung.
    fn own_line(&self, i: usize) -> Option<&str> {
        let sung = self.lyrics.lines.get(i).is_some_and(|l| has_words(&l.text));
        let own = self.dub.lines.get(i).filter(|_| sung)?;
        (!own.trim().is_empty()).then_some(own)
    }

    /// Karaoke is showing your words.
    pub(super) fn singing_dub(&self) -> bool {
        self.dub.sing && self.way == Way::Along && self.tab == Tab::Practice && self.has_dub()
    }

    /// Your line, if there is one and it is wanted now.
    pub(super) fn line_text(&self, i: usize) -> &str {
        match self.own_line(i).filter(|_| self.singing_dub()) {
            Some(l) => l,
            None => self.lyrics.lines.get(i).map_or("", |l| &l.text),
        }
    }

    /// The words to sing, with their times.
    pub(super) fn shown_words(&self) -> &[WordTick] {
        if self.singing_dub() && self.dub.made.is_some() {
            &self.dub.words
        } else {
            &self.map.words
        }
    }

    fn language(&self) -> sounds::Language {
        let lines = self.lyrics.lines.iter();
        sounds::language(lines.flat_map(|l| l.text.split_whitespace()))
    }

    /// Have the corrected syllables of this language at hand.
    fn read_counts(&mut self, lang: sounds::Language) {
        if self.dub.counts_of == Some(lang) {
            return;
        }
        let saved = self.store.as_ref();
        let saved = saved.and_then(|st| st.setting(&format!("syllables_{lang:?}")).ok()?);
        self.dub.counts = dub::Counts::read(&saved.unwrap_or_default());
        self.dub.counts_of = Some(lang);
    }

    fn correct(&mut self, word: &str, n: usize, lang: sounds::Language) {
        self.dub.counts.set(word, n, lang);
        self.dub.edits += 1;
        let text = self.dub.counts.write();
        let saved = self.store.as_ref();
        let saved = saved.map(|st| st.set_setting(&format!("syllables_{lang:?}"), &text));
        if let Some(Err(e)) = saved {
            self.status = format!("Could not save the syllables: {e}");
        }
    }

    pub(super) fn tick_dub(&mut self) {
        let waited = self
            .dub
            .unsaved
            .is_some_and(|t| t.elapsed().as_secs_f64() > 1.0);
        if waited {
            self.save_dub();
        }
        let now = (self.dub.edits, self.map.edition);
        if !self.singing_dub() || self.dub.made == Some(now) {
            return;
        }
        let lang = self.language();
        self.read_counts(lang);
        let counts = &self.dub.counts;
        let all = 0..self.lyrics.lines.len();
        let words = all.flat_map(|i| {
            let old = self.map.unit(i, i);
            match self.own_line(i) {
                Some(l) => dub::retime(&old, l, lang, counts),
                None => old,
            }
        });
        self.dub.words = words.collect();
        self.dub.made = Some(now);
    }

    pub(super) fn dub_view(&mut self, ui: &mut egui::Ui) {
        if self.lyrics.lines.is_empty() {
            ui.label(RichText::new("No lyrics").weak());
            return;
        }
        if self.dub.unread {
            ui.label(RichText::new("Your words could not be read").weak());
            return;
        }
        let t = th();
        let any = self.has_dub();
        ui.horizontal(|ui| {
            let k = Key::new("Sing it").min_size(Vec2::new(80.0, 28.0));
            if ui.add_enabled(any, k.fill(t.you)).clicked() {
                self.sing_dub(true);
                self.go_way(Way::Along);
            }
            let k = Key::new("Save subtitles").min_size(Vec2::new(0.0, 28.0));
            if ui.add_enabled(any, k).clicked() {
                self.save_subtitles();
            }
        });
        ui.add_space(6.0);
        let lang = self.language();
        self.read_counts(lang);
        let counts = self.dub.counts.clone();
        let mut correct = None;
        // Never shorter: there may be lines whose place is gone.
        let len = self.dub.lines.len().max(self.lyrics.lines.len());
        self.dub.lines.resize(len, String::new());
        let playing = self.lyrics.line_at(self.position_secs());
        let (mut hear, mut next) = (None, None);
        let field = |i: usize| egui::Id::new(("dub line", i));
        let lyrics = &self.lyrics.lines;
        egui::ScrollArea::vertical()
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                for (i, l) in self.lyrics.lines.iter().enumerate() {
                    if !has_words(&l.text) {
                        continue;
                    }
                    let own = &mut self.dub.lines[i];
                    let color = if playing == Some(i) { t.song } else { t.weak };
                    ui.horizontal(|ui| {
                        let k = Key::icon(Icon::Play, &format!("Play line {}", i + 1));
                        if ui.add_enabled(l.start.is_some(), k).clicked() {
                            hear = Some(i);
                        }
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 2.0;
                            ui.label(RichText::new(&l.text).color(color));
                            let (want, have) = (
                                dub::count(&l.text, lang, &counts),
                                dub::count(own, lang, &counts),
                            );
                            ui.horizontal(|ui| {
                                let edit = egui::TextEdit::singleline(own)
                                    .id(field(i))
                                    .font(widgets::lyric_font(17.0))
                                    .margin(Vec2::new(8.0, 4.0))
                                    .desired_width((ui.available_width() - 90.0).max(120.0));
                                let r = ui.add(edit);
                                r.widget_info(|| {
                                    let kind = egui::WidgetType::TextEdit;
                                    let name = format!("Your line {}", i + 1);
                                    egui::WidgetInfo::labeled(kind, true, name)
                                });
                                if r.changed() {
                                    self.dub.edits += 1;
                                    self.dub.unsaved = Some(std::time::Instant::now());
                                }
                                let enter = ui.input(|i| i.key_pressed(egui::Key::Enter));
                                if r.lost_focus() && enter {
                                    hear = Some(i);
                                    next = Some(i + 1);
                                }
                                let c = match have {
                                    0 => t.weak,
                                    h if h == want => t.you,
                                    _ => t.miss,
                                };
                                let open = self.dub.counting == Some(i);
                                let text = format!("{have} / {want}");
                                let r = ui
                                    .add(Key::new(text).on(open).ink(c))
                                    .on_hover_text("Syllables, yours and the song's");
                                if r.clicked() {
                                    self.dub.counting = (!open).then_some(i);
                                }
                            });
                            if self.dub.counting == Some(i) {
                                for (whose, text) in [("Yours", own.as_str()), ("Song", &l.text)] {
                                    let words = dub::syllables(text, lang, &counts);
                                    if words.is_empty() {
                                        continue;
                                    }
                                    ui.horizontal_wrapped(|ui| {
                                        ui.label(RichText::new(whose).weak());
                                        for (word, n) in words {
                                            let r = ui.key(&format!("{word}  {n}"));
                                            let r = r.on_hover_text(
                                                "Click: one more. Right click: one less",
                                            );
                                            if r.clicked() {
                                                correct =
                                                    Some((word.to_string(), n % dub::MOST + 1));
                                            }
                                            if r.secondary_clicked() && n > 1 {
                                                correct = Some((word.to_string(), n - 1));
                                            }
                                        }
                                    });
                                }
                            }
                        });
                    });
                    ui.add_space(8.0);
                }
                // Words whose line is gone from the lyrics.
                let sung = |i: usize| lyrics.get(i).is_some_and(|l| has_words(&l.text));
                let mut first = true;
                for (i, own) in self.dub.lines.iter_mut().enumerate() {
                    let typing = ui.memory(|m| m.has_focus(field(i)));
                    if sung(i) || own.trim().is_empty() && !typing {
                        continue;
                    }
                    if std::mem::take(&mut first) {
                        ui.label(RichText::new("Other lines").color(t.weak));
                    }
                    let edit = egui::TextEdit::singleline(own)
                        .id(field(i))
                        .font(widgets::lyric_font(17.0))
                        .margin(Vec2::new(8.0, 4.0))
                        .desired_width((ui.available_width() - 90.0).max(120.0));
                    if ui.add(edit).changed() {
                        self.dub.edits += 1;
                        self.dub.unsaved = Some(std::time::Instant::now());
                    }
                }
            });
        if let Some((word, n)) = correct {
            self.correct(&word, n, lang);
        }
        if let Some(i) = hear.filter(|&i| self.lyrics.span(i).is_some()) {
            self.selected = Some(i);
            self.loop_line = false;
            self.play_line(i);
        }
        if let Some(from) = next {
            let lines = &self.lyrics.lines;
            if let Some(i) = (from..lines.len()).find(|&i| has_words(&lines[i].text)) {
                ui.memory_mut(|m| m.request_focus(field(i)));
            }
        }
    }

    /// The keys in the title bar of the Words screen, right to left.
    pub(super) fn dub_keys(&mut self, ui: &mut egui::Ui) {
        use vocabulary::Page;
        let page = self.words_shown();
        for (this, name) in [
            (Page::Review, "Review"),
            (Page::Starter, "Singing words"),
            (Page::Dub, "Dub"),
            (Page::Lyrics, "Lyrics"),
        ] {
            if self.song.is_none() && matches!(this, Page::Dub | Page::Lyrics) {
                continue;
            }
            let due = self.due_cards.len();
            let name = match this {
                Page::Review if due > 0 => format!("Review {due}"),
                _ => name.to_string(),
            };
            if ui.add(Key::new(name).on(page == this)).clicked() {
                self.words_page = this;
            }
        }
    }

    pub(super) fn sing_dub(&mut self, on: bool) {
        self.dub.sing = on;
        // Two texts at once is a mess, so the singer makes room.
        let can = self.song.as_ref().is_some_and(|s| s.karaoke_ok);
        if on && can {
            self.vocal = VocalMode::Karaoke;
            self.send(Command::SetVocal(self.vocal));
        }
    }

    fn save_subtitles(&mut self) {
        let Some(song) = &self.song else { return };
        let lines = self.lyrics.lines.iter().enumerate();
        let lines = lines.filter_map(|(i, l)| {
            let (a, b) = self.lyrics.span(i)?;
            Some((a, b, self.own_line(i).unwrap_or(&l.text)))
        });
        let text = dub::srt(lines);
        if text.is_empty() {
            self.status = "Lyrics have no times".into();
            return;
        }
        let path = sing::free_name(&song.title, "dub", "srt");
        let saved =
            std::fs::create_dir_all(recordings_dir()).and_then(|()| std::fs::write(&path, text));
        self.status = match saved {
            Ok(()) => format!("Saved {}", path.display()),
            Err(e) => format!("Could not save the subtitles: {e}"),
        };
    }
}

#[cfg(test)]
mod tests {
    use crate::look::Look;
    use std::path::PathBuf;

    #[test]
    fn own_words_are_kept_and_sung() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = demo.join("Corvio Demo - Line by Line.wav");
        let mut look = Look::new();
        look.run(&format!(
            "open:{};click:Words;click:Dub;wait:0.1",
            demo.display()
        ));
        look.wait(1.0);
        {
            let mut app = look.app.state_mut().app();
            app.dub.lines[0] = "Bring it home to tea".into();
            app.dub.edits += 1;
            app.dub.unsaved = Some(std::time::Instant::now());
            app.save_dub();
            app.load_dub();
            assert_eq!(app.dub.lines[0], "Bring it home to tea");
        }
        look.run("wait:0.4;click:Sing it;wait:0.2");
        assert!(look.shows("Bring it home to tea") && !look.shows("Sing it back to me"));
        assert!(look.shows("Slowly line by line"), "the rest stays");
        let first = {
            let state = look.app.state();
            let words = state.app().shown_words().to_vec();
            assert!(words.windows(2).all(|w| w[0].start <= w[1].start));
            words[0].text.clone()
        };
        assert_eq!(first, "Bring");
        look.run("click:Dub;wait:0.1");
        assert!(look.shows("Sing it back to me"));
        // Corrected once, a word counts so everywhere.
        look.run("click:Words;click:Dub;wait:0.1;click:5 / 5;wait:0.1;click:home  1;wait:0.1");
        assert!(look.shows("6 / 5") && look.shows("home  2"));
        {
            let mut app = look.app.state_mut().app();
            app.load_dub();
        }
        look.run("wait:0.1");
        assert!(look.shows("6 / 5"));
        // Other lyrics: one line more at the top, one gone.
        look.run("click:Words;wait:0.1");
        {
            let mut app = look.app.state_mut().app();
            app.set_lyrics_text("[00:01.00]New\n[00:02.60]Sing it back to me\n", true);
            assert_eq!(app.dub.lines[1], "Bring it home to tea");
            // A line that is gone, and an instrumental one in its place.
            app.set_lyrics_text("[00:01.00]New\n[00:02.60]...\n", true);
        }
        look.run("click:Dub;wait:0.1");
        assert!(look.shows("Other lines") && look.shows("Bring it home to tea"));
    }

    #[test]
    fn words_show_how_they_are_said() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = demo.join("Corvio Demo - Line by Line.wav");
        let mut look = Look::new();
        look.run(&format!("open:{};click:Words;wait:0.1", demo.display()));
        {
            let mut app = look.app.state_mut().app();
            let text = "[00:01.00]さくら corazón\n[00:04.00]사랑해\n";
            app.set_lyrics_text(text, true);
            app.selected = Some(0);
            let mut d = super::Dictionary::default();
            d.insert(corvio_core::learn::dictionary::Entry {
                word: "corazón".into(),
                pos: "noun".into(),
                glosses: vec!["heart".into()],
                ipa: Some("/koɾaˈθon/".into()),
            });
            app.dict = Some(d.into());
            app.lookup_word = Some("corazón".into());
        }
        look.run("wait:0.2;shot:said");
        assert!(look.shows("sakura corazón") && look.shows("/koɾaˈθon/"));
        look.app.state_mut().app().selected = Some(1);
        look.run("wait:0.1");
        assert!(look.shows("saranghae"));
    }
}
