# Debug and test tools

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

- **`BfDevMenu`** is the dev menu (R13, S-113). On the gamepad, hold
  Back for 0.6 s. On the keyboard, push F10. The D-pad (or the arrow
  keys) chooses and changes, A (Enter) does, B (Esc) goes back. While
  the menu is open, the bear and the cameras ignore the input.
  - **Main page:** fly camera on or off, overlay on or off, new zone,
    seed (left and right change it, A makes that zone), view distance
    (from the smog, 300, 800 or 3000 m), the "Limbs" page, "Save
    playtest" and the "Tests" page. The last items: water, next
    obstacle, scatter, **Caves** (on or off, `set_caves_enabled`) and
    **Go to the nearest cave mouth** (S-187, `BfCaves::go_to_nearest_mouth`).
    The mouth line puts the bear on dry, flat ground 3 to 26 m in front
    of the nearest mouth (out of a tunnel, or beside a shaft), looking at
    it. The pick is plain Rust (`caves/landing.rs`, `Caves::nearest_landing`);
    a mouth with no spot is skipped. `Bear::go_to` ends a swim; the wet
    fur stays. With the caves off the line does nothing.
  - **Recipe line** (S-219, the last item): "plain" or "seeded". A
    makes the zone again. A line under the list shows `describe()` and
    the version. Command line: `--bf-recipe=plain|seeded`.
  - **Limbs page.** A takes a limb away or gives it back. These are
    the keys 1 to 4 for the gamepad (`set_limb()` on the bear). "Give
    back all limbs" is the key 0 (`restore_limbs()`).
  - **Save playtest** calls `save_playtest()` on the `bf_recorder`
    group. The recorder writes the report and the zip, and the
    recording goes on.
  - **A tap of Back is a mark.** A hold of 0.6 s is free for the menu.
  - **The fly camera works on the gamepad.** The left stick moves, the
    right stick looks, the triggers go down and up, and the right
    shoulder button goes faster.
- **`BfTestRunner`** runs the tests of the "Tests" page (S-113). Each
  test flies a test camera along a fixed path: a closed polygon of 8
  sides around the centre of the zone (radius 500 m, 60 m/s, 25 m above
  the ground). The runner measures each frame and writes one row for
  each part of the path (fps, 1% low, p95, worst frame, draw calls,
  primitives, render time) into the `## Tests` section of `report.md`
  and into `tests/*.json` in the zip.
  - **Benchmark:** the path over seeds 1, 7 and 42.
  - **Water view** (S-160): for seeds 1, 7 and 42, the camera stops at
    the largest lake within 580 m of the centre. It is 4 m above the
    water near the shore and looks across the longest stretch of water,
    toward the centre of the zone. Then (S-162) it stops 3 m above a
    river, about 14 m below a rapid within 580 m of the centre, and
    looks up the river at the rapid. It uses the largest river that has
    a rapid of 1.2 m or less there. Each view lasts 6 s; the numbers start after 2 s.
    Then (S-165) it stops 15 m from the tallest and from the widest fall
    within 580 m of the centre (2.5 m above the pool, looking at the
    middle of the curtain). A zone without such a fall skips the view.
  - **Cave tour** (S-164): for seeds 1, 7 and 42, the camera flies at
    10 m/s from 50 m outside the widest hillside mouth to the mouth,
    down the tunnels to the widest chamber within 400 m, once around it
    and back. The parts are outside, tunnel, chamber and back. A second
    table gives the cave chunks of each part: meshes shown, collision,
    the largest queue, the CPU ms of the cave work and the hitches
    (frames of 50 ms or more). The recorder saves a screenshot at the
    mouth, in the chamber and on the way back.
  - **Water draw calls.** Each test row has `water draws`: the water
    meshes in the view of the camera.
  - **Draw distance test:** the path over seed 7 at the view distances
    300, 800 and 3000 m, and at the distance of the smog (the normal
    game).
  - **Stop.** B or Esc stops a test. The result so far is saved. After
    a test, the camera, the seed and the view distance go back.
  - **While a test runs,** the recorder takes no screenshots and marks
    its hitches as "loading", so they do not disturb the numbers.
  - **From the command line** (cloud, CI): `-- --bf-test=benchmark`,
    `-- --bf-test=draw-distance`, `-- --bf-test=water-view` or
    `-- --bf-test=cave-tour` starts the
    test when the first zone shows and quits the game at the end. Add
    `--bf-record` for a recording without a window. Add `--bf-water=off`
    to measure the same views without water, or `--bf-waterfalls=off`
    without the falls (run each setting in a new process). The report
    writes the settings ("water on", "waterfalls on").
