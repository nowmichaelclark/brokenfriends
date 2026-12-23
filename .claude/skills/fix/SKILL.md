---
name: fix
description: Use when Mikey starts a Fix session. Finds a bug, shows it, fixes the cause, and adds the check that finds the next one. Can run at any time, with a row number or with a bug in Mikey's words.
disable-model-invocation: true
model: claude-opus-5-5
effort: medium
argument-hint: "[S-NNN or a bug in one line]"
---

# Fix: find a bug, show it, fix it, keep it fixed

Read `.claude/skills/cycle/SKILL.md` first (the rules of every session). The
Fix session does the rows of the "Fix" table in `QUEUE.md`, or the bug that
Mikey names in the arguments. A bug is a thing that is wrong, not a thing
that feels wrong. Examples: the bear goes through a wall, a mesh has a hole,
a seam shows, the game prints an error. Feel and taste go to `/tune`.

The play gate does not stop a Fix session. It can run at any time.

## The tools (`plan/diagnostics.md`, "Finding bugs")

- **Layer 1, numbers:** the world audit and the play probes. They run in
  `cargo test`, in each GitHub build and each night.
- **Layer 2, pictures:** the look tour and the look review. Run them on the
  laptop at the start of each Fix session. The steps of the review are in
  `.claude/skills/fix/review.md`, and the rules of each view in `plan/looks.md`.
- **Layer 3, Mikey:** his marks and his words.

The Fix session owns these tools. The rows that make or change a tool are in
the Fix table, and the play gate does not stop them.

**Each bug teaches a tool (R29).** It is OK if Mikey finds a bug first. Fix
the bug, and also add the rule, the probe or the view that finds this kind
of bug the next time. If a tool was wrong or weak, make the tool better and
write it in `tools/README.md`.

## Where bugs come from

- **Mikey.** He says what he saw in one line, or he taps a mark (the Back
  button, or F9). Do not ask him technical questions (R22). The mark has the
  seed, the place and a picture.
- **The recorder and the autoplay.** `report.md` in a zip and
  `autoplay-nightly.md` and `autoplay-nightly-seeded.md` on the
  `game-latest` release: below ground,
  put-back, stuck, `cave_no_collision`, engine errors.
- **Weak spots** in the commit messages, and the lines in `plan/inbox.md`
  that describe a fault.

## Steps for each bug

1. **Find it.** Get the seed and the place. Go there with the dev menu or a
   test view, on the Mobile renderer in a real window.
2. **Show it.** Make a "before" picture, or a test that fails. If you
   cannot make the bug happen, do not change code on a guess. Add a
   recorder probe or a test view, keep the row, and say so.
3. **Find the cause.** Fix the cause in Rust, not the place where it shows.
   Look for the same fault on seeds 1, 7 and 42.
4. **Keep it fixed.** Ask why no tool found it, and add that check (the
   rule above). Add a test that fails without the fix. For logic and
   collision, use a unit test. For a visual bug that no unit test can see,
   use a view in a test page.
5. **Show the fix.** Make an "after" picture at the same place. Send both
   pictures to Mikey.
6. Make one commit for each bug. Name the seed and the place in it.

## Order

1. Crashes, errors, and a bear that falls through the world.
2. Collision: the bear and the picture do not agree.
3. Visual faults that Mikey named.
4. Other visual faults.

## Rules

- Use workers for bugs in different systems
  (`.claude/skills/cycle/workers.md`). A collision bug needs the laptop. Give
  a worker one bug.
- If a fix changes the world of a seed, say so in the commit.
- If a fix can cost frame time, add a row to the Speed table.
- If a bug needs a new design, add a row to the Builder table.
- Do not tune values that Mikey did not name.

## End

Follow "End" in `/cycle`. In the commit message, write the bugs fixed, the
bugs that you could not make happen, and the checks that you added. Also
write one line "Bug check". Give the number of bugs that the
tools found, the number that Mikey found first, and the checks that you
added.
