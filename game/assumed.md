# Assumed: Mikey can change these

Each line is a choice that a session made because the plans did not answer it. Mikey can change any of them. When he decides one, write it in `plan/decisions.md` and delete the line here.

- **The addon is not in git.** The install scripts download Terrain3D
  v1.1.0 and check its SHA-256 checksum. This keeps 47 MB of binary
  files out of the repo. The cost: one more step after a clone.
- **The addon folder is `addons/terrain_3d/`.** Terrain3D needs this
  name.
- **Vertex spacing is 1 m.** The zone has 2048 × 2048 heights. Shapes
  smaller than 2 m do not show.
- **Physics engine: Jolt.** It is the default for new 3D projects in
  Godot 4.7 [unverified].
- **The window starts maximized** at a base size of 1920 × 1080.
- **All keys are fixed in code.** They are not in the Input Map, thus
  the player cannot change them.
- **Jog.** The bear walks at 1.4 m/s. It jogs at 3.2 m/s while Shift
  is down. The jump is 0.55 m high.
- **Camera.** Third person, 1.8 m behind the bear. The camera avoids
  the terrain and the bodies of the world: rocks, crusts, sand and
  stepping stones (S-247). With no room, it goes up to 85 degrees,
  then turns around the bear to the open side (on a climb). Mikey:
  does that turn feel right?
- **Start point.** The flattest place within 200 m of the centre. This
  can be a hilltop.
- **The walk is a small run** (S-120). The legs are 14 cm long, and
  the bear walks at 1.4 m/s. Thus each foot is on the ground for only
  about 30% of a stride, and the bear bounces from foot to foot. It
  makes about 8 steps each second at the walk and about 10 at the jog.
  A slow bear (stick pushed a little) makes a real walk. Mikey: is
  this too busy, or is it right for a toy?
- **The size of the movements** (S-120). The bounce, the waddle, the
  arm swing, the squash and the wobble of the ears and the hump are
  first guesses. Nobody saw them move in the Mobile renderer
  [unverified]. Mikey tells Claude what feels wrong.
- **The feet tilt with the legs.** A leg is one stuffed piece with no
  ankle. A foot in front of the hip stands on its heel, and a foot
  behind the hip stands on its toes.
- **Sand does not slow the bear.** On sand, the feet sink and slip,
  but the speed stays the same. A slower bear is a change to the
  movement rules, so Mikey decides it.
- **The animation runs in the physics step** (60 times each second),
  as the movement does. A screen with more than 60 Hz shows no extra
  steps.
- **The tumble numbers are first guesses** (S-114): a tumble at 7 m/s
  (a fall of about 1.3 m, three times the height of the bear), seam
  damage above 7 m/s, and a thread that breaks after 8 m at most. Mikey:
  is a tumble too easy or too rare? Is a lost limb too easy or too
  hard?
- **Sewing is easy.** Stand still on your own lost limb for 1 s, and it
  is on again. There is no sewing animation and no new thread colour
  yet. Mikey: should it cost more (a button, an item, a friend)?
- **A restart gives back the limbs.** A death or a new zone makes a new
  bear with all limbs and new seams. The lost limbs go.
- **Only a tumble tears seams.** A fall that is too slow for a tumble
  does no damage. The head and the ears do not tear.
- **The ragdoll parts do not collide with each other.** Only the joints
  hold them together, so a limb can go through the body for a moment.
- **A lost limb ignores the bear.** The bear walks through it.
- **Stones do not make a tumble.** A rolling stone throws the bear, but
  only the landing can make a tumble.
- **A bear that lies keeps its tall collision capsule.** Only the
  visible bear lies down. The capsule stays 0.40 m tall, so a bear
  without legs cannot crawl under low things.
- **The gait speeds and limits are first guesses** (S-122): the
  numbers in the table above, the one-arm climb limit of 68 degrees
  and the stamina factors (on `Bear`). Mikey: does a bear on one leg
  or without legs feel right?
- **No jump without legs.** A bear without legs cannot jump. It can
  still grab a wall with its arms.
- **The drag has an even speed.** The one-arm drag looks like "pull,
  rest," but the movement code moves the bear at an even speed.
