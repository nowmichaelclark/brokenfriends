---
name: cycle
description: Use at the start of a session, or when Mikey asks which session type is next. Picks the next session type from plan/QUEUE.md and holds the cycle, the play gate, the rules every session follows, and the model and effort table. With start, or when Mikey says "continue the queue" or "keep going", keeps two or three safe sessions running as fresh sessions until Mikey stops it.
argument-hint: "[start [types]]"
---

# The cycle and the rules of every session

A session is one Claude Code session on Mikey's laptop (`~/dev/brokenfriends`).
It runs on the laptop because only the laptop can start Godot, play the
game and measure speed (CLAUDE.md, "Speed target"). One session runs at a
time, or two or three when `/cycle start` starts them (R27).

## Pick the next type

1. Run `git fetch origin`. If this branch is behind `origin/main`, run
   `git pull --rebase origin main`. Read "Next session" in `plan/QUEUE.md`. It
   names the next session.
2. Tell Mikey in a few lines what is done and which session is next.
3. Tell Mikey to type `/<type>` (the table below). Each type sets its own
   model and effort. You cannot start it yourself.

If Mikey names a type, use that type.

## Start mode

If Mikey types `/cycle start` (or `/cycle start <types>`), or says
"continue the queue" or "keep going", follow
`.claude/skills/cycle/start.md`. It keeps two or three sessions running as
fresh sessions, under the rules of R27, until Mikey stops it.

## The types

| Type | Job | Model, effort | QUEUE.md table |
|---|---|---|---|
| `/build` | Runs workers on feature rows | Opus 5.5, medium | Builder |
| `/speed` | Measures and cuts frame time, alone | Sonnet 5.5, high | Speed |
| `/fix` | Finds, shows and fixes bugs | Opus 5.5, medium | Fix |
| `/tune` | Turns Mikey's play into new defaults | Sonnet 5.5, medium | Tune |
| `/hygiene` | Docs, tests, CI, weak spots, a clean repo | Sonnet 5.5, medium | Hygiene |
| `/research` | Wiki articles, research for a spec | Sonnet 5.5, medium | Research |
| `/birdseye` | Sorts, checks the direction, red-teams, plans | Opus 5.5, high | Bird's-eye |

The model and the effort are in the `model` and `effort` lines of each
skill. They apply to the turn that the command starts. If you change this
table, change those lines too. Mikey's play (`plan/sessions/play.md`) needs
no model. `/verify` checks `[unverified]` claims, and it needs web access.

## The cycle (R27)

1. **Build:** one wave of feature rows, until the play gate closes or the
   ready rows end.
2. **Speed:** measure the wave on the Intel GPU. Cut what is above its
   budget.
3. **Fix:** fix the known bugs, so Mikey does not play them.
4. **Hygiene:** clean after the wave.
5. **Mikey plays** all ready play rows in one sitting.
6. **Tune:** read the zip and the notes, change the defaults, give Mikey a
   new build. His bugs become rows in the Fix table.
7. **Birdseye:** every week, or after a play that changes the plan.

The Research session has no fixed place. Run it before a new spec, or while
the cycle waits for Mikey. A Fix session can run at any time, when Mikey
names a bug that he does not want to wait for. Short Fix and Hygiene sessions
can be one session, one type after the other. A session can stop early. Then
it writes in `QUEUE.md`, "Next session", which session is next.

## The play gate (R28)

Count the play rows with the status **ready**. If two or more are ready,
the gate is closed. The gate opens when Mikey has played.

Each Builder row has a "Play" column. It has the play row that shows the
work to Mikey, or "–" for a tool that he does not see. While the gate is
closed, the Build session starts a row only in two cases. The "Play" column has
"–", or it has a play row that is ready now. Thus it can finish the wave that
Mikey is about to play, and it does not start the next one. All other sessions
can run.

Write the gate status in `QUEUE.md`, "Next session", as `**Play gate: open**` or
`**Play gate: closed**`. `tools/check-plan.py` counts the rows and fails if
the line is wrong.

