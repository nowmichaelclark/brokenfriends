# Look tour, mouth check, swim check and hill camera check

This file is part of what the build is now (`game/README.md`). It tells how these checks work today. The other debug tools are in `debug-tools.md`.

## Look tour (S-215)

- **Start.** `tools/look-tour.sh` (Intel GPU, full screen, 1080p), or
  `-- --bf-test=look-tour` with `--bf-look-seeds=1,7,42`,
  `--bf-look-kinds=a,b` and `--bf-look-out=DIR`. `BfLookTour` is the node;
  `rust/game/src/playtest/look.rs` picks the views (pure, seeded, with
  unit tests).
- **Kinds (30).** steep and flat shore (each also from the bank), river
  mouth, rapids, tall fall (also from 40 m), cave mouth (also from above, and the close lip `cave_rim`, S-186),
  tunnel, deep chamber, the chamber of the Cave tour, the 11
  obstacle types, smoke wall, the bear swimming in a lake (S-163, 1.6 m), bear near (2.2 m) and far (30 m), wide view.
  A kind that a zone does not have is listed as missing in the report.
- **At each view.** The camera stops. The overlay and the stamina ring
  hide, and the bear hides (except in the three bear views). The tour
  waits at least `settle_seconds` and until the cave queue is empty, then
  saves a full picture, 5 burst frames (960 px, JPEG) and a caption.
- **Numbers** in `report.md` and `report.json`: mean brightness (0 to
  255) and the largest change between two burst frames. Limits are data
  in `look.rs` (`kinds()`): the deep chamber, the tunnel and the
  chamber must be dark; the still kinds must not move. `HIDDEN`: for an
  obstacle or a bear view, the ground hides the subject from every eye
  that the tour tried (8 directions, 4 heights; S-246).
- **A place (S-245).** `--bf-look-at=seed,x,z,yaw,pitch[,height]` (more places after a `;`) makes
  one picture (`free.png`): yaw 0 looks to -Z, yaw 90 to -X, pitch up is
  positive, the height is above the ground (default 1.5 m).
  `--bf-look-mark=DIR,N` uses mark N of an unzipped playtest (the seed,
  the camera and the bear; a mark keeps the camera direction since
  S-245). `--bf-look-bear=x,z` puts the bear there.
- **Render time.** `tools/look-tour.sh --time 60` (`--bf-look-time=60`) draws
  each view 60 times more and gives the middle and the least render time. Run
  two builds in turns, and compare the least time of each view. One run can be
  15% off on a cloud machine.
- **Parts off.** `--bf-look-hide=fog,dust,Water` turns parts off for the
  run: `fog`, `sky`, `ambient`, `sun`, `dust`, or a node name.

## Mouth check (S-187)

- **Start.** `godot --headless --path game --fixed-fps 60 -- --bf-test=mouth-check --bf-mouth-seeds=1,7,42`
  (`--bf-mouth-out=FILE`). `BfMouthCheck` (`rust/game/src/mouth_check.rs`).
  For each seed: the bear floats in the largest lake, the line runs, and
  after 2.5 s the bear must not swim, must stand on the ground within 32 m
  of the mouth, the mouth must be in view, and the fur must still be wet. With the caves off the line
  must do nothing. The exit code is 1 on a fault. About 1 min.
- The unit test `a_landing_in_front_of_the_nearest_mouth_is_dry_flat_ground_on_seeds_1_7_42`
  (`rust/worldgen/src/caves/tests.rs`) checks the pick without Godot.

## Swim check (S-163)

- **Start.** `godot --headless --path game --fixed-fps 60 -- --bf-test=swim-check --bf-swim-seeds=1,7,42`.
  Options: `--bf-swim-kinds=lake,thick,river`, `--bf-swim-trace=1` (the bear
  twice each second) and `--bf-swim-out=FILE` (Markdown). `BfSwimCheck`
  (`rust/game/src/swim_check.rs`) is the node. The exit code is 1 if a check
  fails.