- **The holds on a wall are only a look.** The climb movement
  (`climb.rs`) does not read the holds. The hands can show a hold that
  the climb did not use.
- **The look of the bear** (R17). The fur is honey tan, the pads are
  pale cream, and the thread is almost black. Mikey has not seen it
  in the Mobile renderer yet [unverified]. The screenshots came from
  the Compatibility renderer.
- **Mesh detail.** The fur parts use mesh cells of 11 mm
  (`mesh_cell_m` on `Model`). This gives about 10 000 triangles. This
  is more than a PS1 character, but it is small for the GPU
  [unverified on Mikey's laptop].
- **The ears have no visible seam ring.** A ring around an ear base
  looks wrong, so the ear seam has only a position.
- **Climbing has no grab button.** The bear climbs when it pushes
  into a steep surface. The let-go button is C or B.
- **Hop, jump off and jog costs** (S-117). Jump on a wall hops up. To
  jump off, hold the stick away from the wall while you jump. A hop
  costs 4% of the stamina, and a jog costs 5% each second. These
  numbers are first guesses (`climb_hop_*`, `jog_stamina_seconds`).
  The jog uses the same stamina as the climb, so a long jog leaves
  less for a wall. Mikey: does this feel right?
- **Climb values.** The climb speed is 0.7 m/s. The stamina lasts
  30 s on a vertical wall and about 100 s on a slope of 50 degrees.
  This is too little to climb a full mountain without a rest.
- **Grip follows the colour.** Rust rock is firm, ash rock is
  slippery, and riverbed sand does not hold. Thus, the player can see
  the grip. Steep sand banks can stop the bear from leaving a
  riverbed there.
- **A fast bear cannot grab.** Above 6 m/s, the bear does not grab a
  wall. A bear that slides off keeps its speed.
- **A jump off only lets go.** A jump up the wall that uses stamina
  (as in Breath of the Wild) does not exist yet.
- **The camera does not change for the climb.**
- **What fails the autoplay build** (S-133). Only a crash, an error in
  the log, a bear below the ground, or a zone that does not load. A
  stuck bear or a climb loop is only counted: on steep ground, a stuck
  bear can be correct. A put-back from less than 0.5 m below the
  ground is only counted too. On seed 7, the game puts the bear back
  by 0.26 m at the stepping stones near (-256, 201). There, the
  collision of Terrain3D and the Rust heightmap do not agree
  [unverified: the cause].
- **The autoplay tour uses seeds 1, 7 and 42**, the seeds of the
  benchmark. The smoke wall moves with the time since the zone loaded,
  so two runs of one seed are not exactly the same [unverified: other
  causes].
- **One file has the MPL-2.0 licence.** `erosion_filter.rs` is a port
  of the erosion filter by Rune Skovbo Johansen, as `plan/tech.md`
  says. His code has the MPL-2.0 licence, thus the port keeps it. All
  other files stay MIT. See `THIRD-PARTY-NOTICES.md`.
- **Dry lakes.** A closed basin deeper than 6 m keeps its shape. The
  lowest 20% of its depth is a flat dry lake bed. Now each deep basin
  also has water above the bed (S-160), so the bed shows only under
  clear water.
- **Most water looks natural** (S-160, question 1 in `demo-2.md`). The
  weights of the looks make silty brown, milky alkaline and clear water
  the most common. Mud and tar are rare and only in small bodies. Mikey:
  should more water look strange?
- **One lake in four is full** (S-160). A full lake reaches its spill
  height. The others get a seeded part from 0.2 to 1 of their depth.
  `full_lake_chance` and `lake_part_min` are in `WaterParams`.
- **Ponds are only off the rivers** (S-160). A pond on a river would cut
  the river, so a basin with a riverbed stays filled.
- **Water meshes are tiles, not one mesh for each lake** (S-160). This
  keeps the water at 16 draw calls or fewer. `demo-2.md` asks for one
  mesh for each lake; a tile holds all water in 1024 m × 1024 m (512 m before S-180).
- **The swim** (S-163). The numbers are the first guesses of `demo-2.md`:
  wade at 60%, swim from 0.25 m, float line 0.18 m (0.26 m when soaked),
  paddle 0.8 m/s (jog 1.3 m/s), 25% of the speed in the thickest water, a
  pull-up onto a bank up to 0.30 m high in 0.35 s (up to three times longer
  in thick water). Mikey: is the paddle too slow, is thick water too hard?
- **A bear cannot sink or drown.** With no stamina it floats and paddles at
  0.3 m/s. Only a waterfall or a fall into a deep pool can hurt it.
- **A bear deep under water rises at 1.5 m/s at most** (S-254,
  `float_max_rise_speed`). Before, the float spring grew with the depth. It
  threw a bear from the bed of a 190 m lake at 95 m/s and tore off limbs.
- **Stamina in water.** A jog uses it (20 s) in any water. A paddle in water
  thicker than 0.5 uses it too (40 s at viscosity 1). It comes back in 12 s
  while the bear floats without spending it (also while it paddles in thin
  water). The bear can jog in water again at 30%.
- **A wade is not moved by the current.** Only a floating bear goes with the
  flow of a river. Most river places are deeper than 0.25 m, so the case is
  rare.
- **The bear does not tire the river away.** A river of up to 3.5 m/s can
  carry the bear over a cascade. The fall can make it tumble. There is no
  rule that keeps the bear out of a fast river. Mikey: should a fast river
  be a danger or a ride?
- **Only the parts below the surface get wet.** The head and the ears stay
  dry in a normal float (the float line is 0.18 m of 0.40 m). A fall from
  a height does not dunk the head.
- **Wet fur dries in 60 s in the sun**, three times slower in a cave
  (in the cave, a place where `in_cave` is true).
- **The splash is a few white drops.** There are no ripple rings on the water
  around the bear yet.
- **Rivers need 50 000 m² of wet area** (S-162). `demo-2.md` proposes
  150 000 m². With that value, seeds 7 and 42 had no river inside the
  smoke wall, and seed 1 had 216 m of river. Closed lakes catch most of
  the rain in this zone. Mikey: are short, steep streams enough, or
  should the zone have longer rivers (more full lakes, or less steep
  valleys)?
- **The falls carve their channel and cliff** (S-165, 2026-12-20).
  Since 2026-12-20 `fall_shape.rs` cuts each fall's channel as wide as
  the fall, drops the bed in the first part of the reach (a cliff) and
  leaves a flat pool below. The tall fall is the highest fall if it is
  40 m or more. The wide fall is the widest fall that is 30 m wide and
  3 m high or more. A cliff is steep, not vertical, and has no overhang
  (the ground is a height map); the water arcs off the lip instead.
  Since 2026-12-20 a wide fall's cliff is at least 3 to 1 and its sheet
  arcs out to land at the foot, so it hangs free of the rock. Mikey: do
  the cliffs look steep enough?
- **Lake outlets have no special fall** (S-165). A fall below a full lake
  is a fall of the river that leaves it. A lake that spills over a
  small step has no curtain.
- **The push of a fall is a push, not a hold** (S-165). The bear in the
  curtain gets 16 m/s² along the fall (at most 6 m/s), and it can walk
  out. It does not fall or tumble by itself.
- **Rivers are numbered after the lakes and ponds** (S-162). Thus the
  numbers of the lakes stay the same as in S-160.
- **A riverbed now runs out of each full lake** (S-162). The wet flow
  passes the water of a full lake on, so the bed below its spill cell
  is wider. This changes the ground below full lakes a little.
- **Things under water** (S-160). Obstacles and rocks can be under the
  water now. Dead shrubs are not. S-172 moves the obstacles out of the
  water.
- **Steep zones.** With peaks 300 to 600 m high in a zone of 2 km,
  the bear can walk on about 20 to 35% of the ground and must climb
  on about 35 to 50%. Lower `relief_m` or `valley_at` for more flat
  ground.
- **The zone border is open.** The terrain stops at the border.
- **The first obstacles are natural and have no sound** (S-127). The
  tells are for the eyes only: colour, shake, dust and steam. Mikey:
  are these four the right feel?
- **"Hot rock" is a noise field.** The generator has no heat data.
  Push vents are on flat ground where a slow noise field is high, so
  they come in groups. The ground there has no other colour yet.
- **A crust is large.** The heightmap has a sample each 1 m, so a pit
  cannot be smaller than about 4 m, and its lid is 6 m or more. For the bear, a crust is as wide
  as a pond.
- **The new help obstacles are first guesses** (S-128). Stepping stones
  take turns with a rhythm of 3.2 to 4.8 s; an updraft hovers the bear;
  sand sinks 0.3 m at most. Nobody played them yet. Mikey: do the
  stones feel fair? Is the updraft fun, or does it break the jumps? Is
  sand a danger, or only a slow patch? The bear cannot die in sand.
- **Stepping stones need a trench.** The terrain has no gaps, so the
  generator digs one. The first and the last stone are on the rims; they
  also blink. A stone in the ghost state has no collision.
- **Sand does not pull from below.** The bear stands on a lid that goes
  down. The bear does not sink into the real ground. At the full sink,
  the bear stays at the bottom of the pit (0.55 m deep).
- **Only three obstacles tear seams** (S-129): thorn snags, rock teeth
  and falling rocks. The other obstacles only throw the bear; a hard
  landing after a throw can make a tumble.
- **The limb rippers are first guesses** (S-129). Nobody played them
  yet. Mikey: is a walk through thorns too safe or too slow? Is 1 s of
  pull a good price for a limb? Should a pinned bear be able to jump?
- **A falling rock comes for the bear.** If the bear is in the area,
  the dust and the rock go to the place of the bear at that moment. To
  move away is always enough. A rock does not hurt a bear in the air
  or on the wall, and it does not knock the bear over.
- **Thorn bushes and rock teeth have no collision.** The bear goes
  through the meshes. The teeth are only on slopes, not in real slide
  paths: the game has no data about where the bear slides yet.
- **A pin holds with the ground slow down** (95%). The bear can turn
  and make a very small jump. If something moves the bear more than
  0.35 m, the limb comes off.
- **Stones are not physics bodies.** They follow the slope of the
  heightmap and go through each other. A hit is a distance test.
- **Obstacle numbers are first guesses** (wind speed, throw speed,
  shake time, rhythm). Nobody played them yet. Mikey tells Claude
  what feels unfair or dull.
- **The scatter is a first guess** (S-108). The sizes are real: a 0.18
  m stone is half the height of the bear, and a 3 m boulder is huge for
  it. The numbers (how many, how big, how far) are not played yet. Mikey:
  is the ground too empty or too busy? Are the rocks good to climb? Do
  you see pebbles or shrubs appear at the edge of their range?
- **The bear walks through shrubs and small stones.** Only rocks wider
  than 0.25 m have collision, and only near the bear. A dead shrub is
  only a look.
- **Props do not move.** A rock does not fall, and the bear cannot push
  it. The obstacles of R23 stay the only moving things.
- **Same world on all computers.** The generator uses its own `sin`,
  `cos` and `exp` (`detmath.rs`), not the functions of the operating
  system. A test on Windows did not run yet [unverified].
- **The view distance is the 99% point of the smog** (S-118). Objects
  beyond it are 1% visible at most, so nobody sees them go. The low
  smog (below 90 m) makes more fog, so this value is safe. Mikey tells
  Claude if he sees a pop at the end of the view.
- **Smog.** The first values (fog density 0.006, low smog under 90 m,
  saturation 0.8) are guesses. Nobody saw them in the Mobile
  renderer yet [unverified]. Mikey tells Claude what he sees.
- **One smog colour.** Godot 4 has one fog colour. The low smog has
  the same colour as the far smog and is only thicker.
- **The recorder is always on.** It cannot be turned off from the
  game (only with `enabled` on the `Recorder` node).
- **A hitch is a spike.** A frame is a hitch if it takes more than
  50 ms and more than 2 times the average frame of the last second.
  On a slow computer, each frame is longer than 50 ms; the second
  rule stops an event in each frame. "Low fps" events show the slow
  parts.
- **A tap of Back is shorter than 0.4 s.** A hold of 0.6 s opens the
  dev menu (S-113). A hold between 0.4 s and 0.6 s does nothing.
- **The menu does not stop the game.** The world goes on behind the
  menu, but the bear and the cameras ignore the input. A tap of Back in
  the menu also saves a mark.
- **The test path** (S-113) is a polygon with 8 sides at 500 m from the
  centre, flown at 60 m/s, 25 m above the highest ground in a few places
  along the path. The look is 12 degrees below the horizon along the
  path. Each run takes about 50 s plus the time to make the zone. The
  draw distance test uses only seed 7, to keep it short.
- **A hitch is "outside the game code"** if the draw, the present and
  the idle part together are longer than the physics, the scripts and
  the rest. Then the cause is the driver, the desktop or the operating
  system (wiki: `Broken Friends/Desktop freezes`).
- **Hitches during a zone load do not count.** From the start until
  1.5 s after a new zone shows, hitches are "loading." The report
  counts them but does not list them as the worst hitches.
- **Paths are removed.** In the copy of the Godot log in the zip, the
  game folder, the user folder, the home folder and the user name
  become `<game>`, `<user data>`, `~` and `<user>`.
- **The smoke kills after 12 s or at 45 m** (S-115). These are first
  guesses (`max_seconds`, `max_depth_m` on `SmokeEdge`). A jogging bear
  (3.2 m/s) reaches 45 m in 14 s, so the time kills first. Mikey: is
  12 s too short or too long?
- **Caves (S-161).** These are first guesses. Mikey can change them
  after he walks in a cave (S-167):
  - Each system has one to four mouths (cave rework, 2026-12-19):
    hillside mouths 3 to 24 m wide, sinkholes 3 to 36 m wide, and often
    a drop hole 3 to 6 m wide over a big room. No crumbling floors yet
    (S-172). Mikey: the fall through a drop hole is 130 to 240 m and
    tears the legs. Is that fun, or must a pool catch the bear?
  - A system can have a cavern (200 to 340 m wide), lobes with shelves
    and pits (cliffs of 6 to 28 m), and rock forms (columns,
    stalagmites, stalactites, arches, boulders). The weights are in
    `CaveParams`.
  - Second cave pass (2026-12-20): a floor is flat, rolling (bumps up
    to 2.5 m) or broken (up to 5 m). The walls have rough fins and rock
    layers that make ledges. Mesas and towers (5 to 22 m), bridges over
    pits, terraces up to high tunnels, alcoves, chimneys and potholes
    (up to 14 m deep) are in `CaveParams`.
  - Cave shape pass (2026-12-20): when the slopes are too steep for a
    normal drop hole, a zone gets a deeper one (seed 3). Its fall is up
    to 330 m. Mikey: is so long a fall fun?
  - Mikey chose "dim but easy to see" (Dec 20, `BfCaves.cave_light`).
    Some brown haze is fine where it saves GPU time. He wants the haze
    farther away only in large caverns, by size (Dec 20).
  - The tunnel from the mouth to the hall descends at about 16 degrees.
    If the zone has no room for that, it is steeper (up to 29 degrees
    in seeds 1, 7 and 42, and 42 degrees at most). Tunnels between the
    deeper chambers can be up to about 42 degrees steep.
  - Sky visibility comes from the distance along the tunnels to the
    nearest mouth. It falls to 37% each 24 m. A metre of sinkhole
    shaft counts as 0.35 m. Thus a hall far from the mouth is fully
    dark. This is not a ray cast, so a chamber under a sinkhole gets one
    value for all of its air.
  - The caves come from the heights before the obstacles dig their
    pits.
- **Cave light (S-166).** These are first guesses. Mikey: how dark
  should a deep cave be?
  - A cave with no sky is dim, not black (the rock light), so the bear
    can see the walls. There is no light on the bear.
  - Glowing minerals are the only light source, until Mikey selects
    others. They are cyan and amber, and they make no light on other
    things.
  - The deep-cave cut is on in the normal game. It is a saving, not a
    need.
- **Walkable caves (S-164).** These are first guesses too:
  - The cave rock is a warm brown (`rock_colour`). Near a mouth, the
    walls have the colour of the ground above them.
  - The cave walls have the grip 0.85. Mikey: are the cave walls easy
    enough to climb?
  - A lake or a pond over a hole is not checked. No such place was seen
    on seeds 1, 7 and 42.
- **A square zone has a round wall.** The front is a radius from the
  centre, not a distance from the border. The wall is 40 m or more
  inside the border at all places. The corners of the zone are far
  behind the wall.
- **The wall is made for the zone size and seed only.** It does not
  know the terrain, except for the ground height that it reads once for
  each angle when a zone shows. A tall peak in the path of the front
  can poke out of the wall.
- **The wall time is the play time.** The wall starts at time 0 when the
  game starts. A new zone (F4) does not reset the time. The shape is
  the same for the same seed and the same time.
- **The wall has no sound and no particles of its own yet.** The cards
  are the only motion, except for the wisps in the texture.
- **The look of the smoke is a guess.** The pictures came from the
  Compatibility renderer with a software GL driver, not from the Mobile
  renderer on a laptop [unverified]. The wall is dark brown and fades
  to the smog colour from 300 m. Mikey tells Claude what he sees.
- **Frame cost (S-139, Intel UHD Graphics, 1080p).** The full game
  needs about 12 to 13.4 ms of GPU time for each frame in the
  Benchmark, with the scatter (63 to 71 fps on a 144 Hz screen). The sun shadows cost about 4.6 ms, the fog
  about 0.9 ms, and the dust, the bear and the obstacles about 0.5 to
  1.3 ms each. See the wiki page `Broken Friends/Integrated GPU speed`.
- **The terrain normals are per vertex.** The light terrain shader
  makes the normal in the vertex shader, on the 1 m grid near the
  camera. Thus the ground near the camera shows the grid a little more
  than with the default shader of Terrain3D.
- **The ambient light is flat.** It does not come from the sky map.
  The difference was small in a screenshot on the playtest laptop.
- **The camera probe limits (S-213).** A camera point or near-plane
  point is "below the ground" 2 cm below the floor. A view is
  "blocked" after 0.5 s. The GitHub build allows 15 camera clips
  through the ground or a shape in the tour. These are guesses from the
  first runs. Mikey does not have to tune them; S-212 lowers them.
- **The dial numbers of the recipe** (S-218, `DIAL_TABLE` in
  `recipe.rs`). `recipe.md` gives only the shape, so these are first
  guesses [unverified]. One hero in 70% of the zones, two in 30%. A hero
  has a size of 0.6 to 1.0, other dials at most 0.25. Hero weights:
  rugged, wet and hollow 1.0, cover and smog 0.8, danger 0.6. `strange` is never a hero.
  Chance of the plus side: rugged 50%, wet 65%, hollow 60%, danger 40%,
  cover 50%, smog 50%. `strange` is 0.25 for each zone number, up to 1.
  The one rule between dials: smog below -0.5 lowers cover to 0.5.
- **`LookParams` has its own file** (`looks.rs`), not `recipe.rs`, so
  the rows S-221, S-224 and S-225 change a file of their own.
  `ZoneRecipe::seeded` runs `water::seeded` and `water::fix` on the
  `WaterParams` inside `HighlandsParams`. `rivers.rs` and `waterfalls.rs`
  have no knob table of their own. S-220 can add one.
- **How the exports meet the recipe** (S-219). The exports of `BfScatter`
  (density, size, on or off) are factors on the scatter values of the
  recipe, not the base. The smoke exports of `BfSmokeEdge` are the base of
  `recipe.smoke`: the terrain finds the node among its siblings. A change of
  an export shows after the next zone, not at once. With `seeded`, the
  scatter factors still apply. `recipe_seeded` is an export, and the
  dev menu line makes the zone again at once.
- **Music in the game** (R33). `BfMusic` in `main.tscn` plays Ballad Falls
  seed 1 with no request, at -8 dB, from the start. The seed, the request
  and the volume are exports. Mikey picks the loop or the mood by ear.
- **Fall widths** (2026-12-20, `fall_shape.rs`). The class weights
  (creek 2, stream 2.5, river 2, broad 1, great 0.35), the shapes (half
  even, a quarter each widening or narrowing), the fit limits and the
  cliff parts are guesses. Each zone gets one great fall and one creek
  where the ground lets it, and a tall wide fall (a great fall 30 m or
  more, or a broad fall 40 m or more) where a reach can take one; seed
  42 has none yet (its great fall is 5 m high). Mikey says by eye if wide falls are too rare
  or too common, and if a fall should drop more over a cliff.
