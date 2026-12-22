# The crow

The mascot is a crow whose eye is a vinyl record. Crows are good mimics, and this app is about hearing something and repeating it. In the app it is the practice coach.

## In the app

His name is Crovious. He sits still on the edge of a panel on the start screen and says something in his text box; clicking him gets another line. His lines are in `mascot.rs`. Settings > Start removes him or his box. His shapes and joints are in `art/crovious`. Moving him is put off; the table below is the plan for that, and was built once in the first alpha.

It is drawn in code (`crates/corvio-app/src/mascot.rs`), not from images, so it can react to live audio and stays sharp at any size. View > Crow switches it between animated, still and hidden.

| What is happening | What the crow does |
|---|---|
| Nothing playing | Stands still, eye half closed |
| Music playing | Nods to the music; the record eye turns at the playback speed, so it slows when you slow the song |
| Listen | Cocks its head |
| Your line is coming | Crouches with a wing up, like a conductor |
| Your turn | Beak opens on the cue, then moves with your voice |
| Scoring or loading | Looks down, thinking |
| Passed | Two hops with a wing raised |
| Not yet | Short shake of the head |

Rules: every movement says something about the music or the singer. No idle fidgeting, no pop-ups, no speech beyond the one coaching line.

## Ideas for later

- Review: the crow drops a shiny object into a nest for each line you have learned; the nest shows the song's progress.
- Band mode: one crow per person on a wire, each in its own label colour, all nodding to the shared beat.
- Harmony: a second crow sings the other part, so you can see who has which line.
- Player: a mini player that is only the crow, its record eye and the current lyric.

## Image prompts

Images are only for places the app does not animate: icon, website, store pages. Make the reference sheet first, then attach it to every later prompt so the crow stays the same bird. Attaching a screenshot of the app's crow to the first prompt helps too.

**1. Reference sheet**

> Character reference sheet of a crow mascot for a music practice app. Flat vector illustration, solid shapes, no outlines, no gradients, no texture. Slate blue body (#4A546C), darker folded wing (#30374A), darkest tail (#282E3E), warm grey beak (#B2ACA0), thin warm grey legs. Its eye is a large vinyl record: near-black disc, thin light rim, two fine groove rings, orange centre label (#FFAA3C) with a small dark hole. Rounded head, strong slightly curved beak, a few ragged throat feathers, short wedge tail. Calm, clever, a little cheeky, never cute or babyish. Show four views on a plain light background: side view facing right, three-quarter view, front view, and side view with beak open singing. Same proportions in all views. No text, no headphones, no musical notes, no clothing.

**2. App icon**

> Using the attached crow, make an app icon: only the head in profile facing right, filling most of a square canvas, the record eye as the focal point. Flat solid shapes, plain dark background (#1B1B1B), no text, no border, no shadow, no gloss. It must still read clearly at 32 pixels, so use one groove ring and few details. Square, 1024 x 1024.

**3. Website header**

> Using the attached crow, wide illustration for a website header, 3:1. The crow stands on a single thin horizontal line on the right third, beak open, singing towards the left. The line continues left and bends into a simple stepped melody contour, like notes of different heights. Flat vector, same colours as the reference, dark background (#1B1B1B), orange used only for the record label and the melody line. Lots of empty space on the left for a heading. No text, no musical note symbols.

**4. Learned-lines nest (for the review screen)**

> Using the attached crow, small spot illustration: the crow leaning over a simple twig nest that holds three small vinyl records with orange labels. Flat vector, same colours, transparent background, square. No text, no sparkles.

**5. Support link ("buy me a coffee")**

> Using the attached crow, small spot illustration: the crow perched on the rim of a plain coffee cup, looking into it, one drop on the tip of its beak. Flat vector, same colours, the cup in the beak's warm grey, transparent background, square. No text, no steam swirls, no hearts.

Save results as PNG in `assets/`. The icon is the first one needed: the window still shows the UI toolkit's default icon.
