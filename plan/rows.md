# Agenda rows: the full text

`QUEUE.md` and `BEAR-QUEUE.md` have one short line for each row. This file
has the full text of each row. A session reads its row here. At the end, it
deletes the row here and in its queue.

## S-126

**Build: tune the walk animation from the playtest.** Read Mikey's notes and `anim_us` in `samples.jsonl` of the playtest. Change the defaults on `BfBearModel` (stride, bounce, waddle, springs) and keep `AnimParams::default()` in `anim.rs` the same. Fix what looks wrong at the marks.

Where: Claude Code. Model: Sonnet 5.5, medium.

## S-130

**Build: tune the climbing hands and the gaits from the playtest** (R18). Read Mikey's notes and the `limb_off`, `gait` and `grab` events. Change the defaults of the holds (`hold_step_m`, `hand_reach`, `hang_*`) and of the gaits (hop, lie, crawl, the speed scales on `Bear`). Keep `AnimParams::default()` and `GaitTuning::default()` the same as the exported defaults.

Where: Claude Code. Model: Sonnet 5.5, medium.

## S-131

**Build: tune the smoke edge from the playtest** (R14, `demo-1.md`). Read Mikey's notes, `smoke_m` and `smoke_s` in `samples.jsonl`, and the events `smoke_enter`, `smoke_leave` and `death:smoke:*` with their shots. Change the defaults on `BfSmokeEdge` (limits, wall speed, opacity, haze, card count). Check the frame time near the wall (overdraw) and cut cards if it is high.

Where: Claude Code. Model: Sonnet 5.5, medium.

## S-137

**Play: the feel test on the Intel GPU of the TUF.** Download the newest zip with `tools/get-build.sh`. Start it with `--gpu-index 0`. Claude already ran the three tests (`play-notes.md`, 2026-11-15). Play for 10 minutes. Send the zip, and one line each on: the new, cheaper look of the ground (S-139); the rocks, pebbles and dead shrubs (S-108), and if they pop in; the walk; the climb; the smoke wall.

Where: Mikey's TUF laptop. Model: Mikey.

## S-109

**Tune** with Mikey: play the full demo 1, decide what to fix. Demo 2 planning moved to S-142.

Where: Project chat. Model: Opus 5.5, medium.

## S-141

**Build: tune the scatter from the playtest** (wiki: `Broken Friends/Ground scatter`). Read Mikey's notes, the overlay line `scatter:` in the marks, and the frame time with the scatter on and off (dev menu). Change the defaults on `BfScatter` (density, size scale, ranges, collision) and `ScatterParams::default()` with them. If the draw calls or the chunk build time are too high on the Intel GPU, use the ideas in `inbox.md`. Also find the hitches of the Benchmark on seed 1 (one 400 ms frame on build ae685ec), the slow first 10 to 20 s of the first run (GPU 18 to 22 ms, not 12 ms), and the shader compiles in the first minute of play (`play-notes.md`, 2026-11-15).

Where: Claude Code. Model: Sonnet 5.5, medium.

## S-143

**Play: the integrated-graphics test on the Vivobook**, the same as S-137, when Mikey has the Vivobook again.

Where: Mikey's Vivobook. Model: Mikey.

## S-155

**Build: check the S-135 tear and tumble values from the next playtest.** Count the lost legs and the time on the ground in `report.md`. If legs still come off more than about 3 times in 30 minutes, lower `seam_damage_per_speed` again. Add a recorder line for the speed of each limb hit, so the next tune has data.

Where: Session chat (cloud worker). Model: Sonnet 5.5, medium.

## S-167

**Play: the first look at water and caves.** Download the newest zip. Start it with `--gpu-index 0`. Run the Water view, the Cave tour and the Benchmark, then play for 10 minutes. Send the zip and one line each on: the water colours, the swim, the first cave, the questions in `demo-2.md`. Also compare the new water (own light, opaque deep quads, no shadows on the water, S-180) with the old look: colour, ripples, sun glint, the bed through clear water (this was S-184). Also these taste questions (from S-163): can a fast river carry the bear over a fall? Is the paddle (0.8 m/s) too slow? Dry head and wet body, or a full soak? And which look tour pictures look right (they become the reference set, `looks.md`). Do S-137 in the same sitting.

