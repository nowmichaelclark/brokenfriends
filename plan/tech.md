# How the game is built

Status: in use. Written 2026-11-13, changed for demo 2 on 2026-11-15,
made to agree with the build on 2026-12-22 (S-207). Items marked
**proposed** need a "yes" from Mikey (see `decisions.md`). What each
part does now is in `game/README.md` and `game/systems/`.

## The structure (Option A, chosen by Mikey)

- **Surface.** Rust makes a heightmap. A heightmap is a grid of
  ground heights. A clipmap draws it. A clipmap is a set of rings
  around the camera. The rings near the camera have the most detail.
  This is the least expensive smooth terrain, and it makes the
  mountains.
- **Caves (demo 2, `demo-2.md`).** Caves are a separate layer of
  smooth voxels. Rust makes a seeded graph of chambers and tunnels and
  computes a signed distance field (SDF) from it when a chunk needs
  it. The SDF is not stored. An SDF gives the distance to the nearest
  surface at each point. Rust makes meshes from the SDF near the
  player (with Surface Nets, 32 m chunks, 1 m voxels) and gives them
  to Godot. Big chambers also get coarse far walls (4 m voxels). Each cave mouth is a hole in the Terrain3D surface (the
  hole bit of the control map), and a cave mesh fills the rim.
- **Water (demo 2).** The drainage step gives lakes, ponds and wet
  rivers with seeded levels and looks. Rust puts all bodies into tiles
  of 1024 m, with the water depth and the flow in the vertex data. The
  water shader reads no screen or depth texture.
- **Zones.** The world is not endless. It is a set of finite zones.
  Each zone is 2–8 km across, with its centre at the origin. The world
  seed and the zone number fully set the contents of a zone. Erosion
  runs on the full zone at one time, so the chunks have no seams.
- **Biome first.** The biome selects the height function. The height
  does not select the biome. Demo 1 has one biome, so blending between
  biomes comes later.

## Folders

```
game/                 Godot 4.7.1 project (Mobile renderer)
  addons/terrain_3d/  Terrain3D v1.1.0 (proposed). Not in git:
                      tools/install-terrain3d.sh downloads it.
  bf.gdextension      loads the Rust library, reloadable = true
rust/                 one Cargo workspace with one target/ folder
  worldgen/           bf-worldgen: Rust only, no Godot. Noise, biome
                      height functions, erosion, drainage, water,
                      falls, caves (caves/), rock forms (rocks/), the
                      recipe of a zone, the world audit (audit/) and
                      the mesh code. Unit tests and a preview tool
                      that writes PNG images.
  game/               bf-game: the GDExtension (a cdylib). Player,
                      camera, terrain bridge, water, falls, caves,
                      rocks, scatter, obstacles, music, cutscenes, the
                      recorder, the bot and the test tools.
```

`bf-worldgen` does not use Godot. To test the generation without
Godot, run `cargo run --release -p bf-worldgen --example preview --
--seed 7` in `rust/`. In about 5 seconds, it writes a heightmap image,
a shaded-relief image and two views into `rust/preview/`.

## Fast changes in Rust

Mikey wants the game logic in Rust from the start. These items keep
the changes fast.

**The loop:**
1. In a terminal, run `bacon` (or `cargo watch -x build`).
2. Save a `.rs` file. The build starts automatically.
3. Click the Godot editor. The editor loads the new library
   (`reloadable = true`, Godot 4.2 and later).
4. Push F5. The game starts with the new code.

**Most changes need no compile.** Each tuning value is an `#[export]`
field. Examples: walk speed, jump height, climb stamina, fog density,
noise octaves. Change the value in the Inspector. While the game runs,
use the Remote scene tree.

**Build settings** (in `rust/Cargo.toml`):

```toml
[profile.dev]
opt-level = 1
debug = "line-tables-only"   # faster links, still readable panics

[profile.dev.package."*"]
opt-level = 3                # godot, noise etc.: optimized once, cached

[profile.dev.package.bf-worldgen]
opt-level = 3                # generation must be fast even in dev

[profile.release]
lto = "thin"
codegen-units = 1
strip = true
```

**Notes:**
- There are two crates. Thus, a change to the gameplay compiles only
  `bf-game`, not the generator.
- On x86-64 Linux, Rust uses the fast `lld` linker by default (since
  version 1.90). The `mold` linker is optional. Measure before you
  change the linker.
- The first build compiles all of `godot` and takes some minutes.
  Small changes after that take a few seconds (`game/README.md`,
  "Rebuild times").
- Hot reload has limits. If you change the fields or the base class of
  a class, restart the editor (Project → Reload Current Project).

## Speed of generation (ideas from TanTan)

TanTan's video "500 million voxels/sec" names four methods. These
apply to our generation:

- **Bound checks.** Before a block is meshed, find the smallest and
  largest value that the SDF can have in it. If the block is fully
  solid or fully empty, skip it. This is very useful for the caves.
