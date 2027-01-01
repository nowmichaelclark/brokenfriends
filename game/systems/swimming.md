# Swimming and diving

This file is part of what the build is now (`game/README.md`). It tells how the bear moves in water, and how the view under water works. Read it when your row touches this part.

The rules are plain Rust with unit tests (`rust/game/src/swim.rs`). The glue (`bear/swim_glue.rs`) reads the water at the feet (`Terrain.water_at`) and moves the body. Each value is an `#[export]` on `Bear`, and on `BearModel` for the look of the strokes. The water itself is in `water.md`.

## The controls in water

| Do | Keyboard | Gamepad |
|---|---|---|
| Swim | W, A, S, D | left stick |
| Dive and go down | hold C | hold B |
| Come up | hold Space | hold A |
| Swim faster (uses stamina) | hold Shift | hold the right shoulder button |

## At the surface (S-163)

- **States** by the depth at the feet. *Shallow* (below 0.15 m) walks at full speed. *Wade* (0.15 to 0.25 m) walks at 60% and splashes. *Swim* floats from 0.25 m and ends below 0.22 m. A bear that falls in starts to swim when its feet are half way down to the float line. Thick water slows the walk by half of its viscosity.
- **Float line.** A spring (`float_spring`, `float_damping`) holds the feet 0.18 m below the surface. A soaked bear floats 0.08 m lower (the average wet value of the parts). The line is divided by the density of the body, so mud and tar hold the bear higher. Thick water damps the bob more. Jump makes a floating bear leap 0.3 m out of the water, onto a low edge or into a wall. It uses 4% of the stamina.
- **Speed.** The top speed is 0.8 m/s, or 1.3 m/s with jog. It falls to 25% at viscosity 1. Each arm gives 25% of the speed and each leg 12.5% (`swim_arm_share`, `swim_leg_share`), and a bear with no limbs wriggles at the rest. The acceleration falls with the viscosity (down to 30%). A bear that comes in faster than that glides: a dive from a run keeps more than half of its speed for 1 s, and the stick turns it (`glide_fade`, `glide_fade_under`, `glide_turn_degrees`). The drag of a gliding bear rises (1.5 /s in clear water, 6.5 /s at viscosity 1).
- **Stamina.** A jog in water uses stamina as on land (20 s). In water thicker than 0.5, each paddle uses stamina too (40 s at viscosity 1). A bear with no stamina floats and paddles at 0.3 m/s. It does not sink and it does not drown. A floating bear that spends nothing fills the stamina in 12 s, and it can jog again at 30%.
- **Current.** The speed in the water plus the flow of the river at the bear is the speed of the bear. A bear that does not paddle goes with the flow. Against a stream, the paws of a bear within 0.38 m of a bank or the ground hold on to the rock and take away 85% of the current (`stream_hold`).
- **Bank exit.** A swimming bear that pushes at a wall casts 2 rays. It pulls up in 0.35 s onto a bank less than 0.30 m above the water that is flat enough to walk on. Thick water takes up to 3 times longer. A higher or steeper bank is climbed from the water (the normal grab).

## Under water (S-170)

- **Dive.** The dive button works in water at least 0.6 m deep (`dive_min_depth_m`). The bear goes down at 0.9 m/s, up at 1.1 m/s, and along at 0.95 m/s (1.6 m/s with jog). Thick water slows each of these, as at the surface.
- **No button.** A bear that swims along keeps its depth. A bear that does nothing drifts up at 0.15 m/s. There is no breath and no harm from depth.
- **The bed.** The capsule turns with the body, so a bear that lies along its way fits above the bed and in a low gap. It keeps clear of the ground.
- **Walls.** A bear under water swims along a wall and does not grab it.
- **Events.** `dive_start` and `dive_end`. The debug overlay shows `dive N m`.

## The strokes (`anim_swim.rs`)

The bear still has no skeleton: code turns each stiff limb at its joint.

- **Dog paddle** at the surface: the arms and the legs move in diagonal pairs. It makes 0.8 strokes each second in place, 1.9 on the way and 2.8 in a jog.
- **Frog stroke** under water: all limbs pull at the same time, then the bear glides. The body tilts toward the way it goes, down to 64 degrees.
- **Missing limbs.** Only the limbs that are there move. A bear with one arm turns a little with each pull (look only: the way does not change). A bear with no limbs wriggles.
- The strokes use the springs of `anim.rs`, so the ears and the head trail in the water. The settings are the `swim_*` exports of `BearModel`.

## Tumbles and lost limbs in water

- **Tumble.** Each part of the ragdoll gets lift and drag by how much of it is in the water (`part_push`). After 1.4 s in the water (`tumble_float_seconds`) the bear swims.
- **Lost limbs** float. A limb that is at rest for 2 s on the water freezes there. The bear puts it back on while it floats on its back (`sewing.md`).

## Wet fur, drops, bubbles and rings

- **Wet fur** (`wetness.rs`). A part is wet while its centre is below the surface (0.03 m margin). It gets fully wet in 0.3 s. It dries in 60 s in the sun and 180 s in a cave (`dry_seconds`, `cave_dry_factor`).
- **Drops** at the surface (`splash_amount`), at most 8 **bubbles** from the bear under water (`bubble_amount`) and at most 5 **rings** on the water (`ring_amount`). Set one to 0 to turn it off.

## The view under water (`under_water.rs`, `under_water.gdshader`)

- **`BfUnderWater`** draws one quad over the picture, only while the camera is in water. It reads the depth of the scene. The clear distance and the colour come from the look of that lake (`Terrain.water_look_at`), so silt is murky and a clear lake is clear. The bear always stays visible (`clear_m`, `see_least_m`), and the water is never fully black (`dimmest`).
- It shows the surface from below: a bright round window over the eye and a dark mirror around it. It also shows light on the bed, weak shafts of light, and motes. In a cave there is no sunlight on the bed.
- **The camera** follows the bear down when its middle is 0.32 m below the surface, and sooner in muddy water. This takes 0.35 s, so the camera is not half in the water for long. Under water it stays 0.14 m below the surface, above the bed and inside the cave (`follow_camera.rs`).
- **Cost.** One quad with 1 depth read and at most 9 texture reads for each pixel, only under water. Not measured on a GPU. `show_view` on the `UnderWater` node turns it off.

## Checks

- **Swim check** (`check-tools.md`): float, paddle, get out, dry, tumble, dive. Exit 1 on a fault.
- **Swim film** (`tools/swim-film.sh`): a clip of any place through the real controls and the real camera. The steps are in the head of `rust/game/src/swim_film.rs`.
- **Test input.** `set_test_input(wish, jog)` replaces the keys with a fixed push, and `set_test_dive(-1, 0 or 1)` holds the dive or the jump button. `clear_test_input()` ends both.
