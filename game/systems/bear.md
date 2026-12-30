# The bear and the camera

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

- **`BfBear`** is the teddy bear, a `CharacterBody3D`, 0.40 m tall.
  Its collision shape is a capsule. It walks, jogs and
  jumps. When a new zone shows, the bear goes to the
  flattest place near the centre. If the
  bear is below the ground, the code puts it back.
- **Flow** (`rust/game/src/flow.rs`, `bear/flow_glue.rs`). Speed goes from
  each movement into the next.
  - **Turns and air.** A turn at a run takes the speed around. The air
    keeps the speed of the jump. The stick bends it, and can brake it.
  - **Landings.** From about 0.9 m, a running bear rolls and runs on. A
    bear that stands loses a part of its speed.
  - **Hits** (`knock.rs`, `knock_*` on `Bear`). A wall costs a fast bear: a
    bonk (from 2.7 m/s: a recoil, 0.45 s), a slam (7: it tumbles and a seam
    tears) or a wreck (11: a limb comes off). A landing does the same after
    1.5, 2.4 and 5 m, and a steep face from 10.5 m/s. A run up a wall and a
    glancing hit cost nothing.
  - **Saves.** The let-go button just before the ground rolls the bear out
    of a fall of up to 4.3 m. Jump 0.25 s before a wall catches it at up to
    12 m/s; the stick alone holds 5.
  - **Roll.** The let-go button (C or B) on the ground, in a run, rolls the
    bear. It uses 3% of the stamina.
  - **Seat slide.** Over a steep edge, or after a fast landing on a slope,
    the bear sits down and slides. The stick to the side carves. The stick up
    the hill brakes, and on a steep face the paws then hold. Without a brake,
    the slide slowly gets faster. Jump leaves it with its speed. The let-go
    button starts a slide on 16 degrees or more, and makes the bear small and
    fast in it. A slow slide on flatter ground ends in a run.
  - **Dunes.** A jog down loose sand of 11 degrees or more turns into a slide
    (`sand_slides`). A jump out of a fast one is long.
  - **Out of a tumble.** After the first hit, the let-go button or the stick
    (slower) puts the bear on its feet, or in a slide on a steep face.
  - **Steps.** The bear walks up a step of 10 cm without a stop. It
    scrambles onto a step of 21 cm. A higher step is a wall to climb. A
    bear with fewer limbs steps less high.
  - **Balance.** A run down a slope of more than 24 degrees, a sharp turn on
    a slope, a hard landing and rough ground cost balance. At zero, the bear
    stumbles for 0.45 s and has less control. A slower run saves it.
    If not, a steep hill makes the bear slide. A walk is always steady.
  - **Ball** (`ball.rs`, a draft; `ball_rolls`). With no limbs, the stick
    rolls the bear like a ball at a jog, faster down a hill. Jump is a low
    hop. The first limb that it sews on ends it.
  - **Slopes.** A run is a little faster down and slower up.
  - **For the poses.** `MoveView` tells the animation the state, the state
    before, the speeds, the balance, and how far a wall, the ground and water
    are.
  - **Duck** (`ducks`). Under a roof a little too low, the bear goes on bent.
  - **Compare.** `--bf-flow-off=turns,air,landings,slide,roll,tumble,climb,edges,water,balance,slopes,steps,fails`
    (or `all`) turns parts off. Each part also has a switch on `Bear`.
