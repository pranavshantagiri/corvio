//! The Sing screen: listen, sing along with live pitch, or learn by line.
//!
//! One rule runs through it: yellow is the song, teal is you.

use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use super::*;
use corvio_core::audio::buffer::AudioBuffer;
use corvio_core::audio::engine::Beside;
use corvio_core::practice::harmony::{self, Part};
use corvio_core::practice::keep;
use corvio_core::practice::take::{self, LineScore, LivePitch, Move, Note, Point, Take};

#[derive(PartialEq, Clone, Copy)]
pub(super) enum Way {
    Along,
    Learn,
}

/// The melody and word times of the whole song.
#[derive(Default)]
pub(super) struct SongMap {
    pub(super) notes: Vec<Note>,
    /// Goes up when the words change.
    pub(super) edition: usize,
    /// The parts above and below the melody.
    pub(super) second: [Vec<Note>; 2],
    pub(super) key: Option<harmony::Key>,
    pub(super) notes_rx: Option<Receiver<Tune>>,
    pub(super) words: Vec<WordTick>,
    /// The lines `words` was made from.
    pub(super) made_from: Vec<lrc::LyricLine>,
    /// How many of `words` each line has.
    counts: Vec<usize>,
    /// The word finder at work, and the lines it was given.
    finder: Option<(Receiver<Vec<Vec<WordTick>>>, Vec<lrc::LyricLine>)>,
}

/// The melody, the parts above and below it, and the key.
type Tune = (Vec<Note>, [Vec<Note>; 2], harmony::Key);

/// A recording in progress.
pub(super) struct Singing {
    pub(super) mic: ManuallyDrop<Recorder>,
    pub(super) rec: Vec<f32>,
    pub(super) live: LivePitch,
    pub(super) trace: Vec<Point>,
    pub(super) start: f64,
    pub(super) speed: f64,
    pub(super) key: i32,
    /// How far it has come. The engine may have gone to another song.
    pub(super) at: f64,
    /// A further voice, not in place of the one shown.
    pub(super) add: bool,
    pub(super) started: std::time::Instant,
    /// Seconds recorded minus seconds played, sampled every frame.
    pub(super) lead: Vec<f64>,
    /// The file it goes to meanwhile, and the delay to note in it.
    pub(super) cut: Option<PathBuf>,
    pub(super) shift: Arc<AtomicU64>,
    /// The other voices, being mixed to be heard.
    others: Option<Receiver<Beside>>,
    pub(super) seen: u64,
    pub(super) heard: bool,
    /// Scores of the lines sung so far, and how many lines are over.
    pub(super) scores: Vec<LineScore>,
    pub(super) over: usize,
    /// Singing part of the finished take again: the line, and the song time
    /// to replace.
    pub(super) retake: Option<Retake>,
}

impl Singing {
    /// Recording until it is stopped, not one line again.
    pub(super) fn open_end(&self) -> bool {
        !self.add && self.retake.as_ref().is_none_or(|r| r.to.is_none())
    }
}

/// The stretch of song time to replace, up to `to` or to where it is stopped.
pub(super) struct Retake {
    line: usize,
    from: f64,
    to: Option<f64>,
}

pub(super) struct Finished {
    pub(super) take: Take,
    pub(super) trace: Vec<Point>,
    pub(super) lines: Vec<LineScore>,
    pub(super) moves: Vec<Move>,
    /// The part that was sung.
    pub(super) part: Part,
    pub(super) rx: Option<Receiver<Analysis>>,
    /// The file it is kept in: another one whenever the sound changes.
    pub(super) file: String,
    /// To be scored: it was read from the disk.
    pub(super) due: bool,
    pub(super) name: String,
    pub(super) volume: f32,
    pub(super) mute: bool,
    /// What was added by hand to the delay of the voice, in seconds.
    pub(super) delay: f64,
    /// The take before its last retake.
    pub(super) before: Option<(Take, String)>,
}

type Analysis = (Vec<Point>, Vec<LineScore>, Vec<Move>);

/// The microphone's own delay, which can't be measured, in seconds. The
/// playback delay is already in the clock.
pub(super) const MIC_DELAY: f64 = 0.01;

impl SongMap {
    pub(super) fn busy(&self) -> bool {
        self.notes_rx.is_some()
    }

