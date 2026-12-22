# Corvio design: research and direction

Written 22 December 2026 after the first alpha was used on real songs. Tasks are in [PLAN.md](../PLAN.md).

## 1. What the alpha got wrong

| Reported | Cause found | Direction |
|---|---|---|
| Feels soft; the black look was better | Blue-grey fills, big rounded shapes, wide empty space | Black theme by default; the current look stays as a theme called Dusk |
| Buttons look wonky | The interface font sits above the middle of its box, so every label rides a few pixels high. Heights also vary: 30, 36, 38, 40, 44 | Centre labels by the height of their capitals; one set of sizes |
| Song name and lyrics look cheap | Plain text on a flat panel, no picture | A song header built on the cover art |
| Text sounds like AI | Every control had a sentence explaining it | Labels only. No slogans or descriptions inside the app |
| The crow is everywhere | It was placed on every singing screen | Start screen only |
| Words don't match the singing | Two faults, measured in section 5 | Fix the clock, then the word finder |

## 2. Look

**Black, structured, compact.** The model is audio equipment and classic players: panels with clear edges, small type, many controls visible, nothing floating.

| Token | Value | Use |
|---|---|---|
| Case | `#1B1B1B` | Window |
| Panel | `#242424`, edge `#0E0E0E`, top light `#343434` | Every section has an edge |
| Well | `#0F0F0F` | Sunken areas: lists, waveform, pitch, displays |
| Text | `#DADADA`, second `#8E8E8E` | |
| Amber | `#FFAA3C` | The song; lit controls |
| Teal | `#4FD1B5` | The singer only |

- Type: one interface family at 12, 13 and 15 px, plus 20 for titles. Numbers use fixed-width figures so times don't jitter.
- Spacing: multiples of 4. Control heights: 24 and 32. Corners: 2 to 3 px.
- Sections: a titled bar, an edge and a sunken body, as in the first version, with panels that line up on a grid.
- Dividers can be dragged, and sizes are remembered.

**Buttons that feel pressed.** A light top edge and dark bottom edge at rest. On press the light flips, the face darkens and the label moves down 1 px, at once, with no fade. Switches that stay on stay pressed in and light up amber. Playback buttons use drawn symbols; words are kept for actions a symbol can't explain.

