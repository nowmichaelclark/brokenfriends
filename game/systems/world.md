# The world: terrain, scatter, air and the smoke edge

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

- **A Rust workspace** (`../../rust/`) with two crates:
  - `bf-worldgen` makes the world. It does not use Godot. It has seeded
    gradient noise and a heightmap type. A heightmap is a grid of
    ground heights.
  - `bf-game` is the GDExtension. A GDExtension is a library that
    Godot loads. `bf.gdextension` tells Godot where the library is.
- **The scorched-highlands generator** (`bf-worldgen`, `highlands.rs`)
  makes a zone in these steps:
  1. Domain warp bends the positions, so the ranges are not straight.
  2. Ridged noise makes the mountain ranges and the valley floors.
  3. The erosion filter cuts gullies into the slopes.
  4. Fine noise makes the ground a little rough.
  5. The drainage step finds where rain goes. Deep closed basins get a
     flat dry lake bed. Paths that collect much rain become riverbeds.
     The flow is wet (S-162): a full lake passes its water on at its
     spill cell, and a closed lake keeps it. A riverbed stops at the
     shore of a lake.
  6. The water step (S-160, `water.rs`) fills the basins. Each deep
     basin becomes a lake, and some shallow basins keep their hollow and
     become ponds. Large riverbeds get water (S-162, `rivers.rs`). See
     "`BfWater`" below.
- **Rock layers** (`crags.rs`, 2026-12-24). Steep slopes get cliffs and
  ledges: `cut_ledges` turns the height into steps of 10 to 34 m. Some
  layers are hard and some soft, and a ledge can end. It runs after the
  caves and their streams (`make_world`) and keeps away from water, from
  mouths and from caves with a thin roof. So no lake, river, stream, fall or
  cave moves. The obstacles, the scatter and the rocks come after it. Values:
  `HighlandsParams::crags` (`strength` 0 turns it off). The dial `rugged`
  moves `share`.
- **The ground colours** (`Zone::ground_colours_in`) have the big shape of the
  ground baked in: a gully is darker and an edge is lighter (`shape_light`).
  Steep rock has thin layers. The rock beside a fall is dark and wet
  (`wet_falls`). All of it is in the colour map, so it costs no frame time.
- **The recipe core** (S-218, `recipe.rs`, `plan/recipe.md`). It is in
  `bf-worldgen`. The game uses it since S-219 (see "One recipe" below). `Draw` gives
  a number for a name (`hash(zone seed, name)`, our own FNV-1a).
  `Dials::seeded` makes 7 dials: one or two heroes, the rest near 0.
  `ZoneRecipe::plain` gives the base structs. `ZoneRecipe::seeded` runs
  `seeded` and `fix` of each system. Each system file has an empty
  `KNOBS`. Its `seeded` gives `base` back and its `fix` does nothing.
  The files are `highlands.rs`, `water.rs`, `caves/mod.rs`,
  `obstacles.rs`, `scatter.rs`, `smoke.rs` and `looks.rs` (the new
  `LookParams`).
  The numbers of the dials are data in `DIAL_TABLE`.
- **One recipe** (S-219). `BfTerrain::regenerate` makes one `ZoneRecipe`
  for each zone: `ZoneRecipe::plain` or `seeded`, from `--bf-recipe=plain|seeded`
  (default `seeded` for play and `plain` for `--bf-test=` and the bot,
  `plan/variety.md`; also the export `recipe_seeded` and the dev menu
  line). The base comes from the exports: the 12 terrain values, the
  obstacle values, and the smoke values of `BfSmokeEdge` (the terrain
  finds that node among its siblings and reads its exports). The recipe
  goes to `make_world` (`terrain.rs`): `generate`, the caves
  (`Caves::generate(zone, recipe.smoke, recipe.caves)`) and the
  obstacles. Thus a changed smoke front moves the cave margin. The
  recipe is stored with the zone. `BfScatter` reads `recipe.scatter` and
  its exports are factors on it. `BfSmokeEdge::on_zone` reads
  `recipe.smoke`. Both use `BfTerrain::recipe()`. The functions
  `recipe_text` (`describe()`), `recipe_version`, `is_recipe_seeded` and
  `set_recipe_mode` are for the dev menu and the recorder.
  No node calls `XParams::default()` for a zone. `HighlandsParams` still
  has 30 values and the exports cover 12 of them. With `plain` the zone
  is the same as before (the fingerprint test).
