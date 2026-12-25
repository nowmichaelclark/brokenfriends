# Giant places: what other games do, and what we took

Status: study and first build, 2026-12-24. Mikey (Dec 24):
look at giant caves, mountains and waterfalls in other games, "for
inspiration for what ours can improve on with proc gen". Do not break the
speed. We take ideas (scale, layers, light, how a view opens). We take no
place, name or art of a game.

## The study

| Source | What it does | Read |
|---|---|---|
| Zelda: Breath of the Wild, two talks at CEDEC 2017 ([notes in English](https://gist.github.com/idbrii/e39fe96279aa1670319bfa521d907399)) | Triangle shapes of three sizes: a mark to walk to, a hill that hides the next thing, and a small one for the rhythm. The view opens bit by bit. | the notes |
| Elden Ring, Siofra River ([Gamepressure](https://www.gamepressure.com/editorials/elden-ring-the-location-that-made-fall-in-love/za53b), [PC Gamer](https://pcgamer.com/some-of-elden-rings-best-moments-are-buried-deep-underground)) | A plain way in, then a huge room. The roof has lights like stars. The light has a colour that the world above does not have. High pillars are the marks. | the articles |
| Minecraft 1.18 caves ([wiki](https://minecraft.wiki/w/Cave)) | Huge open caves with pillars from the floor to the roof, long thin tunnels, and water at levels. All from noise. | the page |
| Deep Rock Galactic | Room shapes joined by tunnels, then big parts (arches, pillars) for each biome, then noise. | accounts of players only [unverified] |
| Far Cry 5 ([PlayStation blog](https://blog.playstation.com/2018/03/22/the-procedural-world-generation-of-far-cry-5/)) | Tools that make rivers, cliffs and plants follow from the ground. | the page |
| Hang Son Doong, a real cave | Where the roof fell in, a shaft of daylight stands in the dark. | not read in detail [unverified] |

What our pictures showed next to these (seeds 1, 7, 12, 42, 404): the caves
were an even, dim brown with no bright place and no dark shape in front.
The mountains were smooth dunes with no rock layers. The rock beside a fall
was as dry as the rest.

## What we took

| Idea | From | What it changed |
|---|---|---|
| One bright place in the dark | Son Doong, Zelda | The light on the floor under a hole now lights the walls and the roof around, with soft shadows behind pillars. The smoky air round the shaft glows, so the forms in front are dark shapes. |
| A roof like a night sky | Elden Ring | The widest dark cavern of each world has small glowing points on its roof, in long drifts. Its light, its haze and the points have one of four cool colours. One in each world, so it is a find. |
| Pillars as marks | Elden Ring, Minecraft | Each cavern of 200 m or more has giant pillars from the floor to the roof, not in the middle. The far walls show the thick forms too, so a pillar is there from any distance. |
| Rock layers and ledges | Zelda, canyons | Steep dry slopes have cliffs and ledges, thick and thin, hard and soft. The colours have thin layers. Gullies are darker and edges lighter. |
| Wet rock beside a fall | Zelda, real falls | The rock beside each fall is dark and wet, with streaks. More at the foot, and more for a high fall. |

How each part works now: `game/systems/cave-rooms.md` ("Giant caverns")
and `game/systems/world.md` ("Rock layers").

## What it moves

The ledges come after the water and the caves of the zone, and keep away
from both. So each lake, river, stream, fall and cave is where it was. The
ground on steep dry slopes changes. The obstacles, the scatter and the rocks
on it find new places. A wide cavern gets pillars, so some of its pools
have a new shape.

## What it costs

Measured in the cloud on 2026-12-24 against the build with the same fixes
and without these changes. The laptop is not measured.

| What | Before | After |
|---|---|---|
| Ledges, one zone, on the worker | none | 0.27 s |
| Ground colours, one zone, on the worker | 0.27 s | 0.31 s |
| Cave tour, software GPU at 960 x 540, plain 1, 7, 42 | 96, 123, 101 ms a frame | 92, 118, 97 ms |
| Water view, the same | 192, 186, 169 ms | 191, 184, 171 ms |
| Draw calls and transparent layers | | the same |
| Cave triangles near the widest cavern of seed 7 | 191k | 252k (other worlds have 340k) |

The faster erosion of the same day saves 1.1 s for each zone, so a zone
takes less time than before. If the caves are too slow on the laptop, take
these out first: `shaft_air` 0, then `star_light` 0 (exports of `BfCaves`).
