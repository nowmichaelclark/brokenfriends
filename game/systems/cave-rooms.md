# Special cave rooms

This file is part of what the build is now (`game/README.md`). It tells how the special rooms of the caves work today. The caves themselves are in `caves.md`, their water in `cave-water.md`.

Mikey asked for more exotic and more natural caves (2026-12-21). The code
is in `caves/forms.rs` in `bf-worldgen`. The values are in `FormParams`.
**A plain zone has none of them**: all chances are 0 there. In a seeded
zone, `caves::seeded` sets the chances from the wildness and the dials
`Wet`, `Hollow` and `Strange`.

- **Natural rooms** come in all seeded zones, more often in wild ones:
  - A **lake** with an island and a column.
  - **Rimstone** (gours): steps of pale stone with a pool on each step.
    An alcove of clear air is over them, so the bumps of the wall do not
    bury the steps.
  - **Crystals**: bundles of long prisms in the floor and the walls.
  - A **canyon**: a high, narrow slot under a tunnel.
  - **Stream beds**: a trench in the tunnel floor that holds the stream.
  - Pillars where stone from the roof and the floor grew together.
- **Strange rooms** come only in wild zones. A **sponge** has walls from a
  gyroid, a wave surface with holes in all directions. **Ribs** are rings
  of stone along a tunnel.
- **A steady layout** (S-262). A small change of the ground does not move
  the caves far from it. Each step, try, room and tunnel in
  `caves/build.rs` takes its own random numbers (`Rng::fork`), and the
  numbers of a system come from the place of its first mouth
  (`CaveSystem::key`), not from its place in a list. The roof height goes in
  steps of 2 m. Use `fork` for each new step. Test:
  `a_small_change_of_the_ground_keeps_the_caves`.
- **Open ways** (S-259). No rock form closes a tunnel. `keep_list` holds the
  doors and the first part of each tunnel clear, `free_the_ways` takes out a
  form that still stands in a tunnel after its bends, and a sponge gets a
  lane for each tunnel. Audit rule: `cave_way_closed`.
- **Order of the shapes.** Air joins first, then rock takes air away, then
  `Owner::Carve` cuts clear air. Crystals and rimstone come last. They
  have their own exact mesh in the chunk, after the wall triangles
  (`ChunkMesh::wall_indices`). The collision has them too.
- **`settle`** runs when the field is ready. It makes the feet of crystals
  longer and the terraces smaller until their edges are in the rock. A form
  that cannot do this is left out. Audit rule: `cave_form_edge`.
- **Mineral worlds** (`mineral_crystal`). The crystals have the shape and
  the colours of the world's mineral, and the walls show its beds
  (`seam_part` in `cave.gdshader`, `plan/mineral-worlds.md`).
- **Light** (`cave_light.rs`). Glowing water and glowing crystals are
  lamps. Their light is baked in the vertices (`CUSTOM1`), so it costs no
  real light. The shader value
  `baked_light` sets its strength.
- **Giant caverns** (2026-12-24, `plan/giant-places.md`). In all zones, also
  the plain ones:
  - **The light of a hole.** The bright floor under a drop hole or a sinkhole is
    a soft lamp (`Skylight` in `cave_light.rs`, `CaveParams::beam_bounce`). It
    lights the rock up to 130 m away. It has a map of how far it sees in
    48 × 24 directions, so a pillar throws a soft shadow. This is baked too.
  - **The glow of the air.** The cave shader adds a soft glow round the three
    nearest shafts of light (`shaft_air`, `shaft_air_reach` in `BfCaves`).
  - **The stars.** `Caves::star_chamber` is the widest chamber with no
    daylight, at least 80 m wide. Its roof has small glowing points in long
    drifts. The shader draws them (`star_glow`), with a cool light on the floor
    (`star_light`) and a haze of the same colour (`star_haze`). The seed
    takes one of four colours (`STAR_COLOURS`).
  - **Giant pillars.** A cavern of 200 m or more has one for each 120 m of
    its width (`giant_spacing_m`, `add_giants` in `caves/build.rs`).
  - **The far walls** show the rock forms that are at least 4 m thick
    (`FAR_FORM_RADIUS_M`). A thinner form is only in the near mesh.
- **To look at them.** Look tour kinds `cave_daylight`, `cave_stars`, `cave_lake`, `cave_gours`,
  `cave_crystals`, `cave_sponge`, `cave_canyon` and `cave_ribs`. The
  example `cave_rooms` lists the rooms of a seed.
- **The skin of the walls** (2026-12-27). In a seeded world the walls show
  what made the cave: mud of a stream, a white crust of acid, burnt lava, rust,
  running calcite, or streaks of rain. `CaveKind::skin` picks one of the
  `SKINS` (`caves/kinds/mod.rs`): how much of the beds, cracks, veins and drips
  shows, and the colour and share of the coat. The number is in `UV.y` under 0
  (`with_skin` in `cave_mesh.rs`).
