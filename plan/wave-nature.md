# The nature wave: water, caves and rock

Status: in work, 2026-12-21. Mikey's ask: more kinds of water, caves, rock
and landscapes, made with advanced math. They must feel natural, and they
can feel alien. They must also be free of bugs: "strange bugs with water",
"a cave opening doesn't map cleanly onto the world". Delete this file when the wave is
merged.

## The workers and their files

Each worker changes only its own files. If you need a change in a file of a
different worker, write it in your report. Small hooks (one call, one `mod`
line, one export) are OK in any file.

| Worker | Job | Files |
|---|---|---|
| Falls | Falls and thin streams | `waterfalls.rs`, `fall_shape.rs`, `joins.rs`, `waterfall*.rs`, `waterfall.gdshader`, `examples/fall_views.rs` |
| Water | Lakes, rivers, new surface water | `water.rs`, `rivers.rs`, `water_mesh.rs`, `water.gdshader`, `audit/water.rs`, new files |
| Mouths | The seam of ground and cave, cave openings, the terrain shader | `terrain.rs`, `terrain_light.gdshader`, the mouth and entry functions of `caves/build.rs` (`Site` to `add_entry`, `add_extra_mouth`, shafts, drops, sinkholes), `caves/mod.rs` (hole mask), the rim part of `cave_mesh.rs`, `caves.rs` in `bf-game`, `mouth_check.rs`, `audit/caves.rs` |
| Caves | Rooms, forms and water inside the caves | the other functions of `caves/build.rs`, `caves/field.rs`, `cave.gdshader`, `cave_water.rs` and its shader, new files in `caves/` |
| Rocks | Rock forms on the surface | `rocks/`, `rocks.rs`, `rock_check.rs`, `audit/rocks.rs`, `scatter.rs` |

The landscape (`highlands.rs`) comes after this wave. Do not change it:
each change moves every lake and river.

## How we get it free of bugs

1. **See it first.** `tools/cloud-setup.sh`, then the look tour
   (`tools/README.md`) with `--recipe seeded`. Mikey plays seeded zones.
   Open each full picture. Do not trust the "ok" of the report: the audit
   passed on every fault that Mikey saw.
2. **Fix the cause, not the place.** Seeds 1 to 12. Prefer math that cannot
   go wrong (one shared field, one shared edge) to a patch with a limit.
3. **Give each kind of fault a number.** Add a rule to the world audit
   (seeded zones too) or a test that fails before the fix. Show that it
   fails before and passes after.
4. **Then build new things**, one at a time. Each one goes through 1 to 3.
   Every new kind gets a look tour kind, so a picture of it is one command.
5. **Loop.** Render, name the worst thing in the pictures, fix it, render
   again. Judge as a hard critic: near (the bear is 0.40 m), at 40 m and from
   200 m. Compare with photos and papers of the real thing. Stop when two
   rounds on new seeds (13 to 30) show no fault that you can name.

## Rules

- The rules of `CLAUDE.md`: Rust first, seeded only, exports with good
  defaults, plain style, real sizes, the speed budget of `plan/tech.md`.
  Say what you add in triangles, draw calls and texture reads.
- **The plain zone stays the same** (the fingerprint test), except where a
  bug fix must change it. Say so in the commit.
- New things follow the dials and the wildness of the recipe
  (`plan/variety.md`): rare and small in calm worlds, big in wild ones.
- Collision and picture agree. The bear can stand on what it sees.
- Never raise a gate or skip a test to pass.
- Do not edit `plan/QUEUE.md`, `plan/rows.md`, `plan/inbox.md`,
  `game/assumed.md` or `tools/README.md`. Put those lines in your report. Update only your
  own file in `game/systems/`, inside its size limit.
- Research goes in your report as a few lines with links.
- One commit for each fix or feature. Push after each one.
- Taste questions go in the report. Choose the simplest answer and go on.

## The report

What changed, the new checks and their before and after numbers, the seeds
and views to look at, costs, taste questions, and **Weak spots**.
