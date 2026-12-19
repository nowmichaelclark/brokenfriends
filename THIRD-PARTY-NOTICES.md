# Third-party notices

Broken Friends has the MIT licence (see `LICENSE`). The items below
have a different licence or come from a different author.

## Erosion filter (one source file, MPL-2.0)

`rust/worldgen/src/erosion_filter.rs` has the Mozilla Public License
2.0 (https://mozilla.org/MPL/2.0/). The licence applies to this file
only. If you change this file and distribute the game, you must make
the source of this file available under the same licence.

The file is a port of:

- **Rune Skovbo Johansen**, "Advanced Terrain Erosion Filter" (2025).
  Shadertoy: https://www.shadertoy.com/view/wXcfWn. Blog:
  https://blog.runevision.com/2026/03/fast-and-gorgeous-erosion-filter.html
- through the CPU code of the **`bevy_erosion_filter`** crate, version
  0.3.0 (MPL-2.0).
- Earlier work: **Fewes**, "Terrain Erosion Noise" (2023), and
  **Clay John**, "Eroded Terrain Noise" (2020).

## Terrain3D (addon, MIT)

The install scripts in `tools/` download Terrain3D v1.1.0 by Cory
Petkovsek and Roope Palmroos (https://github.com/TokisanGames/Terrain3D).
The addon is not in this repo.

`rust/game/src/terrain_light.gdshader` is made from the "minimum" and
"lightweight" shaders of Terrain3D v1.1.0. Terrain3D has the MIT
licence: Copyright (c) 2023-2026 Cory Petkovsek, Roope Palmroos, and
Contributors.

## godot-rust (crate, MPL-2.0)

`bf-game` uses the `godot` crate (https://github.com/godot-rust/gdext)
without changes.

## Bent Fables test scene (pictures)

`game/cutscenes/` holds a test scene from Bent Fables (MIT, same author)
with two pictures:

- A waterfall in fall woods near Cleveland, Georgia, photo 14067412 by
  Cole Kitchen (https://www.pexels.com/photo/14067412/), Pexels licence.
  Cropped to 4:3 and made grey. `game/cutscenes/assets/bg-georgia-woods/`.
- Kurdish Man smoking a pipe by Max Karl Tilke (1920; National Museum of
  Georgia), https://commons.wikimedia.org/wiki/File:Kurd_Man.png, public
  domain. Cut into parts and made black and white.
  `game/cutscenes/assets/kurd-man/`.

