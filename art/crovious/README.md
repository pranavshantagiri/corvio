# Crovious • Phase 5

This cumulative set includes the approved face, folded and open wings, and the independent legs. Use the updated B1 torso with B7 thighs. The original thigh contours have been removed from the moving torso so they cannot appear twice. The joined outline remains the resting reference.

## Use
The Node renderer has no package dependencies. Run node check.cjs in this folder for the leg tests. Example code for a single success hop

    const pose = require('./pose.cjs')
    const hop = require('./hop.cjs')
    const art = pose(hop(secondsSinceSuccess))

Wrap the result in an SVG with viewBox="-106 -120 1440 1440". Play once per success. The GIF loops for review. The crouch takes 150 ms, takeoff takes 90 ms, the ballistic arc takes 360 ms and the landing settles at 880 ms. The crest and tail react slightly. The wings remain folded.

Use pose({perch:true}) for a text box edge. In master coordinates the example edge runs from y=1105 to 1138. Draw it behind the bird. The toes are an independent layer and the bar is absent from the transparent examples/Perch files. The body settles 16 units lower so the feet grip at equal height. Perch and hop are separate states.

## Parts and joints
The PNGs are transparent 2048 squares. Place each at its rig.json viewBox rectangle. Each pivotPx is measured from the top left of the corresponding PNG. Master coordinates are shared across the SVGs. The near and far thigh, shin and flat foot have slightly different contours to preserve the original perspective. Both legs use the same grip sprite.

Draw the tail, far shin and foot, near shin and foot, thighs, torso, face and wing in order. pose.cjs solves each leg from its hip and ankle positions while preserving both segment lengths. Foot rotation and tuck apply only in the air. Use articulated:true to inspect the split rig at rest. The normal resting pose uses the joined master to keep edge smoothing identical.

See Face.md and Wings.md for earlier controls. The previous body renderer is now upper.cjs. The Phase 4 folded-wing cue remains available with pose(count(beat)). The preview GIF and PNG are demonstrations, not an integration with the Corvio audio engine.
