//! The meshes of the water (S-160, rivers S-162). This module has no
//! Godot code, so it has unit tests. `bf-game`'s `water.rs` gives the
//! meshes to Godot.
//!
//! All water of a zone is one field on the samples: the level of the water
//! minus the ground (2026-12-21). The mesh is the part above zero, cut
//! exactly on the zero line, so the shore is a smooth contour and not the
//! edge of a grid. A river and the lake that it runs into share the field, so
//! their joint has no gap and no step. `Water::at` reads the same triangles:
//! the bear swims in the water that the player sees.
//!
//! Large parts with an even bed use large quads. The depth (level minus
//! ground) and the look of the body are in the vertex data, so the shader
//! needs no depth texture. The curtain of a fall draws the water between its
//! lip and its foot: the river is cut on those two lines.
//!
//! The quads go into square tiles of the zone. Each tile is one mesh
//! and one draw call, so the water never needs more draw calls than
//! there are tiles (16 for a zone of 2 km with tiles of 512 m; each tile has
//! a second draw call for its opaque quads). Smaller tiles let the camera skip
//! more of a long shore.

use crate::water::{Water, WaterBody, WaterKind};
use crate::waterfalls::COVER_SLOPE;
use crate::HeightMap;
use rayon::prelude::*;
use std::collections::HashMap;

/// `UV.y` (the foam) of a vertex has this added when its body glows
/// (`Look::Glow`): the shader takes it off and adds the glow. Where a glowing
/// water runs into a plain one, a part of it: steps of [`GLOW_STEP`].
pub const GLOW_FLAG: f32 = 10.0;
/// One step of the glow in `UV.y`. The foam is always less than this.
pub const GLOW_STEP: f32 = 2.0;

/// `UV2.y` of a vertex of a lake or a pond (still water, no flow) is this
/// plus its distance to the shore in metres (negative on dry ground), so
/// the shader can draw the wash at the shore across the ground. The
/// shader takes it off. A river vertex has its flow in `UV2`.
pub const STILL_FLAG: f32 = 1000.0;

/// The settings of the water meshes.
#[derive(Clone, Debug, PartialEq)]
pub struct MeshParams {
    /// A square of samples is one quad where the depth in it differs from
    /// the mix of its corners by less than this, in metres,
    pub depth_error_m: f32,
    /// plus this part of the depth.
    pub depth_error_part: f32,
    /// The same for the level of a river, in metres.
    pub level_error_m: f32,
    /// The side of the largest quad of a river, in samples (a power of 2).
    pub river_block: usize,
    /// The size of one tile (one mesh, one draw call), in metres.
    pub tile_m: f32,
    /// A triangle that drops more than this is white water: it is never
    /// opaque, in metres.
    pub max_quad_drop_m: f32,
    /// The curtain of a fall reaches this far upstream of its lip, in
    /// metres (`FallParams::lip_overlap_m` of the game).
    pub curtain_upstream_m: f32,
    /// The curtain is this much wider than the fall, on each side.
    pub curtain_side_m: f32,
    /// A river surface steeper than this (rise over run) starts to get
    /// foam; at twice this, it has full foam (a cascade).
    pub cascade_slope: f32,
    /// The clarity in the vertex alpha is clarity / this value.
    pub clarity_scale: f32,
    /// A quad is opaque (no blending, one cut of the GPU budget) when
    /// all its corners are deeper than this many clarities. At 2, the
    /// water hides 86% of the ground. 0 turns the opaque quads off.
    pub opaque_clarities: f32,
    /// The pool under a fall gets foam along the foot, out to this reach
    /// downstream at least, in metres, strongest at the foot.
    pub landing_min_m: f32,
    /// A tall fall throws its foam farther: this many metres of reach for
    /// each metre of drop.
    pub landing_per_height: f32,
    /// The longest reach of the foam of a landing, in metres.
    pub landing_max_m: f32,
    /// A fall this high or more gives full foam at its foot; a lower fall
    /// less (a weir of 3 m about half), in metres.
    pub landing_full_height_m: f32,
    /// The water of a river mixes into a lake of another look this far
    /// from the mouth: this many river widths, and at least `plume_min_m`.
    pub plume_widths: f32,
    /// The least reach of the colour of a river in a lake, in metres.
    pub plume_min_m: f32,
    /// A lake or pond fades out over this distance from its edge, across
    /// the ground, in metres (the shader's `edge_fade_m`). Its quads that
    /// near the edge are never opaque.
    pub edge_fade_m: f32,
    /// The sheet goes this far into the ground at the shore, in metres: the
    /// ground hides it, and no gap can show.
    pub skirt_m: f32,
}

impl Default for MeshParams {
    fn default() -> Self {
        Self {
            depth_error_m: 0.03,
            depth_error_part: 0.12,
            level_error_m: 0.02,
            river_block: 4,
            tile_m: 256.0,
            max_quad_drop_m: 1.0,
            curtain_upstream_m: crate::rivers::CURTAIN_LINE_M,
            curtain_side_m: 0.5,
            cascade_slope: 0.35,
            clarity_scale: 8.0,
            opaque_clarities: 2.0,
            landing_min_m: 3.0,
            landing_per_height: 0.25,
            landing_max_m: 22.0,
            landing_full_height_m: 20.0,
            plume_widths: 3.0,
            plume_min_m: 14.0,
            edge_fade_m: 2.0,
            skirt_m: SKIRT_M,
        }
    }
}

/// The vertex data of one tile.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TileMesh {
    /// The tile (x, z), from the corner of the zone.
    pub tile: (i32, i32),
    pub positions: Vec<[f32; 3]>,
    /// The linear deep colour and the clarity / `clarity_scale`.
    pub colours: Vec<[f32; 4]>,
    /// The depth at the vertex (level minus ground) and the foam.
    pub uvs: Vec<[f32; 2]>,
    /// The flow vector in m/s (x, z). Still water has none.
    pub flows: Vec<[f32; 2]>,
    pub indices: Vec<i32>,
    /// The triangles of the opaque deep quads. They use the same
    /// vertices as `indices` and draw without blending.
    pub deep_indices: Vec<i32>,
    /// The box around the vertices: the lowest and the highest corner.
    pub aabb: ([f32; 3], [f32; 3]),
}

impl TileMesh {
    /// The number of triangles.
    pub fn triangles(&self) -> usize {
        (self.indices.len() + self.deep_indices.len()) / 3
    }
}

/// Changes an sRGB colour part (0 to 1) to linear light.
pub(crate) fn linear(c: f32) -> f32 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// Changes a linear colour part (0 to 1) back to sRGB.
pub(crate) fn srgb(c: f32) -> f32 {
    if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

/// The place and the values of one vertex.
#[derive(Clone, Copy)]
struct Vert {
    pos: [f32; 3],
    colour: [f32; 4],
    uv: [f32; 2],
    flow: [f32; 2],
}

impl Vert {
    fn mix(&self, o: &Vert, t: f32) -> Vert {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Vert {
            pos: std::array::from_fn(|k| m(self.pos[k], o.pos[k])),
            colour: std::array::from_fn(|k| m(self.colour[k], o.colour[k])),
            uv: std::array::from_fn(|k| m(self.uv[k], o.uv[k])),
            flow: std::array::from_fn(|k| m(self.flow[k], o.flow[k])),
        }
    }
}

/// A corner of a triangle: a wet sample, or the place where the line from a
/// wet sample to a dry one meets the shore. Two triangles that share a side
/// give the same key, so they share the vertex.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct Corner {
    wet: u32,
    /// The dry sample, or `u32::MAX`.
    dry: u32,
    /// Drawn as flowing water. A lake sample beside a river has one vertex
    /// of each kind, at the same place.
    flowing: bool,
}

/// How far the sheet goes into the bank, in metres.
pub(crate) const SKIRT_M: f32 = 0.35;

/// Two wet samples of two bodies whose levels differ by more than this are
/// not joined, in metres.
pub const JOIN_STEP_M: f32 = 1.5;

/// The largest square of samples that one quad can cover.
const BLOCK_MAX: usize = 16;
/// A quad can be wrong by this part of the light that comes up from the bed:
/// in deep or dark water the eye cannot tell.
const BED_LIGHT_ERROR: f32 = 0.04;
/// But not in water less deep than this: the shore has its exact depth.
const BED_LIGHT_LEAST_M: f32 = 2.0;

