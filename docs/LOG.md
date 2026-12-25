# Corvio log

What was done, why, and what came of it. Newest first. Tasks are in [PLAN.md](../PLAN.md).

## 26 December 2026

### What the critic found on the new screens

A subagent looked at 40 pictures and named 12 faults. What changed:

- **Learn:** one large violet key, "Start line 1", in the middle below the waveform, where Karaoke has its microphone. Timing, Tune and Recall are in the bar above the line; everything else is behind "Options". Knobs instead of sliders. The words of a line show at once, before its notes are worked out.
- **Karaoke:** the round key says "Record" and which voice it replaces. The notes have the whole height, since the line was shown three times.
- **Recordings** in the Library lists the voices that were kept, by song. It said "Empty" although there were some.
- **Warm-up:** the note is named in the octave it is drawn in. During the routine nothing else is on offer, and "Notes hit" is in the display.
- **Crovious** has a place of his own among the covers, another one at each start, and no longer hides their names. He jumps when clicked instead of moving to another cover.
- **Knobs** always have a lamp lit, and Volume is lit from nothing up to where it stands.
- **Dusk:** Learn is violet; it was as pink as Stop.
- **Words:** "Sing it" and "Save subtitles" stand with the text, not among the pages. Review is there once and tells how many are due.
- At 820 wide the filters no longer cover the Library, and nothing is cut off in Warm-up and Learn.

**Not changed:** the large Learn key in Player stays beside the one in the top bar, because it was asked for.

**Checked:** pictures of all screens in Black and Dusk, at 1200 and 820 wide; app tests.

**Left:** at 820 wide the last lyric line in Player is cut in half.

### Tests of the app are ready sooner

**What:** while developing, the interface is compiled with less optimisation and only line numbers for debugging. The core keeps the full level, since sound needs it.

**Why:** a change to one screen took 4 to 10 minutes to try on a busy computer.

**Failed once:** after all 40 tests had passed, the test program did not end. Its threads kept running inside Windows and even a forced stop did not remove it. Seven more runs of single tests ended normally, the new code for a second start among them. The cause is not known; Corvio itself has not done this.

### Starting Corvio again brings it forward

**What:** a second start shows the window that is already open, opens the song it was given there, and ends. A copy with its own `CorvioData` folder still runs beside it.

**Why:** Phase 6b.6. A slow start made people click again, and then several copies opened and shared one library.

**How:** `one.rs`. The first copy holds a named Windows event for its data folder and a thread sleeps until somebody rings it. Windows removes the event with the program, so a crash leaves nothing behind. No new package, no network port.

**Checked:** a test with two folders: a start before the first one listens is not lost, and the song arrives with its full path. In a real window on a hidden desktop: the minimised window came back and opened the song, and the second program ended, twice out of twice.

### Settings: theme pictures, switches and rows of lamps

**What:** each theme is shown as a small picture of itself. On and off are switches that slide over, numbers are rows of lamps to drag along.

**Why:** Phase 6b.5.

**Checked:** pictures in Black and Dusk, app tests.

### Words: singing words, and review beside them

**What:** Words has a page with 52 words singers meet, from "Chest voice" to "Coda". A click turns a card over to its meaning; the plus adds it to Review. "Add all" adds the rest. The page opens by itself when no song is open. Review tells how many cards are due.

**Why:** Phase 6b.5. Words was empty without a song, and nobody could see what Review was for.

**How:** `app/vocabulary.rs` and `assets/words.txt`, one line per word, so that anybody can add some. The meanings were written for Corvio.

**Checked:** a test that adds all words and finds them in Review; pictures.

### Warm-up: a routine to follow

**What:** at the right, eight exercises of about six minutes together. "Start routine" goes through them; a click on one starts there. It shows what to sing on and how, counts breaths with lamps, plays the notes and draws them with your voice. "Read more" links to seven pages of voice clinics and music schools. The buttons are larger.

**Why:** Phase 6b.5.

**How:** the exercises are in `practice/routine.rs`, their sources in docs/DESIGN.md, section 10. They begin a little above the lowest note found by "Find range" and never go above the highest. Without a microphone the routine still runs.

**Checked:** tests that the whole takes 5.5 to 6.3 minutes and stays within large and small voices. Pictures of the breath and of the falling notes.

**Not tested:** by a singer or a teacher. By ear.

### Karaoke is a screen of its own

**What:** the cover, title, time and three knobs (speed, key, volume) stand at the left and the lyrics fill the rest. The line being sung fills word by word, the next ones wait below it, and lamps count down to the next word after a pause. "Notes" swaps the words for the melody, with the lyrics at the right.

One large microphone button records from where the song is, not from the beginning. A click in the waveform goes there at any time: while recording, what was sung is kept and recording goes on from there. Space plays and pauses, R records. Going to Karaoke no longer stops the song.

**Why:** Phase 6b.4. Karaoke looked the same as Player, and the waveform did nothing while recording.

**How:** `app/along.rs`. Recording from the middle uses what "From line N" did, which this replaces.

**Checked:** pictures of the words, a recording, a take and the notes, at 1200 and 820 wide, in Black and Dusk, with a made-up voice. App tests (38). The test of the queue ran out of time twice while other programs used the whole processor and passed alone, so it now waits longer.

**Not tested:** by ear, with a real microphone. The click into the waveform during a recording has no test yet.

### Player is a deck

**What:** a record that turns by hand, with an arm that shows how far the song has come and can be moved to go elsewhere. A click on the record plays or pauses. Beside it a lit display with the cover, time, sound and lyrics, and the queue. Below: play buttons, cue points, loop, ten faders, three knobs, level lamps for left and right, and Learn at the bottom right.

The buttons 1 to 8, A and B now say what they do. "Cue 1" keeps the present moment and then shows its time; a click goes back to it. "Loop in" and "Loop out" are the ends of a part that repeats.

**Why:** Phase 6b.3. Nobody could tell what 1 to 8, A and B were for, and Player had little to offer.

**How:** `app/deck.rs`, with knobs, faders and displays from `hud.rs`: drag, wheel, arrow keys, Shift for small steps, double-click to reset. The part of the waveform that was played now has the colour of the song in Black too.

**Checked:** pictures at 820, 1200 and 1600 wide in Black and Dusk. App tests (38).

**Not tested:** turning the knobs and the arm by a real hand. Player now draws as often as Karaoke, since the record turns; what that costs has not been measured.

### Library as the front page, one top bar, Back, a small bar

**What:** Corvio opens on a wall of covers in different sizes. Each artist with several albums has a coloured block before them; the rest stand under "More". The wall can be grouped by artist, genre or decade, and a panel at the right filters by genre, decade and format. Covers lean towards the mouse. Crovious sits on their edges and hops when clicked or when his cover goes out of sight.

The top bar is flat, with lines between the names. Learn is larger and has its own colour, Karaoke has a microphone. Start is gone, and so are the second set of Listen, Karaoke and Learn buttons below. Recordings are a view of the library, Review is a page of Words, and the File and Lyrics menus are behind one sign at the left.

"Back to Karaoke" (or Learn) appears after leaving for another screen, with the place in the song. It goes on recording from there if a recording was going on. The sign beside Settings turns the window into a bar 46 high that stays on top. A click on the header picture goes from bars to wave to record and round again, never to nothing.

**Why:** Phase 6b.1 and 6b.2, asked for after trying the build.

