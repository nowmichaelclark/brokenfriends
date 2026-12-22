# Replay: the tape and BfReplay (S-124)

The replay plays a recorded run back: a playtest of Mikey, or a run of
the autoplay bot. The bear gets the same input, tick for tick, in the
same zones. A session can then watch a bug again, or test a fix on the
same path. The spec is `plan/diagnostics.md`, "Replay".

## The tape

`rust/game/src/playtest/tape.rs` has the format, the writer, the player
and the report, with unit tests. `rust/game/src/bear/tape_glue.rs`
connects it to `BfBear`.

- **What the tape records.** For each bear physics step, it records
  what `BfBear::read_input` gives: the move direction in the world,
  jog, jump and let go. It also records the look of the follow camera
  (yaw and pitch). It writes only changes. Other changes to the bear
  come from outside the controls: `go_to`, `go_to_facing`, a seam
  health from the dev keys or menu, and the dev throw. The tape records
  them too. Each second it records
  the position and the mode of the bear, to check the replay.
- **Zones.** Each `zone_changed` starts a segment with the seed and the
  recipe mode. The ticks of a segment start at 0 there.
- **Where it goes.** The recorder makes `replay.tape` in each playtest
  zip. `-- --bf-tape=<file>` records any run. `tools/bot-run.sh` keeps
  a tape for each seed in `bot-tapes/` next to its report.
- **Size.** A bot tape of 4 minutes is 430 to 540 KB, because the bot
  turns the camera all the time. That is about 8 MB for each hour, and
  the zip packs it to about a third (gzip: 154 KB of 513 KB).

## BfReplay

`rust/game/src/replay.rs`. It does nothing without `--bf-replay=`.

- It skips segments with no input and no action (the zone at the
  start of a bot run). For each other segment it makes the zone (and
  sets the recipe mode first if it differs). The segment starts at the
  next `zone_changed` of that seed.
- The bear takes its input and the camera look from the tape. An
  action of tick N goes in right after step N-1, before the other nodes
  step again. The obstacles step before the bear, so they see a
  teleport in the same frame as in the play.
- Each second the bear compares its position with the tape. The report
  (`--bf-replay-out=`) has one line for each zone. It gives the checks,
  the exact checks (the same bits) and the largest drift. It gives the
  first time above 1 mm and above 10 cm, and the first checks that were
  off, with positions.
- `--bf-replay-watch`: a window at 60 fps, a label at the bottom left,
  and no quit at the end. Then the keys move the bear again.
  `--bf-replay-from=<s>` runs without a frame cap up to that time of the
  played zones. `--fixed-fps 60` keeps one tick for each frame, so the
  replay is the same at each speed.
- The recorder does not record a replay.

## How exact it is

Measured on 2026-12-19 in the cloud (Godot 4.7.1 headless, Jolt). The
bot's wander on seeds 1, 7, 12, 42 and 99 (4 min each) replayed exact
to the bit at each check. Its tour on seeds 1, 7 and 42 did too. Three
things had to be the same for that:

- **The camera look.** The camera loads collision near it. Without the
  look on the tape, a tumble on seed 7 went 1.3 m off.
- **The time of a teleport.** With the teleport one tick late, the
  obstacles saw a fast bear and tore other limbs (tour, seed 7).
- **The clock of the smoke wall.** It counted from the start of the
  game, so the wall moved with the time of the zone load. It now starts
  at 0 at each zone (`BfSmokeEdge::on_zone`).

A replay in another build is exact if the bear moves by the same rules:
a tape of 82 s (seed 5, wander) was exact in a build with another follow
camera (2026-12-22). A build that changes the movement or the world
drifts. Not measured yet: a replay on another computer than the play
[unverified]. The report names the build of the tape and of the replay.