- **`BfTerrain`** makes a zone of 2048 × 2048 m from a seed on a worker
  thread. It gives the heights and the ground colours to the Terrain3D
  addon. Terrain3D draws the ground and makes the collision. Push F4
  to make a new zone with the next seed. The node sends the signal
  `zone_changed` when the zone is on the screen.
  - **The light terrain shader** (S-139, `rust/game/src/terrain_light.gdshader`).
    It replaces the default shader of Terrain3D through
    `shader_override`. The vertex shader makes the height and the
    normal. The fragment shader reads only the colour map and one grain
    texture, with Lambert light and no specular. On Intel UHD Graphics
    at 1080p, it is about 25 ms faster than the default shader.
    `light_shader = false` gives the default shader back.
  - **Exports for speed:** `light_shader`, `grain_strength`,
    `mesh_size` (48, the most detailed ring of Terrain3D) and
    `casts_shadows` (on). `apply_look()` gives a change to Terrain3D.
  - **Shadows of the ground.** Terrain3D casts no shadow itself. A simple
    copy of the ground (cells of 4 m, `bf-worldgen`, `ground_shade.rs`)
    throws the shadows on the bear, the plants and the caves. `sun_map.rs`
    makes the shadows of the hills on the ground and the rocks.
- **`BfSmokeEdge`** is the wall of smoke around the zone (R14, R16,
  `rust/game/src/smoke_edge.rs`). The seed and the time set its shape
  (`bf-worldgen`, `smoke.rs`).
  - **Shape.** Waves around the circle set the front of the wall (760 m
    from the centre, plus or minus 170 m), its height (60 to 320 m),
    the width of its band (80 to 260 m) and how thick it is. The front
    moves in and out slowly: each wave moves it at 0.35 m/s at most. A
    new zone (F4) makes a new wall.
  - **The rule** (`smoke_dose.rs`). A timer counts the seconds that the
    bear is in the smoke. At 12 s, or at a depth of 45 m, the bear dies
    and starts again at the start point. Outside the smoke, the timer
    goes down twice as fast. A bear that stands higher than the top of
    the wall is not in the smoke. The start area is always clear.
  - **The fog.** In the smoke, the fog gets darker and thicker. It
    follows the danger, so the screen warns the player before the
    death. `BfAtmosphere` makes the fog (`set_smoke_amount`).
  - **The picture.** Two sheets and 96 billboard cards. The cards are
    big soft puffs that face the camera. A small noise image (made in
    Rust) gives the wisps. Rust sends the shape to the GPU as a float
    texture, 20 times each second. The wall is not hidden by the fog of
    the environment, so it shows from far away. It fades to the smog
    colour with its own density. Where the wall bends out of view, it comes
    apart in puffs. It draws after the water (`DRAW_ORDER`), or the lakes
    behind it show as white lines in the sky.
  - **Debug.** The F3 overlay shows the distance to the wall, or the
    time in the smoke. The recorder writes `smoke_m` and `smoke_s` each
    second, and the events `smoke_enter`, `smoke_leave` and
    `death:smoke:time` or `death:smoke:depth`. `kills` and `show_wall`
    on the node turn off the rule or the picture.
  - **Cost.** 3 draw calls. The cost is overdraw (transparent layers).
    Nobody measured it on the laptops [unverified]. `card_count` and
    `card_size_m` are the first values to cut.
- **`BfViewDistance`** ties the draw distance to the smog (S-118,
  `rust/game/src/view_distance.rs`). Godot makes the smog of an object
  at distance `d` as `1 - exp(-d * density)`. The game stops to draw
  at the distance where the smog is 99% (`smog_cutoff`). With the
  density 0.006, this is 767 m. The node reads the density twice each
  second and gives the distance to three places:
  - **Cameras.** Each camera of the game (group `bf_view_cameras`) gets
    the far plane: the distance times 1.05.
  - **Terrain3D.** `BfTerrain::set_draw_distance()` sets the number of
    mesh rings (`mesh_lods`). Each ring reaches twice as far as the
    one before it [unverified: the formula in `terrain_lods()`]. At
    767 m, Terrain3D makes 4 rings instead of 7.
  - **Props.** Each `GeometryInstance3D` in the group `bf_view_ranged`
    gets a visibility range that ends at the distance. A prop can set
    a shorter limit with the metadata `bf_view_max_m`, and a margin
    with `bf_view_margin_m` (`ranged_end()`). The scatter (S-108) uses
    both.
  - **The smoke wall** (S-115) is the exception. The far plane of a
    camera also reaches the far side of the wall, so the wall shows
    from far away (`keep_smoke_wall`). A forced distance (the tests)
    ignores this.
  - **Measured in the cloud** (software OpenGL at 4 fps, so the times
    are not valid for the speed). One camera 60 m above the start
    point: 4 rings, 216 000 primitives and 82 draw calls, against 6
    rings, 257 000 primitives and 96 draw calls without the smog link
    (-16% and -15%). In the draw distance test (8 parts, seed 7),
    the mean primitives for each frame were 313 000 at 300 m
    (3 rings), 372 000 at 800 m (5 rings) and 421 000 at 3000 m (7
    rings). The shot at 767 m shows no edge at the end of the view.
    The real numbers come from Mikey's laptops (S-125).
  - **Forced distance.** The dev menu and the tests set a distance
    (`set_forced_distance()`). `follow_smog` off makes the distance
    3000 m, as before S-118.
