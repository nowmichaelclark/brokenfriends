# World audit

Seeds: 42. Zones as the game makes them (size 2048, spacing 1.0, defaults, caves on). "Over" is the count of measured things over the limit of the rule. The rules and the limits are in `rust/worldgen/src/audit/mod.rs`.

Gate: **FAIL**

- seed 42: water_end_in_air has 56 over the limit 0.12 (gate 0), worst 0.210 m (gate 0.12) at (-403, 150) dry, ground 10.29 m

## Summary: the worst seed of each rule

| Rule | Limit | Gate: count, worst (seeds 1, 7, 42) | Seeds with a fault | Most over | Worst | Worst seed and place |
|---|---|---|---|---|---|---|
| `water_edge_short` | 0.5 m | 2 (0) / 1 (0.5) | 0/1 | 0 | 0.000 | seed 42 (-1022, -305) lake #15, ground 244.68 m |
| `water_edge_short_river` | 1 m | 0 (0) / 1 (1) | 0/1 | 0 | 0.000 | seed 42 (-796, -796) river #43, ground 30.42 m |
| `river_hole` | 0 m | 0 (0) / 0 (0) | 0/1 | 0 | 0.000 | seed 42  |
| `water_edge_over` | 1 m | 0 (0) / 1 (1) | 0/1 | 0 | 0.000 | seed 42  |
| `water_over_bank` | 0.15 m | 0 (0) / 0.15 (0.15) | 0/1 | 0 | 0.000 | seed 42  |
| `water_hangs` | 0.5 m | 0 (0) / 0.5 (0.5) | 0/1 | 0 | 0.000 | seed 42 (-1015, -280) lake #15: depth 8.33 m, deepest 8.33 m |
| `water_end_in_air` | 0.12 m | 2 (0) / 0.48 (0.12) | 1/1 | 56 | 0.210 | seed 42 (-403, 150) dry, ground 10.29 m |
| `water_end_steps` | 0.1 m | 165 (190) / 64 (1.9) | 1/1 | 1 | 0.580 | seed 42 (-349, 201) lake #42, ground 13.01 m |
| `water_shore_jag` | 1 half turns | 12 (12) / 2.95 (2.2) | 1/1 | 6 | 1.500 | seed 42 (1002, 594) dry, ground 48.66 m |
| `water_step` | 0.4 m | 0 (0) / 0.4 (0.4) | 0/1 | 0 | 0.209 | seed 42 (572, -824) river #44, ground 11.67 m |
| `water_query` | 0.05 m | 3 (4) / 64 (0.06) | 0/1 | 0 | 0.022 | seed 42 (884, -407) river #48, ground -5.90 m |
| `fall_float` | 0.7 m | 8 (8) / 1.2 (1.2) | 0/1 | 0 | 0.000 | seed 42  |
| `fall_dry_foam` | 2 m | 0 (0) / 2 (2) | 0/1 | 0 | 0.000 | seed 42  |
| `fall_gap` | 0.4 m | 8 (8) / 6 (3.5) | 0/1 | 0 | 0.000 | seed 42  |
| `fall_unfed` | 3 m | 1 (0) / 4 (3) | 0/1 | 0 | 0.000 | seed 42  |
| `fall_no_end` | 4 m | 0 (0) / 4 (4) | 0/1 | 0 | 0.000 | seed 42  |
| `fall_torn` | 8 m/m | 260 (0) / 190 (8) | 0/1 | 0 | 0.000 | seed 42  |
| `fall_buried` | 0.1 m | 130 (120) / 8 (8) | 0/1 | 0 | 0.000 | seed 42  |
| `fall_hole` | 0.5 hole | 240 (50) / 1 (1) | 0/1 | 0 | 0.000 | seed 42  |
| `ground_spike` | 3 m | 1 (1) / 1 (1) | 0/1 | 0 | 0.000 | seed 42  |
| `ground_sheer` | 15 m | 980 (310) / 245 (46) | 0/1 | 0 | 0.000 | seed 42  |
| `scatter_float` | 0.25 m | 47 (34) / 0.83 (0.699) | 0/1 | 0 | 0.000 | seed 42  |
| `scatter_buried` | 0.05 m | 5 (4) / 1.27 (0.792) | 0/1 | 0 | 0.000 | seed 42  |
| `scatter_under_water` | 0.05 m | 186414 (114333) / 240 (108) | 0/1 | 0 | 0.000 | seed 42  |
| `obstacle_float` | 0.3 m | 18 (18) / 3 (2.99) | 0/1 | 0 | 0.000 | seed 42  |
| `obstacle_buried` | 0.5 m | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `obstacle_in_water` | 0.1 m | 0 (0) / 0.1 (0.1) | 0/1 | 0 | 0.000 | seed 42  |
| `cave_open_edge` | 0.5 m | 0 (0) / 0.5 (0.5) | 0/1 | 0 | 0.000 | seed 42  |
| `cave_double_face` | 0.5 tris | 30 (30) / 10 (2.5) | 0/1 | 0 | 0.000 | seed 42  |
| `cave_rim_gap` | 1.5 m | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `cave_rim_step` | 0.02 m | 0 (0) / 0 (0) | 0/1 | 0 | 0.000 | seed 42  |
| `start_slope` | 0.35  | 2 (0) / 0.709 (none) | 0/1 | 0 | 0.000 | seed 42  |
| `start_wet` | 0 m | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `start_in_cave_hole` | 0.5  | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `start_obstacle_gap` | 0.5 m | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `rock_float` | 0 m | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `rock_open_edges` | 0 edges | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `rock_wet` | 0 vertices | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `rock_keep_out` | 0 m | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |
| `rock_triangles` | 400 k | 0 (0) / none (none) | 0/1 | 0 | 0.000 | seed 42  |

