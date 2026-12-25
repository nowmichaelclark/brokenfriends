# World audit

Seeds: 1, 2, 3, 4. Zones as the game makes them (size 2048, spacing 1.0, defaults, caves on). "Over" is the count of measured things over the limit of the rule. The rules and the limits are in `rust/worldgen/src/audit/mod.rs`.

Gate: **pass** (no rule is over its gate).

## Summary: the worst seed of each rule

| Rule | Limit | Gate: count, worst (seeds 1, 7, 42) | Seeds with a fault | Most over | Worst | Worst seed and place |
|---|---|---|---|---|---|---|
| `water_edge_short` | 0.5 m | 2 (0) / 1 (0.5) | 0/4 | 0 | 0.000 | seed 4 (-1022, 317) pond #22, ground 76.90 m |
| `water_edge_short_river` | 1 m | 0 (0) / 1 (1) | 0/4 | 0 | 0.000 | seed 4 (-979, -483) river #33, ground -76.17 m |
| `river_on_wall` | 6 m | 15 (0) / 10.6 (6.9) | 0/4 | 0 | 5.454 | seed 1 (-278, -524) river #40, ground 42.38 m |
| `river_hole` | 0 m | 0 (0) / 0 (0) | 0/4 | 0 | 0.000 | seed 4  |
| `water_edge_over` | 1 m | 0 (0) / 1 (1) | 0/4 | 0 | 0.000 | seed 4  |
| `water_over_bank` | 0.15 m | 0 (0) / 0.15 (0.15) | 0/4 | 0 | 0.000 | seed 4  |
| `water_hangs` | 0.5 m | 0 (0) / 0.5 (0.5) | 0/4 | 0 | 0.000 | seed 4 (-1017, 317) pond #22: depth 4.17 m, deepest 4.17 m |
| `water_end_in_air` | 0.12 m | 5 (0) / 0.62 (0.12) | 0/4 | 0 | -0.005 | seed 4 (-774, -300) dry, ground -69.72 m |
| `water_end_steps` | 0.1 m | 35 (5) / 64 (2.2) | 2/4 | 4 | 1.742 | seed 3 (133, 532) dry, ground -0.14 m |
| `water_shore_jag` | 1 half turns | 53 (4) / 3.1 (1.8) | 3/4 | 3 | 1.287 | seed 4 (464, -272) river #36, ground -68.65 m |
| `water_step` | 0.4 m | 20 (0) / 1.2 (0.4) | 1/4 | 16 | 0.742 | seed 4 (232, -552) river #32, ground 5.45 m |
| `water_colour_edge` | 0.05 each m | 37 (0) / 0.26 (0.05) | 2/4 | 3 | 0.053 | seed 4 (-261, -835) two waters at y 39.6 |
| `lake_floor_wall` | 8 m | 5 (2) / 62.5 (11.3) | 1/4 | 3 | 11.000 | seed 2 (292, 30) straight along the grid |
| `bank_ribs` | 1.5 m | 665 (224) / 57.4 (14.8) | 4/4 | 314 | 8.459 | seed 1 (-278, -530) beside a lake or a pond |
| `rim_crest` | 1 m | 575 (455) / 28.3 (15.1) | 4/4 | 362 | 12.022 | seed 1 (279, 135) beside water |
| `lake_mouth_dry` | 0.1 m | 25 (2) / 0.4 (0.3) | 1/4 | 3 | 0.234 | seed 3 (238, 475) in the bed of a river |
| `water_query` | 0.05 m | 18 (0) / 64 (0.06) | 0/4 | 0 | 0.036 | seed 1 (-369, -880) dry, ground 133.47 m |
| `fall_float` | 0.7 m | 20 (3) / 1.3 (1.2) | 0/4 | 0 | 0.000 | seed 4  |
| `fall_dry_foam` | 2 m | 0 (0) / 2 (2) | 0/4 | 0 | 0.000 | seed 4  |
| `fall_gap` | 0.4 m | 8 (4) / 18.4 (2.2) | 0/4 | 0 | 0.000 | seed 4  |
| `fall_unfed` | 3 m | 2 (0) / 5.2 (3) | 0/4 | 0 | 0.000 | seed 4  |
| `fall_no_end` | 4 m | 0 (0) / 4 (4) | 0/4 | 0 | 0.000 | seed 4  |
| `fall_torn` | 8 m/m | 99 (0) / 21.4 (8) | 0/4 | 0 | 0.000 | seed 4  |
| `fall_buried` | 0.1 m | 74 (60) / 6.6 (6.6) | 0/4 | 0 | 0.000 | seed 4  |
| `fall_hole` | 0.5 hole | 228 (50) / 1 (1) | 0/4 | 0 | 0.000 | seed 4  |
| `fall_over_head` | 8 m | 0 (0) / 8 (8) | 0/4 | 0 | 0.000 | seed 4  |
| `ground_spike` | 3 m | 240 (40) / 59 (13.5) | 0/4 | 0 | 0.000 | seed 4  |
| `ground_sheer` | 15 m | 430 (122) / 100 (46) | 0/4 | 0 | 0.000 | seed 4  |
| `scatter_float` | 0.25 m | 47 (34) / 0.83 (0.699) | 0/4 | 0 | 0.000 | seed 4  |
| `scatter_buried` | 0.05 m | 5 (4) / 1.27 (0.792) | 0/4 | 0 | 0.000 | seed 4  |
| `scatter_under_water` | 0.05 m | 186414 (114333) / 240 (108) | 0/4 | 0 | 0.000 | seed 4  |
| `obstacle_float` | 0.3 m | 18 (18) / 3 (2.99) | 0/4 | 0 | 0.000 | seed 4  |
| `obstacle_buried` | 0.5 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `obstacle_in_water` | 0.1 m | 0 (0) / 0.1 (0.1) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_open_edge` | 0.5 m | 0 (0) / 0.5 (0.5) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_way_closed` | 0 m | 0 (0) / 0 (0) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_double_face` | 0.5 tris | 4 (4) / 4 (2.5) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_form_edge` | 0.05 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_water_edge` | 0.05 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_water_ghost` | 0.3 m | 1 (0) / 0.45 (none) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_shore_line` | 0.15 m | 4 (4) / 0.25 (0.25) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_rim_gap` | 1.5 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `cave_rim_step` | 0.02 m | 0 (0) / 0 (0) | 0/4 | 0 | 0.000 | seed 4  |
| `mouth_outline_jag` | 0.35 m | 60 (30) / 1.2 (0.95) | 0/4 | 0 | 0.000 | seed 4  |
| `mouth_ring_gap` | 3 px | 150 (32) / 50 (15) | 0/4 | 0 | 0.000 | seed 4  |
| `mouth_open_top` | 2.5 widths | 5 (4) / 4 (3.7) | 0/4 | 0 | 0.000 | seed 4  |
| `start_slope` | 0.35  | 2 (0) / 0.709 (none) | 0/4 | 0 | 0.000 | seed 4  |
| `start_wet` | 0 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `start_in_cave_hole` | 0.5  | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `start_obstacle_gap` | 0.5 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_float` | 0 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_open_edges` | 0 edges | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_wet` | 0 vertices | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_keep_out` | 0 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_triangles` | 400 k | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_prop_inside` | 0.05 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_foot_gap` | 0 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_lost_part` | 1.5 m | 1 (0) / 2.3 (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_far_step` | 2 m | 1 (0) / 3.8 (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_seam` | 0.35 part | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_foot_light` | 20 % | 1 (0) / 46 (none) | 0/4 | 0 | 0.000 | seed 4  |
| `rock_buried` | 0 m | 0 (0) / none (none) | 0/4 | 0 | 0.000 | seed 4  |

## In reach: only the places before the smoke wall

The smoke kills the bear past that. The worst place of the tables above can be where nobody goes. From the first 4000 faults of each seed.

| Rule | Seeds with a fault | Faults | Worst | Worst seed and place |
|---|---|---|---|---|
| `water_end_steps` | 1/4 | 4 | 1.742 m | seed 3 (133, 532) dry, ground -0.14 m |
| `water_shore_jag` | 2/4 | 5 | 1.287 half turns | seed 4 (464, -272) river #36, ground -68.65 m |
| `water_step` | 1/4 | 16 | 0.742 m | seed 4 (232, -552) river #32, ground 5.45 m |
| `water_colour_edge` | 1/4 | 3 | 0.053 each m | seed 4 (-261, -835) two waters at y 39.6 |
| `lake_floor_wall` | 1/4 | 3 | 11.000 m | seed 2 (292, 41) straight along the grid |
| `bank_ribs` | 4/4 | 459 | 8.459 m | seed 1 (-278, -530) beside a lake or a pond |
| `rim_crest` | 4/4 | 884 | 12.022 m | seed 1 (279, 135) beside water |
| `lake_mouth_dry` | 1/4 | 3 | 0.234 m | seed 3 (238, 475) in the bed of a river |

## Seed 1

Zone 14.6 s, audit 2.8 s. water: 48 bodies (15 rivers), 4 tiles, 172621 triangles

| Rule | Checked | Over | Mean | Worst | Place of the worst |
|---|---|---|---|---|---|
| `water_edge_short` | 6199 | 0 | 0.000 | 0.000 m | (-1018, -181) lake #14, ground 282.95 m |
| `water_edge_short_river` | 2235 | 0 | 0.000 | 0.000 m | (-1023, -785) river #37, ground 5.61 m |
| `river_on_wall` | 1153 | 0 | 0.027 | 5.454 m | (-278, -524) river #40, ground 42.38 m |
| `river_hole` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_edge_over` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_over_bank` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_hangs` | 72379 | 0 | -19.925 | 0.000 m | (-1016, -769) river #37: depth 0.94 m, deepest 0.94 m |
| `water_end_in_air` | 22139 | 0 | -0.255 | -0.013 m | (967, 366) river #45, ground 111.23 m |
| `water_end_steps` | 16085 | 4 | 0.000 | 1.742 m | (764, -628) dry, ground -33.29 m |
| `water_shore_jag` | 2290 | 3 | 0.043 | 1.102 half turns | (-413, -445) lake #18, ground 37.17 m |
| `water_step` | 161 | 0 | -0.578 | -0.400 m | (-372, -884) lake #0, ground 132.91 m |
| `water_colour_edge` | 517863 | 0 | 0.000 | 0.032 each m | (444, 576) two waters at y 17.5 |
| `lake_floor_wall` | 4 | 0 | 1.000 | 1.000 m | (-1017, -181) straight along the grid |
| `bank_ribs` | 28576 | 119 | 0.134 | 8.459 m | (-278, -530) beside a lake or a pond |
| `rim_crest` | 2204 | 362 | 0.707 | 12.022 m | (279, 135) beside water |
| `lake_mouth_dry` | 31 | 0 | 0.000 | 0.000 m | (-336, -279) in the bed of a river |
| `water_query` | 121117 | 0 | 0.000 | 0.036 m | (-369, -880) dry, ground 133.47 m |
| `fall_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_dry_foam` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_unfed` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_no_end` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_torn` | 0 | 0 | 0.000 | 0.000 m/m |  |
| `fall_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_hole` | 0 | 0 | 0.000 | 0.000 hole |  |
| `fall_over_head` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_spike` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_sheer` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_under_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_in_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_open_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_way_closed` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_double_face` | 0 | 0 | 0.000 | 0.000 tris |  |
| `cave_form_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_water_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_water_ghost` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_shore_line` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `mouth_outline_jag` | 0 | 0 | 0.000 | 0.000 m |  |
| `mouth_ring_gap` | 0 | 0 | 0.000 | 0.000 px |  |
| `mouth_open_top` | 0 | 0 | 0.000 | 0.000 widths |  |
| `start_slope` | 0 | 0 | 0.000 | 0.000  |  |
| `start_wet` | 0 | 0 | 0.000 | 0.000 m |  |
| `start_in_cave_hole` | 0 | 0 | 0.000 | 0.000  |  |
| `start_obstacle_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_open_edges` | 0 | 0 | 0.000 | 0.000 edges |  |
| `rock_wet` | 0 | 0 | 0.000 | 0.000 vertices |  |
| `rock_keep_out` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_triangles` | 0 | 0 | 0.000 | 0.000 k |  |
| `rock_prop_inside` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_foot_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_lost_part` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_far_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_seam` | 0 | 0 | 0.000 | 0.000 part |  |
| `rock_foot_light` | 0 | 0 | 0.000 | 0.000 % |  |
| `rock_buried` | 0 | 0 | 0.000 | 0.000 m |  |

## Seed 2

Zone 10.8 s, audit 3.6 s. water: 63 bodies (17 rivers), 4 tiles, 217821 triangles

| Rule | Checked | Over | Mean | Worst | Place of the worst |
|---|---|---|---|---|---|
| `water_edge_short` | 11355 | 0 | 0.000 | 0.000 m | (-993, 579) pond #39, ground 211.23 m |
| `water_edge_short_river` | 2396 | 0 | 0.000 | 0.000 m | (-719, 729) river #58, ground -24.78 m |
| `river_on_wall` | 843 | 0 | 0.002 | 0.210 m | (-686, -996) river #46, ground 153.24 m |
| `river_hole` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_edge_over` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_over_bank` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_hangs` | 87699 | 0 | -47.593 | 0.000 m | (-925, 488) pond #37: depth 0.51 m, deepest 0.51 m |
| `water_end_in_air` | 35737 | 0 | -0.259 | -0.026 m | (403, -514) river #50, ground 217.91 m |
| `water_end_steps` | 8635 | 0 | 0.000 | 0.000 m | (-861, -343) river #52, ground -34.59 m |
| `water_shore_jag` | 3878 | 1 | 0.038 | 1.011 half turns | (767, -968) dry, ground -54.32 m |
| `water_step` | 227 | 0 | -0.547 | -0.400 m | (-715, 728) river #58, ground -24.78 m |
| `water_colour_edge` | 653463 | 3 | 0.000 | 0.051 each m | (-525, 950) two waters at y -73.5 |
| `lake_floor_wall` | 127 | 3 | 1.953 | 11.000 m | (292, 30) straight along the grid |
| `bank_ribs` | 50723 | 314 | 0.148 | 4.401 m | (102, -120) beside a lake or a pond |
| `rim_crest` | 2404 | 226 | 0.582 | 5.380 m | (-230, -155) beside water |
| `lake_mouth_dry` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_query` | 150902 | 0 | 0.000 | 0.022 m | (-708, 731) dry, ground -24.12 m |
| `fall_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_dry_foam` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_unfed` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_no_end` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_torn` | 0 | 0 | 0.000 | 0.000 m/m |  |
| `fall_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_hole` | 0 | 0 | 0.000 | 0.000 hole |  |
| `fall_over_head` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_spike` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_sheer` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_under_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_in_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_open_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_way_closed` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_double_face` | 0 | 0 | 0.000 | 0.000 tris |  |
| `cave_form_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_water_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_water_ghost` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_shore_line` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `mouth_outline_jag` | 0 | 0 | 0.000 | 0.000 m |  |
| `mouth_ring_gap` | 0 | 0 | 0.000 | 0.000 px |  |
| `mouth_open_top` | 0 | 0 | 0.000 | 0.000 widths |  |
| `start_slope` | 0 | 0 | 0.000 | 0.000  |  |
| `start_wet` | 0 | 0 | 0.000 | 0.000 m |  |
| `start_in_cave_hole` | 0 | 0 | 0.000 | 0.000  |  |
| `start_obstacle_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_open_edges` | 0 | 0 | 0.000 | 0.000 edges |  |
| `rock_wet` | 0 | 0 | 0.000 | 0.000 vertices |  |
| `rock_keep_out` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_triangles` | 0 | 0 | 0.000 | 0.000 k |  |
| `rock_prop_inside` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_foot_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_lost_part` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_far_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_seam` | 0 | 0 | 0.000 | 0.000 part |  |
| `rock_foot_light` | 0 | 0 | 0.000 | 0.000 % |  |
| `rock_buried` | 0 | 0 | 0.000 | 0.000 m |  |

## Seed 3

Zone 12.9 s, audit 4.1 s. water: 76 bodies (22 rivers), 4 tiles, 223890 triangles

| Rule | Checked | Over | Mean | Worst | Place of the worst |
|---|---|---|---|---|---|
| `water_edge_short` | 9625 | 0 | 0.000 | 0.000 m | (-1022, -413) pond #9, ground 358.65 m |
| `water_edge_short_river` | 1998 | 0 | 0.000 | 0.000 m | (-851, 973) river #75, ground 248.98 m |
| `river_on_wall` | 1047 | 0 | 0.029 | 2.964 m | (726, 156) river #65, ground -5.24 m |
| `river_hole` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_edge_over` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_over_bank` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_hangs` | 93371 | 0 | -12.690 | 0.000 m | (-1014, -406) pond #9: depth 0.95 m, deepest 0.95 m |
| `water_end_in_air` | 30275 | 0 | -0.267 | -0.022 m | (405, -866) dry, ground 12.46 m |
| `water_end_steps` | 17570 | 4 | 0.000 | 1.742 m | (133, 532) dry, ground -0.14 m |
| `water_shore_jag` | 3163 | 0 | 0.041 | 0.869 half turns | (201, 531) river #71, ground -52.27 m |
| `water_step` | 334 | 0 | -0.590 | 0.161 m | (235, 485) river #70, ground -56.18 m |
| `water_colour_edge` | 671670 | 0 | 0.000 | 0.047 each m | (-22, -360) two waters at y -18.5 |
| `lake_floor_wall` | 21 | 0 | 1.286 | 5.000 m | (-374, -920) straight along the grid |
| `bank_ribs` | 44167 | 101 | 0.137 | 3.207 m | (-816, 286) beside a lake or a pond |
| `rim_crest` | 2637 | 343 | 0.646 | 5.557 m | (72, 517) beside water |
| `lake_mouth_dry` | 27 | 3 | 0.020 | 0.234 m | (238, 475) in the bed of a river |
| `water_query` | 157121 | 0 | 0.000 | 0.015 m | (701, 266) river #66, ground -61.64 m |
| `fall_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_dry_foam` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_unfed` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_no_end` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_torn` | 0 | 0 | 0.000 | 0.000 m/m |  |
| `fall_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_hole` | 0 | 0 | 0.000 | 0.000 hole |  |
| `fall_over_head` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_spike` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_sheer` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_under_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_in_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_open_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_way_closed` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_double_face` | 0 | 0 | 0.000 | 0.000 tris |  |
| `cave_form_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_water_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_water_ghost` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_shore_line` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `mouth_outline_jag` | 0 | 0 | 0.000 | 0.000 m |  |
| `mouth_ring_gap` | 0 | 0 | 0.000 | 0.000 px |  |
| `mouth_open_top` | 0 | 0 | 0.000 | 0.000 widths |  |
| `start_slope` | 0 | 0 | 0.000 | 0.000  |  |
| `start_wet` | 0 | 0 | 0.000 | 0.000 m |  |
| `start_in_cave_hole` | 0 | 0 | 0.000 | 0.000  |  |
| `start_obstacle_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_open_edges` | 0 | 0 | 0.000 | 0.000 edges |  |
| `rock_wet` | 0 | 0 | 0.000 | 0.000 vertices |  |
| `rock_keep_out` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_triangles` | 0 | 0 | 0.000 | 0.000 k |  |
| `rock_prop_inside` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_foot_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_lost_part` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_far_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_seam` | 0 | 0 | 0.000 | 0.000 part |  |
| `rock_foot_light` | 0 | 0 | 0.000 | 0.000 % |  |
| `rock_buried` | 0 | 0 | 0.000 | 0.000 m |  |

## Seed 4

Zone 10.5 s, audit 1.1 s. water: 51 bodies (21 rivers), 4 tiles, 236663 triangles

| Rule | Checked | Over | Mean | Worst | Place of the worst |
|---|---|---|---|---|---|
| `water_edge_short` | 10308 | 0 | 0.000 | 0.000 m | (-1022, 317) pond #22, ground 76.90 m |
| `water_edge_short_river` | 5962 | 0 | 0.000 | 0.000 m | (-979, -483) river #33, ground -76.17 m |
| `river_on_wall` | 1867 | 0 | 0.006 | 3.898 m | (-268, -840) river #30, ground 43.18 m |
| `river_hole` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_edge_over` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_over_bank` | 0 | 0 | 0.000 | 0.000 m |  |
| `water_hangs` | 92850 | 0 | -6.484 | 0.000 m | (-1017, 317) pond #22: depth 4.17 m, deepest 4.17 m |
| `water_end_in_air` | 41354 | 0 | -0.233 | -0.005 m | (-774, -300) dry, ground -69.72 m |
| `water_end_steps` | 10419 | 0 | 0.000 | 0.000 m | (-912, -491) dry, ground -77.28 m |
| `water_shore_jag` | 4115 | 3 | 0.049 | 1.287 half turns | (464, -272) river #36, ground -68.65 m |
| `water_step` | 363 | 16 | -0.514 | 0.742 m | (232, -552) river #32, ground 5.45 m |
| `water_colour_edge` | 709989 | 3 | 0.000 | 0.053 each m | (-261, -835) two waters at y 39.6 |
| `lake_floor_wall` | 30 | 0 | 1.467 | 5.000 m | (-200, -816) straight along the grid |
| `bank_ribs` | 44464 | 105 | 0.088 | 6.554 m | (-266, -846) beside a lake or a pond |
| `rim_crest` | 2120 | 122 | 0.483 | 3.169 m | (123, 677) beside water |
| `lake_mouth_dry` | 1 | 0 | 0.069 | 0.069 m | (-906, -495) in the bed of a river |
| `water_query` | 157412 | 0 | 0.000 | 0.016 m | (417, -438) river #36, ground -34.32 m |
| `fall_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_dry_foam` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_unfed` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_no_end` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_torn` | 0 | 0 | 0.000 | 0.000 m/m |  |
| `fall_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `fall_hole` | 0 | 0 | 0.000 | 0.000 hole |  |
| `fall_over_head` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_spike` | 0 | 0 | 0.000 | 0.000 m |  |
| `ground_sheer` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `scatter_under_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_buried` | 0 | 0 | 0.000 | 0.000 m |  |
| `obstacle_in_water` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_open_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_way_closed` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_double_face` | 0 | 0 | 0.000 | 0.000 tris |  |
| `cave_form_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_water_edge` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_water_ghost` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_shore_line` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `cave_rim_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `mouth_outline_jag` | 0 | 0 | 0.000 | 0.000 m |  |
| `mouth_ring_gap` | 0 | 0 | 0.000 | 0.000 px |  |
| `mouth_open_top` | 0 | 0 | 0.000 | 0.000 widths |  |
| `start_slope` | 0 | 0 | 0.000 | 0.000  |  |
| `start_wet` | 0 | 0 | 0.000 | 0.000 m |  |
| `start_in_cave_hole` | 0 | 0 | 0.000 | 0.000  |  |
| `start_obstacle_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_float` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_open_edges` | 0 | 0 | 0.000 | 0.000 edges |  |
| `rock_wet` | 0 | 0 | 0.000 | 0.000 vertices |  |
| `rock_keep_out` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_triangles` | 0 | 0 | 0.000 | 0.000 k |  |
| `rock_prop_inside` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_foot_gap` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_lost_part` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_far_step` | 0 | 0 | 0.000 | 0.000 m |  |
| `rock_seam` | 0 | 0 | 0.000 | 0.000 part |  |
| `rock_foot_light` | 0 | 0 | 0.000 | 0.000 % |  |
| `rock_buried` | 0 | 0 | 0.000 | 0.000 m |  |

## The rules

- `water_edge_short` (m): Lakes and ponds: a shore sample where the data says water (the level is more than `visible_depth_m` over the ground) but the shader shows none: the distance to the nearest sample where it shows water. This is the square water edge of S-212
- `water_edge_short_river` (m): The same for rivers (not near a waterfall)
- `river_on_wall` (m): A river (not in a waterfall) over the ground 12 m away on both sides: it runs on a wall, not in a valley
- `river_hole` (m): A river sample inside the river (not at its shore, not near a waterfall) where the data says water but the mesh draws none: the distance to the nearest drawn water. A step of the river that the mesh left out, with no fall in it
- `water_edge_over` (m): Water that the shader shows over ground that the data does not call wet: the distance to the nearest wet sample
- `water_over_bank` (m): The same samples: the depth of the water over the dry ground (water above a low bank)
- `water_hangs` (m): A mesh vertex on a wet sample whose water is deeper than the deepest place of its body (a quad that hangs in the air): the extra depth
- `water_end_in_air` (m): The outer edge of the drawn water (a side of a triangle with no neighbour), each metre of it, not at a waterfall: how high the surface is over the ground there. At a shore it is 0; a sheet that stops in the air is over the limit
- `water_end_steps` (m): The same edge of the drawn water, at a waterfall: how far it is from the lines where the curtain starts and ends. A sheet that ends on whole cells of the grid (a staircase) is over the limit
- `water_shore_jag` (half turns): The drawn shore line in windows of 6 m: the turns to the left and to the right that cancel (a saw tooth), in half turns. A smooth bay or a point gives about 0
- `water_step` (m): A side of a water triangle between a river and other water: the step of the level at the joint, over what the river's slope gives
- `water_colour_edge` (each m): A side of a water triangle: the change of the colour (sRGB, 0 to 1) for each metre. A river and a lake of two colours that do not mix show a square edge (S-212)
- `lake_floor_wall` (m): The longest wall (one step, 3 m or more over the steps beside it) in the floor of a lake that goes straight along the grid: a pass changed the ground in a box
- `bank_ribs` (m): The dry ground to 4 m from a lake: how far four samples of a square are from one plane. A wall that follows the steps of the grid shows as dark ribs
- `rim_crest` (m): The dry ground to 5 m from water: how much a sample is over the mean of its four neighbours. A sharp crest that crosses the grid at an angle has teeth
- `lake_mouth_dry` (m): A lake where a river comes in, 3 m or more from dry ground: how much less than 0.3 m deep it is. It looks like bare ground
- `water_query` (m): The middle of a drawn water triangle (deeper than 5 cm): the drawn level against the level that the bear swims in (`Water::at`). 64 if the query finds no water
- `fall_float` (m): Waterfalls: a visible vertex of a sheet that is not in free fall: its height over the water or the ground there (foam in the air)
- `fall_dry_foam` (m): Waterfalls: foam of a pool: the distance to the nearest water (foam on dry ground)
- `fall_gap` (m): Waterfalls: the height between the first or the last row of a sheet and the water that it starts from or ends in
- `fall_unfed` (m): Waterfalls: the distance from the start of a sheet to the river above it, or how much wider than a thread a stream starts on dry ground
- `fall_no_end` (m): Waterfalls: the distance from the end of a sheet to the water below it
- `fall_torn` (m/m): Waterfalls: the height between two places beside each other on a sheet, for each metre between them (torn water)
- `fall_buried` (m): Waterfalls: the middle half of a sheet under the ground (rock that shows through the water): how deep
- `fall_hole` (hole): Waterfalls: a place on the course that neither the sheet nor the river mesh draws (a hole in the water): 1 for each
- `fall_over_head` (m): Waterfalls: how far the water runs down a gentle slope higher than the bear over the ground (the bear walks under it)
- `ground_spike` (m): The ground at a sample over the higher of two neighbours across from each other: a wall one sample thick, or a spike
- `ground_sheer` (m): Two neighbour samples of the ground (1 m apart) with a step of more than 15 m between them: a slab
- `scatter_float` (m): A prop whose base is above the lowest ground under its footprint
- `scatter_buried` (m): A prop whose top (base plus its height) is below the ground at its centre (it lies under the ground)
- `scatter_under_water` (m): A prop whose top (base plus its height) is below the water surface
- `obstacle_float` (m): An obstacle above the ground at its place (a pit lid is allowed its pit depth)
- `obstacle_buried` (m): An obstacle below the ground at its place
- `obstacle_in_water` (m): The water depth at an obstacle (none stands in water since 2026-12-20, stepping stones too)
- `cave_open_edge` (m): A triangle edge of the cave meshes that has no neighbour and is not at a mouth rim (a hole or a seam between chunks): the distance from the rim ring, cut at 64 m
- `cave_way_closed` (m): The longest part of a cave tunnel with only rock in the middle (S-259): the bear cannot get through
- `cave_double_face` (tris): A triangle edge of the cave meshes that more than 2 triangles share (a double face at a chunk seam): the extra triangles
- `cave_form_edge` (m): An end of the rimstone sheet or of a crystal that is in the cave air, not in the rock (a hole shows beside it): its distance from the rock
- `cave_water_edge` (m): An end of a cave water surface in the open air that still shows (a plate past its shore): its shore value
- `cave_water_ghost` (m): A cave water surface that shows where the bear finds no water: its distance from the shore
- `cave_shore_line` (m): The line where cave water starts to show, against the true shore of the cave field (a shore with scallops): the field at the line
- `cave_rim_gap` (m): A hole sample of a cave mouth (the terrain has a hole there) with no cave mesh vertex near it: the horizontal distance to the nearest vertex
- `cave_rim_step` (m): A vertex of the cave mesh in the ring under the terrain edge of a mouth that is above the terrain (it shows as a step or a pale patch): its height over the heightmap
- `mouth_outline_jag` (m): A point of the line that cuts the terrain at a cave mouth, by the edge value that the terrain shader reads: how far the line is from an even one
- `mouth_ring_gap` (px): The same line where the terrain is drawn with triangles of 2, 4 and 8 m: the open slit between the terrain and the rim mesh, seen from the nearest place that draws such triangles
- `mouth_open_top` (widths): The length of the open ground on the line into a hillside mouth, in widths of the tunnel: a long one is a trench or a pit with no rock over the way in
- `start_slope` (): The slope of the ground at the start point (rise over run, 2 m around)
- `start_wet` (m): The deepest water within 3 m of the start point
- `start_in_cave_hole` (): A cave hole or its band within 4 m of the start point (1 if yes)
- `start_obstacle_gap` (m): An obstacle nearer to the start point than `clear_start_m`: the missing distance
- `rock_float` (m): Rock forms: a part of a near mesh whose lowest vertex is not under the ground (a rock that floats): its height over the ground
- `rock_open_edges` (edges): Rock forms: the edges of a near mesh that have one triangle only (a hole in the rock), for each form
- `rock_wet` (vertices): Rock forms: the vertices at the foot of a form (less than 1 m over the ground) that stand in water, for each form
- `rock_keep_out` (m): Rock forms: a form that reaches into the room of a cave mouth or the start point: the overlap
- `rock_triangles` (k): Rock forms: the near triangles of all forms of the zone, in thousands (the budget for the Intel GPU)
- `rock_prop_inside` (m): Rock forms: a scatter prop inside a form: how deep a point at 0.4 of the height of the prop is in the rock
- `rock_foot_gap` (m): Rock forms: a foot of a form (the leg of an arch, a hoodoo, an end of a bridge) that does not stand in the ground: the distance from the rock to a point 0.3 m under the ground at the foot
- `rock_lost_part` (m): Rock forms: a part that the mesh dropped because it hung in the air (a neck that the weather cut through): the side of a cube with the volume of its box
- `rock_far_step` (m): Rock forms: the change between the near and the far mesh: the most that a vertex over the ground is away from the surface of the other mesh (1 m is about 4 pixels at 220 m)
- `rock_seam` (part): Rock forms: the part of rock colour in a vertex on the ground line (less than 5 cm from it): 0 is the colour of the ground, 1 a hard line round the foot
- `rock_foot_light` (%): Rock forms: the part of the faces at the foot (to 1 m over the ground) with a drawn normal more than 45 degrees off the face: there the sun light and the shadow map disagree (stripes, dark shards)
- `rock_buried` (m): Rock forms: a form that hardly shows: how much its highest point is lower than 0.75 m over the ground