    fn set_words(&mut self, lines: Vec<Vec<WordTick>>) {
        self.edition += 1;
        self.counts = lines.iter().map(Vec::len).collect();
        self.words = lines.into_iter().flatten().collect();
    }

    /// The notes of a part.
    pub(super) fn part(&self, part: Part) -> &[Note] {
        match part {
            Part::Lead => &self.notes,
            Part::Above => &self.second[0],
            Part::Below => &self.second[1],
        }
    }

    /// The words of lines `a` to `b`.
    pub(super) fn unit(&self, a: usize, b: usize) -> Vec<WordTick> {
        let sum = |n: usize| self.counts.iter().take(n).sum::<usize>();
        let words = self.words.get(sum(a)..sum(b + 1));
        words.unwrap_or_default().to_vec()
    }
}

/// Words that start within these times.
pub(super) fn words_between(all: &[WordTick], a: f64, b: f64) -> impl Iterator<Item = &WordTick> {
    let from = all.partition_point(|w| w.start < a - 0.001);
    all[from..].iter().take_while(move |w| w.start < b)
}

/// A new file among the recordings: "Title (take 2).wav".
pub(super) fn free_name(title: &str, what: &str, ending: &str) -> PathBuf {
    let tidy = |c| if "<>:\"/\\|?*".contains(c) { '_' } else { c };
    let title: String = title.chars().map(tidy).collect();
    let dir = recordings_dir();
    (1..)
        .map(|n| dir.join(format!("{title} ({what} {n}).{ending}")))
        .find(|p| !p.exists())
        .unwrap()
}

impl Singing {
    pub(super) fn silent(&self) -> bool {
        self.rec.is_empty() && self.started.elapsed() > Duration::from_millis(1500)
    }

    pub(super) fn quiet(&self) -> bool {
        !self.heard && self.started.elapsed() > Duration::from_secs(8)
    }
}

impl App {
    // ---- the song's melody and words -----------------------------------------------

    pub(super) fn start_song_map(&mut self) {
        let Some(s) = &self.song else { return };
        let (tx, rx) = channel();
        let (guide, env, sr) = (s.guide.clone(), s.vocal_env.clone(), s.sample_rate);
        let track = s.track.clone();
        std::thread::spawn(move || {
            let lead = take::melody(&guide, sr, &env);
            let chroma = harmony::chroma(&track.original);
            let key = harmony::Key::find(&chroma, &lead);
            let second = [Part::Above, Part::Below].map(|p| harmony::part(&lead, key, &chroma, p));
            let _ = tx.send((lead, second, key));
        });
        self.map = SongMap {
            notes_rx: Some(rx),
            ..Default::default()
        };
        self.voices = Default::default();
        self.hearing_take = false;
    }

