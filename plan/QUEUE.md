# The queue
Updated: 2026-12-22 (Hygiene: the docs, S-207, and the queue after the December pull requests, S-208.) Write this file again each time. Do not add to the end (90 lines at most). One line for each row. The full text of each row is in `rows.md`. `tools/check-plan.py` checks both files.
## Phase
**Demo 1** (`demo-1.md`) is built: walk, jump, climb, obstacles, tumble, seams and the smoke edge in one biome. It waits for Mikey's feel notes (S-137). **Demo 2** (`demo-2.md`, R24, R25) is in work: lakes, rivers, waterfalls, walkable caves and the cave light are on `main` (build 2e2d5f8). Swimming and wet fur (S-163) are on `main`; Mikey's first look (S-167) is ready. PRs 39 to 73 (to 2026-12-20) added falls of all sizes, caverns, water in caves, streams from springs, rock forms, seeded worlds (`variety.md`), and live music. **The nature wave** (PR 74, a draft) made the water, the falls, the mouths, the caves and the rocks again. Its first half is done and waits for the merge. Do not change those files before that. **Speed**: the numbers in `play-notes.md` are from 2026-11-15, before all of this (S-258). **Recipe** (`recipe.md`): Mikey has four questions to answer in it. PR 64 filled some knob tables; the rows say what is left.
## Next session (`/cycle`, R27, R28)
Build → Speed → Fix → Hygiene → Mikey plays → Tune → Bird's-eye. One session at a time, or up to three with `/cycle start`. Research runs while the cycle waits. A Fix session can run at any time.
- **Next session: merge the nature wave (PR 74)**, then Mikey plays, then Speed (S-258). Beside the wave, no row can run now: each ready row needs the laptop, or waits for the play gate.
- **Play gate: closed** (2 play rows are ready: S-137 and S-167). The Builder does only rows with "–" or a ready play row in the "Play" column. Next number: S-264. A worker numbers its new rows from the range in its brief.

## Waits on Mikey (`sessions/play.md`). Do all ready rows in one sitting.
| # | Row | Status |
|---|---|---|
| S-137 | Demo 1 feel on the Intel GPU: 10 minutes, one line on the ground, scatter, walk, climb, smoke | **ready** |
| S-167 | First look at water and caves, and the new water look (was S-184) | **ready** |
| S-173 | The demo 2 playtest: falls, cave light, pools, far walls | waiting on S-170, S-172 |
| S-143 | The same as S-137 on the Vivobook | waiting on the Vivobook |
| S-229 | Seeded zones: five seeds, a contact sheet, the four questions of `recipe.md` | waiting on S-220, S-221, S-222, S-223, S-224, S-225 |

## Builder (`/build`). "Play" is the play row that shows the work to Mikey.
| # | Row | Play | Model, effort | Status |
|---|---|---|---|---|
| S-172 | Obstacles with water and caves | S-173 | Sonnet 5.5, high | waiting on the merge of PR 74 |
| S-201 | Look at the falls and tune them | S-173 | Sonnet 5.5, medium | waiting on the merge of PR 74 |
| S-170 | Ragdoll, lost limbs and swim gaits in water | S-173 | Sonnet 5.5, high | **ready** |
| S-203 | The bear in a fall | S-173 | Sonnet 5.5, medium | waiting on S-167 |
| S-191 | Longer rivers, if Mikey wants them | S-173 | Sonnet 5.5, medium | waiting on Mikey (S-167) |
| S-202 | True cliffs for the feature falls, if Mikey wants them | S-173 | Opus 5.5, high | waiting on Mikey (S-167) |
| S-263 | The second half of the nature wave: new kinds of water, falls, caves, landscapes | S-167 | Opus 5.5, high | waiting on Mikey (S-167) |
| S-251 | Dev menu: the mouth teleport lands in view of the mouth; caves off closes the holes | – | Sonnet 5.5, low | waiting on the merge of PR 74 |
| S-255 | Replay the next playtest of Mikey and write its drift (a tool check) | – | Sonnet 5.5, low | waiting on a playtest zip from S-137 or S-167 |
| S-220 | Recipe: water | S-229 | Sonnet 5.5, medium | waiting on question 4 of `recipe.md` |
| S-221 | Recipe: terrain and ground colours | S-229 | Sonnet 5.5, high | waiting on the merge of PR 74 |
| S-222 | Recipe: caves | S-229 | Sonnet 5.5, high | waiting on the merge of PR 74 |
| S-223 | Recipe: obstacles | S-229 | Sonnet 5.5, medium | **ready** |
| S-224 | Recipe: scatter and seeded prop shapes | S-229 | Sonnet 5.5, medium | waiting on the merge of PR 74 |
| S-225 | Recipe: smog, sky and smoke edge | S-229 | Sonnet 5.5, medium | **ready** |
| S-226 | Recipe: traits and promises, the first trait | S-229 | Opus 5.5, high | waiting on S-220 |

