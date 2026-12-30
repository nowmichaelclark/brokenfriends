# The toolbox: tools that Claude sessions use

A tool is a thing that a session runs to see, test, measure or make
something without Mikey (R29).

## Rules

1. **Look here first**, before you check a thing by hand.
2. **Make a tool when you do a thing the second time**, or when a
   check by hand is slow or easy to get wrong. If it needs less than
   about one hour, make it in your row. Else add a row (Builder table,
   "–" in "Play", or Fix table).
3. **Add the tool to this list** in the same commit: its use, how to
   run it, its limits.
4. **Write each fault of a tool in its "Limits" cell.** Fix it now
   if it is small, else add a row.
5. **Write a wish** in "Wishes" when you needed a tool that does not
   exist, in one line.
6. A tool for the game is in Rust ("Rust first"). A `tools/` script
   only starts it and reads results.
7. **Tools for Mikey too.** If Mikey can use a tool, add it to "Tools
   you can run" in `plan/sessions/play.md`, with the exact command.

## Tools that exist

| Tool | Use it to | Run | Limits |
|---|---|---|---|
| Full check | Check a row | `tools/check.sh` (`--quick`: no Godot) | About 5 min. |
| Plan check | Check `QUEUE.md` against `rows.md` | `tools/check-plan.py` | Table format only. |
| Doc check | Check the size of each doc and the head of each skill | `tools/check-docs.py` (`--list`: all sizes) | Counts bytes, not meaning. |
| Style scan | List long sentences and wordy words in `.md` files | `python3 .claude/skills/plain-style/scan.py FILE.md` | A guide. |
| Workflow cost | See the docs-only commits and the agenda size of each week | `tools/workflow-cost.py` (`--weeks N`, default 8) | Counts commits, not time. |
| Cloud setup | Render in a cloud container | `tools/cloud-setup.sh` (`--build`: library only) | No speed numbers. |
| Get build | Get the build that Mikey plays | `tools/get-build.sh` | Needs `gh`. |
| Wait for CI | Wake when the runs of a push end | `tools/wait-ci.sh [commit]`, in the background | Exit 1: red. |
| Preview images | See a zone as maps, with no Godot | `cargo run --release -p bf-worldgen --example preview -- --seed 1` | Maps. |
| Playtest recorder | Read what happened in a play | The zip is in `playtests/` (`plan/diagnostics.md`) | No picture checks. |
| Camera probes | Find where the camera goes into the ground or a shape, or a shape hides the bear | Always on in the recorder (`camera_clip`, "Camera" in `report.md`); autoplay table, `--bf-camera-limit=N` | `in_shape` on Terrain3D can be 1 cm that the eye does not see. |
| Look tour | A picture of each kind of thing (also `cave_rim`, `rock_<kind>[_foot|_far]`; `--leak`: sky through rock), or of one place (S-245) | `tools/look-tour.sh` (`--seeds`, `--kinds`, `--out`); `--at seed,x,z,yaw,pitch[,height]`, `--bear x,z`, `--mark ZIP,N`; `--hide fog,dust,Water` (parts off) | Needs a window and a GPU. |
| Look review | List the views that changed since Mikey's approved set, then read the faults (`.claude/skills/fix/review.md`) | `tools/look-review.sh TOUR --ref release`; `--self-test TOUR` | Misses a change under 50 px. |
| Marks | See the moment that Mikey names | Back button or F9 | 10 s of samples. |
| Benchmark, Draw distance | Speed on a path | `-- --bf-test=benchmark`, `--bf-test=draw-distance`, with `--gpu-index 0` (`--bf-bench-seeds=1`: one world) | Noise 0.5 ms. No build may run. |
| Cost check | Cost of each part | `-- --bf-test=cost-check` (options: `cost_check.rs`) | GPU only. |
| Water view | See and time water and falls | `-- --bf-test=water-view`, options `--bf-water=off`, `--bf-water-<name>=<value>`, `--bf-waterfalls=off`; many settings in one table: `tools/water-sweep.sh` | One view of each kind. |
| Cave tour | See and time the caves | `-- --bf-test=cave-tour`, option `--bf-cave-cut=off` | With `--bf-caves=off` it finds no path (S-205). |
| Swim check | Bear in water: float, wet, exit, dry, dive | `godot --headless --path game --fixed-fps 60 -- --bf-test=swim-check --bf-swim-seeds=1,7,42` (`--bf-swim-kinds=`, `--bf-swim-trace=1`) | ~3 min. No fall within 16 m of a river place. Exit 1 on a fault. |
| Swim film, bear course | Swim clips; score, film each move | `tools/swim-film.sh`; `tools/bear-course.sh` | |
| Mouth, drop, camera | Mouth; shaft drops; close camera | `--bf-test=mouth-check`, `=drop-check`, `=cave-camera`, `=hill-camera` | 1;3;1;1 min |
| Autoplay | Bot: `tour` (fixed tasks) or `wander` (random input). Finds stuck places, falls, NaN, speed spikes, bodies under the floor | `tools/bot-run.sh` (`--tasks swim`, `--menu`; more at its top); each night on GitHub (`autoplay-nightly.md` on `game-latest`) | Headless: no GPU time. |
| Replay | Play a playtest zip or bot tape back; see the drift | `tools/replay.sh FILE` (options at its top) | |
| Zone fingerprint | See if a change moved a plain zone (8 numbers of seeds 1, 7, 42) | `cargo test -p bf-worldgen fingerprint`; after a change on purpose, `tools/store-fingerprints.py`, and say so in the commit | ~9 s. Linux CI only. |
| Ground grid, cave slice, water spot | Ground, caves, water as text | `--example ground_grid`, `cave_slice`, `water_spot` | Text. |
| Find a place | The seeds nearest to a real place, and where to stand (`plan/places.md`) | `tools/find-place.sh grand-canyon` | 200 seeds: ~1 min. |
| Fall views | Views, maps of falls | `--example fall_views -- 1 7 42` | Text. |
| World audit | Shape rules on a zone, no Godot: water, props, caves, start, rock forms (also `--example rocks`). A table has the faults in reach of the bear | `--example audit -- --count 50 --out audit.md --gate`; `cargo test -p bf-worldgen audit`; nightly job `audit`. Recipes: `--example recipe_audit -- --corners 0/7`, job `recipes` | Gates in `RULES` (`audit/mod.rs`). Data, not the picture. Pits left out. |
| Dev menu | Go to things, turn parts off | Hold Back, or F10; F2 fly camera, F4 new zone, F6 next obstacle | Needs a hand on the pad. |

Details: `game/systems/debug-tools.md` and `check-tools.md`.

## Tools that are planned

| Tool | Row |
|---|---|
| Corner recipes and cost numbers (worst recipe speed) | S-228 |

## Wishes

- A "GPU parts" test: the GPU time with each part off (`inbox.md`).
