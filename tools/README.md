# The toolbox: tools that Claude sessions use

A tool is a thing that a session runs to see, test, measure or make
something without Mikey (R29).

## Rules

1. **Look here first.** Before you check a thing by hand, look for a
   tool in this list.
2. **Make a tool when you do a thing the second time**, or when a
   check by hand is slow or easy to get wrong. If the tool needs less
   than about one hour, make it in your row. If it needs more, add a
   row (Builder table with "–" in the "Play" column, or Fix table).
3. **Add the tool to this list** in the same commit: what it is for,
   how to run it, and its limits.
4. **Write each fault of a tool in its "Limits" cell** when you find
   it. Fix it now if it is small. If not, add a row.
5. **Write a wish** in "Wishes" when you needed a tool that does not
   exist. One line. The Hygiene session makes rows from the wishes.
6. A tool for the game is in Rust ("Rust first"). A script in `tools/`
   only starts things and reads results.
7. **Tools for Mikey too.** If Mikey can use a tool, add it to "Tools
   you can run" in `plan/sessions/play.md`, with the exact command.

## Tools that exist

| Tool | Use it to | Run | Limits |
|---|---|---|---|
| Full check | Check a row | `tools/check.sh` (`--quick`: no Godot) | About 5 min. |
| Plan check | Check `QUEUE.md` against `rows.md` | `tools/check-plan.py` | Table format only. |
| Doc check | Check the size limit of each doc and the frontmatter and paths of each skill | `tools/check-docs.py` (`--list`: all sizes) | Counts bytes, not meaning. Simple frontmatter only. |
| Style scan | List long sentences, wordy words and semicolons in `.md` files | `python3 .claude/skills/plain-style/scan.py FILE.md` | A guide. It cannot see an unclear sentence. |
| Workflow cost | See, for each week, the docs-only commits, the words a session reads before work, and the size of `QUEUE.md` and `rows.md` | `tools/workflow-cost.py` (`--weeks N`, default 8) | Counts commits, not time. The newest week is not complete. Needs the full history. |
| Get build | Get the build that Mikey plays | `tools/get-build.sh` | Needs `gh`. |
| Wait for CI | Wake when the runs of a push end | `tools/wait-ci.sh [commit]`, in the background | Needs `gh`. Exit 1: red. |
| Preview images | See a zone as maps, with no Godot | `cargo run --release -p bf-worldgen --example preview -- --seed 1` | Maps only. |
| Playtest recorder | Read what happened in a play | Always on; the zip is in `playtests/` (`plan/diagnostics.md`) | Checks the bear and the speed, not the picture. |
| Camera probes | Find where the follow camera goes into the ground or a shape, or a shape hides the bear | Always on in the recorder (`camera_clip`, "Camera" in `report.md`); autoplay table, `--bf-camera-limit=N` | `in_shape` on Terrain3D can be 1 cm that the eye does not see. |
| Look tour | One clean picture of each kind of thing (also a mouth lip, `cave_rim`), or of one place (S-245) | `tools/look-tour.sh` (`--seeds`, `--kinds`, `--out`); `--at seed,x,z,yaw,pitch[,height]`, `--bear x,z`, `--mark ZIP,N`; `--hide fog,dust,Water` (parts off) | Needs a window and a GPU. Cloud (lavapipe): some views crash; seeds 7, 42 often. |
| Look review | List the views that changed since Mikey's approved set, then read the faults (`.claude/skills/fix/review.md`) | `tools/look-review.sh TOUR --ref release`; `--self-test TOUR` | Limits in `look-review-limits.txt`. Misses a change under 50 px. |
| Marks | See the moment that Mikey names | Back button or F9 | One picture, 10 s of samples. |
| Benchmark, Draw distance | Compare speed on a fixed path | `-- --bf-test=benchmark`, `--bf-test=draw-distance`, with `--gpu-index 0` | Noise about 0.5 ms. Valid only with no build running. |
| Water view | Measure and see water and falls | `-- --bf-test=water-view`, options `--bf-water=off`, `--bf-water-<name>=<value>`, `--bf-waterfalls=off` | One view of each kind. Can select a small fall. |
| Cave tour | Measure and see the caves | `-- --bf-test=cave-tour`, option `--bf-cave-cut=off` | With `--bf-caves=off` it finds no path (S-205). |
| Swim check | Drop the bear in a lake, a thick body and a river: float, wet fur, exit, drying, current | `godot --headless --path game --fixed-fps 60 -- --bf-test=swim-check --bf-swim-seeds=1,7,42` (`--bf-swim-kinds=`, `--bf-swim-trace=1`) | About 3 min. Fixed push, no gamepad. A river place has no fall within 16 m. Exit 1 on a fault. |
| Mouth check | Test the dev line "nearest cave mouth" | `godot --headless --path game --fixed-fps 60 -- --bf-test=mouth-check` | ~1 min. |
| Autoplay | Bot play: `tour` (fixed tasks) or `wander` (random input). Finds stuck places, falls, NaN, speed spikes, bodies below the floor | `tools/bot-run.sh` (options at its top); each night on GitHub (`autoplay-nightly.md` on `game-latest`) | Headless: no picture, no GPU time. The tour does not swim or go into caves (S-171). |
| Zone fingerprint | Find out that a change moved a plain zone (8 part numbers of seeds 1, 7, 42) | `cargo test -p bf-worldgen fingerprint`; after a change on purpose, `--example preview -- --fingerprint --seed N`, store `EXPECTED`, say so in the commit | About 9 s. Default exports only. Scatter: 4 chunks. Linux CI only. |
| World audit | Shape rules on a zone, no Godot: water edge, water over a bank, floating props, cave seams, mouth rims, start point | `--example audit -- --count 50 --out audit.md --gate`; `cargo test -p bf-worldgen audit`; nightly job `audit` | Limits and gates in `RULES` (`audit/mod.rs`). Data, not the picture. River rules use the mesh's own levels. Pits are left out. |
| Dev menu | Go to things, turn parts off | Hold Back, or F10; F2 fly camera, F4 new zone, F6 next obstacle | Needs a hand on the pad. |

Details: `game/systems/debug-tools.md`.

## Tools that are planned

| Tool | Row |
|---|---|
| Water sweep (one table of GPU ms for many settings) | S-182 |
| Recipe audit (ranges, promises and corners on many seeds) | S-227 |
| Corner recipes and cost numbers (the speed of the worst recipe) | S-228 |
| Playtest replay | S-124 |

## Wishes

- A "GPU parts" test: the GPU time with each part off, one process for
  each part (`inbox.md`).
