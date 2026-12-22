# Corvio roadmap

Written after hands-on testing on a real, mixed-genre library and research into similar products. Each section ends
with a decision.

## 0. Shape of the app (decided)

One app, Corvio, with a mode switcher, not a suite of separate apps and not a full DAW. All modes share one library, one lyrics store, one audio engine and one progress history.

| Mode | Contents |
|---|---|
| Listen | Player: library, playlists, lyrics panel for every track |
| Learn | Line practice, slow loops, meanings, review (exists now) |
| Play | Games (section 5) |
| Band | Several devices on the same song at once: shared playback, sections, tempo, lyrics and chords (section 9) |
| Harmony | Learn and hold a second part (section 11) |
| Dub | Record your own voice over a song or clip (PLAN.md, phase 5) |
| Studio | Practice-focused tools: transpose, stem volumes, recorded takes, metronome, markers, MIDI input later. No synths, VST hosting, piano roll or arrangement in the core; those would go through the plugin API if ever. |

Efficiency is a standing requirement for every mode: nothing on the audio thread allocates or locks, files are decoded once and cached, and heavy work runs off the UI thread.

## 1. What testing showed

| Area | Result |
|---|---|
| Playback, seek, line select, loop, 60% speed | Worked in the GUI. The loop wraps cleanly and the playhead tracks in real time. |
| Practice loop (listen, slow, your turn, score, retry) | Worked end to end. |
| Microphone | Opened, but delivered no samples for about 40 s, then worked. Closing a silent WASAPI input stream hung the process. **Fixed:** the stream is opened once and never closed, and the UI says so when no sound arrives instead of scoring 0. |
| Lyric timing |  Some downloaded lyrics are timed for a different release. **Fixed:** checked against the audio and shifted when clearly off (section 2). |
| Online lyrics | Failed where antivirus software intercepts HTTPS with its own root certificate, because the app trusted only a bundled certificate list. **Fixed:** it now uses the Windows certificate store. |
| Automatic lyrics | There were none: a manual click was needed. **Fixed:** see section 2. |
| Mono recordings (1950s Elvis) | Karaoke mode cancelled the whole song. **Fixed:** it is disabled when both channels are identical. |
| 96 kHz FLAC | Worked, but used about 230 MB and stretched 5x slower. **Fixed:** halved to 48 kHz on load with an anti-alias filter (19x real time became 57-70x). |
| Melody tracking on real mixes | Missed the melody on 8 of 30 lines of *All Shook Up*. **Fixed:** a looser YIN threshold for the reference now finds it on 64 of 64 lines across two songs. |
| Non-Latin text | Arrows and CJK/Indic scripts drew as empty boxes. **Fixed:** system fonts are loaded as fallbacks. |
| UI | Emoji icons were removed, and the window now starts maximized. |

## 2. Automatic lyrics (done)

The method follows what foobar2000's OpenLyrics component does: an ordered list
of sources, cleaned-up search queries, and ranking by duration.

1. Your library (lyrics you saved or synced earlier).
2. Lyrics embedded in the file's tags (ID3 USLT, Vorbis LYRICS, MP4 lyr).
3. `.lrc`/`.txt` next to the file, in a `Lyrics/` subfolder, or any `.lrc` in the folder whose name matches the title.
4. LRCLIB: exact lookups per cleaned title, then field search, then free-text search. Candidates are ranked by title match, artist match, duration within 2 s, and synced over plain. Tracks marked instrumental are reported as such.

Title cleaning handles "(Remastered)", "(Stereo Mix)", "- Remastered 2004", "(Live at ...)", "_" standing for "?", and featured artists.

Measured on a test library: **80 of 88 tracks got synced lyrics with no user action.** The other 8 are instrumentals.

Manual fallbacks: Lyrics > Search online (pick a version, with the length difference shown), timing shift by 0.25 s, tap-to-sync, paste, and open a file.