New since the nature wave (PR 74), one line each: are the cave mouths dark enough? Are the falls too white or too big? Are the colour bands on the rocks too strong? Should the crystals stay white? Is the glowing green lake too strong? Should the alien rocks stay only in wild worlds? Known faults, no need to mark them: S-262.

Where: Mikey's TUF laptop. Model: Mikey.

## S-172

**Build: obstacles with water and caves** (R23). No obstacles in water or hole cells, a crumbling floor that drops the bear into a cave, stepping stones across rivers.

**State (2026-12-22).** The first part is done: no obstacle stands in water or within 2 m of it (PR 57), and none at a cave mouth (S-164). Left: the crumbling floor and the stepping stones across rivers.

Where: Session chat (cloud worker). Model: Sonnet 5.5, high.

## S-173

**Play: the demo 2 playtest.** The same as S-167, with the waterfalls, the cave light, the pools and the far walls. Play for 10 minutes and send the zip and notes.

Where: Mikey's TUF laptop. Model: Mikey.

## S-174

**Tune: tune demo 2 from S-167.** Read the zip and Mikey's answers. Write his decisions with him, and add the tuning rows.

Where: Claude Code (local). Model: Opus 5.5, medium.

## S-150

**Build: tune the obstacles again from the next playtest.** Read "Obstacles" in `report.md`. Check the rolling stones (hits per tell; the lane is now 1 to 2.5 m wide), the ash crust (falls against escapes; the shake is now 1.8 s) and the launch vents (the events end with `:dy=` and `:off=`: if a launch still misses, read them, and look at the marks for a bear that hits the face). Then change the defaults on `Obstacles` and `SimParams::default()`. Also check the new steer after a launch (`launch_steer_s`): the bear must not feel stuck on the wall or lose the grab at the ledge lip.

Where: Session chat (cloud worker). Model: Sonnet 5.5, medium.

## S-181

**Build: cut the water to 1.0 ms or less.** With the rivers (build 2e2d5f8), the lake views cost 1.1 to 2.2 ms and the river views 1.1 to 1.8 ms (target 1.0, `play-notes.md`). Test these in new processes with `--bf-water-<name>=<value>`: the smog fog of the water with a cheap own formula (fog costs about 0.5 ms), a dithered shore edge instead of blended shore quads (no blending at all), and fewer far quads (a 8 m quad from 150 m). Keep the look.

**State (2026-12-22).** These numbers are from build 2e2d5f8. The water is not the same now. Do S-258 first.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-183

**Build: why a lake view without water costs 14.5 ms.** The Water view without water is 2 ms above the Benchmark (12.5 ms). Find the cause (the bed under the lake, the open view, the far smog) with probes. Idea: draw the opaque water before the terrain, so that the bed under it is not shaded.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-191

**Build: longer rivers, if Mikey wants them** (S-162 in `game/assumed.md`). The rivers are short, steep streams because closed lakes catch most of the rain. Try more full lakes (`full_lake_chance`), a lower `wet_min_area_m2` or wider valley floors, and compare the river length and the rapids of seeds 1, 7 and 42 (`print_rivers_for_wet_areas`).

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-192

**Build: tune the river look from the playtest.** Read Mikey's notes on the rivers of S-167: the foam (about half of the cells are rapids), the flow speed of the ripples, the step where a river meets a lake. Change the defaults on `BfWater` (`foam_strength`, `flow_cycle_s`, `flow_ripple_gain`) and in `WaterParams` (`rapid_drop_m`, `mouth_slope`).

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-201

**Build: look at the falls and tune them.** Look at the tall and the wide fall of seeds 1, 7 and 42 in the Mobile renderer (after S-249). S-248 made each steep river step a cascade: its upper part shows the dark deep colour of a silty river between the foam (mark 4 of seed 12); look at the foam of a cascade (`cascade_slope`) too. Mikey wants white cascades (R30); other cascade colours can come later. Also: the jagged edge where the sheet meets the ground, the colour of the curtain, the splash cards, the mist. Fix what shows (`ground_offset_m`, the mask fade in `waterfall_mesh.rs`, `streak_*`, `foam_*`).