    pub(super) fn update_song_map(&mut self) {
        if let Some(Ok(n)) = self.map.notes_rx.as_ref().map(|rx| rx.try_recv()) {
            (self.map.notes, self.map.second) = (n.0, n.1);
            self.map.key = Some(n.2);
            self.map.notes_rx = None;
        }
        let Some(s) = &self.song else { return };
        if let Some((rx, given)) = &self.map.finder {
            match rx.try_recv() {
                Ok(found) if *given == self.lyrics.lines => {
                    self.map.set_words(found);
                    self.map.finder = None;
                    // Not in the middle of an exercise: it is being judged
                    // by the marks on screen.
                    if self.practice.is_none() {
                        self.lane = LaneState::default();
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                // The lyrics changed meanwhile, or the finder died.
                Ok(_) => {
                    self.map.finder = None;
                    self.map.made_from.clear();
                }
                Err(_) => self.map.finder = None,
            }
        }
        if self.map.made_from != self.lyrics.lines {
            let lines = self.lyrics.lines.clone();
            // Lines that did not change keep what was found for them.
            let quick = lines.iter().enumerate().map(|(i, l)| {
                if self.map.made_from.get(i) == Some(l) {
                    return self.map.unit(i, i);
                }
                coach::word_ticks(l, &s.vocal_env)
            });
            let quick = quick.collect();
            self.map.set_words(quick);
            // One at a time: while lines are being tapped in, they change
            // faster than the finder works.
            let timed = lines.iter().any(|l| l.start.is_some());
            if timed && self.map.finder.is_none() {
                let (tx, rx) = channel();
                let (voice, given, ctx) = (s.voice.clone(), lines.clone(), self.ctx.clone());
                std::thread::spawn(move || {
                    let _ = tx.send(coach::find_words(&given, &voice));
                    ctx.request_repaint();
                });
                self.map.finder = Some((rx, lines.clone()));
            }
            self.map.made_from = lines;
        }
    }

    // ---- microphone ----------------------------------------------------------------

    pub(super) fn open_mic(&mut self) -> Option<ManuallyDrop<Recorder>> {
        if let Some(m) = self.mic.take() {
            return Some(m);
        }
        // Testing without a device: "hear" a recording instead.
        if let Some(p) = std::env::var_os("CORVIO_TEST_MIC") {
            let (b, _) = decode_file(Path::new(&p)).ok()?;
            return Some(ManuallyDrop::new(Recorder::simulated(
                b.to_mono(),
                b.sample_rate,
            )));
        }
        match Recorder::new(&self.set.mic) {
            Ok(r) => Some(ManuallyDrop::new(r)),
            Err(e) => {
                let why = format!("{e:#}");
                let why = why.trim_end_matches('.');
                self.status = format!("Can't use the microphone: {why}. Plug one in, or check Windows Settings > Privacy > Microphone.");
                None
            }
        }
    }

    pub(super) fn set_checking(&mut self, on: bool) {
        self.checking = None;
        if on {
            if let Some(mut m) = self.open_mic() {
                m.clear();
                self.checking = Some(LivePitch::new(m.sample_rate()));
                self.mic = Some(m);
            }
        }
    }

    // ---- singing along -------------------------------------------------------------

    /// Record from here on: a further voice, or in place of the one shown.
    pub(super) fn sing_from(&mut self, from: f64, add: bool) {
        // Voices that were not on the screen yet are not to be replaced.
        let add = self.wait_for_voices() || add;
        let Some(duration) = self.song.as_ref().map(|s| s.duration) else {
            return;
        };
        // Voices heard together were sung at one speed and in one key.
        let fixed = self.voices.pace();
        let fixed = fixed.filter(|_| add || self.voices.all.len() > 1);
        let (speed, key) = fixed.unwrap_or((self.speed, self.pitch));
        if self.record(from.max(0.0), duration, speed, key) {
            self.send(Command::SetPitch(key as f64));
            if let Some(s) = &mut self.singing {
                (s.key, s.add) = (key, add);
            }
            self.hear_others(add);
            self.status = "Recording. Use headphones.".into();
        }
    }

    pub(super) fn start_singing(&mut self, from: f64) {
        self.sing_from(from, false);
    }

    /// Record from line `i`, which begins at `from`, to wherever it is stopped.
    /// What there is before the line stays.
    pub(super) fn sing_on_from(&mut self, i: usize, from: f64) {
        let run_up = self.set.run_up;
        if self.wait_for_voices() {
            return self.sing_from(from - run_up * self.speed, true);
        }
        let (Some((speed, _)), Some(song)) = (self.voices.pace(), &self.song) else {
            return self.start_singing(from - run_up * self.speed);
        };
        let end = song.duration;
        self.record_again(i, from - 0.15, None, (from - run_up * speed).max(0.0), end);
    }

    /// The speed and key now heard.
    /// While recording, play the voices there are, but not the one that is to
    /// be replaced. Muted ones stay silent.
    fn hear_others(&mut self, all: bool) {
        let v = &self.voices;
        let others = v.all.iter().enumerate();
        let others = others.filter(|(i, f)| (all || *i != v.now) && !f.mute && f.volume > 0.0);
        let others: Vec<_> = others.map(|(_, f)| (f.take.clone(), f.volume)).collect();
        let Some(first) = others.first() else { return };
        let speed = first.0.speed;
        if let Some(m) = v.mix.as_ref().filter(|_| all && v.ready()) {
            let (track, start) = (m.track.clone(), m.start);
            self.send(Command::With(Some(Beside {
                track,
                start,
                speed,
            })));
            return;
        }
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let start = others.iter().map(|t| t.0.start).fold(f64::MAX, f64::min);
            let end = others.iter().map(|t| t.0.end).fold(0.0, f64::max);
            let (sr, secs) = (others[0].0.voice_sr, (end - start) / speed);
            let mut x = take::alone(sr, (secs * sr as f64) as usize, start, &others);
            let peak = x.iter().fold(1f32, |m, x| m.max(x.abs()));
            x.iter_mut().for_each(|x| *x /= peak);
            let track = Arc::new(Track::new(AudioBuffer::mono(sr, x), Quiet::Same));
            let _ = tx.send(Beside {
                track,
                start,
                speed,
            });
        });
        if let Some(s) = &mut self.singing {
            s.others = Some(rx);
        }
    }

