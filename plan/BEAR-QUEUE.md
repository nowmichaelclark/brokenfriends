# The queue of the bear
Updated: 2026-12-31. Mikey asked for a queue of its own for the bear (2026-12-31). It has the rows for its movement, its rope, its climbing, its swimming and its look. The other rows are in `QUEUE.md`. One line for each row. The full text is in `rows.md`. `tools/check-plan.py` checks this file too: 60 lines at most, and the row numbers come from `QUEUE.md`.

Take the first **ready** row of "Build", unless Mikey names one. Specs: `bear.md` (the look and the animation) and `rope.md`. What the build does now: `game/systems/bear.md`, `game/systems/rope.md`.

## Waits on Mikey
| # | Row | Status |
|---|---|---|
| S-274 | Watch the films of the rope and pick the throw, or try it in the game | waiting on S-265, S-266 |

## Build
| # | Row | Play | Model, effort | Status |
|---|---|---|---|---|
| S-264 | The last bear round (PR #121): the full check, then Mikey's yes | S-137 | Opus 5.5, high | **ready** |
| S-270 | A page "Bear and rope" in the dev menu: each new move has a switch | S-274 | Opus 5.5, medium | **ready** |
| S-265 | A slower, more real throw and yank, in two versions | S-274 | Opus 5.5, high | **ready** |
| S-269 | The drawn rope has weight: it trails behind the spike, whips and falls | S-274 | Opus 5.5, high | **ready** |
| S-266 | Rappel: feet on the wall, walk down, bounds, a brake | S-274 | Opus 5.5, high | **ready** |
| S-267 | Over the edge from the top, down the planted rope | S-274 | Opus 5.5, high | **ready** |
| S-268 | The rope gives under a load, and it slips sideways over an edge | S-274 | Opus 5.5, high | **ready** |
| S-271 | Small moves: a short press gives a low jump, and more from the inbox | S-274 | Opus 5.5, medium | **ready** |
| S-272 | The camera on the rope | S-274 | Opus 5.5, high | after S-274 |
| S-203 | The bear in a fall | S-173 | Sonnet 5.5, medium | waiting on S-167 |

## Tune, Fix and Speed
| # | Row | Model, effort | Status |
|---|---|---|---|
| S-273 | The open faults of climbing and swimming | Opus 5.5, high | **ready** |
| S-126 | Tune the walk animation | Sonnet 5.5, medium | waiting on S-137 |
| S-130 | Tune the climbing hands and the gaits | Sonnet 5.5, medium | waiting on S-137 |
| S-155 | Check the tear and tumble values | Sonnet 5.5, medium | waiting on the next playtest |
| S-252 | The cost of the swim splash and the wet fur | Sonnet 5.5, low | **ready** |
| S-256 | The cost of the follow camera after S-247 | Sonnet 5.5, low | **ready** |