**State (2026-12-22).** PRs 39, 58 and 71 made the falls again, and the nature wave (PR 74, merged 2026-12-23) changed them once more. S-262 has the known faults. Off after PR 58, not looked at since: the round pool under a wide fall that runs into a lake, and fall 23 of seed 99, which rises like a ramp.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-202

**Build: true cliffs for the feature falls, if Mikey wants them** (S-165 in `game/assumed.md`). Carve a flat lip and a near-vertical drop with an overhang at the best candidate, and raise the river levels to match. Check that caves, obstacles and scatter still fit the carved ground.

**State (2026-12-22).** PR 39 built steep cliffs (3 to 1, no overhang) and falls from a creek to a great fall. What is left is a true overhang, if Mikey wants one (`game/assumed.md`, "Fall cliffs are steep").

Where: Claude Code (local). Model: Opus 5.5, high.

## S-203

**Build: the bear in a fall** (R11, R12, R18). Tune `fall_push_accel` from the recorder events `fall_in` and `fall_out`. Add the tumble, the wet parts and the splash on the bear when it stands in a curtain, and a spray when it enters the pool.

Where: Session chat (cloud worker). Model: Sonnet 5.5, medium.

## S-205

**Build: a Cave tour without caves, for the base cost.** With `--bf-caves=off` the Cave tour finds no cave and flies nowhere. Keep the cave data for the path, and hide only the cave meshes, rims and holes. Then the outside part gives the cost of the caves seen from outside (budget 0.3 ms).

Where: Claude Code (local). Model: Sonnet 5.5, medium.
## S-211

**Bird's-eye: the first look from above.** Sort `inbox.md` (delete what is built, group the rest by system, mark what fits `vision.md`). Give Mikey the list "Proposed, Mikey must decide" of `decisions.md` and the "Assumed" list of `game/README.md` as short taste questions; technical points that are in use for weeks become decisions if he agrees. Check the order of all agendas against demo 2 and the proc-gen direction. Write `QUEUE.md` again.

Where: Claude Code (local). Model: Opus 5.5, high.

## S-220

**Build: the water recipe** (`recipe.md`, "What each system row does"). System: `worldgen/water.rs`, `rivers.rs`, `waterfalls.rs`. Dial: `wet`; `strange` for the looks. Move the look weights of `pick_look`, `RIVER_LOOK_WEIGHTS` and the look tables (colour, clarity, density, viscosity) into data in `WaterParams`. Knobs, as a start: `lake_part_min`, `full_lake_chance`, `pond_part`, `wet_min_area_m2`, `river_part_min`, `river_part_max`, `flow_max_mps`. The bias of the look weights for `strange`: more milky, rust, mud and tar. Keep `bank_margin_m`, `min_depth_m` and the fall limits fixed.

**State (2026-12-22).** Part built (PR 64, `variety.md`): four knobs for the amount of water. Left: the look weights as data and the bias for `strange`.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, medium.

## S-221

**Build: the terrain recipe** (`recipe.md`, "What each system row does"). System: `worldgen/highlands.rs`. Dial: `rugged`; `strange` for the ground colours. Knobs, as a start: `relief_m`, `ridge_wavelength_m`, `ridge_sharpness`, `valley_at`, `warp_amount_m`, `massif_amount`, `erosion.strength`, `floor_height_m`. Move the 6 ground colours (`highlands.rs:661`) into `LookParams` as one palette; add two more palettes with weights and a bias for `strange`. Keep the spacing, the size, `max_bend_m` and the drainage step fixed. Check with the start point and the cave tests that a zone at each end still has a start point and a hillside for a mouth.

**State (2026-12-22).** Part built (PR 64, `variety.md`): relief, ridges, erosion and 10 ground palettes. Left: the layout knobs (valleys, warp, massif). They move each lake and river, so do them together with the landscapes of S-263 or before them, not at the same time.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, high.

## S-222

**Build: the cave recipe** (`recipe.md`, "What each system row does"). System: `worldgen/caves/`. Dial: `hollow`; `strange` for the wall noise. Move the ranges that are numbers in `build.rs` (lines 462 to 593 and 760 to 763) into `CaveParams`. Do not add a draw to the old counter `Rng`: a new seeded value uses `Draw` by name. Knobs, as a start: `systems_min`, `systems_max`, `depth_max_m`, `chamber_width_max_m`, `chamber_height_max_m`, `branch_max`, `loop_chance`, `sinkhole_chance`, `chamber_noise_part`, `tunnel_noise_part`, `bend_m`. Keep `roof_min_m`, `walk_slope`, `edge_margin_m`, `start_clear_m` and the grid fixed. Both ends must pass the tests of `caves/tests.rs`.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, high.