- **`BfScatter`** puts rocks, pebbles and dead shrubs on the ground
  (S-108, `rust/game/src/scatter.rs`, `rust/worldgen/src/scatter.rs`
  and `props.rs`). The wiki page `Broken Friends/Ground scatter` has the method.
  - **Placement** (Rust, no Godot). Each class has a grid of cells with
    one prop at most. A hash of the cell and the seed gives the size,
    place and chance, so the same seed makes the same props. The ground
    changes the chance. Rocks like steep rock and clumps, and avoid
    lake beds. Pebbles like riverbeds and rocky ground. Shrubs stand on
    gentle soil in patches. No prop stands near the start point or in
    the place of an obstacle (R23). A rock sits on the lowest ground
    under it and goes a little into the slope.
  - **Shapes.** A rock is 80 triangles (a round boulder or a flat slab,
    0.18 to 3.2 m wide). A pebble is 20 triangles (2.5 to 10 cm). A dead
    shrub is about 100 to 200 triangles (0.3 to 1.1 m high). Space
    colonization grows its skeleton. Code makes all shapes, with flat
    shading and a darker foot.
  - **Chunks.** The node makes the chunks near the camera, a few each
    frame (`build_budget_ms`), and frees the far ones. A chunk is one
    MultiMesh for each shape (1 draw call). Ranges: rocks 320 m,
    shrubs 110 m, pebbles 50 m. The view distance (the smog) can make
    them shorter. Each chunk is in the group `bf_view_ranged`.
  - **Collision.** A pool of 80 bodies moves to the rocks that are
    nearer than 16 m to the bear and wider than 0.25 m. The shape is
    the convex hull of the mesh. The grip is 0.9 (`bf_grip`), so the
    bear can climb a rock. Pebbles and shrubs have no collision.
  - **Overlay and dev menu.** The overlay line `scatter:` shows the
    chunks, the props, the bodies and the build time of one chunk. The
    last item of the dev menu turns the scatter off, to measure its cost.
  - **Cost.** Counted around the start of seeds 1, 7 and 42 (plain,
    2026-12-22), in all directions and not only in view: 52 to 57 draw
    calls (rocks 32 to 38, shrubs 9 to 12, pebbles 8 to 10), 522 to 1085
    pebbles and 65 000 to 71 000 triangles, most of them rocks.
    The cloud container cannot measure the frame time. Mikey's laptop
    does (the overlay and the recorder).
- **`BfAtmosphere`** makes the air. In code, it makes the sky, the
  sun, the smog and the colour grading. Depth fog and low height fog
  use one yellow-brown colour. The sky has a big pale sun disc. About
  300 dust particles move past the camera. In the smoke at the edge of the
  zone, the fog gets dark and thick. There is no heat shimmer
  (R19). The node reads its values
  twice each second, so a change in the Remote Inspector shows soon.
  It sets a sky or sun value only when the value changes. Each change
  makes the renderer draw the sky light map again (S-139).
  - **The sun shadows** use 2 cascades to 100 m, a map of 2048 pixels
    (`shadow_map_size`) and hard edges (`soft_shadows = false`).
  - **The big shadows of the hills** (`sun_map.rs`) come from a map that the
    worker makes with the zone: one byte for each 2 x 2 m, 0 in the shadow
    and 255 in the sun. The ground and the rocks read it, so a hill throws a
    shadow at any distance. The edge gets softer away from the hill. The map
    starts a little before the shadow of the renderer and covers its teeth.
    The sun of a zone does not move. If it moves one day, the map must too.
  - **The ambient light** is one flat colour: the mean of the sky top
    and horizon colours. There are no sky reflections. The setting
    `ambient_from_sky = true` gives the light of the sky map back. It
    costs about 2.6 ms on Intel UHD Graphics.
