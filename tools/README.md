# The toolbox: tools that Claude sessions use

A tool is a thing that a session runs to see, test, measure or make
something without Mikey. We make tools during the whole project (R29).
A session uses a tool, writes down where the tool was wrong or weak,
and makes it better.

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
   it: a wrong answer, a thing it does not see, a slow run. Fix it
   now if it is small. If not, add a row.
5. **Write a wish** in "Wishes" when you needed a tool that does not
   exist. One line. The Hygiene lead makes rows from the wishes.
6. A tool for the game is in Rust (CLAUDE.md, "Rust first"). A script
   in `tools/` only starts things and reads their results.

## Tools that exist

| Tool | Use it to | Run | Limits |
|---|---|---|---|
| Full check | Check a row before the commit | `tools/check.sh` (`--quick`: no Godot) | About 5 minutes. One seed in the tour. |
| Plan check | Check `STATE.md` against `rows.md` | `tools/check-plan.py` | Reads only the table format. |
| Doc check | Check the size limit of each doc and the frontmatter and paths of each skill | `tools/check-docs.py` (`--list`: all sizes) | Counts bytes, not meaning. Reads a simple frontmatter, not full YAML. |
| Style scan | List long sentences, wordy words and semicolons in `.md` files | `python3 .claude/skills/plain-style/scan.py FILE.md` | A guide. It cannot see an unclear sentence. |
| Workflow cost | See, for each week, the docs-only commits, the words a lead reads before work, and the size of `STATE.md` and `rows.md` | `tools/workflow-cost.py` (`--weeks N`, default 8) | Counts commits, not time. A file in `plan/` or `archive/`, or a `.md` file, is a doc. The newest week is not complete. Needs the full history (`git fetch --unshallow` in a shallow clone). |
| Get build | Get the build that Mikey plays | `tools/get-build.sh` | Needs `gh`. |
| Preview images | See a zone as maps, with no Godot | `cargo run --release -p bf-worldgen --example preview -- --seed 1` | Maps from above only. Only CI builds it on a clean clone. |
| Playtest recorder | Read what happened in a play | Always on; the zip is in `playtests/` (`plan/diagnostics.md`) | Checks the bear and the speed, not the picture. Small pictures with the overlay. |
| Camera probes | Find the places where the follow camera goes through the ground or a shape, or where a shape blocks the view of the bear | Always on in the recorder (`camera_clip` events and the "Camera" part of `report.md`). In the autoplay: a table and the worst places in its report, and `--bf-camera-limit=N` fails the run above N clips | The bot never turns the camera (it looks one way), so the tour sees the places on its own path only. `in_shape` on Terrain3D can be 1 cm of collision that the eye does not see (check the picture). Does not see the water surface. Pictures need a window. |
| Marks | See the moment that Mikey names | Back button or F9 | One picture and 10 s of samples. |
| Benchmark, Draw distance | Compare speed on a fixed path | `-- --bf-test=benchmark`, `--bf-test=draw-distance`, with `--gpu-index 0` | Noise of about 0.5 ms. Valid only on the laptop with no build running. |
| Water view | Measure and see water and falls | `-- --bf-test=water-view`, options `--bf-water=off`, `--bf-water-<name>=<value>`, `--bf-waterfalls=off` | One view of each kind. Can select a small fall. |
| Cave tour | Measure and see the caves | `-- --bf-test=cave-tour`, option `--bf-cave-cut=off` | With `--bf-caves=off` it finds no path (S-205). |
| Autoplay tour | Let the bot play fixed tasks | `-- --bf-autoplay=tour --bf-autoplay-seeds=1,7,42` | Does not swim or go into caves yet (S-171). |
| Nightly wander | Find stuck places and falls on more seeds | GitHub, each night; `autoplay-nightly.md` on the `game-latest` release | Headless: no picture, no GPU numbers. |
| Zone fingerprint | Find out that a change moved a plain zone. `cargo test -p bf-worldgen fingerprint` (in `check.sh`) compares 8 numbers (heights, riverbed, lakebed, water, falls, caves, obstacles, scatter) of seeds 1, 7 and 42 with `EXPECTED` in `rust/worldgen/src/fingerprint.rs`. A failure names the part that changed. A session that changes a plain zone on purpose runs `cargo run --release -p bf-worldgen --example preview -- --fingerprint --seed 1 --seed 7 --seed 42`, stores the new numbers and says so in its commit | The test and the tool | About 9 s for the 3 seeds. It hashes the zone as the game makes it with all defaults (size 2048, spacing 1.0, caves on), so a zone with changed exports is not covered. It does not see the zone of the dev menu or a seeded recipe. Scatter: only the 4 chunks at the start point. Only the Linux CI job runs the test; the Windows job only builds. Floats are the same in each run and with 1 or many threads. It is not shown that Windows gives the same numbers [unverified] |
| Dev menu | Go to things, turn parts off | Hold Back, or F10; F2 fly camera, F4 new zone, F6 next obstacle | Needs a hand on the pad or the keys. |

`game/README.md` ("Tests") and `game/systems/debug-tools.md` have the details of each test and option.

## Tools that are planned

| Tool | Row |
|---|---|
| World audit (shape rules on many seeds) | S-214 |
| Look tour (clean pictures of each kind of thing) | S-215 |
| Look review (faults in pictures, reference pictures) | S-216 |
| Water sweep (one table of GPU ms for many settings) | S-182 |
| Recipe audit (ranges, promises and corners on many seeds) | S-227 |
| Corner recipes and cost numbers (the speed of the worst recipe) | S-228 |
| Playtest replay | S-124 |

## Wishes

- A way to go to a place and make one picture from the command line
  (`seed, x, z, look direction`), for a bug that Mikey names.
- A "GPU parts" test: the GPU time with each part off, one process for
  each part (`inbox.md`).
