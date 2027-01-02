# The game: what the build is now

This folder is the Godot 4.7.1 project. The game logic is in Rust, in
`../rust/`. This file tells what the build has, how to build it and
what it assumes.

## What the build has

The build has these parts. Each file tells how its part works today.
Read only the files that your row touches.

| Part | File | What it has |
|---|---|---|
| The world | `systems/world.md` | The Rust workspace, the scorched-highlands generator, `BfTerrain`, `BfScatter`, `BfViewDistance`, `BfAtmosphere`, `BfSmokeEdge` |
| Caves | `systems/caves.md` | The cave layer in `bf-worldgen` and `BfCaves` |
| Cave water | `systems/cave-water.md` | Pools, streams and falls in the caves (`cave_water.rs`, `BfCaveWater`) |
| Special cave rooms | `systems/cave-rooms.md` | Lakes, rimstone, crystals, canyons, sponges and ribs in seeded zones (`caves/forms.rs`); the light, stars and giant pillars of big caverns |
| Rock forms | `systems/rocks.md` | Arches, mesas, hoodoos and other rock forms from distance fields, `BfRocks` |
| Water | `systems/water.md` | `BfWater`: lakes, ponds, rivers and falls |
| Water look | `systems/water-look.md` | The look of lakes, ponds and rivers: depth colour, shore wash, plumes, foam where falls land, one look from a lake down its river |
| Swimming and diving | `systems/swimming.md` | The bear in water: controls, strokes, floating limbs, `BfUnderWater` (the view under water) |
| The rope that stays behind | `systems/rope-left.md` | The bear leaves its rope and spike somewhere, and comes back to it |
| Lost limbs | `systems/sewing.md` | The button that puts a limb back on, and the moves for it |
| The bear | `systems/bear.md` | `BfBear`, climbing, `BfBearModel`, the animation, limbs and gaits, tumbles and torn seams, `BfFollowCamera` |
| When the bear fails | `systems/bear-fails.md` | Dust, stuffing, open seams and stitches: `BfBearPuffs`, `show_wounds` |
| Obstacles | `systems/obstacles.md` | Obstacles as data |
| Debug and test tools | `systems/debug-tools.md` | `BfDevMenu`, `BfTestRunner`, `BfAutoplay`, `BfDebugOverlay`, `BfFlyCamera`, `BfRecorder` |
| Look tour and checks | `systems/check-tools.md` | `BfLookTour`, `BfMouthCheck`, `BfSwimCheck` |
| Replay | `systems/replay.md` | The replay tape of the bear and `BfReplay` (S-124) |
| Music and cutscenes | The top of `music.rs` and `cutscene.rs` | `BfMusic` plays Ballad Falls live, `BfCutscene` plays a Bent Fables scene from `cutscenes/` |

When you add a new part, give it a file in `systems/` and a line here.
The choices that Mikey can change are in `assumed.md`.

- **`main.tscn`** is the start scene: atmosphere, terrain, water,
  caves, obstacles, scatter, bear, cameras, overlay and recorder.

## Play the latest build (Mikey)

GitHub builds the game after each push to `main`. You do not need
Rust or the Godot editor.

1. Open https://github.com/nowmichaelclark/brokenfriends/releases/tag/game-latest
2. Download `broken-friends-linux.zip` (about 40 MB). On Windows,
   download `broken-friends-windows.zip`.
3. Unzip it. On Fedora:
   `unzip -o ~/Downloads/broken-friends-linux.zip -d ~/Games`
4. Start the game. On Fedora:
   `~/Games/broken-friends-linux/BrokenFriends.x86_64`. On Windows,
   double-click `BrokenFriends.exe`.

`BUILD.txt` in the folder gives the commit of the build. To get a
newer build, do the steps again. Step 3 replaces the old files.

If the game does not start, run it from a terminal and send the text
that it prints to Claude. On Windows, run
`BrokenFriends.console.exe` to see the text.

## Send a playtest (Mikey)

1. Play. When something looks or feels wrong, tap Back on the gamepad
   (keyboard: F9). "Mark 1 saved." shows on the screen.
2. Quit the game (close the window).
3. Open the `playtests` folder next to the game. Attach the newest
   zip to the chat or to the next Claude Code session.
4. Optional: write notes about feel and taste. You can name marks,
   for example "at mark 3 the bear looked strange."

If the game crashed, start it one more time and quit. The game then
makes the zip of the crashed session.

