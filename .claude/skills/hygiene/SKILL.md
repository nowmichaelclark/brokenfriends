---
name: hygiene
description: Use when Mikey starts a Hygiene session. Cleans after a wave. Turns weak spots into rows, keeps docs, tests, tools and the plan files true and small, and fixes what the checks report. Adds no features.
disable-model-invocation: true
model: claude-sonnet-5-5
effort: medium
---

# Hygiene: tech debt and a clean repo

Read `.claude/skills/cycle/SKILL.md` first (the rules of every session). The
Hygiene session cleans after a wave. It does the rows of the "Hygiene" table
in `QUEUE.md`. It does not add features and does not change how the game
plays. It also does the work of the old `cleanup` agent: it keeps the
files lean and never changes what a doc means.

## Start

Run `tools/check.sh --quick`. Fix what the plan check and the doc size
check report. A doc over its limit needs its finished parts taken out. Do
not raise the limit (`tools/check-docs.py`).

## What to look at

- **Weak spots.** Read the weak spots of the commits since the last Hygiene
  session. Each one gets a row, a line in `plan/inbox.md`, or a fix.
- **Docs.** `game/README.md` and `game/systems/` tell what the build is
  now. Each part has one file, under its limit. The skills,
  `plan/tech.md` and the specs agree with `plan/decisions.md`.
- **`QUEUE.md` and `rows.md`.** `tools/check-plan.py` checks that they
  agree. Read the rows too. Is each row still true, in the correct table,
  with the correct "Play" column?
- **Open lists.** Remove the questions and the inbox lines that a decision
  or a doc now answers. Say in the commit where each answer lives. Put an
  inbox idea that is not in a doc or a row on one line in the right place.
- **Unverified claims.** Count the `[unverified]` marks
  (`grep -rn "\[unverified" plan game`). If there are many, add a
  row for `/verify`.
- **Tests and CI.** Flaky tests, slow tests, things that only CI builds,
  warnings in the headless load. A bug that the nightly autoplay shows
  becomes a row in the Fix table.
- **Code.** Dead code, copies of the same logic, values that are not
  `#[export]`, `Default` values that differ from the exported ones.
- **Tools.** `tools/README.md` is true: each tool runs, each limit is still
  real, each wish has a row or a reason.
- **Skills.** Each skill in `.claude/skills/` is still true. Run
  `tools/check-docs.py`.
- **Permission prompts.** A prompt stopped a session, and Mikey or the
  conductor names its command (`/cycle start`, step 5)? If the command is
  safe and local, add it to the allow list in `.claude/settings.json`.
  Safe means that it reads, or runs the repo's own checks and tests.
  Never add a force push or a delete. Mikey's report is his yes.
- **Disk.** Old `target/` folders, and old worktrees (`git worktree list`,
  also the app's worktree folder, .claude/worktrees). Remove a worktree
  only if `git status` in it is clean and its commits are on `main`
  (`git merge-base --is-ancestor <commit> origin/main`). Then run
  `git worktree remove <path>` and `git branch -d <branch>`. Never force.

## Rules

- A change must keep the same world for the same seed. Run the tests.
- If a fix is larger than about one hour, make it a row with a model and an
  effort. Do not start it in the same session.
- Never delete or move a file until Mikey says yes. List the files and ask.
  Do not delete Mikey's files, the archive, or a playtest zip at all.
- If something in a doc looks wrong in meaning, write it in **Weak spots**.
  Do not edit it.
- This session can use workers (`.claude/skills/cycle/workers.md`). Rows that
  change only docs can run together with rows that change code.

## End

Follow "End" in `/cycle`. Say in the commit message how many weak
spots became rows. The next step is usually Mikey's play, then `/tune`.