- **Known.** The river fails on seeds 1 and 42 (the float line is 0.09 m and
  0.06 m low in a fast river), also before S-170.
- **Cases.** For each seed it drops the bear 0.5 m above the deepest place of
  the largest lake near the centre, of the thickest deep body (viscosity 0.5
  or more) and of the fastest calm river place. The bear uses
  `set_test_input` on `Bear`: a fixed push in the world, not the gamepad.
  - *lake:* floats 4 s with no push (float line within 6 cm, the fur is
    wet), paddles to the nearest shore (24 directions) and gets out within
    150 s, then the fur dries in 75 s.
  - *thick:* the same, but only 10 s of paddle: it tells the paddle speed.
  - *river:* floats 3 s with no push: it tells the drift against the flow.
  - *dive* (S-170), in the lake and in a cave pool: 3 s down, 3 s along with
    no button, then up. It must get 2 m deep (or to the bed), not through
    the bed, swim 1 m under the water and float again within 12 s.
- **Limits.** A river place has no drop of 0.8 m or more in the next 16 m;
  a seed may have no such place. The current of a narrow river bumps the
  bear against the banks, so the drift is lower than the flow.

## Hill camera check (Mikey, 2026-12-23)

- **Start.** `godot --headless --path game --fixed-fps 60 -- --bf-test=hill-camera --bf-hillcam-seeds=1`
  (about 1 min for each seed). Options: `--bf-hillcam-kinds=slope,foot`,
  `--bf-hillcam-places=N` (default 3 of each kind), `--bf-hillcam-out=FILE`
  and `--bf-hillcam-limit=N`. `BfHillCameraCheck`
  (`rust/game/src/hill_camera_check.rs`). The exit code is 1 on a fault.
- **Places.** A slope of 35 to 48 degrees, the foot of a steep hill and a
  rock form. Then a wall that the bear hangs on, a cave wall, a shore and a
  lake. The places are the same in each run.
- **Views.** The camera stands on the side of the hill, then on the three
  other sides. It looks at -30, 0, 20, 40 and 60 degrees. Then it turns
  slowly from down to up on the side of the hill.
- **A fault** is a look more than 3 degrees from the asked one. A camera in
  the ground, in a shape or in the bear is a fault too. The report also gives the
  distance to the look point and the largest jump in one frame.
- **Pictures.** `--bf-hillcam-shots=DIR` in a window saves the five views on
  the side of the hill, and only those.
- **Limits.** The bear stands or hangs still. The bot (`tools/bot-run.sh`)
  tests the camera in motion.

## Bear studio

- **Start.** `tools/bear-studio.sh --look game --look stiff=limb_bend_deg:0 --out DIR`.
  `BfBearStudio` (`rust/game/src/bear_studio.rs`) makes a floor, a wall of 80
  degrees and a ramp of 40 degrees above the start point. The real bear stands,
  walks, jogs, climbs, crawls, falls and tumbles there, with lost and torn limbs
  and with wet fur. The follow camera then films it on the real ground.
- **Bodies.** `game` is the bear of the game. `NAME=VALUE:NUMBER,...` sets
  exported values of `BfBearModel` (`--bf-bear=`). A JSON file gives sizes of
  `bear_shape::Recipe` (`--bf-bear-sizes=`). Neither needs a new build.
- **Limits.** It needs a window. About 5 min for each body in a cloud
  container. It gives no speed numbers.

## Bear sight

- **Start.** `godot --path game --resolution 1280x720 --fixed-fps 60 -- --bf-test=bear-sight --bf-sight-seed=1 --bf-sight-out=DIR`
  (`rust/game/src/bear_sight.rs`). It finds places on a zone: each kind of
  ground in the sun and in the shade, the foot of a wall, a rise against the
  sky, caves and deep water. It takes a picture of each from the follow camera.
- **The report** gives how much the bear differs from the picture around it,
  and the part of its outline that is lost.