/// Finds how the squares of samples that are all in one body can be drawn
/// with few triangles: `out[i]` is the side of the quad that starts at the
/// sample `i` (0: another quad covers it, or the shore goes through it).
fn blocks(water: &Water, level: &[f32], heights: &HeightMap, p: &MeshParams) -> Vec<u8> {
    let size = water.size;
    let owner = &water.owner;
    let mut side = vec![0u8; size * size];
    side.par_chunks_mut(size).enumerate().for_each(|(z, row)| {
        if z + 1 >= size {
            return;
        }
        for (x, s) in row.iter_mut().enumerate().take(size - 1) {
            let i = z * size + x;
            let id = owner[i];
            if id != 0 && owner[i + 1] == id && owner[i + size] == id && owner[i + size + 1] == id {
                *s = 1;
            }
        }
    });
    // The sheet of a fall starts one sample from the last drawn quad.
    let mut sheet = vec![false; size * size];
    for (&s, &f) in water.river_samples.iter().zip(&water.river_sample_fall) {
        sheet[s as usize] = f;
    }
    // Small quads where the curtain of a cataract cuts a lake.
    for f in water.falls.iter().filter(|f| cuts_lake(water, f)) {
        let (t, half) = (f.top(), f.width_m * 0.5 + 2.0);
        let mid = size as f32 * 0.5;
        for a in 0..=(half * 4.0) as i32 {
            for b in -5..=5 {
                let (o, d) = (a as f32 * 0.5 - half, b as f32 * 0.8);
                let x = (t[0] + f.dir[0] * d - f.dir[1] * o) / water.spacing + mid;
                let z = (t[2] + f.dir[1] * d + f.dir[0] * o) / water.spacing + mid;
                if x >= 0.0 && z >= 0.0 && (x as usize) < size && (z as usize) < size {
                    sheet[z as usize * size + x as usize] = true;
                }
            }
        }
    }
    let mut k = 2;
    while k <= BLOCK_MAX {
        let h = k / 2;
        // The square can be one quad if its four parts are, and the depth
        // and the level at each sample are near the mix of the corners.
        let fits: Vec<(usize, usize)> = (0..size / k)
            .into_par_iter()
            .flat_map_iter(|bz| (0..size / k).map(move |bx| (bx * k, bz * k)))
            .filter(|&(x, z)| {
                if x + k >= size || z + k >= size {
                    return false;
                }
                let i = z * size + x;
                if [0, h, h * size, h * size + h]
                    .iter()
                    .any(|&o| side[i + o] as usize != h)
                {
                    return false;
                }
                let id = owner[i];
                if water.bodies[id as usize - 1].kind == WaterKind::River && k > p.river_block {
                    return false;
                }
                let clear = water.bodies[id as usize - 1].clarity_m.max(0.1);
                let c = [i, i + k, i + k * size, i + k * size + k];
                let d = c.map(|j| level[j] - heights.data[j]);
                let l = c.map(|j| level[j]);
                for dz in 0..=k {
                    for dx in 0..=k {
                        let j = i + dz * size + dx;
                        if sheet[j] {
                            return false;
                        }
                        let (tx, tz) = (dx as f32 / k as f32, dz as f32 / k as f32);
                        let mix = |v: [f32; 4]| {
                            (v[0] * (1.0 - tx) + v[1] * tx) * (1.0 - tz)
                                + (v[2] * (1.0 - tx) + v[3] * tx) * tz
                        };
                        let here = level[j] - heights.data[j];
                        // The eye sees a wrong depth only in shallow water.
                        let most = p.depth_error_m + p.depth_error_part * here;
                        let drawn = mix(d);
                        let light = |d: f32| (-d / clear).max(-20.0).exp();
                        if ((drawn - here).abs() > most
                            && (drawn.min(here) < BED_LIGHT_LEAST_M
                                || (light(drawn) - light(here)).abs() > BED_LIGHT_ERROR))
                            || (mix(l) - level[j]).abs() > p.level_error_m
                        {
                            return false;
                        }
                    }
                }
                true
            })
            .collect();
        if fits.is_empty() {
            break;
        }
        for (x, z) in fits {
            let i = z * size + x;
            for o in [h, h * size, h * size + h] {
                side[i + o] = 0;
            }
            side[i] = k as u8;
        }
        k *= 2;
    }
    side
}

/// The part of the water that the curtain of a fall covers: triangles on the
/// ground plan (x, z), with a box around them.
struct Cover {
    body: usize,
    lo: [f32; 2],
    hi: [f32; 2],
    triangles: Vec<[[f32; 2]; 3]>,
    /// The strips beside the curtain at its two ends, so that a river that is
    /// wider than the curtain ends on the same line.
    ends: Vec<End>,
}

/// Where a river ends at the lip or the foot of a fall.
struct End {
    /// A point on the line.
    at: [f32; 2],
    /// The direction away from the fall.
    away: [f32; 2],
    half_m: f32,
    level: f32,
    triangles: [[[f32; 2]; 3]; 2],
}

impl End {
    /// How far past the line a triangle of the river can reach, in metres.
    const PAST_M: f32 = 3.0;

    /// `true` if water at a place and a level is the river that ends here,
    /// past the line.
    fn has(&self, q: [f32; 2], level: f32) -> bool {
        let (dx, dz) = (q[0] - self.at[0], q[1] - self.at[1]);
        let past = -(dx * self.away[0] + dz * self.away[1]);
        let side = (dx * self.away[1] - dz * self.away[0]).abs();
        (0.0..=Self::PAST_M).contains(&past)
            && side <= self.half_m
            && (level - self.level).abs() < JOIN_STEP_M
    }
}

/// True for a piece of a cataract: it starts at the edge of a lake.
fn cuts_lake(water: &Water, f: &crate::waterfalls::Waterfall) -> bool {
    let body = water.bodies.get(f.body as usize);
    f.feature.of_river() && f.cells.is_empty() && body.is_some_and(|b| b.kind != WaterKind::River)
}

/// Gives the covers of all river falls. A cover is a strip along the path as
/// wide as the curtain, from a line above the lip to a line past the foot.
/// The river ends exactly on these two lines.
fn covers(water: &Water, p: &MeshParams) -> Vec<Cover> {
    water
        .falls
        .iter()
        // A stream at a cave (`joins.rs`) only touches its river at the
        // bank: the river water stays.
        // A fall with its own course marks the samples that its sheet draws
        // (`fall_site.rs`): no strip is cut there.
        // The pieces of a wide fall start in a lake, which has no such marks
        // (`cataract.rs`).
        .filter(|f| f.feature.of_river() && (f.course.pts.is_empty() || cuts_lake(water, f)))
        .filter_map(|f| {
            let n = f.path.len();
            if n < 2 {
                return None;
            }
            let at = |q: [f32; 3]| [q[0], q[2]];
            let unit = |a: [f32; 2], b: [f32; 2]| {
                let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
                let l = (dx * dx + dz * dz).sqrt();
                (l > 1e-4).then_some([dx / l, dz / l])
            };
            let first = f.dir;
            let last = unit(at(f.path[n - 2]), at(f.path[n - 1])).unwrap_or(f.dir);
            let up = p.curtain_upstream_m;
            // (point, direction, half width)
            let mut line: Vec<([f32; 2], [f32; 2], f32)> = Vec::new();
            let top = at(f.path[0]);
            line.push((
                [top[0] - first[0] * up, top[1] - first[1] * up],
                first,
                f.widths[0] * 0.5 + p.curtain_side_m,
            ));
            for k in 0..n {
                let here = at(f.path[k]);
                let a = if k > 0 {
                    unit(at(f.path[k - 1]), here)
                } else {
                    Some(first)
                };
                let b = if k + 1 < n {
                    unit(here, at(f.path[k + 1]))
                } else {
                    Some(last)
                };
                let d = match (a, b) {
                    (Some(a), Some(b)) => unit([0.0; 2], [a[0] + b[0], a[1] + b[1]]).unwrap_or(b),
                    (Some(a), None) => a,
                    (None, Some(b)) => b,
                    _ => f.dir,
                };
                let w = f.widths[k.min(f.widths.len() - 1)];
                line.push((here, d, w * 0.5 + p.curtain_side_m));
            }
            let foot = at(f.path[n - 1]);
            line.push((
                [foot[0] + last[0] * up, foot[1] + last[1] * up],
                last,
                f.widths[f.widths.len() - 1] * 0.5 + p.curtain_side_m,
            ));
            let sides: Vec<([f32; 2], [f32; 2])> = line
                .iter()
                .map(|&(q, d, w)| {
                    (
                        [q[0] - d[1] * w, q[1] + d[0] * w],
                        [q[0] + d[1] * w, q[1] - d[0] * w],
                    )
                })
                .collect();
            let mut triangles = Vec::new();
            for s in sides.windows(2) {
                let ((a, b), (c, d)) = (s[0], s[1]);
                triangles.push([a, b, d]);
                triangles.push([a, d, c]);
            }
            let ends: Vec<End> = f
                .ends()
                .into_iter()
                .map(|(q, away, half)| {
                    let half_m = half + crate::rivers::END_SIDE_M + 1.0;
                    let at = [q[0] + away[0] * up, q[2] + away[1] * up];
                    let on = |out: f32, side: f32| {
                        [
                            at[0] + away[0] * out - away[1] * side,
                            at[1] + away[1] * out + away[0] * side,
                        ]
                    };
                    let past = -End::PAST_M - 1.0;
                    let (a, b) = (on(0.0, -half_m), on(0.0, half_m));
                    let (c, d) = (on(past, -half_m), on(past, half_m));
                    End {
                        at,
                        away,
                        half_m,
                        level: q[1],
                        triangles: [[a, b, d], [a, d, c]],
                    }
                })
                .collect();
            let mut lo = [f32::MAX; 2];
            let mut hi = [f32::MIN; 2];
            for t in triangles
                .iter()
                .chain(ends.iter().flat_map(|e| &e.triangles))
            {
                for q in t {
                    for k in 0..2 {
                        lo[k] = lo[k].min(q[k]);
                        hi[k] = hi[k].max(q[k]);
                    }
                }
            }
            Some(Cover {
                body: f.body as usize,
                lo,
                hi,
                triangles,
                ends,
            })
        })
        .collect()
}

