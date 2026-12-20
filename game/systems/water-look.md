# The look of still and flowing water

This file is part of what the build is now (`game/README.md`). It tells how lakes, ponds and rivers look since the water pass of 2026-12-20. Mikey said the water read as "4/10 or 5/10 at most". The rest of the water is in `water.md`. The falls are in its "Waterfalls" part.

- **Plumes** (`water_mesh.rs`). Each lake and pond keeps its own look. A feeder river of another look mixes its colour into the lake near its mouth. The mix is 85% at the mouth and none at 3 river widths (at least 14 m).
- **Foam where a fall lands.** A pool (a lake, a pond or the river below) gets foam along the foot of each fall. The foam is a line as wide as the foot. It reaches 3 m, plus 0.25 m for each metre of drop (22 m at most). A fall of 20 m or more gives full foam, and a low weir about half. Only water within 1.5 m of the foot level gets it, so a cascade beside a fall stays as it was. The fall's own foam cards are in `waterfall_mesh.rs`.
- **Shore distance.** Each lake and pond vertex has its distance to the shore in `UV2.y`, plus 1000 (`STILL_FLAG`). A chamfer transform over the samples gives it. It is negative on dry ground. A river vertex keeps its flow in `UV2`.
- **The shader** (`water.gdshader`, the exports of `BfWater`):
  - The ripple texture has two noise layers (the second at twice the frequency) and steeper normals (`RIPPLE_SLOPE` 12, was 6). Its blue channel is the height: the noise for the foam, the shore edge and the streaks. `ripple_strength` is 0.21 (was 0.18), weaker beyond 15 m.
  - Depth colour: the deep colour times 1.3 in shallow water (`shallow_lift`) to 0.85 in deep water (`deep_dark`), over 3 m plus 2 clarities (`depth_tint_m`).
  - The shore edge moves up and down by 0.3 m with the noise (`shore_noise_m`), so it does not follow the quads. The water is always gone where the mesh ends (depth 0), so the straight edge of a river mesh never shows.
  - Wash at the shore: a band of foam 1.6 m wide across the ground (`shore_wash_m`, `shore_wash_strength` 0.8), with lines that run in. It uses the shore distance, so only lakes and ponds have it. Dark water (tar) has a dim wash.
  - Rivers: the first ripple layer is 2.5 times longer along the flow (`flow_stretch`), so fast water shows streaks (`streak_strength`). Fast, shallow water foams in patches (`rock_foam` 0.6), so the banks of a rapid have broken foam, not two straight lines.
  - Still water has calm and rough patches of about 40 m (`slick_strength`), made in the vertex shader.
  - The reflection mixes the smog sky colour into the ambient light (`sky_reflect` 0.4, was 0.35). The reflection uses a power of 5 and is at most 45%, so the water keeps its own colour. It is brighter toward the horizon. The sun has a broad, soft sheen.
  - The blended water reaches full opacity where the opaque quads start (`opaque_clarities`), so the two do not show a seam.
- **Cost.** No new texture read and no new draw call. More arithmetic for each water pixel: the flow axes, the wash and the foam. It is not measured on the Intel GPU [unverified]. A `/speed` session measures it. The mesh build adds the shore distances and the plumes [unverified: not timed on the laptop].
