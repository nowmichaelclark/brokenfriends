# The bear and the camera

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

- **`BfBear`** is the teddy bear, a `CharacterBody3D`, 0.40 m tall.
  Its collision shape is a capsule. It walks, jogs and
  jumps. The jump has coyote time and a jump buffer. When a new zone
  shows, the bear goes to the flattest place near the centre. If the
  bear is below the ground, the code puts it back on the ground.
- **Climbing** (`rust/game/src/climb.rs`, R11). The bear climbs each
  surface that is too steep to walk (more than 50 degrees).
  - **Start.** Push into the surface. On the ground, the climb starts
    after 0.15 s. In the air, it starts at once.
  - **Move.** "Into the wall" is up. "Away from the wall" is down.
    Left and right move to the side.
  - **Stop.** The climb stops on ground flatter than 45 degrees. At
    the edge of a ledge, the bear moves onto the top in 0.2 s.
  - **Hop up (R20).** Jump makes a hop 0.35 m up the wall in 0.25 s.
    One hop uses 4% of the stamina (a normal climb of 0.35 m uses
    about 1.7%). A new hop starts only after the last hop ends.
  - **Jump off.** Jump with the stick away from the wall pushes the
    bear away from the wall. For 0.4 s after that, the bear cannot
    grab a wall.
  - **Let go (R21).** The let-go button drops the bear. It gets a
    small push away from the wall.
  - **Jog (R20).** A jog on the ground uses stamina: 20 s from full to
    empty. The stamina does not come back during a jog. When it is
    gone, the bear is tired and walks until 30% is back. The amount of
    stamina did not change.
  - **Stamina.** A ring near the bear shows it (`BfStaminaRing`). The
    stamina goes down only while the bear moves or slides. A steep
    wall uses more. At zero, the bear lets go, and the ring is red
    until 30% is back. The stamina comes back on the ground in 3 s.
  - **Grip.** Each ground type has a grip from 0 to 1. Rust rock
    holds fully (1.0). Ash rock is slippery (0.45): the bear slides
    down slowly. Riverbed sand does not hold (0.1): the slide gets
    faster, and the bear falls off with its speed. An object can set
    its own grip with the metadata `bf_grip`.
  - **Cost.** A climb step uses 5 or 6 ray casts. A walk step uses 2
    ray casts at most, and only while the player pushes a direction.
    No physics body moves while the bear climbs.