/// The sides of all covers on the ground plan (x, z): near a fall, the sheet
/// ends on one of these lines (for the audit).
pub(crate) fn cover_lines(water: &Water, p: &MeshParams) -> Vec<[[f32; 2]; 2]> {
    covers(water, p)
        .iter()
        .flat_map(|c| {
            c.triangles
                .iter()
                .chain(c.ends.iter().flat_map(|e| &e.triangles))
        })
        .flat_map(|t| [[t[0], t[1]], [t[1], t[2]], [t[2], t[0]]])
        .collect()
}

/// Cuts a triangle of the ground plan out of a polygon: gives the parts of
/// the polygon outside of it (each one convex).
fn cut_out(poly: Vec<Vert>, tri: &[[f32; 2]; 3], out: &mut Vec<Vec<Vert>>) {
    let area = (tri[1][0] - tri[0][0]) * (tri[2][1] - tri[0][1])
        - (tri[1][1] - tri[0][1]) * (tri[2][0] - tri[0][0]);
    if area.abs() < 1e-6 {
        out.push(poly);
        return;
    }
    let sign = area.signum();
    let whole = poly.clone();
    let mut inside = poly;
    let mut parts = Vec::new();
    for k in 0..3 {
        let (a, b) = (tri[k], tri[(k + 1) % 3]);
        let side = |v: &Vert| {
            sign * ((b[0] - a[0]) * (v.pos[2] - a[1]) - (b[1] - a[1]) * (v.pos[0] - a[0]))
        };
        let (mut keep, mut off) = (Vec::new(), Vec::new());
        for i in 0..inside.len() {
            let (p, q) = (&inside[i], &inside[(i + 1) % inside.len()]);
            let (sp, sq) = (side(p), side(q));
            if sp >= 0.0 {
                keep.push(*p);
            }
            if sp <= 0.0 {
                off.push(*p);
            }
            if sp * sq < 0.0 {
                let m = p.mix(q, sp / (sp - sq));
                keep.push(m);
                off.push(m);
            }
        }
        if off.len() >= 3 {
            parts.push(off);
        }
        if keep.len() < 3 {
            // The polygon does not meet the triangle: it stays in one piece, so
            // it fits its neighbours.
            out.push(whole);
            return;
        }
        inside = keep;
    }
    out.extend(parts);
}

/// Gives the water with its nearly dry samples too: dry samples at a shore
/// whose ground is only a little over the water. The sheet goes under the
/// ground there and ends past them (a sheet that ended on such a sample
/// showed a gap beside it). The map gives, for each of them, the wet sample
/// that lends its flow and foam.
fn damp_samples(
    water: &Water,
    level: &mut [f32],
    heights: &HeightMap,
) -> (Water, HashMap<u32, u32>) {
    let size = water.size;
    let mut out = water.clone();
    let fall: std::collections::HashSet<u32> = water
        .river_samples
        .iter()
        .zip(&water.river_sample_fall)
        .filter(|(_, &f)| f)
        .map(|(&s, _)| s)
        .collect();
    let found: Vec<(usize, u16, f32, usize)> = (1..size - 1)
        .into_par_iter()
        .flat_map_iter(|z| (1..size - 1).map(move |x| z * size + x))
        .filter_map(|i| {
            if water.owner[i] != 0 {
                return None;
            }
            let mut best: Option<(u16, f32, usize)> = None;
            for j in [
                i - 1,
                i + 1,
                i - size,
                i + size,
                i - size - 1,
                i - size + 1,
                i + size - 1,
                i + size + 1,
            ] {
                let id = water.owner[j];
                if id == 0 || fall.contains(&(j as u32)) {
                    continue;
                }
                let Some(l) = water.dry_level(i, id) else {
                    continue;
                };
                let over = heights.data[i] - l;
                if (0.0..DAMP_M).contains(&over) && best.is_none_or(|b| l > b.1) {
                    best = Some((id, l, j));
                }
            }
            best.map(|(id, l, j)| (i, id, l, j))
        })
        .collect();
    let mut lent = HashMap::new();
    for (i, id, l, j) in found {
        out.owner[i] = id;
        level[i] = l;
        lent.insert(i as u32, j as u32);
    }
    (out, lent)
}

/// A dry sample at a shore is under the edge of the sheet if its ground is
/// less than this over the water, in metres.
pub(crate) const DAMP_M: f32 = 0.3;

/// The most distance to the shore that the vertices know, in metres.
const SHORE_FAR_M: f32 = 5.0;

/// The triangles of the whole water as corners, before the values.
///
/// `truly` has the owners without the damp samples.
fn triangles_of(
    water: &Water,
    truly: &[u16],
    level: &[f32],
    heights: &HeightMap,
    p: &MeshParams,
) -> Vec<[Corner; 3]> {
    let size = water.size;
    let owner = &water.owner;
    let side = blocks(water, level, heights, p);
    // The samples that are a corner of a quad.
    let mut corner = vec![false; size * size];
    for (i, &k) in side.iter().enumerate() {
        let k = k as usize;
        if k > 0 {
            for j in [i, i + k, i + k * size, i + k * size + k] {
                corner[j] = true;
            }
        }
    }
    let river: Vec<bool> = water
        .bodies
        .iter()
        .map(|b| b.kind == WaterKind::River)
        .collect();
    let is_river = |i: usize| owner[i] != 0 && river[owner[i] as usize - 1];
    // The curtain of a fall draws the water at these samples.
    let mut curtain = vec![false; size * size];
    for (&s, &f) in water.river_samples.iter().zip(&water.river_sample_fall) {
        curtain[s as usize] = f;
    }
    // But it draws only steep water. A flat triangle at its border is the
    // pool at the foot or the river at the lip, which can be wider than the
    // sheet: without it the water had square notches beside the fall.
    let under = |t: &[usize; 3]| {
        if !t.iter().any(|&j| curtain[j]) {
            return false;
        }
        let wet = || t.iter().filter(|&&j| owner[j] != 0);
        let (lo, hi) = wet().fold((f32::MAX, f32::MIN), |a, &j| {
            (a.0.min(level[j]), a.1.max(level[j]))
        });
        // Not across the seam of two waters: `Water::at` reads one of them.
        let two = wet()
            .zip(wet().skip(1))
            .any(|(&a, &b)| owner[a] != owner[b]);
        two || wet().all(|&j| curtain[j]) || hi - lo > COVER_SLOPE * water.spacing
    };
    // Two dry corners across from each other: the cut goes between the other
    // two (`Water::at` does the same).
    let halves = |c: [usize; 4]| {
        if truly[c[1]] == 0 && truly[c[2]] == 0 {
            [[c[0], c[1], c[3]], [c[0], c[3], c[2]]]
        } else {
            [[c[0], c[1], c[2]], [c[1], c[3], c[2]]]
        }
    };
    // The cells at the shore use each wet corner too.
    for z in 0..size - 1 {
        for x in 0..size - 1 {
            let i = z * size + x;
            let c = [i, i + 1, i + size, i + size + 1];
            let wet = c.iter().filter(|&&j| owner[j] != 0).count();
            if wet == 0 || (wet == 4 && c.iter().all(|&j| owner[j] == owner[i])) {
                continue;
            }
            for j in c {
                corner[j] |= owner[j] != 0;
            }
        }
    }
    (0..size - 1)
        .into_par_iter()
        .flat_map_iter(|z| {
            let mut out: Vec<[Corner; 3]> = Vec::new();
            let at = |i: usize, flowing: bool| Corner {
                wet: i as u32,
                dry: u32::MAX,
                flowing,
            };
            for x in 0..size - 1 {
                let i = z * size + x;
                let k = side[i] as usize;
                if k > 0 {
                    if curtain[i]
                        || curtain[i + k]
                        || curtain[i + k * size]
                        || curtain[i + k * size + k]
                    {
                        // A large quad never crosses a lip: its level is
                        // even. A small one is left to its triangles.
                        if k == 1 {
                            let c = [i, i + 1, i + size, i + size + 1];
                            let f = is_river(i);
                            for t in halves(c) {
                                if !under(&t) {
                                    out.push(t.map(|j| at(j, f)));
                                }
                            }
                        }
                        continue;
                    }
                    // One quad, or a fan where a neighbour is finer: each
                    // corner of a neighbour on its sides is a vertex, so
                    // there is no crack.
                    let f = is_river(i);
                    let mut ring = Vec::with_capacity(4 * k);
                    for d in 0..k {
                        ring.push(i + d);
                    }
                    for d in 0..k {
                        ring.push(i + k + d * size);
                    }
                    for d in 0..k {
                        ring.push(i + k * size + k - d);
                    }
                    for d in 0..k {
                        ring.push(i + (k - d) * size);
                    }
                    ring.retain(|&j| corner[j]);
                    if ring.len() == 4 {
                        let [a, b, d, c] = [ring[0], ring[1], ring[2], ring[3]];
                        for t in halves([a, b, c, d]) {
                            out.push(t.map(|j| at(j, f)));
                        }
                    } else {
                        let m = i + k / 2 * size + k / 2;
                        for q in 0..ring.len() {
                            out.push([at(m, f), at(ring[q], f), at(ring[(q + 1) % ring.len()], f)]);
                        }
                    }
                    continue;
                }
                let c = [i, i + 1, i + size, i + size + 1];
                if c.iter().all(|&j| owner[j] == 0) || c.iter().all(|&j| owner[j] == owner[i]) {
                    continue;
                }
                for t in halves(c) {
                    if under(&t) {
                        continue;
                    }
                    let wet: Vec<usize> = t.iter().copied().filter(|&j| owner[j] != 0).collect();
                    if wet.is_empty() {
                        continue;
                    }
                    let (lo, hi) = wet.iter().fold((f32::MAX, f32::MIN), |a, &j| {
                        (a.0.min(level[j]), a.1.max(level[j]))
                    });
                    if hi - lo > JOIN_STEP_M && wet.iter().any(|&j| owner[j] != owner[wet[0]]) {
                        continue;
                    }
                    let f = wet.iter().any(|&j| is_river(j));
                    let mut poly: Vec<Corner> = Vec::with_capacity(4);
                    for q in 0..3 {
                        let (a, b) = (t[q], t[(q + 1) % 3]);
                        let (wa, wb) = (owner[a] != 0, owner[b] != 0);
                        if wa {
                            poly.push(at(a, f));
                        }
                        if wa != wb {
                            let (w, d) = if wa { (a, b) } else { (b, a) };
                            poly.push(Corner {
                                wet: w as u32,
                                dry: d as u32,
                                flowing: f,
                            });
                        }
                    }
                    for q in 1..poly.len() - 1 {
                        out.push([poly[0], poly[q], poly[q + 1]]);
                    }
                }
            }
            out
        })
        .collect()
}

