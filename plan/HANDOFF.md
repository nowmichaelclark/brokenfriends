# Handoff to the next session

Written: 2026-11-30, at the end of the Builder session of the S-163 wave
(Opus 5.5, medium). **The next session is a Fix session for S-249** (the riverbed
staircase). The conductor of `/cycle start` starts it. Then the cycle goes
on with a Speed session (`/speed`). The play gate is closed: S-137 and S-167
are ready, and Mikey can play both in one sitting.

## Start here

1. Read `CLAUDE.md`, then `.claude/skills/cycle/SKILL.md`, then the skill
   of your type.
2. Read `STATE.md` (one line for each row) and `rows.md` (the full rows).
3. Read `decisions.md` (R1 to R29) and `demo-2.md`.

## The game in short

Broken Friends is a 3D PC game in Godot 4.7.1 and Rust (godot-rust). The
player is an old teddy bear, 0.40 m tall, in a procedural, hot, smoggy
world. Demo 1 is built and waits for Mikey's feel notes (S-137). Demo 2
(water and caves) is in work. Swimming is on `main`, so Mikey's first
look (S-167) is ready. The recipe base is on `main` (S-218, S-219).

## What this Build session did (2026-11-30)

Five rows, each by a Sonnet 5.5 worker in `~/dev/bf-wt/` (now removed):

- **S-163, swimming and wet fur** (05dcbb0): wade, swim, float line,
  viscosity, current, stamina, bank pull-up, climb from the water, wet
  parts that dry. New tool `--bf-test=swim-check`, look tour kind
  `swim_lake`. The bear keeps the in-air pose in water (S-170).
- **S-218, the recipe core** (fe9f3c9): `recipe.rs`, `looks.rs`, empty
  knob tables. The dial table numbers are guesses (`assumed.md`).
- **S-187, cave lines in the dev menu** (ecd8d04): caves on and off, go to
  the nearest mouth. New tool `--bf-test=mouth-check`. Teleports now end a
  swim (F6 too).
- **S-186, the cave rim** (1d129ec): the cave fog colours went to the
  shader as sRGB, not linear, so each rim was a grey halo. Fixed. Look tour
  kind `cave_rim`, audit rule `cave_rim_step`.
- **S-219, one recipe** (2745d1f): every node reads one `ZoneRecipe`;
  `--bf-recipe=plain|seeded` and a dev menu line. The fingerprint passes.
- New rows from the weak spots: S-250 (noisy camera-clip count in the
  autoplay), S-251 (mouth teleport out of view; caves off leaves holes;
  the dev menu panel is 840 px high), S-252 (swim cost), S-253 (dark line
  at the rim edge).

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

## Lessons for a session

- Run `tools/check-docs.py` before each push. A worker's merge pushed
  `tools/README.md` over its 6 KB limit once, and CI failed.
- Workers that share `STATE.md` and `tools/README.md` give merge conflicts
  each time. Resolve them in the worktree, then fast-forward `main`.
- The usage limit stopped two workers. A `SendMessage` resumed them.
- A worker that adds a row must also raise "Next number" on the gate
  line, or `check-plan.py` fails in CI (it happened on 1d129ec).
- A new worktree has no Terrain3D and no `.godot` cache. Copy
  `game/addons/terrain_3d` from the main checkout and run Godot once with
  `--import`, or the look tour loads no game classes.

## Open questions for Mikey (taste only)

- The three demo 2 questions in `demo-2.md`, S-191, S-202, and the four
  questions of `recipe.md`.
- From S-163: can a fast river carry the bear over a fall? Is the
  paddle (0.8 m/s) too slow? Dry head and wet body, or a full soak?
- Which look tour pictures look right to him (they become the reference
  set, `looks.md`).
