# Corvio

*Everyone starts with a caw.*

Learn to sing the songs you already own. Play one, sing over it, watch your pitch against the tune, then practise the lines you missed.

![Recording along to the demo song](docs/screenshot.png)

It's a Windows app for your own audio files. It works offline and needs no AI. **It's an early alpha**, so expect rough edges.

## Get it

1. [Download Corvio.exe](https://github.com/pranavshantagiri/corvio/releases/latest/download/Corvio.exe) and open it. That's the whole program.
2. Press **Demo song**, then **Karaoke**, then the record button. Wear headphones. Orange is the tune, teal is you.
3. To keep it, choose **Settings > System > Start menu > Add**.

Windows will probably say the publisher is unknown, because I haven't paid for a certificate. Choose **More info**, then **Run anyway**, or build it yourself.

## What it does

- **Karaoke** with your pitch drawn live, a score for each line, and playback of your take.
- **Learn:** one line at a time. Miss it three times and it slows down, get it right and it speeds up.
- **Slow a line to half speed** without the voice going deep, or move the song up to six semitones either way.
- **Turn the singer down.** This works best when the voice is in the middle of the mix.
- **Lyrics** from the file, a `.lrc` beside it, or [LRCLIB](https://lrclib.net). Most only time whole lines, so Corvio finds each word itself: [how](docs/WORD_TIMING.md).
- **A proper music library** with search, and six themes you can change.

[Everything it does, and how each part works](docs/FEATURES.md)

![Black, Dusk, End credits and Tokyo night](docs/themes.jpg)

## Your music stays with you

Songs, recordings and scores never leave your computer. If a song has no lyrics, Corvio sends its title, artist, album and length to LRCLIB to look for them. You can turn that off in Settings > Lyrics.

## Known problems

- Removing the singer, and scoring, work less well on mono files and on voices with wide stereo effects.
- Japanese and Chinese lyrics aren't split into proper words yet.
- The word timing is an estimate. Notes only show where the melody was clear.

## Build it

You need [Rust](https://rustup.rs).

```powershell
cargo run --release -p corvio-app
```

The sound code is in `crates/corvio-core` and has no interface in it. `crates/corvio-app` is the window.

Want to help? [CONTRIBUTING.md](CONTRIBUTING.md) lists open problems, each with a number to beat. Plans are in the [roadmap](ROADMAP.md). Found a bug or made a theme? [Tell me](https://github.com/pranavshantagiri/corvio/issues/new/choose).

[MIT](LICENSE). Picture credits are [here](docs/CREDITS.md).