**How:** `hud.rs` holds the shared parts, `app/shell.rs` the bar and the way back, `app/wall.rs` the wall. The tiles are laid out once for each width and choice of songs, not in every frame, and only those in sight are drawn. Covers are kept at 256 pixels instead of 200 (at most 240 of them, 63 MB of graphics memory instead of 38). Songs without an album get a cover for each artist, or they would be missing.

**Checked:** pictures in Black and Dusk with 34 made-up songs. Tests: the wall has no holes at 2 to 8 columns, and leaving Karaoke for the warm-up and coming back returns to the same second. Core tests (120), app tests (38).

**Not tested:** the small bar in a real window. A very large library. Going on with a recording after Back, by ear.

### Genre and year from the files

**What:** the library knows each song's genre and year. Every file is read once more after this update to fill them in.

**Why:** the filters and groups of the new front page need them.

**How:** the first of several genres counts, and the numbers old MP3 files hold ("17") become names ("Rock"). The first release counts before the date of a later edition.

**Checked:** a test with written-out examples; 34 made-up FLAC and MP3 files.

## 24 December 2026

### M4A files start on time

**What:** the silence that AAC encoders add at both ends of an M4A file is left out, as it is for MP3. Lyrics saved for such a song move along, once.

**Why:** Phase 5.1. The file was 1024 samples (23 ms) late, and albums had small gaps.

**How:** the amount is noted in the file, either in its edit list or in the note iTunes writes. Symphonia reads neither, so `audio/mp4.rs` does. More than 0.2 s is taken for somebody's edit and left alone, as is a list that joins several pieces.

**Checked:** two files made with FFmpeg, one with the description at the end and one at the start: 132,300 samples as in the original, and a click where it was, to the sample. Tests for both notes, for damaged files, and for what is left alone. Core tests (119), app tests (37).

**Not tested:** a file bought from iTunes; its note was only tried with a made-up file. HE-AAC. A real album by ear.

### Words: how they are said

**What:** on the Words screen, Japanese kana and Korean are also written in Latin letters, under the line and for the chosen word. With a Wiktionary dictionary loaded, the chosen word shows its phonetic spelling. Japanese letters now stand level with Latin ones.

**Why:** to sing in a language whose letters you cannot read.

**How:** by rule (`lyrics/roman.rs`), close to what is sung: Korean consonants change as they do in speech ("dongnimmun", "gachi"). No AI and no download. The phonetic spelling comes from the same file as the meanings. The Japanese font is a collection file, which the code that centres letters could not read.

**Limits:** Kanji and Chinese stay as they are, as they need a dictionary of readings. The Japanese particle "ha" is written "ha", though it is said "wa".

**Checked:** 25 examples of words and phrases, the dictionary file, and the screen. Core tests (117), app tests (37), a picture in Black.

**Not tested:** by someone who speaks Japanese or Korean; a whole Wiktionary file.

### More lyrics sources: none added

**Decision:** LRCLIB stays the only online source, beside the lyrics in the song file, files next to it and those of foobar2000.

**Why:** a source was to be added only after checking its terms. A search found no other whose terms clearly allow a free program to use it. Musixmatch sells full and timed lyrics under a licence, and the free programs for it go around that. The programs that use NetEase and Deezer do so without an official way in; no terms that allow it were found. lyrics.ovh: no terms found.

**Not done:** the services were not asked, and their own pages of terms were not read one by one. Sending lyrics you timed yourself to LRCLIB is possible (its interface has a way to publish) and would help everyone; it is on the list.

### Dub: correct a syllable count by hand

**What:** the count beside each line is a key. It opens the words of the line, yours and the song's, each with its number of syllables. A click gives a word one more, a right click one less. The words are timed by the corrected numbers.

**Why:** the count is a guess from the spelling, and singers stretch or swallow syllables ("fire", "every").

**How:** a correction belongs to the word, not the line. It is kept per language, so it holds in every song and stays when the lyrics change. Set back to the guess, it is forgotten.

**Checked:** tests for counting, timing, saving, and the keys on the screen. Pictures in Black and Dusk.

**Failed on the way:** a test expected "fire" to be guessed as two; it is guessed as one.

**Not tested:** right click on the screen; languages other than English.

### Recordings: safe when saving fails, and never twice

**What was possible, and now is not:**
- With a library that could not be opened, Corvio could not be closed at all. It now closes when there is nothing to lose, and asks otherwise. "Saving" offers a way out after 5 seconds.
- A voice whose saving had failed, and which was then deleted or retaken, was never written. It now goes to the disk and is listed under Removed.
- A crash just after saving brought the same recording back a second time. The file written while singing now has the same name as the voice, so one is known to be the other.
- If the kept voices came late, they took the place of what had just been recorded. They now go beside it, or under Removed when they do not fit.
- A song that got no number in the library is tried again, and the next song does not start by itself while there are voices that cannot be saved.
- A try that is not kept is deleted before Corvio closes. If the sound output hangs, the recording is judged by its own length.

**On the screen:** what Record replaces stands beside it. `Removed (1)` shows how many there are, and one changed by a retake is called "Voice 1 before line 3". Play stays in a small window when the voices are open. Only whole rows are shown.

**Left as it is:** every retake writes the whole voice again, about 11 MB a minute, and the old one is kept for 7 days. Deleting older ones sooner would save room at the cost of recordings.

**Checked:** core tests (115) and app tests (36), with new ones for a voice deleted while saving fails, a file left beside its saved voice, and closing without a library. Pictures in both themes and sizes.

**Not tested:** two Corvios at once, the keys of the closing question, a sound output that hangs.

### Hear the voices you have while recording a further one

**What:** while a voice is recorded, the others sound along with the song: all of them for a further voice, all but the one shown when that one or a line of it is sung again. Muted ones stay silent, and each keeps its volume. The song is turned down to the level it has in the mix.

**Why:** a second voice is sung to the first one, not to the song alone.

**How:** the voices are mixed beside the window and played by the engine on its own track, tied to the song's position. Stretching moves the song about by some milliseconds; the voices follow by going up to 0.2% faster or slower, which is not heard, and jump only when more than 30 ms off. They fade in and out in 8 ms. Nothing is locked, allocated or freed on the audio thread.

**Checked:** a test compares voices and song at speeds 0.5, 1 and 1.25 and after a jump: within 32 ms. Core tests (115), app tests (34).

**Not tested:** by ear. Without headphones the microphone records the other voices too.

### Put removed voices back; more room for the notes in a small window

**What:**
- The Take panel has a `Removed` key when voices of the song were taken away in the last 7 days: deleted, recorded over or changed by a retake. Each has a `Restore` key. One at another speed or key takes the place of the voices there, which then stand under Removed themselves.
- A recording cut off by a crash that was at another speed or key than the kept voices is listed there too. Before, nothing told of it.
- In a window less than 640 points high, the voice rows are behind the `Voices` key in both themes and take the place of the other keys. The Words panel goes when the notes would get less than 100 points; the words are on the notes as well. "Voice delay" stays in one piece.
- `Undo record` no longer brings back a voice at another speed or key among others that do not fit it.

**Why:** a replaced voice could not be reached once its song was closed, though its file was still kept. In a small window the rows left the notes 70 points.

**Checked:** core tests (114) and app tests (34): a voice deleted in one run comes back in the next through the keys; a cut-off one at another speed is listed. Pictures in Black and Dusk, normal and small.

**Failed on the way:** in Dusk the opened rows first pushed the notes out of a small window, and the song's key was drawn over the panel's title.

**Not tested:** restoring one at another speed on the screen; the list with many entries.

### Recordings survive a crash and a minimised window

