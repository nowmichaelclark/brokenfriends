# Handoff to the next lead session

Written: 2026-11-29, at the end of the S-248 Fix lead (Opus 5.5, medium).
**The next lead is a Builder lead.** Mikey starts it with `/build`. A Fix
lead for S-249 (the riverbed staircase) and S-212 can run at any time (the
cycle allows it).

## Start here

1. Read `CLAUDE.md`, then `.claude/skills/cycle/SKILL.md`, then the skill
   of your type.
2. Read `STATE.md` (one line for each row) and `rows.md` (the full rows).
3. Read `decisions.md` (R1 to R29) and `demo-2.md`.

## The game in short

Broken Friends is a 3D PC game in Godot 4.7.1 and Rust (godot-rust). The
player is an old teddy bear, 0.40 m tall, in a procedural, hot, smoggy
world. Demo 1 is built and waits for Mikey's feel notes (S-137). Demo 2
(water and caves) is in work. Swimming (S-163) is the last row before
Mikey's first look (S-167).

## What this Fix lead did (2026-11-29, S-248: Mikey's falls)

- **Fixed: holes in steep rivers** (marks 2 and 4 of seed 12). Each wet
  river sample now has its own level (`Water::river_sample_level`). The
  level goes down the river line between the cells. It is at most the
  flat-bed depth over the ground of that line. The mesh draws each steep
  quad as a foamy cascade. Only a fall curtain replaces it. `river_hole`
  is 0 on seeds 1 to 50 (it was up to 1,186 on a seed).
- **Fixed: water over low ground.** The level no longer stands 1 to 4 m
  over the low end of a steep cell, and the water stays within its bed
  width. `water_edge_over` went from 135 to 276 on each seed to 0 to 16.
- **Fixed: the square curtain.** It tapers to 0.7 of its width at the
  lip, starts with a ragged edge on the river, and goes 1.5 m into the
  pool. The foam at the foot is as wide as the river, not 12 m.
- **Tool fixed: `--hide Water` of the look tour.** `BfWater` showed itself
  again each frame. With a true hide, the slab of mark 4 is water (the
  steep face of the river), not the cave mesh. The last lead's finding 4
  was wrong.
- **Not fixed: the staircase bed** (S-249). On a steep bed the ground is a
  stair of 2 m steps, so the water is a ladder of pools.

## Mikey's three bugs (S-212, now ready)

The tools found two of the three without his words.

1. **Square water edge:** the audit gives up to 1.4 m on lakes and 8 to
   10 m on rivers at steep steps. The look tour shows stair steps on all
   water kinds (seed 1 steep shore and river mouth are clear).
2. **Haze deep in caves:** the look tour shows a flat grey fill and a pale
   disc at the far end of tunnels. The deep chambers are not near black
   (brightness 43 to 53 of 255). The cause is not found yet.
3. **Camera through the ground:** not found. Still pictures cannot show
   it, and the probes saw only small cuts. Do S-237 first.

The audit also found many pebbles and rocks on deep lake beds (75,000 to
92,000 for each seed) and river sheets that hang in the air at drops. The
inbox has the smaller look findings.

## Pictures

The contact sheets and the tour report of 2026-11-29 are in
`~/dev/bf-look/2026-11-29/` (not in the repo). Mikey has seen the steep
shore and deep chamber sheets. The S-248 before and after pictures are in
`~/dev/bf-look/2026-11-29-s248/` (`send/`: the four pairs Mikey got).

## Lessons for a lead

- Run `tools/check-docs.py` before each push. A worker's merge pushed
  `tools/README.md` over its 6 KB limit once, and CI failed.
- Workers that share `STATE.md` and `tools/README.md` give merge conflicts
  each time. Resolve them in the worktree, then fast-forward `main`.
- The usage limit stopped two workers. A `SendMessage` resumed them.
- A new worktree has no Terrain3D and no `.godot` cache. Copy
  `game/addons/terrain_3d` from the main checkout and run Godot once with
  `--import`, or the look tour loads no game classes.

## Open questions for Mikey (taste only)

- The three demo 2 questions in `demo-2.md`, S-191, S-202, and the four
  questions of `recipe.md`.
- Which look tour pictures look right to him (they become the reference
  set, `looks.md`).
- Is a white cascade the right look for a steep river step (S-248,
  `assumed.md`)?
