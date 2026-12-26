# Rock forms on the surface

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

Mikey asked for rock structures from math, not from models, with much variety between worlds (2026-12-20). The nature wave (2026-12-21) made the second version. Mikey has not looked at it yet.

## What makes a form

- **The code.** `bf-worldgen`, `rocks/`: `mod.rs` (the style, the placement, the first 11 kinds), `kinds.rs` (the 14 new kinds), `sdf.rs` and `shapes.rs` (the distance fields), `strata.rs` (the layers), `columns.rs` (basalt), `mesh.rs` (the meshes), `views.rs` (camera views for the tests). `bf-game`: `rocks.rs` (`BfRocks`, the node `Rocks` in `main.tscn`) and `rock.gdshader`.
- **The first kinds.** Mesa, butte, arch (some are double), natural bridge, hoodoos, spire, rock shelf, ledges (a way up a slope in zigzag), tor, balanced rock, boulder field.
- **The new real kinds.** Basalt columns (Voronoi cells made even by Lloyd's method, straight or bent), an amphitheatre of columns (a sunflower pattern, open to the valley), a maze of fins, yardangs (hills that the wind cut, all along one wind), a stone forest, a granite dome that peels in sheets, a dyke or hogback (its blocks are stairs, with a gate), round concretions, a stone circle.
- **The mineral kinds.** Chimneys and rows of blades, only in the mineral worlds that make them (`mineral_kinds`, `plan/mineral-worlds.md`). They have one pale colour, that of the palest layer of the world, and no layers.
- **Stone logs.** Trunks of a petrified forest in worlds of soft rock or sand (`logs.rs`). As the basalt columns, they are solids with sharp edges and not voxels (`Own`).
- **The strange kinds.** Gyroid (a maze of round tunnels), lattice shell, giant ribs, helix spire (a ramp to a flat top), knot (a trefoil knot, a Mobius band or linked rings). Only wild and extraordinary worlds have them. A higher strangeness gives more.
- **A signed distance field.** Each form is a few simple parts. A smooth union joins them. Basalt columns are prisms and have no voxels.
- **The look of the rock.** A domain warp, 3D noise, flutes, recessed layers and Voronoi joints. `Fabric` sets how much of each a kind shows. The weather cuts at most a quarter of the thinnest part (`thin_m`), so a neck stays whole. No detail is finer than the voxels can show.
- **One geology for each world.** All forms share one table of layers, with one dip and the same folds, one joint direction and one wind direction.
- **Ways up.** A butte, a mesa and a spire have a bench that winds up. Ledges, columns, the dyke, the dome and the helix are steps by their shape.
- **The ground.** The walls go straight into the ground, and the form goes down 2 m under it (`SKIRT_M`). The colour makes the foot soft. A fillet was one row of steep triangles: it had teeth and hard shadows.
- **The mesh.** Surface Nets on a grid for each form. Then each vertex moves onto the true surface, so no voxel steps show. The far mesh follows the same surface with voxels of at most 1.3 m, or the near voxels if those are bigger. A part that does not reach 0.3 m under the ground is removed.
- **Colours.** The vertex colour is the ground colour at that place, and its alpha is the part of rock. At the ground line the alpha is near 0, so no colour step shows. The shader (4 texture reads) adds the layers from a texture 512 wide, a fine rock detail and the grain of the ground. It moves the shadow test off steep triangles, as the terrain shader does.

## What the zone recipe and the seed choose (`RockStyle::for_recipe`)

- **A temper, from the wildness of the recipe** (`dials.wild`, `recipe.rs`), so the rocks agree with the rest of the world. Plain below 0.04: 8 to 16 forms, only boulders, tors, shelves, ledges and a few balanced rocks. Mundane to 0.45 (the rest of the calm worlds and the ordinary worlds): 22 to 38 forms. Wild to 0.8 (the wild worlds): 45 to 75 forms. Extraordinary from 0.8: 60 to 100 forms, 1.3 to 1.9 times bigger. In a hundred seeded worlds that is near 23, 47, 20 and 10. A wilder zone in a temper gets more and bigger forms (half from the wildness, half from the seed).
- **The plain recipe** (the tests and the bot): mundane, with the first 11 kinds only.
- **A mix.** Each kind gets a random weight. Near four kinds in ten are missing from a world, and one or two kinds are its mark.
- **The colours, from the ground of the recipe** (`looks.ground`): the soft layers are the steep rock of the ground, the hard layers are between the rock and its bands, a little lighter, and the dust is the flat ground. A wilder zone has more contrast between the layers.
- **The look:** the warp, the roughness, the flutes, the layers (88 % of worlds), the joints (65 %), the tilt of the layers, column joints (30 % of jointed worlds).
- **Groups.** Two to five group centres. A part of the forms (0 to 80 %) stands near them, so some worlds have rock gardens and others spread their forms.

## Where a form may stand

Not within 3 m of water, the falls (half the width plus 14 m), a cave mouth (its exempt radius, its radius and 14 m), an obstacle, the start point (45 m). Not over the middle of a dry riverbed (half the reach of the form), except a natural bridge. Not where a cave is less than 1.5 m under its skirt. Forms keep 8 m apart (3 m for a boulder field). The forms stand inside the circle where the smoke front never comes (584 m from the centre in a 2 km zone, `rock_radius`), so the bear can reach each one.

## In the game (`BfRocks`)

- A big kind with no place at full size (mesa, dome, butte, amphitheatre, stone circle) tries again, down to half the size. In steep highlands no mesa found a place before.
- `BfTerrain` places the forms on its worker thread, so the scatter knows them. A scatter prop inside a form or on its foot is left out (`Rocks::clear_props`).
- The node meshes the forms on the `rayon` threads (about 2 s for a wild world on 4 cores). It adds 3 forms each frame. With `--fixed-fps` it meshes all forms at once, so a run is the same on each computer.
- The near mesh is drawn to 220 m (`near_range_m`), the far mesh from there to the view distance. Both cast shadows. Both have the same box, so they change at the same distance.
- A form within 45 m of the bear (`collision_range_m`) gets a `StaticBody3D` with a `ConcavePolygonShape3D` of its near mesh and the grip of rock (0.9).
- `--bf-look-hide=Rocks` turns them off in the look tour. The Inspector has `detail_strength` and `edge_break` (how uneven the edge of the sand is). The dev menu item "Rock forms" (after the ground scatter) and `set_rocks_enabled` turn them on and off.

## Checks

- `cargo test -p bf-worldgen rocks`: styles differ, the temper and the colours follow the recipe, the same seed gives the same forms, every kind meshes closed and on the ground, no form in water or at the start.
- The world audit has twelve rock rules, all with gate 0: `rock_float`, `rock_open_edges`, `rock_wet`, `rock_keep_out`, `rock_triangles`, `rock_prop_inside` (a prop in a form), `rock_foot_gap` (a leg not in the ground), `rock_lost_part` (a cut neck), `rock_far_step` (the surface moves more than 2 m at 220 m), `rock_seam` (rock colour on the ground line), `rock_buried`, `rock_foot_light` (drawn normals that do not follow the faces: stripes).
- The look tour has three views of each kind: `rock_<kind>`, `rock_<kind>_foot` and `rock_<kind>_far` (`--kinds 'rock_*'`).
- `cargo run --release -p bf-worldgen --example rock_studio -- --out DIR` draws each kind in a few seconds with no Godot (`--kinds`, `--seeds`, `--wild`, `--view foot`, `--far-mesh`).
- The rock check: `godot --headless --path game --fixed-fps 60 -- --bf-test=rock-check --bf-rock-seeds=1,7,42` (`--bf-rock-count=N`, `--bf-rock-out=FILE`) drops the bear onto the tops of the biggest forms. It fails if the bear goes into the rock (more than 0.35 m plus 0.6 voxel into the field), falls through the ground or is moved away. On 2026-12-22: 24 of 24 drops ok on seeds 1, 7 and 42.
- `cargo run --release -p bf-worldgen --example rocks -- 1 7 42`: the style, the forms, the triangles and the time of each seed. `--map DIR` writes a map from above with the rocks, `--views N` prints look-tour views (use them with `--recipe seeded`), `--list` lists the forms, `--plain` uses the plain zone.

## Known limits

- `rock_foot_light` still fails on seeded seeds 21, 30, 41 and 45 (9 forms on 40 seeds). Big voxels on a thin leg or in a dent can give striped shadows there.
- The zone fingerprint does not include the rocks. The test `the_same_seed_gives_the_same_forms` checks that they repeat.
- Speed on the Intel GPU is not measured. The near triangles of a zone stay near 290k (`TRIANGLE_BUDGET`): the voxels grow first, then the last forms go. Most of them are beyond 220 m, where the far mesh draws.