**What:** the microphone is now taken in by a thread of its own (`audio/tape.rs`), which also writes the recording to a `.cut` file in the Voices folder about four times a second. When the finished voice is saved, that file is deleted. One that is still there when the song is opened was cut off by a crash: it comes back as a voice named "Cut off".

**Why:** until now a crash lost the whole recording. And the window took in the microphone, from a buffer of 60 seconds, so a longer recording with the window minimised could lose its end.

**Checked:** core tests (114) and app tests (34), with new ones for the thread, the file and finding it again. The real program on a hidden desktop, with a sound file as the microphone: ended without warning 10 s into a recording and started again, 9.9 s came back; minimised for 90 s while recording, all 93 s were kept.

**Failed on the way:** a test could not open a file it had just written, as another program held it for a moment (probably the virus scanner; not confirmed). Opening, renaming and deleting are now tried for half a second.

**Not tested:** a real microphone, a power cut, a full disk. A recording at another speed or key than the kept voices of the song stays in its file until those are gone, and nothing on the screen says so yet.

### Recordings: more ways to lose one, closed

**What was possible, and now is not:**
- Closing Corvio after a failed write lost the recording. Corvio now tries once more and, if it fails, stays open and asks. "Not saved" stands in the Take panel, with the reason, as long as it is true.
- Another song opening while you sang threw the recording away as too short. It is now kept up to where it had come. Record waits while a song is being opened.
- A song removed from the library left its recordings without an owner, and its number could go to another song. Removing now forgets the lyrics, notes, scores and own words, but the number stays taken. If the song comes back, so do its recordings.
- If the library could not be opened, recordings were silently not saved. It is now tried every 5 seconds.
- Record, pressed before the kept voices had been read, replaced one that had never been on the screen. It now adds a voice.
- With two Corvios open, a voice deleted in one came back through the other.

**Why:** a review that walked through every order of events.

**Checked:** by tests: a blocked folder is reported and saved later; voices of a removed song come back; deleting from two sides.

The real program was closed on a hidden desktop: with nothing recorded it ends; in the middle of a recording it ends and the 6.1 s are on the disk; with the folder blocked it stays open.

**Not tested:** the keys of the question on closing; another song opening while recording. A crash while singing still loses that recording. When the window is minimised for more than a minute while recording, the end may be missing: the microphone is read by the window.

### Karaoke: recordings are kept

**What:** the voices of a song are there again when it is opened in Karaoke, with their names, volumes and delays. They are saved as soon as you stop singing, and when another song begins or Corvio is closed, also in the middle of a recording. They are in the folder `Voices` beside the library.

**Why:** recordings were lost with the next song, which the queue could begin by itself.

**How:** a thread of its own writes each recording to a new file, under another name until it is complete and on the disk, and only then notes it in the library. A file is never written over: singing a line again makes a new one. What was taken away stays on the disk for 7 days. If writing fails, the recording stays in memory, Corvio says so and tries again every 5 seconds. A file that cannot be read keeps its place in the library. The sound is stored as 32-bit float, about 11 MB a minute. Voices are read only when Karaoke is opened, so listening costs nothing.

**Checked:** saving, deleting, renaming, closing and opening again on the screen; files that are cut short or not Corvio's; voices of a deleted song do not go to the next one.

**Not tested:** a full disk, a crash while writing, and long recordings. What is being sung is lost if Corvio crashes. There is no screen yet to bring back a voice deleted before the last start.

### Karaoke: sing on from a line, and undo further back

**What:**
- "From line 3" now keeps what you sang before that line, and replaces the rest up to where you stop. Before, it replaced the whole recording by a part.
- "Add voice" begins at the chosen line, and says so on the key.
- The last three recordings taken away can be brought back, and "Redo record" returns the newer one.
- While recording, the notes, the key and the sound delay follow the speed and key that are heard. With a further voice they could be those set for the song, which showed the wrong notes.

**Why:** found by a review of the several voices.

**Checked:** a recording that grows at both ends, undo and redo in tests, and three recordings in both themes. A further voice in another key than the song's was not tried on the screen.

### Player: the end of a song is counted, not guessed

**What:** the engine counts the songs that came to their own end. Only that starts the next song.

**Why:** the repair before this one judged by the position and the time since the last hand-over. Playing only the last line of a song could then skip to the next song, and a song opened paused could be skipped.

**Checked:** the queue tests five times in a row. Playing a last line on its own was not tried in a test.

### Karaoke: several voices of yours together

**What:** "Add voice" in the Take panel records a further voice, up to eight. With two or more there is a row for each: a name you can change, its score, Mute, volume and Delete. All are heard together over the backing and saved as one WAV. The voice chosen by its number is the one whose line, score and delay are shown. In Dusk the rows are behind "Voices".

Record sings the chosen voice again. The old one is only replaced once the new one is long enough to keep, and "Undo record" brings it back; "Undo delete" does the same for a deleted one.

**Why:** Phase 6, dubbing with several voices, and harmonies with yourself.

**How:** the backing at the speed and key of the recording is slow to make, so it is made once and kept. A new volume only adds the voices up again, on a thread of its own, one mix at a time. The audio thread was not changed. Voices heard together share the first one's speed and key. A mix that is too loud is turned down as a whole; before, its peaks were cut off.

**Checked:** voices that begin at different places are heard where they were sung, to within 3 samples at half speed; muting; adding, replacing, deleting and undoing; a voice deleted while listening keeps the place in the song; three voices recorded one after another with the made-up voice, in both themes.

**Known:** the voices are gone when another song is opened or Corvio is closed; that comes next. The earlier voices are not heard while recording.

**Not tested:** by ear, and with a real microphone.

### Dub: no word of yours is hidden or lost

**What:** words whose line is gone from the lyrics are listed under "Other lines" and can be edited. They are never put on an instrumental line. If saving fails, Corvio says so and tries again; if the saved words cannot be read, they are not written over. Without a library, replacing the lyrics no longer empties them.

Scales allow for a singer who follows the tone a little late, and for the 0.05 s the pitch finder lags. The word keys in Recall are centred.

**Why:** a second review found that the last repair kept such words but showed them nowhere.

**Checked:** by tests for moved lines and late singers, on the screen with a line that is gone, and with pictures of Recall in both themes. Failing to save or read was not tried out.

### Player: the queue could stop between songs

**What:** the next song now always starts. Before, playback could end for good when a song was over before the next one had been read, as with very short songs, a slow disk or a busy computer.

**Why:** a test of the queue failed twice. It looked like a slow computer, but it was right. There were two causes. The next song was handed to an engine that had already stopped, and nothing started it. And the engine told that a song had ended a moment before it told that it was not playing any more, which cancelled the wait for the next song.

**Checked:** a new test plays twelve songs of a quarter second and one long one. It stopped at song 1 and at song 9 before the change, and got through six times out of six after it. The whole suite passed four times in a row.

**Not tested:** by ear, on a real sound device.

### Recall, Warm-up and Dub: faults found by a review

**What was wrong, and now is not:**
- Dub: shorter lyrics cut your lines off, and added lines moved them to the wrong place. Your words now follow their lines; one whose line is gone goes to the next free place.
- Recall: Space after the last word started practice with the microphone. It now plays or stops the line, and is ignored just after the last word.
- Recall: a clicked word had to be only nearly right, and "where" passed for "there". Clicks must be exact, and a typed slip that is another word of the song is wrong. Words are judged at Space or Enter, not while typing.
- Recall: a repeated line could be read elsewhere in the list.
- Warm-up: the microphone stayed on when a shortcut led to another screen. One single note was saved as a whole range. A correction by hand was undone during a search. Mains hum could count as the lowest note. A song playing could be measured instead of you.
- Scales: touching a note for an instant was a hit, and the last note never counted. Now 40% of its length must be on pitch.
- The word box is as wide as it should be, and Auto-next is in the title bar in both themes.

