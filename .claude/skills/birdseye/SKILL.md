---
name: birdseye
description: Use when Mikey starts a Bird's-eye session, every week or after a play that changes the plan. Looks at the whole project with Mikey, red-teams the plan, sorts the inbox, asks the taste questions and writes the agenda again.
disable-model-invocation: true
model: claude-opus-5-5
effort: high
---

# Birdseye: look at the whole project

Read `.claude/skills/cycle/SKILL.md` first (the rules of every session). The
Birdseye session plans with Mikey. It reads the plan files, the commits and
the wiki, not the code. It starts no worker. It runs every week, or after a
play that changes the plan.

It runs in Claude Code in the repo (`plan/local-setup.md`), so it can read
and change the plan files and push them. If it runs in a chat that cannot
write to the repo, it gives each file change as a full block. The next
session in Claude Code applies the blocks.

## Read first

`plan/HANDOFF.md`, `plan/vision.md`, `plan/decisions.md`, `plan/STATE.md`,
`plan/rows.md`, `plan/inbox.md`, `plan/play-notes.md` (the two newest
sections), and the commits since the last Birdseye session.

## Steps

1. Say where the project is. Name what Mikey has played, what is built but
   not played, and what is above its speed budget.
2. Check the direction. Does the next wave bring the game nearer to
   `plan/vision.md` (a seed selects looks, sizes and timings, with
   weights)? Name the systems that have fixed constants.
3. **Red-team the plan.** Look for three things in the plan files and the
   specs.
   - Contradictions: two docs that say different things.
   - Gaps: a row that waits on work that no row does, or a spec with no row.
   - Shaky facts: a claim with no source, or an `[unverified]` mark that a
     spec depends on.

   Write each one as a line in **Weak spots**, with the files and the lines.
   Do not edit the plan to hide a finding. Mikey decides what to do with it.
4. Sort `plan/inbox.md`. List what is built, what becomes a row, and what
   stays. Ask Mikey before you delete a line. If Mikey says no to a line,
   move it to `decisions.md`, "Decided against", with his reason.
   - **Research ideas** are the lines that start with "Scout", "Radar" or
     "Lab". You judge them, not Mikey. Pick the best one to three. For each,
     ask Mikey one plain question: what it makes better in the game, what it
     costs, and your recommendation, for example "Try a cheaper cave light?
     It could save about 2 ms a frame. I recommend yes." Mikey never designs
     the test. On yes, add a Research row "Lab: <idea>" with the test from
     the line (`STATE.md` and `rows.md`). A lab that won becomes a Build row
     the same way. On no, delete the line.
   - If there are no research ideas and the last scout is more than four
     weeks old, add a Research row "Scout: <the hardest area>".
5. Give Mikey the open taste questions (`game/assumed.md`,
   "Proposed" in `plan/decisions.md`), with options and a recommendation.
   Write decisions only after he agrees, with his name and the date.
6. Check the way of working: the cycle, the gate, the usage limits. Read the
   "Model check" lines of the handoff commits (`git log --grep "Model
   check"`). Change the model table in `/cycle` and the matching skill lines
   from them. Propose a change if a step does not work. Run
   `tools/workflow-cost.py`. If it says that a number climbs two weeks in a
   row, add a Hygiene row for it.
7. Write `STATE.md` again: the phase, the cycle, one table for each session,
   each row with a model and an effort. Give the full text of each new row
   in `rows.md`. Run `tools/check-plan.py`.

## How to talk with Mikey

- Give two or three options with their trade-offs, and say which one you
  recommend. On structural calls he often asks Claude to decide as an
  experienced game developer would.
- Do not ask Mikey technical questions (R22). Read the playtest reports. If
  data is missing, add a recorder probe or a test as a new row.

## Rules

- Do not plan more than one wave in detail. Later work is one line.
- Keep the context small. After one big step (for example, a playtest is
  read and the next rows are planned), write the handoff and start a new
  session.

## End

Follow "End" in `/cycle`. End your reply with **Weak spots**. The red-team
findings of step 3 are the first lines of it.