- **`BfAutoplay`** is the autoplay bot (S-133, `plan/diagnostics.md`,
  `rust/game/src/autoplay.rs`). It plays the bear through virtual
  gamepad input: it sends joypad events to Godot (left stick, A, B and
  the right shoulder button), as a real gamepad does. Thus it tests the
  real controls. Only the teleport at the start of a task and the limb
  changes use the dev tools (`go_to`, `set_limb`).
  - **Tour.** On each seed, 16 tasks in about 3.5 minutes of game time:
    a jog to a point 70 m away, a climb of the nearest steep face (more
    than 58 degrees), a jump off the nearest ledge (a drop of 1.2 m or
    more), one obstacle of each of the 11 types (`go_to_next`, as F6;
    the bot crosses the stepping stones, jumps in the updraft, jogs
    through the thorns and over the teeth, and waits under the rocks), the smoke
    edge (in, out, in again, then stand until death), and the limb sets
    one leg, no legs and one arm.
  - **Wander.** Seeded random input: a new stick direction each 0.6 to
    3 s, jog, jumps and let-go. Each 40 s, the bear goes to a new random
    place, sometimes with one limb less.
  - **What it counts.** A bear below the ground (`through_ground`, more
    than 0.3 m below the heightmap, not on a wall), a bear that the
    game put back on the ground from 0.5 m or more below it, small
    put-backs (less than 0.5 m), stuck, climb loops, grabs, jumps,
    deaths and the obstacle events. For 2 s after a teleport or a
    restart, a bear below the ground counts only as "after teleport":
    Terrain3D makes the collision near the camera only.
  - **Camera.** The bot has its own camera probe (the same rules as
    the recorder, not for 2 s after a teleport). The table has the
    columns "Camera in ground" (the camera or its near plane below
    the floor), "Camera in shape" and "Camera blocked", and a "Camera"
    part lists the worst places of each seed (the seed, the place of
    the camera and of the bear, the task). The bot turns the camera
    with the right stick (S-237): a slow full turn at the start of
    each task (low in the first half, high in the second), and seeded
    random turns in 40% of the wander segments. `--bf-camera-limit=N`
    fails the run when the clips through the ground or a shape pass N
    (`blocked` does not count). Without it, the clips are only counted.
  - **The report.** One row for each seed and one line for each task:
    did it reach what it expected (for example a "grab" in the climb)?
    A missed task does not fail the run. The text goes into
    `report.md` ("Tests") and the data into `tests/*.json`.
  - **Dev menu.** "Tests", then "Autoplay tour" plays seeds 1, 7 and 42
    (about 9 minutes with a window). Esc or the Start button stops it.
    B does not stop it, because B is a button of the bot.
  - **The recorder** records the run like a normal playtest, with
    screenshots and the events `autoplay:<task>`.
  - **From the command line:** `-- --bf-autoplay=tour` (or `wander`),
    `--bf-autoplay-seeds=1,7,42`, `--bf-autoplay-minutes=3` (wander,
    for each seed) and `--bf-autoplay-out=<file.md>` (also writes a
    `.json`). The game quits at the end. The exit code is 1 if the
    bear fell through the ground or a zone did not load. Add
    `--fixed-fps 60` to a headless run: the game then runs faster than
    real time. In the cloud container, the tour of 3 seeds takes 43 s.
  - **Cost.** Nothing when it does not run. The search for a face or a
    ledge reads the Rust heightmap once for each task.
- **`BfDebugOverlay`** shows fps, frame time, draw calls, primitives,
  video memory, the seed and the state of the bear (walk or climb,
  slope, grip, slide speed, stamina). Push F3 to show or hide it.
- **`BfFlyCamera`** is a debug camera. Push F2 to use it, and F2 again
  to go back. Hold the right mouse button to look. Move with W, A, S,
  D, Q and E. Hold Shift to go faster. The bear does not move while
  this camera is active.
