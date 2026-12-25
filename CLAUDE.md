# Corvio

Native Rust (egui) music app: player, song-learning coach, lyrics, harmony, dubbing. Windows first. The repo folder is still named `Echoline`.

**Start here:** `PLAN.md` is the task list. Take the next unticked item, tick it when done. Design decisions and evidence are in `docs/DESIGN.md` (read the section a phase cites). Open `ROADMAP.md` only for the section a task cites (R4 = section 4); it is long.

## Rules
- Efficiency always: no locks, allocation or frees on the audio thread; heavy work off the UI thread; repaint only when something moves.
- The core needs no AI. AI features are optional add-ons, off by default.
- No emojis, no generic AI-looking design. The UI has labels only: no slogans, descriptions or encouragement. Only Crovious jokes, in his box on the front page, the Library (`mascot.rs`). Default theme is black. The crow is called Crovious and appears only there.
- Never capture or download protected streams (Spotify, YouTube).
- Never change the user's music files.
- Log every step in `docs/LOG.md`: what, why, result, and anything that failed or was not tested. Same commit as the change. No personal details; the repository is public.
- One change per commit. Title says what changed for the user or the code; body says why, and how it was checked.

## Map
- `crates/corvio-core`: no UI. `audio/` engine, decode, mic; `dsp/`; `lyrics/`; `practice/` session (state machine), coach (ticks, notes, timing), score, harmony (key, second voice), take (sing-along: melody, live pitch, line scores, mix); `library.rs` scan and search; `par.rs` shares work among cores; `store.rs` SQLite.
- `crates/corvio-app`: `app.rs` (state, library, words, review; long: grep for `fn`), `app/shell.rs` (top bar, Back, the small bar), `app/wall.rs` (front page: covers, filters, Crovious), `hud.rs` (knobs, faders, displays, leaning covers), `app/sing.rs` (singing logic), `app/screen.rs` (what Karaoke and Learn draw), `app/recall.rs` (hidden words), `app/warm.rs` (warm-up; the exercises are in core `practice/routine.rs`), `app/vocabulary.rs` (singing words, from `assets/words.txt`), `app/dub.rs` (own words), `app/voices.rs` (several recordings and their mix), `app/keep.rs` (recordings on the disk), `app/deck.rs` (Player screen), `app/along.rs` (Karaoke screen), `app/player.rs` (lyrics, queue, equaliser, play buttons, full screen), `app/library.rs` (library views, playlists), `app/panes.rs` (small windows; `snap.rs` for how they stick), `shared.rs` (one app, several windows), `app/options.rs` (settings screen), `settings.rs` (every setting: add one there and in `fields()`), `theme.rs` (colours, theme files), `controls.rs` (`Key` buttons, `section` panels), `fonts.rs`, `playing.rs` (queue, next song, media keys, on its own thread), `practice.rs` (session to devices), `widgets.rs` (lanes, waveform, lists), `mascot.rs`, `scene.rs` (what moves behind the notes, by song position), `install.rs` (Start menu), `one.rs` (a second start brings the first forward).

## Commands
- Test the core (seconds once built): `cargo test --offline -p corvio-core 2>&1 | grep -E "^error|panicked|test result"`
- Build the app: `cargo build --offline`. A release build takes over 10 minutes from scratch; use it only for the user's copy.
- Word timing accuracy: `cargo run --offline -q -p corvio-core --example word_check -- "demo/Corvio Demo - Line by Line.wav"`
- The same on 79 real songs (30 s the first time, then 10 s; needs `python tools/get_jamendo.py` once; `--fresh` after changing `words::listen`, `--each` per song, `--old` for the old guess, `try=gap:1,gap:2` to compare settings, `--search=50` to tune without English): `cargo run --offline -q -p corvio-core --example word_check -- bench/jamendo`
- Who passes the Timing exercise (17 s, made-up singers on the real word times of the 79 songs): `cargo run --offline -q -p corvio-core --example timing_check -- bench/jamendo`
- After changing `decode.rs`, compare with decoding in one go: `CORVIO_SONGS=folder cargo test --offline -p corvio-core pieces_join -- --ignored --nocapture`. How long songs take to open: the same with `-p corvio-app time_opening`
- Icon: `python tools/make_icon.py`. After changing dependencies: `python tools/licences.py crates/corvio-app/assets/licences.txt` (it is built into the program). New pictures go in `docs/CREDITS.md`, and only with a licence that allows it
- Without a window: `cargo run --offline -q -p corvio-core --example coach_check -- "demo/Corvio Demo - Line by Line.wav"`
- Crovious's source shapes, joints and poses: `art/crovious`. `python tools/make_crovious.py` draws `perch.svg` into `crates/corvio-app/assets/crovious.png`, with maps so that `mascot.rs` can colour him by theme.
- Pictures of every screen in Black and Dusk (100 s): `python tools/tour.py folder-of-songs`; `THEMES=black PARTS=sing` for some.
- Harmony parts on real songs (1 min for 30): `cargo run --offline -q -p corvio-core --example harmony_check -- bench/jamendo 30`
- Look at any screen without opening a window (3 s once built; steps are listed in `look.rs`; pictures go to `target/look`): `CORVIO_STEPS="click:Library;shot:lib" cargo test --offline -p corvio-app look::look -- --ignored --nocapture`. Prefer this: windows get in the user's way. Real windows without showing them, also to measure processor use: `python tools/hidden_desktop.py target/debug/corvio.exe song.wav -- wait:1 key:Corvio,32 cost:5`. Visible ones, only when it must be:
- Test the GUI on a copy of the exe with a `CorvioData` folder beside it, so the user's library is untouched. Without that folder it opens the real one. A covered window does not repaint, so test one at a time.
- Run the app without devices: set `CORVIO_TEST_MIC` to a WAV; it becomes the microphone and playback is silent. `python demo/make_demo.py vocal.wav` writes a matching voice.
- `CORVIO_TEST_MIC` sings from wherever in the song a recording starts, so a full vocal passes every line. Do not kill a cargo command with a short `timeout`: it leaves broken build files (`cargo clean -p corvio-core` repairs that).
- Colours come from `th()` only, never written into a screen. `th().song` is the song, `th().you` is the singer. `th().simple` themes (Dusk) have chunky buttons and put rarely used controls away; check both kinds after changing a screen.
- Audio devices may be unavailable in agent sessions. Say so; don't claim live audio was tested.