- **Noise up-sampling.** Calculate expensive, slow-changing noise
  (ridges, domain warp) on a coarse grid, for example every 4 to 8 m.
  Interpolate between the grid points. Calculate only the fine detail
  at full resolution.
- **Noise cache.** Calculate each noise field one time for each zone.
  Let all steps use the same result.
- **RLE columns.** RLE (run-length encoding) stores each column as a
  list of runs, for example "solid from 0 to 120 m, air to 135 m,
  solid to 300 m." This suits our caves: the surface is a heightmap,
  and each column stores its cave spans.

Zone generation takes about 5 s now on GitHub's computers (4.9 to 5.2 s
on 50 seeds, nightly audit of 2026-12-22). That is OK for a load. These methods become important for caves and
for changes while the game runs.

## Calls from Rust to Terrain3D

godot-rust has typed bindings for Godot's own classes only. Terrain3D
is a different extension. Thus, Rust calls Terrain3D methods by name
(`Object::call`).

Rust makes the heightmap as a Godot `Image` with 32-bit float values
(`FORMAT_RF`). Then Rust calls `Terrain3D.data.import_images([height,
null, null], corner, 0.0, 1.0)`. The corner is the world position of
the first sample. S-101 tested this with Terrain3D v1.1.0. A region is
one square tile of Terrain3D data. A zone of 2048 samples uses 2 × 2
regions of size 1024. All of these calls are in
`rust/game/src/terrain.rs`.

**Holes for cave mouths (demo 2).** The second image of
`import_images` is the control map. It is a `FORMAT_RF` image, but
each pixel holds the bits of a 32-bit integer, not a float. Bit 3 is
the hole bit: write `1 << 2` into the bits of the float. The light
terrain shader already draws no ground at a hole. In Terrain3D v1.1.0
the collision gets NaN heights at holes, and Godot's Jolt makes holes
from NaN, so a hole cell has no ground collision. To open a hole while
the game runs, call `data.set_control_hole(position, true)`, then
`data.update_maps()`.

If this is too difficult, use the fallback: our own clipmap. It is a
few ring meshes and a shader that reads a height texture. Rust owns
all of it. This is more work, but it removes the C++ dependency.

## Rules for speed

- **Renderer.** Use Mobile (proposed). On integrated graphics, it is
  lighter than Forward+. If the Intel Vulkan driver fails, use
  Compatibility. Do not use SDFGI, volumetric fog or SSR. Mobile does
  not have them.
- **The detail budget (R15).** Render at full 1080p. Do not use a low
  internal resolution. The game does not need to look better than a
  PS1 game upscaled to 1080p. Thus, use low-poly meshes, small
  textures and simple lighting where that saves time. This is a
  budget, not a style. Do not add PS1 effects (vertex snapping,
  affine warping, dithering) unless Mikey asks for them.
- **Performance aim (R15).** If a computer runs a well-made PS1 PC
  port or decomp (for example Silent Hill) at 60 fps and 1080p, it
  must also run Broken Friends.
- **Time for each frame.** The limit is 16.6 ms in total. Terrain gets
  4 ms at most. Scatter gets 4 ms at most. All other work gets 5 ms at
  most. Demo 2 adds targets for the worst view on Intel UHD: water
  1.0 ms, waterfalls 0.8 ms, caves 1.5 ms inside and 0.3 ms outside
  (the table in `demo-2.md`).
- **No depth prepass in Mobile.** Godot's Mobile renderer has no depth
  prepass. Thus each transparent layer (water, mist, smoke) is shaded
  in full on top of the ground. Keep transparent layers few and cheap.
- **Water shaders read no screen texture and no depth texture.** A
  screen-reading shader makes Godot copy the full screen. Rust bakes
  the water depth into the vertices instead.
- **Caves.** Cave meshes cast no shadows. The cave shader darkens the
  ambient light and the sun with a baked sky visibility (`AO` and
  `AO_LIGHT_AFFECT`). The Mobile renderer allows 8 omni and 8 spot
  lights for each mesh.
- **Draw calls.** Use a few hundred at most. A draw call is one
  request to the GPU to draw an object. Draw each repeated rock and
  shrub with MultiMesh (one draw call for many copies). Use visibility
  ranges to remove far props.
- **Shadows.** Use one sun with 2 cascades. Set the shadow distance to
  about 100 m. Turn off soft shadows. Use a shadow map of 2048 pixels:
  4096 costs about 5 ms more on Intel UHD Graphics (S-139).
- **The terrain shader.** Use the light terrain shader
  (`terrain_light.gdshader`). The default shader of Terrain3D costs
  about 25 ms more at 1080p on Intel UHD Graphics (S-139). Near the eye the
  mesh of the terrain is halved two times (`relief_rings`), for the shape of
  the ground of each rock (`ground_relief.rs`).
