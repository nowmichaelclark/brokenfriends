# Play notes

Mikey's notes from play sessions. The newest section is at the top.
Claude sessions use these notes to change the default values.

## 2026-12-23, build of PR 77 (d8d06d3), notes in the chat, no zip

- **The camera is what he likes least.** Sometimes a steep hill is behind
  the bear, and he wants the camera behind the bear. Then he cannot bring
  the camera closer to the bear and look up. It feels as if the hill stops
  the camera when he tries to look up. He names Death Stranding and Breath
  of the Wild as examples of a camera close to the character.
  Fixed the same day (`game/systems/bear.md`, `BfFollowCamera`).
- **Speed tests and other tests:** another time, in a Claude Code session on
  his own computer.
- **The bear in water:** how it moves and swims in different kinds and
  depths of water. This and its other movement need several sessions of
  their own. He holds them for later, probably on his computer (S-170).

## 2026-11-15, lead Brain: water, rivers, falls and caves on the Intel GPU, build 2e2d5f8

The lead Brain ran six tests on the Intel GPU (`--gpu-index 0`), each
in a new process, with no build at the same time. This does the
measurements of S-185, S-190, S-196 and S-200 (one run of each).
The numbers are GPU ms for each frame. Run-to-run noise is about 0.5 ms.

**Water view** (all water, no falls, no water):

| Seed | View | All | No falls | No water | Water | Falls |
|---|---|---|---|---|---|---|
| 1 | Lake #19 | 19.6 | 18.9 | 17.4 | 2.2 | – |
| 1 | River #45 | 17.6 | 17.4 | 16.5 | 1.1 | – |
| 1 | Fall #32 (49 m high, 30 m wide) | 16.1 | 15.35 | 15.1 | 1.0 | 0.75 |
| 7 | Lake #21 | 18.5 | 18.4 | 16.8 | 1.7 | – |
| 7 | River #49 | 19.8 | 19.9 | 18.0 | 1.8 | – |
| 7 | Fall #4 (3 m high) | 15.6 | 15.55 | 14.9 | 0.7 | 0.05 |
| 42 | Lake #42 | 19.1 | 19.1 | 18.0 | 1.1 | – |
| 42 | River #49 | 16.8 | 16.6 | 15.4 | 1.4 | – |
| 42 | Fall #30 (6 m high) | 17.1 | 16.95 | 16.2 | 0.9 | 0.15 |

- The lakes cost 1.1 to 2.2 ms (budget 1.0 ms). S-180 measured 1.2 ms.
- The rivers cost 1.1 to 1.8 ms. A river can cost more than a lake.
- The waterfalls cost 0.75 ms at most (budget 0.8 ms). No cut is needed.
- Without water, these views already need 14.9 to 18.0 ms. Some views
  are below 60 fps before any water (S-183).
- The tallest and the widest fall are the same fall on each seed.
  On seeds 7 and 42 the test chose small falls (3 m and 6 m).

**Cave tour** (the deep-cave cut on, and off):

| Seed | Part | Cut on | Cut off |
|---|---|---|---|
| 1 | Outside | 16.5 | 16.6 |
| 1 | Tunnel | 14.0 | 17.0 |
| 1 | Chamber (100 m) | 11.4 | 16.4 |
| 7 | Outside | 18.0 | 17.8 |
| 7 | Tunnel | 13.4 | 17.9 |
| 7 | Chamber (106 m) | 12.0 | 17.6 |
| 42 | Outside | 16.9 | 17.0 |
| 42 | Tunnel | 12.9 | 16.5 |
| 42 | Chamber (140 m) | 11.6 | 16.8 |

- With the cut, the tour gives 71 to 73 fps (1% low 41 to 44 fps).
  Without it, 54 to 58 fps. The cut saves about 5 ms in a chamber.
  Thus a stronger cut (S-197) is not necessary now.
- The cave code on the main thread needs 0.1 to 0.2 ms on average and
  2.7 ms at most. The tour had 0 hitches in play.
- The view outside a mouth needs 16.5 to 18 ms (52 to 56 fps). The
  test cannot give the cost of the caves outside: with `--bf-caves=off`
  it finds no cave and flies nowhere (S-205).

## 2026-11-15, lead Brain: the Water view on the Intel GPU, build 393c26b

The lead Brain ran `--bf-test=water-view` twice on the Intel GPU
(`--gpu-index 0`), once with `--bf-water=off`. No build ran at the
same time. Each view lasts 6 s, so the numbers are rough.

| View | GPU ms, water on | GPU ms, water off | Water cost |
|---|---|---|---|
| Seed 1, lake #20 (clear spring, 27 685 m2) | 18.8 | 15.4 | 3.4 ms |
| Seed 7, lake #21 (silty brown, 24 007 m2) | 17.8 | 14.3 | 3.5 ms |
| Seed 42, lake #42 (silty brown, 390 268 m2) | 19.5 | 16.0 | 3.5 ms |

- The water costs about 3.5 ms. The budget is 1.0 ms (`demo-2.md`).
- With the water on, the views give 48 to 51 fps. With it off, they
  give 55 to 58 fps. These lake views cost more than the Benchmark
  path (about 12.5 ms) even without water.
- The water adds 75 to 90 k primitives and 10 to 13 draw calls.

## 2026-11-15, lead Brain: the tests of S-137 on the Intel GPU, build ae685ec

The lead Brain ran the three tests of the Tests page from the command
line, with `--gpu-index 0` (Intel UHD Graphics, CML GT2, 1080p). No
build ran at the same time. Mikey's feel play of S-137 is still open.
The zips are in `~/Games/broken-friends-linux/playtests/`
(10-43-00, 10-46-18, 10-50-20).

