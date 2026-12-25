# Corvio design: research and direction

Written 22 December 2026 after the first alpha was used on real songs. Tasks are in [PLAN.md](../PLAN.md).

## 1. What the alpha got wrong

| Reported | Cause found | Direction |
|---|---|---|
| Feels soft; the black look was better | Blue-grey fills, big rounded shapes, wide empty space | Black theme by default; a rebuilt, simpler and more playful Dusk as the other choice |
| Buttons look wonky | The interface font sits 0.16 of its size above the middle of its line (3 px at the old tab size). The menu bar also cut the padding to 2 px and mixed two text sizes. Both fixed. Heights also vary: 30, 36, 38, 40, 44 | Centre labels by the height of their capitals; one set of sizes |
| Song name and lyrics look cheap | Plain text on a flat panel, no picture | A song header built on the cover art |
| Text sounds like AI | Every control had a sentence explaining it | Labels only. No slogans or descriptions inside the app |
| The crow is everywhere | It was placed on every singing screen | The front page only |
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

**Themes.** Black (default), Lavender, Cream, and Dusk: the simple one, with an evening sky, chunky buttons and fewer controls showing. Crovious is coloured by the theme. A theme is one small text file of colours, corner size and font. End credits and Tokyo night add a picture behind the window and a scene behind the notes. The user can replace the picture with their own, and use any scene with any theme. A scene is placed by the song's position alone, so it stops with the song and causes no extra repainting.

**Words in the app.** Name the thing or the action. No descriptions under buttons, no encouragement, no jokes. Full sentences only for errors, and there they say what to do.

### Logo

A black tile with a record in its lower left corner and a cream label, redrawn from the owner's reference sheet by `tools/make_icon.py`. The sheet's palette joins the theme: black `#0B0B0C`, cream `#ECE3DC`, grey `#9A9A9E`, lavender `#9A8FC4`. Controls that are on light up **cream**, so amber and teal keep one meaning each: the song and the singer. Crovious's eye is the same record.

### References

The owner's own players, from screenshots. Ideas are taken; code, images and skins are not.

| From | Take | Where |
|---|---|---|
| foobar2000 | Cover filling the top left, with Lyrics, Details, Equaliser tabs under it | Player, now playing |
| foobar2000 | Artist and genre columns that narrow the track list | Player, library |
| foobar2000 | Wall of covers with name and total time | Player, library |
| foobar2000 | Track list grouped by album: cover, title, year, genre and total, then tracks with format and bitrate | Player, list |
| foobar2000 | The album's cover, very faint, behind its list; accent taken from the cover | Song header, list |
| foobar2000 | Waveform along the bottom as the seek bar; small live spectrum in the toolbar | Every window |
| foobar2000 | Almost no empty space; thin splitters between panels | Everywhere |
| WACUP | Small separate windows, each with its own title bar and roll-up button | Phase 4 |
| WACUP | A sunken display with time, title, bitrate and spectrum together | Player, main window |
| WACUP | Raised round playback buttons that sink when pressed | Buttons |
| WACUP | Buttons with a small lamp showing which windows are open | Player, main window |
| WACUP | A large clock window | Learn: a large count-in and line timer |

## 3. Crovious

The crow is called **Crovious**. He appears on the front page only (since 26 December 2026: on the edge of the covers), with a text box beside him, in the manner of Clippy.

- First start: `I'm Crovious. Open a song or drop one here.` and a close button.
- Closing the box closes it for good. Clicking his face opens it again.
- He never interrupts, never pops up while music plays and is not on any other screen.
- He is a paper puppet: every moving part is a separate picture. His face (Set A) comes first, then his body (Set B). See [CROW_PARTS.md](CROW_PARTS.md).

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

**Measured** with `examples/windows.rs`, on a busy PC, so the numbers are rough: one moving window took 67 to 87% of a core; four windows with only one moving took 41 to 57% in the same minutes. Earlier, four windows all moving took up to 90%. **So: real windows, and only the one whose content moves redraws.**

**The Player's layout** follows the references in section 2.

