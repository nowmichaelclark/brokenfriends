# Diagnostics: the playtest recorder (R22)

Status: the recorder is built (S-123, `rust/game/src/recorder.rs`,
`game/systems/debug-tools.md`). The dev menu with "Save playtest" and the "Tests"
page is built too (S-113, `dev_menu.rs`, `test_runner.rs`). Autoplay
is built (S-133, `autoplay.rs`). Replay is built (S-124, `game/systems/replay.md`). A hitch must also be 2 times
longer than the average frame of the last second (see
wiki: `Broken Friends/Playtest recorder and autoplay`). Spec from 2026-11-14. Mikey's rule (R22): Claude must not ask Mikey
technical questions about a play session. The game records what
Claude needs. If a new technical question comes up, a session adds a
probe or a test to the recorder instead of asking Mikey.

Mikey only plays, presses a mark button when something looks or feels
wrong, and sends one zip file. He can add notes in his own words about
feel and taste. Those are the only questions for him.

## What the game records (always on, in the release build)

**At the start of a session** (`session.json`):
- the build commit (from `BUILD.txt`), the date and the time
- the hardware: CPU name and core count, RAM, GPU name and vendor,
  graphics API and driver version, the OS, the screen size and the
  window size
- the renderer, the render scale, the vsync mode and all project
  settings that change speed
- the seed and the zone generation time
- the recipe of the zone (S-219): `RECIPE_VERSION`, the mode (plain or
  seeded) and the `describe()` line. `report.md` shows it at the top

**Each second** (`samples.jsonl`, one line for each second):
- fps; frame time average, p95 and max; CPU and GPU frame time (Godot
  viewport render-time measurement, if available)
- the parts of an average frame (`parts`, S-136): draw and present,
  idle, physics, script, other. A long "draw and present" means that
  the game waits for the driver or the desktop
- draw calls, primitives, objects, video memory, static memory
- the bear: position, speed, state (walk, jog, jump, climb, slide,
  tumble), slope, ground type, grip, stamina, limbs, the time of
  one animation step in microseconds (`anim_us`), and the smoke at the
  zone edge (`smoke_m`: depth in metres, `smoke_s`: seconds that count),
  and the lowest seam health of the limbs (`seam_min`)
- the camera: position and direction
- the input: stick directions and buttons held

**Events** (`events.jsonl`), with the time and the place:
- **hitch:** a frame longer than 50 ms, with the parts of that frame
- **low fps:** below 55 fps for more than 2 s
- **stuck:** the stick is held, but the bear moves less than 5 cm in
  2 s
- **climb loop:** grab and let go more than 4 times in 10 s at the
  same place
- **through the ground:** the bear is below the terrain height
- **state changes:** climb start and stop, jump, slide, tumble, death
  (`death:smoke:time`, `death:smoke:depth`), restart, `smoke_enter`,
  `smoke_leave`
- **new zone (F4):** the seed, the time to make it and the number of
  obstacles of each type
- **obstacles (R23):** bear events with the text
  `obstacle:<what>:<type>:#<number>`. `<what>` is `tell`, `hit`,
  `push`, `launch`, `fall`, `escape` (the bear left a crust in time,
  or got out of sinking sand), `cross` (the bear went over the stepping
  stones, or slowly over rock teeth), `snag` (the bear went into
  thorns), `tear` (an obstacle did damage to a seam), `pin` and `free`
  (a rock fell on a limb; the bear waited until it broke),
  `ride` (the bear was in an updraft), `sink` and `stuck`
  (the bear stood on sinking sand; the sink was full), or
  `launch_reached`, `launch_missed`, `launch_wall` (where a launch
  ended). The report counts them by type
- **errors and warnings** from the Godot log

**Screenshots** (`shots/`, JPEG, 960 x 540):
- one every 30 s
- one at each mark
- one at each hitch and each "stuck" event (at most one for each 10 s)

**Marks:** Mikey taps the Back/Select button (keyboard: F9) when
something looks or feels wrong. The game saves a screenshot, the last
10 s of samples at full frame rate, and a "mark" event with a number.
A short note on the screen confirms it: "Mark 3 saved." Later Mikey
can say "at mark 3 the bear looked strange," and Claude can see that
moment.

## The report

When the game quits (or from the dev menu: "Save playtest"), it
writes:
- `report.md`: a short summary for Claude. Hardware, build, play time,
  fps (average, 1% low, worst), the 10 worst hitches, a list of all
  events and marks, with the names of their screenshots.
- `playtest-<date>-<time>.zip`: all the files above and the Godot log.
  The target size is under 20 MB.

The files go into a `playtests/` folder next to the game. If that
folder cannot be written, they go to the Godot user folder. The game
deletes the oldest sessions when the folder is larger than 200 MB.

The files have no personal data: no names, no accounts, no file
paths outside the game folder.

## How Mikey sends a playtest

1. Play. Tap Back when something is wrong.
2. Quit the game.
3. Attach the newest zip from `playtests/` to the chat or to the
   Claude Code session.
4. Optional: write notes about feel and taste.

## Tests that Claude can add (the test menu)

The dev menu (S-113) has a "Tests" page. Each test runs by itself and
writes its results into the report. Mikey only starts it and waits.

- **Benchmark:** the camera flies a fixed path over seeds 1, 7 and 42.
  The result is fps, frame time and draw calls for each part of the
  path. The same path on each laptop gives numbers that we can
  compare.
- **Draw distance test:** the benchmark at three draw distances (for
  example 300 m, 800 m and 3000 m).