/// Gives, for each sample near a shore, its distance to the shore line in
/// metres (exact, to the segments of the line). Far samples have
/// `SHORE_FAR_M`.
fn shore_distances(size: usize, spacing: f32, lines: &[[[f32; 2]; 2]]) -> Vec<f32> {
    let mut far = vec![SHORE_FAR_M; size * size];
    let reach = SHORE_FAR_M / spacing;
    for [a, b] in lines {
        let x0 = (a[0].min(b[0]) - reach).floor().max(0.0) as usize;
        let x1 = ((a[0].max(b[0]) + reach).ceil() as usize).min(size - 1);
        let z0 = (a[1].min(b[1]) - reach).floor().max(0.0) as usize;
        let z1 = ((a[1].max(b[1]) + reach).ceil() as usize).min(size - 1);
        let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
        let len2 = (dx * dx + dz * dz).max(1e-9);
        for z in z0..=z1 {
            for x in x0..=x1 {
                let (px, pz) = (x as f32 - a[0], z as f32 - a[1]);
                let t = ((px * dx + pz * dz) / len2).clamp(0.0, 1.0);
                let d = ((px - dx * t).powi(2) + (pz - dz * t).powi(2)).sqrt() * spacing;
                let s = &mut far[z * size + x];
                *s = s.min(d);
            }
        }
    }
    far
}

/// Makes the meshes of all bodies, one for each tile that has water.
///
/// All water is one field: the level minus the ground, on the samples of the
/// zone. The mesh is the part of it above zero, cut exactly on the zero line
/// (marching triangles). Rivers, lakes and their joints are the same field,
/// so they share their vertices.
pub fn build_meshes(water: &Water, heights: &HeightMap, p: &MeshParams) -> Vec<TileMesh> {
    if water.owner.is_empty() {
        return Vec::new();
    }
    let size = water.size;
    let spacing = water.spacing;
    let half = size as f32 * 0.5;
    let world = |s: f32| (s - half) * spacing;
    let mut level = water.level_field();
    let (damp, lent) = damp_samples(water, &mut level, heights);
    let dry = water;
    let water = &damp;
    let foam_at: HashMap<u32, usize> = water
        .river_samples
        .iter()
        .enumerate()
        .map(|(k, &s)| (s, k))
        .collect();
    let looks: Vec<[f32; 4]> = water.bodies.iter().map(|b| body_colour(b, p)).collect();
    let meets = meets(water, &level, &looks, p);
    let mut triangles = triangles_of(water, &dry.owner, &level, heights, p);
    // The current of a river runs on into the lake and dies away there.
    for t in triangles.iter_mut().filter(|t| !t[0].flowing) {
        let runs = |c: &Corner| {
            let m = meets.at.get(&c.wet);
            m.is_some_and(|m| m.flow[0].hypot(m.flow[1]) > 0.02)
        };
        if t.iter().any(runs) {
            t.iter_mut().for_each(|c| c.flowing = true);
        }
    }
    let triangles = triangles;
    // The place of a corner on the sample grid, and its part between the
    // wet and the dry sample. The sheet goes `skirt` metres into the bank:
    // the terrain cuts its squares on another line than the water does, so a
    // sheet that ended on the shore showed a gap on a steep bank.
    let place = |c: &Corner, skirt: f32| -> ([f32; 2], f32) {
        let xz = |i: u32| [(i as usize % size) as f32, (i as usize / size) as f32];
        let a = xz(c.wet);
        if c.dry == u32::MAX {
            return (a, 0.0);
        }
        let b = xz(c.dry);
        let run = (a[0] - b[0]).hypot(a[1] - b[1]) * spacing;
        let t = water.shore_part(&level, heights, c.wet as usize, c.dry as usize);
        // Never quite on the dry sample: two corners there would make a
        // triangle with no area, and the sheet would lose it.
        let t = (t + skirt / run).min(0.96);
        ([a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t], t)
    };
    // The shore line: the sides of the triangles between two shore corners.
    let lines: Vec<[[f32; 2]; 2]> = triangles
        .iter()
        .flat_map(|t| (0..3).map(move |k| (t[k], t[(k + 1) % 3])))
        .filter(|(a, b)| a.dry != u32::MAX && b.dry != u32::MAX)
        .map(|(a, b)| [place(&a, 0.0).0, place(&b, 0.0).0])
        .collect();
    let shore = shore_distances(size, spacing, &lines);
    let landing = landings(water, p);
    let vert = |c: &Corner| -> Vert {
        let (at, t) = place(c, p.skirt_m);
        let i = c.wet as usize;
        let body = water.owner[i] as usize - 1;
        let b = &water.bodies[body];
        let (wx, wz) = (world(at[0]), world(at[1]));
        let (y, depth, dist) = if c.dry == u32::MAX {
            (level[i], level[i] - heights.data[i], shore[i])
        } else {
            let o = water.level_beside(&level, heights, i, c.dry as usize);
            // The depth goes through zero at the shore.
            let (a, b) = (level[i] - heights.data[i], o - heights.data[c.dry as usize]);
            let depth = a + (b - a) * t;
            (level[i] + (o - level[i]) * t, depth, -p.skirt_m)
        };
        let k = foam_at.get(lent.get(&c.wet).unwrap_or(&c.wet)).copied();
        let meet = meets.at.get(&c.wet);
        let mut foam = 0.0f32;
        let mut flow = meet.map_or([0.0f32; 2], |m| m.flow);
        if let Some(k) = k {
            foam = water.river_sample_foam[k];
            flow = water.river_sample_flow[k];
            foam = foam.max(cascade(water, &level, i, p));
        }
        foam = foam.max(landing_foam(&landing, wx, y, wz));
        let glow = meet.map_or(b.look.glows() as u32 as f32, |m| m.glow);
        foam += (glow * GLOW_FLAG / GLOW_STEP).round() * GLOW_STEP;
        Vert {
            pos: [wx, y, wz],
            colour: match meet {
                Some(m) => m.look,
                None => mouth_colour(&meets.far, body, &looks, wx, wz),
            },
            uv: [depth, foam],
            flow: if c.flowing {
                flow
            } else {
                [0.0, STILL_FLAG + dist]
            },
        }
    };

    let covers = covers(water, p);
    // The edge of a cataract is in still water.
    let lake_edge = covers.iter().any(|c| {
        let body = water.bodies.get(c.body);
        body.is_some_and(|b| b.kind != WaterKind::River)
    });
    let mut tiles: HashMap<(i32, i32), TileMesh> = HashMap::new();
    let mut ids: HashMap<((i32, i32), Corner), i32> = HashMap::new();
    let push = |mesh: &mut TileMesh, v: &Vert| -> i32 {
        mesh.positions.push(v.pos);
        mesh.colours.push(v.colour);
        mesh.uvs.push(v.uv);
        mesh.flows.push(v.flow);
        mesh.positions.len() as i32 - 1
    };
    for t in &triangles {
        let v = t.each_ref().map(&vert);
        let cross = (v[1].pos[0] - v[0].pos[0]) * (v[2].pos[2] - v[0].pos[2])
            - (v[1].pos[2] - v[0].pos[2]) * (v[2].pos[0] - v[0].pos[0]);
        if cross <= 1e-6 {
            continue;
        }
        let mid = |k: usize| (v[0].pos[k] + v[1].pos[k] + v[2].pos[k]) / 3.0;
        let tile = tile_of(water, p, mid(0), mid(2));
        let mesh = tiles.entry(tile).or_insert_with(|| TileMesh {
            tile,
            ..TileMesh::default()
        });
        // The curtain of a fall draws the water under it.
        let mut parts: Option<Vec<Vec<Vert>>> = None;
        if t[0].flowing || lake_edge {
            let bound = |k: usize| {
                let q = v.map(|v| v.pos[k]);
                (q[0].min(q[1]).min(q[2]), q[0].max(q[1]).max(q[2]))
            };
            let ((x0, x1), (z0, z1)) = (bound(0), bound(2));
            for c in &covers {
                if x1 < c.lo[0] || x0 > c.hi[0] || z1 < c.lo[1] || z0 > c.hi[1] {
                    continue;
                }
                if t.iter()
                    .all(|q| water.owner[q.wet as usize] as usize != c.body + 1)
                {
                    continue;
                }
                let meets = t
                    .iter()
                    .any(|q| water.river_meet.binary_search(&q.wet).is_ok());
                let past = c
                    .ends
                    .iter()
                    .filter(|_| meets)
                    .filter(|e| v.iter().any(|v| e.has([v.pos[0], v.pos[2]], v.pos[1])))
                    .flat_map(|e| &e.triangles);
                for tri in c.triangles.iter().chain(past) {
                    let near = |k: usize, lo: f32, hi: f32| {
                        let q = tri.map(|q| q[k]);
                        q[0].max(q[1]).max(q[2]) >= lo && q[0].min(q[1]).min(q[2]) <= hi
                    };
                    if !near(0, x0, x1) || !near(1, z0, z1) {
                        continue;
                    }
                    let mut left = Vec::new();
                    for poly in parts.take().unwrap_or_else(|| vec![v.to_vec()]) {
                        cut_out(poly, tri, &mut left);
                    }
                    parts = Some(left);
                }
            }
        }
        if let Some(parts) = parts {
            for poly in parts {
                let first = mesh.positions.len() as i32;
                for q in &poly {
                    push(mesh, q);
                }
                for q in 1..poly.len() as i32 - 1 {
                    mesh.indices.extend([first, first + q, first + q + 1]);
                }
            }
            continue;
        }
        let mut index = [0i32; 3];
        for k in 0..3 {
            index[k] = *ids.entry((tile, t[k])).or_insert_with(|| push(mesh, &v[k]));
        }
        // Deep water is opaque: it needs no blending. A steep triangle is
        // white water, never opaque, and the edge of a lake is never.
        let deep = p.opaque_clarities > 0.0
            && v.iter().all(|q| {
                q.uv[0] > q.colour[3] * p.clarity_scale * p.opaque_clarities
                    && (q.flow[1] < STILL_FLAG * 0.5 || q.flow[1] - STILL_FLAG > p.edge_fade_m)
            })
            && {
                let y = v.map(|q| q.pos[1]);
                y[0].max(y[1]).max(y[2]) - y[0].min(y[1]).min(y[2]) < p.max_quad_drop_m
            };
        if deep {
            mesh.deep_indices.extend(index);
        } else {
            mesh.indices.extend(index);
        }
    }
    let mut out: Vec<TileMesh> = tiles
        .into_values()
        .filter(|t| !t.positions.is_empty())
        .collect();
    out.sort_by_key(|t| t.tile);
    for t in &mut out {
        let mut lo = [f32::MAX; 3];
        let mut hi = [f32::MIN; 3];
        for v in &t.positions {
            for k in 0..3 {
                lo[k] = lo[k].min(v[k]);
                hi[k] = hi[k].max(v[k]);
            }
        }
        t.aabb = (lo, hi);
    }
    out
}

