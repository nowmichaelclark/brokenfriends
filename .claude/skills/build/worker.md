# Build worker: make one agenda row playable

Use Claude Code only. This session builds, runs and pushes. A Build session or
`/build S-NNN` points here.

## Read first

Read these files:

- `CLAUDE.md`
- your row in `plan/STATE.md`, and its full text in `plan/rows.md`
- `plan/tech.md`
- the spec that the row names (`plan/demo-1.md` or `plan/demo-2.md`)
- `game/README.md`, then the files in `game/systems/` that your row touches

Then read only the code that you will change. If a session started you, do what it says
about row numbers and `STATE.md`.

## Steps

1. Write the "done when" of your row again in your own words. If the row
   has no "done when," add one to the row first.
2. Look for references before you code. Read the wiki articles in
   `~/dev/hub/wiki/Broken Friends/` and the old notes in `plan/research/` that
   are about your topic. If they do not answer the question, use a
   subagent. It finds 2 or 3 open-source repos or articles that solve the
   same problem. Tell it to send back a short summary: the method, the
   cost, and the licence. Write the useful points as a wiki article (R26),
   and link to it. Do not copy code with a licence that does not fit MIT.
3. Build in small steps. After each step, compile and run the game
   headless. If the change is visible, make a screenshot (see
   `plan/tech.md`, "Tests in Claude Code").
4. Make each new tuning value an `#[export]` field. Give it a good default
   value and a one-line doc comment. It then shows in the Inspector.
5. Put pure logic (generation, maths, state machines) in `bf-worldgen` or
   in plain Rust modules with unit tests. Keep the code that talks to Godot
   thin.
6. If the plans do not answer a design question, build the simplest
   version. Add it to `game/assumed.md`. Ask Mikey in your
   summary.
7. If a change can cost frame time, write it down. Also write how to
   measure it on Mikey's laptop. Do not measure GPU time yourself while a
   different build runs. The Speed session measures.
8. Keep the values that a seed could select as data (ranges and weights),
   not as constants in the code (`plan/vision.md`).

## Tools (R29)

Read `tools/README.md` before you check a thing by hand. If you do a check
the second time, make it a tool and add it to the list. If a tool was wrong
or weak, write that in its "Limits" cell, and fix it if the fix is small.

## Look at your own work

Before you finish, make pictures of the new thing on seeds 1, 7 and 42. Use
the look tour when it exists (S-215). Until then, use a test view. Read each
picture. Write what looks wrong, as a player would see it. Fix it, or name
it in your summary as a bug, with the seed and the place. "It looks close to
the old one" is not a check. If your row adds a new kind of thing, add its
view to the look tour and its rules to the world audit (S-214).

## Done when

- The "done when" of the row is true. A test, a screenshot or a printed
  number shows it.
- `cargo fmt`, `clippy` and `test` show no problems. The headless run loads
  without errors.
- `game/README.md` and `game/systems/` tell what the build is now.
  `game/assumed.md` tells what it assumes. It does
  not tell the history of the steps.
- The row is closed as `/finish` says (`STATE.md`, the commit, the push).

## Do not

- Do not plan past your row. Write ideas in `plan/inbox.md`.
- Do not commit screenshots, builds or `target/`.
- Do not add game logic in GDScript (see `CLAUDE.md`, "Rust first").

## Combined runs

A combined run does more than one row in one session. Use it when a strong
model is available for a short time.

1. Do the rows in the order that the session gives.
2. Finish each row fully before you start the next row: the tests,
   `STATE.md`, the commit and the push. Each push is a save point.
3. Keep the context small. Do not read `archive/`. To read external docs,
   use a subagent that sends back a short summary.
4. If the context becomes full, finish the current row, push, and stop.
