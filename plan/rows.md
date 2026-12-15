# Agenda rows: the full text

`QUEUE.md` has one short line for each row. This file has the full text
of each row. A session reads its row here. At the end, it deletes the
row here and in `QUEUE.md`.

## S-124

**Build: playtest replay** (`diagnostics.md`, "Later: replay"). Record the input of each physics tick in the playtest. A headless command replays a playtest with its seed and compares the bear's path with the recorded positions.

Where: Claude Code. Model: Opus 5.5, high.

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

## S-134

**Build: fix what the first nightly autoplay finds** (`diagnostics.md`, "Autoplay"). Read `autoplay-nightly.md` on the `game-latest` release and the "Autoplay" notes of the game builds. Fix the bugs that it shows (falls through the ground, errors, many stuck or climb loop events at one place). If a task of the tour is often "missed" on a seed, make the bot better (`playtest/autoplay.rs`). Also look at the small put-back (0.26 m) on seed 7 at the stepping stones near (-256, 201): the collision and the heightmap do not agree there.

Where: Claude Code. Model: Sonnet 5.5, medium.

## S-141

**Build: tune the scatter from the playtest** (`research/scatter.md`). Read Mikey's notes, the overlay line `scatter:` in the marks, and the frame time with the scatter on and off (dev menu). Change the defaults on `BfScatter` (density, size scale, ranges, collision) and `ScatterParams::default()` with them. If the draw calls or the chunk build time are too high on the Intel GPU, use the ideas in `inbox.md`. Also find the hitches of the Benchmark on seed 1 (one 400 ms frame on build ae685ec), the slow first 10 to 20 s of the first run (GPU 18 to 22 ms, not 12 ms), and the shader compiles in the first minute of play (`play-notes.md`, 2026-11-15).

Where: Claude Code. Model: Sonnet 5.5, medium.

## S-143

**Play: the integrated-graphics test on the Vivobook**, the same as S-137, when Mikey has the Vivobook again.

Where: Mikey's Vivobook. Model: Mikey.

## S-155

**Build: check the S-135 tear and tumble values from the next playtest.** Count the lost legs and the time on the ground in `report.md`. If legs still come off more than about 3 times in 30 minutes, lower `seam_damage_per_speed` again. Add a recorder line for the speed of each limb hit, so the next tune has data.

Where: Session chat (cloud worker). Model: Sonnet 5.5, medium.

## S-167

**Play: the first look at water and caves.** Download the newest zip. Start it with `--gpu-index 0`. Run the Water view, the Cave tour and the Benchmark, then play for 10 minutes. Send the zip and one line each on: the water colours, the swim, the first cave, the questions in `demo-2.md`. Also compare the new water (own light, opaque deep quads, no shadows on the water, S-180) with the old look: colour, ripples, sun glint, the bed through clear water (this was S-184). Also these taste questions (from S-163): can a fast river carry the bear over a fall? Is the paddle (0.8 m/s) too slow? Dry head and wet body, or a full soak? And which look tour pictures look right (they become the reference set, `looks.md`). Do S-137 in the same sitting.

Where: Mikey's TUF laptop. Model: Mikey.

## S-168

**Build: pools in caves** (`demo-2.md`, "Pools in caves"). Water at the low points of chamber floors, with the cave light. Parallel: S-169 to S-172.

Where: Session chat (cloud worker). Model: Sonnet 5.5, medium.

## S-169

**Build: the far walls of big chambers.** A second level of cave chunks (2 m voxels from about 48 m), hidden seams, and occluders from the cave shells if the Cave tour shows overdraw. Parallel: the water rows.

Mikey's first list (2026-11-15, his words in short; he says there are more):