/// The foam of a steep surface at a wet river sample, 0 to 1.
fn cascade(water: &Water, level: &[f32], i: usize, p: &MeshParams) -> f32 {
    let size = water.size;
    let (x, z) = (i % size, i / size);
    let mut slope = 0.0f32;
    for zz in z.saturating_sub(1)..=(z + 1).min(size - 1) {
        for xx in x.saturating_sub(1)..=(x + 1).min(size - 1) {
            let j = zz * size + xx;
            if j == i || water.owner[j] != water.owner[i] {
                continue;
            }
            let run = if xx != x && zz != z {
                std::f32::consts::SQRT_2
            } else {
                1.0
            };
            slope = slope.max((level[j] - level[i]).abs() / (run * water.spacing));
        }
    }
    ((slope - p.cascade_slope) / p.cascade_slope.max(0.01)).clamp(0.0, 1.0)
}

/// A sample near the line where two waters meet.
#[derive(Clone, Copy, Debug)]
struct Meet {
    /// The colour (linear) and the clarity: at the line, half of each water.
    look: [f32; 4],
    /// How much it glows, 0 to 1.
    glow: f32,
    /// In a lake: the current of the river that runs in.
    flow: [f32; 2],
}

/// Where the waters of a zone meet.
struct Meets {
    at: HashMap<u32, Meet>,
    /// The mouths of the rivers that meet their lake at no line (a fall is
    /// between them).
    far: Vec<Mouth>,
}

