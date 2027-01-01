# For Claude Code sessions

This repo is **Broken Friends**. It is a 3D game for PC, made with Godot 4
and Rust. The player is a teddy bear. The bear explores a procedurally
generated world that is hot and full of smog. We started the 3D version
from zero in November 2026.

The old 2D game and its plans are in `archive/2d/`. The `2d-concept` branch
also keeps the full old state. Use the old files for ideas only. Do not use
their code or their rules.

## Start of every session

1. Read `plan/QUEUE.md` (for the bear, `plan/BEAR-QUEUE.md`). "Run S-NNN"
   means that row. Its full text is in `plan/rows.md`.
2. Use the skill of the session type (the list below). Mikey starts it
   with `/<type>`. For "Run S-NNN", read the skill of the table that has
   the row (for a Builder row, `.claude/skills/build/worker.md`).
3. Read `plan/tech.md`. Then read the spec that the row names (now,
   `plan/demo-1.md`).
4. Do not edit `plan/MIKEY.md`. It is Mikey's file.

## The most important rules

- **Rust first.** Put the game logic in Rust (`rust/`). Scenes (`.tscn`) and
  shaders (`.gdshader`) are permitted. Use GDScript only for a short test,
  and delete it in the same session.
- **Tuning values.** Make each tuning value an `#[export]` field with a good
  default. Mikey does not tune values himself (R10). He plays the build from
  GitHub and describes what he feels. Claude sessions then change the
  defaults.
- **Scale.** 1 Godot unit is 1 metre. Y is up. The teddy bear is 0.40 m
  tall. All other objects have their real-world size.
- **Speed target.** 60 frames per second (fps) at 1080p on a laptop with
  integrated graphics. Use the Mobile renderer. The detail budget is about
  that of a PS1 game upscaled to 1080p (R15). It is a budget, not a visual
  style. Only Mikey's laptops give valid speed results.
- **Seeds.** The same seed must always make the same world. Do not use a
  random source without a seed in generation.
- **Mikey decides.** If the plans do not answer a design question, build
  the simplest version. Add it to `game/assumed.md`
  and ask Mikey. Only Mikey makes decisions. When he agrees to one, write
  it in `plan/decisions.md` with his name and the date.
- **One job per agenda row.** Write ideas for later in `plan/inbox.md`, one
  line for each idea.
- **Mark guesses.** If you did not check a statement about an engine, a
  crate or speed, add `[unverified]` after it. `/verify` checks the marks.
- **Make and use tools and skills** (R29). `tools/README.md` lists the
  tools. Look there first. Make a tool when you do a check the second
  time, and a skill when you do a procedure the second time.
- **Research goes in the wiki** (R26): `nowmichaelclark/hub`, folder
  `wiki/Broken Friends/`. Follow the hub's `CLAUDE.md`. Keep in the repo only
  the result that a spec needs, with a link.
- **Ask before you delete or move a file.**

## How Claude talks to Mikey

These rules are the same in Ballad Falls (`AGENTS.md`) and Bent Fables,
so that the projects feel like one workflow.

- **Ask Mikey only about feel and taste** (R22). Do not ask him
  technical questions. Read the playtest report
  (`plan/diagnostics.md`). If the data you need is not in it, add a
  probe or a test to the recorder, and add an agenda row for the next
  playtest.
- **Report facts that you checked.** Say what you ran, read or
  measured, and what it showed. If you did not check a statement,
  mark it `[unverified]`.
- **A behavior that agrees with the spec or a decision is not a weak
  spot.** If you think that the spec or the decision is wrong, ask
  Mikey about it as a taste question.
- **If you cannot tell if a behavior is intended, say so.** Name the
  spec or the decision that does not answer it.

## Writing style

Write prose about 80% of the way to Simplified Technical English (ASD-STE100).
Use short sentences (25 words at most, 20 in a step), the active voice and simple
words. The rules and a scanner are in the `/plain-style` skill.

## Skills (`.claude/skills/`)

Session types. Mikey starts each one. The model and effort are in the skill.

- `/cycle`: pick the next session from `plan/QUEUE.md`. `/cycle start` (or
  "continue the queue") keeps two or three running. It holds the cycle, the
  play gate and the rules of every session.
- `/build`: build one wave of feature rows, or the rows that you name.
- `/fix`: find, show and fix bugs, and add the check that finds the next one.
- `/tune`: turn Mikey's play into new defaults (the old Feel session).
- `/hygiene`: clean the docs, tests, tools and plan files.
- `/research`: write wiki articles and research for a spec.
- `/birdseye`: look at the whole project, red-team the plan, write the agenda.
- `/speed`: measure frame time on the Intel GPU and cut it.

Helpers. A session can use these on its own.

- `/finish`: the end of every agenda row (checks, `QUEUE.md`, commit, push).
- `/plain-style`: the writing style, and a scanner for `.md` files.
- `/verify`: check `[unverified]` claims against primary sources.

Mikey's own steps for a play are in `plan/sessions/play.md`.