## Controls

| Action | Keyboard and mouse | Gamepad |
|---|---|---|
| Move | W, A, S, D or the arrow keys | left stick |
| Jog | hold Shift | hold the right shoulder button |
| Jump | Space | bottom button (A) |
| Climb | move into a steep surface | move into a steep surface |
| Climb up, down, left, right | W, S, A, D | left stick |
| Hop up a wall (uses stamina) | Space | bottom button (A) |
| Jump off a wall | Space with S (away from the wall) | A with the stick away from the wall |
| Let go of a wall | C | B |
| Roll in a run; slide on a slope | C | B |
| Dive, go down in water | hold C | hold B |
| Come up in water | hold Space | hold the bottom button (A) |
| Throw the rope and hold on; let go to yank | left mouse button | hold the right trigger |
| Aim the rope | right mouse button | hold the left trigger |
| Plant the spike by hand | R | left button (X) |
| Go down the rope, over an edge | Q | X, with the spike planted |
| Go up the rope | E | top button (Y) |
| Leave the rope here (hold), or tie it on again | F | LB |
| Get a rope back that is far away | left mouse button, hold | hold the right trigger |
| Turn the camera | mouse | right stick |
| Release the mouse | Esc (click the window to hold it again) | |
| Dev menu | F10 | hold Back/Select for 0.6 s |
| Remove or give back a limb | 1 to 4, 0 | dev menu, Limbs page |
| Tumble: a small throw, a hard throw (dev) | 5, 6 | dev menu, Limbs page |
| Put a lost limb back on, near it (hold: all of them) | F | left shoulder button (LB) |
| Fly camera | F2 | dev menu, then the sticks and triggers |
| Debug overlay | F3 | dev menu |
| New zone | F4 | dev menu |
| Save playtest | | dev menu |
| Go to the next obstacle (dev) | F6 | dev menu |
| Caves on or off, go to the nearest cave mouth (dev) | | dev menu |
| Playtest mark | F9 | tap Back/Select |
| Stop the autoplay bot | Esc | Start |

All tuning values of the bear and the camera are in the Inspector
(select `Bear` or `FollowCamera`). The values of the animation are on
`Bear/Model`. The grip of each ground type is on `Terrain`. The
movement maths is in `rust/game/src/motion.rs` and
`rust/game/src/climb.rs`, with unit tests. The animation maths is in
`anim.rs` and `spring.rs`, with unit tests.

The ground colours are: pale ochre on flat ground, rust and ash bands
on rock (steeper than about 35 to 50 degrees), and pale sand in
riverbeds and lake beds. One plain texture and a colour map make them.
The ground just above a lake or a pond is darker: it is damp up to
0.6 m above the water (S-160).

## Preview images without Godot

Run this in `rust/`:

```
cargo run --release -p bf-worldgen --example preview -- --seed 1 --seed 7 --seed 42
```

For each seed, the tool writes five PNG images into `rust/preview/`: a
height image, a map with shadows, the same map with the water, a view
from the air, and a view from the eyes of the bear. It also writes images of the caves: a map of the
cave graph (`seed_N_caves_map.png`), four horizontal slices through
chambers (`seed_N_caves_yH.png`), and for each system a vertical slice
along the way from the mouth to the deepest chamber
(`seed_N_cave_S_path.png`) and through the hall
(`seed_N_cave_S_hall.png`). In the slices, rock is brown and open air
is pale. Cave air is dark blue where it sees no sky and yellow where
it sees the sky. It also prints the time, the height range and
the parts of the zone that the bear can walk (less than 35 degrees) or
must climb (more than 50 degrees). In the cloud container, one zone
takes 2.3 s (release) or 2.8 s (dev build in the game).

## Change the generator

Select the `Terrain` node. The Inspector shows the generator values
(relief, ridge wavelength, erosion strength and more). Change a value,
then push F4 in the game, or call `regenerate()`. More values are in
`HighlandsParams` in `highlands.rs`. Those need a new compile.

## Build and run on Fedora (for development)

1. Install Rust: `curl https://sh.rustup.rs -sSf | sh`. The build
   uses the pinned version in `rust/rust-toolchain.toml` (1.97.0).
2. Download Godot 4.7.1 (standard version, not .NET) from
   godotengine.org. Put the program on your `PATH` with the name
   `godot`.
3. Install the pinned Terrain3D addon (v1.1.0):
   `tools/install-terrain3d.sh`. The script needs `curl` and `unzip`.