**Why:** a second reader went through the code of the three new screens looking for faults.

**Checked:** tests for moved lines, near words, brief hits, hum, a known key, and Space after the last word; pictures in Black and Dusk.

**Not tested:** switching the microphone off through the shortcuts, and anything with a real voice.

### Tests: two clocks that ran apart

**What:** the windowless test tool now waits on the real clock and on egui's. `tools/tour.py` says so when a theme's run fails.

**Why:** the sorting test failed in 7 of 12 runs of the whole suite, but never alone. egui's clock moves 1/60 s per frame; on a busy computer fewer frames fit in the wait, so two single clicks counted as a double-click and opened the song. The app itself was right.

**Checked:** the whole suite eight times in a row without a failure.

**Not explained:** one run of the picture tool made no Black pictures and said nothing. It has not happened again; next time it will show an error.

### Dub: your own words to the song

**What:** the Words screen has a switch, Lyrics or Dub. Dub has a line to write in below each line of the song, with your syllables next to the song's: green when they match. Enter plays the line and goes to the next. "Sing it" opens Karaoke with your words and the singer turned off, if the song allows it; Dub in the Melody bar switches between the two texts. "Save subtitles" writes an SRT file next to the recordings.

**Why:** Phase 6, and the wish for a dubbing section.

**How the times are found:** every word of the song is cut into its syllables, and your syllables take those times one by one. With more or fewer, they are spread over the same stretch. Lines you leave empty keep the song's words.

**Checked:** times, pauses and subtitles by tests; writing, keeping and singing a line on the screen. The song's lyrics and files are not changed: your words are kept in Corvio's own library.

**Known:** syllables are counted from the spelling, by rules for English, French, German and Spanish and a rough guess elsewhere, and cannot be corrected by hand yet. If a song's lyrics are replaced by others with different lines, your words stay at their line numbers.

**Not tested:** the subtitle file in a video editor.

### Warm-up: your range, a key that fits, and scales

**What:** a screen opened from Start and from Karaoke. "Find range" listens: a note held for 0.8 s counts, a squeak or a slide does not. It shows how far a held note wanders in cents. Lowest and highest can be heard, corrected by hand and cleared. "Scales" plays five notes up and down, starting a semitone higher each time, within the range, and counts the notes you hit. When the range is known and another key would suit it better, Karaoke shows "Fits -2" beside Key; a click takes that key.

**Why:** Phase 6. A song in the wrong key is the usual reason that a line cannot be sung.

**How the key is found:** the share of the singing time inside the range, in the singer's best octave. Each semitone away from the original costs 1%, so a song that nearly fits stays as it is.

**Checked:** made-up voices with a slide, a squeak and a wobble; keys for ranges that need moving up, down and by an octave; the key offered and taken on the screen.

**Not tested:** with a real voice. The scales are heard through the speakers, so without headphones the microphone hears them too and may count them as yours. One range for everyone who uses the computer.

### Recall: fill in the hidden words

**What:** a third exercise in Learn. Words of the line are hidden: every third one, then the second half, then the whole line. Type the next word or click it among a few others; the line is played when it is complete. A line done without help or mistakes goes on to the harder kind, and after the whole line its Recall lamp lights. "Show word" gives one away. The lyrics list hides the line you are on. Capitals, accents and punctuation do not matter, and one slip in a word of five letters or more is forgiven.

**Why:** Phase 6, learning the words. It needs no microphone, and works for lyrics without times.

**Checked:** hiding, comparing and choosing words by tests, and one line filled in by clicks on the screen. Typing on the screen only by the same code, not by a test. The other lamps and a line's review dates do not change.

**Not done:** pronunciation. Languages written without spaces count as one word a line.

### A start screen, and a play strip on every screen

**What:** Start is a screen of its own. Choose where songs open (Player, Karaoke or Learn), then a file, a recent song or an album by its cover. Screens without a player have one row at the bottom to play, move and turn up the song. Learn gives the board the space its settings took, with words as large as fit. The Player has larger lyrics with the current line in colour, and the bars beside the buttons. The equaliser has a scale, values and four curves, and goes grey when off. The song list shows covers and marks the song that plays. Small windows show more of the notes.

**Why:** "Start window" was open in Phase 4.2, and two rounds of review of every screen in Black and Dusk by a second agent. It found lyrics you could not play while editing, settings larger than the exercise, and empty space.

**Fixed on the way:** Recent did not change while the start screen was open.

**Checked:** new tests for the start screen and the second voice; all screens in pictures, also at 820 by 560. `tools/tour.py` takes them all without a window, in under two minutes: in one program for each theme, since starting a program took up to half a minute on this computer.

**Not done:** columns to filter by artist and album; a volume for the guide.

### A second voice in Karaoke, and a voice line that stands out

**What:** the Melody bar has the song's key, Lead, Above and Below, and Guide, which hums the chosen part. The lead stays visible as outlines. The take shows a score for the moves between notes, with a dot at each: green if clean, red if not. Your voice is drawn with a dark rim, ends in a dot at the playhead, and a line from the dot to the note shows how far off it is. Each line gets its score as soon as it is over. While recording, a meter shows that the microphone hears you. The take needs one row instead of two.

**Why:** Phase 6, and a review of pictures of every screen by a second agent, which found the voice line to be the weakest thing on the board, though it is the point of it.

**Result:** the made-up singer from `make_demo.py` gets 87 for the notes and 75 for the moves of the demo's first line.

**Known:** a line's score while recording comes from the live pitch, and the final one from the whole recording, so they may differ a little. The guide has no volume of its own.

**Not tested:** with a real voice, a real microphone, or by ear.

### Harmony, the part without a screen

**What:** the core finds a song's key, writes a second voice about a third above or below the lead that fits the scale and the chord sounding at that moment, and can hum it along with the song. It notices when a singer slips onto the lead, and judges each move between two notes: clean, late, past the note, a slow slide, or never there. **Nothing of this is on the screen yet.**

**Why:** Phase 6.

**Result:** over 30 real songs the song itself plays the notes of these parts at 35% (above) and 43% (below) of its strongest note, plain thirds at 28% and the lead at 88%. Nearly every note of the part above is in the scale found. `harmony_check` repeats this.

**Checked:** made-up singers with known mistakes, chords in all 24 keys, and the hum's pitch and timing at half speed an octave up.

**Known limits:** each moment is judged from 0.74 s of sound, so quick chord changes blur, and chord notes that sound only above 600 Hz are not heard. **Not tested:** whether the keys are right, for which there is no reference, and how the parts sound to a musician.

### Songs open more than twice as fast

**What:** a song is decoded, and listened to for its words, on several cores: at most half of them, 8 at the most. The work is cut into the same pieces on every computer, so the result is too.

**Why:** Phase 5.1 planned to stream songs from disk. Measured first: of the time a 4-minute song took to open, decoding was 0.57 s and listening 0.66 s, each on one core. Learning a song needs all of it anyway, so streaming would only have helped the first second of plain listening.

**Result:** old and new version one after the other on a busy computer, five songs of 2:40 to 4:10: 1.4 to 1.9 s before, 0.6 to 0.9 s now. With the computer idle, 0.3 to 0.46 s now.