    pub(super) fn heard_pace(&self) -> (f64, i32) {
        match (&self.singing, self.voices.pace()) {
            (Some(s), _) => (s.speed, s.key),
            // The mix has the speed in it already.
            (None, Some((_, key))) if self.hearing_take => (1.0, key),
            _ => (self.speed, self.pitch),
        }
    }

    /// The song time of line `i` in the finished take, if it is all there.
    /// Starts a touch early, as singers do, and leaves room for the next.
    pub(super) fn retakeable(&self, i: usize) -> Option<(f64, f64)> {
        let t = &self.voices.get()?.take;
        let (a, b) = self.lyrics.span(i)?;
        let (from, to) = (a - 0.15, b - 0.15);
        (to > from + 0.3 && from >= t.start - 0.2 && to <= t.end + 0.1).then_some((from, to))
    }

    /// Sing line `i` of the finished take again, at the speed and key it was
    /// sung in.
    pub(super) fn retake_line(&mut self, i: usize) {
        let Some((from, to)) = self.retakeable(i) else {
            return;
        };
        let Some((speed, _)) = self.voices.pace() else {
            return;
        };
        let start = (from - self.set.run_up.max(1.0) * speed).max(0.0);
        self.record_again(i, from, Some(to), start, to + 0.15);
    }

    fn record_again(&mut self, line: usize, from: f64, to: Option<f64>, start: f64, end: f64) {
        let Some((speed, key)) = self.voices.pace() else {
            return;
        };
        if self.record(start, end, speed, key) {
            self.send(Command::SetPitch(key as f64));
            if let Some(s) = &mut self.singing {
                s.key = key;
                s.retake = Some(Retake { line, from, to });
            }
            self.hear_others(false);
            self.selected = Some(line);
            self.status = match to {
                Some(_) => format!("Line {} again. Use headphones.", line + 1),
                None => format!("Recording from line {}. Use headphones.", line + 1),
            };
        }
    }

    /// Put the last retake back as it was.
    pub(super) fn undo_retake(&mut self) {
        self.leave_take();
        if let Some(f) = self.voices.get_mut() {
            if let Some((old, file)) = f.before.take() {
                (f.take, f.file) = (old, file);
                self.analyse_take();
                self.status = "Retake undone".into();
            }
        }
    }

    /// Record from `start` to `end`. False if there is nothing to do it with.
    fn record(&mut self, start: f64, end: f64, speed: f64, key: i32) -> bool {
        if self.playing.opening() {
            self.status = "Another song is being opened".into();
            return false;
        }
        self.leave_take();
        if self.engine.is_none() {
            self.status = "No sound output found.".into();
            return false;
        }
        let Some(mut mic) = self.open_mic() else {
            return false;
        };
        self.checking = None;
        self.loop_line = false;
        let region = Region {
            start: self.secs_to_frame(start),
            end: self.secs_to_frame(end),
            mode: RegionMode::Once,
        };
        let seen = self
            .engine
            .as_ref()
            .map_or(0, |e| e.status().segments_finished());
        mic.cue(start);
        self.send(Command::SetSpeed(speed));
        self.send(Command::PlayRegion(region));
        let (cut, shift) = self.start_tape(&mut mic, start, speed, key);
        self.singing = Some(Singing {
            live: LivePitch::new(mic.sample_rate()),
            mic,
            rec: Vec::new(),
            trace: Vec::new(),
            start,
            speed,
            key: self.pitch,
            at: start,
            add: false,
            started: std::time::Instant::now(),
            lead: Vec::new(),
            cut,
            shift,
            others: None,
            seen,
            heard: false,
            scores: Vec::new(),
            over: 0,
            retake: None,
        });
        true
    }

