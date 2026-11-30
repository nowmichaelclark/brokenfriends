# Lab mode: test an idea with an experiment

Mikey starts it with `/research lab`, or `/research lab <idea>`, for example
`/research lab cheaper cave light with a baked probe grid`. The idea can
come from a scout line in `plan/inbox.md`, from Mikey, or from you. Scout
mode reads. Lab mode builds a small prototype and measures it. It finds out
if an idea beats what the game does now, on our data and our budget.

If Mikey gives no idea, take the first ready Research row whose name starts
with "Lab:". If there is none, take the best untested "Scout" line in
`plan/inbox.md`, and say which one you took. If there is none, say so and
propose `/research scout`.

## Steps

1. **Write the hypothesis** in one sentence: what changes, and which number
   should get better (frame time, a count from the world audit, a look in a
   preview image, build time). Name what would prove it wrong.
2. **Measure the baseline.** Read the part's file in `game/systems/` and its
   code. Measure how the game does it now with the tool that fits
   (`tools/README.md`): the benchmark scene, preview images, the world
   audit, the zone fingerprint, a `cargo test` or a small Rust bench. Write
   down the command, the seed and the numbers.
3. **Build the prototype on a lab branch.** Make a worktree on a new branch
   `lab/<short-name>` from `main`. Keep the prototype small: the least code
   that tests the idea. Do not clean it up. It never merges.
4. **Measure the prototype** with the same command, seeds and settings as
   the baseline. Run each speed measure three times, and give the spread.
   Speed results are valid only on Mikey's laptop with the Intel GPU
   (`--gpu-index 0`). In a cloud session, measure what you can (world
   generation, tests, preview images). Say what you could not measure.
5. **Decide.** The idea wins, loses, or needs more. A loss is a good
   result too. Say why in one paragraph, with the numbers.
6. **Record the result in the wiki**, win or lose, so nobody tries it twice.
   Write a project article `wiki/Broken Friends/Experiments/<Title>.md` with
   `~/dev/hub/.claude/skills/write-article/SKILL.md`. Give the hypothesis,
   the method, the commands, the numbers, the decision and the branch name.
   List it on the page `wiki/Broken Friends/Experiments.md`. If that page does
   not exist, make it, and link it from `Broken Friends.md`.
7. **If it wins**, add one line to `plan/inbox.md`:
   `- Lab YYYY-MM-DD: <idea> won (<numbers>). Branch lab/<name>, wiki
   "Experiments/<Title>". Needs a Build row.` `/birdseye` makes the row, and
   a Build session writes it properly. If the idea came from a scout line,
   change that line to point to the result.
8. Push the lab branch, so that the result can be read again. Then remove
   its worktree (`git worktree remove <path>`). Keep the branch.
9. Follow "End" in `/cycle`.

## Rules

- Change no code on `main`. The prototype lives only on its lab branch.
- One idea per session. If you find a second idea, write a scout line.
- Compare like with like: the same seeds, settings, build type and machine.
- Do not claim that an idea is new to the world. Say "new to us", and name
  what you read that is close to it.
