---
name: finish
description: Use at the end of every agenda row, before the final summary. Runs the checks, updates STATE.md and rows.md, makes the commit, pushes to main and checks the GitHub build. Ends with Weak spots.
---

# Finish: the end of every agenda row

1. Run `tools/check.sh`. It checks the plan files (`tools/check-plan.py`)
   and the doc sizes (`tools/check-docs.py`). It runs `cargo fmt`, `clippy`
   and `test`, and builds the library. It installs Godot 4.7.1 (into
   `tools/.cache/`) and Terrain3D if they are missing, and loads the game
   headless. Fix the problems that it shows. During the work,
   `tools/check.sh --quick` runs only the plan, doc and Rust checks.
2. If the session cannot run Godot (for example, a permission prompt), do
   not look for another way. Say so in the summary. Then wait for the GitHub
   game build (step 6), which loads the game headless too.
3. Update `plan/STATE.md` and `plan/rows.md`. Delete your row in both.
   Change the rows that your row unblocks to **ready**. Add new rows for
   follow-up work at the bottom. Give each new row a model and an effort
   level.
4. Make one commit for each agenda row: `<Session type>: <what changed>`.
5. Push to `main`: `git pull --rebase origin main`, then `git push origin
   HEAD:main`. If a different session changed the same rows, keep the rows
   of both sessions. Then give your new rows new numbers.
6. If the push changes `rust/`, `game/` or `tools/`, GitHub builds the game
   (`.github/workflows/game-build.yml`). If you can, check that this build
   passes. If it fails, fix it before you stop.
7. At the end of your summary, write **Weak spots**: the real problems that
   you found, or "none". Do not write a fixed number. A count makes a
   session find problems that are not there.

If a session does more than one agenda row, do all of these steps at the
end of each row. Do them before you start the next row.

Write the summary in the plain style (`/plain-style`).