- **`BfRecorder`** is the playtest recorder (R22,
  `plan/diagnostics.md`). It is always on when the game has a window.
  - **Files.** It writes `session.json` (build, hardware, settings,
    zones, `recipe`; `report.md` shows it at the top), `samples.jsonl` (one line each second), `events.jsonl`,
    `frametimes.json` (all frame times in bins of 0.1 ms), `shots/`
    (JPEG, 960 x 540) and `marks/`.
  - **Each second:** fps, the average, P95 and max frame time, the CPU
    and GPU render time, draw calls, primitives, objects, memory,
    shader compiles, the bear (place, speed, state, slope, ground,
    grip, stamina, limbs), the camera and the input.
  - **Frame parts** (S-136). The recorder reads the clock at five
    points of each frame. `parts` in a sample has the averages:
    `draw_ms` (the draw and the present, which waits for the driver
    and the desktop), `idle_ms` (window events, fps limit),
    `physics_ms`, `script_ms` (all `_process` functions) and
    `other_ms` (the recorder, screenshots). Each hitch event has the
    parts of its frame. The report counts the hitches that were
    outside the game code.
  - **`process_ms` and `physics_ms`** in a sample are Godot's
    monitors. They give the slowest step of the last second, and
    `process_ms` includes the draw and the present. They are not
    script times.
  - **Camera probes** (S-213, `camera_probe.rs`, `playtest/camera.rs`).
    In each frame, after the camera moved, the recorder checks the
    follow camera. Four kinds of clip:
    `below_ground` (below the terrain or the cave floor, from
    `floor_at`), `near_plane` (a corner of the near plane is below it,
    nine points), `in_shape` (a collision shape is in the box from the
    camera to the near plane) and `blocked` (a shape is on the line
    from the bear to the camera for more than 0.5 s).
    Each clip gives `camera_clip` at its start, with a picture (30 at
    most, one each 4 s). It gives `camera_clip_end` with the length and
    the deepest point. The report has a "Camera" part. The limits are
    `camera_*` exports of the recorder. `camera_probe = false` turns
    the probe off.
    Cost: one `floor_at` and two physics queries in each frame. Nine
    more `floor_at` calls come only within 0.1 m of the ground. The
    Speed session reads `recorder_ms` with the probe on and off.
  - **Events:** hitch, low fps, stuck, climb loop, through the ground,
    camera clips, the bear's state changes (jump, grab, slide, let go and why,
    mantle, long landing, restart), new zone, marks, and the errors
    and warnings of the Godot log.
  - **Screenshots:** one each 30 s, one at each mark, and one at a
    hitch or "stuck" (at most one each 10 s, 60 in total).
  - **Marks.** Tap Back on the gamepad or push F9. The recorder saves a
    screenshot and the frames of the last 10 s. "Mark 3 saved." shows
    on the screen.
  - **The end.** When the game quits, the recorder writes `report.md`
    and packs all files and the Godot log into one zip. If the game
    stopped without a normal quit, the next start packs that session.
    The folder keeps 200 MB of zips at most; the oldest go first.
  - **Where.** In `playtests/` next to the game. If that folder cannot
    be written, or in the editor, the files go to the Godot user
    folder (`~/.local/share/godot/app_userdata/Broken Friends/`).
  - **Cost.** About 0.07 ms in each frame in the cloud (the report
    shows the real value). A screenshot reads the image back from the
    GPU; the next frame can be slow. The report marks those hitches
    as "after a recorder screenshot."
  - **Without a window,** the recorder is off. `-- --bf-record` on the
    command line turns it on (no screenshots then).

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
- **A place (S-245).** `--bf-look-at=seed,x,z,yaw,pitch[,height]` makes
  one picture (`free.png`): yaw 0 looks to -Z, yaw 90 to -X, pitch up is
  positive, the height is above the ground (default 1.5 m).
  `--bf-look-mark=DIR,N` uses mark N of an unzipped playtest (the seed,
  the camera and the bear; a mark keeps the camera direction since
  S-245). `--bf-look-bear=x,z` puts the bear there.
- **Parts off.** `--bf-look-hide=fog,dust,Water` turns parts off for the
  run: `fog`, `sky`, `ambient`, `sun`, `dust`, or a node name.

## Mouth check (S-187)

- **Start.** `godot --headless --path game --fixed-fps 60 -- --bf-test=mouth-check --bf-mouth-seeds=1,7,42`
  (`--bf-mouth-out=FILE`). `BfMouthCheck` (`rust/game/src/mouth_check.rs`).
  For each seed: the bear floats in the largest lake, the line runs, and
  after 2.5 s the bear must not swim, must stand on the ground within 32 m
  of the mouth, and the fur must still be wet. With the caves off the line
  must do nothing. The exit code is 1 on a fault. About 1 min.
- The unit test `a_landing_in_front_of_the_nearest_mouth_is_dry_flat_ground_on_seeds_1_7_42`
  (`rust/worldgen/src/caves/tests.rs`) checks the pick without Godot.

## Swim check (S-163)

- **Start.** `godot --headless --path game --fixed-fps 60 -- --bf-test=swim-check --bf-swim-seeds=1,7,42`.
  Options: `--bf-swim-kinds=lake,thick,river`, `--bf-swim-trace=1` (the bear
  twice each second) and `--bf-swim-out=FILE` (Markdown). `BfSwimCheck`
  (`rust/game/src/swim_check.rs`) is the node. The exit code is 1 if a check
  fails.
- **Cases.** For each seed it drops the bear 0.5 m above the deepest place of
  the largest lake near the centre, of the thickest deep body (viscosity 0.5
  or more) and of the fastest calm river place. The bear uses
  `set_test_input` on `Bear`: a fixed push in the world, not the gamepad.
  - *lake:* floats 4 s with no push (float line within 6 cm, the fur is
    wet), paddles to the nearest shore (24 directions) and gets out within
    150 s, then the fur dries in 75 s.
  - *thick:* the same, but only 10 s of paddle: it tells the paddle speed.
  - *river:* floats 3 s with no push: it tells the drift against the flow.
- **Limits.** A river place has no drop of 0.8 m or more in the next 16 m;
  a seed may have no such place. The current of a narrow river bumps the
  bear against the banks, so the drift is lower than the flow.