- More tests come later. When a session has a question, it adds a test
  here and a row to the agenda.

## Autoplay: the game plays itself

A bot plays the bear through the same input as the gamepad (virtual
stick and buttons). It does not move the bear directly, so it tests
the real controls. The recorder records an autoplay run like a normal
playtest.

**Modes**
- **Tour:** a fixed list of tasks for each seed. Walk to points far
  away, climb the nearest steep faces, jump at ledges, visit one
  obstacle of each type, go into the smoke edge, and try each limb
  set (two legs, one leg, no legs, one arm).
- **Wander:** random but seeded stick and button input for some
  minutes. It finds places where the bear gets stuck, falls through
  the ground, or shakes.

**Where it runs**
- **GitHub, after each push:** a short tour (about 3.5 minutes) on 3
  seeds, headless. The build fails if the game crashes, prints errors,
  or if the bear falls through the ground. "Stuck" and "climb loop"
  counts go into the build log.
- **GitHub, each night:** a longer wander on more seeds. The result
  goes into a short report on the release page.
- **Mikey's laptop (dev menu, "Tests"):** the same tour, with the
  real GPU. This gives speed numbers during real movement: climbing,
  obstacles, the smoke edge. Mikey only starts it and waits.

**What a bot cannot do:** it cannot say if something is fun, looks
good, or feels right. Mikey's notes stay the source for feel and
taste.

## Finding bugs: three layers

Status: plan from S-206 (2026-11-15). S-213 to S-216 are done.
Mikey found three bugs that no tool found: a square water edge, a
bright haze deep in the caves, and a camera that goes through the
ground. The recorder and the autoplay check the bear and the speed.
Before these rows, no tool checks the picture, the camera or the
shape of the world. A session can read a picture, but no step told it
to look, and no doc said what a correct picture looks like.

**Layer 1: rules that a number can check.** They need no GPU, so they
run in `cargo test`, in each GitHub build and each night on many seeds.
- **World audit** (S-214): rules on the data of a zone. Examples: the
  water edge is near the true shore line, no water hangs over a low
  bank, no rock floats or lies under water, cave chunks have no holes.
- **Play probes** (S-213, built): rules while the bot plays. Examples: the
  camera is not in the ground or in a mesh, and no thing blocks the
  line from the camera to the bear for long.

**Layer 2: pictures that a session reads.** They need the Mobile
renderer and a real GPU, so a session runs them on the laptop.
- **Look tour** (S-215, S-245, S-246, built: `tools/look-tour.sh`, 28 kinds on 3 seeds, about 10 minutes; one place with `--at` or `--mark`): the game flies to one view of each kind of
  thing on each seed: a steep shore, a flat shore, a river mouth, a
  fall, a cave mouth, a tunnel, a deep chamber, each obstacle type,
  the smoke wall, the bear. It saves full pictures with no overlay, a
  short burst of frames for things that move, and a caption: what the
  view shows and what must be true in it.
- **Look review** (S-216, built: `tools/look-review.sh`, `plan/looks.md`,
  `.claude/skills/fix/review.md`): the script lists the views that changed
  since the pictures that Mikey approved. Then 4 subagents read the
  pictures against `looks.md`.

**First look review** (S-216, the tour of 2026-11-29, with no words of
Mikey). Bug 1, the square water edge: found in all water kinds (for
example `1/shore_steep`, `1/river_mouth`, `1/rapids`: stepped edges and
square holes). Bug 2, the haze in caves: found (`tunnel`, `deep_chamber`:
the floor and the far end are lit, not dark; it also named the minerals,
which are by design). Bug 3, the camera in the
ground: missed. A still view does not use the follow camera, so the
camera probes (S-213, S-237) must find it. Also found: the readers saw no
obstacle in 24 of 33 obstacle views, and no bear in `bear_far` 1 and
7 (S-246). Sinking sand cut by the ground, stepped cave rims (S-186).

**Layer 3: Mikey.** A mark, or one line of words. Mikey is the only
judge of taste. He is also the test of layers 1 and 2: see the rule.

**First numbers of the world audit** (S-214, 2026-11-29, seeds 1 to 50;
`cargo run --release -p bf-worldgen --example audit -- --count 50`).
Square water edge: on lakes and ponds the shader's water is at most
1.4 m (seeds 1, 7, 42) and 51 m (seed 40, lake 8) from the data's shore;
on rivers it is 9.9 m at worst (seed 1, river 48), where steep steps have
no quad. Water drawn over a low bank: up to 16 m deep (seed 44), mostly
at river steps. About 90,000 to 150,000 props and 150 to 190 obstacles
stand under a lake. The start point has a slope over 0.35 on 5 of 50
seeds (19, 23, 37, 45, 46). The full tables are in `audit.md`.

**Each bug teaches a tool (R29).** It is OK if Mikey finds a bug
first. The Fix session then fixes the bug and also adds the rule, the
probe or the view that finds this kind of bug the next time.

**What the tools cannot do.** A session can miss a small or rare
fault in a picture. A fault that shows for one frame needs a probe,
not a picture. No tool can say that a thing looks good.

## Replay

Each playtest zip has `replay.tape`: the input of each physics tick,
the camera look, the teleports and dev actions, and the bear's position
each second. `tools/replay.sh` plays a zip or a bot tape back with the
same seeds, headless or in a window, and reports how far the replay
drifts. The bot's runs replay exact to the bit (`game/systems/replay.md`).
