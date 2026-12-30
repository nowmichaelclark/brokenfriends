# Bare worlds: the shape of the land, the water and the caves

Mikey, 2026-12-26: "If we on planet earth only had the landscapes and the
water and everything else was gone; there would still be SO MUCH interesting
variety. And that's just on earth alone. There are countless planets that
would also have limitless amounts of variety even if they were stripped to
these bare essentials and I want to show that with this game."

He rated the worlds 3/10 (later 2/10) for "interesting to maneuver around".
This plan is the way up. Small decorations do not count.

## How we judge

- **The sheet.** `cargo run --release -p bf-worldgen --example world_shapes --
  OUT.ppm 1,2,3` draws the bare land, the plan of the caves and a cut through
  them, one row for each seed. Two rows must differ in structure.
- **The first minute.** Someone who walks in must see within a minute that this
  is another kind of place.
- **What the bear does.** For each kind of land and cave, note the routes to
  choose, climbs, drops, squeezes, swims, views and loops.
- **Scores.** A reviewer who did not build it gives 0 to 10 from pictures at the
  height of the bear, the sheet and the route of the bot. Low scores stay in the
  table at the end.
- **Speed.** Measure the build time and the frame time before and after.

Before (Dec 26, seeds 1 to 6): each system had one plan (a mouth, a long throat,
round halls in a chain), 8 to 31 rooms, and was 200 to 450 m deep. All land was
one formula: ranges with gullies.

## The basics of a planet (`geology.rs`)

The seed picks the colours, then a rock that has them, a second rock behind a
contact, the thickness and lean of the beds, two directions of cracks, gravity
(for the land only), how wet it is, its age, how the crust moved, what wore it,
and how often the water sank and stood still. The land and the caves both read
these numbers. So one world is coherent, and two worlds differ.

Rules that combine:

1. Hard rock over soft makes a cliff with an undercut and a fall. Soft over hard
   makes a bench. Beds that lean make ridges with one gentle and one steep side.
2. Rock that goes into water has its rivers under the ground and closed hollows.
   Other rock has valleys that branch.
3. The cracks have the same directions in canyons, fins, caves and river bends.
4. Age is a sequence. Limestone: slots, then hollows, then towers. A high plain:
   slots, then mesas, then a few buttes.
5. When the water sinks, a tube goes dry and a new one starts below: levels of
   caves 8 to 45 m apart, and side valleys that hang over the main one.
6. Weak gravity makes higher cliffs and towers; the water sets the widths.
7. Where the span is too wide for the rock, the roof falls: a dome over a hill of
   blocks, and in the end a pit that is open to the sky.

## The land (`landform/`)

The rock, the crust, the wear, the age and the water choose one of 22 landforms.
The second rock can have a second landform behind the contact. The two meet at a
wall. The landform makes the base, and the drainage finds the rivers, lakes and
falls in it. A river that is larger than the zone comes in at its edge.
`--example land_shapes -- OUT.ppm 1,2,3 all` draws each of them with no caves.

| Landform | What the bear does there | Water |
|---|---|---|
| Young ranges | Long climbs, valleys (the old formula, about 1 in 27) | Streams, lakes |
| Stone towers | Goes round and up steep towers on a plain | A slow river, or a bay with islands |
| Egg-box hills | Over passes from hollow to hollow | Closed ponds, a flat field |
| Stone forest | A maze of lanes between blades 30 to 60 m high | Pools |
| Rock fins | Long halls between walls, gaps from one to the next | Washes, a river |
| Table mountains | Loose rock, wall, ledge, wall, a flat top | Falls over the rim, lakes at the foot |
| Looping canyon | Down 100 to 200 m of ledges, or round a neck | One large river with two falls |
| Lava stairs | From bench to bench, columns at the edge | A fall and a pool at each step |
| Ice valleys | A deep trough, high side valleys, sharp ridges | Falls to 300 m, long lakes, bowls with a lake |
| Hogback ridges | Up the gentle side, down the broken one | Gaps with a river, side streams |
| Sunken strips | Steps, ramps and cracks along the faults | Long lakes |
| Flood channels | Flat floors between islands, round holes | Lakes at the dry falls |
| Stair of lakes | Swims a lake, climbs the dam to the next | 8 to 14 lakes in steps |
| Ring lake | Walks the rim, goes down to swim to the island | One deep lake, a gap where it runs out |
| Granite domes | Round backs, cut faces, skins of rock | Lakes between the domes |
| Badlands | Gullies and capped hills | Ponds on the high plain |
| Drowned maze | Swims canyons, climbs out to flat tops | One water in all canyons |
| Rimmed lakes | Over a rim, down a wall into deep water | Each lake has its own level |
| Broken plateau | Jumps and climbs between tilted blocks | Water where a block is gone |
| River walls | Walks a road 30 to 50 m over the plain | Shallow lakes |
| Wind hulls | Rows of long hills with a blunt end | Pools between them |
| Sea of dunes | Runs up a crest and slides down the slip face | Clear lagoons between the ridges |
| Ice front | Over and round cracks to a wall of ice | A bay with icebergs to climb on |
| Double ridges | Trenches between twin ridges, plates | Lakes that ridges shut in |