## Speed (`/speed`)
| # | Row | Model, effort | Status |
|---|---|---|---|
| S-258 | The water, the falls, the caves and the rocks again: no GPU numbers since 2026-11-15 | Sonnet 5.5, medium | waiting on the merge of PR 74 |
| S-183 | Why a lake view without water costs 14.5 ms | Sonnet 5.5, medium | waiting on S-258 |
| S-181 | Cut the water to 1.0 ms or less | Sonnet 5.5, medium | waiting on S-258 |
| S-205 | A Cave tour without caves, for the base cost | Sonnet 5.5, medium | **ready** |
| S-252 | The cost of the swim splash and the wet fur | Sonnet 5.5, low | **ready** |
| S-256 | The cost of the follow camera after S-247 | Sonnet 5.5, low | **ready** |
| S-228 | Recipe: cost numbers and the corner test | Sonnet 5.5, medium | waiting on S-220 |

## Fix (`/fix`)
| # | Row | Model, effort | Status |
|---|---|---|---|
| S-212 | Mikey's bugs: square water edge, bright haze in deep caves (the camera bug is fixed) | Opus 5.5, high | waiting on the merge of PR 74 |
| S-253 | A thin dotted dark line on the ground around a cave mouth (seeded seed 26) | Sonnet 5.5, medium | waiting on the merge of PR 74 |
| S-261 | Some cave mouths are long open trenches | Opus 5.5, high | waiting on the merge of PR 74 |
| S-262 | The faults that stay from the nature wave (falls, rocks, caves, sky) | Opus 5.5, high | waiting on the merge of PR 74 |
| S-259 | A narrow cave tunnel holds the bear and the camera (seed 1) | Sonnet 5.5, medium | waiting on the merge of PR 74 |
| S-260 | The bodies of the cave chunks come in another order in each run | Sonnet 5.5, low | waiting on the merge of PR 74 |
| S-134 | Fix what the nightly autoplay finds | Sonnet 5.5, medium | waiting on the merge of PR 74 |

## Tune (`/tune`)
| # | Row | Model, effort | Status |
|---|---|---|---|
| S-109 | With Mikey: the full demo 1, decide what to fix | Opus 5.5, medium | waiting on S-137 |
| S-126 | Tune the walk animation | Sonnet 5.5, medium | waiting on S-137 |
| S-130 | Tune the climbing hands and the gaits | Sonnet 5.5, medium | waiting on S-137 |
| S-131 | Tune the smoke edge | Sonnet 5.5, medium | waiting on S-137 |
| S-141 | Tune the scatter; find the hitches and the slow first run | Sonnet 5.5, medium | waiting on S-137 |
| S-150 | Tune the obstacles again | Sonnet 5.5, medium | waiting on S-137 |
| S-155 | Check the tear and tumble values | Sonnet 5.5, medium | waiting on the next playtest |
| S-174 | With Mikey: tune demo 2 from S-167, add the tuning rows | Opus 5.5, medium | waiting on S-167 |
| S-192 | Tune the river look | Sonnet 5.5, medium | waiting on S-167 |

## Hygiene, Research and Bird's-eye (`/hygiene`, `/research`, `/birdseye`)
| # | Row | Model, effort | Status |
|---|---|---|---|
| S-211 | Bird's-eye: sort the inbox and the open lists; check the direction and the cycle | Opus 5.5, high | after the first Tune session |