    pub(super) fn tick_singing(&mut self) {
        if let (Some(live), Some(m)) = (&mut self.checking, &mut self.mic) {
            let mut buf = Vec::new();
            m.drain(&mut buf);
            live.feed(&buf);
        }
        let others = self.singing.as_ref().and_then(|s| s.others.as_ref());
        if let Some(b) = others.and_then(|r| r.try_recv().ok()) {
            self.send(Command::With(Some(b)));
        }
        let pos = self.position_secs();
        let playing = self.is_playing();
        let ended = match (&mut self.singing, &self.engine) {
            (Some(s), Some(e)) => {
                let n = s.rec.len();
                s.mic.drain(&mut s.rec);
                s.live.feed(&s.rec[n..]);
                s.heard |= s.mic.level() > 0.02;
                if playing && pos > s.start {
                    s.at = pos;
                    if let Some(p) = s.live.midi {
                        s.trace.push((pos - 0.05 * s.speed, p));
                    }
                    let recorded = s.rec.len() as f64 / s.mic.sample_rate() as f64;
                    let lead = recorded - (pos - s.start) / s.speed;
                    s.lead.push(lead);
                    s.shift.store(lead.to_bits(), Relaxed);
                }
                e.status().segments_finished() > s.seen
            }
            _ => false,
        };
        self.score_live(pos);
        if ended {
            self.stop_singing();
        }
        for f in &mut self.voices.all {
            if let Some(done) = f.rx.as_ref().and_then(|r| r.try_recv().ok()) {
                (f.trace, f.lines, f.moves) = done;
                f.rx = None;
            }
        }
        self.take_in_mix();
        self.tick_keep();
        self.score_due();
    }

    /// Score each line from the live pitch as soon as it is over. The final
    /// score comes from the whole recording and may differ a little.
    fn score_live(&mut self, pos: f64) {
        let spans = self.lyrics.lines.iter();
        let spans = spans
            .filter(|l| l.end.is_some_and(|e| e + 0.2 < pos))
            .count();
        if self.singing.as_ref().is_none_or(|s| s.over == spans) {
            return;
        }
        let part = self.map.part(self.part);
        let Some(s) = &mut self.singing else { return };
        s.over = spans;
        let so_far = Take {
            voice: Arc::new(Vec::new()),
            voice_sr: s.mic.sample_rate(),
            start: s.start,
            end: pos,
            speed: s.speed,
            key: s.key,
            shift: 0.0,
        };
        let spans: Vec<_> = self
            .lyrics
            .lines
            .iter()
            .map(|l| (l.start.unwrap_or(-1.0), l.end.unwrap_or(-1.0)))
            .collect();
        s.scores = so_far.score(&s.trace, part, &spans);
    }

    pub(super) fn stop_singing(&mut self) {
        let end = self.position_secs();
        self.stop_singing_at(end);
    }

    /// The engine has gone to another song: end where this one had come.
    pub(super) fn cut_singing(&mut self) {
        if let Some(at) = self.singing.as_ref().map(|s| s.at) {
            self.stop_singing_at(at);
        }
    }

    fn stop_singing_at(&mut self, end: f64) {
        let Some(mut s) = self.singing.take() else {
            return;
        };
        s.mic.stop_tape(&mut s.rec);
        let cut = s.cut.take();
        // The same name, so that one is known to be the other.
        let file = cut.as_ref().and_then(|c| {
            let wav = c.with_extension("wav");
            Some(wav.file_name()?.to_string_lossy().into_owned())
        });
        let file = file.unwrap_or_else(keep::new_file);
        self.send(Command::Pause);
        self.send(Command::SetRegion(None));
        self.send(Command::With(None));
        s.lead.sort_by(f64::total_cmp);
        let lead = s.lead.get(s.lead.len() / 2).copied().unwrap_or(0.0);
        let sr = s.mic.sample_rate();
        self.mic = Some(s.mic);
        // Back from the speed and key of the other voices.
        self.send(Command::SetSpeed(self.speed));
        self.send(Command::SetPitch(self.pitch as f64));
        let mut delay = self.set.voice_delay;
        if let (Some(_), Some(f)) = (&s.retake, self.voices.get()) {
            delay = f.delay;
        }
        let shift = lead + MIC_DELAY + delay;
        if let Some(Retake { line, from, to }) = s.retake {
            let open = to.is_none();
            let to = to.unwrap_or(end.max(from));
            // Stopped before the end: keep the old line.
            if end < to - 0.1 || to < from + 0.3 {
                self.status = format!("Line {} kept as it was", line + 1);
                self.discard(cut);
                return;
            }
            self.voices.touched();
            self.voices.keep.cuts.extend(cut);
            let mut renamed = None;
            if let Some(f) = self.voices.get_mut() {
                let new = Take {
                    voice: Arc::new(s.rec),
                    voice_sr: sr,
                    start: s.start,
                    end,
                    speed: s.speed,
                    key: f.take.key,
                    shift,
                };
                let old = f.take.clone();
                f.take.join(&new, from, to);
                let file = std::mem::replace(&mut f.file, file);
                let name = format!("{} before line {}", f.name, line + 1);
                renamed = Some((file.clone(), name));
                f.before = Some((old, file));
                self.status = match open {
                    true => format!("Replaced from line {}", line + 1),
                    false => format!("Line {} replaced", line + 1),
                };
                self.analyse_take();
            }
            self.voices.keep.names.extend(renamed);
            return;
        }
        // If the sound output hung, the song did not move, but you sang.
        let sung = s.start + (s.rec.len() as f64 / sr as f64 - shift) * s.speed;
        let end = if end - s.start < 1.0 { sung } else { end };
        if s.rec.len() < sr as usize || end - s.start < 1.0 {
            self.status = "Too short to keep.".into();
            self.discard(cut);
            return;
        }
        let new = Finished {
            take: Take {
                voice: Arc::new(s.rec),
                voice_sr: sr,
                start: s.start,
                end,
                speed: s.speed,
                key: s.key,
                shift,
            },
            trace: s.trace,
            lines: Vec::new(),
            moves: Vec::new(),
            part: self.part,
            rx: None,
            file,
            due: false,
            name: String::new(),
            volume: 1.0,
            mute: false,
            delay,
            before: None,
        };
        self.voices.put(new, s.add);
        self.voices.keep.cuts.extend(cut);
        self.analyse_take();
        self.status = "Take finished".into();
    }