**Themes.** Black (default), Dusk (the alpha's look), and later Light and user themes. A theme is one small text file of colours, corner size and font. Skins with pictures come after that.

**Words in the app.** Name the thing or the action. No descriptions under buttons, no encouragement, no jokes. Full sentences only for errors, and there they say what to do.

## 3. Crovious

The crow is called **Crovious**. He appears on the start screen only: face at the top right, with a text box beside him, in the manner of Clippy.

- First start: `I'm Crovious. Open a song or drop one here.` and a close button.
- Closing the box closes it for good. Clicking his face opens it again.
- He never interrupts, never pops up while music plays and is not on any other screen.
- Only his head is needed now, so the first artwork is: head, upper beak, lower beak, record eye, eyelid. See [CROW_PARTS.md](CROW_PARTS.md).

## 4. Separate windows

Three programs in one, each opening in its own window and sharing one library and one sound engine.

```
START                                   PLAYER
+--------------------------[face]-+     +--------------------------------+
| Open file   Recent        "I'm  |     | cover | Title                  |
|                        Crovious"|     |       | Artist, album          |
| [ Player ] [ Learn ] [ Band ]   |     |       | [waveform............] |
+---------------------------------+     | |< > || >|   0:42/3:49   vol  |
                                        +--------------------------------+
LEARN                                   PLAYLIST          LYRICS
+---------------------------------+     +--------------+ +---------------+
| header over cover art           |     | 1 Matilda    | | current line  |
| [Karaoke] [Timing] [Tune]       |     | 2 ...        | | next line     |
| pitch / word track              |     +--------------+ +---------------+
| lyrics            | results     |
+---------------------------------+
```

- **Player**: main, playlist, library, lyrics and equaliser. Each opens, closes and snaps to the others. Double-click a title bar to roll it up.
- **Learn**: karaoke and line practice.
- **Band**: several devices on one song.
- "Open in Learn" in the Player carries the song and position across.

**What the research says**
- Winamp's lesson is snapping: three windows are only pleasant if they [dock to each other and to the screen edge](https://jordaneldredge.com/a-tour-of-winamp2-js-features/), usually at [about 10 pixels](https://static.codeproject.com/Articles/578/Nullsoft-Winamp-Plug-in-With-Bitmapped-UI-Docking). Rolling a window up must move the ones docked below it; even Webamp left that out.
- egui, the toolkit in use, can open real system windows. Its [deferred windows](https://docs.rs/egui/latest/egui/viewport/index.html) redraw by themselves; the simpler kind redraws every window whenever one changes.
- Corvio's own measurement: showing one frame costs far more than drawing it on the test PC. Several windows redrawing at 60 a second would be expensive, so each window must redraw only when its own content moves.
- egui does not provide snapping. It has to be written.

**So: prototype two snapping windows and measure them before moving any screen across.** If it is too heavy, the fallback is one window whose panels can be dragged, docked and rolled up.

**The Player's layout** follows the foobar2000 theme *eole*: a dark window with library tree, a wall of covers, track list, a large cover, lyrics and a slim control bar. It is a reference for arrangement; none of its code or images will be copied.

## 5. Matching words to the singing

### Measured now

**Fault 1: the clock runs early.** The position on screen is that of the next piece of audio to be prepared, up to 23 ms ahead, and the delay before the sound leaves the speakers is never subtracted. That delay is larger on Bluetooth. The sound library already [reports when each piece will be heard](https://docs.rs/cpal/0.15.2/cpal/struct.OutputStreamTimestamp.html); Corvio ignores it.

**Fault 2: word times are guessed badly.** Most lyrics only time whole lines. Hiding the demo's real word times and comparing the guesses (`word_check`):

| | Now | Target |
|---|---|---|
| Typical error | 0.35 s | 0.10 s |
| Words within 0.3 s | 47% | 85% |
| Worst error | 1.9 s | 0.6 s |

Every large error is late. The likely reason is that the finder treats instruments playing after the last word as singing, and spreads the words over that longer time. That is one 17-word song, so it shows the fault but is too small to prove a fix.

For scale, published neural systems reach a [typical error of 0.04 s and an average of 0.22 s](https://staff.aist.go.jp/m.goto/PAPER/DAFX2025cheng.pdf) on real songs. No comparable result was found for methods without AI, so the target above is ours to prove.

### The new word finder (no AI)

1. **Find where the voice really stops.** Require a voice-like, centred, pitched sound, not just energy.
2. **Collect candidate starts**: bursts of consonant noise at 2 to 8 kHz, the voice starting after a gap, jumps in pitch, and changes in vowel colour.
3. **Place all words of the line together**, choosing the set of starts that best fits both the candidates and the expected length of each word. Today each word is placed in turn, so one mistake pushes every later word off.
4. **Use repeats.** A chorus sung three times gives three chances to agree.
5. **Say when unsure.** A low-confidence word is drawn dimmer, and is not used to judge the singer's timing.
6. **Let people fix it.** Drag a word, or tap along at half speed; the correction is saved.

### Drawn-out words

A word now has a start only; it "ends" when the next begins. It needs three times: **start, vowel, and the moment the voice stops**.

- The highlight sweeps across a word for as long as it is held, instead of jumping.
- On the track, a held word is a long bar. A stretched syllable that moves through several notes ("yo-o-ou") is one word over several connected bars.
- Silence after a held word is shown as a gap, so the singer sees when to let go.
- Timing practice scores the start and the release separately: `held 0.4 s short`.
- Lyrics files with word times mark starts only. Apple's lyric format gives each syllable a [start and an end](https://help.apple.com/itc/videoaudioassetguide/en.lproj/itcd7579a252.html), so Corvio should store both.

### Testing it properly

[JamendoLyrics](https://github.com/f90/jamendolyrics) has 80 songs in four languages with every word timed by hand. The code is MIT; each song has its own Creative Commons licence. Use it for measurement only and never ship the songs.

### An optional add-on, later

If the target isn't reached without AI, a small alignment model can be a download that is off by default. Licences decide which: [CavaAlign](https://huggingface.co/cava-reader/cavaalign-v1) is 16 MB but AGPL and tested on speech; [MMS](https://huggingface.co/tatsu020/mms-300m-fa-onnx) bans commercial use. [singscope-align](https://huggingface.co/shinjibass/singscope-align) derives from Apache-2.0 models but its accuracy on singing is unknown.

## 6. Learn

Two exercises, never mixed:

| | Timing | Tune |
|---|---|---|
| You | Say or sing each word at its moment | Sing the right notes |
| Judged on | Start and length of each word | Pitch, in any octave |
| Ignored | Pitch | Small timing errors |
| Track shows | Word bars on one level | Notes |

- Pass a line and it moves to the next by itself. **Auto-next** can be switched off.
- Missing a line three times slows it down; passing brings the speed back.
- A line is learned when both are passed. Each line shows two small lamps, Timing and Tune.
- The old "one note" step goes. **Karaoke** remains the full run, with recording.
- Harmony is a third lamp once a second part exists.

The research does not show that rhythm-first beats learning both together. Established methods such as [Kodály and Orff do teach them separately](https://mramusicplace.net/2022/02/02/why-teaching-pitches-is-so-difficult-and-what-to-do-about-it/). So both exercises are open from the start and neither locks the other.

## 7. Song header and cover art

- Sources, in order: picture inside the file, `cover` or `folder` image beside it, a letter tile in the album's own colour. No downloads by default.
- The header shows the cover at the left, with an enlarged, blurred and darkened copy behind title, artist, album and lyrics. The dark layer is fixed so text stays readable on any cover.
- Covers are decoded in the background, shrunk once and cached. The blur is made once per song.

## 8. Band

[Ableton Link](https://github.com/Ableton/link) keeps tempo and beat aligned across devices and is widely supported, but it is GPL or a paid licence, which does not fit an MIT app. It also shares beats, not a position in a recording. Corvio needs its own small protocol over the local network: one leader sends song, position and clock; followers correct their drift. Link support can be a separate add-on.
