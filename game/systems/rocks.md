# Rock forms on the surface

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

Mikey asked for rock structures from math, not from models, with much variety between worlds (2026-12-20). This part is a first version. Mikey has not looked at it yet.

## What makes a form

- **The code.** `bf-worldgen`, `rocks/` (`mod.rs`: the style, the placement and the forms; `sdf.rs`: the distance fields; `mesh.rs`: the meshes). `bf-game`, `rocks.rs` (`BfRocks`, the node `Rocks` in `main.tscn`).
- **Kinds.** Mesa, butte (a tower in one to three tiers on an apron of fallen rock, with clefts, a cap on some and a second thin tower on some), arch, natural bridge (a slab over a gully), hoodoos (columns with a cap rock), spire, rock shelf (an overhang on a slope), ledges (shelves in bands up a slope), tor (a stack of blocks), balanced rock and boulder field.
- **A signed distance field.** Each form is a few simple parts (ellipsoids, rounded boxes, cut cones, tori, rounded-square blocks, tapered columns, chipped stones). A smooth union joins them. Holes cut alcoves and the underside of a bridge.
- **The look of the rock.** A domain warp bends the parts. Fractal 3D noise makes the surface rough. Stretched noise cuts vertical flutes (the gullies of rain). Soft layers in world height are recessed (strata), so all forms of a world share the same bands. Voronoi cells cut joint grooves. A chipped stone is an ellipsoid cut by 5 to 9 random planes.
- **The ground.** A fillet joins the form to the ground, so the foot is a slope that the bear can walk or climb. Under the ground the form goes down 2 m (`SKIRT_M`), so no crack shows. Nothing is under the skirt, so the mesh is closed.
- **The mesh.** Surface Nets on a grid for each form. The near voxel is 7.5 % of the size of the form (0.4 m to 2 m). The far mesh has voxels 3 times bigger. A part of a mesh that does not reach 0.3 m under the ground is removed, so no rock floats.
- **Colours.** Vertex colours in sRGB: a hard and a soft colour for the layers, darker joints, dark streaks on the walls, dust on the tops, a darker foot.

## What the zone recipe and the seed choose (`RockStyle::for_recipe`)

- **A temper, from the wildness of the recipe** (`dials.wild`, `recipe.rs`), so the rocks agree with the rest of the world. Plain below 0.04: 8 to 16 forms, only boulders, tors, shelves, ledges and a few balanced rocks. Mundane to 0.45 (the rest of the calm worlds and the ordinary worlds): 22 to 38 forms. Wild to 0.8 (the wild worlds): 45 to 75 forms. Extraordinary from 0.8: 60 to 100 forms, 1.3 to 1.9 times bigger. In a hundred seeded worlds that is near 23, 47, 20 and 10. A wilder zone in a temper gets more and bigger forms (half from the wildness, half from the seed).
- **The plain recipe** (the tests and the bot): mundane, with all kinds.
- **A mix.** Each kind gets a random weight. About one kind in five is missing from a world.
- **The colours, from the ground of the recipe** (`looks.ground`): the soft layers are the steep rock of the ground, the hard layers are between the rock and its bands, a little lighter, and the dust is the flat ground. A wilder zone has more contrast between the layers.
- **The look:** the warp, the roughness, the flutes, the layers (88 % of worlds), the joints (65 %), the tilt of the layers, column joints (30 % of jointed worlds).
- **Groups.** Two to five group centres. A part of the forms (0 to 80 %) stands near them, so some worlds have rock gardens and others spread their forms.

## Where a form may stand

Not within 3 m of water, the falls (half the width plus 14 m), a cave mouth (its exempt radius, its radius and 14 m), an obstacle, the start point (45 m). Not over the middle of a dry riverbed (half the reach of the form), except a natural bridge. Not where a cave is less than 1.5 m under its skirt. Forms keep 8 m apart (3 m for a boulder field). The forms stand inside the circle where the smoke front never comes (584 m from the centre in a 2 km zone, `rock_radius`), so the bear can reach each one.

## In the game (`BfRocks`)

- The node places the forms when the zone changes and meshes them on the `rayon` threads (about 2 s for a wild world on 4 cores). It adds 3 forms each frame. With `--fixed-fps` it meshes all forms at once, so a run is the same on each computer.
- The near mesh is drawn to 220 m (`near_range_m`), the far mesh from there to the view distance. Both cast shadows.
- A form within 45 m of the bear (`collision_range_m`) gets a `StaticBody3D` with a `ConcavePolygonShape3D` of its near mesh and the grip of rock (0.9).
- `--bf-look-hide=Rocks` turns them off in the look tour. The dev menu item "Rock forms" (after the ground scatter) and `set_rocks_enabled` turn them on and off.

## Checks

- `cargo test -p bf-worldgen rocks`: styles differ, the temper and the colours follow the recipe, the same seed gives the same forms, every kind meshes closed and on the ground, no form in water or at the start.
- The world audit has five rock rules (`rock_float`, `rock_open_edges`, `rock_wet`, `rock_keep_out`, `rock_triangles`), all with gate 0.
- The rock check: `godot --headless --path game --fixed-fps 60 -- --bf-test=rock-check --bf-rock-seeds=1,7,42` (`--bf-rock-count=N`, `--bf-rock-out=FILE`) drops the bear onto the tops of the biggest forms. It fails if the bear goes into the rock (more than 0.35 m plus 0.6 voxel into the field), falls through the ground or is moved away. On 2026-12-20: 48 of 48 drops ok on seeds 1, 3, 7, 12, 42, 99; 36 stayed on the rock.
- `cargo run --release -p bf-worldgen --example rocks -- 1 7 42`: the style, the forms, the triangles and the time of each seed. `--map DIR` writes a map from above with the rocks, `--views N` prints look-tour views (use them with `--recipe seeded`), `--list` lists the forms, `--plain` uses the plain zone.

## Known limits

- The scatter does not know the forms, so a scatter rock can be inside a form [unverified that it shows].
- The zone fingerprint does not include the rocks. The test `the_same_seed_gives_the_same_forms` checks that they repeat.
- Speed on the Intel GPU is not measured. A wild world has 200k to 450k near triangles. Most of them are beyond 220 m, where the far mesh draws.