1. **The water does not follow the ground and looks square**, not natural. First idea [unverified]: the water edge follows the quads of the mesh (2 m for lakes, 1 m for rivers), and the shore fade reads the depth only at the vertices (weak spot of S-160). Look at lake and river shores on seeds 1, 7 and 42, on steep and on flat banks. S-181 (Speed) has the idea of a dithered shore edge; do the two rows together or one after the other, because both change `water.gdshader` and the water mesh.
2. **A thing like bright smog deep in the caves.** Mikey is not sure that it is the smog. First ideas [unverified]: the cave fog takes the smog colour too far from a mouth (S-166), or a thing from outside still draws in the deep cave (the smoke wall cards, the sky, dust, mist; the deep-cave cut hides only the terrain). Run the Cave tour, make pictures in the chambers of seeds 1, 7 and 42, and turn the parts off one at a time.
3. **The camera sometimes goes through the ground.** First idea [unverified]: the follow camera reads the heightmap, and a ray only near a cave (S-164), so rocks, crust lids, cave rims and steep ground behind the bear can cut the view (`inbox.md` has two lines on this). Add a recorder probe that counts the frames with the camera below the ground or in a mesh, with the place, so the autoplay finds the places.

**State (2026-11-29, Fix session).** Bug 3 is fixed: the follow camera keeps its full clearance where it stops, above the highest corner of the 1 m cell (`motion.rs`, `HeightMap::cell_max_world`). The bot tour with camera turns (S-237) gave 13, 11 and 10 clips on seeds 1, 7 and 42 before (21 into Terrain3D, 5 near-plane cuts), and 6, 2 and 1 after (only obstacle bodies: S-247). Open:
- **Bug 1.** The fade at the shore is not the cause: a per-pixel shore fade and a full opacity at the opaque quads changed less than 0.3% of the pixels (taken out). The stair step of `42/shore_steep_land` is at the mouth of river #49 (-430, 26): look at the line where lake samples meet river samples [unverified]. Also the river sheets with square holes at drops (`1/river_mouth`). Use `tools/look-tour.sh --kinds shore_steep_land,river_mouth`.
- **Bug 2.** Seed 7, deep chamber, brightness 43.5: sun off 36.8; sun and ambient off 28.9; also grading off 23.6. Fog, dust, water, smoke wall, scatter and obstacles change nothing. The last 23.6 come from the cave material with no light: find what (`--hide sun,ambient,grade`). The sun reaches the deep walls because the deep-cave cut turns the shadows off.

Ask Mikey for the other bugs after these three, or read his marks in the next playtest.

Where: Claude Code (local). Model: Opus 5.5, high.

## S-170

**Build: the ragdoll, lost limbs and swim gaits in water** (R11, R12, R18). Lift and drag for each ragdoll part, floating lost limbs, a dog paddle from the limbs that the bear still has. Parallel: the cave rows.

Where: Session chat (cloud worker). Model: Sonnet 5.5, high.

## S-171

**Build: autoplay for water and caves** (`diagnostics.md`, "Autoplay"). Tour tasks: swim across a lake, get out at a bank, go into the nearest mouth, reach a chamber, stand in a fall. Caves in the nightly wander. Parallel: S-168 to S-170.

Where: Session chat (cloud worker). Model: Sonnet 5.5, medium.

## S-172

**Build: obstacles with water and caves** (R23). No obstacles in water or hole cells, a crumbling floor that drops the bear into a cave, stepping stones across rivers. Parallel: S-168 to S-171.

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

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-182

**Build: a water sweep script.** `tools/water-sweep.sh` runs the Water view once for each setting in a list, each in a new process, alternates "water off" between them, and writes one table of GPU ms (average of the 3 seeds, off subtracted). The noise of one run is about 0.5 ms, so each setting runs 3 times.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-183

**Build: why a lake view without water costs 14.5 ms.** The Water view without water is 2 ms above the Benchmark (12.5 ms). Find the cause (the bed under the lake, the open view, the far smog) with probes. Idea: draw the opaque water before the terrain, so that the bed under it is not shaded.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-191

**Build: longer rivers, if Mikey wants them** (S-162 in `game/assumed.md`). The rivers are short, steep streams because closed lakes catch most of the rain. Try more full lakes (`full_lake_chance`), a lower `wet_min_area_m2` or wider valley floors, and compare the river length and the rapids of seeds 1, 7 and 42 (`print_rivers_for_wet_areas`).

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-192

**Build: tune the river look from the playtest.** Read Mikey's notes on the rivers of S-167: the foam (about half of the cells are rapids), the flow speed of the ripples, the step where a river meets a lake. Change the defaults on `BfWater` (`foam_strength`, `flow_cycle_s`, `flow_ripple_gain`) and in `WaterParams` (`rapid_drop_m`, `mouth_slope`).

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-195