    pub(super) fn analyse_take(&mut self) {
        self.score_voice(self.voices.now);
        self.mix_voices();
    }

    /// Score voices read from the disk, one at a time, the shown one first.
    fn score_due(&mut self) {
        let v = &self.voices;
        if self.map.busy() || v.all.iter().any(|f| f.rx.is_some()) {
            return;
        }
        let due = |i: &usize| v.all.get(*i).is_some_and(|f| f.due);
        if let Some(i) = std::iter::once(v.now).chain(0..v.all.len()).find(due) {
            self.score_voice(i);
        }
    }

    fn score_voice(&mut self, i: usize) {
        let Some(f) = self.voices.all.get_mut(i) else {
            return;
        };
        f.due = false;
        let (tx, rx) = channel();
        let (t, part) = (f.take.clone(), f.part);
        let (notes, lead) = (self.map.part(part).to_vec(), self.map.notes.clone());
        let spans: Vec<_> = (0..self.lyrics.lines.len())
            .map(|i| self.lyrics.span(i).unwrap_or((-1.0, -1.0)))
            .collect();
        std::thread::spawn(move || {
            let pitch = t.pitch();
            let mut lines = t.score(&pitch, &notes, &spans);
            if part != Part::Lead {
                t.find_slips(&pitch, &notes, &lead, &spans, &mut lines);
            }
            let moves = t.moves(&pitch, &notes);
            let _ = tx.send((pitch, lines, moves));
        });
        f.rx = Some(rx);
    }

    pub(super) fn hear_take(&mut self, from: f64) {
        let Some(mix) = self.voices.mix.as_ref().map(|m| m.track.clone()) else {
            return;
        };
        if !self.hearing_take {
            self.hearing_take = true;
            self.hummed = None;
            if let Some(e) = &mut self.engine {
                e.load(mix);
            }
            self.send(Command::SetSpeed(1.0));
            self.send(Command::SetPitch(0.0));
            self.send(Command::SetVocal(if self.only_me {
                VocalMode::Karaoke
            } else {
                VocalMode::Original
            }));
        }
        self.seek_secs(from);
        self.send(Command::Play);
    }

    /// Go back from the recording to the song itself.
    pub(super) fn leave_take(&mut self) {
        if !std::mem::take(&mut self.hearing_take) {
            return;
        }
        let track = self.song.as_ref().map(|s| s.track.clone());
        if let (Some(e), Some(t)) = (&mut self.engine, track) {
            e.load(t);
        }
        self.send(Command::SetSpeed(self.speed));
        self.send(Command::SetPitch(self.pitch as f64));
        self.send(Command::SetVocal(self.vocal));
        self.hummed = None;
        self.apply_loop();
    }