**Checked:** 27 files decoded in pieces of 97 packets and in one go: MP3 from 8 to 320 kbit/s, MP2, Ogg, FLAC, ALAC and WAV are the same to the last sample. AAC is too, once its random noise is switched off in the encoder; with it, the noise differs, as it does between any two decoders. Word timing on the 79 songs did not change.

**Not solved:** the whole song is still kept in memory, 21 MB a minute, which is a lot for a recording of an hour.

### Full-screen lyrics

**What:** F11, or the button in the Player, fills the screen with the lyrics; a song without any shows its name. Moving the mouse brings up the waveform and the buttons. Escape or F11 ends it.

**Why:** Phase 5.3.

**Result:** working out a frame takes 0.33 ms. A test goes in and out of full screen.

**Not tested:** a real full screen, or one on a second monitor.

### Lyrics saved by foobar2000

**What:** songs without lyrics of their own also use what foobar2000's lyrics components saved. Those files are only read.

**Why:** Phase 5.3.

**Result:** a test checks that a song never gets another artist's lyrics or those of a longer title. Every file of a real foobar2000 folder is found by its artist and title.

**Not tested:** a foobar2000 kept anywhere but in Program Files is not found.

### No gap between MP3s

**What:** the silence that MP3 and Ogg encoders add at both ends of a song (and note in the file) is left out. Lyrics saved for a song with that silence are moved by the same amount, once.

**Why:** Phase 5.1. The engine already goes from song to song without a gap, but an MP3 brought about 25 ms of silence of its own at the start and up to 25 ms at the end.

**Result:** a tone cut in two, saved as two MP3s and joined again has exactly its old length, and differs from the original at the join as little as anywhere else (0.0077 and 0.0075, at a level of 0.25). Known songs are still recognised: over 24 songs at most 7.5% of the fingerprint changes, 30% is allowed. A test covers moving the saved lyrics, and that a FLAC of the same song is left alone.

**Word timing on the 79 songs:** within 0.3 s as before (78% guessed, 81% every word). Within 0.1 s it is 1 to 4 points lower for French, German and Spanish, and the mean by song goes from 0.29 to 0.31 s. All times are now 25 ms earlier against the reference. Which of the two starts the reference was written for is not known, so nothing was tuned to it; this belongs to 2.3.

**Not solved:** M4A (AAC) still starts 1024 samples late, because Symphonia does not read its delay; MP3s without the note keep their silence.

**Not tested:** a real album by ear.

## 23 December 2026

### Small windows that stick together