## The caves (`caves/kinds.rs`)

The rock and the way that the hole opened decide the plan, the section, the
rooms and the mouth. Sizes are real, but a squeeze is 1.5 to 2 m (the mesh has
1 m cells).

| Kind | Rock and cause | Shape | Source |
|---|---|---|---|
| Stream cave | Limestone, marble: water fills a tube, then cuts down | Tree of oval tubes over tall canyons, 3 to 6 m wide, to 30 m high; shafts of 9 to 60 m; levels | [Mammoth](https://nps.gov/maca/learn/nature/how-mammoth-cave-formed.htm), [JNCC](https://data.jncc.gov.uk/data/c144ac6d-f6d0-44e6-8356-62b6a9d62c96/gcr-v12-karst-and-caves-of-great-britain-c3.pdf) |
| Maze | Gypsum, dolomite: water rises through a thin bed with cracks | A grid of slots up to 3 m wide, higher at the crossings, 2 or 3 levels | [Optymistychna](https://en.wikipedia.org/wiki/Optymistychna_Cave) |
| Salt cave | Salt: floods cut fast, then sand lifts the stream | Narrow winding canyon, then a low flat hall to 40 m wide; drop shafts | [Bosák](https://ojs.zrc-sazu.si/carsologica/article/download/484/472/956), [Frumkin](https://cris.huji.ac.il/en/publications/salt-cave-cross-sections-and-their-paleoenvironmental-implication/) |
| Pillar hall | Quartzite, sandstone: a weak bed washes out grain by grain | Wide flat halls (to 100 m) with pillars like an hourglass; beds that fell in join levels | [Aubrecht](https://hrcak.srce.hr/file/48543), [Sauro](https://amsdottorato.unibo.it/id/eprint/6248/2/Sauro_Francesco_tesi_finale_fs_corretto.pdf) |
| Acid cave | Sour gas from below | Big smooth rooms at levels, blind cracks in the floor, sponge round the edge | [Palmer](https://legacy.caves.org/pub/journal/PDF/V62/v62n2-Palmer.pdf) |
| Warm cave | Hot water and steam from below | Spheres on spheres like a bunch of grapes, over a warm lake | [Budapest](https://ojs.zrc-sazu.si/carsologica/article/download/186/175/362) |
| Lava tube | Basalt: the lava ran out from under its roof | One long tube down the slope, to 21 by 18 m, with benches, steps to 12 m, holes in the roof | [Kazumura](https://legacy.caves.org/pub/journal/PDF/V59/V59N2-Allred.pdf) |
| Drained vent | Basalt | A bottle: a small hole over a vault 120 m deep | [Thríhnúkagígur](https://insidethevolcano.com/the-volcano) |
| Ice cave | Ice: melt water | A winding slot that closed over, a deep round shaft (moulin) | [Gulley](https://www.cambridge.org/core/journals/journal-of-glaciology/article/cutandclosure-origin-for-englacial-conduits-in-uncrevassed-regions-of-polythermal-glaciers/1DE02797AC47B3A01FC80CA4423C5449) |
| Crack cave | Any hard rock: blocks slide apart | Tall parallel slits with wedged blocks | [BGS](https://nora.nerc.ac.uk/id/eprint/514814/1/Barron_etal_2016_Gulls-ERT_in_Cotswolds_Geomorph268_NORA.pdf) |
| Block cave | Granite, any cliff foot | The gaps between fallen blocks, light from many sides | [NPS](https://home.nps.gov/subjects/caves/talus-caves.htm) |
| Ore dome | Limestone with copper ore: the ore shrinks and the rock over it sinks | A dome 15 to 80 m wide over tilted blocks, a crack round it, green pockets under it | [Bisbee](https://www.bisbeeminingandminerals.com/_files/ugd/6ae83b_05e18b5bd57f4e41a2db5068f8242180.pdf?index=true) |
| Bead rooms | Ironstone: soft rock under a hard crust falls out | Small low rooms on a string under one cliff lip, many mouths | [Carajás](https://pmc.ncbi.nlm.nih.gov/articles/PMC9556595) |
| Fallen hall | Soluble rock, basalt: the roof of a great hall got too thin | A hall to 75 m wide with a hole in its roof, a hill of rock under it, windows high in the wall | our own rule |
| Shelter, arch, tunnel | All: undercut at a soft bed, a river through a neck | One room open to the day, or a way right through | [NPS](https://www.nps.gov/nabr/learn/nature/geologicformations.htm) |

No cave is made of copper or of solid quartz: we found none. Copper paints the
pockets under a dome. Quartz stays as walls and fins when the softer rock goes,
lines flat clefts in granite, or is the sand of a quartzite hall.

A world has one to three large systems of different kinds, many small caves, and
places where one kind breaks into another. A younger process cuts an older cave.

### How the caves are made

- `caves/duct.rs` has one solid, the duct: a line with a width, pushed up from
  a floor to a roof, with a profile. It makes canyons, halls, bells and pillars.
- `caves/kinds/dig.rs` has the tools: a passage grows step by step and turns
  away where the rock over it gets thin. A way out ends where the slope cuts it.
- `caves/kinds/flow.rs`, `rooms.rs` and `small.rs` have one recipe for each kind.
  `caves/kinds/mod.rs` picks the kinds from the rock and joins two of them.
- The old plan (`caves/build.rs`) makes the great halls, in some worlds, and the
  small caves behind falls and over lakes.
- Look: `--example cave_kinds` (plan, side, numbers), `--example cave_eyes`
  (pictures from inside with no game) and `--example cave_costs`.

### The rock of the walls and the depth (batch 4, 2026-12-27)

- `caves/grain.rs`: the rock breaks the walls in its own way. Limestone,
  gypsum and mudstone show beds as ledges, granite blocks along its cracks,
  basalt columns, soft rock flutes, and ice cups. A ledge is a step that the
  bear can stand on. The same rule draws the lines in `cave.gdshader`.
- `caves/kinds/deep.rs`: a large system goes 80 to 250 m down, also under flat
  land. It has shafts with ledges, a last great room, and links into its
  neighbours. The way down has a way for the bear on foot.

## The crystals that shape a space (`caves/crystals`)

- Gypsum beams grow in a pool that stays still and warm for ages: few and huge,
  in all directions, to 12 m long
  ([Naica](https://pmc.ncbi.nlm.nih.gov/articles/PMC6311688)). They are bridges and
  ramps. Quick cooling makes many short blades.
- Quartz stands in flat clefts and geodes, to 6 m
  ([record sizes](https://msaweb.org/AmMin/AM66/AM66_885.pdf)).
- Salt grows as cubes, a stair of blocks
  ([Merkers](https://www.mineral-exploration.com/mepub/merkers.htm)).
- Calcite fills cracks, and the rock between goes away: boxes and ladders
  ([Wind Cave](https://www.nps.gov/wica/learn/nature/speleothems-boxwork.htm)).
- Each stand of the water leaves a level line of shelves and cones in all rooms.
- Out of doors, veins stay as walls 5 to 30 m high
  ([Pfahl](https://en.wikipedia.org/wiki/Pfahl_(Bavarian_Forest))), and springs
  under a lake that dried leave towers to 43 m
  ([Trona Pinnacles](https://en.wikipedia.org/wiki/Trona_Pinnacles)).

Weak gravity lets crystals and columns grow larger than on Earth: a guess of
ours for this game [unverified].

### The giants out of doors (batch 5, 2026-12-27, `giants/`)

A planet has places where a mineral stands as one giant thing that the bear
climbs. The rock of the place picks the kind: beams of gypsum, a fan of quartz
columns, cubes of salt, walls of vein rock, basalt columns, boxwork, towers of
tufa, tilted slabs and roses of gypsum. They stand 20 to 50 m tall. Each has a
way up on foot or by hand: fallen columns are ramps, cubes are stairs. A cave of
gypsum can have a hall that beams cross from wall to wall.

`--bf-test=giant-check` walks the test bear up each one and notes the height
that it reached in 40 seconds. `--example giants` draws them with no game.

## Seas and plains (2026-12-27)

About one seeded world in six has a sea (`landform/sea.rs`). The planet says how
much water there is, and the land how much of it can go under: towers become
islands, ice valleys fjords, lava stairs a coast of cliffs. The sea is one still
lake. Waves wear the ground near its level smooth, and its floor has banks.

A plain has long low swells and old stream beds (`landform/flats.rs`), so the
new rivers bend. Before, they ran in straight lines along the grid.

## What the reviews changed (2026-12-27)

A fresh reviewer scored land 5 of 10, caves 3.5: paint on smooth cliffs, bare slopes,
round tunnels, opaque water. What came of it:

- `landform/cliffs.rs`, `ledges`: the wall over some layers steps back, so the
  ledge lies at the height of its band. It ends and starts again along the wall.
- `landform/cliffs.rs`, `runnels`: gullies that go down with the slope, and low
  steps of rock on gentle ground.
- `landform/cliffs.rs`, `joints`: blocks fell out of the walls along upright
  cracks, so a wall has bays, chimneys and buttresses.
- `landform/cliffs.rs`, `weather`: the valleys and the bowls that water and the
  places cut were smooth. They get blocks, ribs and ledges too. This only adds
  rock, and it stays 5 m off the water, so no lake runs out.
- `Dig::varied` (`caves/kinds/dig.rs`): a passage has squeezes, wide low rooms
  and tall slots along its way. Its ends and the parts under a thin roof stay.
- `rims.rs`: `round_crests` takes the teeth off the crests beside water, and
  `sink_bumps` gives a steep river a deeper bed.
- The bare lands have no lattices, no knots, no stone rings and no ribs like
  bones, among the rocks or at the cave mouths (`rocks/mod.rs`, `portal.rs`).

The next review: land 5.5, caves 4.5. What came of it:

- `landform/pavement.rs`: bare rock looks out of the ground in patches, by its
  kind: beds as low steps, limestone with open cracks, humps of basalt, round
  backs of granite. It adds rock only, and stays 5 m off the water.
- `fall_site.rs`, `slant`: the water of a steep fall slides down the rock between
  its steps. `waterfall_mesh.rs`: water that lands on a ledge starts slowly again.
- `drainage.rs`: a flat floor fills with an uneven slope, so its river bends.
- `GrainWorld::bank`: the floor of a cave by its rock: fallen slabs, ridges of
  lava, the bed of a stream, basins of lime.
- `cave.gdshader`: basalt is made of six-sided columns, with no beds. The ground of
  a mouth has the tile and the shade of the terrain, so it is no ring.

The third review: land 5.5, caves 4.

## Caves with levels, and mouths that belong to the hill (2026-12-28)

A fourth fresh reviewer scored the 2:14 PM build: land 5.3 of 10, caves 4.7. The
worst were round tunnels, flat empty floors and mouths like drilled holes. So:

- `Dig::events` (`caves/kinds/dig.rs`): along a tunnel there are side loops,
  alcoves, balconies, chimneys and falls of roof, by the rock. `bays.rs`, `uneven`:
  a hall has terraces along its wall and the bed of a stream across its floor.
- `Dig::flare`: a mouth widens to an arch with rubble at one side. `brows.rs`: the
  hill comes forward over it as a small cliff.
- `drop_what_floats` (`caves/kinds/mod.rs`): no pile of blocks hangs in the air.
- `cave.gdshader`: the ground of a mouth has the layers of the terrain, and the
  depth of a point behind it, so no scraps of it lie on the slope.
- `mouth_caps.rs`: from outside, the rock past the dark end of a way in is not
  drawn.

## Rock groups, rifts, cut banks and halls with no roof (2026-12-29)

The big shapes of a land differ, but the ground round the bear was a smooth sheet.
So the open ground now has shapes of 2 to 30 m.

- `landform/outcrops.rs`: groups of rock 2 to 9 m high on dry, gentle ground. The
  rock sets the form: blocks with corridors, domes, tors, columns, earth cones, salt
  teeth, ice slabs. They cover 3 to 13% of the ground. A last pass takes away walls
  that are one sample thick.
- `landform/rifts.rs`: cracks 9 to 34 m deep, most where the crust is pulled apart.
  A rift has a ramp in, stuck blocks, a ledge, bridges with a way under them, and a
  stair or a wall at its end. It stays 22 m off all water.
- `channel.rs`: a river cuts a steep bank on the outside of a bend and lays a
  bar of gravel inside it.
- `CaveKind::Sunken` (`rooms.rs`): a great hall whose roof fell in. The day falls on
  a hill of rock, and old ways look down on it from the wall. This is how the pits
  of soluble rock and the skylights of lava tubes start.
- `camera_probe.rs` tests the camera against the walls as drawn. Before, it used the
  rock field, which holds shelves too thin for the mesh.

## Sand, ice and broken mouths (2026-12-29)

A fifth fresh reviewer scored the batch before this one: land 5.2, caves 4.9. The
worst were mouths like drilled holes, smooth ground near the bear, and cave walls
with hard patches. So:

- `cave.gdshader`: the grain and the light follow the smooth slope of a wall. Before,
  each triangle had its own, like a heap of paper.
- `caves/kinds/fronts.rs`: a mouth has the outline that its rock breaks into. Beds
  leave a wide slot or a stair, blocks leave square gaps, columns leave a roof of
  small steps, and a crack leaves a split that leans. The face stands where the
  rock closes over the way, not at its foot. The cut line at a mouth has no kinks.
- `landform/sand_ice.rs`, `Kind::Dunes`: one wind makes ridges with lagoons or
  crescents, and three winds make stars to 95 m high. The slip face has the slope of
  loose sand (31 degrees).
- `Kind::IceFront`: a glacier with cracks that end somewhere, a wall 40 to 74 m high
  in a bay, and blocks that turned over in the water. Its ice is water, nitrogen or
  sulphur dioxide (`GroundPalette::of_ice`).
- `terrain_light.gdshader`: a finer grit near the eye. Loose sand has no pits.
- `ground_tile.rs`: each rock has its own ground at the feet of the bear (mud plates,
  salt ridges, broken quartzite). `Zone::bare` marks bare rock: it has the colour of
  the cliffs, sharp low steps, and fields of boulders.
- `GroundPalette::not_black`: dark ground keeps enough light to show its shape.

## Broken rock (2026-12-29)

A sixth fresh reviewer: land 5.3, caves 4.8. The worst were pits like drilled
shafts, smooth cave floors and minerals like spots of paint. So:

- `cave_stones.rs`: stones of 0.3 to 2.5 m lie in fields on cave floors, by the
  rock: slabs, blocks, short columns. They are exact faces, so the bear can climb
  them.
- `Dig::slump`: most pits have one side that slid in, a slope with rubble.
- `cave.gdshader`: a mineral comes out under a bed and out of cracks, and stains
  the rock round its crust. Flowstone and gypsum cover nearly the whole wall.
- `scatter.rs`: a land with cliffs has groups of boulders, more under a cliff, with
  the tile and the tone of their rock.
- A seventh reviewer: 5.0 and 4.8. The mouths were drill holes, because the rock
  had no grain there. Now a pit is a block between cracks (`Duct::facet`).
- `waterfall.gdshader`: falling water is a veil of strands with the rock behind it.
