# Start mode: up to three leads at once (R27)

Mikey starts it with `/cycle start`, or `/cycle start <types>` (for example
`/cycle start fix research`). This session is the conductor. It starts the
leads as fresh sessions, watches them and reports. It does no lead work
itself. It works only in the Claude desktop app, which can start sessions.
If you cannot start a session, say so, and give Mikey the commands to type.

## The rules (R27, Mikey, 2026-11-29)

- **Three leads at most** at the same time.
- **One code lead at most.** `/build`, `/fix` and `/tune` change `rust/` or
  `game/`. Only one of them runs at a time.
- **`/research` and `/hygiene` can run beside it.** Research writes the
  wiki. Beside a code lead, Hygiene changes docs, tools and plan files
  only, not `rust/` or `game/`.
- **`/speed` and `/birdseye` run alone.** Speed needs a quiet laptop.
  Bird's-eye is a talk with Mikey, and it changes the plan that the others
  read.
- **No shared files.** Before you start two leads, write down the systems
  and the files that each one will change. If they share one, start only
  the first.
- The play gate (R28) still holds for `/build`.

## Steps

1. Run `git fetch origin`. If this branch is behind `origin/main`, run
   `git pull --rebase origin main`. Read "Cycle" and the tables in
   `plan/STATE.md`.
2. Pick the leads. If Mikey named types, use them, if the rules allow it.
   If not, take the next lead from "Cycle", then add up to two that can run
   beside it and have ready rows. Name the rows of each one.
3. Show Mikey a short table: each lead, its rows, its model and effort (the
   table in `SKILL.md`), and why it is safe beside the others. Say that each
   lead uses usage. Then start them. Do not wait for an answer, because
   Mikey asked for the start.
4. Start each lead as a fresh session in its own worktree, with the model
   and the effort of the table. Give it this brief, filled in:
   "You are the <type> lead for <rows>. Read
   `.claude/skills/<type>/SKILL.md` and follow it. Other leads run at the
   same time: <types and their files>. Do not change their files. Change
   only your own rows in `plan/STATE.md` and `plan/rows.md`. If you need
   Mikey, ask him in your own session."
5. Wait. When a lead ends, check its result yourself: the commit on `main`
   and the GitHub build. A lead's own summary is not proof. Tell Mikey in
   one or two lines. If a lead waits for Mikey, tell him which one.
6. Start nothing new on your own. If a finished lead unblocks the next
   one, tell Mikey, and start it only if he says yes.
7. When all the leads end, give the summary: each lead, its commit, what
   is left, and **Weak spots**. Remove the worktrees that are clean and on
   `main` (the `/hygiene` rule). Offer to archive the finished sessions.