**Build: the cave light on the water.** Read the global uniform `bf_cave_sky` (`caves.rs`) in `water.gdshader`: use it for the water `AO` and the water fog, so a pool in a cave is dark. S-166 left the water files alone because S-162 changed them. S-168 needs this. Parallel: S-168.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-201

**Build: look at the falls and tune them.** Look at the tall and the wide fall of seeds 1, 7 and 42 in the Mobile renderer (after S-249). S-248 made each steep river step a cascade: its upper part shows the dark deep colour of a silty river between the foam (mark 4 of seed 12); look at the foam of a cascade (`cascade_slope`) too. Mikey wants white cascades (R30); other cascade colours can come later. Also: the jagged edge where the sheet meets the ground, the colour of the curtain, the splash cards, the mist. Fix what shows (`ground_offset_m`, the mask fade in `waterfall_mesh.rs`, `streak_*`, `foam_*`).

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-202

**Build: true cliffs for the feature falls, if Mikey wants them** (S-165 in `game/assumed.md`). Carve a flat lip and a near-vertical drop with an overhang at the best candidate, and raise the river levels to match. Check that caves, obstacles and scatter still fit the carved ground.

Mikey's first list (2026-11-15, his words in short; he says there are more):

1. **The water does not follow the ground and looks square**, not natural. First idea [unverified]: the water edge follows the quads of the mesh (2 m for lakes, 1 m for rivers), and the shore fade reads the depth only at the vertices (weak spot of S-160). Look at lake and river shores on seeds 1, 7 and 42, on steep and on flat banks. S-181 (Speed) has the idea of a dithered shore edge; do the two rows together or one after the other, because both change `water.gdshader` and the water mesh.
2. **A thing like bright smog deep in the caves.** Mikey is not sure that it is the smog. First ideas [unverified]: the cave fog takes the smog colour too far from a mouth (S-166), or a thing from outside still draws in the deep cave (the smoke wall cards, the sky, dust, mist; the deep-cave cut hides only the terrain). Run the Cave tour, make pictures in the chambers of seeds 1, 7 and 42, and turn the parts off one at a time.
3. **The camera sometimes goes through the ground.** First idea [unverified]: the follow camera reads the heightmap, and a ray only near a cave (S-164), so rocks, crust lids, cave rims and steep ground behind the bear can cut the view (`inbox.md` has two lines on this). Add a recorder probe that counts the frames with the camera below the ground or in a mesh, with the place, so the autoplay finds the places.

Ask Mikey for the other bugs after these three, or read his marks in the next playtest.

Where: Claude Code (local). Model: Opus 5.5, high.

## S-203

**Build: the bear in a fall** (R11, R12, R18). Tune `fall_push_accel` from the recorder events `fall_in` and `fall_out`. Add the tumble, the wet parts and the splash on the bear when it stands in a curtain, and a spray when it enters the pool.

Where: Session chat (cloud worker). Model: Sonnet 5.5, medium.

## S-204

**Build: falls in the autoplay** (`diagnostics.md`, "Autoplay"). Add the tour task "stand in a fall" (go to the foot of the tallest fall within 580 m, then climb into the curtain). Count `fall_in` events in the report.

Where: Session chat (cloud worker). Model: Sonnet 5.5, low.

## S-205

**Build: a Cave tour without caves, for the base cost.** With `--bf-caves=off` the Cave tour finds no cave and flies nowhere. Keep the cave data for the path, and hide only the cave meshes, rims and holes. Then the outside part gives the cost of the caves seen from outside (budget 0.3 ms).

Where: Claude Code (local). Model: Sonnet 5.5, medium.
## S-207

**Hygiene: make the docs agree with the plan.** `tech.md`, `demo-1.md`, `demo-2.md`, `diagnostics.md`, `local-setup.md` and `game/README.md` can have text from before demo 2 and from before the session types (R27). Fix each doc; do not change a rule. The session briefs are already done (S-206).

Where: Claude Code (local or cloud). Model: Sonnet 5.5, medium.

## S-208

