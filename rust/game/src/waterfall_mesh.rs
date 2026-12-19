//! The meshes of the waterfalls (S-165, `plan/demo-2.md`, "Waterfalls").
//! This module has no Godot code, so it has unit tests.
//! `crate::waterfall::BfWaterfalls` gives the meshes to Godot.
//!
//! Each tile of the zone (as in `water_mesh.rs`) gets two surfaces:
//!
//! - The **curtain**: a sheet that follows the path of each fall and
//!   lies on the water or a little above the ground. Each row is only as
//!   wide as the channel: it ends where the bank rises above the water,
//!   and its edge goes into the bank, so the terrain gives it a clean
//!   edge (2026-12-19: a ragged mask over the bank looked torn). It draws
//!   opaque with an alpha scissor, so it needs no blending. The vertex
//!   data is: `COLOR.rgb` the deep colour (linear), `COLOR.a` the cover
//!   (1 on the sheet, 0 at an edge in the open air and upstream of the
//!   lip), `UV` (the place across the fall in metres from the middle,
//!   the distance along the fall in metres), `UV2` (the speed of the
//!   water in m/s plus 100 for a glowing fall, the length of the fall in
//!   metres plus 1000 for a thick fall).
//! - The **effects**: one foam quad on the pool of each fall, the splash
//!   particles and the mist cards. They draw blended. A splash and a mist
//!   card has 4 vertices at one place: the shader makes the card face the
//!   camera and moves it (no particle system). The vertex data is:
//!   `COLOR.rgb` the tint, `COLOR.a` the size in metres, `UV` the corner
//!   (-1 to 1), `UV2` (the kind: 1 foam, 2 mist, 3 splash, plus 10 for a
//!   glowing fall; a seed from 0 to 1).

use bf_worldgen::water::Water;
use bf_worldgen::waterfalls::{FallFeature, Waterfall};
use bf_worldgen::HeightMap;
use std::collections::HashMap;

/// The kinds of effect cards (`UV2.x` of the effects surface).
pub const KIND_FOAM: f32 = 1.0;
pub const KIND_MIST: f32 = 2.0;
pub const KIND_SPLASH: f32 = 3.0;

/// `UV2.y` of the curtain has this added for a thick fall.
pub const THICK_FLAG: f32 = 1000.0;

/// `UV2.y` of the curtain has this added for a vertex of the back
/// layer: a second sheet just behind the front one gives the water some
/// thickness (2026-12-19, Mikey: the falls need more volume).
pub const BACK_FLAG: f32 = 5000.0;

/// `UV2.x` of the curtain has this added for a glowing fall.
pub const GLOW_SPEED_FLAG: f32 = 100.0;

/// `UV2.x` (the kind) of an effect card has this added for a glowing
/// fall.
pub const GLOW_KIND_FLAG: f32 = 10.0;

/// The settings of the fall meshes.
#[derive(Clone, Debug, PartialEq)]
pub struct FallParams {
    /// The size of one tile (as for the water meshes), in metres.
    pub tile_m: f32,
    /// The distance between two rows of the curtain, in metres.
    pub row_m: f32,
    /// The distance between two columns of the curtain, in metres.
    pub column_m: f32,
    /// The curtain reaches this far upstream of the lip, in metres.
    pub lip_overlap_m: f32,
    /// The curtain lies this far above the ground, in metres, where the
    /// ground is higher than the water.
    pub ground_offset_m: f32,
    /// A row of the curtain goes across the channel until the ground is
    /// this much higher than the water there, in metres: then it is a
    /// bank.
    pub bank_rise_m: f32,
    /// The edge of a row goes this far into the bank, in metres, and
    /// this far under the ground, so the terrain hides the end of the
    /// sheet.
    pub bank_reach_m: f32,
    pub bank_dive_m: f32,
    /// The width of the curtain at the lip, as a part of its width at the
    /// foot: the sides taper (S-248).
    pub lip_width_part: f32,
    /// The curtain goes on this far past the foot, in metres, a little
    /// under the water of the pool: it lands in the water (S-248).
    pub foot_overlap_m: f32,
    /// The curtain is this far under the pool level past the foot, in
    /// metres.
    pub foot_depth_m: f32,
    /// The lip of a fall is rounded: the sheet leaves the lip as water
    /// that falls with this speed forward, in m/s, so it curls over the
    /// edge in an arc and stands off the rock before it lands on it.
    pub lip_speed_mps: f32,
    /// The back layer of the curtain lies this far under the front
    /// layer, in metres (never closer than 0.1 m to the ground).
    pub back_gap_m: f32,
    /// The most mist cards of one fall.
    pub mist_max: usize,
    /// The most splash particles of one fall.
    pub splash_max: usize,
    /// The least splash particles of a fall that has splash.
    pub splash_min: usize,
    /// The mist cards and the splash particles move this far from their
    /// place, in metres, at the most. The box of a tile has this margin.
    pub effect_reach_m: f32,
}

