# The queue of the bear
Updated: 2027-01-01. Mikey asked for a queue of its own for the bear (2026-12-31). It has the rows for its movement, its rope, its climbing, its swimming and its look. The other rows are in `QUEUE.md`. One line for each row. The full text is in `rows.md`. `tools/check-plan.py` checks this file too: 60 lines at most, and the row numbers come from `QUEUE.md`.

Take the first **ready** row of "Build", unless Mikey names one. Specs: `bear.md` (the look and the animation) and `rope.md`. What the build does now: `game/systems/bear.md`, `game/systems/rope.md`.

## Waits on Mikey
| # | Row | Status |
|---|---|---|
| S-274 | Is the way down a wall fast enough? (The throw is picked: the heavy rope) | **ready** |
| S-272 | Try the camera on the rope and two more moves, all off now: keep which? | **ready** |
| S-275 | Put a lost limb back on with LB or F: are the time and the button right? | **ready** |
| S-276 | Leave the rope and its spike somewhere (hold LB or F): do the buttons feel right? | **ready** |

## Build
| # | Row | Play | Model, effort | Status |
|---|---|---|---|---|
| S-271 | Small moves: a short press gives a low jump, and more from the inbox | – | Opus 5.5, medium | **ready** |
| S-277 | Sewing looks: the mouth opens, the thread hangs, one arm holds on at a steep wall | – | Opus 5.5, medium | **ready** |
| S-203 | The bear in a fall | S-173 | Sonnet 5.5, medium | waiting on S-167 |

## Tune, Fix and Speed
| # | Row | Model, effort | Status |
|---|---|---|---|
| S-126 | Tune the walk animation | Sonnet 5.5, medium | waiting on S-137 |
| S-130 | Tune the climbing hands and the gaits | Sonnet 5.5, medium | waiting on S-137 |
| S-155 | Check the tear and tumble values | Sonnet 5.5, medium | waiting on the next playtest |
| S-252 | The cost of the swim splash and the wet fur | Sonnet 5.5, low | **ready** |
| S-256 | The cost of the follow camera after S-247 | Sonnet 5.5, low | **ready** |
