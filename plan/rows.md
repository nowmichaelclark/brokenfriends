# Agenda rows: the full text

`QUEUE.md` has one short line for each row. This file has the full text
of each row. A session reads its row here. At the end, it deletes the
row here and in `QUEUE.md`.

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

**State (2026-12-22).** The nightly wander is clean: 8 seeds, no fall through the ground, one stuck place (seed 7 at (-280, 54, -261), on a climb). The nightly audit fails on seeds 20, 34, 39 (`water_hangs`) and 44 (`water_edge_over`, `water_over_bank`). That audit is from before the nature wave (PR 74, merged 2026-12-23), which changed the water. Read the next nightly audit first. Also run the corners of the recipe audit again (`recipe.md`, S-227): `ridge_sharpness` 0.9 on seed 3 had a lake mesh that hangs.

Where: Claude Code. Model: Sonnet 5.5, medium.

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

New since the nature wave (PR 74), one line each: are the cave mouths dark enough? Are the falls too white or too big? Are the colour bands on the rocks too strong? Should the crystals stay white? Is the glowing green lake too strong? Should the alien rocks stay only in wild worlds? Known faults, no need to mark them: S-253, S-261, S-262.

Where: Mikey's TUF laptop. Model: Mikey.

## S-170

**Build: the ragdoll, lost limbs and swim gaits in water** (R11, R12, R18). Lift and drag for each ragdoll part, floating lost limbs, a dog paddle from the limbs that the bear still has. Parallel: the cave rows.

Where: Session chat (cloud worker). Model: Sonnet 5.5, high.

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

## S-212

