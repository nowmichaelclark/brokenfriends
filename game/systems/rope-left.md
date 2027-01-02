# The rope that stays behind

Mikey, 2027-01-01: "can there also be the option that the rope + stake stays
somewhere and the bear can walk away from it?" and "yes. just one rope". The
rules for the player are in `plan/rope.md`, "Leave it behind".

| File (`rust/game/src/`) | Has |
|---|---|
| `rope_left.rs` | The rope in the world, plain Rust with tests: it falls, lies, hangs, and the bear takes it. |
| `bear/rope_glue/left.rs` | The buttons, the edge, the times and the hint. |
| `knot_pose.rs` | The paws (or the mouth) at the knot. |
| `button_hint.rs` | `BfButtonHint`: the sign with the button, for the limbs and for the rope. |

- **State:** `Planted::left` is `Some`. With `on_bear` off, the rope lies in the
  world. With `on_bear` on, the bear holds it only with its paws, and `LeftRope` is the
  part below them (`RopeShow::tail`).
- **The fall** uses `rope_cord.rs` with 90 points and a free end, at most 7 s. Then the
  rope is only a line of places, with no rays and no new mesh. So nothing happens to
  it when its rock is not loaded. It stops at once when the bear is 25 m away.
- **Near an edge** (`find_edge`, up to 1 m), the loops go over it.
- **Taking it:** `hold_at` finds the first place from the spike on in reach. `take` goes
  along the rope from the spike, so the line of the rules gets its bends at the edges.
- **The trigger** sees `Spike::Away` and throws nothing.
- **The rope comes home** after a restart, or after the throw button for 1 s.
- **Events:** `rope_left`, `rope_left:over_edge`, `rope_tied`, `rope_steps_off`,
  `rope_called`. A rope in the paws has the events of `rope.md` too.
- **Numbers** are first guesses: 0.7 s for the knot, 0.9 m of reach, 1 s to call it.
- **Check:** the cases `left_*` of `tools/bear-course.sh`, and on a real cliff:
  `tools/rope-film.sh check --seed 1 --nth 3 --place cliff --script "walk
  1.7;stand 0.4;plant 0.5!rope_plant;stand .3;down 3!rope_lowered;down
  10!rope_land;stand 1;lb 1!rope_left;stand 3;walk 2;stand .5;to_rope 3;up
  3!rope_take;up 20!rope_steps_off"`.
