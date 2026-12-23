# Cave water

This file is part of what the build is now (`game/README.md`). It tells how the water in the caves works today. The caves themselves are in `caves.md`.

Mikey asked for water in the caves, made with math, with variety
(2026-12-20). The code is in `cave_water.rs` in `bf-worldgen`, `BfCaveWater`
and `cave_water.gdshader`. `CaveWorld::water` holds it.

- A seeded mood (dry, damp, wet, flooded) for the zone; a system can
  move one step from it. The mood gives the chances and the fill.
- **Pools.** A priority flood over the cave floor (1 m cells) from a low
  place (a chamber floor, a pit lobe, a pothole, the hollow below a fall
  or a stream) finds the spill height. The pool fills a seeded part. A
  second read just above the level puts water under bridges. A pool
  deeper than 0.35 m has at least 3 low banks (0.28 m), else it is full
  or left out.
- **Streams** run down a tunnel floor: the floor plus a depth, never
  lower than downstream, so a dip is a flooded passage. A sump (water
  at the roof) ends the part above it. **Rivulets** run down a chamber
  floor (steepest descent) from a fall or a stream into a hollow.
- **Falls** over a ledge or out of a high side tunnel (the hooks), and
  thin falls down some sinkholes, with a foam disc at the foot.
- Nine looks (clear, turquoise, milky, rust, silty, mud, sulphur, glow
  green, glow blue), one for each system, some bodies their own.
- No water within 8 m of a drop or shaft landing or 14 m of a mouth.
- `BfTerrain::water_at_point` gives cave water first; the bear swims in
  it (kinds `cave_pool`, `cave_stream`). A point in a cave 3 m or more
  under a lake is not in the lake.
- **The shore** (2026-12-22, `cave_shore.rs`). The surface is cut along
  the rock by the cave field, not along the cells, and goes 0.35 m into
  the rock. Each vertex knows its distance to the shore, so the water is
  thin and clear at the rim and dark in the deep. The rock is damp up to
  half a metre over the water. Where the grid ends in open air, the
  surface fades. The bear also finds water in the cells that are only in
  part water (`strip`), so swimming agrees with the picture.
  The grid has squares of 0.5 m. The water line has its own points on the
  sides of the squares, found in the cave field, so a shore has no scallops.
- Audit rules: `cave_water_edge` (the surface ends in the air),
  `cave_water_ghost` (water shows where the bear finds none) and
  `cave_shore_line` (the shore is off the rock).
- One mesh per system, 1 draw call each, drawn within 420 m. It takes the
  light and the haze of the rock material each frame.
  `--bf-cave-water=off` hides it. Look tour kinds `cave_pool`,
  `cave_stream`, `cave_fall`, `cave_glow`. Example `cave_water` prints
  the bodies of a seed.
