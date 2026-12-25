//! Shortcut keys. Each thing a key can do is one line in `ACTS`.

use egui::Key;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Act {
    Play,
    Back,
    Forward,
    LineUp,
    LineDown,
    PlayLine,
    Loop,
    Learn,
    Slower,
    Faster,
    KeyDown,
    KeyUp,
    Singer,
    Quieter,
    Louder,
    NextSong,
    PreviousSong,
    BigLyrics,
    ToListen,
    Record,
    ToKaraoke,
    ToLearn,
    Find,
    Settings,
}

/// What it does, its name in the settings file, its name on screen, its key.
pub const ACTS: [(Act, &str, &str, &str); 24] = [
    (Act::Play, "play", "Play, pause, stop", "Space"),
    (Act::Record, "record", "Record in Karaoke", "R"),
    (Act::Back, "back", "Move back", "Left"),
    (Act::Forward, "forward", "Move forward", "Right"),
    (Act::LineUp, "line_up", "Previous line", "Up"),
    (Act::LineDown, "line_down", "Next line", "Down"),
    (Act::PlayLine, "play_line", "Play line", "Enter"),
    (Act::Loop, "loop", "Loop line", "L"),
    (Act::Learn, "learn", "Learn line", "P"),
    (Act::Slower, "slower", "Slower", "OpenBracket"),
    (Act::Faster, "faster", "Faster", "CloseBracket"),
    (Act::KeyDown, "key_down", "Key down", "Shift+Down"),
    (Act::KeyUp, "key_up", "Key up", "Shift+Up"),
    (Act::Singer, "singer", "Singer on, off", "S"),
    (Act::Quieter, "quieter", "Quieter", "Minus"),
    (Act::Louder, "louder", "Louder", "Equals"),
    (Act::NextSong, "next_song", "Next song", "N"),
    (Act::PreviousSong, "previous_song", "Previous song", "B"),
    (Act::BigLyrics, "big_lyrics", "Full screen lyrics", "F11"),
    (Act::ToListen, "listen", "Player", "F1"),
    (Act::ToKaraoke, "karaoke", "Karaoke", "F2"),
    (Act::ToLearn, "to_learn", "Learn", "F3"),
    (Act::Find, "find", "Search library", "Ctrl+F"),
    (Act::Settings, "settings", "Settings", "Ctrl+Comma"),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Shortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub key: Key,
}

impl Shortcut {
    pub fn parse(s: &str) -> Option<Self> {
        let mut parts: Vec<&str> = s.split('+').collect();
        let key = parts.pop()?;
        let has = |m: &str| parts.contains(&m);
        Some(Self {
            ctrl: has("Ctrl"),
            alt: has("Alt"),
            shift: has("Shift"),
            key: Key::from_name(key)?,
        })
    }

    fn join(&self, key: &str, by: &str) -> String {
        let mods = [
            (self.ctrl, "Ctrl"),
            (self.alt, "Alt"),
            (self.shift, "Shift"),
        ];
        let on = mods.iter().filter(|m| m.0).map(|m| m.1);
        on.chain([key]).collect::<Vec<_>>().join(by)
    }

    /// As people write it: "Ctrl ,".
    pub fn label(&self) -> String {
        let key = match self.key {
            Key::ArrowLeft => "Left",
            Key::ArrowRight => "Right",
            Key::ArrowUp => "Up",
            Key::ArrowDown => "Down",
            Key::OpenBracket => "[",
            Key::CloseBracket => "]",
            Key::Minus => "-",
            Key::Equals => "=",
            Key::Comma => ",",
            k => k.name(),
        };
        self.join(key, " ")
    }

    fn matches(&self, key: Key, m: egui::Modifiers) -> bool {
        self.key == key && self.ctrl == m.command && self.alt == m.alt && self.shift == m.shift
    }

    /// Would typing in a text box press this?
    fn types(&self) -> bool {
        !self.ctrl && !self.alt && !(self.key >= Key::F1 && self.key <= Key::F35)
    }
}

/// The key of every action. None if it was given to another.
#[derive(Clone, PartialEq, Debug)]
pub struct Keys([Option<Shortcut>; ACTS.len()]);

