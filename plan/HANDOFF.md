# Handoff to the next lead session

Written: 2026-11-29, at the end of a Fix lead (Opus 5.5, medium). **The
next lead is a Builder lead.** Mikey starts it with `/build`. A Fix lead
for S-248 (Mikey's falls) and S-212 can run at any time (the cycle allows
it).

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

## What this Fix lead did (2026-11-29, second Fix lead)

Mikey played build d251d5f and named two bugs, with marks 2 to 6 of
`playtest-2026-11-29-18-50-52.zip` (seed 12).

- **Fixed: the camera went into the bear** (marks 5 and 6). The S-212
  bug 3 fix tested the line to the camera against the highest corner of
  each 1 m cell. On a steep slope that corner is above the bear's head,
  so the camera stopped at 0.05 m, in the bear. Now the line uses the
  surface and only the camera point uses the highest corner. Test:
  `the_camera_does_not_go_into_the_bear_on_a_steep_slope`. New probe kind
  `in_bear` (the shape probe leaves the bear out, so it could not see it).
- **Not fixed: the falls and the steep rivers.** The causes are found and
  written in S-248, with a tried fix that was not good enough. New audit
  rule `river_hole`, gated at today's numbers.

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
