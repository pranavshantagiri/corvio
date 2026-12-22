# Contributing to Corvio

Corvio is MIT licensed and early. Code, themes, spelling rules, testing and bug reports all help.

## Start

1. Install [Rust](https://rustup.rs) and run `cargo run -p corvio-app`.
2. Core tests take seconds: `cargo test -p corvio-core`.
3. Read [PLAN.md](PLAN.md) for the tasks and [docs/DESIGN.md](docs/DESIGN.md) for the reasons.

To test the app without touching your own library, copy the program somewhere and make a folder called `CorvioData` beside it. Without a microphone, set `CORVIO_TEST_MIC` to a WAV file; it becomes the microphone.

## Open problems

Each has a number to beat or a clear finish. Open an issue to say you're on it.

### Sound and algorithms (`crates/corvio-core`)

| Problem | Now | Goal | Where |
|---|---|---|---|
| Word timing on dense band recordings | 78% of words within 0.3 s | 85% | `lyrics/words.rs` |
| Hearing when a held word is let go | 0.23 s off | 0.10 s | `let_go` in `lyrics/words.rs` |
| Saying when a word time is unsure | nothing | a confidence per word | `lyrics/words.rs` |
| Taking the singer out without AI | mono songs and wide reverb fail | cleaner backing | `dsp/karaoke.rs` |
| Finding the melody under loud guitars | wrong notes in dense songs | a benchmark, then a better one | `practice/take.rs`, `dsp/yin.rs` |
| Finding the key and a harmony part | nothing | a part a third above or below | Phase 6 |
| Playing without loading the whole song | whole song in memory | streaming, gapless | `audio/decode.rs` |

Measure word timing with 79 real songs:

```
python tools/get_jamendo.py
cargo run -q -p corvio-core --example word_check -- bench/jamendo
```

The download is about 410 MB. Its songs are for measuring only and must never be committed. `--each` shows every song, and `try=gap:1,gap:3` compares settings. Tune on French, German and Spanish and judge on English, so a result isn't fitted to its own test. Put before and after in the pull request.

### Languages

`lyrics/sounds.rs` turns spelling into rough sounds. English, French, German and Spanish have rules. Portuguese, Italian, Hindi written in Latin letters, Dutch, Polish and others need a table of about 30 lines each and a list of common words. No programming beyond the table.

### Interface (`crates/corvio-app`)

- Themes: make one in Settings > Theme, save it, and send the file. Text must stay readable; a test checks the contrast of built-in ones.
- Choosing shortcut keys in Settings.
- Dragging a word's start and end.
- Keyboard and screen reader use. Try it and report what is missing.
- 150% and 200% scaling, and small windows.
- Moving Crovious: his shapes, joints and poses are ready in `art/crovious`.

### Platforms

Corvio is made on Windows. The libraries it uses also support macOS and Linux, but nobody has tried it there. A build that starts and plays the demo is a good first pull request.

### Without code

- Sing with it and report what felt late, wrong or confusing. Say which headphones: wireless ones add delay.
- Musicians, before Phase 7 (band) starts: what do you look at while playing together? Who should lead: a laptop, a phone, the drummer? What would each player need on their own screen?
- A real voice for the demo song.

## Rules

- No locks, allocation or frees on the audio thread. Heavy work off the interface thread.
- The core needs no AI. AI features may only be optional add-ons, off by default.
- Never change the user's music files. Never capture or download protected streams.
- Labels only in the interface: no slogans, tips or emojis. Crovious is the exception.
- Colours come from the theme, never written into a screen.
- One change per pull request. Say what changed, why, and how you checked it, including what you did not test. Add an entry to [docs/LOG.md](docs/LOG.md).
- Run `cargo fmt` and `cargo test` first.