impl Default for FallParams {
    fn default() -> Self {
        Self {
            tile_m: 1024.0,
            row_m: 1.0,
            column_m: 1.5,
            lip_overlap_m: 1.5,
            ground_offset_m: 0.5,
            bank_rise_m: 0.5,
            bank_reach_m: 1.0,
            bank_dive_m: 0.4,
            lip_speed_mps: 2.5,
            back_gap_m: 0.35,
            lip_width_part: 0.7,
            foot_overlap_m: 1.5,
            foot_depth_m: 0.15,
            mist_max: 8,
            splash_max: 64,
            splash_min: 32,
            effect_reach_m: 24.0,
        }
    }
}

/// The vertex data of one surface.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Surface {
    pub positions: Vec<[f32; 3]>,
    pub colours: Vec<[f32; 4]>,
    pub uvs: Vec<[f32; 2]>,
    pub uvs2: Vec<[f32; 2]>,
    pub indices: Vec<i32>,
}

impl Surface {
    fn quad(&mut self, centre: [f32; 3], rgb: [f32; 3], size: f32, kind: f32, seed: f32) {
        let base = self.positions.len() as i32;
        for (cx, cy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            self.positions.push(centre);
            self.colours.push([rgb[0], rgb[1], rgb[2], size]);
            self.uvs.push([cx, cy]);
            self.uvs2.push([kind, seed]);
        }
        self.indices
            .extend([base, base + 1, base + 2, base + 1, base + 3, base + 2]);
    }

    /// The same as `quad`, but the corners are in the world: a flat
    /// quad on the water.
    fn flat_quad(&mut self, centre: [f32; 3], rgb: [f32; 3], half: f32, kind: f32, seed: f32) {
        let base = self.positions.len() as i32;
        for (cx, cy) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            self.positions
                .push([centre[0] + cx * half, centre[1], centre[2] + cy * half]);
            self.colours.push([rgb[0], rgb[1], rgb[2], half]);
            self.uvs.push([cx, cy]);
            self.uvs2.push([kind, seed]);
        }
        self.indices
            .extend([base, base + 2, base + 1, base + 1, base + 2, base + 3]);
    }
}

/// The meshes of the falls of one tile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TileFalls {
    pub tile: (i32, i32),
    pub curtain: Surface,
    pub effects: Surface,
    /// The number of falls, splash particles and mist cards.
    pub falls: usize,
    pub splash: usize,
    pub mist: usize,
    /// The box around the tile, with the reach of the effects.
    pub aabb: ([f32; 3], [f32; 3]),
}

impl TileFalls {
    pub fn triangles(&self) -> usize {
        (self.curtain.indices.len() + self.effects.indices.len()) / 3
    }
}

/// Changes an sRGB colour part (0 to 1) to linear light.
fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// A seeded number from 0 to 1 for the effects of a fall.
fn rand(fall: u32, index: u32, salt: u32) -> f32 {
    let mut h = fall
        .wrapping_mul(0x9E37_79B1)
        .wrapping_add(index.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(salt.wrapping_mul(0xC2B2_AE35))
        ^ 0x27D4_EB2F;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h >> 8) as f32 / (1u32 << 24) as f32
}

