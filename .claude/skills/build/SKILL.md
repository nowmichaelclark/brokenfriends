---
name: build
description: Use when Mikey starts a Build session. With no arguments it runs one wave of Builder rows with workers. With row numbers (/build S-163) it builds those rows itself.
disable-model-invocation: true
model: claude-opus-5-5
effort: medium
argument-hint: "[S-NNN ...]"
---

# Build: one wave of features, or one row

Read `.claude/skills/cycle/SKILL.md` first (the rules of every session). The
arguments of this command are the row numbers, if Mikey gave any.

## With row numbers: build them here

Do the rows yourself. Follow `.claude/skills/build/worker.md` for each row.
If there is more than one row, follow its "Combined runs".

## With no arguments: run a wave

The Build session runs workers on the rows of the "Builder" table in
`STATE.md`. It makes one wave: the rows that give Mikey the next thing to
see.

1. Check the play gate (`/cycle`). If it is closed, start only rows with "–"
   or a ready play row in the "Play" column. If no such row is ready, tell
   Mikey, and name the session that can run.
2. Select the rows of the wave. Prefer the rows that unblock a play row.
   Write down the files of each row, and pair only rows with no overlap.
3. Run the workers (`.claude/skills/cycle/workers.md`). Use the model of the
   row.
4. After each worker, read its weak spots. Check that the GitHub build
   passes. Read its pictures yourself for faults
   (`.claude/skills/cycle/play-and-measure.md`), and send them to Mikey.
5. For each weak spot about speed, add a row to the Speed table. For a bug,
   add a row to the Fix table. For docs or tests, add a row to the Hygiene
   table. Give each new Builder row a "Play" column.
6. When a play row becomes ready, count the gate again.

## Rules

- Do not measure GPU time while a worker builds. Write "not measured" and
  leave the row to the Speed session.
- Keep the values that a seed could select as data (ranges and weights),
  not as constants (`plan/vision.md`). Tell each worker this.
- A design question with no answer: the worker builds the simplest version
  and adds it to `game/assumed.md`.

## End

The wave ends when the gate closes, the ready rows end, or the context is
full. Follow "End" in `/cycle`. The next session is usually Speed.
