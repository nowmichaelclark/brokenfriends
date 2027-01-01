# Obstacles

This file is part of what the build is now (`game/README.md`). It tells how this part of the game works today. Read it when your row touches this part.

- **Obstacles** (R23, `plan/obstacles.md`). An obstacle is data: a
  type, a place, a size, a rhythm and a difficulty. The seed sets all
  of it.
  - **Places.** After the terrain is made, `bf-worldgen`
    (`obstacles.rs`) finds the places: flat ground, gullies, passes,
    hot rock, steep faces with a ledge, wide flat ground, riverbed
    sand, cool flat ground, slopes and the feet of steep faces. A zone
    has about 340 obstacles. The search takes about 0.3 s.
  - **Fewer near the start.** No obstacle is nearer than 18 m to the
    start point. The number and the difficulty grow with the distance.
    The nearest obstacle of each type is easy.
  - **Not in caves.** A bear more than 2 m below the ground is in a cave.
    It does not wake the obstacles above it, and they do nothing to it.
  - **Ash crust.** A pale, cracked disc on flat ground, 6 to 9 m
    wide, over a pit of 0.9 to 1.6 m. When the bear walks on it, it
    shakes for 1.8 s (hard: 0.9 s) and then falls. A bear that
    turns back at once, or jogs on, gets off in time (S-132: 6 falls in 6
    tries in the first playtest). The bear can climb out of the pit. A crust that fell
    stays broken until a new zone is made.
  - **Rolling stones.** At the top of a gully, 2 to 4 stones (0.2 to 0.4 m in radius)
    shake for 1 s with dust, then roll down, one after another. A new wave comes
    each 8 to 14 s. A stone hits a bear that is up to 0.3 m beside its
    edge (`stone_hit_margin_m`), so the lane is 1 to 2.5 m wide. A hit
    throws the bear down the slope at 0.7 of the speed of the stone. Stones start only if the bear is nearer than 90 m.
  - **Gust.** Wind along a narrow pass, in a rhythm of 7 to 9.5 s.
    Dust comes in for 1.2 s, then the wind blows for 2.2 s at 1.2 to
    2.6 m/s. The wind carries the bear. A bear in the air gets 1.5
    times the wind. A jog goes through, or the bear waits.
  - **Push vent.** A dark mound that leans to one side. It makes more
    and more steam for 1 s, then blows for 0.45 s. A bear in front of
    it is thrown to that side (3 to 5.5 m/s) and its fur gets wet.
  - **Launch vent.** A yellow mound at the foot of a steep face. It
    blows up. A bear on it flies to the ledge above (1.8 to 9 m). For
    0.8 s after the launch, the stick does not change the sideways speed
    (`launch_steer_s`): the bear keeps the direction to the ledge.
  - **Stepping stones** (help). A trench in wide flat ground: 16 to 22
    m long, 5 to 6 m wide and 1.6 to 2.4 m deep. 4 stones cross it, 1.6
    to 1.9 m apart. The stones take turns. The first and third are solid
    first. The second and fourth start half a cycle later. Thus, two
    stones next to each other are solid together for 0.6 of a cycle
    (easy) to 0.4 of a cycle (hard). A bear can hop from one stone to the next then. A
    stone blinks and shakes for 0.7 s before it vanishes. A small dark
    ghost grows for 0.5 s before it is solid. A cycle takes 3.2 to 4.8 s.
    The bear can walk around the trench, or climb out of it.
  - **Updraft** (help). A column of warm air over very hot rock, 2.4 to
    3.4 m in radius and 6 to 10 m high. It is strong for 62% of a cycle
    (5.5 to 8.5 s) and weak (30%) for the rest. A bear in the air goes
    up to 2.2 m/s in it. Near the top the lift fades, so the bear hovers
    and then falls slowly. A bear on the ground gets no lift. Pale
    rising puffs show the column.
  - **Sinking sand.** A patch of riverbed sand, 2.8 to 4.2 m in radius.
    A bear that stands on it sinks by 0.09 m/s (hard: 0.17 m/s), up to
    0.3 m. A bear that walks sinks 0.4 times as fast. The sink slows the
    bear (12% at once, 65% at the full sink) and lowers its jump. The
    bear can always walk out. Sand comes back up at 0.2 m/s. The patch
    is dark with rings. Its collision goes down by the whole sink and
    the surface by one quarter of it.
  - **Thorn snag** (S-129). A dead thorn bush on cool, flat ground, 1.1
    to 1.8 m wide. It slows the bear by 70%. A bear that moves slower
    than 0.5 m/s in it gets no damage: a walk is safe. A faster bear
    loses seam health on one limb, up to 0.54 each second (hard: 1.26)
    at 1.6 m/s or more. A jog into the bush tears a seam. Bits fly while
    the seam tears.
  - **Rock teeth** (S-129). A row of 5 to 11 pale, sharp stones across a
    slope of 24 to 48 degrees, 2.4 to 4 m long. A bear that comes over
    them faster than 4.5 m/s (a slide or a fall, not a jog) loses seam
    health on one leg: 0.14 for each m/s above the limit (hard: 0.26).
    One pass tears one time. The teeth have no collision.
  - **Falling rocks** (S-129). Flat ground at the foot of a steep face.
    When the bear is nearer than 30 m, a rock falls each 7 to 12 s.
    First, dust falls for 1.8 s at the place where the rock will land.
    If the bear is in the area (1.2 to 2 m), that place is the bear. A
    bear that stays is pinned: one limb is under the rock, and the bear
    cannot walk. After 5 s the rock breaks, and the seam loses 0.2. If
    the player holds the stick for 1 s, the bear pulls free and the limb
    comes off. The lost limb stays there; the bear can sew it on again (`sewing.md`).
  - **Which limb.** The obstacle selects a limb. If the bear does not
    have it, the next limb gets the damage (`BfBear::tear_limb`).
  - **Wet fur** dries in 40 s.
  - **Code.** `ObstacleSim` (`obstacle_sim.rs`) moves the obstacles
    and has unit tests. `BfObstacles` (`obstacles.rs`) draws them and
    gives the wind and the hits to the bear. All tuning values are on
    the `Obstacles` node; the number of obstacles is on `Terrain`. The
    bear gets the lift and the slow down from `BfObstacles` with
    `set_lift` and `set_ground_slow`, as it gets the wind.
  - **Cost.** 6 draw calls for all puffs, stones (with the falling
    rocks), vent mounds, stepping stones, thorn bushes and rock teeth, and 1 for each crust and each sand patch nearer than
    180 m. About 60 stepping stones have a collision body each; a stone
    that is not solid turns its shape off. At most 400 puffs show.
    Obstacles further than 170 m from the bear do nothing. The frame
    time is not measured on a laptop yet [unverified].
  - **Recorder.** Each tell, hit, push, launch, fall, snag, tear and
    pin is a bear event
    (`obstacle:<what>:<type>:#<number>`). `report.md` counts them by
    type in "Obstacles". It also tells where each launch ended (the launch events end with
    `:dy=<m>:off=<m>`: the height above the ledge and the distance to the
    place of the ledge), and
    which bears crossed or fell off the stepping stones.