## Seed 42

Zone 4.6 s, audit 0.8 s. water: 56 bodies (13 rivers), 4 tiles, 189437 triangles

| Rule | Checked | Over | Mean | Worst | Place of the worst |
|---|---|---|---|---|---|
| `water_edge_short` | 10261 | 0 | 0.000 | 0.000 m | (-1022, -305) lake #15, ground 244.68 m |
| `water_edge_short_river` | 1076 | 0 | 0.000 | 0.000 m | (-796, -796) river #43, ground 30.42 m |
| `river_hole` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_edge_over` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_over_bank` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_hangs` | 77826 | 0 | -23.359 | 0.000 m | (-1015, -280) lake #15: depth 8.33 m, deepest 8.33 m |
| `water_end_in_air` | 29671 | 56 | -0.291 | 0.210 m | (-403, 150) dry, ground 10.29 m |
| `water_end_steps` | 12912 | 1 | 0.000 | 0.580 m | (-349, 201) lake #42, ground 13.01 m |
| `water_shore_jag` | 3381 | 6 | 0.074 | 1.500 half turns | (1002, 594) dry, ground 48.66 m |
| `water_step` | 129 | 0 | -0.521 | 0.209 m | (572, -824) river #44, ground 11.67 m |
| `water_query` | 133100 | 0 | 0.000 | 0.022 m | (884, -407) river #48, ground -5.90 m |
| `fall_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_dry_foam` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_unfed` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_no_end` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_torn` | 0 | 0 | 0.000 | 0.000 m/m |  |
| `fall_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_hole` | 0 | 0 | 0.000 | 0.000 hole |  |
| `ground_spike` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_sheer` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_under_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_in_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_open_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_double_face` | 0 | 0 | 0.000 | 0.000 tris |  |
| `cave_rim_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `start_slope` | 0 | 0 | 0.000 | 0.000  |  |
| `start_wet` | 0 | 0 | 0.000 | 0.000 m |  |
| `start_in_cave_hole` | 0 | 0 | 0.000 | 0.000  |  |
| `start_obstacle_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_open_edges` | 0 | 0 | 0.000 | 0.000 edges |  |
| `rock_wet` | 0 | 0 | 0.000 | 0.000 vertices |  |
| `rock_keep_out` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_triangles` | 0 | 0 | 0.000 | 0.000 k |  |

## The rules

