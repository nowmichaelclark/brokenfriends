---
name: tune
description: Use when Mikey starts a Tune session after he has played. Reads the playtest zip, writes his notes, changes the defaults, and gives him a new build the same day. This session was called Feel before.
disable-model-invocation: true
model: claude-sonnet-5-5
effort: medium
---

# Tune: from Mikey's play to new defaults

Read `.claude/skills/cycle/SKILL.md` first (the rules of every session). The
Tune session runs after Mikey plays. It does the rows of the "Tune" table in
`STATE.md`. Its aim: Mikey gets a build with his notes applied on the same
day. (Decision R27 and old commits call this session "Feel".)

## Steps

1. Read the newest zip in `~/Games/broken-friends-linux/playtests/`:
   `report.md` first, then the marks and their pictures.
2. Write Mikey's notes in `plan/play-notes.md`, in his words, newest at the
   top. Delete the play rows that he did.
3. Ask Mikey only about feel and taste (R22). Give two or three options with
   a recommendation. Write a decision in `plan/decisions.md` only after he
   agrees.
4. Do the tuning rows that his notes unblock. Most rows change `#[export]`
   defaults. Run two workers if the rows share no system
   (`.claude/skills/cycle/workers.md`).
5. If a note is a bug, add a Fix row with the seed, the place and the mark. A bug is wrong, not only a feel. If a note needs new work,
   add a row to the Builder table.
6. Tell Mikey which build has the changes and what to look at.

## Rules

- Change the exported default and the Rust `Default` together, so the tests
  and the game agree.
- One note, one change. Do not tune a thing that Mikey did not name and the
  report does not show.
- If the report cannot answer a technical question, add a recorder probe and
  a row for the next playtest (R22).

## End

Follow "End" in `/cycle`. The next session is Birdseye if the play changed the
plan. If not, the next session is Build.
