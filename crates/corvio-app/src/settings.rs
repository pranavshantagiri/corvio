//! Everything the user can set, saved in the library database. A setting is
//! one line in `fields`; loading, saving and resetting follow from that.

use corvio_core::store::Store;

#[derive(Clone, PartialEq, Debug)]
pub struct Settings {
    // Look
    pub theme: String,
    /// The edited theme, used when `theme` is "Custom".
    pub custom: String,
    pub font: String,
    pub lyric_font: String,
    /// The user's own picture behind the window, instead of the theme's.
    pub picture: String,
    /// How far the picture shows through panels.
    pub glass: f64,
    /// What moves behind the notes, and how much it is dimmed.
    pub scene: String,
    pub scene_dark: f64,
    pub pale_notes: bool,
    pub note_edge: bool,
    pub text_size: f64,
    pub lyric_size: f64,
    pub list_size: f64,
    pub roomy: bool,
    pub backdrop: bool,
    pub backdrop_dark: f64,
    pub note_names: bool,
    /// Seconds of the song across the note board.
    pub board_secs: f64,
    /// What moves in the header; see `visual::KINDS`.
    pub visual: String,
    // Start
    pub crovious: bool,
    pub crovious_box: bool,
    pub start_library: bool,
    /// Where a song opened from the start screen goes.
    pub start_in: String,
    pub reopen: bool,
    pub last_song: String,
    /// The small windows; see `app/panes.rs`.
    pub panes: String,
    // Sound: names of devices, empty for what Windows uses
    pub output: String,
    pub mic: String,
    /// Shortcut keys that differ from the usual ones; see `keys.rs`.
    pub keys: String,
    // Playback
    pub shuffle: bool,
    /// "Off", "All" or "One".
    pub repeat: String,
    /// Seconds one song fades into the next.
    pub crossfade: f64,
    /// Play all songs equally loud.
    pub level: bool,
    pub eq_on: bool,
    /// Decibels for each band, with commas.
    pub eq: String,
    pub volume: f64,
    pub step: f64,
    pub follow: bool,
    /// Seconds the sound takes to reach the ear after the device has it.
    pub sound_delay: f64,
    // Singing
    pub run_up: f64,
    pub voice_delay: f64,
    /// The exercise in Learn: the tune, or the timing.
    pub tune: bool,
    /// Learn hides words instead of listening to you.
    pub recall: bool,
    /// Your range in notes (60 is middle C), or 0.
    pub voice_low: f64,
    pub voice_high: f64,
    /// A pass goes on to the next line.
    pub auto_next: bool,
    /// Start each line at the slowest speed.
    pub slow_first: bool,
    pub pass_score: f64,
    pub tries: f64,
    // Lyrics
    pub auto_lyrics: bool,
    pub check_timing: bool,
    // Library
    pub scan: bool,
    // Performance
    pub fps: f64,
    pub fps_sing: f64,
    pub fps_away: f64,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            theme: "Black".into(),
            custom: String::new(),
            font: crate::fonts::BY_THEME.into(),
            lyric_font: crate::fonts::BY_THEME.into(),
            picture: String::new(),
            glass: 0.15,
            scene: crate::scene::BY_THEME.into(),
            scene_dark: 0.5,
            pale_notes: true,
            note_edge: false,
            text_size: 13.0,
            lyric_size: 34.0,
            list_size: 15.0,
            roomy: false,
            backdrop: true,
            backdrop_dark: 0.85,
            note_names: true,
            board_secs: 7.2,
            visual: crate::visual::KINDS[0].into(),
            crovious: true,
            crovious_box: true,
            start_library: false,
            start_in: "Player".into(),
            reopen: false,
            last_song: String::new(),
            panes: String::new(),
            output: String::new(),
            mic: String::new(),
            keys: String::new(),
            shuffle: false,
            repeat: "Off".into(),
            crossfade: 0.0,
            level: false,
            eq_on: false,
            eq: String::new(),
            volume: 1.0,
            step: 5.0,
            follow: true,
            sound_delay: 0.0,
            run_up: 3.0,
            voice_delay: 0.0,
            tune: false,
            recall: false,
            voice_low: 0.0,
            voice_high: 0.0,
            auto_next: true,
            slow_first: false,
            pass_score: 65.0,
            tries: 3.0,
            auto_lyrics: true,
            check_timing: true,
            scan: true,
            fps: 30.0,
            fps_sing: 60.0,
            fps_away: 10.0,
        }
    }
}