**What:** the player, lyrics, queue and equaliser can each have a small window of their own (the button in the panel's title). They snap to each other and to the edges of the screen, roll up with a double-click on the title, change size at the corner, and come back in the same place. Moving the player takes along what is docked to it. Rolled up, it shows the time and the song. Closing a window puts the part back into the Player screen.

**Why:** Phase 4.2, and a small player for Phase 5.3.

**Result:** measured with real windows on a desktop that nobody sees (`tools/hidden_desktop.py`), 4 to 5 seconds at a time on a computer in use. Playing: the main window alone 14% of a core, with all four small windows 22 to 24%. With the main one minimised 19 to 30%, so the runs differ too much to say that minimising saves anything. Paused: 4%, with the small windows 14%.

**Found by the tests, and fixed:** a dragged window stayed a few points behind the mouse.

**Also checked there:** closing a small window as Alt+F4 does puts it away, also while the main window is minimised.

**Not tested:** dragging real windows with a real mouse (Windows does not deliver made-up clicks to the hidden desktop, so dragging, snapping and rolling up are tested inside the program), two screens with different scaling.

### Library: albums, artists, playlists, sorting

**What:** the library shows songs, albums (a wall of covers), artists and playlists. Columns sort with a click. An album or artist has a page of its own with Play and Shuffle. Playlists can be made from anything with a right-click, reordered by dragging, renamed, and read from and written to M3U files. The queue can be kept as a playlist.

**Why:** Phase 5.2.

**How:** tags for the album artist, disc and track number are now read, so albums play in their order. An existing library gets the new columns by itself, and every file is read once more; notes, scores and lyrics are not touched. New files are read several at a time. Covers are read on a thread of their own, only when they come into view.

**Result:** on 79 real songs, the wall takes 0.41 ms a frame and the sorted list 0.65 ms. A test adds a folder, sorts it, makes a playlist, adds to it and reorders it by dragging.

**Not tested:** a library of many thousands of songs, the file windows for import and export (reading and writing M3U itself is tested), files from other players.

### A Player with a queue

**What:** a Player screen with the large cover, lyrics that follow the song (click a line to go there), a queue (double-click, drag to reorder, right-click to remove), shuffle, repeat, next and previous, and the equaliser. A double-click in the library plays that track and then the rest of the list; right-click for "Play next" and "Add to queue". Settings > Playback has fading and equal loudness. Media keys work, and Windows' own controls show the song. N and B go to the next and previous song.

**Why:** Phase 5: a real music player, not only a practice tool.

**How:** a thread of its own (`playing.rs`) opens songs, gets the next one ready early and hands it to the engine, because a minimised window gets no frames. The version without the singer is now worked out while playing instead of being kept as a second copy, so an open song needs half the memory for its sound. The song never changes by itself while someone sings or practises.

**Result:** opening a song takes about 1.4 s for 2:40 of music, but Next is at once, because it is ready. Working out a frame takes 0.4 to 0.5 ms. A test plays real files: it goes on by itself, leaves out a broken file, repeats, goes back, and pauses.

**Found by running the tests four at a time on a busy PC, and fixed:** the music stopped if a song ended before the next was ready, and Pause was ignored while a song was opening.

**Not tested:** real sound by ear, pressing real media keys, playing on while minimised, dragging in the queue. MP3 files still have a short gap from the silence their encoder added.

New package: souvlaki (MIT), for the media keys.

### Separate windows: measured and decided

**What:** a prototype with four windows without borders that move, snap and roll up, and the code for snapping with its tests.

**Why:** 4.1: find out whether separate windows cost too much before moving any screen.

**Result:** real windows, each redrawing by itself. Four with only one moving cost no more than a single one (41 and 57% of a core against 87 and 67% in the same minutes). Redrawing all of them together is too expensive.

**Not covered:** the PC was in use, so the numbers vary a lot. Dragging a window in the prototype was never seen to work in an automatic test; only the snapping rules are tested.

### The engine can go from one song to the next

**What:** the engine takes the next song early and goes on with it at the exact sample where the last one ends, or fades one into the other. It can also play every song equally loud (measured as broadcasters do, brought to -18 LUFS) and has a 10-band equaliser. A play queue with shuffle and repeat, without any screen yet.

**Why:** Phase 5, gapless playing.

**Result:** the test compares 10,000 samples around the change with what they should be. It first found a gap of about 8 ms, because the part that changes speed faded every song in from silence; it now hears the start of the song beforehand. The loudness matches the standard's own test tone within 0.15 dB at three sample rates.

**Not covered:** not heard by ear. MP3 files still carry a little silence at both ends that the program making them added, so those have a short gap. Songs with different sample rates do not fade into each other. Nothing in the app uses this yet.

### The app can be tested without a window

**What:** `look.rs` runs the whole app in memory: it clicks, drags, types, takes pictures and times each frame. A new test opens every screen. Test runs get an empty library of their own.

**Why:** test windows kept opening over the owner's work, and clicks missed when a window was covered.

**Result:** a run takes 3 seconds instead of about 20, and nothing appears on the screen. Working out a frame of the empty library takes 0.42 ms. Uses `egui_kittest` (MIT or Apache), in tests only, so it is not in the program.

**Not covered:** real windows (moving, snapping, minimising), the file dialog, sound.

### Lesson packs planned

**What:** a plan for free courses that anyone can write, for each instrument, shared through a public collection (PLAN.md, design 9).

**Why:** asked for, after seeing a paid service with courses for several instruments.

**Result:** plan only, nothing built. The rules on protected songs are a cautious reading, not legal advice.

### The word finder says when it is not sure
- **What:** every word now has a confidence, and in Learn a word with a doubtful time is drawn hollow. Word times are also a little better.
- **How:** the finder searches three times, each from another guessed singing speed. Where the searches agree the word is nearly always right. For each line it now goes on from the search the others are closest to, instead of one search for the whole song.
- **Result on 79 songs, 18197 words:** within 0.3 s 80% (was 78%), average error 0.25 s (was 0.27 s). The typical error stays 0.07 s. Words all searches agree on: 92% within 0.3 s. Words none agree on: 50%.
- **Failed first:** on the 17-word demo the vote doubled the error. Cutting the 79 songs to 4, 8 and 16 lines showed that it helps only from about 100 words, so shorter songs do without.
- **Also:** when one line is given back to the finder it now learns from the whole song, not from that line alone. `word_check` takes `lines=8` to look at short songs.
- **Tried:** five searches: no better (80%, 0.25 s) and slower, so it stays at three.
- **Not reached:** 85% within 0.3 s, and letting go of held words within 0.10 s (still 0.23 s). Loud English band songs hold most of the error.

### Put words and the headphone delay right by hand
- **What:** in Learn, drag the start or end of a word, or press "Tap words" and hold Space for each word at half speed. Both are saved with the lyrics; "Reset words" gives the line back to the word finder. Settings > Sound > "Tap along to a click" finds the headphone delay. A word sung on several notes is drawn as joined bars, with gaps where the voice pauses.
- **Why:** the rest of 2.1, 2.4 and 2.5. The finder is wrong at times, and Bluetooth delay cannot be measured by the computer.
- **Decided:** the delay is the middle of nine taps, after three to find the beat. Uneven taps change nothing. Lines that were not touched keep their words while the finder works again.
- **Failed first:** Space did nothing if a button still had the focus.
- **Checked:** tests; in the app both edges of words moved and were saved, five words were tapped and saved, and taps on a steady clock gave a delay. 
- **Not tested:** real Bluetooth headphones and a real person's taps.

### Lyrics can say when a word ends
- **What:** a time after a word in the lyrics now ends that word, and is written back. Before, only starts were kept.
- **Also fixed:** saving word times put spaces between words in languages that have none.
- **Checked:** two tests: read and written back unchanged.

### Plan: rooms for a band, phones at the very end
- **What:** the band phase now has rooms where each person picks a part. Harmony gets a voice line over the notes with a score for moving between them. Android and iPhone apps come after everything else, and only the final edition stays for download.
- **Why:** asked for by the owner.
- **Decided:** "no delay" is reached with a shared clock and orders given ahead, not by sending sound. See design 8.

### Play with the song by hand
- **What:** on the Sing screen: drag the note board to move through the song, wheel to zoom, click a note or the new piano keys to hear it, click a word to go there (in Learn, to hear that word alone). Eight pads keep moments (keys 1 to 8, right-click clears; saved per song). A and B loop any part, and their edges can be dragged on the waveform. The header shows bars, a wave, or a record that can be turned by hand; click to change.
- **Why:** asked for: more things to interact with.
- **Decided:** all of it is locked while recording or practising, except hearing notes. The song pauses while held and carries on when let go. Simple themes show the pads with "Singer, key, speed".
- **Checked:** in the app with sent mouse and key events: drag, wheel, pads, A and B with an edge moved, one word in Learn, bars and record, in Black and Dusk.
- **Not tested:** turning the record by hand, the wave picture, and the sound of any of it. Dragging makes no scratching sound; it is silent.

### Measure the loudness of low to high sounds
- **What:** `dsp/spectrum.rs` turns the sound around one moment into bars from 50 Hz to 14 kHz.
- **Why:** for the moving bars in the header. It reads the song in memory on the screen's side, so the audio thread does nothing extra.
- **Checked:** a test with single tones: each lights its own place.

### A note can be struck
- **What:** the engine can sound one note over the song or in silence, like a piano key. It fades by itself.
- **Why:** to hear a note before singing it, by clicking it on the board.
- **Decided:** made from three waves on the audio thread, without memory or locks. It rises over a few milliseconds so it does not click.
- **Checked:** a test: right pitch, fades to nothing, no jump. Not heard on real speakers.

### Choose shortcut keys
- **What:** Settings > Keys lists 20 actions. Click one, press the new key. A key does one thing only, so its old action is left without. New: speed, key, volume, singer, and F1 to F3 for Listen, Karaoke and Learn.
- **Why:** planned in phase 1, and issue #15.
- **Decided:** plain letters do nothing while typing in a text box. Holding a key repeats steps (seek, speed, volume), never starting and stopping.
- **Checked:** a test, and real key presses sent to the app: speed fell to 90%, Space played, F2 opened Karaoke, and "Loop line" was moved from L to K.

### The clock no longer pushes the controls
- **What:** every digit of the running time has the same width, with room for the song's longest time. It also cuts tenths instead of rounding, which used to show "0:60.0" for a moment.
- **Why:** the owner saw Singer, Key and Speed wobble as the time ran, because a 1 is narrower than an 8.
- **Checked:** five screenshots of a playing song compared pixel by pixel: the controls are identical.

### Choose microphone and headphones
- **What:** Settings > Sound lists what is connected, with a level meter to try the microphone. The two delays moved there. Changing headphones keeps the song where it is. A chosen device that is not connected is replaced by the Windows default, and the status bar says so.
- **Why:** Windows often picks the wrong one, such as a webcam's microphone.
- **Decided:** an old microphone is paused, not closed, because closing can freeze on some drivers.
- **Checked:** 74 core and 9 app tests; the page with a stand-in microphone; the messages when nothing can be opened.
- **Not tested:** real devices. None could be opened where this was built, so the list, switching while playing and the "not connected" message still need a person.
- **Phase 3 is complete**, with its check done by the stand-in voice in Timing. Learn was looked at in Black and Dusk.

### Retake one line
- **What:** after a Karaoke take, "Retake line" sings the chosen line again, with the usual run-up, at the take's own speed and key. Only that line is replaced, faded over 30 ms at both ends. "Undo retake" brings the last version back. Stopping early keeps the old line.
- **Why:** one bad line should not cost a whole take.
- **Checked:** a test with a wrong line, a second microphone at another rate and a different start: the line's score rises above 90, everything before it is unchanged and the joins do not click. In the app, line 2 was retaken and undone with the stand-in voice.
- **Not tested:** by ear, and with a real voice. A singer who moves closer to the microphone will sound louder in the new line; levels are not matched.

### Crovious talks to you
- **What:** he says hey, introduces himself, greets people who come back, and chats. Most of his lines are new or rewritten.
- **Why:** the owner found "I'm Crovious." stiff. The old lines were one-liners about himself; now he speaks to the person in front of him.
- **Checked:** his tests, and a look at his box on the start screen.

### Two lamps per line
- **What:** in Learn, each line shows a lamp for Timing and one for Tune, lit when passed at full speed. The panel's title counts them for the song. Lamps move with their words when the lyrics change. Lines without words are passed over and have no lamps.
- **Why:** design 6: a line is learned when both are passed. Without the skip, Auto-next would have kept a singer on an instrumental line for nine tries.
- **Checked:** 73 core and 9 app tests. The demo voice went through the whole verse on one click in Timing (100, 99, 100, 75). In Tune it passed the first three lines (73, 76, 88) and the check ended during the fourth.
- **For testing:** the stand-in microphone now sings from the place in the song where recording starts.
- **Known:** lines sung well in earlier versions start with their lamps off.

### Learn: Timing and Tune
- **What:** two exercises instead of the mixed steps; the one-note step is gone. Timing marks when each word starts and how long it is held, shows the singer's sound under the words and turns missed words red. A pass goes on to the next line (Auto-next). Three misses in a row slow the line to 75%, then 50%; a pass brings the speed back. Space stops practice.
- **Why:** design 6. One exercise judges one thing, so the singer knows what to change.
- **Decided:** a line that will not come is left after 12 tries, so the session never gets stuck. A line starts at full speed; "First speed 50%" is an option. The last word of a line now ends when the voice does, not when the next line begins, or it could not be judged for length.
- **Went wrong:** the first score was far too kind. Made-up singers following the real word times of 79 songs (`timing_check`) showed that 61% of those singing the wrong line passed, and 84% of those half a second late. Now each sound counts for one word only, stray sounds and lateness cost marks, and long notes cannot make up for missed words.
- **Result:** 95% of careful made-up singers pass, 81% of ordinary ones, 36% of sloppy ones, 34% on the wrong line (many lines share a rhythm, and Timing does not listen to the words), 7% half a second late, 3% at random, no hums. The score line for each kind is in the tool's output.
- **Went wrong:** the stricter score then failed the demo's own voice on "Stays", because "st" sounds twice. Sounds just after a word's start now belong to it.
- **Checked:** 72 core and 9 app tests. In the app with a stand-in microphone: line 1 passed and line 2 started by itself; three misses there slowed it to 75%.
- **Known:** the demo voice gets only 75 on its own fourth line.
- **Not tested:** real people and real microphones. The limits come from made-up singers and one synthetic voice.

### Notes that stand out from a scene
- **What:** in front of a picture scene, notes are pale and solid, with no border. Settings > Theme can give them the song's colour or a border instead. Released as 0.1.0-alpha.3.
- **Why:** the owner saw orange notes vanish among Tokyo night's orange windows, and found the border a matter of taste. Any scene can go with any theme, so the colour has to suit the scenes, not the theme.
- **Checked:** screenshots over day sea, sunset, forest and city; all tests.
- **Not tested:** the singer's own line over pale notes, with a real voice.

### Released 0.1.0-alpha.2
- **What:** one file, `Corvio.exe`, and the same in a zip with the licences. It is marked as the latest release so the download link in the README always works.
- **Checked on the release file:** it starts, plays the demo, removes its Start menu entry and opens the licences. GitHub accepts the three feedback forms. All 80 tests pass.
- **Processor use while playing:** 47% of one core in Black, 28% in End credits, 17% in Tokyo night, one reading each. Readings on this computer swing too much to compare themes; none shows a scene costing more.
- **Not tested:** other computers, a real microphone and headphones, 200% scaling.

### Themes with pictures and moving scenes
- **What:** End credits and Tokyo night. In End credits the board behind the notes travels from a day sea to a sunset sea, a forest at night and a lit town as the song goes on. Tokyo night has a skyline passing under a starry window. Dusk's hills now move too. Any scene works with any theme, and anyone can put their own picture behind the window.
- **Why:** the owner asked for the bicycle ending of a Pokemon game and a Tokyo night, then found still pictures pointless and asked for movement. Nintendo's art can't be published here, so free pixel art follows the same journey. Who drew it: [CREDITS.md](CREDITS.md).
- **How:** the layers are 50 KB together, and placed by the song's position. A paused song is a still picture and costs nothing.
- **Changed along the way:** a photo of Tokyo behind the window fought with the skyline, so it became a dark sky. Notes vanished against the sunset, so they got a dark rim. The only free bicycle was a 3D model that looked wrong, so nobody rides yet; it is in [CONTRIBUTING.md](../CONTRIBUTING.md).
- **Checked:** tests of the order of the scenes; screenshots of each stage, playing and paused, and of a personal picture. In the smallest window the sung words were cut off, and now scale to fit.
- **Not tested:** 200% scaling, processor use while a scene plays.

### Crovious has better jokes
- **What:** 38 new lines. He has grudges, a rival pigeon and a seagull for an agent, and gets crosser each time he is poked.
- **Why:** the owner asked for better dialogue.

### Feedback from inside the app
- **What:** Settings > Feedback opens one of three forms on GitHub. The app sends nothing itself; the address holds only the version.
- **Why:** the owner asked for a way to hear from users.
- **Not tested:** the buttons, before the forms were online.

### Simpler install
- **What:** the program is one file. Settings > System adds it to the Start menu for this user, without administrator rights, and removes it. Licences and credits are inside it.
- **Checked:** adding, in a stand-in user folder. **Not tested:** removing, and opening the licences from the button.

### More for contributors, and a splitter planned
- **What:** the contributing guide now lists skins to make, what each present skin lacks, Crovious, and the player. A splitter for voice and instruments is last in [PLAN.md](../PLAN.md).
- **Why:** the owner wants help with much of this, including improving what exists.

### Dusk rebuilt, and Crovious dressed for every theme
- **What:** Dusk is now the simple, playful theme: an evening sky, chunky buttons, rounder letters, a colour for each mode, and rarely used controls put away under More, Options, and Singer, key, speed. Crovious takes his feathers, throat and beak from the theme. All of it can be set in a theme file or in Settings > Theme.
- **Why:** the owner called the old theme poor, and wanted it kept as the simpler, more childish choice, with the mascot fitted to every theme.
- **How:** his picture now comes with maps of which part each pixel belongs to, made by `tools/make_crovious.py` from the owner's `perch.svg`, so his edges stay smooth in any colour. The sky is drawn once and does not move.
- **Changed along the way:** the first version was all one blue, its numerals sat unevenly in the clock, and two switches shared one state.
- **Checked:** tests that he wears every built-in theme and stands out from what is behind him, that text stays readable, and that theme files survive saving; screenshots of all four themes.
- **Not tested:** small windows, or 150% and 200% scaling.

### Word timing written up
- **What:** [WORD_TIMING.md](WORD_TIMING.md) explains the method, measures what each part adds, and compares it with published work. The benchmark now also averages by song, as papers do.
- **Found:** learning from the song does nearly all the work. A sound of its own for each word, and the reward for sudden changes, add almost nothing. The best published system is more accurate without being told when lines start, but was trained on 87,785 songs.

### New word finder
- **What:** words are placed by learning what this singer's letters sound like from the song itself. See [DESIGN.md](DESIGN.md), section 5.
- **Why:** the owner saw words out of step and held words missed. The old guess shared a line out by syllables.
- **Result on 79 songs:** typical error 0.23 to 0.07 s, average 0.66 to 0.27 s, held words 0.61 to 0.10 s, letting go 0.56 to 0.23 s. Within 0.3 s: 58% to 78%. The targets of 85% within 0.3 s, and 9 in 10 under 0.5 s (now 0.62 s), are not met.
- **English** was left out of all tuning: 0.26 to 0.13 s. It is still the weakest, because more of its songs are dense band recordings. English results were looked at along the way, and one threshold for spotting exact lyrics was set after seeing them.
- **Real lyrics are inexact**, so it was also measured with each line moved by up to 0.4 s: 0.09 s.
- **Went wrong:** letting words learn their own sound from the first round made things worse; it now happens last. The benchmark once counted its own cache files as songs; those figures were thrown away. A line ending before it starts crashed the finder; a test found it.
- **In the app:** the old guess shows for a second or two, then the found times replace it. Songs are also analysed in parallel while loading. The time this saves was not measured.
- **Not tested:** by ear, with real headphones, or on the owner's own songs.

### Crovious got his real body and something to say
- **What:** the owner's drawing replaces the one made in code. He grips the edge of the first panel, with his box at his beak. Clicking him gives another of 30 lines; he has a few for after midnight and complains when poked.
- **Why:** the owner sent the finished parts and asked for cuter dialogue. He is the one exception to labels only.
- **How:** one 46 KB picture, loaded only when the start screen is shown. All his shapes, joints and pose scripts are kept in `art/crovious` for moving him later. The scripts were read, not run.
- **Checked:** a test that he introduces himself first and doesn't repeat himself; screenshots of five states.

### New look, settings, and a song header
- **What:** black panels with title bars, raised buttons with a lamp on switches, and one set of sizes. A song header with cover art and file details. A settings screen with eight pages. Four themes: Black, Lavender, Dusk, Cream.
- **Why:** the owner rejected the soft blue look and the wordy screens, then asked for a technical design with extensive control, themes, and a way to remove the mascot.
- **Also:** Crovious appears only on the start screen, as a still face with a text box. All his movement was taken out; the owner put animation off. Words now fill from left to right for as long as they are held. Files can be dropped on the window.
- **How:** every colour is read from the theme, and every setting is one row in the database, so adding one takes two lines. Letters are centred from the font's own measurements, so any chosen font sits right.
- **Went wrong:** Cream failed the readability test and was darkened. Song details were hard to read over a pale cover, so the cover is dimmed more.
- **Went wrong:** two test copies ran without their own data folder and wrote three rows into the owner's real library: a demo song, the last song, and a theme. They were removed, and every table was compared with the state before. The test script now refuses to start without that folder.
- **Checked:** 71 tests. Every screen looked at, all four themes used, settings kept after a restart, mascot off, one full take with a recorded voice instead of a microphone.
- **Processor:** 32% of one core while playing, against 25% for the first alpha. The alpha was a release build and this was not, so they can't be compared yet.
- **Not tested:** a real microphone and headphones, a small window, 150% and 200% scaling.

### Shortened the score messages
- **What:** scores say "Late", "No voice heard" or "Off the melody" instead of giving advice.
- **Why:** the owner asked for labels only.

### Fixed the song clock
- **What:** the position now means what is heard at this moment. Each audio block notes which part of the song it holds and when the sound device will play it; the screen works out the rest between blocks.
- **Why:** the owner saw words out of step. The old clock pointed at sound that was prepared, not heard: up to 23 ms early from stretching, plus the whole delay of the sound device. It also moved in steps.
- **Result:** in tests at 50%, 100% and 125% speed the clock is within 5 ms, and a jump shows its target at once.
- **Went wrong:** the first version showed up to 9 ms before the target right after a jump. The test caught it.
- **Not tested:** real headphones. Bluetooth adds delay the computer does not know about, so that needs the setting.

### Found cover art
- **What:** the core finds a song's picture: the one inside the file first, then a picture beside it named after the song, or `cover`, `folder`, `front` or `album`.
- **Why:** the song header needs it. The file is only read, never changed.
- **Checked:** a test with files on disk; the app shows a picture lying beside the demo song. A real album file was not tried.

### Started this log
- **Why:** the owner wants every step and its reason on record. Commits now hold one change each, with the reason in the message.
- Entries before today were written afterwards, from notes and the old commits.

### Measured word timing on real songs
- **What:** `tools/get_jamendo.py` fetches the JamendoLyrics test songs. `word_check` hides their word times and compares Corvio's guesses.
- **Why:** the demo has 17 words, too few to tell a real improvement from luck.
- **Result:** 79 songs, 18,197 guessed words. Typical error 0.23 s; 58% within 0.3 s. Words held 1 s or longer: 0.61 s, and 75% of them late. This is the number Phase 2 has to beat.
- **Went wrong:** the first download fetched links instead of songs, and refused one file by mistake. Both fixed and the download repeated.

### Rewrote the crow prompts
- **What:** 21 separate parts in two sets, with a joint table and a list of poses that proves the parts are enough. The open wing is three pieces, the leg is three, and eyelids, tongue, brow and crest are separate.
- **Why:** the old list had whole wings and legs, which can only be swapped, not bent. Whole-picture poses were dropped because they can't be animated.
- **Also:** his colours changed from slate blue to charcoal with a cream record eye, to match the black theme and the logo.

### Took the owner's players as references
- **What:** a table in [DESIGN.md](DESIGN.md) of what to take from foobar2000 and WACUP, and where it goes.
- **Why:** both are already loved and used daily, so they settle layout questions better than guesses do.
- Lit controls are now planned in cream instead of amber, so amber only ever means the song.

### Fixed the top bar and label centring
- **What:** menus and screens share one text size, one gap and one line, with menus first and a divider between. Labels are centred in every button.
- **Why:** the owner reported uneven spacing twice. Causes: the toolkit cuts menu bars to 2 px of padding, the row mixed 17 and 15 px text, and the font's letters sit 0.16 of its size above the middle of the line.
- **Checked:** screenshots of the running app.

### New logo
- **What:** the record in the corner of a black tile, as window, taskbar and program icon.
- **Why:** the owner chose it. It was redrawn in `tools/make_icon.py` because the reference is about 200 px wide and Windows needs 256. Sizes up to 32 px use a thicker rim and no grooves, to stay readable.
- **Changed from the reference:** the centre hole now sits at the true centre of the record.
- The published alpha 1 still has the old icon.

## 22 December 2026

### Researched the redesign and planned eight phases
- **Why:** after using the alpha, the owner loved that it works but rejected its look, its wording and the crow being everywhere, and found the words out of time with the singing.
- **Decided:** black, structured look by default; labels only; Crovious on the start screen only; Player, Learn and Band as separate windows; Timing and Tune as separate exercises; refactor last.
- **Found:** the screen clock runs early because output delay is ignored. See [DESIGN.md](DESIGN.md).

### Published 0.1.0 alpha 1
- **What:** public repository and a pre-release for Windows.
- **Why:** the owner asked for it before any redesign.
- **How:** published as one clean commit, so older drafts stay private. MIT licence. The program needs no installer and no extra files.
- **Checked:** 67 tests passed, and the zip was unpacked and used to record, score and save a take with a simulated microphone. Real sound was not tested by the developer's tools.

### Rebuilt the singing screen
- **Why:** the owner could play a song but couldn't find recording, pitch or karaoke.
- **What:** Listen, Sing along and Learn by line on one screen; live pitch over the tune; a score per line; takes to hear and save; a demo song with a voice.
- **Went wrong:** the tune finder first followed the bass line, so a perfect singer scored 47 to 64. It now keeps only notes in the singer's range, and the same take scores 83 to 99.
- **Went wrong:** redrawing too often used far too much processor time. Frame rate now depends on what is moving.

### Earlier
- Named the app Corvio (it was Echoline) and chose a crow mascot.
- Built the music library and search.
- Built the first version: playback, slow-down without pitch change, voice removal, synced lyrics, line practice and review.
