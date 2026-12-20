# Water

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

- **`BfWater`** shows the water: lakes and ponds (S-160) and rivers
  (S-162). The code is in `rust/game/src/water.rs`, `water.gdshader`,
  and `rust/worldgen/src/water.rs`, `rivers.rs` and `water_mesh.rs` (the
  mesh code moved to `bf-worldgen` in S-214, so the world audit can build
  it with no Godot; `rust/game/src/water_mesh.rs` re-exports it).
  - **Basins.** The drainage step gives a record for each closed basin:
    its cells, floor, spill height and spill cell (`drainage.rs`).
  - **Lakes.** Each deep basin gets a seeded fill part. One lake in four
    is full (part 1); the others get 0.2 to 1. The level is
    `floor + part × (spill − floor)`. The floor is the dry lake bed.
  - **Ponds.** 30% of the shallow basins that are 0.6 m deep or more,
    60 m² or more and not on a river keep their hollow. The level is the
    spill height minus 0.1 to 0.5 m (at most half of the depth).
  - **The full grid.** The drainage runs on a grid of 2 m. The water
    step fills a small window around each basin again on the 1 m grid,
    so the water never leaks through a narrow gap. Then it marks the wet
    samples below the level. A body under the water of a higher body is
    left out. The bodies have numbers in the order of their spill cells.
  - **Rivers** (S-162, `rivers.rs`). A riverbed has water if its wet
    area is 50 000 m² or more (`wet_min_area_m2`). A river system is a
    tree of wet cells (2 m) that ends at its mouth: a lake, the zone
    border or the end of the bed.
    - The bed (`highlands.rs`, S-249, 2026-12-19): each river cell cuts
      a capsule along the line to the next cell, and the bed height goes
      linearly between the two cells. The nearest river line wins. The
      flat disc of each cell made a staircase of 2 m steps on a steep bed.
    - The surface of a cell is its bed plus a seeded part (0.4 to 0.8,
      one for each system) of the bed depth. Near the mouth, the river
      gets less deep (`mouth_slope`, 0.05 m for each metre), so it comes
      down to the lake. A river that leaves a full lake starts at the
      lake level.
    - The water is never higher than the lowest bank to its left and
      right (`bank_margin_m`). At the bed it is at least 0.25 m deep,
      plus half of the drop of the bed to the next cell
      (`steep_depth_part`), so the ground does not show through a
      rapid. The surface never rises downstream.
    - A drop of more than 0.5 m from one cell to the next is a rapid. A
      drop of more than 2.5 m, or steeper than 45 degrees, is a
      waterfall (`river_steps`; S-165 draws the falls). A river quad
      that drops more than 1 m (`max_quad_drop_m`, 45 degrees) is left
      out, so a fall has a gap in the water until S-165.
    - Each cell has a flow vector: the direction down the river and a
      speed of 0.3 to 3.5 m/s from the slope of the surface, averaged
      with the cells before and after it. Each cell has foam from 0 to 1:
      0.2 for a rapid of 0.5 m, 0.7 for one of 2.5 m, 1 at a fall, and up
      to 0.3 for fast water.
    - The rivers come after the lakes and ponds in the list of bodies,
      in the order of their mouths. `Water::at` gives the level and the
      flow of the river at a place; the float of the bear uses the
      level.
    - Numbers (2048 m zone): seed 1 has 15 rivers (1832 cells, about
      43 000 m² of water), seed 7 has 13 (875 cells, 17 000 m²) and
      seed 42 has 14 (1355 cells, 32 000 m²). Most of them are short,
      steep streams that run down into a lake. About half of the cells
      are rapids. Each seed has a rapid within 580 m of the centre. The
      rivers add about 0.1 s to a zone.
    - The preview tool writes `seed_N_water.png`: rivers are cyan,
      rapids orange and falls red.
  - **Looks.** Each body gets a seeded look: clear spring, silty brown,
    milky alkaline, rust orange, green algae, grey mud, black tar or
    glow (bioluminescent, 2026-12-19, Mikey: "some that look more
    bioluminescent"). The look gives the deep colour, the clarity (0.2 to
    8 m), the viscosity and the density. A lake larger than 20 000 m² is
    never mud or tar. Rivers are mostly silty brown and are never tar;
    about one river in eleven glows. Glowing water adds its colour as
    light in `water.gdshader` and `waterfall.gdshader` (a flag in the
    vertex data, `GLOW_FLAG`).
    The temperature (0 to 1) is in the data; nothing uses it yet.
    Since 2026-12-20 the surface has a new look, and a feeder river's
    colour mixes into a lake near its mouth (`water-look.md`).
  - **Numbers.** Seeds 1, 7 and 42 have 35 to 43 bodies (about 20 to 27
    lakes) and 380 000 to 650 000 m² of water. The water step adds
    about 0.22 s to a zone (2.52 s to 2.74 s, release build).
  - **Meshes.** Each body is a flat grid of quads at its level: 2 m
    quads, or 4 m quads for a lake larger than 20 000 m². A 4 m quad at
    the shore (a corner less than 1.5 m deep) becomes four 2 m quads.
    The quads at the shore reach a little over the dry ground: the
    terrain hides that part. Each vertex has the depth (level minus
    ground), the deep colour and the clarity. The meshes are made when a
    zone shows, in about 30 to 60 ms.
  - **Draw calls.** The quads go into tiles of 1024 m (`tile_m`). A tile
    is one mesh and one draw call: 4 at most for the full zone. Its
    opaque quads add a second draw call: 8 at most. The water casts no
    shadows.
  - **The shader.** It reads no screen texture and no depth texture.
    The opacity comes from the depth and the clarity. Two layers of
    ripples bend the normal (`ripple_layers`). A flat view adds opacity
    (Fresnel) and a pale sky colour, because the water has no
    reflections. The sun makes a glint. The water fades out at the
    shore (`shore_fade_m`, 0.5 m since 2026-12-20: at 0.15 m a steep
    bank showed a sawtooth line). The fog of the smog applies.
  - **The river look** (S-162). The rivers are in the same tiles and use
    the same two materials: they add no draw calls. Each river vertex
    has its level, its flow vector (`UV2`) and its foam (`UV.y`). The
    two ripple layers move with the flow (the flow-map method of Portal
    2): each layer jumps back after `flow_cycle_s` (1.5 s), half a cycle
    after the other, with no weight at the jump. Fast water gets
    stronger ripples (`flow_ripple_gain`). Foam whitens the water and
    makes it less clear (`foam_colour`, `foam_strength`). A little foam
    shows only on the ripple crests. This needs no more texture reads
    than the still water. Rivers use 1 m quads (`river_cell_m`): they
    are shallow, and 2 m quads let the 1 m detail of the ground show
    through. Each river vertex averages the level and the flow of the
    wet samples in a square of 5 × 5 samples (`river_smooth_samples`),
    so the surface has no steps between the 2 m river cells.
  - **The cost of the rivers** (S-162, not measured on the Intel GPU;
    the session measures it in S-190). With the rivers, the water of a
    full zone has 165 000 to 181 000 triangles in 4 tiles (seeds 1, 7,
    42), and the meshes take 60 to 150 ms to make on the main thread
    when a zone shows (a busy laptop). The draw calls do not change.
  - **The cuts of the GPU budget** (`demo-2.md`): `ripple_layers` 1,
    then `shore_fade_m` 0, then `receive_shadows` off, then `shaded`
    off. All are on the `Water` node. Each is a command-line option for
    one test process: `-- --bf-water-<name>=<value>` (`ripple_layers`,
    `shore_fade_m`, `receive_shadows`, `shaded`, `opaque_clarities`,
    `cell_m`, `large_cell_m`, `large_area_m2`, `tile_m`, and `fog_off`
    for a test only).
  - **The default look after S-180.** `shaded` is off: the shader makes
    its own light (a Lambert term of the sun, the flat ambient light,
    a reflection of the ambient light at a flat view and a sun glint).
    It has no sun shadows on the water. A quad whose four corners are
    deeper than 2 clarities (`opaque_clarities`) is opaque: it has no
    blending and uses a second material in the same mesh. About 60% of
    the triangles are opaque in the Water view. The other cuts stay at
    their old values.
  - **Swimming** (S-163, on `BfBear`; the rules are in `systems/bear.md`).
    The bear reads the body at its feet (`Terrain.water_at`: the level, the
    depth, the viscosity, the density and, in a river, the flow). Thin water
    is easy, thick water is slow, and a river carries the bear.
  - **The camera** stays 0.2 m above the water (`water_clearance_m`).
  - **The start point** is never in the water.
  - **Waterfalls** (S-165). `rust/worldgen/src/waterfalls.rs` joins the
    fall steps of the rivers (drops of more than 2.5 m or steeper than
    45 degrees that follow each other, and steep rapids between them,
    `fall_join_slope` 0.45) into one fall: a path, a width at each point,
    a height, a direction. A wide fall also takes in a short flat (8 % of
    its width, 8 m at most) and the fall below it. A fall that runs into
    another fall (`joins`) ends at the edge of that fall's sheet.
    `Water::falls_report` says in the log which zone has a tall fall
    (40 m or more) and a wide fall (the widest that is 30 m wide and
    3 m high or more), or why it has none.
    - **Widths** (2026-12-20, Mikey: "extremely wide like Niagara falls
      and extremely skinny like a small creek ... and everywhere in
      between"). `fall_shape.rs` gives each steep reach a seeded class
      before the beds are cut: creek (bed 1 to 2.5 m), stream (to 9 m),
      river (to 22 m), broad (to 55 m) or great (to 160 m), and a shape:
      even, widening (1.4 to 2.4 times at the foot) or narrowing (0.4 to
      0.75 times). A lake or pond just above the lip makes the wide
      classes likelier. A width must fit the ground (`wall_m`,
      `wall_part`, `spill_m`, `spill_part`), else it is cut by steps.
      Each zone gets one great fall (its limits 1.8 times looser) and one
      creek where a reach fits. For tall wide falls, the great fall
      drops 30 m or more where it can (`great_tall_m`), else a broad one
      drops 40 m or more (`tall_broad_m`). No broad or great fall is within 200 m of
      the border. Seeds 1, 7, 12 and 42 get great falls of 124 to 147 m.
    - **The channel.** The bed of a fall is cut as wide as the fall, with
      the depth of the natural river, so it is wide and shallow. Its sides
      are steeper than a river bank (a gorge). Above a wide lip the river
      widens over 1.2 widths (or from a lake), and below the foot it
      narrows over 1.5 widths (or into a lake). The bed drops in the first
      part of the reach (`steep_part`, 0.3 to 0.55 of a wide fall, 0.5
      to 1 of a narrow one) and is flat below it: a cliff, then a pool.
      A wide fall's cliff is 3 to 1 or steeper (`steep_slope_wide`). A
      wide channel fills hollows up to 4 m (`fill_per_m`). A lip 22 m wide
      or more is a seeded horseshoe (`lip_curve_part`).
    `BfWaterfalls` (a child of `BfWater`, `waterfall.rs`,
    `waterfall_mesh.rs`, `waterfall.gdshader`) draws them: each tile
    of the zone has two surfaces, so a fall adds 2 draw calls for each
    tile in view (8 at the most).
    - **The curtain** follows the path. Each row is as wide as the fall
      there; it stops where the ground is 0.5 m above the water
      (`bank_rise_m`), and its edge goes 0.35 m into the bank and 0.6 m
      under it, so the terrain gives it a clean edge. Only an edge in the
      open air fades. Opaque with an alpha scissor, no holes, no blending.
      The river mesh leaves out every quad under the curtain (its width
      at each point). Rows are 1 m apart near the lip and the foot and
      up to 2.5 m apart between them (`row_far_m`).
    - **Geometry** (2026-12-20). Each column lies on the ground until the
      ground drops away under it; there it leaves the rock at the lip
      speed (1.6 to 3 m/s, more for a large river) and falls in an arc
      until it meets a ledge or a slope. So an uneven lip, a curved cliff,
      a ledge and a landing on a slope each shape the sheet. Free columns
      are smoothed across the sheet. A fall 20 m wide or more
      (`smooth_face_m`) is one smooth face. Each column leaves the rock
      where the ground under it drops 6 % of the fall's height
      (`lip_drop_part`) and arcs out to land at the foot, so the sheet
      hangs clear of the cliff. Rock is a bank only over the top of the
      fall, so the sheet spans a curved lip. The shader adds a few
      seeded breaks (`break_m`) and a torn top edge.
    - **Volume.** The sheet is rounded across (0.2 m plus a little for a
      wide fall, up to 1.4 m), with seeded ribs along the flow. A back
      layer 0.35 m under it (`back_gap_m`) is darker, slower and solid.
      Light and dark bands (`column_m`, 1.3 m) read as columns of water.
    - **The effects** are blended: one foam patch and ring for each 30 m
      of the foot, splash particles (none under 2 m, up to 96, more on a
      wide fall), 3 to 12 mist cards (none under 4 m) and, on a fall of
      12 m or more, a spray card every 12 m. They are cards that face the
      camera and move in the vertex shader. Splash shrinks away beyond
      160 m, mist beyond 250 m, and a mist card fades out near the camera.
    - **Thick water** (viscosity 0.5 or more: mud, tar) falls as one
      heavy, slow sheet of ropes, darker in the folds, with no mist.
    - **The push on the bear** (`BfBear`, `fall_push_accel` 16 m/s²,
      `fall_push_max_speed` 6 m/s, `fall_thick_part`): in the curtain
      (its width at that place), an acceleration along the fall and down,
      weaker at its edge. Events: `fall_in:#<fall>` and `fall_out`.
    - **The cuts of the GPU budget** (`demo-2.md`): `--bf-waterfalls-mist=off`,
      then `--bf-waterfalls-splash=off`, then `--bf-waterfalls=off` (also
      the `mist`, `splash`, `mist_far_m` and `splash_far_m` fields). The
      Water view has the views `tallest_fall` and `widest_fall`.
    - **Cost.** Seeds 1, 7, 12 and 42: 25 000 to 48 000 triangles of
      falls (PR 39 alone: 46 000 to 50 000) [unverified on the laptop's
      GPU]. Not measured on the Intel GPU.
  - **Debug.** The overlay line `water:` shows the bodies, the meshes
    (and the meshes in view), the triangles and the build time. The dev
    menu has "Water (lakes, ponds): on/off". `--bf-water=off` on the
    command line hides the water.
  - **Recorder.** Each sample has `bear.water` when the feet are in
    water: the body number, the kind, the depth, the state (`shallow`
    below 0.15 m, `wade`, or `swim`) and the viscosity. `bear.wet` is the
    average wet value of the parts. The events are `swim_start:#<body>:<kind>`,
    `swim_end:shallow`, `swim_end:shore` or `swim_end:bank`,
    `bank_exit:<rise>m`, `bank_stuck:#<body>` and `tired:swim`.
    `report.md` has a "Water" section (the seconds in each state, the
    starts, the pull-ups, the stuck banks and the wet fur).
  - **Cost.** 59 000 to 142 000 triangles for the full zone, 4 tiles.
    Intel GPU (`--gpu-index 0`), Water view, release build, 3 seeds, one
    process for each setting (S-180). A run has a noise of about 0.5 ms.
    - Before S-180: the water cost 3.3 ms (water on 17.7 ms, off 14.4
      ms, average of 3 runs).
    - The cuts alone, one by one (GPU ms, water off 14.5): all on 17.4;
      `ripple_layers` 1: 16.1; `ripple_layers` 0: 17.3; `shore_fade_m`
      0: 17.5; `receive_shadows` off: 16.8; `shaded` off (Godot light):
      16.2; the four cuts together: 16.2; 4 m and 8 m quads: 17.3.
    - Opaque quads alone: all opaque 16.3; all opaque and unshaded
      15.5; the floor (opaque, unshaded, no ripples) 15.3.
    - Last A/B (3 runs each): water off 15.7; the old defaults 19.1
      (+3.4 ms); the new defaults 16.9 (+1.2 ms). Tiles of 1024 m
      instead of 512 m saved about 0.7 ms of this.
    - What is left: the fog of the smog (about 0.5 ms; without fog the
      water costs 0.5 ms less), the blended shore quads and the fill
      of the water pixels. The target of 1.0 ms is not reached
      surely: the new defaults are at 1.2 ms (range 0.5 to 1.5 ms).