- `water_edge_short` (m): Lakes and ponds: a shore sample where the data says water (the level is more than `visible_depth_m` over the ground) but the shader shows none: the distance to the nearest sample where it shows water. This is the square water edge of S-212
- `water_edge_short_river` (m): The same for rivers (not near a waterfall)
- `river_hole` (m): A river sample inside the river (not at its shore, not near a waterfall) where the data says water but the mesh draws none: the distance to the nearest drawn water. A step of the river that the mesh left out, with no fall in it
- `water_edge_over` (m): Water that the shader shows over ground that the data does not call wet: the distance to the nearest wet sample
- `water_over_bank` (m): The same samples: the depth of the water over the dry ground (water above a low bank)
- `water_hangs` (m): A mesh vertex on a wet sample whose water is deeper than the deepest place of its body (a quad that hangs in the air): the extra depth
- `water_end_in_air` (m): The outer edge of the drawn water (a side of a triangle with no neighbour), each metre of it, not at a waterfall: how high the surface is over the ground there. At a shore it is 0; a sheet that stops in the air is over the limit
- `water_end_steps` (m): The same edge of the drawn water, at a waterfall: how far it is from the lines where the curtain starts and ends. A sheet that ends on whole cells of the grid (a staircase) is over the limit
- `water_shore_jag` (half turns): The drawn shore line in windows of 6 m: the turns to the left and to the right that cancel (a saw tooth), in half turns. A smooth bay or a point gives about 0
- `water_step` (m): A side of a water triangle between a river and other water: the step of the level at the joint, over what the river's slope gives
- `water_query` (m): The middle of a drawn water triangle (deeper than 5 cm): the drawn level against the level that the bear swims in (`Water::at`). 64 if the query finds no water
- `fall_float` (m): Waterfalls: a visible vertex of a sheet that is not in free fall: its height over the water or the ground there (foam in the air)
- `fall_dry_foam` (m): Waterfalls: foam of a pool: the distance to the nearest water (foam on dry ground)
- `fall_gap` (m): Waterfalls: the height between the first or the last row of a sheet and the water that it starts from or ends in
- `fall_unfed` (m): Waterfalls: the distance from the start of a sheet to the river above it, or how much wider than a thread a stream starts on dry ground
- `fall_no_end` (m): Waterfalls: the distance from the end of a sheet to the water below it
- `fall_torn` (m/m): Waterfalls: the height between two places beside each other on a sheet, for each metre between them (torn water)
- `fall_buried` (m): Waterfalls: the middle half of a sheet under the ground (rock that shows through the water): how deep
- `fall_hole` (hole): Waterfalls: a place on the course that neither the sheet nor the river mesh draws (a hole in the water): 1 for each
- `ground_spike` (m): The ground at a sample over the higher of two neighbours across from each other: a wall one sample thick, or a spike
- `ground_sheer` (m): Two neighbour samples of the ground (1 m apart) with a step of more than 15 m between them: a slab
- `scatter_float` (m): A prop whose base is above the lowest ground under its footprint
- `scatter_buried` (m): A prop whose top (base plus its height) is below the ground at its centre (it lies under the ground)
- `scatter_under_water` (m): A prop whose top (base plus its height) is below the water surface
- `obstacle_float` (m): An obstacle above the ground at its place (a pit lid is allowed its pit depth)
- `obstacle_buried` (m): An obstacle below the ground at its place
- `obstacle_in_water` (m): The water depth at an obstacle (none stands in water since 2026-12-20, stepping stones too)
- `cave_open_edge` (m): A triangle edge of the cave meshes that has no neighbour and is not at a mouth rim (a hole or a seam between chunks): the distance from the rim ring, cut at 64 m
- `cave_double_face` (tris): A triangle edge of the cave meshes that more than 2 triangles share (a double face at a chunk seam): the extra triangles
- `cave_rim_gap` (m): A hole sample of a cave mouth (the terrain has a hole there) with no cave mesh vertex near it: the horizontal distance to the nearest vertex
- `cave_rim_step` (m): A vertex of the cave mesh in the ring under the terrain edge of a mouth that is above the terrain (it shows as a step or a pale patch): its height over the heightmap
- `start_slope` (): The slope of the ground at the start point (rise over run, 2 m around)
- `start_wet` (m): The deepest water within 3 m of the start point
- `start_in_cave_hole` (): A cave hole or its band within 4 m of the start point (1 if yes)
- `start_obstacle_gap` (m): An obstacle nearer to the start point than `clear_start_m`: the missing distance
- `rock_float` (m): Rock forms: a part of a near mesh whose lowest vertex is not under the ground (a rock that floats): its height over the ground
- `rock_open_edges` (edges): Rock forms: the edges of a near mesh that have one triangle only (a hole in the rock), for each form
- `rock_wet` (vertices): Rock forms: the vertices at the foot of a form (less than 1 m over the ground) that stand in water, for each form
- `rock_keep_out` (m): Rock forms: a form that reaches into the room of a cave mouth or the start point: the overlap
- `rock_triangles` (k): Rock forms: the near triangles of all forms of the zone, in thousands (the budget for the Intel GPU)
