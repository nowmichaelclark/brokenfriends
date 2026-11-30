# Start mode: keep up to three sessions running (R27)

Mikey starts it with `/cycle start`, or `/cycle start <types>` (for example
`/cycle start fix research`). He can also say "continue the queue" or
"keep going". This session is the conductor. It starts the
sessions as fresh sessions, watches them and reports. It does no work of a
type itself. It works only in the Claude desktop app, which can start sessions.
If you cannot start a session, say so, and give Mikey the commands to type.

## The rules (R27, Mikey, 2026-11-29)

- **Three sessions at most** at the same time.
- **One code session at most.** `/build`, `/fix` and `/tune` change `rust/` or
  `game/`. Only one of them runs at a time.
- **`/research` and `/hygiene` can run beside it.** Research writes the
  wiki. Beside a code session, Hygiene changes docs, tools and plan files
  only, not `rust/` or `game/`.
- **`/speed` and `/birdseye` run alone.** Speed needs a quiet laptop.
  Bird's-eye is a talk with Mikey, and it changes the plan that the others
  read.
- **No shared files.** Before you start two sessions, write down the systems
  and the files that each one will change. If they share one, start only
  the first.
- The play gate (R28) still holds for `/build`.
- **Keep going until a stop** (Mikey, 2026-11-30). When a session ends, start
  the next safe one yourself. One run starts six sessions at most, or the
  number that Mikey gives (`/cycle start 4`).

## Steps

1. Run `git fetch origin`. If this branch is behind `origin/main`, run
   `git pull --rebase origin main`. Read "Cycle" and the tables in
   `plan/STATE.md`.
2. Pick the sessions. If Mikey named types, use them, if the rules allow it.
   If not, take the next session from "Cycle", then add up to two that can run
   beside it and have ready rows. Name the rows of each one.
3. Show Mikey a short table: each session, its rows, its model and effort (the
   table in `SKILL.md`), and why it is safe beside the others. Say that each
   session uses usage. Then start them. Do not wait for an answer, because
   Mikey asked for the start.
4. Start each session as a fresh session in its own worktree, with the model
   and the effort of the table. Give it this brief, filled in:
   "You are the <type> session for <rows>. Read
   `.claude/skills/<type>/SKILL.md` and follow it. Other sessions run at the
   same time: <types and their files>. Do not change their files. Change
   only your own rows in `plan/STATE.md` and `plan/rows.md`. If you need
   Mikey, ask him in your own session."
5. Wait. When a session ends, check its result yourself: the commit on `main`
   and the GitHub build. A session's own summary is not proof. Tell Mikey in
   one or two lines. If a session waits for Mikey, tell him which one.
6. Keep going. When a session ends, check its result. If it is good, pick
   the next safe session as in step 2. Tell Mikey in one line, and start it.
   Do not wait for an answer. Stop starting sessions when one of these is true:
   - The run has started its six sessions (or Mikey's number).
   - A session waits for Mikey, or its result does not check out.
   - No session type has ready rows that the rules allow.
   - A `/birdseye` or `/speed` session is next. These run alone, so tell
     Mikey to start it.
7. When all the sessions end, give the summary: each session, its commit, what
   is left, and **Weak spots**. Remove the worktrees that are clean and on
   `main` (the `/hygiene` rule). Offer to archive the finished sessions.
