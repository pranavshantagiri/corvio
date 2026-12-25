# Corvio

*Everyone starts with a caw.*

A music app for Windows that teaches you to sing the songs you own. Play a song, sing over it, watch your pitch against the tune, and practise the lines you missed. It works on your own audio files, offline, and needs no AI.

![Recording along to the demo song](docs/screenshot.png)

## Download

**This is an early alpha.** Expect rough edges and a changing design.

1. [Download Corvio.exe](https://github.com/pranavshantagiri/corvio/releases/latest/download/Corvio.exe) and open it. That is the whole program.
2. To keep it, choose **Settings > System > Start menu > Add**.
3. Press **Demo song**, then **Karaoke**, then the record button. Wear headphones.

Windows may warn that the publisher is unknown, because the program is not signed. Choose **More info**, then **Run anyway**, or build it yourself with the steps below.

**Privacy.** Your music, recordings and scores stay on your computer. If a song has no lyrics, Corvio sends its title, artist, album and length to [LRCLIB](https://lrclib.net) to look for them. You can turn that off in Settings > Lyrics.

## Build it yourself

You need [Rust](https://rustup.rs).

```powershell
cargo run --release -p corvio-app
```

Press **Demo song**, then **Karaoke**, then the record button. Wear headphones.
Orange is the song's tune; teal is your voice. To regenerate the demo, run `python demo/make_demo.py`.

Headless pipeline check (no GUI or audio device needed):

```powershell
cargo run --release -p corvio-core --example inspect -- "demo/Corvio Demo - Line by Line.wav"
```

## Features

| Feature | How it works |
|---|---|
| Music library | Add your folders; tags are read in the background and search works as you type (Ctrl+F) |
| Karaoke | Records you over the song, with the singer's voice on or off. Your pitch is drawn on the melody as you sing, in any octave. Afterwards: a score per line, playback with music or voice alone, and saving as WAV |
| Learn | Two exercises: Timing (say or sing each word at its moment and hold it as long as the song does) and Tune (the right notes, in any octave). A pass goes on to the next line; three misses slow the line down, a pass speeds it up again |
| Practise one line | **Start line** takes it from slow to full speed; **Loop at 50%** repeats it slowly |
| Settings | Every colour, fonts, sizes, corners, delays, scoring, frame rates. Six themes, three of them with a scene that moves as the song plays, or your own picture. A theme is a small text file you can share. The mascot can be removed |
| Slow down without pitch change | Streaming **WSOLA** time-stretch, written from scratch and allocation-free, running in the audio callback |
| Loop a line cleanly | Loop wrap goes through WSOLA's overlap-add, so it crossfades; 8 ms gain ramps on pause/play |
| Change key (transpose) | WSOLA stretch then resample, so pitch moves by up to 6 semitones each way while tempo stays put; scoring follows the new key |
| Singer's voice off | **Centre-channel cancellation** (L−R) with the low end restored through a 4th-order Butterworth low-pass |
| Shadowing loop | Pure **state machine**: listen at 100% → listen slow → your turn → score → climb or descend a speed ladder |
| Practice orders | Line by line, **backchaining** (last line first), chunks of 2 or 4 |
| "Wait for you" | Energy **VAD** with noise-floor calibration, hysteresis, a minimum-speech filter and end-of-speech hangover |
| Scoring | **YIN** pitch tracking → octave normalisation → **DTW** alignment (tempo doesn't matter) → melody and coverage scores, plus a pitch-contour plot |
| Synced lyrics | LRC parser/writer (word-level timing, offsets, several timestamps per line); **tap-to-sync** for plain text |
| Lyrics lookup | Automatic: library, then tags embedded in the file, then .lrc/.txt beside it, then the open **LRCLIB** API (title/artist/album/duration only; can be turned off). Uses the Windows certificate store, so it works behind antivirus HTTPS scanning. |
| Word timing | Most lyrics only time whole lines. Corvio learns how the singer's letters sound from the song itself and finds each word: typically 0.07 s off on 79 test songs, with no AI model. [How it works](docs/WORD_TIMING.md) |
| Lyric timing check | Lyrics timed for a different release (longer intro, remaster) are shifted to fit your file: a vocal-presence signal (voice band, centre-weighted) is slid against the lines, as subtitle tools ffsubsync and alass do for speech; it only acts when both halves of the song agree |
| Audio formats | Built in: MP3, MP2, FLAC, WAV, AIFF, CAF, Ogg Vorbis, AAC, M4A (AAC/ALAC), MKA. With FFmpeg installed, also Opus, WebM, WMA, WavPack, APE, AC3, DSD and anything else FFmpeg reads |
| Song identity | **Haitsma–Kalker acoustic fingerprint**: notes and progress follow the song across renames and re-encodes |
| Word meanings | Offline **Wiktionary** dictionary (kaikki.org JSONL dumps) |
| Notes | Meaning, translation, pronunciation and free-form notes per line or word |
| Memory | **SM-2** spaced repetition for sung lines (from your score) and for flashcards |
| Storage | One local SQLite file (`%APPDATA%\Corvio\corvio.db`). **Portable mode:** create a folder named `CorvioData` next to `corvio.exe` and everything is kept there instead |

## Architecture

```
crates/corvio-core   (library, no UI)
  audio/   decode (symphonia, FFmpeg fallback in external.rs), engine (cpal + lock-free rtrb queues), input (mic)
  dsp/     wsola, karaoke, vad, yin, dtw, fingerprint
  lyrics/  lrc, lrclib, auto (source order and matching), align (timing check)
  practice/ plan, session (state machine), score, coach (word ticks, notes, timing), take (sing-along)
  learn/   srs (SM-2), dictionary
  library.rs folder scan and search
  store.rs SQLite
crates/corvio-app    (egui desktop UI)
  app.rs, app/wall.rs (the front page), app/sing.rs (Karaoke and Learn), practice.rs (bridges the session to the engine, mic and VAD), widgets.rs, mascot.rs (the crow)
```

Real-time rules on the audio thread: no locks, no allocation, no frees. A
replaced song is sent back over a ring buffer and dropped on the UI thread.

## Known limits

- Turning the singer's voice off and the scoring reference rely on the vocal being centre-panned. They work less well on mono files and on vocals with wide stereo effects.
- Japanese and Chinese are tokenised per run of script; a proper word segmenter is still to come.
- Most lyrics time whole lines only, so the coach's word ticks are estimates. Notes are shown only where the melody was tracked clearly.

See [PLAN.md](PLAN.md) for the task list and [ROADMAP.md](ROADMAP.md) for test findings and future plans (companion mode for Spotify, player features, games, mobile).

![Black, Dusk, End credits and Tokyo night](docs/themes.jpg)

## Feedback

[Report a problem, suggest something or share a theme](https://github.com/pranavshantagiri/corvio/issues/new/choose). In the app: Settings > Feedback.

## Contribute

[CONTRIBUTING.md](CONTRIBUTING.md) lists open problems in sound, languages, interface and platforms, each with a number to beat or a clear finish.

## Licence

MIT. See [LICENSE](LICENSE). The licences of the libraries it uses are in Settings > System. Pictures: [credits](docs/CREDITS.md).