impl Default for Keys {
    fn default() -> Self {
        Self(std::array::from_fn(|i| Shortcut::parse(ACTS[i].3)))
    }
}

impl Keys {
    /// Only what differs from the defaults is written: "play=K;loop=".
    pub fn parse(text: &str) -> Self {
        let mut out = Self::default();
        for (name, key) in text.split(';').filter_map(|x| x.split_once('=')) {
            if let Some(i) = ACTS.iter().position(|a| a.1 == name) {
                let new = Shortcut::parse(key);
                if key.is_empty() || new.is_some() {
                    out.0[i] = new;
                }
            }
        }
        out
    }

    pub fn text(&self) -> String {
        let usual = Self::default();
        let changed = (0..ACTS.len()).filter(|&i| self.0[i] != usual.0[i]);
        let show = |i: usize| {
            let key = self.0[i].map_or(String::new(), |s| s.join(s.key.name(), "+"));
            format!("{}={key}", ACTS[i].1)
        };
        changed.map(show).collect::<Vec<_>>().join(";")
    }

    pub fn get(&self, act: Act) -> Option<Shortcut> {
        self.0[ACTS.iter().position(|a| a.0 == act)?]
    }

    /// Give `act` this key. Whatever had it before loses it.
    pub fn set(&mut self, act: Act, key: Shortcut) {
        for (slot, a) in self.0.iter_mut().zip(ACTS) {
            if a.0 == act {
                *slot = Some(key);
            } else if *slot == Some(key) {
                *slot = None;
            }
        }
    }

    /// What was pressed in this frame. `typing`: a text box has the keyboard.
    pub fn pressed(&self, ctx: &egui::Context, typing: bool) -> Vec<Act> {
        ctx.input(|i| {
            let mut out = Vec::new();
            for e in &i.events {
                let egui::Event::Key {
                    key,
                    pressed: true,
                    repeat,
                    modifiers,
                    ..
                } = e
                else {
                    continue;
                };
                for (slot, a) in self.0.iter().zip(ACTS) {
                    let Some(s) = slot.filter(|s| s.matches(*key, *modifiers)) else {
                        continue;
                    };
                    // Holding a key moves and turns things, but does not
                    // start or stop them over and over.
                    let steps = matches!(
                        a.0,
                        Act::Back
                            | Act::Forward
                            | Act::LineUp
                            | Act::LineDown
                            | Act::Slower
                            | Act::Faster
                            | Act::Quieter
                            | Act::Louder
                    );
                    if (steps || !repeat) && !(typing && s.types()) {
                        out.push(a.0);
                    }
                }
            }
            out
        })
    }
}

/// The key being pressed now, for choosing a new one. Escape gives up.
pub fn listen(ctx: &egui::Context) -> Option<Option<Shortcut>> {
    ctx.input_mut(|i| {
        let at = i
            .events
            .iter()
            .position(|e| matches!(e, egui::Event::Key { pressed: true, .. }))?;
        let egui::Event::Key { key, modifiers, .. } = i.events.remove(at) else {
            return None;
        };
        Some((key != Key::Escape).then_some(Shortcut {
            ctrl: modifiers.command,
            alt: modifiers.alt,
            shift: modifiers.shift,
            key,
        }))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_are_saved_and_never_shared() {
        let mut k = Keys::default();
        assert!(ACTS.iter().all(|a| k.get(a.0).is_some()), "a bad default");
        assert_eq!(k.text(), "");
        let l = k.get(Act::Loop).unwrap();
        k.set(Act::Play, l);
        assert_eq!((k.get(Act::Play), k.get(Act::Loop)), (Some(l), None));
        k.set(Act::Find, Shortcut::parse("Ctrl+Shift+K").unwrap());
        assert_eq!(k.text(), "play=L;loop=;find=Ctrl+Shift+K");
        assert_eq!(Keys::parse(&k.text()), k);
        assert_eq!(Keys::parse("play=Nonsense;x=1;;"), Keys::default());
        let mut seen: Vec<String> = ACTS.iter().map(|a| a.3.to_string()).collect();
        seen.sort();
        seen.dedup();
        assert_eq!(seen.len(), ACTS.len());
    }
}
