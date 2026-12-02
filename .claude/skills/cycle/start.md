# Start mode: keep two or three sessions running (R27)

Mikey starts it with `/cycle start`, or `/cycle start <types>` (for example
`/cycle start fix research`). He can also say "continue the queue" or
"keep going".

**This session is the conductor.** That is the name of the session that
runs `/cycle start`. It starts the other sessions as fresh sessions,
sends each one "go" when its turn comes, watches them, sees that their
PRs merge, and reports. It does no work of a
type itself. It works only in the Claude desktop app, which can start sessions.
If you cannot start a session, say so, and give Mikey the commands to type.

**Start sessions only on Mikey's own turn.** The app refuses to start a
session on a turn that a background command or a session's note began.
A message to a running session still works. So start every session of the
run on Mikey's turn. The later ones wait for your "go" (step 4).

## The rules (R27, Mikey, 2026-11-29)

- **Two or three sessions at once** (Mikey, 2026-11-30). Two when one of
  them is heavy, three when all are light. A heavy session builds or runs
  the game: `/build`, `/fix`, `/tune`, or a `/research lab`. The other
  `/research` and `/hygiene` sessions are light.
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
- **Keep going until Mikey stops it** (Mikey, 2026-11-30). A run has no
  limit on the number of sessions. When a session ends, send "go" to the
  next safe one yourself.

## Steps

1. Run `git fetch origin`. If this branch is behind `origin/main`, run
   `git pull --rebase origin main`. Read "Next session" and the tables in
   `plan/QUEUE.md`.
2. Pick the run. If Mikey named types, use them, if the rules allow it.
   If not, take the next session from "Next session", then add one or two
   that can run beside it and have ready rows, within the limit of two or
   three. Then add the next ready sessions in order: they wait. Name the
   rows of each one.
3. Show Mikey a short table: each session, its rows, its model and effort (the
   table in `SKILL.md`), "now" or the session that it waits for, and why it
   is safe beside the others. Say that each session uses usage. Then start
   them. Do not wait for an answer, because Mikey asked for the start.
4. Start every session of the run now, each as a fresh session in its own
   worktree, with the model and the effort of the table. Give it this
   brief, filled in:
   "You are the <type> session for <rows>. Read
   `.claude/skills/<type>/SKILL.md` and follow it. Other sessions run at the
   same time: <types and their files>. Do not change their files. Change
   only your own rows in `plan/QUEUE.md` and `plan/rows.md`. Do not end
   your turn while CI runs. If you need Mikey, ask him in your own session."
   A session that waits gets the same brief, after this first line:
   "WAIT FIRST: reply 'Waiting for the conductor's go.' and end your turn.
   On 'go', run `git fetch origin && git rebase origin/main`, then begin."
   It has no work yet, so the rebase is safe.
   **If a start fails with "Workspace requires trust approval"**, do not
   try again. Tell Mikey at once: in that session, press "Try again", then
   "Trust workspace". Only he can do it. Start the other sessions.
5. Wait, and make sure that you wake again. A note from a session means
   only that its turn ended, not that the session is done.
   - On every note, read the session's push and its runs yourself
     (`gh run list --branch main -L 5`). If its runs are green and the
     session has stopped before the end of `/finish`, tell it to go on.
     This also holds when the runs were green on an earlier commit and the
     commits since then change only docs. Do not ask Mikey first. A red
     run is re-run once at most, and only for a named cause (`/finish`).
   - **Do Mikey's exceptions yourself.** If Mikey makes an exception to a
     rule of `/finish` (for example "stop waiting for the game build"), do
     the step yourself in the session's worktree, and say his words in your
     report. Do not pass it on: a session's permission check refuses an
     approval that comes from another session (Ballad Falls, PR #50).
   - When a session pushes to `main`, start `tools/wait-ci.sh <commit>` as
     a background command. You then wake when its CI ends, even if the app
     holds the session's notes.
   - While any session runs, keep `sleep 900` running as a background
     command. Then you wake at least every 15 minutes. On each wake,
     look at each session.
   - **A quiet session waits on a prompt.** A permission prompt does not
     show in the session's transcript, so you cannot see it. On each
     wake, look for activity in each session's worktree: a new commit
     (`git -C <worktree> log -1 --format=%cr`), a changed file
     (`find <worktree> -mmin -15 -not -path '*/.git/*' | head -1`)
     or a running process of the session. If a session shows none for
     about 15 minutes, tell Mikey at once. A session that waits for your
     "go" is not quiet. Say that it probably waits on
     a permission prompt, and link the session. Do not
     investigate further, and do not wait longer. If the prompt is for a
     safe local command, a `/hygiene` session adds it to the allow list
     in `.claude/settings.json`. Then it does not stop the next run.
   When a session ends, check its result yourself: the commit on `main`
   and the GitHub build. A session's own summary is not proof. Tell Mikey in
   one or two lines. If a session waits for Mikey, tell him which one.
6. Keep going. When a session ends, check its result. If it is good, send
   "go" to the next waiting session that the rules allow now. Tell Mikey in
   one line. Do not wait for an answer. When no session waits and the
   queue has ready rows, you cannot start one from this turn. Tell Mikey
   in one line to say "keep going". On his turn, do steps 2 to 4 again.
   Run until Mikey stops you. Only these change what you start:
   - A session waits for Mikey, or its result does not check out. Tell
     Mikey. Start no session that depends on it.
   - A `/birdseye` or `/speed` session is next. Send no new "go". When the
     others end, send it "go" alone.
   - No session type has ready rows that the rules allow. Then do step 7
     and stop.
7. When all the sessions end, give the summary: each session, its commit, what
   is left, and **Weak spots**. Remove the worktrees that are clean and on
   `main` (the `/hygiene` rule). Offer to archive the finished sessions.