- **Benchmark:** seeds 7 and 42 give 69.5 fps (1% low 50 fps, GPU 12.4
  ms). Seed 1 gives 65.5 fps, with one 400 ms frame in part 1 and 41
  fps in part 2 (GPU 22 ms).
- **Draw distance test** (seed 7): 300 m 72 fps, 800 m 70 fps, 3000 m
  68 fps. A far view costs about 1.4 ms of GPU time. Part 1 of the
  first run was slow again (47 fps, GPU 18 ms).
- Thus the slow part 2 of seed 1 is a warm-up of the first run, not a
  place on seed 1 [unverified: the cause of the warm-up]. The 400 ms
  frame came only on seed 1.
- **Autoplay tour:** pass. Tasks reached: 14/16, 15/16, 16/16. The
  smoke edge task missed on seeds 1 and 7, and `vent_push` missed on
  seed 1. In play: 70 fps average, 1% low 34 fps, 9 s of 625 s below
  55 fps. The two hitches in play were shader compiles (83 and 81 ms)
  in the first minute.
- Tumbles: 15 hard landings (fastest 25.2 m/s). Legs came off 13 times
  in 10 minutes. This agrees with the S-125 note that legs come off
  too easily (S-135).

## 2026-11-14, S-125: playtest zip, build 32a0269 (30 min)

Mikey sent the zip only: no marks and no notes. Claude read
`report.md`. The facts below are from the report.

**The computer is not the target.** This laptop has an NVIDIA GTX 1650
(a discrete GPU), an i5-10300H and 7.6 GB RAM, at 144 Hz with vsync.
The speed target is integrated graphics (R5). A playtest on Mikey's
Vivobook (Intel integrated graphics) is still necessary (S-137).

**Speed on the GTX 1650**
- Average 139 fps (vsync at 144 Hz), median frame 7.1 ms. GPU render
  time about 3 ms. Draw calls 130 on average, at most 175.
- Benchmark: about 144 fps on seeds 1, 7 and 42.
- Draw distance test (seed 7): 300 m: GPU 1.3 ms, 112k primitives;
  768 m (smog): GPU 2.9 ms; 3000 m: GPU 3.1 ms. The smog cut helps a
  little; 300 m helps much more [the look at 300 m is not tested].
- "Script time, process" is 15.6 ms on average, higher than the
  median frame. This number needs a check (S-136).

**The main problem: long freezes**
- In the first minute, at the start point of seed 1: frames of 5.0 s,
  5.2 s, 3.0 s and 1.7 s, and 3 fps for 3 s. The bear stood still.
- After that: a freeze of about 950 ms every few minutes (17 times in
  30 min), on all seeds, also in the benchmark flights. Some are
  marked "(loading)" but no zone was loading.
- The Godot log has no errors.
- S-136 found the cause (2026-11-15): the desktop compositor (KWin)
  stops, and the game waits for it. The game code is not the cause
  (wiki: `Broken Friends/Desktop freezes`). "Script time, process" was a wrong label.

**Obstacles (from the counts)**
- Rolling stones: 100 tells, 0 hits. The start point of seed 1 is near
  stone group #67, which tells every 13 s, but the stones never reach
  the bear.
- Launch vents: 4 launches, 3 missed the ledge, 1 reached it. Each
  miss ended in a hard tumble (16 m/s) that tore off both legs.
- Ash crust: 6 falls of 6. Gust: 4 pushes. Push vent: 6 hits.
  Updraft: 6 rides. Stepping stones: 1 cross, 2 falls. Sinking sand:
  5 sinks, 4 stuck, 4 escapes.

**Tumbles and limbs**
- 13 tumbles from hard landings, the fastest at 24.9 m/s. Getting up
  takes 3.1 s on average, at most 6.0 s.
- Legs come off often: left leg lost 7 times, right leg 6 times. Many
  of these came from launch-vent misses.

**Autoplay tour on this laptop:** pass. Seed 42 missed the climb task
(no grab in 20 s) and the updraft task.

## 2026-11-14, S-116: climb, smog and the new bear (Linux build)

**Climbing (for S-117)**
- The climbing speed is OK. The stamina is OK. When it runs out, that
  is part of the fun. Do not add more stamina or rest ledges yet.
- Ash rock and sand need more testing, but they feel OK for now.
- The jump off is OK. The bear climbs onto ledges well. Mikey saw no
  climbing problems. The camera is good during the climb.
- Wanted (R20, R21): a jump up the wall that costs stamina; the jog
  costs stamina too; a let-go button.

**Smog and sky (for S-118)**
- The smog, the distance, the sun, the sky and the colours are good
  for now. The dust particles are OK.
- Mikey asks: does the short view distance really make the game
  faster? He sees no difference. (Answer: not yet. The camera draws
  up to 3000 m, behind the smog. S-118 ties the draw distance to the
  smog and measures it.)
- Later: a real particle system that reacts to the world (wind,
  different materials), not only the simple dust. See `inbox.md`.

**The bear (for S-121)**
- The bear looks OK, and it is easy to see far away.
- The lines around the limbs and the neck look strange.
- The bear may be too bright. It must look like a normal, fluffy
  teddy bear.
- Wait for the new animation (S-120) before larger changes to the
  model.

**Speed**
- Mikey did not report numbers. From now on, the playtest recorder
  (S-123, R22) records them.

## 2026-11-14, S-111: the first start (Linux build from GitHub)

- Movement, camera and world feel good enough for now. No tuning is
  necessary.
- Mikey plays with a gamepad. He wants to sit and use only the
  gamepad. Button combos or a dev menu are OK.
- Climbing, falling apart, the zone edge and the long-term world: see
  `decisions.md` (R11 to R14) and `vision.md`.