/// Finds the samples near each line where two waters meet with no step. The
/// distance goes through the water from the line itself, so both sides have
/// the same colour along all of it. (Before, the colours mixed in a circle
/// round the last sample of the river. A wide mouth showed a square edge
/// between the two colours, S-212.)
fn meets(water: &Water, level: &[f32], looks: &[[f32; 4]], p: &MeshParams) -> Meets {
    use std::cmp::Reverse;
    use std::collections::{BinaryHeap, HashSet};
    let n = water.size;
    let owner = &water.owner;
    let sample: HashMap<u32, usize> = water
        .river_samples
        .iter()
        .enumerate()
        .map(|(k, &s)| (s, k))
        .collect();
    let is_river = |i: usize| water.bodies[owner[i] as usize - 1].kind == WaterKind::River;
    let current = |i: usize| -> Option<([f32; 2], f32)> {
        let &k = sample.get(&(i as u32)).filter(|_| is_river(i))?;
        let cell = water.river_sample_cell[k] as usize;
        let width = water.river_cells.get(cell).map_or(2.0, |c| c.width_m);
        Some((water.river_sample_flow[k], width))
    };
    let mut pairs: HashSet<(usize, usize)> = HashSet::new();
    // The queue: (the part of the reach in 1/4096, the sample) first, then
    // the source.
    let mut queue = BinaryHeap::new();
    let mut from: Vec<(usize, f32, [f32; 2])> = Vec::new();
    for z in 0..n - 1 {
        for x in 0..n - 1 {
            let i = z * n + x;
            for j in [i + 1, i + n] {
                if owner[i] == 0 || owner[j] == 0 || owner[i] == owner[j] {
                    continue;
                }
                if (level[i] - level[j]).abs() > JOIN_STEP_M {
                    continue;
                }
                let run = [current(i), current(j)];
                let width = run.iter().flatten().map(|r| r.1).fold(0.0, f32::max);
                let reach = (width * p.plume_widths).clamp(p.plume_min_m, PLUME_MAX_M);
                for (a, b, river) in [(i, j, run[1]), (j, i, run[0])] {
                    let (body, other) = (owner[a] as usize - 1, owner[b] as usize - 1);
                    pairs.insert((body, other));
                    let flow = match river {
                        Some((f, _)) if !is_river(a) => f,
                        _ => [0.0; 2],
                    };
                    let part = 0.5 * water.spacing / reach;
                    queue.push(Reverse((
                        (part * 4096.0) as u32,
                        a as u32,
                        from.len() as u32,
                    )));
                    from.push((other, reach, flow));
                }
            }
        }
    }
    let mut far = mouths(water, p);
    far.retain(|m| !pairs.contains(&(m.lake, m.river)));
    let look_at = |i: usize| {
        let (x, z) = water.world((i % n) as u32, (i / n) as u32);
        mouth_colour(&far, owner[i] as usize - 1, looks, x, z)
    };
    let glow_of = |body: usize| water.bodies[body].look.glows() as u32 as f32;
    let mut at: HashMap<u32, Meet> = HashMap::new();
    while let Some(Reverse((d, i, k))) = queue.pop() {
        if at.contains_key(&i) {
            continue;
        }
        let (other, reach, flow) = from[k as usize];
        let t = 1.0 - d as f32 / 4096.0;
        let part = t * t * (3.0 - 2.0 * t) * 0.5;
        let glow = glow_of(owner[i as usize] as usize - 1);
        at.insert(
            i,
            Meet {
                look: mix_look(look_at(i as usize), looks[other], part),
                glow: glow + (glow_of(other) - glow) * part,
                flow: flow.map(|f| f * t * t),
            },
        );
        let (x, z) = (i as usize % n, i as usize / n);
        for zz in z.saturating_sub(1)..=(z + 1).min(n - 1) {
            for xx in x.saturating_sub(1)..=(x + 1).min(n - 1) {
                let j = zz * n + xx;
                if owner[j] != owner[i as usize] || at.contains_key(&(j as u32)) {
                    continue;
                }
                let run = (xx as f32 - x as f32).hypot(zz as f32 - z as f32) * water.spacing;
                let next = d + (run / reach * 4096.0) as u32;
                if next < 4096 {
                    queue.push(Reverse((next, j as u32, k)));
                }
            }
        }
    }
    // Each sample of the lake has the current of the nearest part of the
    // mouth. Between two parts, the current turns in one step: a line in the
    // ripples. So it takes the mean of the samples round it, many times.
    let mut runs: Vec<u32> = at
        .iter()
        .filter(|(_, m)| m.flow != [0.0; 2])
        .map(|(&i, _)| i)
        .collect();
    runs.sort_unstable();
    let place = |i: u32| runs.binary_search(&i).ok();
    let round: Vec<Vec<usize>> = runs
        .iter()
        .map(|&i| near4(i, n).filter_map(place).collect())
        .collect();
    let mut flow: Vec<[f32; 2]> = runs.iter().map(|i| at[i].flow).collect();
    for _ in 0..FLOW_PASSES {
        flow = (0..flow.len())
            .map(|k| {
                let around = round[k].iter().map(|&j| flow[j]);
                let sum = around.fold(flow[k], |a, f| [a[0] + f[0], a[1] + f[1]]);
                sum.map(|v| v / (round[k].len() + 1) as f32)
            })
            .collect();
    }
    for (i, f) in runs.iter().zip(flow) {
        if let Some(m) = at.get_mut(i) {
            m.flow = f;
        }
    }
    // Two rivers that run in side by side: the lake between them changes from
    // the colour of the one to that of the other in one step. So the colour
    // takes the mean too, across the line of the two waters.
    let mut all: Vec<u32> = at.keys().copied().collect();
    all.sort_unstable();
    // The look in sRGB, the clarity and the glow.
    let five = |c: [f32; 4], g: f32| [srgb(c[0]), srgb(c[1]), srgb(c[2]), c[3], g];
    let mut look: Vec<[f32; 5]> = all.iter().map(|i| five(at[i].look, at[i].glow)).collect();
    // The samples beside each one, and the sum of those with a fixed look.
    let round: Vec<(Vec<usize>, [f32; 5], usize)> = all
        .par_iter()
        .map(|&i| {
            let (mut list, mut sum, mut fixed) = (Vec::with_capacity(4), [0.0; 5], 0);
            for j in near4(i, n) {
                let j_ = j as usize;
                if owner[j_] == 0 || (level[i as usize] - level[j_]).abs() > JOIN_STEP_M {
                    continue;
                }
                if let Ok(k) = all.binary_search(&j) {
                    list.push(k);
                } else {
                    let v = five(look_at(j_), glow_of(owner[j_] as usize - 1));
                    sum = std::array::from_fn(|k| sum[k] + v[k]);
                    fixed += 1;
                }
            }
            (list, sum, fixed)
        })
        .collect();
    for _ in 0..LOOK_PASSES {
        look = round
            .par_iter()
            .enumerate()
            .map(|(k, (list, sum, fixed))| {
                let mut v = look[k];
                for (a, b) in v.iter_mut().zip(sum) {
                    *a += b;
                }
                for &j in list {
                    for (a, b) in v.iter_mut().zip(look[j]) {
                        *a += b;
                    }
                }
                v.map(|a| a / (list.len() + fixed + 1) as f32)
            })
            .collect();
    }
    for (i, v) in all.iter().zip(look) {
        if let Some(m) = at.get_mut(i) {
            m.look = [linear(v[0]), linear(v[1]), linear(v[2]), v[3]];
            m.glow = v[4];
        }
    }
    Meets { at, far }
}

/// So many times the colour of the water takes the mean of its neighbours.
const LOOK_PASSES: usize = 40;

/// So many times the current in a lake takes the mean of its neighbours.
const FLOW_PASSES: usize = 24;

/// The four samples beside a sample (not at the border of the zone).
fn near4(i: u32, size: usize) -> impl Iterator<Item = u32> {
    let n = size as u32;
    [i.wrapping_sub(n), i.wrapping_sub(1), i + 1, i + n]
        .into_iter()
        .filter(move |&j| j < n * n)
}

/// The longest reach of the colour of a river in a lake, in metres.
const PLUME_MAX_M: f32 = 45.0;

/// Mixes a part of the look `o` into the look `c`. The mix is in sRGB, so a
/// strong colour (rust) does not take over the lake.
fn mix_look(mut c: [f32; 4], o: [f32; 4], part: f32) -> [f32; 4] {
    for k in 0..3 {
        let (a, b) = (srgb(c[k]), srgb(o[k]));
        c[k] = linear(a + (b - a) * part);
    }
    c[3] += (o[3] - c[3]) * part;
    c
}

/// The mouth of a river in a lake of another look: where (x, z), how far
/// the two waters mix, and the two bodies.
struct Mouth {
    at: [f32; 2],
    reach_m: f32,
    river: usize,
    lake: usize,
}

/// Gives the mouth of each river that ends in a lake or pond.
fn mouths(water: &Water, p: &MeshParams) -> Vec<Mouth> {
    let size = water.size as u32;
    let reach = 10u32;
    water
        .bodies
        .iter()
        .enumerate()
        .filter(|(_, b)| b.kind == WaterKind::River)
        .filter_map(|(r, b)| {
            let (mx, mz) = b.spill_sample;
            // The nearest sample of still water.
            let mut best: Option<(u32, u16)> = None;
            for z in mz.saturating_sub(reach)..=(mz + reach).min(size - 1) {
                for x in mx.saturating_sub(reach)..=(mx + reach).min(size - 1) {
                    let id = water.owner[(z * size + x) as usize];
                    if id == 0 || water.bodies[id as usize - 1].kind == WaterKind::River {
                        continue;
                    }
                    let d = x.abs_diff(mx).pow(2) + z.abs_diff(mz).pow(2);
                    if best.is_none_or(|b| (d, id) < b) {
                        best = Some((d, id));
                    }
                }
            }
            let (_, lake) = best?;
            let width = water
                .river_cells
                .iter()
                .filter(|c| c.body as usize == r)
                .min_by_key(|c| c.sample.0.abs_diff(mx).pow(2) + c.sample.1.abs_diff(mz).pow(2))
                .map_or(2.0, |c| c.width_m.max(1.0));
            let (x, z) = water.world(mx, mz);
            Some(Mouth {
                at: [x, z],
                reach_m: (width * p.plume_widths).max(p.plume_min_m),
                river: r,
                lake: lake as usize - 1,
            })
        })
        .collect()
}

/// The colour (linear) and the clarity of the water of a body at (x, z).
/// Where a river of another look falls into a lake, the two waters mix.
fn mouth_colour(mouths: &[Mouth], body: usize, looks: &[[f32; 4]], x: f32, z: f32) -> [f32; 4] {
    let mut c = looks[body];
    for m in mouths {
        let other = if m.river == body {
            m.lake
        } else if m.lake == body {
            m.river
        } else {
            continue;
        };
        let d = ((x - m.at[0]).powi(2) + (z - m.at[1]).powi(2)).sqrt();
        let t = (1.0 - d / m.reach_m).clamp(0.0, 1.0);
        let w = t * t * (3.0 - 2.0 * t) * 0.5;
        if w <= 0.0 {
            continue;
        }
        c = mix_look(c, looks[other], w);
    }
    c
}

/// The foot of a fall: a line across the pool (from `a` to `b`), the
/// reach of its foam downstream in metres and how strong it is.
struct Landing {
    a: [f32; 2],
    b: [f32; 2],
    /// The water level at the foot. Only water near this level (the pool)
    /// gets the foam, not a cascade beside the fall.
    level: f32,
    reach_m: f32,
    strength: f32,
}