## S-223

**Build: the obstacle recipe** (`recipe.md`, "What each system row does", risk 10). System: `worldgen/obstacles.rs`. Dial: `danger`. Move the period and size formulas (lines 793 to 830) into data in `ObstacleParams`. Make `max_count` a weight table with a seeded mix: each zone has two or three main types (`Draw::pick`), and the other types are rare. Knobs: `density`, `hard_at_m`, `near_density`. Keep the tells of `game/obstacles.rs`, `clear_start_m`, `first_within_m` and the gaps fixed (fairness). The first obstacle of each main type near the start stays easy.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, medium.

## S-224

**Build: the scatter recipe and seeded prop shapes** (`recipe.md`, "What each system row does", risk 6). System: `worldgen/scatter.rs`, `props.rs`, `game/scatter.rs`. Dial: `cover`; `strange` for the shapes. Knobs: the `chance` and `size_max_m` of each class. `rock_mesh`, `pebble_mesh` and `shrub_mesh` take shape values from the recipe (bump, squash, cut, crown size), so each zone has its own rocks and shrubs. The number of variants and the triangles of each mesh stay the same, so the cost does not change. `BfScatter` makes its meshes again when the zone changes.

**State (2026-12-22).** Part built (PR 64, `variety.md`): the chance of rocks and shrubs and the size of the largest rock. 2026-12-26: seeded plants in place of the shrubs, rocks in the colours of the zone, and seeded rock shapes (`stones.rs`). Left: seeded pebbles. The nature wave (PR 74, merged) changed `game/scatter.rs`: read it again.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-225

**Build: the recipe for smog, sky and the smoke edge** (`recipe.md`, "What each system row does", risk 6). System: `game/atmosphere.rs`, `worldgen/smoke.rs`, `game/smoke_edge.rs`, the cave rock colour of `game/caves.rs`. Dial: `smog`; `strange` for the colours. Fill `LookParams`: fog colour and density, smog height, sky colours, sun colour, sun elevation, smoke colour, cave rock colour. `BfAtmosphere` sets these one time when the zone changes, not each frame. Knobs of the smoke edge: `swing_fraction`, `height_max_m`, the lobe list. The thin end of the fog density is fixed by speed: use the value of today as `lo` until S-228 gives a number. The front speed stays below the walk speed.

**State (2026-12-22).** Part built (PR 64, `variety.md`): fog colour and density, sky, sun height and smoke colour. Left: the smoke edge knobs, the smog height and the cave rock colour.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-226

**Build: traits and promises** (`recipe.md`, "Traits" and "Limits"). Add the trait table, the promise check after the zone is made, the tries (`attempt`, 3 at most), the fallback with no trait, and the log line for each failed promise. The first trait is "the great lake": it needs `wet` above 0.3, it sets the water knobs, and its promise is one lake of 40,000 m² or more. Show the trait in `describe()`. The recipe audit (`audit/recipes.rs`, level 2; add the promises to it) must show that fewer than 10% of 50 seeds need a second try. If not, change the trait so that it builds its lake on purpose.

Where: Claude Code (local). Model: Opus 5.5, high.

## S-228

**Speed: cost numbers and the corner test** (`recipe.md`, "The speed budget"). Add `--bf-recipe=corner:<system>`. For each system that has knobs, run the Benchmark and its tour with the corner recipe on the Intel GPU, one process for each. Add the cost numbers to the recipe audit (`audit/recipes.rs`; water triangles in view, fall area, props in one chunk ring, chamber triangles, transparent layers) and set each limit from the measured views. If a corner is over its target, make the range smaller and write the reason in the knob table. Write the numbers in `play-notes.md`.

