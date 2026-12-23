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
- **Order of the shapes.** Air joins first, then rock takes air away, then
  `Owner::Carve` cuts clear air. Crystals and rimstone come last. They
  have their own exact mesh in the chunk, after the wall triangles
  (`ChunkMesh::wall_indices`). The collision has them too.
- **`settle`** runs when the field is ready. It makes the feet of crystals
  longer and the terraces smaller until their edges are in the rock. A form
  that cannot do this is left out. Audit rule: `cave_form_edge`.
- **Light** (`cave_light.rs`). Glowing water and glowing crystals are
  lamps. Their light is baked in the vertices (`CUSTOM1`), so it costs no
  real light. The shader value
  `baked_light` sets its strength.
- **To look at them.** Look tour kinds `cave_lake`, `cave_gours`,
  `cave_crystals`, `cave_sponge`, `cave_canyon` and `cave_ribs`. The
  example `cave_rooms` lists the rooms of a seed.