- **No sky map in each pixel.** Use a flat ambient colour and no sky
  reflections. Do not change a sky value each frame: each change draws
  the sky light map again.
- **Measure on the Intel GPU.** On Mikey's playtest laptop, start the
  game with `--gpu-index 0` (Intel UHD Graphics). Godot's
  `--gpu-profile` prints the GPU time of each render pass. See
  the wiki article "Integrated GPU speed" (`wiki/Broken Friends/` in `nowmichaelclark/hub`) for the method.
- **Threads.** Run generation and meshing on Rust worker threads
  (`rayon`). The main thread only receives finished data.
- **The haze is the draw distance.** The smog hides all objects more
  than a few hundred metres away. Thus, the look and the speed limit
  are the same decision.
- **Debug overlay (F3).** It shows fps, frame time in ms, draw calls,
  primitives and video memory. The data comes from the `Performance`
  singleton of Godot.

## Builds on GitHub

Mikey plays builds that GitHub makes (decision R10). The workflow
`.github/workflows/game-build.yml` does these steps after each push to
`main` that changes `rust/`, `game/`, `tools/` or the workflow:

1. Build the Rust library in release mode on Linux and on Windows.
2. Install the pinned Terrain3D addon.
3. Export the game for Linux and Windows with Godot 4.7.1 and
   `game/export_presets.cfg`.
4. Start the Linux build headless. Make sure that it makes a zone and
   that the recorder writes a zip.
5. Play the autoplay tour on seeds 1, 7 and 42.
6. Put the two zips on the `game-latest` release.

The editor loads the library from the debug path. Thus, the workflow
copies the release library to `rust/target/debug/` before the import.
If the editor cannot load the library, the export loses the Rust
classes.

## Tests in Claude Code

Cloud containers usually have no GPU, and some have no Vulkan.
- To check that the game loads, use `--headless`.
- To make screenshots with the Mobile renderer, use the Mesa software
  Vulkan driver (lavapipe, `mesa-vulkan-drivers`) and a virtual screen:
  `GODOT=PATH xvfb-run -a -s "-screen 0 1920x1080x24" tools/look-tour.sh`.
  Build the library first (`tools/look-tour.sh` says how) and run
  `godot --headless --path game --import` one time. A 30-view tour of
  two seeds takes about 6 min on 4 cores. The pictures use the Mobile
  renderer, but speed numbers mean nothing.
- Lavapipe does not protect memory. A shader that reads outside an array
  crashes it (signal 11 in an `llvmpipe` thread). A GPU is not safe
  either (corrected): without `robustBufferAccess`, such a read is
  undefined and can end the program [checked: Vulkan Guide, "Robustness",
  https://docs.vulkan.org/guide/latest/robustness.html, 2026-12-22]. So
  clamp each array index in a shader, also
  where the value is masked later (`region_map_index` in
  `terrain_light.gdshader`).
- The old way, `--rendering-method gl_compatibility`, looks different
  from Mobile. If you use it, write that in the summary.
- Measure speed only on Mikey's laptops.

## Crates

| Need | Crate |
|---|---|
| Godot bindings | `godot`, pinned to 0.5.5. Change it only together with the Godot version. |
| Music | `dlcore`, the audio core of Ballad Falls, pinned to a commit (`BfMusic`) |
| Cutscenes | `bentfables`, the scene player of Bent Fables, pinned to a commit (`BfCutscene`) |
| Noise | our own gradient noise in `bf-worldgen` (`noise.rs`). It has derivatives and gives the same bits on all computers. |
| Erosion look | our port of the erosion filter by Rune Skovbo Johansen (`erosion_filter.rs`, MPL-2.0, from the CPU code in `bevy_erosion_filter`) |
| Threads | `rayon` |
| Maths | `glam` for the vectors of the climb maths (`climb.rs`). `detmath.rs` has `sin`, `cos` and `exp` that give the same bits on all computers. |
| SDF meshes: the bear and the caves | `fast-surface-nets` 0.2 (MIT or Apache-2.0, checked on crates.io on 2026-11-15) |
| Preview images | `image` (dev dependency only) |
| Playtest files (JSON) | `serde`, `serde_json` (MIT or Apache-2.0) |

## More to read

- Erosion filter: https://blog.runevision.com/2026/03/fast-and-gorgeous-erosion-filter.html
- Terrain3D: https://github.com/TokisanGames/Terrain3D
- The research for demo 2 (water and caves) is in the Workshop Wiki,
  folder `wiki/Broken Friends/`: https://github.com/nowmichaelclark/hub
- The godot-rust book: https://godot-rust.github.io/book/
- Sebastian Lague, hydraulic erosion: https://www.youtube.com/watch?v=eaXk97ujbPQ
- World generation in Veloren (Rust, GPL licence; read it, do not copy it): https://blog.jsbarretto.com/post/veloren
