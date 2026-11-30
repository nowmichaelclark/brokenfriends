# The look review (S-216)

A helper of `/fix`. Use it after each look tour. It finds faults in the
pictures that no number finds. It has two parts.

## Part 1: what changed

Run `tools/look-review.sh TOUR --ref release` (or `--ref DIR` for an older
tour). It lists the views that changed since the pictures that Mikey
approved, and makes `TOUR/review/diff/<seed>-<kind>.jpg`. If the release has
no `look-reference.zip` yet, skip this part and say so.

## Part 2: the readers

Start 4 subagents at the same time (Sonnet or Opus, medium), one for each
group of `plan/looks.md`: water, caves, obstacles, the rest. Give each one
the prompt below with its group. Do not give them a bug in Mikey's words,
the captions (`<kind>.txt`) or the history of a bug. The test of the review
is that it finds a fault without help.

Prompt (fill GROUP, KINDS and TOUR):

> You review pictures of a 3D game. Read the section "All kinds" and the
> section "GROUP" of `plan/looks.md` in the repo. Then read each picture:
> for each kind in KINDS and each seed folder in TOUR, read
> `TOUR/<seed>/<kind>.png`, and for a kind that moves or flickers, read the
> burst frames `TOUR/<seed>/<kind>-burst/0.jpg` and `4.jpg`. The
> brightness of each view is in `TOUR/report.md`. For each fault, write one
> line: the picture path, where in the picture (left, top, centre...), the
> fault in the words of `looks.md`, and "sure" or "maybe". Then write one
> line for each picture with no fault. Read no other file: not the code,
> not the plan, not the captions. Do not guess the cause. A thing that is
> only ugly is not a fault: write it under "Taste", with the path.

## After the readers

1. Read each "sure" fault picture yourself. Remove a fault that you cannot
   see.
2. Join the same fault on more seeds into one line.
3. For each fault: fix it (`/fix`, "Steps for each bug"), or add a row,
   or write it in `plan/inbox.md`. Taste lines go to Mikey as a question.
4. Write in the commit message the number of faults, and the kinds that
   the readers named "no fault".

## Limits

- A still picture does not show a fault that the follow camera makes
  while it moves (for example a camera in the ground). The camera probes
  (S-213) and the autoplay (S-237) find those.
- Most kinds have one view, from one side. Shores, the cave mouth and the
  tall fall have a second view (S-245, S-246).
- A reader can miss a small fault, or name a normal thing as a fault.