**Timing check against the audio (done).** Lyrics are timed for one release; your file may have a longer intro or extra silence. Corvio slides the lyric lines against a vocal-presence signal from the audio (voice band 250-3500 Hz, weighted toward centre-panned sound, trend removed) and picks the best offset. This is the method subtitle tools ffsubsync and alass use for speech. It only changes anything when the first and second halves of the song independently agree on the same offset (alass's consistency idea) and the shift is at least 1 s.

Measured on 145 songs across rock and roll, indie rock and trap, with lyrics shifted on purpose by 1.5, 2.5 and 4 s:
- Changed the timing of 1 of 145 songs that were already right.
- When it corrects, 64 of 67 corrections land within 0.6 s, and it has not made a shifted song noticeably worse.
- It is cautious: on dense mixes (trap, loud rock) it leaves about two thirds of shifted songs alone rather than guess. Lyrics > Timing nudges by 0.25 s cover those.

**What is not covered, plainly:**
- Songs LRCLIB doesn't have (very niche releases, most non-English catalogues) get no lyrics automatically. Adding NetEase/QQ Music like foobar plugins do would widen coverage a lot, but those are unofficial interfaces that can break or be blocked; it should be an opt-in source, not a default.
- Only a single global offset is corrected. Lyrics that drift (a different tempo or an edit in the middle of the song) need per-line alignment: dynamic time warping over the same vocal-presence signal, as alass does with split points. That is the next step for sync.
- Plain-text lyrics can't be timed automatically without speech recognition (forced alignment). That belongs in the optional AI plugin (section 8); tap-to-sync covers it meanwhile.

**Next for lyrics:** per-line alignment (above), an opt-in extra source, upload synced lyrics you made back to LRCLIB (OpenLyrics does this), word-level timing editing, and a cache for searches that found nothing, so they aren't repeated.

## 3. "Just paste a Spotify link"

What is possible and what is not:

- **Audio from Spotify: no.** The streams are DRM-protected, and Spotify's user guidelines forbid ripping, recording and circumventing content protection. The 30-second preview URLs were removed for new API apps on 27 Nov 2024. Downloading from YouTube breaks YouTube's terms too. An app built on either would be fragile, and it couldn't be published.
- **Companion mode: yes, and it fits the "nothing to install or download" goal.** Windows exposes whatever Spotify, YouTube Music, a browser or foobar is playing through the system media controls (`GlobalSystemMediaTransportControlsSessionManager`), including title, artist, playback position, and play/pause/seek control. No login and no API key. Corvio could:
  - detect the playing song and fetch its synced lyrics automatically;
  - show karaoke lyrics in sync with Spotify;
  - **pause Spotify after each line and wait for you to repeat it** (the core shadowing loop), then resume;
  - give meanings, notes, flashcards and review, exactly as now.

  Limits: no slow-down (Spotify has no speed control for music), no karaoke vocal removal, and no melody scoring, because the audio never passes through Corvio. You'd get timing and coverage scoring only. Position updates from Spotify are coarse, so Corvio has to interpolate between them.
- **A pasted link** can still be used to identify the song (title/artist), then either match it to a file in your library or start companion mode.

**Decision:** build companion mode (Windows first; Android has an equivalent media-session API). Never capture or download protected streams.

On "no need to install anything": release builds are a single exe of about 14 MB with no runtime dependencies. Next, add a **portable mode** (database next to the exe when a `portable` file is present), so it runs from a USB stick or a downloads folder with no installer.

## 4. Should it become a foobar2000/Winamp-style player?

Yes, as the *shell*, with practice as the reason to use it. The core already has the hard parts: a pure-Rust decoder for every common format, a real-time engine with click-free transport, a library keyed by acoustic fingerprint, lyrics, and biquad filters. Other Rust players (Festival, RSPlayer, termusic) are built on the same Symphonia + cpal stack, so it's proven.

What a full player still needs, in order of value:

1. **Library:** scan folders with the fast tag reader (`read_meta`, milliseconds per file), with search, artist/album views and a watch for new files.
2. **Queue and playlists:** M3U import/export, and play-next.
3. **Playback quality:** gapless playback (decode the next track ahead), ReplayGain from tags, WASAPI exclusive mode.
4. **DSP:** a 10-band EQ (the biquads exist already), crossfeed, and the time-stretch and pitch-shift tools as player features.
5. **Lyrics everywhere:** the synced-lyrics panel for every track, not only when practising. This is where foobar users currently need third-party components.
6. **Plugins:** a WebAssembly plugin API (sandboxed, cross-platform, any language), not native DLLs.
7. **Looks:** themes now. Classic Winamp `.wsz` skins are a well-documented format (Webamp reimplements them), so they're possible later as a fun extra.

What not to do: Winamp's 2024 source release is under a restrictive licence that bans distributing modified versions, and the repository was later pulled, so none of it can be reused. Don't try to match foobar's 20 years of components feature for feature. Win on lyrics and practice instead.

### What to take from the players people already use

| Player | Worth taking |
|---|---|
| foobar2000 with add-ons | Lyrics and waveform as standard parts; album list; play counts; crossfade; EQ; movable panels later |
| MusicBee | ReplayGain on by default; a compact player with lyrics; a full-screen lyrics view; never overwrite good tags |
| Winamp, WACUP | Separate small windows; type-to-jump search; global media keys; tray; skins |
| Spotify with Spicetify | Companion mode, and themes |

**First version as an everyday player**, in this order:

1. Scan music folders (tags only, in the background), then search as you type and jump with one key.
2. Listen tab: album list, track list, waveform and synced lyrics on one screen. One key moves the current song into Learn at the current line.
3. Queue with play next, shuffle and repeat; M3U import and export, so playlists can come over from the other players.
4. Media keys, and mini player with the current lyric.
5. Gapless playback and ReplayGain.
6. 10-band EQ, crossfade, play counts.
7. Read the `.lrc` files foobar2000 already saved in its `profile/lyrics` folder as a local lyrics source.

Before step 5, songs must be streamed from disk for listening. Today each song is fully decoded into memory with a second karaoke copy; the karaoke copy, note guide and fingerprint should be made only when a song enters Learn.

**Decision:** "a music player built for learning songs". The player features come first because they make people open it every day. Practice is the differentiator.

## 5. Games

Each game reuses the existing engine (time-stretch, VAD, YIN, DTW, word timings):

| Game | How it works | Needs mic |
|---|---|---|
| **Fill the gap** | Lyrics scroll with some words blanked; type them as you hear them. Difficulty sets the share of blanks. The best-known format for learning languages from songs. | No |
| **Finish the line** | The music stops mid-line and you sing or type the rest. Uses the existing SRS so weak lines come back. | Optional |
| **Karaoke score** | UltraStar-style: notes scroll by and you score on pitch and rhythm. "Golden notes" are worth double. Import the open UltraStar `.txt` note format, which has a large existing community library. Two-player duets with two mics. | Yes |
| **Word order** | A line's words are shuffled; tap them into the right order before the line plays. | No |
| **Rhythm tap** | Tap on each syllable using the word timings. Trains phrasing, which matters for rap. | No |
| **Pitch match / ear training** | A melody fragment from the song plays and you sing it back; uses the same scoring. | Yes |
| **Name that tune** | Random clips from your own library. | No |

**Decision:** build Fill the gap first (no mic, works for everyone, strongest learning value), then Karaoke score with UltraStar import.

## 6. Other useful functions

- **Transpose:** shift the key to fit your voice. This is WSOLA plus resampling, so mostly done. Singers need it more than anything else on this list.
- **Vocal range finder:** sing low to high and see your range; Corvio suggests a transpose per song.
- **Pronunciation:** IPA for each word, taken from the same Wiktionary dumps. Rule-based romanisation: Japanese kana to romaji, Chinese pinyin from CC-CEDICT, Korean Revised Romanisation.
- **Sections:** detect verse and chorus from repeated lyric lines, so you can "loop the chorus" in one click.
- **Musician tools:** markers, BPM detection, a metronome, and chord display later.
- **Your takes:** save recordings, compare them with the original, and a progress chart per song.

## 7. Mobile

- **Approach:** keep the Rust core and write native UIs on top: Kotlin/Compose on Android and SwiftUI on iOS, connected with UniFFI (Mozilla uses it for Firefox mobile). cpal already has an Oboe backend for low-latency Android audio. egui can run on Android but doesn't feel native there.
- **Order:** Android first. It's open, has a companion-mode equivalent (media session plus notification access), and allows sideloading.
- **What to ship:** phones are where people practise (commutes), but few keep local music files on them. Lead with companion mode and review/flashcards, and keep full practice for local files.

## 8. Optional AI plugins (off by default)

These are kept outside the core, which stays model-free:
- **Stem separation:** a Demucs-style model through ONNX would give much cleaner karaoke and melody references than phase cancellation (Moises's main feature).
- **Forced alignment:** word-level timing for plain-text lyrics.

## 9. Band mode and multi-device sync (draft, waiting on musician input)

Several phones, tablets and laptops follow the same song together: one presses play and everyone's screen and audio move with it. Open questions are marked; a musician friend's answers will settle them.

### Who it's for

| Who | What they need from sync |
|---|---|
| Band rehearsing in one room | Same song, same section, same tempo/click on every device; setlist moves for everyone; one person controls, others follow |
| Band learning a new song | Everyone loops the same hard section at the same reduced speed; each player mutes or lowers their own part |
| Singer plus accompanist (guitar, piano) | Lyrics for the singer, chords for the player, same position on both screens |
| Teacher and student(s) | Teacher drives playback, loops and speed; students follow on their own devices; teacher sees who passed which line |
| Choir or school group | One leader, many followers, each seeing their own voice part or lyrics; works on cheap phones and school Wi-Fi |
| Worship and cover bands | Setlists that change weekly, key changes per singer, chord charts and lyrics in sync, foot-pedal page turns |
| Drummer or rhythm section | A shared click everyone hears at the same time; count-ins; tempo changes that land for everyone together |
| Solo player using two devices | Phone as a remote or chord display while the laptop plays the audio |
| Remote practice (different houses) | Practise the same song at the same time, take turns, hear each other's takes afterwards (live playing together over the internet is a separate, harder problem; see below) |
| Karaoke night / party | Big screen shows lyrics, phones act as mics or song request queues |

### What gets synced

- **Transport:** play, pause, seek, loop region, speed. One leader by default; optional "anyone can control".
- **Position:** which section and line; everyone's lyrics and chord view scroll together.
- **Tempo and click:** a shared metronome with count-in, scheduled to start on the same beat on every device.
- **Per-player view:** each device picks its own display (lyrics, chords, tabs, sheet part, beat count) and its own mix (mute or lower their part once stems exist; key changes per singer).
- **Setlist:** order of songs and per-song settings (key, speed, sections to skip) shared and edited by the band.
- **Notes and progress:** shared annotations ("watch the stop at bar 32"), and each member's own progress kept separately.

### How it works technically

- **Same room (first target):** devices find each other on local Wi-Fi with no account (mDNS / Bonjour discovery, like AirPlay and Ableton Link). One device leads; others follow.
- **Clock sync:** followers estimate the offset to the leader's clock with repeated ping exchanges (the NTP method, keeping the fastest round trips). Commands carry a future start time ("start bar 17 at leader time T + 300 ms"), so every device starts together even when the network is slow. Over typical home Wi-Fi this gets within a few milliseconds, well under what a listener notices.
- **Tempo sharing:** consider supporting **Ableton Link**, the open protocol many music apps and DAWs already use for shared tempo and beat phase; that lets Corvio play in time with apps the band already has.
- **Audio files:** each device needs the song. Options: each member opens their own copy (identified by the existing acoustic fingerprint, so different files of the same song still match), or the leader streams the file over local Wi-Fi once before rehearsal.
- **Drift:** devices' audio clocks run at slightly different rates; followers make tiny speed adjustments (the time-stretch engine already does this) to stay locked over a whole song.
- **Remote (different houses):** sync of position, setlist and notes is easy over the internet. Playing music *together live* is not: internet delay is usually 30-100 ms or more, and players notice from about 20-30 ms. Plan remote mode as "practise the same thing at the same time and share takes", not live jamming. Live jamming tools exist (JamKazam, SonoBus, Jamulus) and could be linked to rather than rebuilt.
- **No account needed** for same-room use; remote use needs some relay server, which raises hosting cost and privacy questions to decide later.

### Instruments, not just voice

Band mode makes sense only if the app helps every member, not just singers:
- Chord charts and tabs synced to the audio (import ChordPro and Guitar Pro / MusicXML; tab display), with a capo/transpose that matches the key control.
- Per-instrument practice: lower your part (needs stem separation; section 8), loop and slow it, with a click.
- Feedback for instruments: timing against the beat (onset detection, no AI needed) first; note accuracy for monophonic instruments with the existing pitch tracker; chords and polyphonic instruments later.
- Input from instruments: audio interface and MIDI input; foot pedals (Bluetooth page-turners act like keyboards) for hands-free control.

### Open questions for musicians (to fill in)

- Which matters most at rehearsal: shared click, shared position, shared setlist, or shared chart view?
- Leader-controls-everyone, or anyone can control?
- Same room only, or also remote?
- What devices are actually at practice (phones on stands, tablets, laptops)?
- Charts they use today (tabs, chord sheets, sheet music) and where they get them.

### Suggested order

1. Phone as remote and second screen for the desktop app (one leader, one follower, same Wi-Fi).
2. Many followers, shared setlist, shared click with count-in.
3. Chord/tab charts synced to the song; per-device views.
4. Ableton Link support.
5. Remote "practise together" (position, notes, takes), not live jamming.
6. Per-instrument feedback once stems and onset scoring are in.

Sources to check when building: Ableton Link (open source, ableton.com/link), NTP clock-offset method (RFC 5905), mDNS/DNS-SD (RFC 6762/6763), SonoBus and Jamulus for remote audio.

## 10. Guided coach (the target experience for phase 1)

**Status: first version built on 22 December 2026.** Coach mode, word ticks, notes, the "Sing here" / "Now" marker, rhythm and one-note steps and scoring are in, and tested on the demo song and synthetic singing. Not yet tried with a live singer or a full commercial mix; the pass marks will need tuning there. Left: a counted-in "3, 2, 1" for lines with no lead-in, dragging ticks to correct them, notes per syllable instead of per word.

The goal is the features in the clip, not its AI. Reference: a clip of an AI coach teaching a streamer the first line of a song in FL Studio. What it shows, and what Corvio has or lacks:

| In the clip | In Corvio today | To build |
|---|---|---|
| All the lyrics stay visible while one line is taught | Yes | - |
| The note for each syllable beside the lyrics (`D4 D4 F4 A4 G4 F4 D4`) | Pitch curve only, after an attempt | Turn the pitch track into notes; show them per word or syllable |
| An arrow marks where to start: "Sing here", then "Now" as the playhead arrives | A "Your turn" label | Start marker and count-in, in time with the music |
| Each word sits under its own tick on the timeline: "sing each word when the line crosses its tick" | Word highlighting, only when the lyrics file has word timings | Word ticks for every song (see below) |
| Steps for one line: say it in rhythm, sing it on one comfortable note, then slow practice word by word | Speed ladder only | Add "speak in rhythm" and "one note" steps before the melody step |
| One short instruction at a time | Score and a one-line message | Instructions chosen from what went wrong: late, flat, missed words |

Work this needs:

- **Word timing for line-timed lyrics.** Most lyrics only have line times. Estimate word times by sharing the line out by syllable count, then snapping to onsets in the vocal-presence signal. Let the user drag ticks to fix them.
- **Rhythm scoring.** Scoring ignores timing on purpose (DTW), so "say it in rhythm" can't be judged yet. Compare the onsets of the attempt with the word ticks.
- **Note extraction.** Notes read from a full mix will sometimes be wrong, so show them only when tracking is confident, and allow edits. MIDI or UltraStar files, where available, give exact notes.

The coach is rule-based: it follows fixed steps and reacts to measured errors. A conversational AI coach would be an optional plugin (section 8).

## 11. Harmony (phase 3)

Learn to sing a second part against the lead, not just copy the melody.

1. Work out the song's key and the lead's notes (needs section 10's note extraction).
2. Generate a harmony part, such as a third above or below within the key. Let the user correct it or import a real part.
3. Teach it with the same coach: hear the part alone, sing it alone, sing it with a guide tone over the lead, then fade the guide until the singer holds it alone.
4. Score against the harmony part, and tell the singer when they have slipped onto the lead melody, which is the usual mistake.
5. With band mode, give each person a part and practise together.

Steps 1-4 need only one device, so they don't depend on band mode. Main risk: generated thirds will not always suit the chords, so chord detection or a human-made part is needed for good results.

## 12. Name and mascot (decided)

- Name: **Corvio**, from *corvid*, the crow family. Tagline: "Everyone starts with a caw." Formerly Echoline.
- Checked on 22 December 2026 by quick web search only: no music app called Corvio found. Corvio.ai is an AI notes app, and corvia.ai (one letter away) is an AI music community. corvio.com, .app and .in are registered; corvio.fm had no DNS record. A real trademark search is still to do.
- Mascot: a crow with a record for an eye. See [docs/MASCOT.md](docs/MASCOT.md).

Tasks and their order are in [PLAN.md](PLAN.md).

## Sources

- [foo_openlyrics releases (sources: LRCLIB, QQ Music, NetEase, Musixmatch)](https://www.foobar2000.org/components/view/foo_openlyrics/releases), [Hydrogenaudio thread](https://hydrogenaudio.org/index.php/topic,120812.0.html)
- [Spotify Web API changes, 27 Nov 2024](https://developer.spotify.com/blog/2024-11-27-changes-to-the-web-api), [Spotify user guidelines](https://www.spotify.com/legal/user-guidelines), [Spotify widget terms](https://developer.spotify.com/documentation/embeds/terms)
- [GlobalSystemMediaTransportControlsSessionManager](https://learn.microsoft.com/en-us/uwp/api/windows.media.control.globalsystemmediatransportcontrolssessionmanager), [Old New Thing: reading system media playback](https://devblogs.microsoft.com/oldnewthing/20231108-00/?p=108980)
- Winamp source release (24 Sep 2024) and its licence/removal: reported by BleepingComputer, gHacks and Hackster.io
- [UltraStar (Wikipedia)](https://en.wikipedia.org/wiki/UltraStar), [UltraStar format reference](https://usdx.eu/format), [Performous](https://github.com/performous/performous)
- [Moises on Google Play](https://play.google.com/store/apps/details?id=ai.moises), [How Moises splits songs (Apple)](https://developer.apple.com/articles/moises/)
- Song-based language apps (App Store listings): Lirica (subscription), LyriGo, Sounter (offline), Songlyo (SM-2 review), Lingotune, Lingotify
- Rust players: [RSPlayer](https://raw.githubusercontent.com/ljufa/rsplayer/main/README.md), [Festival](https://www.omgubuntu.co.uk/2023/06/festival-is-an-open-source-music-player-with-a-unique-ui), [termusic](https://docs.rs/crate/termusic/0.12.1)
- Mobile: [UniFFI](https://docs.rs/crate/uniffi/latest), [cpal Oboe host](https://docs.rs/crate/cpal/0.15.3/source/src/host/oboe/mod.rs), [oboe crate](https://docs.rs/oboe/latest/oboe/)
