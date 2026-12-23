# Caves

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

- **The cave layer** (S-161, `bf-worldgen`, `caves/`). `BfCaves` shows
  it (S-164, see below). It makes two to five cave systems in each
  zone, from the zone heights and the seed:
  - Each system is a graph. A node is a chamber (a flattened ball with a
    flat floor, 40 to 250 m wide) or a joint. An edge is a tunnel (a
    chain of capsules, 3 to 25 m wide, bent by noise) or a sinkhole
    shaft. Smooth union joins the shapes, and 3D noise makes bumps in
    the walls.
  - Each system starts at a hillside mouth. A tunnel goes from the
    mouth to the first chamber (the hall, 100 m wide or more). A chain
    of chambers goes down 160 to 460 m below the highest mouth. Some systems also have side tunnels, a loop or a
    sinkhole.
  - **The cave rework** (2026-12-19, Mikey's ask for more varied
    caves). Each choice has a weight or a limit in `CaveParams`.
    - One chamber of the chain can be a **cavern**, 200 to 340 m wide
      and 60 to 120 m high (`cavern_chance` 0.85).
    - Each chamber can have up to 3 **lobes**: smaller rooms that bulge
      out of its side. A shelf has a higher floor, a pit a lower floor
      (6 to 28 m). Their edges are steep, so they make cliffs.
    - **Rock forms** stand in the chambers: columns, stalagmites,
      stalactites, arches and boulders (`rock_weights`). The SDF takes
      their air away with a smooth maximum. They keep clear of the
      tunnel doors and of the floor under a shaft.
    - **More ways in.** A hillside mouth is a small crack, a normal
      mouth or a huge arch (`mouth_weights`). The number of hillside
      mouths of a system comes from `entrance_weights` (one to eight):
      most systems have one or two, a few have many. Each extra mouth
      digs a tunnel from a slope to a room. A system also gets up to 2
      sinkholes (small, medium or a wide pit). Side tunnels can leave a wall high above the floor,
      and up to 2 extra tunnels make loops.
    - **The face of a mouth.** A hillside mouth opens in a rock face. A
      cut with a flat floor and steep walls goes into the hill
      (`MouthCut`); the tunnel starts at its back wall, with rock over
      it (`mouth_lip_part`). Gentle ground past `mouth_cut_max_m` keeps
      a plain hole. The way in is open to the sky for at most 2 tunnel
      widths (`mouth_open_widths`), or the site is refused. A spring leaves from the foot of the face.
    - A **drop hole** (3 to 6 m) opens on the lowest ground over the
      cavern, or over another room 120 m wide or more. The fall to the
      floor is 60 to 240 m.
    - **Water hooks** (`Caves::hooks`): the places where water can fall
      into a cave (a sink), leave it (a spring at a hillside mouth), or
      fall inside it (a ledge or a wall outlet). The cave field checks
      each one: `top` is where the water starts, `bottom` where it
      lands. The world joins use the springs and the sinks (below).
    - The cave value is never below -12 m (`DEEP_M`), so a rock form
      can stop at its reach with no step in the field.
  - **The second cave pass** (2026-12-20, Mikey's ask for more dynamic
    caves). Each choice has a weight or a limit in `CaveParams`.
    - **Rough rock.** Two more noise values join the wall bumps: ridged
      fins (`rough_wavelength_m`, `chamber_rough_part`, up to
      `rough_max_m`) and rock layers (`strata_m` high). Each layer pushes
      out at its foot (`strata_depth_m`), so walls get ledges and
      overhangs. A shaft has clean walls, so its hole stays open.
    - **Floors.** A floor is flat, rolling or broken (`floor_weights`,
      `rolling_relief_m`, `broken_relief_m`).
    - **Sizes.** A tunnel is a squeeze (2.2 to 3 m), a normal tunnel or a
      wide gallery (14 to 28 m, `tunnel_weights`). A chain room is
      small, medium or a large hall (`room_weights`). Caverns are up to
      380 m wide and 140 m high. A tunnel that cannot keep its roof gets
      narrower in its middle.
    - **New forms.** Mesas and towers: rock blocks with a flat top and
      steep sides (an upright cylinder in the SDF, `Form::Cyl`). Natural
      bridges over pit lobes. Terraces: a stair of mesas against the
      wall up to a side tunnel high on the wall. Stalactite clusters.
      Each rock form ends in a tip of at least `rock_tip_min_m`, and its
      bumps follow its thin end, so no part breaks off and floats.
    - **Hollows** (`CaveSystem::voids`): potholes in the floors (round,
      steep, up to 14 m deep, with a ledge hook at the rim), chimneys in
      the roofs (they end in the rock), and alcoves (small rooms, 6 to
      18 m, in the walls at all heights).
    - **Shape pass** (2026-12-20). A mesa is a cluster: one wide block
      and one to three lower blocks around it, with banded sides.
      Terraces climb the wall in steps 16 to 28 m wide. They go to a high
      side tunnel, to a shelf lobe more than 6 m up (`stair_chance`), or
      to a lookout in a big room. High bridges join the tops of two
      blocks (`high_bridge_chance`). A pit bridge needs a pit 10 m deep,
      spans at most `bridge_span_max_m` and is rough
      (`bridge_rough_part`). Columns, spikes and arches have no layers,
      so they have no rings.
    - **Shape pass 2** (2026-12-20). Bridges and arches are chains of
      flat slabs (`Form::Slab`, `slab_width_part`, `slab_thick_part`):
      decks wider than thick, not round logs. An arch spans at most
      `arch_span_max_m` (it could reach wall to wall before). A terrace
      step is one block with near upright sides and small bumps. Tall
      thin towers get few layers, so no rings. A zone with steep ground gets a deeper drop
      hole on a second try (`drop_far_slope`, `drop_far_shaft_m`,
      `drop_far_fall_m`).
    - **Light.** `Caves::beams` are the cones of daylight under the
      sinkholes and drop holes. `beam_light` lights the floor and walls
      in each cone (in the sky visibility). `BfCaves` draws a soft
      shaft of light in each cone (`cave_beam.gdshader`).
  - Mouths stay 10 m inside the nearest smoke front (`edge_margin_m`).
    Rooms and tunnels can go past it, to `deep_border_m` inside the zone
    border. No smoke under the ground (Mikey, 2026-12-20).
    The rock above a cave is at least 8 m thick, except at mouths.
  - The signed distance field (SDF) is not stored. A grid of 16 m
    columns lists the shapes near each column. `cave_value`, `air_value`
    and `fill_air` (one chunk of 34³ samples for Surface Nets) give the
    SDF. `classify_block` is the bound check: it tells if a block has no
    cave, only cave air, or a wall.
  - Queries without a mesh: `in_cave`, `floor_below`, `ray_hit`,
    `sky_visibility` and `chamber_at`. `hole_mask` gives the hole cells
    of the mouths and a band around them, for the Terrain3D control map.
  - Queries for the game (S-164, `walk.rs`): `wall_blocks` lists the
    32 m blocks that can have a wall. `floor_under` gives the floor of
    a point (the cave floor in a cave, the air above a point in rock,
    the heightmap where no cave is near). `tour` gives the path of the
    Cave tour test.
  - Costs (release build, on a laptop that was busy with another
    build): the graph and the grid take 30 to 70 ms for a full zone. In
    the tests, one SDF sample takes about 0.2 to 0.3 µs, and one chunk
    of 34³ samples takes 1.5 to 3.2 ms on one thread.
