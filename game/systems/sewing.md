# Putting a limb back on

Mikey, 2027-01-01: a button for it, "a bit of an animation for each limb, but
also a different animation depending on if the bear is crawling, or hopping, only
has one arm to re-attach, etc." The rules are in `sew.rs`, the poses in
`sew_pose.rs`, the world in `bear/sew_glue.rs`, and the hint in `button_hint.rs`.
All numbers are first guesses.

- **The button:** LB on the gamepad, F on the keyboard. A hint over the limb says
  so ("LB  Put the left arm back on") when one is in reach: 0.45 m
  (`sew_distance_m`), 1.5 times that in water, or 1.1 m (`limb_hop_m`) if the
  bear sees it. A limb that still rolls away or dangles on its thread counts too.
- **The press** stops a bear that runs, for up to 0.8 s. Held, it goes on with
  the next limb. The first one is an arm for a bear without arms, then a leg for
  a bear without legs, then the nearest one.
- **It stops** when the player pushes the stick again, jumps, lets go or uses the
  rope, and when something pushes the bear or it tumbles. The limb falls down
  beside it, and a new press starts again. After the last stitch (82 % of the
  time) the limb is on, and the player can go at once.
- **Four parts:** the limb hops up to its seam, the bear fits it on, three
  stitches with a thread, and the bear tries it: a wave, or two kicks. On the
  ground and in water, the bear turns to the camera for it.

| Where | The limb | The bear still has | What it does | Time |
|---|---|---|---|---|
| ground | arm | an arm, two legs | stands, and the other paw sews | 2.3 s |
| ground | arm | an arm, one leg | the same, with a hop for each stitch | 2.3 s |
| ground | arm | an arm, no legs | rolls onto its back and holds the arm up | 3.0 s |
| ground | arm | only legs | sits, a foot lifts the arm, the mouth pulls the thread | 2.6 s |
| ground | arm | nothing | rolls over the shoulder from side to side | 2.9 s |
| ground | leg | two arms | sits, one paw holds the leg and one sews | 2.0 s |
| ground | leg | an arm, a leg | sits, and one paw does all | 2.3 s |
| ground | leg | an arm | rolls onto its back with the leg up | 3.0 s |
| ground | leg | a leg | sits, the other foot stamps it on, the mouth pulls | 2.6 s |
| ground | leg | nothing | rolls over the hip | 2.9 s |
| water | any | any | floats on its back, as an otter | 2.0 to 2.9 s |
| wall, rope | any | any | holds on, and the mouth sews; on a rope with two arms, one paw does a leg | 2.3 to 2.9 s |

- **The old way:** the switch "A limb goes back on by itself when the bear stands
  at it" (`sew_auto`, off) starts the same moves after 1 s (`sew_seconds`).
- **On a wall or a rope**, a limb that came off falls down, so there it is mostly
  a limb on its thread. A bear with one arm slides off a vertical wall.
- **Events:** `sew:<limb>:<way>`, `sew_stopped:<why>`, `limb_sewn:<limb>`.
- **See it:** `tools/bear-course.sh OUT --film --cases sew_`. Each way has a case.
- **Open:** the mouth does not open, and the thread is a straight line.