- **Climbing** (`rust/game/src/climb.rs`, R11). The bear climbs each
  surface that is too steep to walk (more than 50 degrees).
  - **Start.** Push into the surface. On the ground, the climb starts
    after 0.15 s, or after 0.03 s in a run. In the air, it starts at once.
    Its speed carries it up or along the wall for a moment.
  - **Move.** "Into the wall" is up, "away from it" is down. Left and
    right go to the side.
  - **Stop.** The climb stops on ground flatter than 45 degrees. At
    the edge of a ledge, the bear moves onto the top in 0.2 s and goes on.
  - **Overhang.** The paws feel for a way up on both sides. It can go
    along the rim or down.
  - **Hop up (R20).** Jump makes a hop 0.35 m up the wall in 0.25 s, for
    4% of the stamina. A press just as it ends makes the next one go higher
    for half (`hop_rhythm`).
  - **Jump off.** Jump with the stick away from the wall. For 0.4 s
    after that, the bear cannot grab a wall. It keeps most of a fast fall.
    A tired bear only hops.
  - **Scramble.** With the jog button, the bear gallops up firm rock of 50 to
    about 68 degrees at up to 1.8 m/s (0.95 on a wall), until it tires.
  - **Tired.** The paws hold up to 56 degrees and slip slowly on steeper
    rock (`slide_rest_degrees`). There the strength comes back slowly. It climbs on
    at 60%, or from 30% after a new push of the stick.
  - **Let go (R21).** The let-go button drops the bear.
  - **Jog (R20).** A jog on the ground uses stamina: 20 s from full to
    empty. At zero, the bear is tired and walks until 30% is back.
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
- **Wading, swimming and diving** (S-163, S-170) are in `swimming.md`:
  the controls, the strokes, the ragdoll in water and the view under water.
- **`BfBearModel`** is the visible bear (R17, R35), a child of `BfBear`.
  Rust makes it when the game starts.
  - **Parts.** Each part is a union of SDF shapes (ellipsoids and
    round cones). An SDF gives the distance to the nearest surface.
    `fast-surface-nets` makes a mesh from it (`bear_shape.rs`).
  - **Separate meshes.** The body, the head, two ears, two arms and
    two legs are 8 meshes. The origin of each mesh is its joint (neck,
    shoulder, hip, ear base), so a part turns around its joint.
  - **Details.** The round bear (R35) has a big head, a short snout,
    button eyes, a stitched nose and a mouth of thread. The paws and
    the soles have pale felt pads. The body has a round belly and a
    hump at the back. The arms reach past the hips.
  - **Seams.** The body has a seam down the belly and the back. Each
    part has a seam position at its joint for tearing (`tear.rs`), with
    no ring that shows.
  - **Fur.** One shader for all parts. Rust makes a small fur texture
    (short fibres, tufts, worn places). The light sees the fibres
    (`fibre_relief_m`), and a little noise makes the outline fuzzy. The
    folds are darker: the mesh holds that, so it costs nothing.
  - **It shows on each ground.** The sun gives the bear a light side and a
    dark side (`light_wrap`, `underside`). The edges are softly darker
    (`sheen`), more so far from the camera. Where the sun does not come, it
    has a little warm light of its own, from above (`own_light`, `own_shape`;
    keep it low). There is no line of light at the edges. `fur_colour` is a
    deeper honey than you see: the picture bleaches it. `--bf-test=bear-sight`
    measures it (`check-tools.md`).
  - **Shadows.** The shadow map is too coarse for the shadow of the bear on itself.
    Things nearer than `shadow_out_m` (0.3 m) toward the sun make no
    shadow on the bear, and that is the bear itself. A rock or a wall
    still does, and the bear makes its full shadow on the ground.
  - **Limbs that bend.** The pose gives a stiff limb that becomes shorter
    to reach its target. The model turns that into an arc at the knee
    or the elbow, up to `limb_bend_deg` (50; 0 is a stiff limb). The end
    of the limb stays at the target. A vertex shader does it: there is no
    skeleton. A limb on a thread, in the ragdoll or lost is straight.
  - **Things on the bear.** `skin(part)` gives the surface of a part:
    the nearest point, a ray from inside, or a loop around the part. The
    rope uses it to lie on the chest.
  - **Long fur.** `long_fur_layers` (0: off) draws layers of hair that
    stand off the cloth, with about ten times as many triangles. It is
    for a graphics setting later (R35). Off, it costs nothing.
  - **Wet.** Each part has a wet value from 0 to 1. Wet fur is darker,
    in locks and a little shiny. Code sets it with
    `set_part_wet("LeftArm", 1.0)`. The swim sets it (see `swimming.md`).
  - **Cost.** About 10 000 triangles and 8 draw calls (plus the
    shadow passes).