enum Field<'a> {
    Yes(&'a mut bool),
    /// Value, lowest, highest.
    Num(&'a mut f64, f64, f64),
    Text(&'a mut String),
}

impl Settings {
    fn fields(&mut self) -> Vec<(&'static str, Field<'_>)> {
        use Field::*;
        vec![
            ("theme", Text(&mut self.theme)),
            ("theme_custom", Text(&mut self.custom)),
            ("font", Text(&mut self.font)),
            ("lyric_font", Text(&mut self.lyric_font)),
            ("picture", Text(&mut self.picture)),
            ("glass", Num(&mut self.glass, 0.02, 0.7)),
            ("scene", Text(&mut self.scene)),
            ("scene_dark", Num(&mut self.scene_dark, 0.0, 0.9)),
            ("pale_notes", Yes(&mut self.pale_notes)),
            ("note_edge", Yes(&mut self.note_edge)),
            ("text_size", Num(&mut self.text_size, 11.0, 20.0)),
            ("lyric_size", Num(&mut self.lyric_size, 20.0, 72.0)),
            ("list_size", Num(&mut self.list_size, 11.0, 26.0)),
            ("roomy", Yes(&mut self.roomy)),
            ("backdrop", Yes(&mut self.backdrop)),
            ("backdrop_dark", Num(&mut self.backdrop_dark, 0.4, 0.95)),
            ("board_secs", Num(&mut self.board_secs, 2.0, 24.0)),
            ("visual", Text(&mut self.visual)),
            ("note_names", Yes(&mut self.note_names)),
            ("crovious", Yes(&mut self.crovious)),
            ("crovious_box", Yes(&mut self.crovious_box)),
            ("start_library", Yes(&mut self.start_library)),
            ("start_in", Text(&mut self.start_in)),
            ("reopen", Yes(&mut self.reopen)),
            ("last_song", Text(&mut self.last_song)),
            ("panes", Text(&mut self.panes)),
            ("output_device", Text(&mut self.output)),
            ("mic_device", Text(&mut self.mic)),
            ("keys", Text(&mut self.keys)),
            ("shuffle", Yes(&mut self.shuffle)),
            ("repeat", Text(&mut self.repeat)),
            ("crossfade", Num(&mut self.crossfade, 0.0, 12.0)),
            ("level", Yes(&mut self.level)),
            ("eq_on", Yes(&mut self.eq_on)),
            ("eq", Text(&mut self.eq)),
            ("volume", Num(&mut self.volume, 0.0, 1.5)),
            ("step", Num(&mut self.step, 1.0, 30.0)),
            ("follow", Yes(&mut self.follow)),
            ("sound_delay", Num(&mut self.sound_delay, 0.0, 0.5)),
            ("run_up", Num(&mut self.run_up, 0.0, 10.0)),
            ("voice_delay", Num(&mut self.voice_delay, -0.5, 0.5)),
            ("tune", Yes(&mut self.tune)),
            ("recall", Yes(&mut self.recall)),
            ("voice_low", Num(&mut self.voice_low, 0.0, 96.0)),
            ("voice_high", Num(&mut self.voice_high, 0.0, 96.0)),
            ("auto_next", Yes(&mut self.auto_next)),
            ("slow_first", Yes(&mut self.slow_first)),
            ("pass_score", Num(&mut self.pass_score, 30.0, 95.0)),
            ("tries", Num(&mut self.tries, 1.0, 20.0)),
            ("auto_lyrics_online", Yes(&mut self.auto_lyrics)),
            ("check_timing", Yes(&mut self.check_timing)),
            ("scan_on_start", Yes(&mut self.scan)),
            ("fps", Num(&mut self.fps, 10.0, 60.0)),
            ("fps_sing", Num(&mut self.fps_sing, 20.0, 60.0)),
            ("fps_away", Num(&mut self.fps_away, 1.0, 30.0)),
        ]
    }

    pub fn eq(&self) -> [f32; 10] {
        let mut v = self.eq.split(',').map(|x| x.parse().unwrap_or(0.0));
        std::array::from_fn(|_| v.next().unwrap_or(0.0f32).clamp(-12.0, 12.0))
    }

    pub fn load(store: &Store) -> Self {
        let mut s = Self::default();
        for (key, field) in s.fields() {
            let Ok(Some(v)) = store.setting(key) else {
                continue;
            };
            match field {
                Field::Yes(x) => *x = v == "1",
                Field::Num(x, lo, hi) => {
                    if let Some(n) = v.parse::<f64>().ok().filter(|n| n.is_finite()) {
                        *x = n.clamp(lo, hi);
                    }
                }
                Field::Text(x) => *x = v,
            }
        }
        s
    }

    /// Write what differs from `saved`, and bring `saved` up to date.
    pub fn save(&mut self, saved: &mut Self, store: &Store) {
        let show = |f: &Field<'_>| match f {
            Field::Yes(x) => if **x { "1" } else { "0" }.to_string(),
            Field::Num(x, ..) => format!("{x}"),
            Field::Text(x) => x.to_string(),
        };
        for ((key, new), (_, old)) in self.fields().iter().zip(saved.fields().iter()) {
            let v = show(new);
            if v != show(old) {
                let _ = store.set_setting(key, &v);
            }
        }
        saved.clone_from(self);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_are_saved_and_bad_values_ignored() {
        let st = Store::open_in_memory().unwrap();
        let mut saved = Settings::load(&st);
        assert_eq!(saved, Settings::default());
        let mut s = saved.clone();
        (s.theme, s.crovious, s.voice_delay) = ("Dusk".into(), false, -0.12);
        s.save(&mut saved, &st);
        assert_eq!(saved, s);
        assert_eq!(Settings::load(&st), s);
        st.set_setting("fps", "0").unwrap();
        st.set_setting("text_size", "NaN").unwrap();
        let back = Settings::load(&st);
        assert_eq!((back.fps, back.text_size), (10.0, 13.0));
    }
}