4. Build the library: `cd rust && cargo build`. The first build takes
   some minutes.
5. Open the editor: `godot --path game -e`. The first start imports
   the addon files.
6. Push F5 to start the game.

## Build and run on Windows (for development)

1. Install Rust from rustup.rs. Use the default MSVC toolchain. The
   installer also offers the Visual Studio Build Tools. Install them.
2. Download Godot 4.7.1 (standard version) from godotengine.org.
3. Install the pinned Terrain3D addon:
   `powershell -ExecutionPolicy Bypass -File tools\install-terrain3d.ps1`
4. Build the library: `cd rust`, then `cargo build`.
5. Start Godot. Import and open `game\project.godot`.
6. Push F5 to start the game.

## Fast changes

1. Install bacon one time: `cargo install --locked bacon`.
2. In `rust/`, run `bacon`. It builds the library after each save.
3. Click the Godot editor. The editor loads the new library.
4. Push F5.

Each tuning value is an `#[export]` field. Change it in the Inspector.
While the game runs, select the node in the Remote scene tree. If you
change the fields or the base class of a Rust class, restart the
editor.

**Rebuild times.** In the cloud container (4 cores), the first build
takes 1 min 42 s. A build after a change in `bf-game` takes about 2 s.
Mikey does not build on his laptop (decision R10).

## Tests

- In `rust/`: `cargo fmt`, `cargo clippy --workspace --all-targets`
  and `cargo test`.
- Recorder test without a window:
  `godot --headless --path game --quit-after 1500 -- --bf-record`.
  The zip goes to the Godot user folder (`playtests/`).
- Load test without a window:
  `godot --headless --path game --quit-after 300`. On a new clone, run
  `godot --headless --path game --import` one time before this.
- Water view test without a window (the times are not valid):
  `godot --headless --path game -- --bf-test=water-view`.
- Look tour (needs a window and a GPU; `tools/look-tour.sh` runs it on the Intel GPU
  and makes contact sheets): `-- --bf-test=look-tour --bf-look-out=DIR`. Options:
  `--bf-look-seeds=1,7,42`, `--bf-look-kinds=deep_chamber,wide`; one place:
  `--bf-look-at=seed,x,z,yaw,pitch`, `--bf-look-mark=DIR,N`; parts off: `--bf-look-hide=fog,dust`.
- Swim check without a window (about 3 min for 3 seeds; floats, gets out,
  dries, dives):
  `godot --headless --path game --fixed-fps 60 -- --bf-test=swim-check --bf-swim-seeds=1,7,42`.
- Autoplay tour without a window (about 15 s for one seed):
  `godot --headless --path game --fixed-fps 60 -- --bf-autoplay=tour --bf-autoplay-seeds=7`.
  `tools/check.sh` runs it too.
- CI (`.github/workflows/ci.yml`) runs `fmt`, `clippy` and `test` on
  each push. CI does not start Godot.
- The game build (`.github/workflows/game-build.yml`) builds the Rust
  library for Linux and Windows. Then Godot exports the game with
  `export_presets.cfg`. A smoke test starts the Linux build headless
  and checks that it makes a zone. A second run with `--bf-record`
  checks that the recorder writes a zip with `report.md` next to the
  game. Then the autoplay bot plays the tour on seeds 1, 7 and 42,
  headless. The build fails if the game crashes, prints an error, if
  the bear falls through the ground, or if the camera clips pass 10. The stuck and climb loop counts
  show as notes on the run. The zips go on the `game-latest` release.
- Each night (`.github/workflows/nightly-autoplay.yml`), the bot
  wanders for 6 minutes on each of 8 seeds with the latest Linux zip.
  The report goes on the `game-latest` release as
  `autoplay-nightly.md` (plain worlds) and `autoplay-nightly-seeded.md`
  (the worlds of play). A second job runs the world audit on 50 seeds
  and puts `audit-nightly.md` there.
- To export by hand: build with `cargo build --release`, copy
  `libbf_game.so` from `rust/target/release/` to `rust/target/debug/`,
  run `godot --headless --path game --import`, then
  `godot --headless --path game --export-release "Linux" ../build/linux/BrokenFriends.x86_64`.
  The import run can crash when it quits; the import is still
  complete.

## Assumed (Mikey can change these)

The list is in `assumed.md`. Add a line there when you build a choice that the plans do not make.
