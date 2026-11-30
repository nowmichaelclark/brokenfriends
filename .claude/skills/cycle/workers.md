# Workers

A session can start workers with the Agent tool. Only `/build`, `/fix`,
`/tune` and `/hygiene` use them. Read this file before you start one.

- Start one worker for each agenda row. Give it the row number, the model
  of the row, and the rules of CLAUDE.md. Tell it to read
  `.claude/skills/build/worker.md`, and to reply with a short summary and
  **Weak spots**.
- Give each worker its own git worktree under `~/dev/bf-wt/`. Copy
  `tools/.cache` and `game/addons/terrain_3d` into it (`cp -a
  --reflink=auto`), then run Godot once with `--import`, or the look tour
  loads no game classes. Give each worker a range of row numbers for its
  new rows. A worker that adds a row also raises "Next number" in
  `QUEUE.md`, or `check-plan.py` fails.
- **Two workers at most** run at the same time (Mikey, 2026-11-15).
- **No overlap.** Before you start two workers, write down the systems and
  the files that each row changes. If they share one, run the rows one
  after the other. Each worker changes only its own row in `QUEUE.md` and
  `rows.md`. The session merges the rest. Shared files (`QUEUE.md`,
  `tools/README.md`) still conflict: resolve them in the worktree, run
  `tools/check-docs.py`, then fast-forward `main`.
- **Disk:** each worktree builds its own `rust/target/` (3 to 4 GB). When a
  worker ends, remove its worktree (`git worktree remove`). Ask Mikey
  before you remove a worktree that has changes that are not pushed.
- A worker does not measure GPU time. The `/speed` session does.
- If Mikey's usage limit stops a worker, a `SendMessage` to the agent
  resumes it. Use Sonnet 5.5, high, for an Opus row when the limit is low.
  Fable 5.2 is not available after 2026-11-16.
- Tell each worker the rules of the toolbox (`tools/README.md`, R29).