- **The animation** (R18, `rust/game/src/anim.rs`, `anim/`). The bear
  has no skeleton and no clips. In each physics step, Rust gives each
  part a new transform. The animation only follows the movement code.
  - **Contacts and springs** (`limb.rs`). A limb either holds a place in
    the world (a foot, a paw on a wall), or springs move it. Each one
    starts where the other one ends, with its speed. So nothing jumps,
    and the player never waits for a pose.
  - **Feet** (`feet.rs`). The way of the bear turns a wheel, and the
    wheel tells each leg when to stand and when to step. One ray finds
    the ground for each step. A shorter limb shows as a bent one. The
    sole turns flat on a slope, and the body comes down until both legs
    reach. A bad step makes the bear stumble.
  - **Body** (`body.rs`). It leans into a start, a turn and a hill, and
    back in a stop. The head leads. The paws, the ears and the hump stay
    behind and swing back (`spring.rs`).
  - **Jump and landing** (`arms.rs`). One leg pushes. The legs reach for
    the ground, and the paws for a wall. A landing takes the body 4 to
    8 cm down.
  - **Hit** (`bonk.rs`). The side that hits is flat for a moment, and the
    head and the arms go on.
  - **Dive** (`anim_swim.rs`). A fast bear that comes down into deep
    water goes in head first, and stays an arrow until it is slow.
  - **Slide and roll** (`seat.rs`). The bear sits and leans back. Without
    legs it slides on its belly. A roll is one turn over a shoulder.
  - **Ball** (`ball.rs`). In `MoveState::Ball`, a bear with no limbs rolls
    like an egg. Then it swings upright and looks around.
  - **A bear that waits** (`life.rs`) breathes, looks around and does
    small things.
  - **Holds on a wall** (`wall.rs`). Each hand and foot holds one place.
    8 cm further, it steps: a fan of rays looks for the best new hold. A
    hand steps with the foot of the other side. Over an edge, one knee
    goes first. With `MoveView::scramble`, the bear gallops up.
  - **Cost.** One step takes 9 to 30 microseconds (`anim_us`, cloud).
- **Limbs and gaits** (R12, R18, `rust/game/src/limbs.rs`). The bear
  knows which arms and legs it has. A table gives the gait, the speed,
  the jump and the climb limits for each set of limbs:

  | Legs | 2 arms | 1 arm | 0 arms |
  |---|---|---|---|
  | 2 | walk; full climb | walk (95%); climb up to 68 degrees | walk (95%); no climb |
  | 1 | hop (60%); jump 60% | hop (51%); climb up to 68 degrees | hop (42%); small jumps; no climb |
  | 0 | arm-crawl (30%); no jump | one-arm drag (18%) | ball, or wriggle (10%) |

  - **Hop.** The one foot stands below the middle of the body. The body
    goes up 3.5 cm in each hop and leans over the leg. The arms go out
    for balance.
  - **Without legs,** the bear tips forward onto its belly and lifts
    its head. In an arm-crawl, the paws pull in turn. A drag pulls
    with one paw. The body gets long and short with each pull, like a
    worm.
  - **Climb costs.** The climb stamina costs more with fewer limbs: one
    arm x1.6, one leg x1.15, no legs x1.3 (the factors multiply). A
    bear without arms lets go of a wall.
  - **Debug keys.** 1 to 4 remove or give back a limb. 0 gives back all.
    Code calls `set_limb("LeftArm", false)` and `restore_limbs()`.
  - **Recorder.** Each sample has the number of limbs and the gait.
    Each change is an event (`limb_off:LeftArm`, `gait:hop`).
