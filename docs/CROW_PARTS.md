# Making the animated crow

The crow in the app is drawn from simple shapes in code. To replace it with real artwork that still moves, each moving part has to be its own picture. This is what to ask GPT for, in order.

**How to run it**

1. Use one chat for everything, so the style stays the same.
2. Send prompt 0. Ask for changes until you love that crow. Every part is cut from it, so don't move on early.
3. Send the part prompts one at a time. If a new chat is needed, attach the picture from prompt 0 first.
4. Save each picture under the file name given, in `assets/crow/`.
5. Tell Claude the pictures are there. Claude trims them, lines up the joints, and turns them into vector shapes the app can animate.

GPT makes pixels, not vectors, and it will not line parts up exactly. That is fine: flat colours with hard edges trace cleanly, and the joints are fitted afterwards. What matters is **flat colour, no shading, whole parts, nothing cropped**.

If a part comes back with other parts attached, reply:

> Only the [part]. Remove everything else. Keep the same style, size and colours. Transparent background.

## 0. The master crow: `master.png`

> Design a crow mascot for a singing app called Corvio. Side view facing right, standing, full body, nothing cropped. Personality: a sharp, slightly cheeky singing teacher. Clever, never cute or babyish. Bold graphic shapes with a strong silhouette: big rounded head, long confident beak, sloped back, ragged throat feathers, wedge tail, thin legs with clear toes. Its eye is a large vinyl record. Flat vector style: solid colours only, hard clean edges, no outlines, no gradients, no shading, no texture, no shadow.
>
> Colours, exactly: body #4A546C, wing #30374A, tail #282E3E, a few sheen feathers on the neck and wing #4FD1B5, upper beak #F2B84B, lower beak #C98F2E, legs #8C8678, record #12151C with rim #B9BEC9, record label #F2B84B.
>
> The wing is folded at its side. The beak is closed. Transparent background, 2048 x 2048, no text, no musical notes, no headphones.

## Parts

Start **every** prompt below with this:

> Using the exact crow from the master image, same style, scale, angle and colours, draw only the part described, as if cut out of paper. Complete the areas that other parts were covering. Flat solid colours, hard edges, no shading, no shadow, transparent background, 2048 x 2048, centred, nothing cropped.

| File | Then add |
|---|---|
| `body.png` | The body, neck and throat feathers only. No head, no wing, no tail, no legs, no beak. Round off the top of the neck so a head can turn on it. |
| `head.png` | The head only, with no beak and no eye. Fill the place where the eye was with the head colour. Round off the bottom so it overlaps the neck. |
| `beak_upper.png` | The upper half of the beak only. Extend its back end a little, so it can tuck under the head. |
| `beak_lower.png` | The lower half of the beak only. Extend its back end a little, so it can hinge under the head. |
| `mouth.png` | The dark inside of the open beak, with a small tongue: one simple wedge shape in #7A2F3A with the tongue in #F07F6A. |
| `eye_record.png` | The record eye only, seen exactly from the front as a perfect circle: disc, light rim, three thin grooves, label and centre hole. Add one small light mark on the disc, so it is visible when it spins. |
| `eyelid.png` | One eyelid: the top half of a circle, slightly larger than the record eye, in the head colour. |
| `tonearm.png` | A tiny record player arm, seen from above, in #B9BEC9. It rests on the record like an eyebrow. |
| `wing_folded.png` | The wing only, folded against the body, with three clear layers of feathers. |
| `wing_raised.png` | The same wing raised and open, pointing up and forward like a conductor's arm, feathers spread like fingers. |
| `tail.png` | The tail only. Extend its front end so it tucks under the body. |
| `leg.png` | One leg only, straight, from the top of the thigh to the toes. |
| `foot_grip.png` | The same foot with its toes curled around a thin branch. Do not draw the branch. |

## How each part will move

| Part | Movement | When |
|---|---|---|
| Record eye | Spins at the song's speed | Whenever music plays; slows when you slow the song |
| Tonearm | Drops onto the record, lifts off | Play and pause |
| Eyelid | Half closed, open, squint | Resting, listening, judging a take |
| Lower beak, mouth | Opens with your voice level | While you sing |
| Head | Nods, tilts, shakes | Beat, listening, a missed line |
| Wing | Folded, then raised | Counts you in before your line |
| Body | Crouches, hops | Just before your line; when you pass |
| Tail | Flicks | On the hop |

## Extra poses, for still screens only

Each is one whole picture, not parts. Use the same style sentence as the master.

- `pose_sing.png`: Head thrown back, beak wide open, wings slightly out, singing with full force.
- `pose_nest.png`: Standing proudly over a twig nest holding three small records. For the Review screen.
- `pose_empty.png`: Peering into an empty record sleeve, one eye closed. For empty screens.
- `pose_two.png`: Two crows side by side on a wire, singing at each other, one with a teal record label. For Harmony.
- `pose_mic.png`: Holding a studio microphone in one foot, looking at it with suspicion. For microphone problems.