- **The world joins** (2026-12-20, `bf-worldgen`, `joins.rs`). A
  hillside site with a calm river below it (`spring_site_weight`) or a
  steep face (`cliff_site_weight`) comes first for a mouth. Then
  `join_cave_water` (in `make_world`, after the caves) adds streams to
  `Water::falls`. Each zone draws a wetness from 0 to 1 (`WorldWater`):
  it sets the most seeps (`seeps_max`), the most streams
  (`streams_min`, `streams_max`) and the chance that a mouth with water
  below runs (`mouth_spring_chance_min`, `_max`), so most mouths stay
  dry. A stream starts at a **spring** (`FallFeature::Spring`, a mouth)
  or a **seep** (`Seep`, a hollow on a slope, high ground preferred,
  `seep_*`), `source_spacing_m` apart. It walks the way rain goes: each
  2 m to the lowest ground, with inertia and a seeded meander, to a
  lake, pond, river or an earlier stream (a tributary, `joins`). It
  starts thin, widens by `spring_widen_per_m` and fans out at the end.
  Its bed is cut 0.6 m under the water (at most 2 m, banks 4 m) and
  marked as riverbed (sand and pebbles). **Sinks** are off
  (`sink_chance` 0). `cargo test -p bf-worldgen print_joins --
  --ignored --nocapture` lists them with look-tour views.
