---
name: finish
description: Use at the end of every agenda row, before the final summary. Runs the checks, updates QUEUE.md and rows.md, makes the commit, pushes to main and checks the GitHub build. Ends with Weak spots.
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
3. Update `plan/QUEUE.md` and `plan/rows.md`. Delete your row in both.
   Change the rows that your row unblocks to **ready**. Add new rows for
   follow-up work at the bottom. Give each new row a model and an effort
   level.
4. Make one commit for each agenda row: `<Session type>: <what changed>`.
5. Push to `main`: `git pull --rebase origin main`, then `git push origin
   HEAD:main`. If a different session changed the same rows, keep the rows
   of both sessions. Then give your new rows new numbers.
6. If the push changes `rust/`, `game/` or `tools/`, GitHub builds the game
   (`.github/workflows/game-build.yml`). CI runs on every push. Check that
   both pass. If one fails, fix it before you stop.
   **Do not wait for a check that does not apply** (Mikey, 2026-11-30 and
   2026-12-01). A push that changes only docs (`*.md`, `plan/`) waits only
   for the `docs` job. Sometimes CI was green on an earlier commit of the
   row, and each commit since then changes only docs. Or the commits change
   only files that no pending run covers. Then stop waiting. A run covers a file when its workflow's
   `paths` list matches it, or the workflow has no `paths` list. Do not ask
   Mikey. Say why in the summary. A change to `rust/`, `game/`, `tools/` or
   the workflows still waits for its runs.
   **Re-run a red run once at most.** First read its log and name the
   cause: a network or runner fault (for example, a download failed). Say
   the cause in the summary. Never re-run the same failure twice. A
   failure with no named cause is a bug: find it and fix it.
   **Wait for CI in the background.** Start `tools/wait-ci.sh` as a
   background command (Bash with `run_in_background`) right after the push.
   It waits for the runs of your commit, and the session wakes when they
   end. Do not end your turn while a run still goes. A session that ends
   its turn with nothing running in the background does not wake again.
   Do not write your own wait loop on `pgrep -f` (`/cycle`, "Rules of
   every session").
7. At the end of your summary, write **Weak spots**: the real problems that
   you found, or "none". Do not write a fixed number. A count makes a
   session find problems that are not there.

If a session does more than one agenda row, do all of these steps at the
end of each row. Do them before you start the next row.

Write the summary in the plain style (`/plain-style`).