/// The speed of the water of a fall, in metres each second. A thick
/// fall is slow.
pub fn fall_speed(f: &Waterfall) -> f32 {
    let speed = (4.0 + 0.5 * f.height_m).clamp(4.0, 14.0);
    if f.thick {
        speed * 0.3
    } else {
        speed
    }
}

/// The number of splash particles of a fall.
pub fn splash_count(f: &Waterfall, p: &FallParams) -> usize {
    if f.height_m < 2.0 {
        return 0;
    }
    let n = (12.0 + 2.0 * f.height_m).round() as usize;
    // A tall or wide fall has the full count.
    let n = if f.feature == FallFeature::Plain {
        n
    } else {
        n.max(p.splash_min)
    };
    n.min(p.splash_max)
}

/// The number of mist cards of a fall: 3 to 8. A thick fall and a low
/// fall have none.
pub fn mist_count(f: &Waterfall, p: &FallParams) -> usize {
    if f.thick || f.height_m < 4.0 {
        return 0;
    }
    ((2.0 + f.height_m / 6.0).round() as usize).clamp(3, p.mist_max.max(3))
}

/// Makes the meshes of all falls, one for each tile that has a fall.
pub fn build_falls(water: &Water, heights: &HeightMap, p: &FallParams) -> Vec<TileFalls> {
    let corner = water.size as f32 * 0.5 * water.spacing;
    let mut tiles: HashMap<(i32, i32), TileFalls> = HashMap::new();
    for f in &water.falls {
        let top = f.top();
        let tile = (
            ((top[0] + corner) / p.tile_m).floor() as i32,
            ((top[2] + corner) / p.tile_m).floor() as i32,
        );
        let t = tiles.entry(tile).or_insert_with(|| TileFalls {
            tile,
            ..TileFalls::default()
        });
        add_curtain(t, f, heights, p);
        add_effects(t, f, p);
        t.falls += 1;
    }
    let mut out: Vec<TileFalls> = tiles.into_values().collect();
    out.sort_by_key(|t| t.tile);
    for t in &mut out {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for v in t.curtain.positions.iter().chain(&t.effects.positions) {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        for k in 0..3 {
            lo[k] -= p.effect_reach_m;
            hi[k] += p.effect_reach_m;
        }
        t.aabb = (lo, hi);
    }
    out
}

/// Adds the curtain of a fall. It goes from `lip_overlap_m` upstream of
/// the lip to `foot_overlap_m` past the foot.
///
/// Each row lies across the path. It reaches out on each side until the
/// ground is `bank_rise_m` higher than the water there (a bank), or to
/// the half width of the fall. A side that ends at a bank gets one more
/// vertex `bank_reach_m` further out and `bank_dive_m` under the ground:
/// the terrain cuts the sheet along the bank, so the edge is clean. A
/// side that ends in the open air fades out (cover 0 at the last
/// vertex), so the shader gives it a soft, uneven edge.
///
/// A vertex lies `ground_offset_m` above the ground, but not above the
/// water level of its row where the ground is lower. It is never above the
/// level of the lip, never below the level of the pool, and never
/// higher than the vertex above it. The sheet starts `lip_overlap_m`
/// upstream of the lip, where the river water ends (the water mesh
/// leaves out the quads under the curtain); past the foot the sheet goes
/// a little under the pool (S-248). The sides taper: the
/// sheet is `lip_width_part` of its width at the lip.
fn add_curtain(t: &mut TileFalls, f: &Waterfall, heights: &HeightMap, p: &FallParams) {
    let top = f.top();
    let bottom = f.bottom();
    let colour = {
        let c = f.colour;
        [linear(c[0]), linear(c[1]), linear(c[2])]
    };
    let half = f.width_m * 0.5;
    // The inner columns, and one edge column on each side.
    let inner = ((f.width_m / p.column_m.max(0.25)).ceil() as usize + 1).clamp(3, 32);
    let columns = inner + 2;
    let span = p.lip_overlap_m + f.length_m + p.foot_overlap_m;
    let rows = ((span / p.row_m.max(0.25)).ceil() as usize + 1).max(2);
    let speed = fall_speed(f) + if f.glow { GLOW_SPEED_FLAG } else { 0.0 };
    let flag = if f.thick { THICK_FLAG } else { 0.0 };
    let base = t.curtain.positions.len() as i32;
    // The lowest y so far of each column: the curtain never goes up.
    let mut floor = vec![top[1]; columns];
    let ground_at = |x: f32, z: f32| heights.sample_world(x, z);
    // Two passes: the first finds how far each row reaches, the second
    // makes the vertices. A row reaches at least as far as the rows
    // before and after it, so one low sample on a bank does not cut a
    // notch into the edge (the edge goes into the bank, so a longer row
    // is hidden there).
    let mut extents: Vec<(f32, bool, f32, bool)> = Vec::with_capacity(rows);
    // The ground under each vertex of the front layer.
    let mut grounds: Vec<f32> = Vec::with_capacity(rows * columns);
    for pass in 0..2 {
        for row in 0..rows {
            let d = -p.lip_overlap_m + span * row as f32 / (rows - 1) as f32;
            let past = d - f.length_m;
            let (pos, dir) = if d < 0.0 {
                // Upstream of the lip: go back along the first segment.
                let (a, dir) = f.at_distance(0.0);
                ([a[0] + dir[0] * d, a[1], a[2] + dir[1] * d], dir)
            } else if past > 0.0 {
                // Past the foot: go on along the last segment.
                let n = f.path.len();
                let (a, b) = (f.path[n - 2], f.path[n - 1]);
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let len = (dx * dx + dz * dz).sqrt().max(1e-4);
                let dir = [dx / len, dz / len];
                ([b[0] + dir[0] * past, b[1], b[2] + dir[1] * past], dir)
            } else {
                // Along the fall: the direction is smoothed over 3 m of
                // the path, so the rows turn gently at a bend. (The path
                // turns by 45 degrees at a river cell, and rows that
                // turned at once made a sawtooth edge and creases.)
                let (here, _) = f.at_distance(d);
                let (a, _) = f.at_distance((d - 1.5).max(0.0));
                let (b, _) = f.at_distance((d + 1.5).min(f.length_m));
                let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
                let len = (dx * dx + dz * dz).sqrt();
                let dir = if len > 1e-3 {
                    [dx / len, dz / len]
                } else {
                    f.at_distance(d).1
                };
                (here, dir)
            };
            let side = [-dir[1], dir[0]];
            let level = pos[1].clamp(bottom[1], top[1]);
            // The taper of the sides.
            let along = (d / f.length_m.max(0.1)).clamp(0.0, 1.0);
            let taper =
                p.lip_width_part + (1.0 - p.lip_width_part) * along * along * (3.0 - 2.0 * along);
            let row_half = (half * taper).max(0.5);
            // The highest ground within 0.75 m across the fall and 0.5 m
            // along it: the sheet clears small bumps and the coarse triangles
            // of the far terrain. (Further along a steep fall, the ground up
            // the slope would lift it into the air.)
            let ground_near = |x: f32, z: f32| {
                [
                    (0.0f32, 0.0f32),
                    (0.75, 0.0),
                    (-0.75, 0.0),
                    (0.0, 0.5),
                    (0.0, -0.5),
                ]
                .iter()
                .map(|&(a, b)| {
                    ground_at(x + side[0] * a + dir[0] * b, z + side[1] * a + dir[1] * b)
                })
                .fold(f32::MIN, f32::max)
            };
            // How far the row reaches on each side, and if it ends at a bank:
            // ground that is `bank_rise_m` higher than the water.
            let reach = |sign: f32| -> (f32, bool) {
                let step = 0.5f32;
                let mut e = 0.0f32;
                while e < row_half {
                    let next = (e + step).min(row_half);
                    let (x, z) = (
                        pos[0] + side[0] * sign * next,
                        pos[2] + side[1] * sign * next,
                    );
                    if ground_at(x, z) > level + p.bank_rise_m {
                        return (e.max(0.5), true);
                    }
                    e = next;
                }
                (row_half, false)
            };
            if pass == 0 {
                let (left, left_bank) = reach(-1.0);
                let (right, right_bank) = reach(1.0);
                extents.push((left, left_bank, right, right_bank));
                continue;
            }
            let near_rows = row.saturating_sub(1)..=(row + 1).min(rows - 1);
            let (_, left_bank, _, right_bank) = extents[row];
            let left = near_rows
                .clone()
                .map(|r| extents[r].0)
                .fold(0.0f32, f32::max)
                .min(row_half);
            let right = near_rows
                .map(|r| extents[r].2)
                .fold(0.0f32, f32::max)
                .min(row_half);
            for (c, floor_y) in floor.iter_mut().enumerate() {
                // -1 is the left edge column, `inner` the right edge column.
                let (offset, edge, bank) = if c == 0 {
                    (-(left + p.bank_reach_m), true, left_bank)
                } else if c == columns - 1 {
                    (right + p.bank_reach_m, true, right_bank)
                } else {
                    let u = (c - 1) as f32 / (inner - 1) as f32;
                    (-left + (left + right) * u, false, false)
                };
                let (x, z) = (pos[0] + side[0] * offset, pos[2] + side[1] * offset);
                let ground = ground_at(x, z);
                // On the ground, as the water of a river: never above the
                // water level, unless the ground itself is higher there.
                let near = ground_near(x, z);
                let mut y = if past > 0.0 {
                    bottom[1] - p.foot_depth_m * (past / p.foot_overlap_m.max(0.01)).min(1.0)
                } else {
                    (near + p.ground_offset_m)
                        .min(level.max(near + 0.05))
                        .clamp(bottom[1], top[1])
                };
                // The rounded lip: the water leaves the lip forward and
                // falls in an arc (y = g d² / 2v²), so it curls over the
                // edge and stands off the rock until it meets it.
                if d > 0.0 && past <= 0.0 && !edge {
                    let v = p.lip_speed_mps.max(0.5);
                    let arc = top[1] + 0.1 - 9.81 * d * d / (2.0 * v * v);
                    y = y.max(arc.max(bottom[1])).min(top[1] + 0.1);
                }
                let mut cover = 1.0;
                if edge {
                    if bank {
                        // Into the bank, under the ground.
                        y = y.min(ground - p.bank_dive_m);
                    } else {
                        // The open air: the edge fades out.
                        cover = 0.0;
                    }
                }
                let y = if edge && bank { y } else { y.min(*floor_y) };
                if !(edge && bank) {
                    *floor_y = y;
                }
                t.curtain.positions.push([x, y, z]);
                t.curtain
                    .colours
                    .push([colour[0], colour[1], colour[2], cover]);
                t.curtain.uvs.push([offset, d]);
                t.curtain.uvs2.push([speed, f.length_m + flag]);
                grounds.push(ground);
            }
        }
    }
    // The back layer: the same grid, `back_gap_m` lower (but over the
    // ground), drawn darker and solid. Through the gaps between the
    // streaks of the front layer it shows water, not rock, so the fall
    // has some depth.
    let front = t.curtain.positions.len() - base as usize;
    for (k, &ground) in grounds.iter().enumerate().take(front) {
        let i = base as usize + k;
        let [x, y, z] = t.curtain.positions[i];
        let edge = matches!(k % columns, 0) || k % columns == columns - 1;
        let yb = if edge {
            y
        } else {
            (y - p.back_gap_m).max(ground + 0.1).min(y)
        };
        let colour = t.curtain.colours[i];
        let uv = t.curtain.uvs[i];
        let uv2 = t.curtain.uvs2[i];
        t.curtain.positions.push([x, yb, z]);
        t.curtain.colours.push(colour);
        t.curtain.uvs.push(uv);
        t.curtain.uvs2.push([uv2[0], uv2[1] + BACK_FLAG]);
    }
    for layer in 0..2 {
        let start = base + (layer * front) as i32;
        // The back layer has no edge strips: they folded over a bank and
        // showed as a row of teeth beside the front layer.
        let (c0, c1) = if layer == 0 {
            (0, columns - 1)
        } else {
            (1, columns - 2)
        };
        for row in 0..rows - 1 {
            for c in c0..c1 {
                let i = start + (row * columns + c) as i32;
                let j = i + columns as i32;
                t.curtain.indices.extend([i, i + 1, j, i + 1, j + 1, j]);
            }
        }
    }
}

/// Adds the foam, the splash and the mist of a fall at its foot.
fn add_effects(t: &mut TileFalls, f: &Waterfall, p: &FallParams) {
    let bottom = f.bottom();
    let dir = f.dir;
    let side = [-dir[1], dir[0]];
    let tint = {
        let c = f.colour;
        let keep = if f.glow { 0.85 } else { 0.5 };
        [
            linear(c[0]) * keep + 1.0 - keep,
            linear(c[1]) * keep + 1.0 - keep,
            linear(c[2]) * keep + 1.0 - keep,
        ]
    };
    let n = f.number;
    let glow = if f.glow { GLOW_KIND_FLAG } else { 0.0 };
    // The foam: a round patch on the pool, a little over the water. It
    // is about as wide as the river, so it does not lie over the banks
    // (S-248: it was a flat square 12 m wide on a river of 5 m).
    let half = (f.width_m * 0.6 + f.height_m * 0.03).clamp(1.5, 28.0);
    let centre = [
        bottom[0] + dir[0] * half * 0.35,
        bottom[1] + 0.04,
        bottom[2] + dir[1] * half * 0.35,
    ];
    t.effects
        .flat_quad(centre, tint, half, KIND_FOAM + glow, rand(n, 0, 1));
    // A wider, thinner ring of foam that drifts down the pool.
    let ring = [
        bottom[0] + dir[0] * half * 0.9,
        bottom[1] + 0.03,
        bottom[2] + dir[1] * half * 0.9,
    ];
    t.effects.flat_quad(
        ring,
        tint,
        (half * 1.6).min(32.0),
        KIND_FOAM + glow,
        rand(n, 0, 8),
    );

    // The splash: small cards at the foot that jump and fall.
    let splash = splash_count(f, p);
    let splash_size = (0.15 + f.height_m * 0.006).clamp(0.15, 0.4);
    for i in 0..splash {
        let across = (rand(n, i as u32, 2) - 0.5) * f.width_m * 0.9;
        let along = 0.3 + rand(n, i as u32, 3) * 1.5;
        let pos = [
            bottom[0] + side[0] * across + dir[0] * along,
            bottom[1] + 0.1,
            bottom[2] + side[1] * across + dir[1] * along,
        ];
        t.effects.quad(
            pos,
            [1.0, 1.0, 1.0],
            splash_size,
            KIND_SPLASH + glow,
            rand(n, i as u32, 4),
        );
    }
    t.splash += splash;

    // The mist: a few large soft cards over the pool.
    let mist = mist_count(f, p);
    let mist_size = (3.0 + f.height_m * 0.18).clamp(3.0, 12.0);
    for i in 0..mist {
        let across = ((i as f32 + 0.5) / mist as f32 - 0.5) * f.width_m * 0.8;
        let along = 1.0 + rand(n, i as u32, 5) * 3.0;
        let pos = [
            bottom[0] + side[0] * across + dir[0] * along,
            bottom[1] + mist_size * 0.3,
            bottom[2] + side[1] * across + dir[1] * along,
        ];
        t.effects.quad(
            pos,
            tint,
            mist_size * (0.8 + 0.4 * rand(n, i as u32, 6)),
            KIND_MIST + glow,
            (i as f32 + rand(n, i as u32, 7) * 0.5) / mist as f32,
        );
    }
    t.mist += mist;

    // Spray along a tall fall: a small mist card every 12 m of its path,
    // where the water breaks on the rock.
    if !f.thick && f.height_m >= 12.0 {
        let cards = ((f.length_m / 12.0).floor() as usize).clamp(1, 8);
        for i in 0..cards {
            let (pos, _) = f.at_distance(f.length_m * (i as f32 + 0.5) / (cards as f32 + 0.5));
            let size = (2.0 + f.width_m * 0.3).clamp(2.0, 6.0);
            t.effects.quad(
                [pos[0], pos[1] + size * 0.3, pos[2]],
                tint,
                size,
                KIND_MIST + glow,
                rand(n, 100 + i as u32, 9),
            );
        }
        t.mist += cards;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bf_worldgen::highlands::{generate, HighlandsParams};

    fn zone() -> bf_worldgen::highlands::Zone {
        generate(1, 2048, 1.0, &HighlandsParams::default())
    }

    #[test]
    fn the_meshes_are_valid() {
        for seed in [1, 12] {
            the_meshes_of_a_seed_are_valid(seed);
        }
    }

    fn the_meshes_of_a_seed_are_valid(seed: u32) {
        let zone = generate(seed, 2048, 1.0, &HighlandsParams::default());
        let p = FallParams::default();
        let tiles = build_falls(&zone.water, &zone.heights, &p);
        assert!(!tiles.is_empty(), "seed 1 has falls");
        let falls: usize = tiles.iter().map(|t| t.falls).sum();
        assert_eq!(falls, zone.water.falls.len());
        for t in &tiles {
            for s in [&t.curtain, &t.effects] {
                let n = s.positions.len();
                assert_eq!(n, s.colours.len());
                assert_eq!(n, s.uvs.len());
                assert_eq!(n, s.uvs2.len());
                assert_eq!(s.indices.len() % 3, 0);
                assert!(s.indices.iter().all(|&i| (i as usize) < n));
            }
            for v in t.curtain.positions.iter().chain(&t.effects.positions) {
                assert!(v.iter().all(|c| c.is_finite()));
                assert!(
                    (0..3).all(|k| v[k] >= t.aabb.0[k] && v[k] <= t.aabb.1[k]),
                    "a vertex is outside the box"
                );
            }
        }
    }

    #[test]
    fn the_curtain_never_goes_up_the_fall() {
        let zone = zone();
        let f = zone.water.falls.iter().find(|f| f.height_m > 8.0).unwrap();
        let mut t = TileFalls::default();
        let p = FallParams::default();
        add_curtain(&mut t, f, &zone.heights, &p);
        let columns = ((f.width_m / p.column_m).ceil() as usize + 1).clamp(3, 32) + 2;
        // The front layer only: the back layer follows it.
        let rows = t.curtain.positions.len() / 2 / columns;
        // The edge columns can go into a bank; the others never go up.
        for c in 1..columns - 1 {
            for r in 1..rows {
                let (a, b) = (
                    t.curtain.positions[(r - 1) * columns + c][1],
                    t.curtain.positions[r * columns + c][1],
                );
                assert!(b <= a + 1e-4);
            }
        }
    }

    #[test]
    fn the_counts_follow_the_spec() {
        let zone = zone();
        let p = FallParams::default();
        for f in &zone.water.falls {
            let (s, m) = (splash_count(f, &p), mist_count(f, &p));
            assert!(s <= 64 && (m == 0 || (3..=8).contains(&m)));
            if f.thick {
                assert_eq!(m, 0);
            }
            if f.feature != FallFeature::Plain {
                assert!(s >= 32);
            }
        }
    }

    #[test]
    fn the_same_zone_gives_the_same_meshes() {
        let zone = zone();
        let p = FallParams::default();
        assert_eq!(
            build_falls(&zone.water, &zone.heights, &p),
            build_falls(&zone.water, &zone.heights, &p)
        );
    }
}