- **Cave water** (2026-12-20): see `cave-water.md`. **Special rooms** in seeded zones and the light of glowing things: see `cave-rooms.md`.
- **`BfCaves`** shows the walkable caves (S-164, `rust/game/src/caves.rs`,
  `cave.gdshader`; the mesh code is `cave_mesh.rs` in
  `rust/worldgen/src`).
  - **Zone.** `BfTerrain` makes the caves on its worker thread, after
    `highlands::generate` and before the obstacles. Then it makes a
    `CaveWorld`: the hole mask, a rim map, the list of wall chunks
    (about 1 600 to 2 400) and the rim chunks of the mouths. This adds
    about 0.3 to 0.6 s to a zone [unverified: a busy laptop].
  - **The cut.** `EdgeMap` (`caves/mouths.rs`) holds the distance to the
    outline of each mouth, 1.6 m out from the air (`CUT_M`). It is in the
    alpha of the colour map. The terrain shader cuts each pixel under one
    half, so the outline is even on all rings. A sample on the inside also
    gets the hole bit, so Terrain3D has no collision there.
  - **Chunks.** A chunk is 32 m with 1 m voxels (34³ samples). Rayon
    worker threads run Surface Nets on the air value. A chunk takes
    about 2 to 6 ms on one thread (up to 50 ms while another build ran).
    The chunks fit together with no gaps (a test checks this).
    `split_saddles` stops sheets that touch (`cave_double_face`).
  - **The rim.** The air value holds the ground too. The rim mesh passes
    under the cut, then bends down (`skirt_m`, 2 m), which hides the
    height error of the far rings. Rules: `cave_rim_step`,
    `mouth_outline_jag`, `mouth_ring_gap`, `mouth_open_top`. The rim chunks always have a
    mesh. In the open light the rock has the ground colour of its world
    (`world_colour_part`). The lip is bare rock, lit from below.
  - **Caps.** From outside, a dark disc in the way in (`mouth_caps.rs`)
    closes the view where the walls have no mesh yet.
  - **Fog colour.** The cave shader has its own fog (`fog_disabled`), in
    linear light (S-186). From outside, the smog stops at the mouth, and
    the light falls with depth (`mouth_dark_power`): a throat is dark.
  - **Far walls** (cave rework). All cave walls
    (`far_min_width_m` 0) have far chunks: 128 m, with 4 m voxels and no
    minerals. They show within 560 m of a camera in a cave
    (`far_radius_m`), 3 m behind the near walls (`far_push_m`), so a
    near chunk hides them. No far chunk past the haze end is drawn. There,
    a dark shell (`backstop_sky`) hides what is outside the hill, while
    no mouth is in the picture. The far
    walls leave out the rock forms and show only past 80 m (`FAR_WALLS` in
    the shader). `--bf-cave-far=off` turns them off for one process.
  - **Near the camera.** Wall chunks within 96 m of the camera get a
    mesh (`mesh_radius_m`). The meshes cast no shadows. If the camera is
    outside and more than 70 m from all mouths (`outside_view_m`), only
    the rim chunks show.
  - **Collision.** Chunks within 20 m of the bear get a `StaticBody3D`
    with a `ConcavePolygonShape3D` (`collision_radius_m`). The jobs and
    the uploads for the bear come first. Each frame makes at most 2
    meshes and 1 collision shape (`meshes_per_frame`,
    `collisions_per_frame`). The walls have the grip 0.85 (`wall_grip`).
  - **The floor.** `BfTerrain::floor_at(x, y, z)` gives the cave floor
    in a cave. The put-back of `BfBear`, the ragdoll, the recorder and
    the autoplay bot use it for "through the ground". Far from caves it
    is the heightmap, as before.
  - **The camera.** Near a cave, `BfFollowCamera` casts a ray through
    the cave field (`cave_ray`) and stays 0.2 m from the rock
    (`cave_clearance_m`). In a cave, a lake above does not lift it.
  - **No props at a mouth.** The obstacles and the scatter keep out of a
    circle around each mouth.
  - **Debug.** The overlay line `caves:` shows the chunks, the meshes,
    the collision, the queue, the triangles and the CPU time of the cave
    work. `--bf-caves=off` on the command line turns the caves (and the
    holes) off for one process.
  - **Cave light** (S-166). The cave is dark and has its own fog.
    - Light pass (2026-12-20): deep in a cave the sun and the sky of
      the zone give only `dark_level` (0.06). The rock has its own dim
      light (`cave_light`, 0 is black): the tops of shapes are lighter
      than the undersides (`cave_under_dark`), one side is lighter
      (`cave_key_part`) and the rock near the camera is lighter
      (`near_light_m`, `near_light_gain`). The haze grows with the
      chamber of the camera: it starts at 30% of its width (at least `haze_start_m`,
      30 m) and is full at 150% (at least `haze_end_m`, 120 m; at most
      `cavern_haze_end_m`, 560 m), in a dim brown (`cave_fog_colour`),
      only while the camera is in a cave. Mikey (Dec 20): push the haze
      back only in large caverns, which come in many sizes.
      `--bf-cave-haze=off` or the dev menu item "Cave haze" turns the
      haze off for a clear test view; then the far walls show to
      `far_radius_m`.
    - Rock colour: a zone takes three of six colour families
      (`ROCK_FAMILIES` in `caves.rs`, by weight). The shader gives each
      thick layer of rock (`family_layers` bands) a family from a slow
      noise (`family_cell_m`), with a small tone change for each band
      (`strata_part`) and wet patches (`wet_part`). Dust is faint deep
      in a cave (the dust shader reads `bf_cave_sky`). The shaft of
      light is faint when the camera is in it.
    - Each vertex gets the colour of its rock layer. Cracks and corners are darker
      (`crevice_dark`: the open air at 1.5 m and 4 m along the normal).
      Minerals grow in patches (`mineral_patch_m`), on walls and roofs.
    - Each vertex has the sky visibility (`Caves::sky_visibility`, read
      0.5 m from the wall) in the alpha of its vertex colour. The cave
      shader writes it to `AO` (floor `dark_level`) and sets
      `AO_LIGHT_AFFECT = 1`, so the sun and the sky light fall in a cave.
    - The shader has `fog_disabled` and its own haze; only near a mouth
      (sky above 0.5) does it take the smog colour (`smog_fog_*`).
    - **Glowing minerals.** A seeded grid of cells (`mineral_cell_m`)
      holds a mineral in `mineral_chance` of the cells, only where the
      sky visibility is below `mineral_sky_max`. The glow and the hue
      (cyan or amber) are in the first UV of the mesh. There is no real
      light: the shader makes only the emission. Within 16 m of the
      camera a mineral glows less (`mineral_near_m`, `mineral_near_part`),
      so up close it is a glint, not a bright gem.
    - **The bear.** `BfCaves` reads the sky visibility at the bear each
      frame (smooth, only near a cave) and writes the global uniform
      `bf_cave_sky`. The fur shader reads it for `AO`. The water gets
      the same uniform later (a follow-up row).
    - **The deep-cave cut.** If the camera is in a cave, the sky
      visibility there is below `cut_sky` (0.02; 0.04 to stop) and no
      mouth is in view (`cut_mouth_view_m`, with a frustum test and a
      ray through the cave field), the terrain node hides and the sun
      makes no shadows (`BfAtmosphere::set_shadows_cut`). Events
      `cave_cut_on` and `cave_cut_off`. `--bf-cave-cut=off` turns the
      cut off for one process. The Cave tour report names the setting.
  - **Recorder.** Each sample has `cave` when the bear is in a cave: the
    sky visibility, the chunks with a mesh and with collision, the queue
    and the CPU ms. The events are `cave_enter`, `cave_leave` and
    `cave_no_collision`. `report.md` has a "Caves" section.
