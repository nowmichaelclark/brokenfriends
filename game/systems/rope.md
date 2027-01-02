# The rope with a spike

The spec is `plan/rope.md`. Tuning values: the node `Rope` (`BfRope`) in
`main.tscn`, group `bf_rope`.

**Assumed, for Mikey to sign:** a thrown spike as well as a planted one, 15 m
of rope, and 8 s for a full rest on the rope. All other numbers and the
materials are guesses.

| File (`rust/game/src/`) | Has |
|---|---|
| `rope.rs` | The rules, plain Rust with tests: throw, hold, bends, swing, catch, top. |
| `bear/rope_glue.rs` | The buttons, the rays, the moves of the body, the events. |
| `rope_look.rs` | `BfRope`: tuning values, the drawn rope, spike and sign. |
| `rope_sign.rs` | The sign of the aim: in reach or too far, its place on the screen and its two rings. |
| `rope_trigger.rs` | The right trigger: a press throws, letting go yanks (switch `release`: the next press yanks). |
| `rope_best.rs` | The best place for a throw with no aim: points for 60 lines around the bear. |
| `worn_rope.rs` | The rope on the body: three loops and the spike, from `BfBearModel::skin`. |
| `rope_left.rs` | The rope that the bear leaves somewhere: `rope-left.md`. |
| `rope_lie.rs` | How the drawn rope lies on rock and ground. |
| `rope_pose.rs` | The pose on the rope, over the pose of `anim.rs`: paws, pump, look, and the stretch and tuck after a leap. |
| `rope_throw.rs` | The times of a real throw and yank, in three styles (`Style`), the swing of the spike and the arc of its flight. |
| `rope_cord.rs` | The drawn rope with weight, from the throw until the spike is back: a line of 26 points. Only the look. |
| `rope_wall.rs` | The rappel: legs on the wall, steps, bounds, and the way over an edge. |
| `bear_options.rs` | The switches of the bear, for the dev menu, the tape and `--bf-bear=`. |
| `throw_pose.rs` | The pose of the throw, the yank and the catch, over the pose on the rope. |
| `rope.gdshader` | Strands, metal, the swing of the loops, how many loops show. |
| `rope_film.rs` | The scripted check and film (`tools/rope-film.sh`). |

- **One distance, no chain.** The body hangs on its last bend. The height of
  the swing sets its speed. A bend comes where the line meets rock.
- **States:** `Coiled`, `Flying`, `Planted` (`hanging` or not, `on_bear` or
  not), `Returning`. The bear hangs in `Mode::Walk` with `hangs_on_rope()`.
- **A real throw** (`real_throw`, on by default; off: the spike goes and
  comes at once): wind-up, flight, yank, way back, catch. A press before the
  catch counts for `keep_press_seconds`, and no press makes a step shorter.
  The bear falls in this time, so the rope gives `spare_rope_m` more for the
  catch and pulls it in again. Farther away, or with no rock there, the
  throw misses (`rope_miss`), and the bear waits for its spike.
- **Styles:** switch `throw` (0 fast, 1 like a rope, 2 like a heavy rope). 0 has
  the exported values of `BfRope`. The other two have theirs in `ThrowParams::of`.
- **Switches** (dev menu, page "Bear and rope"; `tools/bear-course.sh --bear
  throw:2,rappel:0`): `throw`, `give`, `slip`, `rappel`, `hurry`, `edge`,
  `lift`, `low_jump` are on. `camera` (`rope_view.rs`), `heave` and
  `feet_first` are off. `release` is 0 (yanks). The tape of a playtest records a change.
- **Near the ground** a throw from a jump winds up only as long as the bear is
  in the air (`time_to_land`, `quick`), so the spike leaves the paw in time.
- **Around an edge:** `Path::around` goes up before over it, or out before down.
  `rope_past_head` bends the drawn rope around the head.
- **Give and slip:** `Line::relax` is a damped spring on the length (`stiffness`,
  `stretch_damping`). `Line::slip` moves close bends together along the edge
  (`bend_friction`).
