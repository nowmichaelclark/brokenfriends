# Handoff to the next lead session

Written: 2026-11-29, at the end of a Fix lead (Opus 5.5, medium). **The
next lead is a Builder lead.** Mikey starts it with `/build`. A Fix lead
for S-212 can run at any time (the cycle allows it).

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

## What this Fix lead did

It made the bug tools of `diagnostics.md`, "Finding bugs". It fixed no
bug, as Mikey asked. Each tool is in `tools/README.md`.

- **S-217, zone fingerprint:** `cargo test -p bf-worldgen fingerprint`
  fixes the worlds of seeds 1, 7 and 42 (8 part numbers each). A session
  that changes a plain zone on purpose stores the new numbers.
- **S-213, camera probes:** `camera_clip` events in the recorder, a
  "Camera" part in `report.md`, counts in the autoplay, and
  `--bf-camera-limit=15` in the GitHub build. The tour finds near-plane
  cuts of 2 to 6 cm on steep faces, but never a camera below the ground.
  The bot never turns the camera (S-237).
- **S-214, world audit:** `--example audit` checks 18 shape rules; the
  nightly job runs 50 seeds with gates. `water_mesh.rs` and
  `cave_mesh.rs` moved to `rust/worldgen` (the game re-exports them).
- **S-215, look tour:** `tools/look-tour.sh` saves 24 clean views on each
  of seeds 1, 7 and 42 (about 10 min, needs the screen and the GPU). In 24
  of 33 obstacle views, the obstacle is not in the picture (S-246).
- **S-216, look review:** `plan/looks.md`, `tools/look-review.sh` and the
  review step in `.claude/skills/fix/review.md`. No reference set exists
  yet, because Mikey has approved no picture.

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
shore and deep chamber sheets.

## Lessons for a lead

- Run `tools/check-docs.py` before each push. A worker's merge pushed
  `tools/README.md` over its 6 KB limit once, and CI failed.
- Workers that share `STATE.md` and `tools/README.md` give merge conflicts
  each time. Resolve them in the worktree, then fast-forward `main`.
- The usage limit stopped two workers. A `SendMessage` resumed them.

## Open questions for Mikey (taste only)

- The three demo 2 questions in `demo-2.md`, S-191, S-202, and the four
  questions of `recipe.md`.
- Which look tour pictures look right to him (they become the reference
  set, `looks.md`).
