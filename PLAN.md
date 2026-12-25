# Corvio plan

Phases run one after another. A phase is finished when its check passes. Design and evidence: [docs/DESIGN.md](docs/DESIGN.md). What was done and why: [docs/LOG.md](docs/LOG.md). Older research: [ROADMAP.md](ROADMAP.md) (R4 = section 4).

## Phase 0: Alpha
- [x] Rename, library, coach, karaoke with live pitch, takes, demo song
- [x] Public repository and first alpha
- [x] Test with a real person: works, design rejected, word timing off

## Phase 1: Look (design 1, 2, 3, 7)

### 1.1 Black theme
- [x] Theme values in one place; Black by default; Lavender, Dusk and Cream as options
- [x] Panels with title bar, edge and sunken body
- [x] One type scale and spacing scale on every screen
### 1.2 Buttons
- [x] Centre labels by capital height
- [x] Top bar: one size, one gap, menus first, then screens
- [x] Two heights, bevel, pressed state, lamp on switches
- [x] Drawn symbols for playback
### 1.3 Words and crow
- [x] Remove descriptions, slogans and encouragement everywhere
- [x] Rename the crow Crovious; remove him from all screens but the start
- [x] Start screen: his face top right with a text box that stays closed once closed
- [x] Record logo as window, taskbar and file icon
- [x] A setting to remove him
### 1.4 Song header
- [x] Read cover art from tags and folder, in the background
- [x] Header with cover, blurred backdrop, title, artist, file details
- [x] Lyrics panel under it, with the current line marked
### 1.5 Settings
- [x] Every colour, corners, bevel, fonts, text sizes, spacing
- [x] Start screen, playback, singing, lyrics, library, frame rates
- [x] Themes as text files that can be shared
- [x] Dusk rebuilt as the simple, playful theme
- [x] Crovious coloured by every theme
- [x] Picture themes: End credits, Tokyo night, or the user's own picture
- [x] Scenes that move behind the notes with the song
- [x] Feedback forms on GitHub, opened from the app
- [x] Add to the Start menu from inside the app
- [x] Choose shortcut keys

**Check:** screenshots of every screen beside the first version; every label centred to within 1 px.

## Phase 2: Words in time (design 5)

### 2.1 Clock
- [x] Report the position being heard: subtract unplayed audio and output delay
- [x] A headphone delay setting
- [x] Find that delay by tapping along to a click
### 2.2 Measuring
- [x] `word_check`: compare guesses with known word times
- [x] Benchmark on 79 JamendoLyrics songs: typical error 0.23 s, held words 0.61 s
### 2.3 Word finder
- [x] Learn how each letter sounds from the song itself; place all words of a line together
- [x] Spelling rules for English, French, German, Spanish; letters alone for the rest
- [x] Cope with inexact line times
- [x] Repeated words learn a sound of their own
- [ ] Dense band recordings, where the finder still settles on wrong answers (80% of all words within 0.3 s; the aim is 85%)
- [x] Confidence per word
### 2.4 Held words
- [x] Find when the voice lets go of a word
- [ ] Letting go within 0.10 s (now 0.23 s)
- [x] Highlight sweeps for as long as the word is held
- [x] Long and multi-note words drawn as connected bars; gaps shown
### 2.5 Corrections
- [x] Drag a word's start or end; tap words at half speed; save both

**Check:** typical error 0.10 s or less and 85% of words within 0.3 s on the benchmark, not only on the demo.

## Phase 3: Learn (design 6)
- [x] Separate Timing and Tune exercises; remove the one-note step
- [x] Timing scores word start and length
- [x] Auto-next after a pass, with a switch
- [x] Slow down after three misses, speed up after a pass
- [x] Two lamps per line; song progress from them
- [x] Karaoke as its own mode; retake one line and join it to the rest
- [x] Choose microphone and headphones in the app

**Check:** learn a whole verse without touching the mouse.

## Phase 4: Separate windows (design 4)
### 4.1 Prototype
- [x] Two borderless windows that move, snap and roll up; measure processor use
- [x] Decide: real windows, each redrawing only when its own content moves
### 4.2 Split
- [x] Shared core: one library, engine and song state for all windows
- [x] Start screen opening the Player, Karaoke or Learn (Band joins them in Phase 7)
- [x] Player, lyrics, queue and equaliser each in a small window; roll up with a double-click
- [x] Snapping to windows and screen edges; docked groups move together
- [x] Remember positions; bring back windows left on a missing screen
- [x] "Sing" in the Player opens the song there at the current position

**Check:** all windows open and playing use no more processor than the alpha did.

## Phase 5: Player (design 4, R4)
### 5.1 Playing
- [x] Open songs quickly: decode and listen on several cores
- [ ] Very long files (an hour takes 1.3 GB of memory): keep only a part in memory while just listening
- [x] Queue, next, previous, shuffle, repeat; media keys
- [x] Gapless, equal loudness, 10-band EQ, crossfade
- [x] Cut the silence that MP3 encoders add, so that MP3 albums have no gaps either; check that saved word times still fit
- [x] The same for AAC (M4A)
### 5.2 Browsing
- [x] Cover wall, artists, track list with sortable columns
- [x] Artist and album pages
- [x] Playlists with M3U import and export
### 5.3 Now playing
- [x] Cover page: large cover, track details, synced lyrics, waveform
- [x] Mini player: the player's small window
- [x] Full-screen lyrics
- [x] Read lyrics saved by foobar2000

**Check:** a week as the only music player.

