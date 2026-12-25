//! Words singers meet, on cards that turn over. Those that were added come
//! back in Review.

use super::*;
use crate::theme::{on, shade};
use egui::{pos2, vec2, Align2, FontId, Rect, Sense, Stroke};

const ALL: &str = include_str!("../../assets/words.txt");

/// Group, word and meaning.
fn all() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    ALL.lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let mut p = l.splitn(3, " | ");
        Some((p.next()?, p.next()?, p.next()?))
    })
}

impl App {
    /// The page that is open. Without a song there are no lyrics to show.
    pub(super) fn words_shown(&self) -> Page {
        match self.words_page {
            Page::Lyrics | Page::Dub if self.song.is_none() => Page::Starter,
            p => p,
        }
    }

    pub(super) fn starter_view(&mut self, ui: &mut egui::Ui) {
        let t = th();
        let have = std::mem::take(&mut self.card_fronts);
        let new: Vec<_> = all().filter(|w| !have.contains(w.1)).collect();
        let mut add = Vec::new();
        ui.horizontal(|ui| {
            let due = self.due_cards.len();
            let k = Key::new(format!("Review {due}"));
            if ui.add_enabled(due > 0, k.fill(t.song)).clicked() {
                self.words_page = Page::Review;
            }
            if ui
                .add_enabled(!new.is_empty(), Key::new("Add all"))
                .clicked()
            {
                add.extend(new.iter().map(|w| (w.1, w.2)));
            }
            let (n, of) = (all().count() - new.len(), all().count());
            ui.label(RichText::new(format!("{n} of {of} added")).weak());
        });
        ui.add_space(6.0);
        const GAP: f32 = 8.0;
        let width = ui.available_width() - 14.0;
        let across = ((width + GAP) / (190.0 + GAP)).floor().max(1.0);
        let size = vec2((width + GAP) / across - GAP, 86.0);
        egui::ScrollArea::vertical()
            .id_salt("starter")
            .auto_shrink([false; 2])
            .show(ui, |ui| {
                ui.spacing_mut().item_spacing = Vec2::splat(GAP);
                let mut cards = all().peekable();
                while cards.peek().is_some() {
                    ui.horizontal(|ui| {
                        for (group, word, text) in cards.by_ref().take(across as usize) {
                            let added = have.contains(word);
                            if card(ui, size, group, word, text, added) {
                                add.push((word, text));
                            }
                        }
                    });
                }
            });
        self.card_fronts = have;
        if let (false, Some(st)) = (add.is_empty(), &self.store) {
            for (word, text) in &add {
                let _ = st.add_card(None, word, text);
            }
            self.status = match &add[..] {
                [one] => format!("Added to Review: {}", one.0),
                more => format!("Added to Review: {} words", more.len()),
            };
            self.refresh_review();
        }
    }
}

/// One card. A click turns it over; true when it should be added.
fn card(ui: &mut egui::Ui, size: Vec2, group: &str, word: &str, text: &str, added: bool) -> bool {
    let t = th();
    let (rect, r) = ui.allocate_exact_size(size, Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, word));
    if !ui.is_rect_visible(rect) {
        return false;
    }
    let id = r.id;
    let mut turned = ui.data(|d| d.get_temp(id)).unwrap_or(false);
    let corner = Rect::from_center_size(rect.right_top() + vec2(-18.0, 18.0), Vec2::splat(28.0));
    let over = ui.input(|i| i.pointer.hover_pos());
    let over = over.is_some_and(|m| corner.contains(m)) && r.hovered();
    let add = r.clicked() && over && !added;
    if r.clicked() && !over {
        turned ^= true;
        ui.data_mut(|d| d.insert_temp(id, turned));
    }
    let way = ui.ctx().animate_bool_with_time(id, turned, 0.22);
    // It narrows to its edge and opens again with the other side.
    let narrow = (way * std::f32::consts::PI).cos().abs();
    let back = way > 0.5;
    let groups = ["Voice", "Breath", "Notes", "Time", "Loudness", "Song"];
    let place = groups.iter().position(|g| *g == group).unwrap_or(0);
    let color = wall::hue(place as f32 / groups.len() as f32);
    let near = r.hovered() || r.has_focus();
    let face = Rect::from_center_size(
        rect.center(),
        vec2(rect.width() * narrow.max(0.02), rect.height()),
    );
    let fill = match (back, near) {
        (true, _) => color,
        (_, true) => shade(t.key, 0.08),
        _ => t.key,
    };
    let p = ui.painter();
    p.rect_filled(face.translate(vec2(0.0, 2.0)), t.corner, t.edge);
    p.rect_filled(face, t.corner, fill);
    if narrow < 0.9 {
        return add;
    }
    let p = p.with_clip_rect(face);
    if back {
        let ink = on(color);
        let g = p.layout(
            text.into(),
            FontId::proportional(14.0),
            ink,
            rect.width() - 24.0,
        );
        p.galley(
            pos2(rect.left() + 12.0, rect.center().y - g.size().y * 0.5),
            g,
            ink,
        );
        return add;
    }
    let bar = Rect::from_min_size(rect.min + vec2(7.0, 18.0), vec2(4.0, rect.height() - 36.0));
    p.rect_filled(bar, 2.0, color);
    let at = rect.left_center() + vec2(20.0, -4.0);
    p.text(
        at,
        Align2::LEFT_CENTER,
        word,
        FontId::proportional(18.0),
        t.text,
    );
    let at = rect.left_bottom() + vec2(20.0, -14.0);
    p.text(
        at,
        Align2::LEFT_CENTER,
        group,
        FontId::proportional(11.5),
        t.weak,
    );
    let c = corner.center();
    if added {
        widgets::lamp(&p, c, true);
    } else if near {
        let ink = if over { t.lit } else { t.weak };
        let line = Stroke::new(2.0, ink);
        p.hline(c.x - 6.0..=c.x + 6.0, c.y, line);
        p.vline(c.x, c.y - 6.0..=c.y + 6.0, line);
    }
    add
}

/// The pages of the Words screen.
#[derive(Clone, Copy, PartialEq, Default)]
pub(super) enum Page {
    #[default]
    Lyrics,
    Dub,
    Starter,
    Review,
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Look;

    #[test]
    fn words_are_added_once_and_come_up_in_review() {
        let n = all().count();
        assert!(n > 40);
        let mut names: Vec<_> = all().map(|w| w.1).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), n, "a word is there twice");
        let mut look = Look::new();
        look.run("click:Words;wait:0.1");
        assert!(look.shows("Vibrato"), "without a song the words are shown");
        look.run("click:Add all;wait:0.1");
        assert!(look.shows(&format!("{n} of {n} added")));
        look.run("click:Review;wait:0.1");
        assert!(look.shows("Show answer"));
        assert_eq!(look.app.state().app().due_cards.len(), n);
    }
}
