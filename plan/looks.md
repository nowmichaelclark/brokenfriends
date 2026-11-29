# Looks: what a correct picture shows

Status: S-216 (2026-11-29). The look review (`.claude/skills/fix/review.md`)
reads each picture of the look tour (`tools/look-tour.sh`) against this file.
One section for each group of kinds. A fault is a thing that is wrong in the
picture, not a thing of taste. Taste goes to Mikey.

## All kinds

Must be true: 1 m is 1 m (the bear is 0.40 m tall), the ground is
continuous, and the smog makes far things paler and softer.

Faults to look for:
- **Square or stepped edges** where an edge must be soft or follow the ground:
  straight lines on a grid, stair steps, a saw-tooth outline.
- **Gaps and holes:** sky, background colour or black through the ground, a
  wall or a seam. A thin line of light between two parts.
- **Floating or buried things:** a rock, a prop or a shape above the ground
  with a gap under it, or cut by the ground at an odd height.
- **Wrong fog or light:** a bright patch with no source, fog in the wrong
  colour or at the wrong distance, a glow where it must be dark, a dark
  patch where it must be lit.
- **Z-fighting:** two surfaces flicker or show stripes where they overlap.
  Compare the 5 burst frames.
- **Popping:** a block, a tile or a group of props is there in one burst
  frame and not in the next, or has a hard edge of detail.
- **Camera in a shape:** a large flat area of one colour at the front, the
  ground seen from under it, or a shape cut open by the near plane.
- **Subject not in view:** the thing of the kind is behind a crest, out of
  the frame or too small to read. This is a fault of the tour view.
- **Stretched or wrong texture:** smears on steep faces, one colour where
  the ground must vary, a repeat pattern that a player sees at once.

## Water (shore_steep, shore_flat, river_mouth, rapids, tall_fall)

- **Shores:** the water edge follows the shape of the bank in a smooth,
  natural line. Faults: a straight or square edge on a grid of 1 to 2 m, or
  a hard line where the depth is near zero. Also a gap between a bank and
  the water, or water over a bank (a flat plate that covers a slope).
- **River mouth:** the river joins the lake with no step, no wall of water
  and no gap. Both levels agree at the joint.
- **Rapids:** white water where the river drops. The banks follow the
  ground. Faults: a hole in the water, a water wall at the side.
- **Tall fall:** a curtain from the lip to a pool with mist at the foot.
  Faults: a gap between the curtain and the rock, a curtain that ends in
  the air, a pool that is not level.

## Caves (cave_mouth, cave_rim, tunnel, deep_chamber, chamber_tour)

- **Cave mouth:** a dark opening in a hill. The rim looks like the ground.
  Faults: a gap or sky in the rock, a rim with a different colour or
  texture, a hard ring around the opening. `cave_rim` (about 10 m, low)
  shows the lip: the patch of rim mesh must have the colour and grain of
  the terrain around it. A pale grey patch means the fog colour is wrong.
  A thin dark line along the terrain edge is known (row S-253).
- **Tunnel, chamber:** rock walls. The light is less with each metre from
  the mouth, and the far end is dark.
- **Deep chamber** (far from every mouth): almost black. Only near rock can
  show.
- Glowing minerals (small amber and cyan spots on the rock) are by design.
  A glow with no rock under it, or a large glowing plate, is a fault.
- Faults in all three: light with no source (a bright fog, a glow, a light
  band), holes or seams in the walls. Also an outside thing that shows in
  the rock: the smoke wall cards, the sky, dust, mist, far ground.
- The tour limits of brightness (`look.rs`) are 120 for the tunnel,
  90 for the chamber and 60 for the deep chamber. They catch only a very
  bright picture: read the picture too.

## Obstacles (the 11 `obstacle_*` kinds)

- The obstacle sits on the ground and a player can read what it is.
- Faults: a part above the ground with a gap under it, a part sunk in the
  ground or in a rock, two obstacles in one place.
- Faults: a shape too large or too small for its real size, a gap between
  the obstacle and the ground around it (crust, sand).
- Faults: a moving part (gust, vent, updraft) with hard card edges.

## The rest (smoke_wall, swim_lake, bear_near, bear_far, wide)

- **Smoke wall:** a tall dark wall of smoke at the edge of the zone, soft
  at its foot. Faults: hard card edges, a straight top line, cards that
  cross the ground.
- **Swim lake (S-163):** the bear floats in the deepest place of the largest
  lake near the centre, seen from 1.6 m. The head, the ears and the back are
  above the water, the legs and arms under it, and the wet fur is darker and
  flatter. Faults: the bear sunk to its head or standing on the lake bed, a
  gap of sky between the bear and the water, dry fur after the swim started,
  a water plane that cuts through the body.
- **Bear near, bear far:** the bear stands on the ground with four limbs,
  no gap in the fur, and is clear at 30 m. Faults: the feet in the ground or
  above it, the bear lost in a fog patch.
- **Wide:** ground, smog and fog look right to the horizon. Faults: holes,
  popping blocks, sky in the ground, a hard line where the detail ends.

## The reference set (pictures that Mikey approved)

`tools/look-review.sh NEW --ref release` compares a new tour with
`look-reference.zip` on the `game-latest` release and lists the views that
changed. The zip is not in the repo. Mikey has approved no picture yet
(2026-11-29), so the zip does not exist. A lead makes it so:

1. Mikey looks at the contact sheets of a tour (a play row) and says which
   kinds look right.
2. The lead puts only those pictures in the zip, with `approved.txt` (the
   date, the commit of the build, the kinds):
   `cd TOUR && zip -r look-reference.zip approved.txt */KIND.png ...`
3. `gh release upload game-latest look-reference.zip --clobber`. The game
   build keeps other assets on the release.
4. Write the date and the kinds in `decisions.md`, with Mikey's name.

A changed view is not a fault by itself. The lead reads the difference
picture, and asks Mikey if the change is to his taste.