- **Compare.** `--bf-sight-sets=sheen:0;fur_colour:#945e3c` tries other values
  of `BfBearModel` at the same places. `--bf-sight-places=slope,sky` takes only
  some places. `--bf-sight-at=X,Y,Z,HEADING` adds a place of your own.
- **Use `--bf-recipe=seeded`** for a check of colours: each seed has its own
  ground and smog. Without it, all seeds have the plain ones.
  `--bf-sight-near=1` adds a near picture of each place.
- **Limits.** The numbers see only the outline, not the light and dark sides
  that make the bear easy to find, so look at the pictures too. It needs a
  window. About 2 min for each seed in a cloud container.

## Bear course (Mikey, 2026-12-30)

- **Start.** `tools/bear-course.sh OUT` (scores), `--compare OLD_OUT` (two
  builds side by side), `--film` (clips). `BfBearCourse`
  (`rust/game/src/bear_course.rs`) is the node. The cases, the stage and the
  script language are in `rust/game/src/playtest/course.rs`.
- **Cases.** 80 short runs. The ten `rope_...` cases need a build with the
  rope; other builds skip them. A built stage over the zone has a flat floor,
  drops, a gap, steps, slopes, a wall and a face with little grip. The water
  cases use the largest lake with a built jetty, and `real_...` cases use
  the ground of seeds 1, 7 and 42. Some bears have lost limbs, and the
  `chain_...` cases join many moves.
- **Input.** Events of a gamepad, with a fixed camera look. A step of a
  script ends when the bear is there (`@climb`, `@land`), so a faster bear
  still gets the same course. Try your own: `--script "wall|r|f+jog @climb; f 1"`.
- **Numbers.** The head of `tools/bear_course_table.py` explains each one:
  sudden moves of a part, sliding soles, limbs in the ground, the answer to
  the input, the speed before and after, time without control.
- **Limits.** It reads the nodes by their names (`Body`, `LeftLeg`). The
  places of the real cases move when the zones change, so compare those only
  between builds with the same zones. The numbers do not say that a move
  feels good.

## Bear trips (Mikey, 2026-12-30)

- **Start.** `tools/bear-trip.sh OUT --seeds 7,22` (two trips for each zone, one
  careful and one reckless), `--cave 7` (through a cave), `--list` (what a zone
  has), `--film`, `--cost`. `BfBearTrip` (`rust/game/src/bear_trip.rs`) is the
  node, and `rust/game/src/playtest/trip.rs` has the player.
- **The player.** A bot goes from one thing in view to the next: a top, a
  waterfall, a lake, a rock form, an edge. It finds its way over the land with
  the taste of its style. The careful one plants the spike before an edge and
  rests. The reckless one runs, slides, leaps and throws the rope in the fall.
  It uses the events of a gamepad and the play camera, also the right stick.
- **Numbers.** The head of `tools/bear_trip_table.py` explains them: how much
  the bear moves, dead stops, stuck and dull times, throws that find nothing,
  lost limbs with what came before, and the time in which the camera does not see
  the bear.
- **Limits.** The bot is not a person. It keeps away from the obstacles. It can
  try a bad way for some seconds, so look at the film before you call a place
  bad. The numbers do not say that a trip is fun.

## Touch check (Mikey, 2027-01-01)

- **Start.** The bear course and the bear trips always write `touch.tsv` in the
  folder of a run (`--bf-touch=FILE`, node `BfTouchCheck`, `touch_check.rs`).
  `tools/touch-table.py FILE...` adds them up.
- **What it finds.** In each step, a part of the drawn bear that is more than
  2 cm in the rock, the drawn rope in the ground or in a body, and a rope
  through the head: how long, how deep, where, and in what.
- **Limits.** It reads the meshes with straight legs, but the shader bends the
  knees, so a leg on a slope reads up to 13 cm where the film shows none. Some
  cm of an ear or a paw in a roll are normal for a soft bear.