- **Wading and swimming** (S-163, `rust/game/src/swim.rs`,
  `wetness.rs`, `bear/swim_glue.rs`). The rules are plain Rust with unit
  tests. The glue reads the water at the feet (`Terrain.water_at`) and
  moves the body. Each value is an `#[export]` on `Bear`.
  - **States** by the depth at the feet: *shallow* (below 0.15 m) walks
    at full speed, *wade* (0.15 to 0.25 m) walks at 60% and splashes, and
    *swim* floats from 0.25 m (it ends below 0.22 m). A bear that falls in
    starts to swim when its feet are half way down to the float line. Thick
    water slows the walk by half of its viscosity.
  - **Float line.** A spring (`float_spring`, `float_damping`) holds the
    feet 0.18 m below the surface. A soaked bear floats 0.08 m lower (the
    average wet value of the parts). The line is divided by the density of
    the body, so mud and tar hold the bear higher. Thick water damps the
    bob more. A floating bear cannot jump.
  - **Paddle.** The top speed is 0.8 m/s, or 1.3 m/s with jog. It falls to
    25% at viscosity 1, and the gait of the limbs scales it (fewer limbs
    are slower). The acceleration falls with the viscosity (down to 30%),
    and the drag of a gliding bear rises (1.5 /s in clear water, 6.5 /s at
    viscosity 1).
  - **Stamina.** A jog in water uses stamina as on land (20 s). In water
    thicker than 0.5, each paddle uses stamina too (40 s at viscosity 1).
    A bear with no stamina floats and paddles at 0.3 m/s. It does not sink
    and it does not drown. A floating bear that spends nothing fills the
    stamina in 12 s, and it can jog again at 30%.
  - **Current.** The speed in the water plus the flow of the river at the
    bear is the speed of the bear. A bear that does not paddle goes with
    the flow. A bear can paddle across or against a slow current.
  - **Bank exit.** A swimming bear that pushes at a wall casts 2 rays. If
    the top of the bank is less than 0.30 m above the water and flatter than
    the walk limit, it pulls up in 0.35 s (a mantle). Thick water takes up
    to 3 times longer. The events are `bank_exit:<rise>m` and
    `swim_end:bank`. A higher or steeper bank is climbed from the water
    (the normal grab). A bear that pushes at a bank for 3 s and does not get
    out gives `bank_stuck:#<body>`.
  - **Wet fur** (`wetness.rs`). Each part has its own wet value. A part is
    wet while its centre is below the surface (0.03 m margin). It gets
    fully wet in 0.3 s. It dries in 60 s in the sun and 180 s in a cave
    (`dry_seconds`, `cave_dry_factor`). The splash is one `CpuParticles3D`
    at the surface (`splash_amount`).
  - **Test input.** `set_test_input(wish, jog)` replaces the keys with a
    fixed push (the swim check uses it). `clear_test_input()` ends it.
  - **Not here:** the swim gait of the limbs, the ragdoll in water and the
    floating lost limbs (S-170), ripples on the water around the bear, and diving.
  - **Cost.** One look-up of the water in each physics step, 8 transforms
    for the wet parts only while the bear is near the surface or wet, and 2
    ray casts in a swim that pushes at something. The splash is up to 20
    particles. Not measured on the GPU (the Speed session can measure it: the
    Water view with the bear in a lake, `--gpu-index 0`, splash on and
    `splash_amount` 0).