- **Tumbles and torn seams** (R11, R12, `tumble.rs`, `ragdoll.rs`,
  `tear.rs`, `verlet.rs`, `lost_limb.rs`).
  - **Tumble.** A slam (see Hits) makes the bear tumble. So does a slide
    off a wall at 3 m/s or more. The bear becomes a
    ragdoll: 6 Jolt rigid bodies (the body, the head and four limbs)
    with cone-twist joints. The ears stay on the head. The ragdoll
    starts with the speed of the bear and turns over its motion.
  - **Get up.** When the body is at rest for 0.2 s (0.7 s at least,
    3.2 s at most), the bear stands up where the body lies. It looks along
    its belly. In 0.35 s, the parts move from the ragdoll pose back to
    the animation.
  - **Seams.** Each limb has a seam health from 0 to 1. A slam takes
    0.35 to 0.85 from the limb that it hits. In a tumble, a hit faster than
    11 m/s takes 0.05 for each m/s more. A frayed or torn seam droops, and its
    ragdoll joint is looser. `bear-fails.md` has the look.
    Below 0.1, the limb dangles on a thread (Verlet points)
    and counts as missing for the gait. The thread wears while the
    bear moves, and the limb falls off after 8 m at most.
  - **Lost limbs.** At 0, the limb falls off. It is a Jolt body that
    rolls a little. At rest, it freezes and becomes static, so it
    costs almost nothing. At most 12 lost limbs stay in the world.
    One that falls through the ground far from the camera goes back on it.
  - **Sew a limb on.** Be still for 1 s, 0.45 m or less from a lost limb.
    Holding a wall, the seat or a slow swim (0.7 m) counts. The seam is new again. A restart (a death or a new zone) gives back all limbs
    and removes the lost limbs.
  - **Dev tools.** Key 5 (or the dev menu, Limbs page) throws the bear a
    little, and key 6 hard. Code calls `damage_seam("LeftArm", 0.5)`.
  - **Recorder.** The events are `tumble:<cause>:<speed>`, `get_up`,
    `seam:<limb>:<stage>`, `limb_lost` and `limb_sewn`. A ragdoll that
    falls 1 m through the ground gives `back_on_ground` and gets up. A
    bear deep in the rock of a cave goes back to its last open place. Each sample has
    `seam_min`, the lowest seam health.
  - **Cost.** The ragdoll exists only during a tumble: 6 bodies, 5
    joints and the same 8 meshes as the bear. The bear and the rays do
    not collide with the parts (physics layer 5). A frozen lost limb is
    one static body and one draw call. A dangling thread is one line
    mesh.
- **`BfFollowCamera`** is the third-person camera. It reads the heightmap and
  comes nearer when the ground is in the way. It stops above
  each triangle of the ground mesh. If the look point is in the
  ground on a steep wall, the camera moves it out (`look_clearance_m`).
  - **The look belongs to the player** (Mikey, 2026-12-23). The camera
    never turns the look away because a hill, a wall, a rock or a roof is
    in the way. Two exceptions wait for his word: `slide_camera` and
    `open_camera`.
  - **The way to the bear** (`motion::Boom`). From 1.8 m to 0.9 m, the
    camera is on a line from the look point. Nearer than that, the way
    bends up to a point over the head (`close_rise_m`). The camera takes
    the farthest free place on it.
  - **Looking up.** Down to 10 degrees, the camera goes down as the look
    goes up. After that it stays near the ground behind the bear (25
    degrees at most) and tilts up, to 70 degrees.
  - **The fade.** The bear fades from 0.38 m to 0.2 m
    (`BfBear::set_shown`). Its shadow stays.
  - **Speed.** It comes nearer in some frames on open ground, else at
    once. It goes back at 4 m/s.
  - **A long slide.** Behind a bear that slides down a steep face is only
    the face. There the camera goes up and looks down the way
    (`slide_camera`), until the player turns the look.
  - **Below an edge.** If a bear that hangs or climbs has rock behind it,
    the camera goes over the edge to the open side (`open_camera`), until
    the player turns the look. A held stick keeps its way in the world.
  - **No free place at all** (between stepping stones): only then it goes
    up or turns around the bear (S-247).
  - **Check:** `--bf-test=hill-camera` (`check-tools.md`).