## Rules of every session

**Start.**

1. Read `CLAUDE.md`, `plan/QUEUE.md`, `plan/decisions.md` and the skill of
   your type.
2. Read the newest commits (`git log -15`). Each session and each worker
   puts its summary and its weak spots in the commit message.
3. If the hub (the wiki's repo) is not at `~/dev/hub`, clone it: `gh repo clone
   nowmichaelclark/hub ~/dev/hub` (R26).

**The agenda.**

- `QUEUE.md` has one short line for each row, in one table for each session.
  `plan/rows.md` has the full text of each row.
- A session does the rows of its own table. If it finds work for a different
  session, it adds a row to that table. This is the handoff between the sessions.
- Keep `QUEUE.md` below 90 lines.
- `tools/check-plan.py` fails in three cases. A row is in only one of the two
  files. A row waits on a row that is gone. The gate line is wrong. Run it
  after each change of the agenda.

**Keep the workflow light.** Ballad Falls (once Driftloom), Mikey's other
project, became slow for three reasons. Do not let them start here.

- A status file with no cap. Keep `QUEUE.md` short, keep the full rows in
  `rows.md`, and delete a row when it is done.
- One value that every change edits in a shared file. The build name is the
  commit id (`game-build.yml` writes `BUILD.txt`). Keep it so.
- One feature cut into many items, each with its own handoff. Make one row
  for one feature that a worker can finish in one session. Split a row only
  when each part can be tested or played alone.

**Docs stay small.** `tools/check-docs.py` gives each doc a size limit. If a
doc is over its limit, take out the finished parts. Do not raise the limit.

**Tools (R29).** `tools/README.md` is the toolbox. Look there first. Make a
tool when you do a thing the second time. Write the faults of a tool in its
"Limits" cell, and make it better. In the handoff, name the tools that are
new or changed.

**Skills (R29).** Write a skill when you follow the same procedure of
several steps the second time. Do the same when Mikey corrects how a kind
of job is done the second time. If a skill for that job exists, add the
steps to it. A skill is `.claude/skills/<name>/SKILL.md`, with a `name` and
a `description` that says when to use it. Run `tools/check-docs.py`. Name
new or changed skills in the handoff. A skill that both projects need is a
`/workflow` session in `~/dev`.

**Ask Mikey** only about feel and taste (CLAUDE.md, "How Claude talks to
Mikey"). Ask him before you delete or move a file.

**Permissions.** Claude Code asks Mikey before it runs a command. Do not
change the permission settings. If many prompts slow the work, tell Mikey
which commands repeat, and let him decide.

**Wait in a safe way.** For CI, use `tools/wait-ci.sh` (`/finish`). For a
long local run, start the run itself as a background command. You wake when
it ends. If a loop must wait for a process, keep its PID (`$!`) and test it
with `kill -0 "$pid"`. Never wait in a loop on `pgrep -f <pattern>`. The
loop's own command line holds the pattern, so pgrep finds the loop and the
wait never ends. This cost a Ballad Falls session almost two hours. Give
every wait loop a time limit.

**Workers, pictures and speed tests.** Read `.claude/skills/cycle/workers.md`
before you start a worker. Read `.claude/skills/cycle/play-and-measure.md`
before you run the game or send a picture.

**End.** Before the context becomes full, or after one big step, write
"Next session" in `QUEUE.md` again: the next session type, its rows, and
what it must know, in a line or two. There is no handoff file (R31), as in
Ballad Falls. Put the rest in the commit message: what the session did,
**Weak spots**, and one line "Model check". Give the model and the effort of
the session and of each worker. Say if each was enough, too weak, or more
than the work needed. The Birdseye session reads these lines and changes the
table above. A taste question for Mikey goes in the play row that he plays
next. A lesson for later sessions goes in the skill that it belongs to (R29).
Then follow `/finish` for the commit, and tell Mikey to type `/<type>`.