/// Gives the landing of each fall: a line as wide as the foot, a little
/// down the pool. A tall fall throws its foam farther and whiter; a low
/// weir gives a narrow band of foam along its foot.
fn landings(water: &Water, p: &MeshParams) -> Vec<Landing> {
    water
        .falls
        .iter()
        .map(|f| {
            let foot = f.bottom();
            let w = f.widths.last().copied().unwrap_or(f.width_m);
            let reach = (p.landing_min_m + f.height_m * p.landing_per_height).min(p.landing_max_m);
            let (dx, dz) = (f.dir[0], f.dir[1]);
            let (sx, sz) = (-dz, dx);
            let c = [foot[0] + dx * reach * 0.25, foot[2] + dz * reach * 0.25];
            let h = (w * 0.5 - reach * 0.3).max(0.0);
            Landing {
                level: foot[1],
                a: [c[0] - sx * h, c[1] - sz * h],
                b: [c[0] + sx * h, c[1] + sz * h],
                reach_m: reach,
                strength: (0.45 + f.height_m / p.landing_full_height_m).min(1.0),
            }
        })
        .collect()
}

/// The foam of the landings at (x, y, z), 0 to 1: full at the foot line,
/// none at the reach, with a soft edge. Water more than
/// `LANDING_LEVEL_M` above or below the foot gets none (2026-12-20: a
/// steep cascade beside a fall turned into a white slab).
fn landing_foam(landings: &[Landing], x: f32, y: f32, z: f32) -> f32 {
    landings.iter().fold(0.0f32, |acc, l| {
        if (y - l.level).abs() > LANDING_LEVEL_M {
            return acc;
        }
        let (ex, ez) = (l.b[0] - l.a[0], l.b[1] - l.a[1]);
        let len2 = ex * ex + ez * ez;
        let t = if len2 > 1e-6 {
            (((x - l.a[0]) * ex + (z - l.a[1]) * ez) / len2).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let (px, pz) = (l.a[0] + ex * t, l.a[1] + ez * t);
        let d = ((x - px).powi(2) + (z - pz).powi(2)).sqrt();
        let k = (1.0 - d / l.reach_m).clamp(0.0, 1.0);
        acc.max(k * k * (3.0 - 2.0 * k) * l.strength)
    })
}

/// Only water within this height of the foot of a fall gets its landing
/// foam, in metres.
const LANDING_LEVEL_M: f32 = 1.5;

/// The deep colour (linear) and the clarity / `clarity_scale` of a body.
fn body_colour(body: &WaterBody, p: &MeshParams) -> [f32; 4] {
    [
        linear(body.deep_colour[0]),
        linear(body.deep_colour[1]),
        linear(body.deep_colour[2]),
        (body.clarity_m / p.clarity_scale.max(0.01)).clamp(0.0, 1.0),
    ]
}

/// Gives the tile (x, z) of a world position.
fn tile_of(water: &Water, p: &MeshParams, wx: f32, wz: f32) -> (i32, i32) {
    let corner = water.size as f32 * 0.5 * water.spacing;
    (
        ((wx + corner) / p.tile_m).floor() as i32,
        ((wz + corner) / p.tile_m).floor() as i32,
    )
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::water::{Look, WaterKind};

    /// A flat zone of 64 samples at 0 m with a round pond of radius 10 m
    /// at level 1 m.
    pub(crate) fn pond() -> (Water, HeightMap) {
        let size = 64;
        let heights = HeightMap::from_fn(size, 1.0, |x, z| {
            let d = ((x as f32 - 32.0).powi(2) + (z as f32 - 32.0).powi(2)).sqrt();
            if d < 10.0 {
                0.0
            } else {
                2.0
            }
        });
        let mut owner = vec![0u16; size * size];
        let (mut min, mut max) = ((u32::MAX, u32::MAX), (0, 0));
        let mut n = 0;
        for z in 0..size {
            for x in 0..size {
                if heights.data[z * size + x] < 1.0 {
                    owner[z * size + x] = 1;
                    min = (min.0.min(x as u32), min.1.min(z as u32));
                    max = (max.0.max(x as u32), max.1.max(z as u32));
                    n += 1;
                }
            }
        }
        let body = WaterBody {
            number: 0,
            kind: WaterKind::Pond,
            level: 1.0,
            spill: 2.0,
            spill_sample: (0, 0),
            deepest_sample: (32, 32),
            min,
            max,
            wet_samples: n,
            area_m2: n as f32,
            max_depth_m: 1.0,
            fill_part: 0.5,
            look: Look::ClearSpring,
            deep_colour: [0.1, 0.4, 0.4],
            clarity_m: 4.0,
            viscosity: 0.0,
            density: 1.0,
            temperature: 0.1,
            flow_mps: 0.0,
        };
        let water = Water {
            size,
            spacing: 1.0,
            bodies: vec![body],
            owner,
            damp_height_m: 0.6,
            ..Water::default()
        };
        (water, heights)
    }

    #[test]
    fn a_pond_is_one_flat_mesh_that_covers_its_water() {
        let (water, heights) = pond();
        let meshes = build_meshes(&water, &heights, &MeshParams::default());
        assert_eq!(meshes.len(), 1);
        let m = &meshes[0];
        assert!(m.positions.iter().all(|p| p[1] == 1.0));
        assert_eq!(m.positions.len(), m.colours.len());
        assert_eq!(m.positions.len(), m.uvs.len());
        assert_eq!(m.positions.len(), m.flows.len());
        assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
        // A circle of 10 m has about 314 m2.
        let area: f32 = m
            .indices
            .chunks(3)
            .map(|t| {
                let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
                ((b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0])).abs() * 0.5
            })
            .sum();
        assert!(area > 314.0 && area < 600.0, "area {area}");
        // The centre has the full depth, the shore vertices are dry.
        assert!(m.uvs.iter().any(|uv| (uv[0] - 1.0).abs() < 1e-6));
        assert!(m.uvs.iter().any(|uv| uv[0] < 0.0));
        // The clarity is in the alpha.
        assert!((m.colours[0][3] - 0.5).abs() < 1e-6);
    }

    #[test]
    fn deep_quads_go_to_the_opaque_list() {
        let (water, heights) = pond();
        let off = MeshParams {
            opaque_clarities: 0.0,
            ..MeshParams::default()
        };
        let none = &build_meshes(&water, &heights, &off)[0];
        assert!(none.deep_indices.is_empty());
        // The pond is 1 m deep and the clarity is 4 m: 0.2 clarities
        // are already opaque, so the centre is deep.
        let p = MeshParams {
            opaque_clarities: 0.2,
            ..MeshParams::default()
        };
        let m = &build_meshes(&water, &heights, &p)[0];
        assert!(!m.deep_indices.is_empty());
        assert!(!m.indices.is_empty());
        assert_eq!(m.triangles(), none.triangles());
    }

    #[test]
    fn triangles_face_up() {
        let (water, heights) = pond();
        let m = &build_meshes(&water, &heights, &MeshParams::default())[0];
        for t in m.indices.chunks(3) {
            let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
            let u = [b[0] - a[0], b[2] - a[2]];
            let v = [c[0] - a[0], c[2] - a[2]];
            // Godot draws a face that is clockwise on the screen as the
            // front. Seen from above, x goes to the right and z goes down
            // the screen. Thus a clockwise triangle has a positive cross
            // product in (x, z).
            let cross = u[0] * v[1] - u[1] * v[0];
            assert!(cross > 0.0, "cross {cross}");
        }
    }

    #[test]
    fn small_tiles_split_the_mesh() {
        let (water, heights) = pond();
        let p = MeshParams {
            tile_m: 16.0,
            ..MeshParams::default()
        };
        let meshes = build_meshes(&water, &heights, &p);
        // The pond is at the corner of four tiles of 16 m.
        assert!(meshes.len() >= 4, "tiles {}", meshes.len());
        let all: usize = meshes.iter().map(TileMesh::triangles).sum();
        let one = build_meshes(&water, &heights, &MeshParams::default())[0].triangles();
        assert_eq!(all, one);
    }

    #[test]
    fn a_river_mesh_slopes_and_flows() {
        use crate::highlands::{generate, HighlandsParams};
        let zone = generate(7, 1024, 2.0, &HighlandsParams::default());
        let w = &zone.water;
        let meshes = build_meshes(w, &zone.heights, &MeshParams::default());
        let flowing = meshes
            .iter()
            .flat_map(|m| &m.flows)
            .filter(|f| f[1] < STILL_FLAG * 0.5 && (f[0] != 0.0 || f[1] != 0.0))
            .count();
        assert!(flowing > 100, "flowing vertices {flowing}");
        // Each river vertex is within the levels that the mesh reads: those
        // of the river samples and of the dry samples beside them. A dry
        // vertex at the shore lies on its ground, which can be lower. Where
        // a river leaves the zone, the sheet bends down to the ground.
        let levels = || {
            let edge = w.river_edge.iter().map(|e| e.level);
            w.river_sample_level.iter().copied().chain(edge)
        };
        let lo = levels().fold(f32::MAX, f32::min) - 1e-3;
        let hi = levels().fold(f32::MIN, f32::max) + 1e-3;
        let leaves = |v: &[f32; 3]| v[0].abs().max(v[2].abs()) > 1024.0 - 16.0;
        for m in &meshes {
            for ((v, f), uv) in m.positions.iter().zip(&m.flows).zip(&m.uvs) {
                if f[1] < STILL_FLAG * 0.5 && (f[0] != 0.0 || f[1] != 0.0) {
                    assert!(
                        (v[1] >= lo || uv[0] <= 0.0 || leaves(v)) && v[1] <= hi,
                        "vertex {v:?} depth {} is not in {lo} to {hi}",
                        uv[0]
                    );
                }
            }
            assert!(m.indices.iter().all(|&i| (i as usize) < m.positions.len()));
            // The foam, with the flag of a glowing river taken off.
            assert!(m.uvs.iter().all(|uv| {
                let foam = uv[1] - (uv[1] / GLOW_STEP).floor() * GLOW_STEP;
                (0.0..=1.0).contains(&foam)
            }));
        }
    }

    /// A straight river down a steep slope (1.5 m for each metre, steeper
    /// than a quad may drop) on a zone of 32 samples: x from 4 to 27, z
    /// from 12 to 19. The water is 0.3 m deep. It has no falls.
    fn steep_river() -> (Water, HeightMap) {
        use crate::rivers::RiverCell;
        let size = 32;
        let level = |x: usize| 60.0 - 1.5 * x as f32;
        let heights = HeightMap::from_fn(size, 1.0, |x, z| {
            let x = x.min(size - 1);
            let bank = if (12..=19).contains(&z) { 0.0 } else { 3.0 };
            level(x) - 0.3 + bank
        });
        let mut pond = pond().0.bodies[0].clone();
        pond.kind = WaterKind::River;
        pond.min = (4, 12);
        pond.max = (27, 19);
        let mut water = Water {
            size,
            spacing: 1.0,
            bodies: vec![pond],
            owner: vec![0; size * size],
            ..Water::default()
        };
        for x in 4..=27usize {
            water.river_cells.push(RiverCell {
                body: 0,
                sample: (x as u32, 16),
                at: [x as f32 - 16.0, 0.0],
                level: level(x),
                bed: level(x) - 0.3,
                flow: [2.0, 0.0],
                foam: 0.0,
                next: u32::MAX,
                width_m: 8.0,
            });
        }
        for z in 12..=19usize {
            for x in 4..=27usize {
                water.owner[z * size + x] = 1;
            }
        }
        for s in 0..size * size {
            let x = s % size;
            if water.owner[s] == 1 {
                water.river_samples.push(s as u32);
                water.river_sample_cell.push((x - 4) as u32);
                water.river_sample_level.push(level(x));
                water.river_sample_flow.push([2.0, 0.0]);
                water.river_sample_foam.push(0.0);
                water.river_sample_fall.push(false);
            }
        }
        (water, heights)
    }

    /// How much of the ground plan the meshes draw in a box, in m2: the
    /// area of each triangle whose centre is in it.
    fn drawn(meshes: &[TileMesh], x: [f32; 2], z: [f32; 2]) -> f32 {
        let mut sum = 0.0;
        for m in meshes {
            for t in m.indices.chunks(3).chain(m.deep_indices.chunks(3)) {
                let [a, b, c] = [0, 1, 2].map(|i| m.positions[t[i] as usize]);
                let mid = |k: usize| (a[k] + b[k] + c[k]) / 3.0;
                if (x[0]..=x[1]).contains(&mid(0)) && (z[0]..=z[1]).contains(&mid(2)) {
                    sum += ((b[0] - a[0]) * (c[2] - a[2]) - (b[2] - a[2]) * (c[0] - a[0])) * 0.5;
                }
            }
        }
        sum
    }

    #[test]
    fn a_steep_river_with_no_fall_has_no_holes() {
        // S-248: the mesh left out each quad that dropped more than 1 m,
        // but no fall drew it, so a steep river had holes.
        let (water, heights) = steep_river();
        let meshes = build_meshes(&water, &heights, &MeshParams::default());
        // All of the water between the wet samples is drawn: 23 x 7 m.
        let inner = drawn(&meshes, [-12.0, 11.0], [-4.0, 3.0]);
        assert!((inner - 23.0 * 7.0).abs() < 0.01, "area {inner}");
        // A steep quad is a cascade: it has full foam and is never opaque.
        assert!(meshes.iter().all(|m| m.deep_indices.is_empty()));
        let foamy = meshes
            .iter()
            .flat_map(|m| &m.uvs)
            .filter(|uv| uv[1] >= 1.0)
            .count();
        assert!(foamy > 100, "foamy vertices {foamy}");
        // A dry vertex at the shore is never above its ground.
        for m in &meshes {
            for (p, uv) in m.positions.iter().zip(&m.uvs) {
                let (x, z) = (p[0] as isize + 16, p[2] as isize + 16);
                if !(12..=19).contains(&z) || !(4..=27).contains(&x) {
                    assert!(uv[0] <= 1e-4, "a dry vertex is {} m under water", uv[0]);
                }
            }
        }
    }

    #[test]
    fn a_fall_cuts_only_the_water_under_its_curtain() {
        use crate::waterfalls::{FallFeature, Waterfall};
        let (mut water, heights) = steep_river();
        let before = build_meshes(&water, &heights, &MeshParams::default());
        // A fall of 4 m width on the centre line, from x = 0 to x = 4 (world).
        water.falls.push(Waterfall {
            number: 0,
            body: 0,
            path: vec![[0.0, 36.0, 0.0], [4.0, 30.0, 0.0]],
            width_m: 4.0,
            widths: vec![4.0, 4.0],
            joins: None,
            height_m: 6.0,
            length_m: 4.0,
            dir: [1.0, 0.0],
            flow_mps: 2.0,
            thick: false,
            glow: false,
            colour: [0.3, 0.3, 0.3],
            feature: FallFeature::Plain,
            hole: None,
            cells: Vec::new(),
            form: Default::default(),
            unit_flow: 0.3,
            course: Default::default(),
        });
        let p = MeshParams::default();
        let after = build_meshes(&water, &heights, &p);
        let all = |m: &[TileMesh]| drawn(m, [-16.0, 16.0], [-16.0, 16.0]);
        // The water ends exactly on the line above the lip and on the line
        // past the foot, and at the two sides of the curtain.
        let (long, wide) = (
            4.0 + 2.0 * p.curtain_upstream_m,
            4.0 + 2.0 * p.curtain_side_m,
        );
        let cut = all(&before) - all(&after);
        assert!((cut - long * wide).abs() < 0.05, "cut {cut} m2");
        let x = [0.1 - p.curtain_upstream_m, 3.9 + p.curtain_upstream_m];
        assert!(drawn(&after, x, [-2.4, 2.4]) < 0.05);
    }

    #[test]
    fn the_shore_of_a_round_bowl_is_round() {
        // The ground is a bowl whose slope is 0.3: its shore at 1 m is a
        // circle of 10.3 m, which knows nothing of the grid.
        let (mut water, _) = pond();
        let bowl = |x: f32, z: f32| 1.0 + 0.3 * ((x - 32.0).hypot(z - 32.0) - 10.3);
        let heights = HeightMap::from_fn(64, 1.0, |x, z| bowl(x as f32, z as f32));
        for (o, g) in water.owner.iter_mut().zip(&heights.data) {
            *o = u16::from(*g < 1.0);
        }
        let meshes = build_meshes(&water, &heights, &MeshParams::default());
        let mut n = 0;
        for m in &meshes {
            for t in m.indices.chunks(3) {
                for k in 0..3 {
                    let (i, j) = (t[k] as usize, t[(k + 1) % 3] as usize);
                    let (a, b) = (m.uvs[i][0], m.uvs[j][0]);
                    let (p, q) = (m.positions[i], m.positions[j]);
                    // No side of the sheet is over the ground at its end.
                    assert!(p[1] <= 1.0 + 1e-6);
                    if (a > 0.0) != (b > 0.0) {
                        let s = a / (a - b);
                        let x = p[0] + (q[0] - p[0]) * s;
                        let z = p[2] + (q[2] - p[2]) * s;
                        assert!((x.hypot(z) - 10.3).abs() < 0.04, "{}", x.hypot(z));
                        n += 1;
                    }
                }
            }
        }
        assert!(n > 60, "{n} places on the shore");
    }

    #[test]
    fn the_query_reads_the_drawn_water() {
        let (water, heights) = pond();
        for m in &build_meshes(&water, &heights, &MeshParams::default()) {
            for t in m.indices.chunks(3) {
                let v = [0, 1, 2].map(|k| m.positions[t[k] as usize]);
                let mid = |k: usize| (v[0][k] + v[1][k] + v[2][k]) / 3.0;
                let (x, z) = (mid(0), mid(2));
                if mid(1) - heights.sample_world(x, z) > 0.01 {
                    let here = water.at(&heights, x, z).expect("water");
                    assert!((here.level - mid(1)).abs() < 0.01);
                }
            }
        }
    }
}
