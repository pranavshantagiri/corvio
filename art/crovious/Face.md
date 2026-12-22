# Crovious • Phase 3
The two feathers in the master stay together as one hinged crest. Replace both Phase 2 head layers with the new a1 variants to avoid doubling the crest. Keep the full rig.json and this asset folder together.

## Motion
- Idle holds still. The vinyl remains visible.
- Listen raises a10_crest clockwise up to 15 degrees around (550,215). Ease up over 300 ms and back over 440 ms. Keep it up through the phrase. Record rotation follows playback.
- During a vocal cue, rotate a11_throat up to 7 degrees counterclockwise around (780,607). Use a smoothed vocal level from 0 to 1. Keep it extended during held notes and relax on release. Upper and lower beak angles use the same level times −18 and +20 degrees respectively.
- The GIF is a timed demonstration with a short and a held note. Both views show the same motion. There is no live audio input.

For a standalone portrait draw crest, throat, head, then the facial layers. The full-body preview retains the master body. Use the joined resting outline when the crest is down to preserve exact edge smoothing. The independently rendered pieces can differ by a fraction of a pixel at the seam.

## Reference renderer
The optional Node module pose.cjs returns SVG inner markup. Call require('./pose.cjs')({full:true, listen:1, arm:18, spin:90}) for listening or use {full:true, voice:1, happy:true, arm:0} for singing. Use viewBox="-26 0 1280 1280" for full and "310 10 840 840" for a portrait. Voice and listen take 0 to 1. Arm and spin are clockwise degrees. The demo poses are in examples.

## Vinyl and beak
Draw head, record, expression, optional tonearm, lower bill and upper bill in that order. Each PNG is 2048 square. Draw the entire PNG in its rig.json viewBox [left, top, width, height] in master coordinates. Use one uniform scale for the assembled face. Each pivotPx is local to its PNG.

- Idle uses a6_eye_record. For a blink, keep a6_vinyl_base at the same position and overlay a7_blink for an instant. For singing use the base with a8_happy. Only the centre mark changes. The spinning base and stationary mark are separate.
- For a smooth blink let b run from 0 to 1 and back. Relative to the spindle, draw a quadratic curve from (-24b,0) through (0,18b) to (24b,0) with round caps and width 22−11b. Use the regular centre dot at zero. For happy use -32b as the control point height.
- Park a9_brow at 0 degrees. Cue at 18 degrees clockwise around (552,225) as playback starts, then rotate the record around its centre using playback time. Stop rotation on pause and return the arm.
- Poses give upper and lower bill angles clockwise around (786,479), followed by 0 for normal or 1 for happy. Use a1_head_open and a3_beak_lower_open for talking and singing. No mouth fill.