Where: Claude Code (local, Mikey's laptop). Model: Sonnet 5.5, medium.

## S-229

**Mikey plays: seeded zones.** Mikey turns on "Recipe: seeded" in the dev menu and goes through five seeds (F4), about two minutes each. He says which zones feel different, which feel wrong, and which hero he likes. He also looks at the contact sheet of 12 zones. Then he answers the four questions of `recipe.md`. A Tune session writes his answers in `decisions.md` and changes the tables.

Where: Mikey's laptop.

## S-262

**Fix: the faults that stay from the nature wave** (PR #74). The night of 2026-12-23 fixed the big ones: the cave layout is steady (98% of the rooms stay after a small change of the ground), no flat blocks beside falls, no walls in lake floors, no square colour edges in the water, soft banks, round walls round high pools, deep water where a river comes into a lake, a smoke wall that covers the water, no teeth at the foot of rocks. Take the rest from the top; each one with its cause.

- Water (audit of 50 plain and 50 seeded zones, 2026-12-23): ragged edges (`water_shore_jag`, 346 places plain, 385 seeded; seeded 12 at (548, 605)); a wide river 6 to 8 m over its lake (plain 22 (399, -274)); a side stream that ends on the face of another fall (plain 3 (138, 539)); a fall 5 m under the bank of its pool (plain 1 (229, 201)); flat pools between the steps of a cascade end in a hard line on the rock (seeded 139 (-70, 456)); small steps (`water_step`); seeps that float to 1 m (`fall_float`); a few lake floor walls of 9 to 30 m (`lake_floor_wall`); a pool that is wider than the fall below it, so its water stands at the edge of the cliff beside the lip like the brim of a hat (plain 5 at (-257, -477): the ground there is 0.2 m under the water and has no rim; rare in 10 zones); the steps of a steep cascade show flat blue sides and a saw edge (plain 5 (-257, -477), plain 1 (-285, -175)).
- Banks: ribs stay on cliffs over 6 m (`bank_ribs`), and sharp crests where a wall between two waters has no room (`rim_crest`, 40% fewer since `round_rims`).
- Shadows: done on 2026-12-24 (`sun_map.rs`): soft hill shadows at any distance, no teeth. Left: the small plants and the obstacles past 100 m do not read the map.
- Rocks: shelves look like a loose slab (seeds 25, 38); `rock_foot_light` on 9 of 50 plain seeds and `rock_far_step` on 3; no test that the bear can climb the ways up. A change of the ground can still move a boulder field to another place (plain seed 3).
- Caves: the shadow of the terrain edge on the wall of a mouth has small teeth, the texels of the shadow map (the steps of 1 m are gone); crystals at the side of the room seem to hang in the air, and a pillar is smeared (seed 21, `cave_crystals`); `mouth_ring_gap` (12 px); a mouth more than 300 m away down a straight tunnel does not show.
- The bear: it climbs down into the edge of a rock deep in a cave, falls 0.74 m through it and is put back (plain seed 42, wander, at (27.3, -204.3, 335.5)); do it with the climbing.
- The bear: a small put-back at the stepping stones on seed 7 near (-256, 201) (from S-212; the collision and the heightmap do not agree there; not looked at again).
- Swim check (`--bf-test=swim-check`, plain and seeded): 5 faults, no wrong water level found. Three river spots (plain seeds 1, 42; seeded 7) are in the pool at the foot of a fall: the bear floats 6 to 20 cm low, probably because the fall pushes it down [unverified]. Pick a river spot away from a fall, or measure after the push. The fur is not dry in 75 s at two lakes (plain (-341, -376), seeded (-247, -161)).

Where: Claude Code. Model: Opus 5.5, high.

## S-263

**Build: the second half of the nature wave.** The first half made the systems whole. Not started: new kinds of water, falls and cave rooms; rock portals at the mouths of the old halls (`portal::place`, in the code, not in use; the outcrops of `rocks/lintel.rs` took their place on 2026-12-30); landscapes in `highlands.rs` (each change moves every lake and river); alien forms in more worlds, if Mikey wants them. One kind at a time: a look tour kind, an audit rule, two new seeds. Start after Mikey's play of PR #74, with the notes of that play.

**State (2026-12-24).** The first part is built, from a study of giant places in other games (`giant-places.md`): light that spreads from a hole, one star cavern in each world, giant pillars, rock ledges, wet rock beside the falls. **2026-12-25:** mineral worlds, with chimneys, blades, own water and crystals, terraces of hot springs, salt flats, impact craters, sand dunes, lava flows, slot canyons, round holes with lakes, hot lakes with rings of colour, petrified forests, stone towers, kelp forests and minerals that the seed invents (`mineral-worlds.md`, `living-worlds.md`); caves behind waterfalls and over lakes (`demo-2.md`, "Waterfalls"). Left: the rest of the list above.

Where: Claude Code. Model: Opus 5.5, high.

## S-252

**Speed: the cost of the swim splash and the wet fur** (S-163). The splash has up to 20 particles. The wet fur reads 8 part transforms each step near water. A swim that pushes on a bank uses 1 to 2 ray casts. Run the Water view with the bear in a lake on the Intel GPU, once with `splash_amount` 20 and once with 0. Also compare the cave tour before and after 1d129ec (S-186, the cave fog colour). Done when the numbers are in `play-notes.md`.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-255

**Check: the replay of a real playtest** (S-124, `game/systems/replay.md`). The bot's runs replay exact in the cloud. A play on Mikey's laptop is not measured yet. Run `tools/replay.sh ZIP --out replay.md` in the cloud on the first playtest zip that has `replay.tape`. If the build of the tape is not `main`, use the commit of `BUILD.txt`. Done when the drift of each zone is in `game/systems/replay.md`, "How exact it is", with the cause of the first check that is off.

Where: Claude Code. Model: Sonnet 5.5, low.

## S-256

**Speed: the cost of the follow camera** (S-247, and the new way of 2026-12-23). The camera casts a sphere against the bodies of the world (rocks, crusts, sand, stepping stones). With no room behind the bear, it tests 7 parts of its way over the head of the bear. Only a bear with no free place around it makes the camera try many pitches and turns. The fur shader now has a `discard` for the fade of the bear. Measure `BfFollowCamera` on the Intel laptop on a climb, at the foot of a hill and between stepping stones, and the GPU time of the bear with and without the fade. Done when the numbers are in `play-notes.md`, and the search is cheaper if a frame passes 0.5 ms.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-258

**Speed: the water, the falls, the caves and the rocks again** (S-208). The last GPU numbers are from build 2e2d5f8 (2026-11-15). Since then, the falls went from about 5 000 to between 23 000 and 42 000 triangles for each seed, the caves got caverns up to 380 m wide, far walls and haze, the caves got water, and rock forms (200 000 to 450 000 near triangles in a wild world) stand on the surface. None of this is measured on the Intel GPU. Run the Water view, the Cave tour and the Benchmark, plain and seeded, each in a new process. Also measure the first walk into the big cavern of seed 2: it froze for 816 ms before the shader warm-up of PR 61. Done when the numbers are in `play-notes.md` and each system over its target has a row.

Where: Claude Code (local, Mikey's laptop). Model: Sonnet 5.5, medium.

## S-259

**Fix: a narrow cave tunnel holds the bear and the camera** (found by the bot, S-171). On seed 1 (plain), the way from the mouth at (-448, -296) down to its chamber goes through a squeeze near (-221.5, 55, -371.5). The bot stayed there for more than 3 minutes: it climbed and fell again and lost both legs. The follow camera has no room, so it sat 0.2 m from the middle of the bear (16 clips) and a little under the floor (7 clips). Find out if the tunnel is too steep and too tight for the bear, or if only the bot is not good enough. The bot now takes the mouth with the shortest way. To see this place, put the bear at the point above. Two more places (2026-12-23): on plain seed 7, the tour goes in at (328, -160) and climbs and falls 10 times under a wall that leans over at (240, 102.4, -209.5); on seeded seed 29, the camera is 0.2 m from the bear at (272.9, -206.6, 150.7). On plain seed 12, near (238.3, 148.1, 304.4), the head of the bear is in the rock of the cave field but not in the mesh. The camera goes by the mesh there, and the probe still reports `below_ground`.

**State (2026-12-24).** The tunnels are open. The cause was solid rock: the sponge rooms and the rock forms of one cave filled the tunnels that go through them. The audit rule `cave_way_closed` found such a tunnel on 33 of 50 plain and 33 of 50 seeded zones, and now on none. The bot goes from a mouth to the big chamber on plain seed 1, on seeded seed 29 and on 10 of 10 new zones. The mouth of plain seed 7 at (328, -160) is not there now. What stays is the place on seed 12: look if the field and the mesh still differ there.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-264

**Build: the next part of the bear** (draft PR #121, `claude/bear-round-7` at 8cf9e8e). A tired bear pants on its rope until half its strength is back, a paw that finds no hold shows it, and the bear climbs up from a wedge. Built, and its GitHub checks pass. Left: the full check with long trips through many worlds, and Mikey's yes before it goes to `main`.

Where: Claude Code. Model: Opus 5.5, high.

## S-265

**Build: a slower throw and yank.** Mikey, 2026-12-31, on the films of the throw and the yank: "that's still super fast. I was hoping for something that looks more realistic and slow". Make two versions, a slow one and a slower one, film both at game speed, and let Mikey pick. Files: `rope_throw.rs` (the times) and `throw_pose.rs` (the body). A slower throw costs reach in a fall: check that the ring (`rope_sign.rs`) still tells the truth.

Where: Claude Code. Model: Opus 5.5, high.

## S-266

**Build: rappel.** Mikey, 2026-12-31: "maybe adding some nuance like being able to rapple downwards, better physics with the rope itself". Today LT is a plain slide down the rope. Done when the bear on its rope leans back with its feet on the wall, walks down with LT, bounds down with LT and the jog button, stops when the player lets go, and steps to the side with the stick. Test: a unit test for each rule, a scripted film down a cliff and into a cave, and the bear course before and after.

Where: Claude Code. Model: Opus 5.5, high.

## S-267

**Build: over the edge from the top.** With the spike in the ground near an edge, LT takes the bear backwards over the edge and into the rappel, with no fall first. Today it has to walk over and drop 0.3 m. Done when a scripted run does it on five cliffs of three seeds.

Where: Claude Code. Model: Opus 5.5, high.

## S-268

**Build: rope physics.** Two limits of `rope.md`: the rope is stiff like a bar when it catches the bear, and a bend does not slide along the rock, so a rope that goes sideways over a face makes a zigzag. Give the rope a small stretch with a damped end, and let a bend slip along the rock when the pull is stronger than the friction. Keep the one distance of the lab (hub wiki, `Lab/A rope with a spike`): no chain of bodies carries the bear.

Where: Claude Code. Model: Opus 5.5, high.

## S-269

**Build: the drawn rope has weight.** While the spike flies or comes back, the rope is a straight line. Make it a line of points with weight that trails behind the spike, whips at a yank, falls and lies on the ground. It is only the look: it never moves the bear.

Where: Claude Code. Model: Opus 5.5, high.

## S-270

**Build: switches in the game.** Mikey, 2026-12-31: "If you're not sure about something then you can add it as optional or toggleable in game". A page in the dev menu with the throw style and each new move. The replay tape writes a change of a switch, so a replay stays true.

Where: Claude Code. Model: Opus 5.5, medium.

## S-271

**Build: small moves.** From `inbox.md`: a short press of jump gives a low jump. Take more from there if they are small. Each one gets a switch (S-270).

Where: Claude Code. Model: Opus 5.5, medium.

## S-272

**Build: the camera on the rope** (`rope.md`, "What is left"). It must show the way that the bear swings, and in a rappel the ground below. The look belongs to the player (`game/systems/bear.md`), so ask Mikey with a film before it turns by itself.

Where: Claude Code. Model: Opus 5.5, high.

## S-273

**Fix: open faults of climbing and swimming.** From S-262: the bear climbs down into the edge of a rock deep in a cave and is put back (plain seed 42 at (27.3, -204.3, 335.5)); a small put-back at the stepping stones (seed 7 near (-256, 201)). From `inbox.md`: a very slippery wall is grabbed and lost two times a second (seed 1 plain near (369, 163)); 32 swims in 23 s in a shallow stream (plain seed 7 at (-478.6, 224.5, -147.9)); a fast river holds the bear 6 to 9 cm too low.

Where: Claude Code. Model: Opus 5.5, high.

## S-274

**Mikey watches and picks.** The films of the throw in its styles, the yank, the rappel and the step over the edge. Then two questions about feel: which throw, and how fast the way down is. In the game: hold Back (or F10), page "Bear and rope".

Where: Mikey.
