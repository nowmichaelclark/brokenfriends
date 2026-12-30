# What shows when the bear fails

Hard hits, seams that give and lost limbs (Mikey, 2026-12-30: "it's no fun
if the bear can't fail"). Comic and soft, as a stuffed toy, never grim. The
rules of the seams and the tumble are in `bear.md`. This is only the look, and
all its numbers are first guesses.

- **Dust and stuffing** (`bear_puffs.rs`, `BfBearPuffs`, the node `Puffs` of
  the bear). No other code has to call it.
  - A bonk, a slam or a wreck comes from `MoveView` (`hit_age`, `hit_power`,
    `hit_normal`; the rules are in `knock.rs`). A bonk makes a little dust.
    A slam makes the most, and bits of stuffing come out.
  - It also sees speed that goes in one step, as in a tumble: from
    `bonk_speed` (3 m/s) to `slam_speed` (9 m/s). A landing on the feet makes
    dust from `land_speed` (5 m/s).
  - A wall that the paws catch, a step over an edge and water make none. So
    a clean move stays clean.
  - The dust has the colour of the ground map, a little paler.
  - The bits are not in the replay tape, and they have their own random
    numbers.
- **Seams** (`show_wounds` in `bear_model.rs`, the function `wound` of the fur
  shader). It draws on the cloth, so there is no more mesh.
  - A frayed or torn seam has a gap with thread over it. The gap grows with
    `Seams::looseness`.
  - Where a limb came off, the body has a hole with a rough edge, cotton and
    ends of thread. The limb has the same at its end. A tuft of cotton looks
    out of both, also in the ragdoll and on the lost limb.
  - A limb that is sewn on again keeps big crossed stitches
    (`stitch_colour`). They go when it tears again, and at a restart.
- **Cost.** One pool of 40 bits and one MultiMesh. When nothing flies it is
  hidden. A bear with whole seams has no more triangles and no more draw calls,
  and its shader skips the seams. `bear_studio.rs` prints the numbers of each
  shot. The GPU time is not measured [unverified].
- **See it.** The shots `strain`, `sewn`, `rip` and `slam` of the bear studio.
  `bonk` and `wreck` throw the bear into a wall (only with `--bf-studio-at`).
  `--bf-studio-at=play` shows them from the follow camera on real ground.
  In the game: keys 1 to 4 take a limb, key 6 throws the bear hard.
