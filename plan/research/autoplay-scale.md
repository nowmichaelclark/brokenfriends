# Autoplay at scale: a plan for a rented machine

Status: plan only, 2026-12-13. Nothing is rented. Mikey decides if and
when. The tool today is `tools/bot-run.sh` (`tools/README.md`).

## What runs now (measured in a cloud container)

The numbers come from one run of `tools/bot-run.sh` on 2026-12-13. It
ran in a Linux cloud container with 4 CPU cores, 16 GB of memory and no GPU.

- **Wander, 16 seeds, 8 minutes of game time each, 4 at a time:** 238 s
  of real time for 128 minutes of game time.
- **One process:** 8 minutes of game time took 36 to 46 s of real time.
  About 13 to 19 s of that is the zone generation.
- **Memory:** four processes used about 1.2 GB together.
- **Setup:** Godot 4.7.1, Rust 1.97.0 and Terrain3D v1.1.0, as in
  `tools/check.sh`. The first full check took about 7 minutes.

A headless run draws no picture. It needs CPU time only. Thus the first
step to scale needs many CPU cores, not a GPU.

## Step 1: many headless runs on CPU cores

- **What:** one Godot process for each seed, as `bot-run.sh --jobs N`
  does now. Use N about equal to the number of cores. Each process uses
  more than one thread [unverified: the best N on a large machine].
- **Where:** a rented Linux machine with many cores, or more GitHub
  runners in a matrix (one job for each group of seeds). The matrix
  needs no new account.
- **Size:** with the numbers above, 1000 seeds of 8 minutes each take
  about 1000 × 40 s / N. With N = 32, that is about 21 minutes
  [unverified: it assumes that the time grows in a straight line].
- **Output:** one report for each seed. `bot-run.sh` joins them into
  one file. For many seeds, add a short summary that sorts the seeds by
  the number of finds, and keeps only the worst places.
- **Cost:** CPU machines cost less than GPU machines [unverified: the
  prices of the hosts were not checked].

## Step 2: GPU runs for the picture and the speed

Only a run with a GPU shows the picture (the look tour, the look
review) and gives frame times. The speed target is Mikey's laptop with
integrated graphics (CLAUDE.md). A rented GPU is not that laptop, so its
frame times are not valid speed results.

- **Use:** many look tours on many seeds, so that the look review
  finds picture faults on more places.
- **How:** Godot with a real display driver and the Vulkan renderer.
  A virtual display (for example, Xvfb) can hold the window [unverified:
  Godot 4.7 with Xvfb and an NVIDIA driver on a rented host].
- **Not for:** speed numbers.

## Step 3: a bot that learns

The wander bot uses seeded random input. A bot that learns can look for
the places that break the game. The EA SEED paper
(`research/autoplay.md`) used a reward for coverage, to find places
where a player gets stuck.

- **Reward:** new ground, that is, map cells that the bear did not
  visit. Also the finds of the checks: stuck, no progress, a fall
  through the ground, NaN and a speed spike.
- **Observation:** the bear state, its position, the heights near it
  and the obstacles near it. The data is already in the recorder state.
- **Actions:** the same virtual pad as now (`Pad` in
  `playtest/autoplay.rs`). Thus the bot still tests the real controls.
- **Link to the trainer:** a small socket server in Rust in the game,
  and a Python trainer outside. Godot RL Agents (MIT) does this for
  Godot 4, with Stable Baselines3, Sample Factory, CleanRL and Ray RLlib
  (https://github.com/edbeeching/godot_rl_agents). Use it for ideas
  only: "Rust first" keeps the game side in Rust [unverified: its
  protocol and how it runs many headless copies].
- **Hardware:** the game runs on CPU cores (step 1). The GPU trains the
  model. A small model can train on a CPU too [unverified].
- **Same seed, same run:** with `--fixed-fps 60`, a seed and the same
  input, a run must give the same result. A learning bot needs this to
  replay a find. Check it before step 3 [unverified: Jolt and the
  threads of Godot can make small differences].

## Risks

- A find of a bot is not always a bug. The report gives the place, the
  task and the state of the bear, so that a Fix session can look.
- Long runs make long reports. Keep the worst places only.
- A rented machine costs money each hour. Stop it after each run.
