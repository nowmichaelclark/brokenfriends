# The look of still and flowing water

This file is part of what the build is now (`game/README.md`). It tells how lakes, ponds and rivers look since the water pass of 2026-12-20. Mikey said the water read as "4/10 or 5/10 at most". The rest of the water is in `water.md`. The falls are in its "Waterfalls" part.

- **One water from top to bottom** (`rivers::match_looks`). A river that leaves a lake or a pond carries the look of that body (its colour, clarity, viscosity and density). A lake or a pond smaller than 20 000 m² (`feeder_look_area_m2`) takes the look of its largest feeder river. The bodies go from the highest to the lowest, so a chain of lakes and rivers has the look of its highest body. A larger lake keeps its own look. A river never becomes tar. A mouth or a source touches a lake within 8 samples (`look_match_reach_samples`). Seeds 1, 3, 7, 12 and 42: 0 to 6 bodies change their look.
- **Plumes** (`water_mesh.rs`). A feeder river of another look mixes its colour into the lake near its mouth. The mix is 85% at the mouth and none at 3 river widths (at least 14 m).
- **Foam where a fall lands.** A pool (a lake, a pond or the river below) gets foam along the foot of each fall. The foam is a line as wide as the foot. It reaches 3 m, plus 0.25 m for each metre of drop (22 m at most). A fall of 20 m or more gives full foam, and a low weir about half. The fall's own foam cards are in `waterfall_mesh.rs`.
- **Shore distance.** Each lake and pond vertex has its distance to the shore in `UV2.y`, plus 1000 (`STILL_FLAG`). A chamfer transform over the samples gives it. It is negative on dry ground. A river vertex keeps its flow in `UV2`.
- **The shader** (`water.gdshader`, the exports of `BfWater`):
  - The ripple texture has two noise layers (the second at twice the frequency) and steeper normals (`RIPPLE_SLOPE` 12, was 6). Its blue channel is the height: the noise for the foam, the shore edge and the streaks. `ripple_strength` is 0.21 (was 0.18), weaker beyond 15 m.
  - Depth colour: the deep colour times 1.45 in shallow water (`shallow_lift`) to 0.6 in deep water (`deep_dark`), over 3 m plus 2 clarities (`depth_tint_m`).
  - The shore edge moves up and down by 0.3 m with the noise (`shore_noise_m`), so it does not follow the quads.
  - Wash at the shore: a band of foam 1.6 m wide across the ground (`shore_wash_m`, `shore_wash_strength` 0.8), with lines that run in. A lake uses the shore distance. A river uses its depth over the slope of its bed. Dark water (tar) has a dim wash.
  - Rivers: the first ripple layer is 2.5 times longer along the flow (`flow_stretch`), so fast water shows streaks (`streak_strength`). Fast, shallow water foams (`rock_foam`).
  - Still water has calm and rough patches of about 40 m (`slick_strength`), made in the vertex shader.
  - The reflection mixes the smog sky colour into the ambient light (`sky_reflect` 0.75, was 0.35). It is brighter toward the horizon. The sun has a broad, soft sheen.
  - The blended water reaches full opacity where the opaque quads start (`opaque_clarities`), so the two do not show a seam.
- **Cost.** No new texture read and no new draw call. More arithmetic for each water pixel: the derivatives for the wash and the flow axes. It is not measured on the Intel GPU [unverified]. A `/speed` session measures it. The mesh build adds the shore distances and the plumes [unverified: not timed on the laptop].