- **Rappel:** `WallFeet::step` gives the push of the legs. `hang` adds it to the
  swing. `find_wall` looks for the rock with 1 to 5 rays each step.
  `RopeMove::rappels` puts one paw at the hip. `go_over_edge` uses the way of a
  mantle, backwards.
- **Hooks in `bear.rs`:** `rope_buttons` before the mode, `hang` in place of
  `walk`, `rope_after` after the mode, `rope_tether` before a move. The air
  after a swing is the normal air of `flow.rs`.
- **Easy to see:** the drawn rope is never thinner than `least_width` of its
  distance to the camera. A wide rope is lighter, with a dark edge.
- **Cost** (debug build, cloud computer): 0.14 ms for each step on the rope
  and 0.14 ms for each frame that draws it.
- **A hit hurts,** by the ladder of `knock.rs`: a bonk (the bear recoils and
  holds on), a slam or a wreck (the rope holds the ragdoll). If the player
  pushes the stick to the wall, the feet take up to `wall_speed` (12 m/s).
  With `flow_fails` off, `slack_speed` (8 m/s) starts a tumble. A jerk of the
  rope over the `damage_speed` of the seams tears at the arms that hold it
  (`rope_jerk`), but never in the same step as a slam.
- **A fast catch costs.** Over `soft_catch_speed` (5 m/s), the rope turns a
  part of the fall into a swing and takes stamina (`rope_fast_catch`). At
  `grip_speed` (17 m/s) the rope pulls out of the paws, and the bear falls on
  with half of its speed (`rope_lost`).
- **A roof** right over the bear stops the pull up the rope.
- **Rest:** `rope_rest` is a bear that lets go of a wall near its spike.
  `rest_until` says when it takes the wall again. `strain` counts the pull at
  the end of the rope, also in leaps out of the water (`rope_pulled_out`).
  Such a leap does not start a hang.
- **A tall climb:** `replant_far_m` (2 m; 0 is off): from there on, a press on
  the rock takes the spike along (`left_behind`, `rope_replant`).
  `rope_far_below` is the orange ring of a tired climber (`far_below`).
- **Panting:** `pants_until_part` (0.5; 0 is off), `needs_breath`, events
  `rope_pants` and `rope_rested`, `RopeMove::pants` for the pose. `used_up` is
  a push up that already took the bear off its rope.
- **Paws and rock:** `RopePose::holds` and `keep_out` stop a paw where the way
  from the body to its hold meets rock (up to 4 rays each step).
- **Worn:** one mesh of about 2,500 triangles and one draw call, made once.
  It is a child of the body part. The ragdoll gets a copy.
- **The sign** is looked up each 0.1 s in the air (at most 0.5 ms, 0.2 to 0.3 ms
  on average) and in each step of an aim. `Flight` is the way of the bear until
  the spike is there. `rope_too_far` and `rope_too_fast` are throws that the
  sign warned of. `sign_says` gives what the ring says, also in the debug text.
- **Events:** `rope_plant`, `rope_wind`, `rope_throw:Xm`, `rope_miss`,
   `rope_no_target`, `rope_no_place`,
  `rope_no_hold`, `rope_catch`, `rope_take`, `rope_land`, `rope_top`,
  `rope_kick`, `rope_leap`, `rope_let_go`, `rope_pull_back`, `rope_home`,
  `rope_yank`, `rope_over_edge`, `rope_lowered`, `rope_bound`,
  `rope_bound_lands`, `rope_loose`, `rope_from_tumble`, `tired:rope`, `tumble:rope_wall`, `bonk:rope`, `slam:rope`,
  `wreck:rope`.
- **Replays** have the rope buttons (`r`, `u`, `d` on the tape).
- **Check:** `tools/rope-film.sh check --seed 1 --place 52.0,363.9,68.0
  --heading -45 --script "jog 0.8;jog+leap 0.3;jog+plant 1!rope_take;up 12!rope_top"`.
