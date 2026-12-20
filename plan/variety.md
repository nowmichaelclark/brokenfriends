# Variety: each world gets its own character

Status: design note and first build, 2026-12-20 (Opus 5.5). It adds to
`recipe.md`. It does not replace it. Mikey's ask (Dec 20): a lot of
variety between worlds, "simple, mundane, wild, extraordinary and
everything in between", all from maths, not cookie-cutter models.

## What was there

- `recipe.rs` (S-218) makes seven **dials** for each seed: `rugged`,
  `wet`, `hollow`, `danger`, `cover`, `smog`, `strange`. One or two
  dials are heroes.
- Each system has a knob table, but all seven tables were empty. So
  the dials changed nothing (the map thread found the same: relief 550
  to 578 m in all 12 zones it drew).
- The game used the plain recipe (`recipe_seeded` was off).
- Each hero had a size of 0.6 to 1.0. So each seeded zone had one
  big difference, and no zone was simple or extraordinary.
- The ground, the smog and the sky had one palette: ochre and tan.

## The idea

A world has a **wildness** from 0 to 1 and the seven dials. The
wildness says how far the world is from an ordinary one. The dials say
in which directions it goes. A palette says how it looks.

1. **Wildness first.** `wild = unit("dials.wild") ^ 2.2`. The power
   makes most worlds calm or ordinary and a few extraordinary:

   | Class | Wildness | Share of 10,000 seeds |
   |---|---|---|
   | calm | below 0.15 | 42% |
   | ordinary | 0.15 to 0.45 | 28% |
   | wild | 0.45 to 0.8 | 20% |
   | extraordinary | 0.8 and more | 10% |

2. **Wildness scales the dials.** A hero has a size of 0.15 to 0.35 in
   the calmest world and 0.6 to 1.0 in the wildest. The other dials
   go from ±0.1 to ±0.25. The chance of a second hero goes from 10%
   to 60%.
3. **Extraordinary worlds get `strange` in zone 0.** Above a wildness
   of 0.65, `strange` grows to 1 (smooth step). Before, only later
   zones could be strange.
4. **A palette for each world.** `looks.rs` has 10 families of
   colours. Each family sets the flat ground, the steep rock, the rock
   bands, the dry beds, the haze and the sky. Seven are natural (ochre
   desert, grey basalt, red canyon, green moss, chalk, ash plain, dry
   grass). Three open only with `strange` (violet, teal salt,
   sulphur). `wet` makes green moss and dry grass more likely and the
   deserts less likely. Each world gets a small tint of its own
   (warmth and brightness).
5. **Derive, do not roll again.** The haze and the sky come from the
   palette. The smoke wall fades to the haze of the world. Thick smog
   makes the sky darker.

The plain recipe has wildness 0, all dials at 0 and the ochre palette.
It is the world of today, bit for bit (the fingerprint test).

## The knobs of the first build

Each knob has hard ends (`recipe.md`, "Limits"). The ends are a first
guess. The audit, bot and drop checks ran at them (see the PR).

| System | Dial | Knobs |
|---|---|---|
| Terrain | `rugged` | relief 300 to 560 m, ridge sharpness and rounding, erosion, fine roughness |
| Terrain | `wet` | the rain area that starts a riverbed, the basins that keep water |
| Water amount | `wet` | full lakes, the lowest lake level, ponds, wet rivers |
| Scatter | `cover` | rock and shrub chance, the size of the largest rock |
| Looks | `smog` | smog density 0.8 to 1.8 times |
| Looks | – | palette, sun height −18 to +14 degrees, warmth, brightness |

One rule between values (`fix`): in thick smog the sun goes at most 10
degrees down. A seeded zone also looks for its start point on a finer
grid when the 20 m grid has no flat place (`fine_start`).

The layout of the terrain (valley floor, warp, range spacing, massif,
floor hills) is not a knob yet. A change of it moves every lake and
river. In the seeded audit of 30 seeds, 13 zones then went over a gate.

## The audit of seeded worlds

Any change of the terrain moves the places of the old faults (lakes that
hang, rocks under the ground). The plain zones of seeds 1 to 30 have
one zone over a gate (seed 20, `water_hangs`). The seeded zones of this
build have five (seeds 1, 6, 11, 16 and 27), in the same rules:
`water_hangs` and `scatter_buried`. No new kind of fault. No limit was
changed. Seeds 1, 7 and 42 keep their own tight gates in the seeded audit
too. These gates come from their plain zones.

Next for this: the tries of `recipe.md` ("Promises and tries"), or a fix
of the two rules at their cause (a Fix session).

## Not in this build

These dials have no knobs yet, so a world whose hero is one of them
looks calm: `hollow` (caves) and `danger` (obstacles). Other threads
own the caves, the cave entrances, the cave water and the rock
structures now. They can read `recipe.dials` and `recipe.looks`:

- Caves: `hollow` for the count and size of systems, and the depth
  (the map thread: no cave is less than 40 m under the ground).
- Obstacles: `danger` for the density and the hard distance.
- Water looks: the lake colours can lean on the palette.
- Rock structures above ground: `cover` and `rugged` for the count,
  `strange` for odd shapes.
- Props: the rock props keep their own tan colour.
- Traits (S-226): one named big thing, for the extraordinary worlds.

## Tools

- `cargo run --release -p bf-worldgen --example recipes -- --count 60`:
  one line for each seed (class, palette, relief, smog, dials).
  `--table 10000`: the share of each class and palette.
- `--example audit -- --seeded`: the world audit on the seeded zones.
- `--example preview -- --seeded --maps-only --seed N`: relief and
  water maps with the palette of the world.
- `tools/look-tour.sh --recipe seeded`: the look tour of seeded worlds.
- In the game: seeded is the default for play. `--bf-recipe=plain`, or
  the Recipe line of the dev menu, gives the plain zone. A test
  (`--bf-test=`) and the bot use the plain zone unless they name
  `--bf-recipe=seeded`. A tape stores the recipe, so a replay makes the
  same zone.

## Questions for Mikey (taste)

1. Is 10% extraordinary and 42% calm a good mix? More wild worlds is
   one number (`wild_power`).
2. Which palettes does he like, and which should be rarer?
3. Seeded is the default in his build now (the coordinator asked on
   his behalf, 2026-12-20). Does he want it to stay?