    /// The notes to sing now.
    pub(super) fn target(&self) -> &[Note] {
        self.map.part(self.sung_part())
    }

    pub(super) fn sung_part(&self) -> Part {
        if self.way == Way::Along {
            self.part
        } else {
            Part::Lead
        }
    }

    /// Have the engine hum the chosen part, or stop it.
    pub(super) fn tick_hum(&mut self) {
        let on = self.hum
            && self.way == Way::Along
            && self.tab == Tab::Practice
            && !self.hearing_take
            && !self.map.busy();
        let want = on.then_some(self.part);
        if want == self.hummed {
            return;
        }
        let Some(song) = &self.song else { return };
        let rate = song.sample_rate as f64;
        let tones = want.map(|p| {
            let one = |n: &Note| {
                let hz = 440.0 * 2f32.powf((n.midi - 69) as f32 / 12.0);
                (n.start * rate, n.end * rate, hz)
            };
            Arc::new(self.map.part(p).iter().map(one).collect::<Vec<_>>())
        });
        self.send(Command::Hum(tones));
        self.hummed = want;
    }

    /// Song time and speed of the recording being played back, if any.
    pub(super) fn take_clock(&self) -> Option<(f64, f64)> {
        let mix = self.voices.mix.as_ref().filter(|_| self.hearing_take)?;
        Some((mix.start, mix.speed))
    }

    /// What Space and the big button do.
    pub(super) fn main_action(&mut self) {
        if self.song.is_none() {
            return;
        }
        match self.way {
            _ if self.practice.is_some() => {
                self.stop_practice();
                self.status = "Practice stopped".into();
            }
            Way::Along if self.singing.is_some() => self.stop_singing(),
            Way::Along => self.toggle_play(),
            Way::Learn => self.drill_line(self.selected.unwrap_or(0)),
        }
    }
}

pub(super) fn recordings_dir() -> PathBuf {
    data_dir().join("Recordings")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::Look;

    #[test]
    fn a_second_voice_is_shown_and_hummed() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = demo.join("Corvio Demo - Line by Line.wav");
        let mut look = Look::new();
        look.run(&format!("open:{};click:Karaoke", demo.display()));
        for _ in 0..200 {
            look.wait(0.05);
            if !look.app.state().app().map.busy() {
                break;
            }
        }
        let lead = look.app.state().app().map.notes.clone();
        assert!(lead.len() > 8, "no melody found");
        assert_eq!(look.app.state().app().target(), lead);
        look.run("click:Notes;wait:0.1;click:Above;click:Guide;wait:0.1");
        {
            let state = look.app.state();
            let app = state.app();
            let above = app.target();
            assert_eq!(above.len(), lead.len());
            assert!(above.iter().zip(&lead).all(|(a, l)| a.midi > l.midi));
            assert_eq!(app.hummed, Some(Part::Above));
        }
        // Elsewhere there is only the tune, and nobody hums.
        look.run("click:Learn;wait:0.1");
        assert_eq!(look.app.state().app().target(), lead);
        assert_eq!(look.app.state().app().hummed, None);
    }

    #[test]
    fn leaving_karaoke_and_coming_back() {
        let demo = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../demo");
        let demo = demo.join("Corvio Demo - Line by Line.wav");
        let mut look = Look::new();
        look.run(&format!(
            "open:{};wait:0.5;click:Library;wait:0.1",
            demo.display()
        ));
        assert!(look.click("Line by Line"), "not among the recent songs");
        look.wait(0.3);
        assert!(look.app.state().app().tab == Tab::Player);
        // It would begin again from the start when it arrives.
        for _ in 0..100 {
            if look.app.state().app().is_playing() {
                break;
            }
            look.wait(0.05);
        }
        look.run("click:Karaoke;wait:0.1");
        {
            let state = look.app.state();
            let mut app = state.app();
            app.send(Command::Pause);
            app.seek_secs(7.0);
        }
        look.run("wait:0.1;click:Warm-up;wait:0.1");
        assert!(look.app.state().app().tab == Tab::Warm);
        look.app.state().app().seek_secs(1.0);
        look.wait(0.1);
        look.app.state().app().go_back();
        look.wait(0.1);
        let state = look.app.state();
        let app = state.app();
        assert!(app.tab == Tab::Practice && app.way == Way::Along);
        let at = app.position_secs();
        assert!((at - 7.0).abs() < 0.2, "at {at}");
    }
}