- **`BfBearModel`** is the visible bear (R17), a child of `BfBear`.
  Rust makes it when the game starts. No model file is used.
  - **Parts.** Each part is a union of SDF shapes (ellipsoids and
    round cones). An SDF gives the distance to the nearest surface.
    `fast-surface-nets` makes a mesh from it (`bear_shape.rs`).
  - **Separate meshes.** The body, the head, two ears, two arms and
    two legs are 8 meshes. The origin of each mesh is its joint (neck,
    shoulder, hip, ear base), so a part turns around its joint.
  - **Details.** The head has a long snout, button eyes, a stitched
    nose and a mouth of thread. The paws and the soles have pale felt
    pads. The body has a hump at the back. The arms reach past the
    hips.
  - **Seams.** The neck, the shoulders and the hips have a ring of
    stitches. The stitches have the colour of the fur and sit in it,
    so they do not look like dark lines. The ears have a seam position but no visible ring. S-114
    uses the seams for tearing.
  - **Fur.** One shader for all parts. Rust makes a small fur texture
    (short fibres, tufts, worn places). The shader also has a soft
    rim light and a little noise on the outline, so it looks fuzzy.
  - **Wet.** Each part has a wet value from 0 to 1. Wet fur is darker,
    flatter and a little shiny. Code sets it with
    `set_part_wet("LeftArm", 1.0)`. The swim sets it (see "Wading and
    swimming").
  - **Cost.** About 10 000 triangles and 8 draw calls (plus the
    shadow passes). The build takes about 9 ms at the start.
- **The animation** (R18, `rust/game/src/anim.rs`). The bear has no
  skeleton and no animation clips. In each physics step, Rust gives
  each part a new transform. The movement code stays in control; the
  animation only follows it.
  - **Stride wheel.** The distance that the bear moves turns a wheel.
    The wheel tells each leg when to stand and when to swing. A fast
    bear makes longer strides.
  - **Planted feet.** A foot that stands stays at one place in the
    world. One ray finds the ground for each step. A bear that stands
    moves a foot back below its hip if the foot is too far away.
  - **Aim IK.** A teddy bear has no knees or elbows. Each limb turns at
    its joint toward its target and stretches a little. IK (inverse
    kinematics) finds the turn of a limb from the place of its end.
  - **Body.** It bounces with the steps and rolls toward the foot that
    stands. It tilts with acceleration, leans with the speed and the
    slope, and sways a little when the bear stands.
  - **Ground.** On a slope, each foot is at the height of its ground,
    and the body comes down. On sand, the feet sink 1.5 cm and the
    steps are higher. On low grip (sand, ash rock), the planted feet
    slide and the steps become shorter and faster.
  - **Jump.** The body stretches at the start of a jump and squashes
    on the landing. In the air, the arms go up and the legs hang. In a
    long fall, the arms and the legs wave.
  - **Springs.** A spring type (`spring.rs`, `SecondOrder`) makes the
    soft parts. The paws, the head, the ears and the hump stay behind
    when the bear accelerates, and then swing back. The hump is a part
    of the body mesh; the fur shader moves it.
  - **Holds on a wall.** Each hand and foot holds one place on the
    wall. A hand holds above its shoulder, and a foot below its hip.
    When the body moves 5.5 cm away from that place, the limb steps.
    A fan of 4 rays (2 for a foot) looks for a new hold a little ahead
    in the climb direction. Each hit gets a score from its distance,
    how much it faces the bear, and its grip. The two hands step in
    turn, and so do the two feet.
  - **The body hangs from the hands.** It follows the hands a little,
    hangs lower while a hand steps, and its shoulders follow the line
    of the hands. With one arm, it hangs to the side of that hand. If
    no ray finds a hold (above the top of a wall), the hand reaches to
    the wall and tries again after 0.15 s.
  - **Cost.** One step takes about 7 microseconds in the cloud
    container. On the ground, it uses 2 ray casts at most while the
    bear moves, and none while the bear stands. On a wall, a step of a
    hand uses 4 ray casts and a step of a foot 2; a bear that holds
    still uses none. The playtest recorder writes the time (`anim_us`
    in `samples.jsonl`).
- **Limbs and gaits** (R12, R18, `rust/game/src/limbs.rs`). The bear
  knows which arms and legs it has. A table gives the gait, the speed,
  the jump and the climb limits for each set of limbs:

  | Legs | 2 arms | 1 arm | 0 arms |
  |---|---|---|---|
  | 2 | walk; full climb | walk (95%); climb up to 68 degrees | walk (95%); no climb |
  | 1 | hop (60%); jump 60% | hop (51%); climb up to 68 degrees | hop (42%); small jumps; no climb |
  | 0 | arm-crawl (30%); no jump | one-arm drag (18%) | wriggle (10%); no climb |

  - **Hop.** The one foot stands below the middle of the body. The body
    goes up 3.5 cm in each hop and leans over the leg. The arms go out
    for balance.
  - **Without legs,** the bear tips forward onto its belly and lifts
    its head. In an arm-crawl, the paws plant in front of the
    shoulders, pull, and step in turn. A one-arm drag pulls with one
    paw and rolls a little. A wriggle turns the body from side to side.
  - **Climb costs.** The climb stamina costs more with fewer limbs: one
    arm x1.6, one leg x1.15, no legs x1.3 (the factors multiply). A
    bear without arms lets go of a wall.
  - **Debug keys.** 1 to 4 remove or give back the left arm, the right
    arm, the left leg and the right leg. 0 gives back all limbs. A
    removed limb falls into the world. Code calls `set_limb("LeftArm", false)` and
    `restore_limbs()` on `Bear`.
  - **Recorder.** Each sample has the number of limbs and the gait.
    Each change is an event (`limb_off:LeftArm`, `gait:hop`).
- **Tumbles and torn seams** (R11, R12, `tumble.rs`, `ragdoll.rs`,
  `tear.rs`, `verlet.rs`, `lost_limb.rs`).
  - **Tumble.** A hit at 7 m/s or more makes the bear tumble. This is a
    landing after a fall of about 1.3 m, or a wall in the air. A slide
    off a wall at 3 m/s or more also makes a tumble. The bear becomes a
    ragdoll: 6 Jolt rigid bodies (the body, the head and four limbs)
    with cone-twist joints. The ears stay on the head. The ragdoll
    starts with the speed of the bear and turns over its motion.
  - **Get up.** When the body is at rest for 0.4 s (0.8 s at least, 6 s
    at most), the bear stands up where the body lies. It looks along
    its belly. In 0.35 s, the parts move from the ragdoll pose back to
    the animation.
  - **Seams.** Each limb has a seam health from 0 to 1. In a tumble, a
    hit on a limb faster than 7 m/s takes 0.09 for each m/s more. A
    fall of 6 m tears the legs. A frayed or torn seam droops, and its
    ragdoll joint is looser. Each new stage puffs out stuffing (white
    flecks). Below 0.1, the limb dangles on a thread (Verlet points)
    and counts as missing for the gait. The thread wears while the
    bear moves, and the limb falls off after 8 m at most.
  - **Lost limbs.** At 0, the limb falls off. It is a Jolt body that
    rolls a little. At rest, it freezes and becomes static, so it
    costs almost nothing. At most 12 lost limbs stay in the world.
    A limb that comes off inside the ground (a bear that drags itself up
    a slope) starts above it. The terrain has collision only near the
    camera, so a limb that slides when the bear goes far away can fall
    through. It goes back on the ground and stays there.
  - **Sew a limb on.** Stand still on a lost limb for 1 s. The seam is
    new again. A restart (a death or a new zone) gives back all limbs
    and removes the lost limbs.
  - **Dev tools.** Key 5 (or the dev menu, Limbs page) throws the bear a
    little. Key 6 throws it hard into the ground, and this can tear
    limbs. Code calls `damage_seam("LeftArm", 0.5)` and
    `seam_health("LeftArm")`.
  - **Recorder.** The events are `tumble:<cause>:<speed>`, `get_up`,
    `seam:<limb>:<stage>`, `limb_lost` and `limb_sewn`. A ragdoll that
    falls 1 m through the ground gives `back_on_ground` and gets up.
    The report has a section "Tumbles and limbs". Each sample has
    `seam_min`, the lowest seam health.
  - **Cost.** The ragdoll exists only during a tumble: 6 bodies, 5
    joints and the same 8 meshes as the bear. The bear and the rays do
    not collide with the parts (physics layer 5). A frozen lost limb is
    one static body and one draw call. A dangling thread is one line
    mesh.
- **`BfFollowCamera`** is the third-person camera. The mouse or the
  right stick turns it around the bear. It reads the heightmap and
  comes nearer when the ground is in the way. It stops above each
  triangle of the ground mesh near it. (The top of the 1 m cell is metres
  too high on a steep wall.) If the look point is in the
  ground on such a wall, the camera moves the point out of it
  (`look_clearance_m`).
  - **The look belongs to the player** (Mikey, 2026-12-23). The camera
    never turns the look away because a hill, a wall, a rock or a roof is
    in the way. Before, it went up over the bear and looked down.
  - **The way to the bear** (`motion::Boom`). From 1.8 m to 0.9 m, the
    camera is on a line from the look point. Nearer than that, the way
    bends up to a point over the head (`close_rise_m`). The camera takes
    the farthest free place on it.
  - **Looking up.** Down to 10 degrees, the camera goes down as the look
    goes up. After that it stays near the ground behind the bear (25
    degrees at most) and tilts up, to 70 degrees.
  - **The fade.** The bear fades with a dither from 0.38 m to 0.2 m
    (`BfBear::set_shown`). Its shadow stays. A lost limb does not fade.
  - **Speed.** On open ground it comes nearer in some frames
    (`ease_in_rate`), for a body or in a cave at once. It goes back at
    4 m/s.
  - **No free place at all** (between stepping stones): only then it goes
    up or turns around the bear (S-247).
  - **Check:** `--bf-test=hill-camera` (`check-tools.md`).
