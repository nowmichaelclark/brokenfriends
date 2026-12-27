# Decisions

Only Mikey makes decisions. A line goes in "Decided" only after Mikey
agrees. Each line has his name and the date. The old 2D decisions are
in `../archive/2d/plan/decisions/`. The lines marked "from the 2D
version" are still valid.

## Decided

| # | Decision | Signed |
|---|---|---|
| R1 | Start again as a 3D game for PC. A mobile port can come later. Build it from zero. Keep the ideas of the 2D version for inspiration. | Mikey, 2026-11-13 |
| R2 | Use Godot and Rust. Put as much as possible in Rust from the start, so that we do not have to move code later. | Mikey, 2026-11-13 |
| R3 | The world is fully procedural. The biome comes first and gives the shape of the terrain. The terrain is smooth, with beautiful mountain shapes. Later, it has very large caves, deeper and larger than the caves of Minecraft. | Mikey, 2026-11-13 |
| R4 | Use Option A: a heightmap surface with clipmap LOD (level of detail), and a separate volumetric cave layer in Rust, in finite zones. | Mikey, 2026-11-13 |
| R5 | The game runs at 60 fps at 1080p on a laptop with integrated graphics. | Mikey, 2026-11-13 |
| R6 | The player has the size of a teddy bear. All objects have their real size. Tall buildings that the player can go into come later. The natural world comes first. | Mikey, 2026-11-13 |
| R7 | The setting is after an apocalypse. The world is much hotter. Smog, pollution and dust make the air bad. Thus, the world has haze and smog, not plain fog. | Mikey, 2026-11-13 |
| R8 | The first goal is a playable demo, as soon as possible. The player explores one biome. The bear walks, jumps and climbs. | Mikey, 2026-11-13 |
| R9 | The game is open source (MIT licence) and free. It has no ads and no microtransactions (from the 2D version: 0018, 0023). | Mikey, 2026-10 |
| R10 | Mikey plays builds that GitHub makes. He does not build on his laptop (it has little disk space). He tells Claude what he feels and sees. Claude sessions change the tuning values. | Mikey, 2026-11-14 |
| R11 | Climbing feels like Breath of the Wild and Tears of the Kingdom. The bear starts to climb automatically when it pushes into a steep surface. Jump makes the bear jump off. The climb stops automatically on a surface that is flat enough. Climbing uses stamina. The bear can try to climb slippery surfaces, but it can slide off. On a very slippery surface, it slides off completely. The slide can keep its momentum and make the bear tumble down. Some ragdoll physics is good, but the game must run on very low-end computers. | Mikey, 2026-11-14 |
| R12 | There is no fall damage as such. Instead, the bear can come apart as a real teddy bear would, for example lose limbs. Lost limbs do not mean death. A bear without legs can still crawl and climb. | Mikey, 2026-11-14 |
| R13 | Gamepad first. Mikey wants to sit and use only a gamepad. Button combos or a dev menu are OK. | Mikey, 2026-11-14 |
| R14 | The outer edge of a zone is a danger zone. The player can go into it a short distance. If the player stays too long or goes too far, the bear can die. Ideas: a thick cloud of dark or strangely coloured smoke that moves into and out of the world in procedural shapes; goo that traps the bear; lava that burns it; or a mix. It must be different from the circle of Fortnite. Later, a catapult can send the player to another zone. | Mikey, 2026-11-14 |
| R15 | The game is **not** going for a PS1 look. It renders at full 1080p. It does not need to look better than a PS1 game upscaled to 1080p, so it does not need high-resolution textures or many polygons. Performance aim: if a computer runs a well-made PS1 PC port or decomp (for example Silent Hill) at 60 fps and 1080p, it should also run Broken Friends. The visual style is still open. | Mikey, 2026-11-14 |
| R16 | For now, when the bear dies, it starts again at the start point of the zone. | Mikey, 2026-11-14 |
| R17 | The bear looks like an old, classic teddy bear (Mikey's reference photos: a jointed mohair bear with felt pads, a stitched nose and button eyes). It can tear, lose stuffing, and get wet fur. It feels soft, plush and a little furry, with simple shapes and parts that move easily. | Mikey, 2026-11-14 |
| R18 | The bear's animation is procedural. The engine makes the movement from the surface (for example how the bear climbs onto a wall) and from the limbs that the bear still has: with one leg it hops, with one arm it climbs less well and only on less steep surfaces. Mikey asks Claude to choose the method. | Mikey, 2026-11-14 |
| R19 | No heat shimmer. It did not look good, and the game is faster without it. | Mikey, 2026-11-14 |
| R20 | A jump up the wall costs stamina. The jog costs stamina too. The amount of stamina stays as it is for now. | Mikey, 2026-11-14 |
| R21 | There is a let-go button for climbing. | Mikey, 2026-11-14 |
| R22 | Claude must not ask Mikey technical questions about play sessions. The game records everything Claude needs (a diagnostics system). If a new technical question comes up, Claude adds a test to the diagnostics instead of asking. Mikey gives notes about feel and taste only. | Mikey, 2026-11-14 |
| R23 | Procedurally generated obstacles of many kinds, inspired by Fall Guys but made for one player. Some can rip limbs off. Some help the player, for example vanishing platforms. Obstacles can be part of the world, for example a floor that breaks apart and drops the bear into a cave. | Mikey, 2026-11-14 |
| R24 | The world has water: rivers, ponds and waterfalls, with much variety, because the world is procedural. Waterfalls can be very tall or very wide. Water can have different colours and viscosities. Some water is easy to swim in, and some is more difficult. Generally, the bear can swim. The game must stay fast (R5). | Mikey, 2026-11-15 |
| R25 | Start demo 2 (caves and water) now, in parallel with the tuning of demo 1. Mikey wants to see water and caves soon. | Mikey, 2026-11-15 |
| R26 | Research goes in the Workshop Wiki (`nowmichaelclark/hub`), not in this repo. Wiki articles can link to each other. The repo keeps the specs, the decisions and the agenda. | Mikey, 2026-11-15 |
| R27 | Sessions have seven types: Builder, Speed, Fix, Tune, Hygiene, Research and Bird's-eye. One session runs at a time, or two or three when `/cycle start` starts them: at most one code session (Build, Fix, Tune), Research and Hygiene beside it, and Speed and Bird's-eye always alone (changed 2026-11-29). `/cycle start` (or "continue the queue") keeps going until Mikey stops it. It starts every session of a run on Mikey's own turn (the app allows no other), and when a session ends it sends the next one "go" (2026-12-01). Two sessions run at once when one is heavy (Build, Fix, Tune, a research lab), three when all are light (2026-11-30). They run in a cycle: Builder, Speed, Fix, Hygiene, Mikey's play, Tune, Bird's-eye. The Research session runs while the cycle waits. A Fix session (bugs) can run at any time (skill `/cycle`). | Mikey, 2026-11-15; 2026-11-29; 2026-11-30; 2026-12-01 |
| R28 | The play gate: when two play rows are ready for Mikey, the Builder session starts no new feature row. It can finish the rows of a play row that is ready, and it can make tools. The other sessions can run. The gate opens after Mikey plays. | Mikey, 2026-11-15 |
| R29 | We make tools for Claude during the whole project: tools to test, to see, to measure and to make things. A session uses a tool and makes it better when the tool is weak. It is OK if Mikey finds a bug first; the session then also adds a check for that kind of bug (`tools/README.md`). Skills too: a session writes or updates a skill when it follows the same procedure the second time (2026-11-30). | Mikey, 2026-11-15; 2026-11-30 |
| R30 | A steep river step that is not a fall is a white cascade (S-248). Other cascade colours can come later. | Mikey, 2026-11-29 |
| R31 | The status pages of Broken Friends and Ballad Falls have the same shape: "Phase", "Next session", "Waits on Mikey", then the work tables. Both projects keep a "Decided against" list (here, below). Both status pages are called `QUEUE.md` (here `plan/QUEUE.md`, was `STATE.md`). Each project keeps its own row numbers. There is no handoff file: "Next session" and the commit messages carry what the next session needs. | Mikey, 2026-11-30 |
| R32 | Sessions do not stop on safe prompts or on checks that do not apply. `.claude/settings.json` allows the repo's checks and tests, read-only git and gh, commit, push and opening a PR; a force push still asks. The `/cycle start` conductor tells Mikey at once when a session shows no activity for about 15 minutes. When CI was green on an earlier commit and the commits since then change only docs, a session stops waiting and says why. Same in Ballad Falls. | Mikey, 2026-11-30; 2026-12-01 |
| R33 | Landscape first: plain worlds that are interesting to move, climb and swim in, from real geology. Decoration is not variety; small things stay. | Mikey, 2026-12-26 |
| R34 | Landscapes have their real size; only the play area is limited. A land can be 1,800 m from low to high, if the speed holds. | Mikey, 2026-12-27 |

## Decided against

Ideas that Mikey said no to, so that no session opens them again.

| Idea | Why not | Signed |
|---|---|---|
| Planets, a red sun, giant skeletons | Decoration | Mikey, 2026-12-26 |

## Proposed, Mikey must decide

- **Renderer:** Mobile. Compatibility if Mobile fails.
- **Terrain renderer:** Terrain3D. Our own clipmap if Terrain3D fails.
- **Versions:** Godot 4.7.1 and `godot` 0.5.x, both pinned.
- **Demo zone:** 2 × 2 km. The biome is scorched highlands.
- **Camera:** third person.
- **Art:** no imported art in demo 1. Code makes all art.
- **Visual style:** still open. A later Bird's-eye session proposes options
  inside the R15 budget.
- **Erosion filter:** keep the MPL-2.0 port for now. Write our own
  erosion simulation later, for the dynamic world (avalanches, sand,
  runtime erosion). That is a different tool from the filter.
- **The recipe** (`recipe.md`, S-210): four questions with a
  recommended option each: how different two zones are, if the seed
  changes how the bear plays, if a zone can have none of a thing, and
  when the work starts.
- **Zone edge for demo 1:** the smoke edge only. Goo and lava come
  later.