**Hygiene: the weak spots of the first demo 2 wave.** Read the weak spots in the commits of S-160 to S-166 and S-180. For each one, name the row that has it, or add a row for the correct session, or write one line in `inbox.md`. Examples with no row: the water mesh build of 60 to 150 ms on the main thread (S-162), the stepped walls at river mouths (seed 7, river #49), the examples that only CI builds (S-161), the release library through a symlink (S-180).

Where: Claude Code (local or cloud). Model: Sonnet 5.5, medium.

## S-209

**Research: move `plan/research/` to the wiki** (R26). 15 notes. For each note, write one or more wiki articles in `wiki/Broken Friends/` of the hub (follow the hub's `CLAUDE.md` and `wiki/Wiki/Writing guide.md`), keep in the repo only the result that a spec needs, change the links, and delete the note. Do 4 or 5 notes in a session, and keep this row until the folder is empty.

**Done so far (2026-11-29):** climbing, freezes, gpu-speed, smog-and-budget and smoke-edge are now wiki pages (`Broken Friends/Climbing`, `Desktop freezes`, `Integrated GPU speed`, `Smog and the smoke edge`) and the files are deleted. 10 notes are left: autoplay, bear-animation, bear-model, caves-and-sdf, obstacles, playtest-recorder, ragdoll-and-limbs, scatter, simulations (and the README). **Links that a later session must fix** (they were in other sessions' files): `game/assumed.md` lines 255 (`freezes.md`) and 321 (`gpu-speed.md`); `plan/inbox.md` lines 18 (`climbing.md`) and 85 (`gpu-speed.md`); `tools/check-docs.py` line 53 (`DEFAULT_RESEARCH = 12` counts the notes; it is now 10 files, check what it expects). `game/systems/world.md` links `caves-and-sdf.md`, which is not moved yet.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, medium.

## S-211

**Bird's-eye: the first look from above.** Sort `inbox.md` (delete what is built, group the rest by system, mark what fits `vision.md`). Give Mikey the list "Proposed, Mikey must decide" of `decisions.md` and the "Assumed" list of `game/README.md` as short taste questions; technical points that are in use for weeks become decisions if he agrees. Check the order of all agendas against demo 2 and the proc-gen direction. Write `QUEUE.md` again.

Where: Claude Code (local). Model: Opus 5.5, high.

## S-212

**Fix: the visual and collision bugs that Mikey sees now** (Mikey, 2026-11-15). Do this row after the tool rows S-214 to S-216. These three bugs are the test of the tools: a tool must show each one before a session fixes it. Mikey gives one line for each bug in his own words (what he saw, and about where), or taps a mark in a play. For each bug: find the seed and the place (the mark, the newest zips in `~/Games/broken-friends-linux/playtests/`, or the fly camera), make a picture, and use `/fix`. Known places to look at first: the tall vertical panels beyond the lake of seed 42 near (-331, 451) (`inbox.md`), the stepped walls at the river mouths (seed 7, river #49), the cave rim (S-186 has it), and the small put-back on seed 7 near (-256, 201) (S-134 has it). The contact sheets and the tour report of 2026-11-29 are on Mikey's computer in `~/dev/bf-look/2026-11-29/`; he has seen the steep shore and deep chamber sheets.

Mikey's first list (2026-11-15, his words in short; he says there are more):

1. **The water does not follow the ground and looks square**, not natural. First idea [unverified]: the water edge follows the quads of the mesh (2 m for lakes, 1 m for rivers), and the shore fade reads the depth only at the vertices (weak spot of S-160). Look at lake and river shores on seeds 1, 7 and 42, on steep and on flat banks. S-181 (Speed) has the idea of a dithered shore edge; do the two rows together or one after the other, because both change `water.gdshader` and the water mesh.
2. **A thing like bright smog deep in the caves.** Mikey is not sure that it is the smog. First ideas [unverified]: the cave fog takes the smog colour too far from a mouth (S-166), or a thing from outside still draws in the deep cave (the smoke wall cards, the sky, dust, mist; the deep-cave cut hides only the terrain). Run the Cave tour, make pictures in the chambers of seeds 1, 7 and 42, and turn the parts off one at a time.
3. **The camera sometimes goes through the ground.** First idea [unverified]: the follow camera reads the heightmap, and a ray only near a cave (S-164), so rocks, crust lids, cave rims and steep ground behind the bear can cut the view (`inbox.md` has two lines on this). Add a recorder probe that counts the frames with the camera below the ground or in a mesh, with the place, so the autoplay finds the places.

Ask Mikey for the other bugs after these three, or read his marks in the next playtest.

Where: Claude Code (local). Model: Opus 5.5, high.


## S-220

**Build: the water recipe** (`recipe.md`, "What each system row does"). System: `worldgen/water.rs`, `rivers.rs`, `waterfalls.rs`. Dial: `wet`; `strange` for the looks. Move the look weights of `pick_look`, `RIVER_LOOK_WEIGHTS` and the look tables (colour, clarity, density, viscosity) into data in `WaterParams`. Knobs, as a start: `lake_part_min`, `full_lake_chance`, `pond_part`, `wet_min_area_m2`, `river_part_min`, `river_part_max`, `flow_max_mps`. The bias of the look weights for `strange`: more milky, rust, mud and tar. Keep `bank_margin_m`, `min_depth_m` and the fall limits fixed.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, medium.

## S-221

**Build: the terrain recipe** (`recipe.md`, "What each system row does"). System: `worldgen/highlands.rs`. Dial: `rugged`; `strange` for the ground colours. Knobs, as a start: `relief_m`, `ridge_wavelength_m`, `ridge_sharpness`, `valley_at`, `warp_amount_m`, `massif_amount`, `erosion.strength`, `floor_height_m`. Move the 6 ground colours (`highlands.rs:661`) into `LookParams` as one palette; add two more palettes with weights and a bias for `strange`. Keep the spacing, the size, `max_bend_m` and the drainage step fixed. Check with the start point and the cave tests that a zone at each end still has a start point and a hillside for a mouth.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, high.

## S-222

**Build: the cave recipe** (`recipe.md`, "What each system row does"). System: `worldgen/caves/`. Dial: `hollow`; `strange` for the wall noise. Move the ranges that are numbers in `build.rs` (lines 462 to 593 and 760 to 763) into `CaveParams`. Do not add a draw to the old counter `Rng`: a new seeded value uses `Draw` by name. Knobs, as a start: `systems_min`, `systems_max`, `depth_max_m`, `chamber_width_max_m`, `chamber_height_max_m`, `branch_max`, `loop_chance`, `sinkhole_chance`, `chamber_noise_part`, `tunnel_noise_part`, `bend_m`. Keep `roof_min_m`, `walk_slope`, `edge_margin_m`, `start_clear_m` and the grid fixed. Both ends must pass the tests of `caves/tests.rs`.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, high.

## S-223

**Build: the obstacle recipe** (`recipe.md`, "What each system row does", risk 10). System: `worldgen/obstacles.rs`. Dial: `danger`. Move the period and size formulas (lines 793 to 830) into data in `ObstacleParams`. Make `max_count` a weight table with a seeded mix: each zone has two or three main types (`Draw::pick`), and the other types are rare. Knobs: `density`, `hard_at_m`, `near_density`. Keep the tells of `game/obstacles.rs`, `clear_start_m`, `first_within_m` and the gaps fixed (fairness). The first obstacle of each main type near the start stays easy.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, medium.

## S-224

**Build: the scatter recipe and seeded prop shapes** (`recipe.md`, "What each system row does", risk 6). System: `worldgen/scatter.rs`, `props.rs`, `game/scatter.rs`. Dial: `cover`; `strange` for the shapes. Knobs: the `chance` and `size_max_m` of each class. `rock_mesh`, `pebble_mesh` and `shrub_mesh` take shape values from the recipe (bump, squash, cut, crown size), so each zone has its own rocks and shrubs. The number of variants and the triangles of each mesh stay the same, so the cost does not change. `BfScatter` makes its meshes again when the zone changes.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-225

**Build: the recipe for smog, sky and the smoke edge** (`recipe.md`, "What each system row does", risk 6). System: `game/atmosphere.rs`, `worldgen/smoke.rs`, `game/smoke_edge.rs`, the cave rock colour of `game/caves.rs`. Dial: `smog`; `strange` for the colours. Fill `LookParams`: fog colour and density, smog height, sky colours, sun colour, sun elevation, smoke colour, cave rock colour. `BfAtmosphere` sets these one time when the zone changes, not each frame. Knobs of the smoke edge: `swing_fraction`, `height_max_m`, the lobe list. The thin end of the fog density is fixed by speed: use the value of today as `lo` until S-228 gives a number. The front speed stays below the walk speed.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-226

**Build: traits and promises** (`recipe.md`, "Traits" and "Limits"). Add the trait table, the promise check after the zone is made, the tries (`attempt`, 3 at most), the fallback with no trait, and the log line for each failed promise. The first trait is "the great lake": it needs `wet` above 0.3, it sets the water knobs, and its promise is one lake of 40,000 m² or more. Show the trait in `describe()`. The audit (S-227) must show that fewer than 10% of 50 seeds need a second try. If not, change the trait so that it builds its lake on purpose.

Where: Claude Code (local). Model: Opus 5.5, high.

## S-227

**Fix tool: the audit checks recipes** (`recipe.md`, "How the world audit checks a recipe"). Add to the world audit of S-214: level 1 (10,000 recipes: ranges, `fix` rules, hero counts, a table for each dial), level 2 (the seeded zones of seeds 1, 7 and 42 in `cargo test` and of 50 seeds each night: shape rules, promises, time to make the zone), level 3 (corners: each knob at `lo` and at `hi`, a part of the list each night). Write the "Recipes" section of `audit.md`. Done when the audit runs with the empty knob tables of S-218 and fails in a test that gives it a knob with a range that breaks a rule.

Where: Claude Code (local or cloud). Model: Sonnet 5.5, high.

## S-228

**Speed: cost numbers and the corner test** (`recipe.md`, "The speed budget"). Add `--bf-recipe=corner:<system>`. For each system that has knobs, run the Benchmark and its tour with the corner recipe on the Intel GPU, one process for each. Add the cost numbers to the audit (water triangles in view, fall area, props in one chunk ring, chamber triangles, transparent layers) and set each limit from the measured views. If a corner is over its target, make the range smaller and write the reason in the knob table. Write the numbers in `play-notes.md`.

Where: Claude Code (local, Mikey's laptop). Model: Sonnet 5.5, medium.

## S-229

**Mikey plays: seeded zones.** Mikey turns on "Recipe: seeded" in the dev menu and goes through five seeds (F4), about two minutes each. He says which zones feel different, which feel wrong, and which hero he likes. He also looks at the contact sheet of 12 zones. Then he answers the four questions of `recipe.md`. A Tune session writes his answers in `decisions.md` and changes the tables.

Where: Mikey's laptop.

## S-247

**Fix: the follow camera goes into obstacle bodies** (found by S-237 in S-212). After the S-212 fix, all 9 camera clips of the bot tour (seeds 1, 7, 42) are in obstacle bodies: ash crust (`Crust22`, `Crust10`, `Crust13`), sinking sand (`Sand251`), stepping stones (`Step212_3`) and rocks (`RockBody0`). The camera tests only the heightmap. Make it also stop before these bodies (for example one ray cast from the target to the camera, without the bear's layer). Done when the bot tour with turns has no `in_shape` clip on seeds 1, 7 and 42, and the cost of the ray is in the commit. Also look at the 8 short `in_bear` clips of the bot tour of 2026-11-29 (seeds 12, 1, 7, 42; 0.1 to 1.7 s, 6 of them in the `climb` task): on a wall, even the highest pitch has no room.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-249

**Fix: the riverbed is a staircase on a steep bed** (found by the S-248 session, 2026-11-29). The bed stamp of the drainage step (2 m cells) makes treads of 2 m and risers of 2 m (45 degrees) where the bed is steep, and a comb of single low samples where the bed runs on a diagonal. The bank beside it slopes smoothly. Seed 12: the river below the tall fall near (-218, 287), and the diagonal reach near (-210, 272). Since S-248 the water follows this ground, so it shows as a ladder of flat pools with white cascade bars (`tall_fall` view, foreground). Make the carved bed follow the slope of the river line (for example, carve with the interpolated bed height, not the height of the cell). Done when the `tall_fall` view of seed 12 and a free view from above of (-216, 312) show a smooth bed, and the zone fingerprint change is in the commit.

Where: Claude Code (local). Model: Opus 5.5, high.

## S-253

**Fix: a thin dark line along the terrain edge of a cave rim** (found by S-186). On seed 1 (mouth at (-128, 321, 56), look tour kind `cave_mouth_above`) and seed 42 (mouth at (368, 172, 152), kind `cave_rim`), a 1 px dark sawtooth line (period about 1 cell) runs along the edge where the Terrain3D hole meets the rim mesh. It stays when the first ring cell sinks 0.5 cm, 1 cm or 2 cm, so it is not a height step [unverified: it may be the sun shadow of the terrain edge on the mesh, or a normal at the hole edge]. Test by turning the sun shadows off (`--hide sun`), by giving the rim mesh `shadow_mode` off and by a different hole edge normal in `terrain_light.gdshader`. Done when the line is gone in the three seeds, or the cause is written in `game/systems/caves.md`.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-250

**Fix: the camera-clip count of the autoplay is noisy** (found by S-163). The Game build of 05dcbb0 failed with 17 camera clips against the limit of 15. A rerun with no code change passed with 13. Runs showed 11, 13 and 17. The clip logs show climbs and obstacle shapes, not water. Find why the count changes from run to run (timing, the frame rate of the CI machine, a random source without a seed). Make the count the same on each run, or set a limit with a reason. Done when five runs of the autoplay on one commit give the same pass or fail.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-251

**Build: a better landing for the mouth teleport** (found by S-187). `Caves::nearest_landing` has no line-of-sight check. On seed 1 the bear lands behind a ridge, 30 m from a sinkhole, and the mouth barely shows. On seed 42 a river is between the bear and the mouth. Prefer a spot from which the mouth is in view, on the same side of the water, and nearer. Also, "Caves: off" hides only the cave meshes: the terrain holes at the mouths stay. Close the holes too, or say in the menu line that they stay. The dev menu panel is now 840 px high (S-219); it is cut on a window lower than about 900 px. Done when `--bf-test=mouth-check` checks the line of sight and passes on seeds 1, 7 and 42, with a picture of each landing.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-252

**Speed: the cost of the swim splash and the wet fur** (S-163). The splash has up to 20 particles. The wet fur reads 8 part transforms each step near water. A swim that pushes on a bank uses 1 to 2 ray casts. Run the Water view with the bear in a lake on the Intel GPU, once with `splash_amount` 20 and once with 0. Also compare the cave tour before and after 1d129ec (S-186, the cave fog colour). Done when the numbers are in `play-notes.md`.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-254

**Fix: lost limbs at 74 to 86 m/s, and a swim with no progress, in deep lakes** (found by `playtest/physics_check.rs`, 2026-12-13). Run `tools/bot-run.sh --seeds 2,12 --minutes 8`. On seed 2, the wander bot starts three tasks on the bed of lake 40. The ground there is about 134 to 155 m, and the water level is 325.6 m. Each time, a lost limb moves at 74 to 86 m/s (wander_6 near (283, 369), wander_7 near (208, 263), wander_9 near (243, 83)). Two times the bear then swims with the stick held, but stays in a 1 m circle for 10 s, at y 325.4. On seed 12 the same "no progress" happens in a swim at (349, 141, -163). Find out why the limbs come off and move so fast [unverified: the buoyancy over a deep water column]. Find out if a lake 170 to 190 m deep is intended (`water.rs`). If it is not clear, ask Mikey as a taste question. Find out why the swim makes no progress. Also: the bot should not start a wander task on a lake bed. Done when the three finds are gone on seeds 2 and 12, or each one has a named cause in `game/assumed.md`.

Done 2026-12-15: the fast limbs. Cause: the swim float spring grew with the depth and threw the bear up at 95 m/s from the lake bed. Now `float_max_rise_speed` (1.5 m/s) limits it. After the fix, seed 2 had no finds in 8 min. Still open: the wander start on a lake bed, and the seed 12 swim.

Where: Claude Code. Model: Sonnet 5.5, high.