**Fix: the visual and collision bugs that Mikey sees now** (Mikey, 2026-11-15). Do this row after the tool rows S-214 to S-216. These three bugs are the test of the tools: a tool must show each one before a session fixes it. Mikey gives one line for each bug in his own words (what he saw, and about where), or taps a mark in a play. For each bug: find the seed and the place (the mark, the newest zips in `~/Games/broken-friends-linux/playtests/`, or the fly camera), make a picture, and use `/fix`. Known places to look at first: the tall vertical panels beyond the lake of seed 42 near (-331, 451) (`inbox.md`), the stepped walls at the river mouths (seed 7, river #49), the cave rim (S-186 has it), and the small put-back on seed 7 near (-256, 201) (S-134 has it). The contact sheets and the tour report of 2026-11-29 are on Mikey's computer in `~/dev/bf-look/2026-11-29/`; he has seen the steep shore and deep chamber sheets.

Mikey's first list (2026-11-15, his words in short; he says there are more):

1. **The water does not follow the ground and looks square**, not natural. First idea [unverified]: the water edge follows the quads of the mesh (2 m for lakes, 1 m for rivers), and the shore fade reads the depth only at the vertices (weak spot of S-160). Look at lake and river shores on seeds 1, 7 and 42, on steep and on flat banks. S-181 (Speed) has the idea of a dithered shore edge; do the two rows together or one after the other, because both change `water.gdshader` and the water mesh.
2. **A thing like bright smog deep in the caves.** Mikey is not sure that it is the smog. First ideas [unverified]: the cave fog takes the smog colour too far from a mouth (S-166), or a thing from outside still draws in the deep cave (the smoke wall cards, the sky, dust, mist; the deep-cave cut hides only the terrain). Run the Cave tour, make pictures in the chambers of seeds 1, 7 and 42, and turn the parts off one at a time.
3. **The camera sometimes goes through the ground.** First idea [unverified]: the follow camera reads the heightmap, and a ray only near a cave (S-164), so rocks, crust lids, cave rims and steep ground behind the bear can cut the view (`inbox.md` has two lines on this). Add a recorder probe that counts the frames with the camera below the ground or in a mesh, with the place, so the autoplay finds the places.

Ask Mikey for the other bugs after these three, or read his marks in the next playtest.

**State (2026-12-22, from the pull requests, no new pictures).** Bug 1: PRs 39, 47, 63 and 73 made the beds, the shores and the river mouths again, and the nature wave (PR 74) builds the shore as a contour. Bug 2: the light pass of 2026-12-20 gave the deep caves their own dim light (`dark_level` 0.06). PR 74 is merged (2026-12-23): make the pictures again and close what is gone.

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

**State (2026-12-22).** Part built (PR 64, `variety.md`): the chance of rocks and shrubs and the size of the largest rock. Left: the seeded prop shapes. The nature wave (PR 74, merged) changed `game/scatter.rs`: read it again.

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

## S-253

**Fix: a thin dark line on the ground around a cave mouth** (S-186 found it as a sawtooth on seeds 1 and 42; the mouth rework of PR #74 changed the edge). Now it is a dotted line: `--recipe seeded`, seed 26, look tour kinds `cave_mouth` and `cave_mouth_above`. It goes when the sun is hidden, so it is a sun shadow. The dots lie on the cut line, on the cave side. Likely cause [unverified]: the rim mesh is about 2 cm under the terrain, so in a low sun the cut edge throws a thin shadow on it. Try a small `LIGHT_VERTEX` lift for the ground part in `cave.gdshader`. Done when the line is gone on plain seeds 1, 42 and seeded seed 26 and two new seeds, and `--bf-test=mouth-check` passes.

Where: Claude Code. Model: Sonnet 5.5, medium.

## S-261

**Fix: some cave mouths are long open trenches** (nature wave, PR #74). The tunnel runs just under the surface, so the way in has no rock over it. The worst place is plain seed 42 at (128, -296): 107 m. On 18 plain zones, 67 of 200 mouths are open for more than 2.5 tunnel widths, and the worst is 12 widths (audit rule `mouth_open_top`). Cause: `dig_entry` in `caves/build.rs` has no limit on the length of open tunnel. Plan: refuse a site that is open for more than about 2.2 widths, so that the seed takes a different site. This moves caves in plain zones too, so store the fingerprint again. The branch `claude/wave-mouths` (a0d56ba) has a probe that lists the open mouths. Done when the gates of `mouth_open_top` are lowered to the new state, the audit is clean and two new seeds look right.

Where: Claude Code. Model: Opus 5.5, high.

## S-262

**Fix: the faults that stay from the nature wave** (PR #74). All on seeded zones, if no other word. Take them from the top; each one with its cause.

- Falls: seed 29 (204, 276) sheer ground, worst 239 m, and a torn fall; seed 5 (-908, -694) ground through the water; rock spikes on seeds 3 (317, -719), 14 (-244, 501), 19 (-466, 336); a hard edge of the splash on seed 14.
- Rivers: ragged edges of rapids (seed 42, look kind `rapids`; `water_shore_jag` over its gate on seeds 2, 10, 12); `water_end_in_air` on seed 2; a river on a high bank at the zone border (seed 1).
- The cave layout changes with each small change of the ground, so a water fix can turn a cave rule red in another place. The 3 m of `round_shores` (`fall_site.rs`) is partly chosen for that. Make the layout steady first.
- Rocks: shelves look like a loose slab (seeds 25, 38); the foot of the dome on seed 38 has a saw-tooth edge; `rock_foot_light` on seeds 21, 30, 41, 45; no test that the bear can climb the ways up.
- Caves: crystals at the side of the room seem to hang in the air, and a pillar is smeared (seed 21, `cave_crystals`); the stream of `cave_stream` on seed 21 ends in a straight cut; `mouth_ring_gap` on seed 1, mouth at (-301, -19); a mouth more than 300 m away down a straight tunnel does not show.
- Sky: a far mountain in the smog cuts a ragged grey patch out of the sky (seed 19; maybe `fog_sky_affect` in `atmosphere.rs` [unverified]).
- Swim check (`--bf-test=swim-check`, plain and seeded): 5 faults, no wrong water level found. Three river spots (plain seeds 1, 42; seeded 7) are in the pool at the foot of a fall: the bear floats 6 to 20 cm low, probably because the fall pushes it down [unverified]. Pick a river spot away from a fall, or measure after the push. The fur is not dry in 75 s at two lakes (plain (-341, -376), seeded (-247, -161)).

Where: Claude Code. Model: Opus 5.5, high.

## S-263

**Build: the second half of the nature wave.** The first half made the systems whole. Not started: new kinds of water, falls and cave rooms; rock portals at the cave mouths (`mouth_rocks`, in the code, off, no tests); landscapes in `highlands.rs` (each change moves every lake and river); alien forms in more worlds, if Mikey wants them. One kind at a time: a look tour kind, an audit rule, two new seeds. Start after Mikey's play of PR #74, with the notes of that play.

Where: Claude Code. Model: Opus 5.5, high.

## S-251

**Build: a better landing for the mouth teleport** (found by S-187). `Caves::nearest_landing` has no line-of-sight check. On seed 1 the bear lands behind a ridge, 30 m from a sinkhole, and the mouth barely shows. On seed 42 a river is between the bear and the mouth. Prefer a spot from which the mouth is in view, on the same side of the water, and nearer. Also, "Caves: off" hides only the cave meshes: the terrain holes at the mouths stay. Close the holes too, or say in the menu line that they stay. The dev menu panel is now 840 px high (S-219); it is cut on a window lower than about 900 px. Done when `--bf-test=mouth-check` checks the line of sight and passes on seeds 1, 7 and 42, with a picture of each landing.

**State (2026-12-23).** The nature wave (PR 74, merged) changed the mouths and the hole mask: read the mouth code again before you start.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-252

**Speed: the cost of the swim splash and the wet fur** (S-163). The splash has up to 20 particles. The wet fur reads 8 part transforms each step near water. A swim that pushes on a bank uses 1 to 2 ray casts. Run the Water view with the bear in a lake on the Intel GPU, once with `splash_amount` 20 and once with 0. Also compare the cave tour before and after 1d129ec (S-186, the cave fog colour). Done when the numbers are in `play-notes.md`.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-255

**Check: the replay of a real playtest** (S-124, `game/systems/replay.md`). The bot's runs replay exact in the cloud. A play on Mikey's laptop is not measured yet. Run `tools/replay.sh ZIP --out replay.md` in the cloud on the first playtest zip that has `replay.tape`. If the build of the tape is not `main`, use the commit of `BUILD.txt`. Done when the drift of each zone is in `game/systems/replay.md`, "How exact it is", with the cause of the first check that is off.

Where: Claude Code. Model: Sonnet 5.5, low.

## S-256

**Speed: the cost of the follow camera** (S-247). The camera now casts a sphere against the bodies of the world (rocks, crusts, sand, stepping stones). In a frame with no room, it tries more pitches and turns around the bear. Cloud numbers (CPU only, tour of seeds 1 and 7): 0.06 ms a frame on average, 2.1 casts of 2.8 µs, and up to 1.4 ms in one frame on a climb. Measure `BfFollowCamera` on the Intel laptop on a climb and between stepping stones. Done when the numbers are in `play-notes.md`, and the search is cheaper if a frame passes 0.5 ms.

Where: Claude Code (local). Model: Sonnet 5.5, low.

## S-258

**Speed: the water, the falls, the caves and the rocks again** (S-208). The last GPU numbers are from build 2e2d5f8 (2026-11-15). Since then, the falls went from about 5 000 to between 23 000 and 42 000 triangles for each seed, the caves got caverns up to 380 m wide, far walls and haze, the caves got water, and rock forms (200 000 to 450 000 near triangles in a wild world) stand on the surface. None of this is measured on the Intel GPU. Run the Water view, the Cave tour and the Benchmark, plain and seeded, each in a new process. Also measure the first walk into the big cavern of seed 2: it froze for 816 ms before the shader warm-up of PR 61. Done when the numbers are in `play-notes.md` and each system over its target has a row.

Where: Claude Code (local, Mikey's laptop). Model: Sonnet 5.5, medium.

## S-259

**Fix: a narrow cave tunnel holds the bear and the camera** (found by the bot, S-171). On seed 1 (plain), the way from the mouth at (-448, -296) down to its chamber goes through a squeeze near (-221.5, 55, -371.5). The bot stayed there for more than 3 minutes: it climbed and fell again and lost both legs. The follow camera has no room, so it sat 0.2 m from the middle of the bear (16 clips) and a little under the floor (7 clips). Find out if the tunnel is too steep and too tight for the bear, or if only the bot is not good enough. The bot now takes the mouth with the shortest way. To see this place, put the bear at the point above.

Where: Claude Code (local). Model: Sonnet 5.5, medium.

## S-260

**Fix: the bodies of the cave chunks come in another order in each run** (the last part of S-257). With `--fixed-fps`, the tour of one seed now gives the same report in each run (5 of 5 on seeds 1, 7 and 42). But the bear of seeds 1 and 42 still moves differently in the last digits from one step on. With the three seeds in one process, as in the game build, this grows: seed 42 gave 3, 4 and 5 clips and once a lost arm 0.93 m below the floor. With `--bf-caves=off`, four runs of seed 42 and two runs of the three seeds give the same trace to the last bit, so the cause is in `caves.rs`: the worker threads give the chunks in any order, and the game makes the bodies in that order. Jolt then solves the contacts in another order. With `--fixed-fps`, wait for the chunks of one request, sort them by their key, and only then make the bodies (`rocks.rs` does this in `on_zone_changed`). Read the flag with `autoplay::command_line`: `OS.get_cmdline_args` has no `--fixed-fps`. Check with `--bf-autoplay-trace`. Then lower `--bf-camera-limit` in `game-build.yml` from 10 to the count of the tour.

Where: Claude Code (cloud). Model: Sonnet 5.5, low.
