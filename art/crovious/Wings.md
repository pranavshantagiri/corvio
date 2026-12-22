# Crovious • Phase 4

The GIF demonstrates a four-beat vocal count-in at 100 BPM. The folded wing lifts once during the fourth count and settles at the entrance. The beak stays shut for the singer. The optional extended pose uses overlapping flight feathers. The beat strip is a timing reference for this preview. No audio or app integration is included.

## Assets
Use this folder as a complete set through B6. Each part has a transparent 2048 square PNG and editable SVG. All coordinates in rig.json refer to the approved master. The first two viewBox numbers position the PNG and the next two set its size. Use pivotPx to locate the joint inside a PNG. Keep one uniform scene scale. Use the wider examples/Prepare.svg viewBox for the outstretched wing.

From back to front draw B6 tail, original legs, B1 torso, crest, throat, head and face details, then either B2 or B5, B4 and B3. The tail base includes a hidden overlap. The folded wing contains the original two colour regions. The five outer feathers share one wrist pivot. The open wing is new artwork inferred from the folded design.

## Motion
Load pose.cjs with Node. It returns SVG inner markup. Wrap it in an SVG element with viewBox="-240 -95 1470 1470" for the entire gesture. Angles are clockwise in degrees. For instance

    const pose = require('./pose.cjs')
    const count = require('./count.cjs')
    const beat = (playbackSeconds - firstCountSeconds) * bpm / 60
    const markup = pose(count(beat))

Call during the count-in. The beat position is zero at count one, 3 at count four and 4 at the first sung note. Call from the first beat through beat 4.35. Use voice only for a separate singing animation. The four beat labels and SING in the GIF are separate from the crow.

For custom poses pass angles as [upper, middle, tip] in absolute screen angles. Use null for the folded wing. Rotate the entire chain at the shoulder, then the outer two parts at the elbow by middle minus upper, then the tip at the wrist by tip minus middle. Reach controls foreshortening as the outer feathers tuck under the folded wing. Keep reach at 1 outside the transition. TailAngle is supplied as tailAngle and is independent. The tail stays still in the count-in.

The default renderer keeps the joined outline and original tail at rest to preserve edge smoothing. Switch on separate with pose({separate:true}) to use B1 and B6 independently, including their hidden overlaps. Tiny edge differences are possible in that mode. The legs still use the original master paths. See Face.md for earlier eye and throat controls. The earlier portrait renderer is now named face.cjs.