## 5. Matching words to the singing

### Measured now

**Fault 1: the clock runs early.** The position on screen is that of the next piece of audio to be prepared, up to 23 ms ahead, and the delay before the sound leaves the speakers is never subtracted. That delay is larger on Bluetooth. The sound library already [reports when each piece will be heard](https://docs.rs/cpal/0.15.2/cpal/struct.OutputStreamTimestamp.html); Corvio ignores it.

**Fault 2: word times are guessed badly.** Most lyrics only time whole lines. `word_check` hides the real word times of 79 [JamendoLyrics](https://github.com/f90/jamendolyrics) songs and compares Corvio's guesses with them. The first word of each line is given by the lyrics, so it isn't counted.

| Guessed words | First alpha | Now | Target |
|---|---|---|---|
| Typical error (18,197 words) | 0.23 s | **0.07 s** | 0.10 s |
| Average error | 0.66 s | **0.27 s** | 0.30 s |
| Within 0.3 s | 58% | 78% | 85% |
| 9 in 10 are under | 1.29 s | 0.62 s | 0.50 s |
| Typical error of words held 1 s or longer | 0.61 s | **0.10 s** | 0.20 s |
| Typical error of letting those go | 0.56 s | 0.23 s | 0.10 s |
| English only, never used for tuning | 0.26 s | 0.13 s | 0.10 s |
| Lines off by up to 0.4 s | | 0.09 s | 0.10 s |

Bold means the target is met. The notes below explain the first alpha's errors.

- Errors lean late: 52% of words are more than 0.1 s late. The likely reason is that instruments playing after the last word count as singing, which spreads the words over too long a time.
- Held words are the weakest: 75% are late. They are 8% of all sung words, so they matter in most songs.
- The four languages score alike (0.21 to 0.26 s).
- The demo song scores far worse (1.25 s) because its lines are short and followed by long gaps. It is 13 words, so don't tune to it.

For scale, published neural systems reach a [typical error of 0.04 s and an average of 0.22 s](https://staff.aist.go.jp/m.goto/PAPER/DAFX2025cheng.pdf) on real songs. No comparable result was found for methods without AI, so the target above is ours to prove.

### The word finder (built, no AI)

Every song teaches the finder its own singer. Nothing is trained beforehand or downloaded.

1. **Listen.** 100 times a second, note the colour and loudness of what is in the middle of the stereo picture. A pitch that is also at the sides is mostly an instrument and is taken away.
2. **Spell.** Turn each word into rough sounds by its spelling.
3. **Guess, then learn.** Spread the words over each line by syllables. Average what the recording sounds like under each sound, over the whole song.
4. **Place again.** Find the likeliest way through each whole line, given those averages, with pauses allowed between words. Repeat steps 3 and 4 twelve times.
5. **Try several starts.** A bad first guess can settle into a wrong answer, so three singing speeds are tried and the one that explains the recording best is kept.
6. **Follow held words** until their sound drops.

This is a hidden Markov model fitted by Viterbi training, as speech research used before neural networks. It takes one or two seconds per song in the background. Code: `lyrics/words.rs`, `lyrics/sounds.rs`.

What was tried and dropped: taking away steady sound (worse, it eats held notes), and letting every word learn its own sound from the start (worse, it learns its own mistakes).

**Weak spots.** Loud, dense band recordings: about a quarter of the songs hold most of the error. Songs with few words, such as the demo, give it little to learn from.

### The first plan for it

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

`python tools/get_jamendo.py` fetches the songs (410 MB) into `bench/`, which git ignores. `word_check bench/jamendo` takes 15 seconds. The timings are MIT and each song has its own Creative Commons licence, so they are for measuring only and never ship.

Tune on the French, German and Spanish songs and judge on the English ones, so the result isn't fitted to its own test.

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

**Rooms.** One person opens a room and the others on the same Wi-Fi join it. Everyone sees the same moment of the same song, each with their own part: the flute its notes, the violin its notes, the singer the lyrics.

**About zero delay.** Nothing sent over a network arrives in no time, but it does not have to. Every device keeps the same clock and is told a little ahead what to do, so all of them act at the same moment. The aim is under 10 ms between screens on one Wi-Fi, which nobody can see. The players hear each other through the air, so their own sound is not sent at all. Playing together live from different houses is another matter: the internet takes 30 to 100 ms, and players notice 20 to 30.

## 9. Lesson packs

Paid services teach several instruments with courses, thousands of songs, notes and loops. Corvio can do the teaching part for free, if people can write the courses themselves.

- **A pack is a folder of plain files**: a list of steps, each with notes or tabs, a loop, a target speed and what counts as passed. Files can be compared and reviewed on GitHub like code.
- **One public collection**, a folder per instrument. A script checks the format; a person checks the content and its licence.
- **Songs stay with their owners.** A pack never holds a recording, lyrics or a transcription of a protected song. It may name a song and hold sections, loops, speeds and exercises, which Corvio applies to the copy the player already has. Original, public domain and openly licensed music may be included whole.
- **No program code in a pack**, only data, so installing one is safe.
- **Selling** needs payments, accounts, refunds, tax and checking what is uploaded. Not before 1.0; a link to support the maker comes first.

## 10. The deck

What the first users said on 26 December 2026: the front page is dull, Player has nothing going for it, Karaoke looks the same as Player, and the same buttons appear two and three times. The answer is one idea carried through: **Corvio is a hi-fi deck of the 1980s, as clear as a new one.**

- **Parts you want to touch.** Knobs in a ring of lamps, faders, a record to turn by hand, covers that lean towards the mouse. Each moves only when touched, so a still screen costs nothing.
- **Every control once.** The top bar says where you are. A screen never repeats it.
- **Every control says what it does.** "Cue 1" and "Loop in", not "1" and "A".
- **Colour has meaning.** Orange is the song, teal is your voice and Karaoke, violet is Learn. Artists have colours of their own on the wall.

| Screen | What it is for | What fills it |
|---|---|---|
| Library | Choose | Covers in different sizes, filters at the right |
| Player | Listen and play with the song | The record, display, equaliser, cue points, knobs |
| Karaoke | Sing | Lyrics, very large; or the notes |
| Learn | One line at a time | The track of words or notes |
| Warm-up | Before singing | A routine to follow |

Leaving a screen loses nothing: one button goes back to the same second. The window can shrink to a bar 46 high.

Ideas came from the foobar2000 skin Eole and from Winamp; no files or pictures were taken from either.

### The warm-up routine

Eight exercises in about six minutes: breath, hum, lip trill, siren, five notes down, wide steps, long notes, cool-down. The code is `practice/routine.rs`. A small study with nine singers found [5 or 10 minutes enough](https://news.med.miami.edu/miller-school-researchers-study-ideal-vocal-warm-up-time-for-singers/), with nothing gained by 15.

| Exercise | From |
|---|---|
| Breath, five notes down, wide steps, long notes | [Monroe Community College](https://courses.lumenlearning.com/atd-monroecc-voiceclass/chapter/basics-of-singing-2-warmups-and-practice-technique/) (CC BY 4.0) |
| Hum | [Cambridge University Hospitals](https://cuh.nhs.uk/patient-information/humming-exercises), [NHS Fife](https://www.nhsfife.org/media/35667/voice-warm-up-exercises-written.pdf) |
| Lip trill | [Hull University Teaching Hospitals](https://www.hey.nhs.uk/patient-leaflet/lip-trills/) |
| Siren | [NHS Fife](https://www.nhsfife.org/media/35667/voice-warm-up-exercises-written.pdf) |
| Cool-down | [St. Olaf College](https://wp.stolaf.edu/musician-health/warming-up-the-voice/) |

The tempo, the starting note and how far each exercise climbs are Corvio's own choice: no source gives a complete timed routine. The hospital pages are written for patients, so they are linked as reading; they do not endorse this routine. A singing teacher has not checked it yet.

Nothing goes above the highest note of the singer's range, and rounds that would are left out.
