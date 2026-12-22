# Crovious: image prompts

Every moving part is its own picture, so the app can turn, open and swap parts to make any pose. No pose is drawn whole.

## How to do it

1. Use one GPT chat for everything, so the style stays the same.
2. Make the **master** first. Ask for changes until you love it, because every part copies it.
3. Send one part prompt at a time. In a new chat, attach the master first.
4. Name each picture as shown and send them to Claude, or put them in `assets/crow/`.

Send the **master and Set A** first. They are enough for his face on the start screen. Set B gives him a moving body.

Claude does the rest: removes backgrounds, matches sizes, lines up the joints and turns the pictures into shapes. Parts don't need to line up when you send them.

**A good part has:** one part only, nothing cropped, flat colour, clean edges, and its hidden end drawn in full.

If other parts sneak in, reply:

> Only the [part]. Remove everything else. Same style, angle and colours. Transparent background.

If the background isn't transparent, ask for a plain bright green `#00FF00` one instead.

## Master: `master.png`

> Design a crow character called Crovious, the mascot of a music app. Side view facing right, standing upright, whole body visible, nothing cropped. Personality: sharp, dry and a little smug, like an old record shop owner. Not cute, not babyish. Bold shapes with a strong silhouette: large rounded head, long confident beak, sloped back, ragged throat feathers, wedge tail, thin legs with clear toes. His eye is a vinyl record: black disc, thin light rim, cream label, small black centre hole. The wing is folded at his side. The beak is closed.
>
> Flat vector style: solid colours only, hard clean edges, no outlines, no gradients, no shading, no texture, no shadow.
>
> Colours, exactly: head and body #3B3D45, wing #2A2C33, tail and far feathers #1F2126, a few sheen feathers on the neck and wing #9A8FC4, upper beak #F2B84B, lower beak #C98F2E, legs #8C8678, record #0B0B0C with rim #9A9A9E, record label #ECE3DC.
>
> Transparent background, 2048 x 2048. No text, no musical notes, no headphones, no hat.

The record eye matches the app's logo.

## Before every part

Paste this first, then add the line from the table.

> Using the exact crow from the master image, with the same style, angle and colours, draw ONLY the part described below, as if it were cut out of paper. Draw the areas that other parts were covering. Extend the end that joins the body with a smooth rounded overlap, so it can turn like a paper puppet. Flat solid colours, hard edges, no outline, no shading, no shadow. Transparent background, 2048 x 2048, centred, large, nothing cropped, no other parts.

## Set A: the face

| File | Add this |
|---|---|
| `a1_head.png` | The head only. No beak, no eye, no neck feathers. Fill the place where the eye was with the head colour. Rounded bottom edge. |
| `a2_beak_upper.png` | The upper half of the beak only. Its back end continues, to tuck under the head. |
| `a3_beak_lower.png` | The lower half of the beak only. Its back end continues, to hinge under the head. |
| `a4_mouth.png` | The inside of the open mouth only: one dark wedge, #4A1F27. No tongue, no beak. |
| `a5_tongue.png` | The tongue only: one simple curved shape, #D9705F. |
| `a6_eye_record.png` | The record eye only, seen straight from the front as a perfect circle: disc, light rim, three thin grooves, cream label, centre hole. Add one small light mark on the disc, so it is visible when it spins. |
| `a7_eyelid_upper.png` | The upper eyelid only: the top half of a circle, slightly larger than the record eye, in the head colour. |
| `a8_eyelid_lower.png` | The lower eyelid only: the bottom third of a circle, slightly larger than the record eye, in the head colour. |
| `a9_brow.png` | The eyebrow only: a small record player arm seen from above, in #9A9A9E. |
| `a10_crest.png` | Three ragged feathers from the top of the head only, joined at their base. |
| `a11_throat.png` | The neck and ragged throat feathers only, as a collar that sits under the head. Rounded top and bottom. |

## Set B: the body

| File | Add this |
|---|---|
| `b1_body.png` | The body only. No head, neck, wing, tail or legs. Rounded where the neck joins. |
| `b2_wing_folded.png` | The whole wing only, folded, with three clear layers of feathers. |
| `b3_wing_upper.png` | The inner third of an open wing only, from the shoulder to the elbow, lying horizontally. Rounded at both ends. |
| `b4_wing_middle.png` | The middle third of an open wing only, from the elbow to the wrist, with its feathers hanging down. Lying horizontally, rounded at both ends. |
| `b5_wing_tip.png` | The outer third of an open wing only, from the wrist outwards: five long feathers, slightly spread like fingers. Rounded at the wrist. |
| `b6_tail.png` | The tail only. Its front end continues, to tuck under the body. |
| `b7_thigh.png` | The feathered upper leg only, in the body colour. Rounded at both ends. |
| `b8_shin.png` | The thin lower leg only, straight and vertical, with no foot. Rounded at both ends. |
| `b9_foot_flat.png` | One foot only, standing flat, three toes forward and one back. Rounded at the ankle. |
| `b10_foot_grip.png` | The same foot only, toes curled as if holding a thin rod. Do not draw the rod. |

The second leg and the far wing are the same pictures, drawn darker behind the body.

## Joints

| Part | Turns at | Sits |
|---|---|---|
| Upper and lower beak, tongue | Corner of the mouth | Under the head, over the mouth |
| Record eye | Its centre hole | Over the head |
| Eyelids | Eye centre; slide shut | Over the eye |
| Brow | Its back end | Over the eyelids |
| Crest | Its base | Behind the head |
| Head | Base of the skull | Over the throat |
| Throat | Top of the body | Over the body |
| Wing: upper, middle, tip | Shoulder, elbow, wrist | Over the body |
| Tail | Its front end | Behind the body |
| Thigh, shin, foot | Hip, knee, ankle | Behind the body |

## Check: poses made from the parts

| Pose | Parts that move |
|---|---|
| Idle | Eyelids blink, crest and throat rise with his breath |
| Talking in the text box | Lower beak, tongue |
| Music playing | Record eye spins, head nods |
| Curious | Head tilts, brow lifts, crest rises |
| Unimpressed | Upper eyelid half shut, brow down |
| Pleased | Lower eyelid up, head back |
| Cawing | Both beak halves, mouth, tongue, throat, head back |
| Asleep | Eyelids shut, head down, crest flat |
| Waving | Folded wing swaps for upper, middle and tip |
| Flying in | Open wing beats, legs tuck, tail spreads |
| Hop and land | Thigh, shin, foot, tail |
| Perched on the text box | Gripping foot swaps for the flat one |