## Phase 6: Words, harmony, dubbing
- [x] Words: fill the gap, finish the line (Recall in Learn)
- [x] Words: pronunciation: phonetic spelling from the dictionary; kana and Korean in Latin letters
- [ ] The same letters under the notes in Karaoke; readings for Kanji and Chinese
- [x] More lyrics sources, after checking terms: none found that allows it, so none added
- [ ] Send lyrics you timed yourself to LRCLIB, only when asked
- [x] Warm-up: vocal range finder that suggests a key; hold a note; scales
- [x] Harmony, in the core only: key, parts above and below, slips onto the lead, a score for each move, a hummed guide (`harmony.rs`, `take.rs`, `Command::Hum`)
- [x] Harmony on the Sing screen, in Karaoke: choose Lead, Above or Below; switch for the guide; show the lead faintly and the moves; then tick the next two
- [x] Harmony (R11): find the key, build a part a third above or below, sing it alone and then against the lead
- [x] Your voice as a line over the part's notes; score each note and each move from one note to the next (how clean the slide is, and whether it lands)
- [x] Dub: your own words with the song's times, sung in Karaoke; subtitles
- [x] Several voices of yours over one backing: name, mute, volume, delay, delete, one WAV
- [x] Keep the voices of a song when another is opened or Corvio is closed
- [x] Write the recording to the disk while singing, on a thread of its own: safe from a crash and a minimised window
- [x] List the voices taken away in the last 7 days, to put them back
- [x] Hear the earlier voices while recording a further one
- [x] Dub: correct a syllable count by hand
- [ ] Dub: video clips

## Phase 6b: The deck (design 10), before the rest of Phase 6

Asked for on 26 December 2026 after trying the build. An 80s hi-fi console with the clarity of a new one.

### 6b.1 Shell
- [x] Shared parts: knobs, faders, lit displays, level meters, covers that tilt towards the mouse
- [x] One flat top bar with lines between the names; Learn larger and in its own colour; no Start, no button that appears twice
- [x] Back returns to where you were: the same screen, place in the song and recording
- [x] The window shrinks to a small bar that stays on top
- [x] The picture in the header goes round from bars to wave to record, never to nothing
### 6b.2 Library as the front page
- [x] A wall of covers in different sizes, in sections, with a colour for each artist
- [x] Filters at the right
- [x] Crovious has a place among the covers
### 6b.3 Player
- [x] A deck: a record to turn by hand, display, equaliser, cue points and loop with names, tempo, key and volume in reach
- [x] A Learn button at the bottom right in a contrasting colour
### 6b.4 Karaoke
- [x] Its own screen: cover and controls at the left, lyrics over the rest; a second view with the notes
- [x] Click the waveform to go there, also while recording; Record begins there
### 6b.5 Other screens
- [x] Words: a starter set of singing words; review becomes part of it
- [x] Warm-up: larger controls; a guided routine and links to trusted voice material at the right
- [x] Settings: theme cards, knobs and switches
### 6b.6 Check
- [x] A critic looks at every screen; pictures at 1200 and 820 wide, in Black and Dusk
- [x] Opening a second copy brings the first one forward

## Phase 7: Band (design 8, R9)
- [ ] Rooms: one person opens a room, the others on the same Wi-Fi see it and join; no account
- [ ] Everyone picks a part: notes for the flute, notes for the violin, lyrics for the singer
- [ ] Parts from MusicXML and MIDI files, or the melody Corvio finds; written pitch for instruments that need it
- [ ] Get a working musician's answers to the open questions
- [ ] Sync protocol: leader, followers, drift correction; test on two PCs
- [ ] Phones and tablets join a room from their browser and show their part
- [ ] Setlist, count-in, click; a harmony part per person

## Lesson packs (design 9), after the Band
- [ ] Open file format: steps with notes, tabs, loops, target speed and what counts as passed; one folder per pack
- [ ] Play a pack in Learn: voice first, then piano, guitar, bass, drums, flute and violin
- [ ] Make and edit a pack inside Corvio, from a song or from nothing
- [ ] Public collection on GitHub, one folder per instrument; every change checked by a script and a person
- [ ] Browse, install and update packs in Corvio; free, no account; nothing is fetched until asked
- [ ] Rules for contributors: own work, public domain or open licence only; no recordings, lyrics or notes of protected songs
- [ ] First packs: one short course for each instrument
- [ ] Link to support a pack's maker. Selling packs: decide after 1.0

## Later: Crovious moving
- [x] His parts, drawn by the owner: `art/crovious`, with joints in `rig.json`
- [ ] Joints, poses and swaps for the parts

## Phase 8: Refactor and interface check (last)
- [ ] Split `app.rs` by window; remove dead code and duplicate drawing code
- [ ] Measure start time, memory and processor use; fix the worst
- [ ] Every button, menu and shortcut used once; keyboard and screen reader pass
- [ ] Every window at 100%, 150% and 200% scaling and at its smallest size
- [ ] Replace the demo's computer voice with a real singer's
- [ ] Signed installer; trademark search; website with a support link and the open problems from [CONTRIBUTING.md](CONTRIBUTING.md)
- [ ] Version 1.0

## After 1.0: Splitter
An optional add-on, off by default. It separates a song into voice, drums, bass and the rest, on this computer.
- [ ] Compare open models: quality, time per song without a graphics card, size, and whether the licence allows shipping them
- [ ] Switch in Settings; ask before downloading the model, and show its size
- [ ] Volume and mute for each part while playing; save parts as WAV; never change the song file
- [ ] Use the separated voice for cleaner karaoke, pitch and word times; measure each against the built-in way
- [ ] Edit parts: cut, fade and move pieces, if people ask for it

## The very end: phones
Only when everything above is done.
- [ ] Android app: the same core, with screens made for a phone
- [ ] iPhone app
- [ ] Keep only the final edition for download, and take the test versions away
