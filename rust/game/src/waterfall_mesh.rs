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

/// `UV2.x` of the curtain has this added for a wide fall (a smooth face):
/// the shader breaks it into several curtains with gaps between them.
pub const WIDE_SPEED_FLAG: f32 = 200.0;

/// `UV2.x` (the kind) of an effect card has this added for a glowing
/// fall.
pub const GLOW_KIND_FLAG: f32 = 10.0;

/// The settings of the fall meshes.
#[derive(Clone, Debug, PartialEq)]
pub struct FallParams {
    /// The size of one tile (as for the water meshes), in metres.
    pub tile_m: f32,
    /// The distance between two rows of the curtain near the lip and
    /// the foot, in metres.
    pub row_m: f32,
    /// The rows grow to this distance in the middle of a long fall.
    pub row_far_m: f32,
    /// The most inner columns of one curtain (a fall 160 m wide).
    pub max_columns: usize,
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
    /// The lip speed of a large river is higher, up to this (and up to
    /// `lip_speed_wide_mps` for a wide fall).
    pub lip_speed_max_mps: f32,
    pub lip_speed_wide_mps: f32,
    /// The fastest the water of a wide fall leaves its lip: its arc lands
    /// at the foot, unless that needs more speed.
    pub wide_speed_max_mps: f32,
    /// The front layer is this much higher in the middle of the sheet
    /// than at its sides, in metres, plus a little for a wide fall, up
    /// to `bulge_max_m`: the water is rounded, not a flat film.
    pub bulge_m: f32,
    pub bulge_max_m: f32,
    /// A fall at least this wide is drawn as one smooth face over the
    /// rock, not lying on each ledge.
    pub smooth_face_m: f32,
    /// A fall lower than this is never a smooth face (see `is_wide`).
    pub wide_min_drop_m: f32,
    /// The roll of water over a wide lip: its height (plus 1.2 % of the
    /// width, up to `roll_max_m`) and its run past the lip.
    pub roll_m: f32,
    pub roll_max_m: f32,
    pub roll_run_m: f32,
    /// A wide sheet bows out from its cliff by this part of its height in
    /// the middle of the fall, up to `bow_max_m`.
    pub bow_part: f32,
    pub bow_max_m: f32,
    /// The most spray cards across the foot of a wide fall.
    pub spray_max: usize,
    /// Where the ground slopes more than this along the flow, a sheet that
    /// lies on it is a cascade: `cascade_offset_m` over the rock, whiter.
    pub cascade_slope: f32,
    pub cascade_offset_m: f32,
    /// How far a cascade's colour goes toward white.
    pub cascade_white: f32,
    /// A smooth face lies at least this far over the highest ground near
    /// each vertex, so the far terrain does not poke through it.
    pub wide_offset_m: f32,
    /// The lip of a column of a wide fall is where the ground under it is
    /// this far below the top of the fall.
    pub lip_drop_m: f32,
    /// Or this part of the height of the fall, if more: the lip is the
    /// brink of the cliff, not the first bend of the river above it.
    pub lip_drop_part: f32,
    /// The back layer of the curtain lies this far under the front
    /// layer, in metres (never closer than 0.1 m to the ground).
    pub back_gap_m: f32,
    /// The back gap of a wide fall grows with its width, up to this.
    pub back_gap_max_m: f32,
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
            row_far_m: 2.5,
            max_columns: 40,
            column_m: 1.5,
            lip_overlap_m: 1.5,
            ground_offset_m: 0.5,
            bank_rise_m: 0.5,
            bank_reach_m: 0.35,
            bank_dive_m: 0.6,
            lip_speed_mps: 1.6,
            lip_speed_max_mps: 3.0,
            lip_speed_wide_mps: 4.0,
            wide_speed_max_mps: 10.0,
            bulge_m: 0.2,
            bulge_max_m: 1.4,
            smooth_face_m: 20.0,
            wide_min_drop_m: 8.0,
            roll_m: 0.8,
            roll_max_m: 3.0,
            roll_run_m: 6.0,
            bow_part: 0.18,
            bow_max_m: 14.0,
            spray_max: 24,
            cascade_slope: 0.3,
            cascade_offset_m: 0.15,
            cascade_white: 0.45,
            wide_offset_m: 0.9,
            lip_drop_m: 1.5,
            lip_drop_part: 0.06,
            back_gap_m: 0.35,
            back_gap_max_m: 1.4,
            lip_width_part: 0.9,
            foot_overlap_m: 1.5,
            foot_depth_m: 0.15,
            mist_max: 12,
            splash_max: 96,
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
    let foot_w = f.widths[f.widths.len() - 1];
    let n = (12.0 + 2.0 * f.height_m + 0.4 * foot_w).round() as usize;
    // A tall or wide fall has the full count.
    let n = if !matches!(f.feature, FallFeature::Tall | FallFeature::Wide) {
        n
    } else {
        n.max(p.splash_min)
    };
    n.min(p.splash_max)
}

/// How high a stream at a cave (`joins.rs`) lies over its bed.
const STREAM_OFFSET_M: f32 = 0.12;

/// The number of mist cards of a fall: 3 to `mist_max` (more on a wide fall). A thick fall and a low
/// fall have none.
pub fn mist_count(f: &Waterfall, p: &FallParams) -> usize {
    if f.thick || f.height_m < 4.0 {
        return 0;
    }
    let foot_w = f.widths[f.widths.len() - 1];
    ((2.0 + f.height_m / 6.0 + foot_w / 15.0).round() as usize).clamp(3, p.mist_max.max(3))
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
        add_curtain(t, f, &water.falls, heights, p);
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

/// The number of inner columns of the curtain at a width.
fn inner_columns(width_m: f32, p: &FallParams) -> usize {
    ((width_m / p.column_m.max(0.25)).ceil() as usize + 1).clamp(3, p.max_columns.max(3))
}

/// The distances along a fall of the rows of its curtain, from
/// `lip_overlap_m` upstream of the lip to `end` past it. The rows are
/// `row_m` apart near the lip and the foot, where the sheet bends, and
/// up to `row_far_m` apart between them (2026-12-20: 1 m rows on every
/// fall gave seed 1 50 000 triangles).
fn row_distances(
    start: f32,
    lip_rows_m: f32,
    foot_from: f32,
    end: f32,
    p: &FallParams,
) -> Vec<f32> {
    let near = p.row_m.max(0.25);
    let far = p.row_far_m.max(near);
    let mut out = vec![start];
    let mut d = start;
    while d < end - 1e-3 {
        // Near the lip or the foot: fine rows. Between them, the rows grow
        // to `far` and shrink again before the foot.
        let from_lip = d - lip_rows_m;
        let to_foot = foot_from - d;
        let step = if from_lip <= 0.0 || to_foot <= 0.0 {
            near
        } else {
            (near + 0.25 * from_lip.min(to_foot)).min(far)
        };
        d = (d + step).min(end);
        out.push(d);
    }
    out
}

/// Adds the curtain of a fall. It goes from `lip_overlap_m` upstream of
/// the lip to `foot_overlap_m` past the foot.
///
/// Each row lies across the path, as wide as the fall at that place (a
/// fall can widen or narrow as it drops). It reaches out on each side
/// until the ground is `bank_rise_m` higher than the water there (a
/// bank), or to the half width. A side that ends at a bank gets one more
/// vertex `bank_reach_m` further out and `bank_dive_m` under the ground:
/// the terrain cuts the sheet along the bank, so the edge is clean. A
/// side that ends in the open air fades out (cover 0 at the last vertex).
///
/// **Each column falls by itself** (2026-12-20). A column lies on the
/// ground (`ground_offset_m` over it, not above the water of its row)
/// until the ground drops away under it. There it leaves the rock with
/// the speed of the water (`lip_speed`) and falls in an arc
/// (y = g d² / 2v²) until it meets the ground again, on a ledge or a
/// slope, and lies on it. So a lip that is not straight, a curved cliff,
/// a ledge and a landing on a slope each give a sheet that follows them,
/// with the water standing off the rock where it falls free.
///
/// **Volume.** Across the sheet the front layer is rounded (a bulge of
/// `bulge_m` in the middle, more on a wide fall), and each column has a
/// seeded rise, so the sheet has ribs of water along the flow. A back
/// layer `back_gap_m` behind it is drawn darker.
///
/// A fall that runs into another fall (`joins`) ends at the edge of that
/// fall's sheet and fades out there, so two sheets never cross.
fn add_curtain(
    t: &mut TileFalls,
    f: &Waterfall,
    all: &[Waterfall],
    heights: &HeightMap,
    p: &FallParams,
) {
    let top = f.top();
    let bottom = f.bottom();
    let colour = {
        let c = f.colour;
        [linear(c[0]), linear(c[1]), linear(c[2])]
    };
    let inner = inner_columns(f.width_m, p);
    let columns = inner + 2;
    // Where the sheet ends: past the foot, or at the edge of the fall
    // that this one runs into.
    let mut end = f.length_m + p.foot_overlap_m;
    let mut joined = false;
    if let Some(main) = f.joins.and_then(|m| all.iter().find(|g| g.number == m)) {
        let mut d = f.length_m;
        while d > 0.0 {
            let (pos, _) = f.at_distance(d);
            if !inside_sheet(main, pos[0], pos[2], 0.3) {
                break;
            }
            d -= 0.5;
        }
        end = (d + 0.5).clamp(1.0, f.length_m);
        joined = true;
    }
    let foot_from = (f.length_m - 3.0).max(0.0);
    let ds = row_distances(-p.lip_overlap_m, 6.0, foot_from, end, p);
    let rows = ds.len();
    let speed = fall_speed(f)
        + if f.glow { GLOW_SPEED_FLAG } else { 0.0 }
        + if is_wide(f, p) { WIDE_SPEED_FLAG } else { 0.0 };
    let flag = if f.thick { THICK_FLAG } else { 0.0 };
    let base = t.curtain.positions.len() as i32;
    // The speed of the water at the lip: a large river throws its water
    // further out.
    // A wide fall throws its water further: it stands off its cliff.
    let v_max = if is_wide(f, p) {
        p.lip_speed_wide_mps
    } else {
        p.lip_speed_max_mps
    };
    let v = (p.lip_speed_mps + 0.02 * f.width_m.min(100.0) + 0.2 * f.flow_mps)
        .clamp(1.0, v_max.max(1.0));
    let g2v2 = 9.81 / (2.0 * v * v);
    let wide = is_wide(f, p);
    // The height of the roll of water over a wide lip.
    let roll_m = (p.roll_m + f.width_m * 0.012).min(p.roll_max_m);
    let bow_m = (f.height_m * p.bow_part).min(p.bow_max_m);
    let mut wide_lip: Vec<Option<f32>> = vec![None; inner_columns(f.width_m, p) + 2];
    let mut lip_ground: Vec<Option<f32>> = vec![None; inner_columns(f.width_m, p) + 2];
    // The state of each column: its y in the last row, and where it left
    // the rock (distance, y) while it falls free.
    let mut prev_y = vec![top[1]; columns];
    // The last y of each column with its volume, so that never goes up
    // the fall either.
    let mut prev_out = vec![f32::MAX; columns];
    let mut prev_d = vec![ds[0]; columns];
    let mut air: Vec<Option<(f32, f32)>> = vec![None; columns];
    // A stream at a cave lies 0.12 m over its bed, not the sheet offset.
    let ground_offset = if f.feature.of_river() {
        p.ground_offset_m
    } else {
        STREAM_OFFSET_M
    };
    // A sink stream (`joins.rs`) pours into a hole: over the hole there
    // is no ground, so the sheet falls free into it.
    let ground_at = |x: f32, z: f32| match f.hole {
        Some([hx, hz, r]) if (x - hx).powi(2) + (z - hz).powi(2) < r * r => bottom[1] - 40.0,
        _ => heights.sample_world(x, z),
    };
    // The ribs: a seeded rise for each inner column, 0 to 1.
    let ribs: Vec<f32> = (0..columns).map(|c| rand(f.number, c as u32, 21)).collect();
    // A row reaches at least as far as the rows before and after it, so
    // one low sample on a bank does not cut a notch into the edge.
    let mut extents: Vec<(f32, bool, f32, bool)> = Vec::with_capacity(rows);
    let mut frames: Vec<([f32; 3], [f32; 2], f32, f32)> = Vec::with_capacity(rows);
    let mut grounds: Vec<f32> = Vec::with_capacity(rows * columns);
    for &d in &ds {
        let past = d - f.length_m;
        let (pos, dir) = if d < 0.0 {
            let (a, dir) = f.at_distance(0.0);
            ([a[0] + dir[0] * d, a[1], a[2] + dir[1] * d], dir)
        } else if past > 0.0 {
            let n = f.path.len();
            let (a, b) = (f.path[n - 2], f.path[n - 1]);
            let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
            let len = (dx * dx + dz * dz).sqrt().max(1e-4);
            let dir = [dx / len, dz / len];
            ([b[0] + dir[0] * past, b[1], b[2] + dir[1] * past], dir)
        } else {
            // The direction is smoothed over 3 m of the path (more on a
            // wide fall), so the rows turn gently at a bend.
            let s = (1.5 + f.width_at(d) * 0.1).min(8.0);
            let (here, _) = f.at_distance(d);
            let (a, _) = f.at_distance((d - s).max(0.0));
            let (b, _) = f.at_distance((d + s).min(f.length_m));
            let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
            let len = (dx * dx + dz * dz).sqrt();
            let local = if len > 1e-3 {
                [dx / len, dz / len]
            } else {
                f.at_distance(d).1
            };
            // A wide fall keeps its rows nearly parallel: rows 100 m long
            // that turned with a bend of the path crossed each other and
            // crumpled the sheet (2026-12-20, seed 7).
            let keep = (f.width_m / 40.0).clamp(0.0, 0.9);
            let (bx, bz) = (
                local[0] * (1.0 - keep) + f.dir[0] * keep,
                local[1] * (1.0 - keep) + f.dir[1] * keep,
            );
            let bl = (bx * bx + bz * bz).sqrt();
            let dir = if bl > 1e-3 { [bx / bl, bz / bl] } else { local };
            (here, dir)
        };
        let side = [-dir[1], dir[0]];
        let level = pos[1].clamp(bottom[1], top[1]);
        let along = (d / f.length_m.max(0.1)).clamp(0.0, 1.0);
        let ease = along * along * (3.0 - 2.0 * along);
        // A narrow fall spreads as it falls. A wide one draws in a little,
        // so its foot does not flare out over the pool (2026-12-20).
        let taper = if wide {
            1.0 - (1.0 - p.lip_width_part) * ease
        } else {
            p.lip_width_part + (1.0 - p.lip_width_part) * ease
        };
        let row_half = (f.width_at(d.clamp(0.0, f.length_m)) * 0.5 * taper).max(0.5);
        let reach = |sign: f32| -> (f32, bool) {
            let step = 0.5f32.max(row_half / 40.0);
            let mut e = 0.0f32;
            while e < row_half {
                let next = (e + step).min(row_half);
                let (x, z) = (
                    pos[0] + side[0] * sign * next,
                    pos[2] + side[1] * sign * next,
                );
                // The rock beside a wide fall is a bank only where it rises
                // over the top of the fall: the sides of a curved lip drop
                // later than the middle, and are still under the sheet.
                let bank_level = if wide && (0.0..f.length_m).contains(&d) {
                    top[1]
                } else {
                    level
                };
                if ground_at(x, z) > bank_level + p.bank_rise_m {
                    return (e.max(0.5), true);
                }
                e = next;
            }
            (row_half, false)
        };
        let (left, left_bank) = reach(-1.0);
        let (right, right_bank) = reach(1.0);
        extents.push((left, left_bank, right, right_bank));
        frames.push((pos, dir, level, row_half));
    }
    for (row, &d) in ds.iter().enumerate() {
        let (pos, dir, level, row_half) = frames[row];
        let side = [-dir[1], dir[0]];
        let past = d - f.length_m;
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
        // The highest ground near a place: the sheet clears small bumps
        // and the coarse triangles of the far terrain.
        // On a narrow fall the samples stay near the vertex: on the walls
        // of a gorge they lifted a creek 1 to 3 m off its bed (2026-12-20:
        // its foot read as a floating box).
        let (na, nb) = (0.75f32.min(f.width_m * 0.12), 0.5f32.min(f.width_m * 0.1));
        let ground_near = |x: f32, z: f32| {
            [
                (0.0f32, 0.0f32),
                (na, 0.0),
                (-na, 0.0),
                (0.0, nb),
                (0.0, -nb),
            ]
            .iter()
            .map(|&(a, b)| ground_at(x + side[0] * a + dir[0] * b, z + side[1] * a + dir[1] * b))
            .fold(f32::MIN, f32::max)
        };
        // The bulge across the sheet: more water in the middle.
        // A stream at a cave (`joins.rs`) is shallow water in its bed: no
        // bulge, and close to the ground.
        let bulge = if f.feature.of_river() {
            (p.bulge_m + f.width_m * 0.012).min(p.bulge_max_m) * if f.thick { 1.6 } else { 1.0 }
        } else {
            0.0
        };
        // The end of a joined fall fades into the other sheet.
        // The end of every sheet fades into its pool or the other sheet,
        // so it has no square end (2026-12-20: a creek's foot read as a
        // box).
        let fade_end = if row + 1 == rows {
            0.0
        } else if row + 2 == rows && !joined {
            0.6
        } else {
            1.0
        };
        // The vertices of this row: first all of them, then the free
        // columns are smoothed across the sheet, so columns that leave
        // the rock at slightly different places do not crumple it.
        let mut row_v: Vec<RowVertex> = Vec::with_capacity(columns);
        let last_y = prev_y.clone();
        for c in 0..columns {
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
            let near = ground_near(x, z);
            // On the ground, as the water of a river: never above the
            // water level, unless the ground itself is higher there.
            // The slope of the ground along the flow here.
            let slope =
                (ground_at(x - dir[0], z - dir[1]) - ground_at(x + dir[0], z + dir[1])).abs() * 0.5;
            let cascade = d > 0.0 && past <= 0.0 && slope > p.cascade_slope;
            let lying = if past > 0.0 {
                bottom[1] - p.foot_depth_m * (past / p.foot_overlap_m.max(0.01)).min(1.0)
            } else if cascade {
                // On a steep slope the water runs down the rock as a cascade:
                // it hugs the rock (2026-12-20: 1 m over the slope it read
                // as a raised paper strip).
                (ground + p.cascade_offset_m).clamp(bottom[1], top[1] + 0.1)
            } else {
                (near + ground_offset)
                    .min(level.max(near + 0.05))
                    .clamp(bottom[1], top[1] + 0.1)
            };
            let mut y = lying;
            if wide && past <= 0.0 {
                // A wide fall is one smooth face: the water surface of
                // the row (or its arc off the lip), over the ground only
                // where the rock is higher. Lying on the rock, a 100 m
                // sheet showed every ledge and looked crumpled.
                // Each column leaves the rock at its own lip: where the
                // ground under it first drops away. The lip of a wide fall
                // is curved and uneven, so a straight row of lips hid the
                // sheet in the rock of a horseshoe.
                // The bed under the column at the top of the fall.
                if d >= 0.0 && lip_ground[c].is_none() {
                    lip_ground[c] = Some(ground);
                }
                let brink = lip_ground[c].unwrap_or(top[1]);
                if wide_lip[c].is_none()
                    && d > 0.0
                    && ground < brink - p.lip_drop_m.max(f.height_m * p.lip_drop_part)
                {
                    wide_lip[c] = Some(prev_d[c].max(0.0));
                }
                // The arc of each column lands at the foot: it is as far
                // out from the cliff as the fall is long, so the sheet
                // hangs free in front of the rock (on an arc from the
                // speed of the water alone it lay on the cliff), never
                // faster than `wide_speed_max_mps`.
                // The water mounds over the brink before it falls: a seeded,
                // uneven roll just past each column's lip, so the top edge
                // of the sheet is rounded and not a ruler line (2026-12-20).
                let roll = roll_m * (0.5 + 0.9 * ribs[c]);
                let arc = match wide_lip[c] {
                    Some(l) => {
                        let run = (f.length_m - l - 1.0).max(1.0);
                        let k = ((top[1] - bottom[1]) / (run * run))
                            .max(9.81 / (2.0 * p.wide_speed_max_mps * p.wide_speed_max_mps));
                        let u = ((d - l) / p.roll_run_m).clamp(0.0, 1.0);
                        top[1] + 0.1 + roll * (1.0 - u * u) * (d > l) as u8 as f32
                            - k * (d - l) * (d - l)
                    }
                    None => top[1] + 0.1,
                };
                // The highest ground under the vertex, across the sheet
                // only: the cliff behind it must not lift a free sheet.
                let mut high = ground;
                for a in [1.5f32, -1.5, 0.75, -0.75] {
                    high = high.max(ground_at(x + side[0] * a, z + side[1] * a));
                }
                y = arc.max(high + p.wide_offset_m).min(top[1] + 0.1 + roll);
                // On the river above the lip and on a gentle slope, the
                // water surface of the row.
                if d <= 0.0 {
                    y = y.max(level);
                }
            } else if !edge && d > 0.0 && past <= 0.0 {
                // The column falls free where the ground drops away from
                // under it faster than the water would fall.
                match air[c] {
                    Some((d0, y0)) => {
                        let run = d - d0;
                        let arc = y0 - g2v2 * run * run;
                        if arc > lying {
                            y = arc;
                        } else {
                            air[c] = None;
                        }
                    }
                    None => {
                        let run = (d - prev_d[c]).max(0.05);
                        let fall_free = g2v2 * run * run;
                        if prev_y[c] - lying > fall_free + 0.05 {
                            let arc = prev_y[c] - fall_free;
                            air[c] = Some((prev_d[c], prev_y[c]));
                            y = arc.max(lying);
                        }
                    }
                }
            }
            let mut cover = fade_end;
            if edge {
                if bank {
                    y = y.min(ground - p.bank_dive_m);
                } else {
                    cover = 0.0;
                }
            }
            if !(edge && bank) {
                y = y.min(prev_y[c]);
                prev_y[c] = y;
                prev_d[c] = d;
            }
            // The volume: the bulge and the rib of this column, on the
            // front layer only (the back layer is drawn from these with
            // the gap under them, so it keeps the shape).
            // It grows over the first 2 m past the lip and goes away in
            // the last 2 m before the foot, so the river above and the
            // pool below stay flat.
            let rise = if edge || past > 0.0 || d <= 0.0 {
                0.0
            } else {
                let u = offset / row_half.max(0.5);
                let round = (1.0 - u * u).max(0.0);
                let grow = (d / 2.0).min((f.length_m - d) / 2.0).clamp(0.0, 1.0);
                bulge * round * (0.7 + 0.6 * ribs[c]) * grow
            };
            row_v.push((
                [x, y, z],
                rise,
                lying,
                edge && bank,
                cover,
                offset,
                cascade && y <= lying + 0.05,
            ));
            let _ = ground;
        }
        // Smooth the free columns across the sheet (never under the
        // ground that they lie on, never above the column's last y).
        let ys: Vec<f32> = row_v.iter().map(|v| v.0[1]).collect();
        for c in 1..columns - 1 {
            if air[c].is_none() {
                continue;
            }
            let near = (ys[c - 1] + 2.0 * ys[c] + ys[c + 1]) * 0.25;
            let lying = row_v[c].2;
            row_v[c].0[1] = near.max(lying).min(last_y[c].max(lying));
        }
        // A banked edge beside a column that stands off the rock does not
        // dive into the bank: it fades out beside its neighbour, so a sheet
        // in the air has no skirts down to the rock (2026-12-20: a creek
        // in a gorge read as a box).
        for (c, n) in [(0usize, 1usize), (columns - 1, columns - 2)] {
            if !row_v[c].3 || columns < 3 {
                continue;
            }
            let (ny, nlying) = (row_v[n].0[1], row_v[n].2);
            // Also where the bank falls away beside the sheet: diving to
            // it made a side wall (2026-12-20: a creek on a ridge read as
            // a raised paper strip).
            if ny - nlying > 0.6 || ny - row_v[c].0[1] > p.bank_dive_m + 0.6 {
                row_v[c].0[1] = ny;
                row_v[c].3 = false;
                row_v[c].4 = 0.0;
            }
        }
        for (c, v) in row_v.into_iter().enumerate() {
            let ([mut x, y, mut z], rise, _, banked, mut cover, offset, foamy) = v;
            if !banked {
                prev_y[c] = y;
            }
            let mut out_y = y + rise;
            if !banked {
                out_y = out_y.min(prev_out[c]);
                prev_out[c] = out_y;
            }
            if wide && d > 0.0 && past <= 0.0 {
                // The sheet bows out from its cliff, most in the middle of
                // its fall, so it has a body and is not a flat panel
                // (2026-12-20, Mikey: "they need more volume").
                let s = ((top[1] - out_y) / f.height_m.max(1.0)).clamp(0.0, 1.0);
                // Never into the ground in front: then the sheet's foot was
                // buried and it hung over its pool.
                // The bow goes out in eight steps and stops before the
                // first one that meets the ground, so it shrinks smoothly
                // where the ground rises (halving it made a step across the
                // sheet, 2026-12-20).
                let want = bow_m * 4.0 * s * (1.0 - s);
                let mut bow = 0.0;
                for i in 1..=8 {
                    let b = want * i as f32 / 8.0;
                    if ground_at(x + dir[0] * b, z + dir[1] * b) >= out_y - 0.3 {
                        break;
                    }
                    bow = b;
                }
                x += dir[0] * bow;
                z += dir[1] * bow;
                // Torn sides: a band of columns at each edge is less and
                // less covered toward the edge, in tongues a few rows long,
                // so the shader's noise tears it into ribbons that read from
                // far (2026-12-20: one torn column did not show at play
                // distance).
                let from_edge = c.min(columns - 1 - c);
                let band = (columns / 8).clamp(2, 5);
                if from_edge >= 1 && from_edge <= band && s > 0.08 {
                    let tongue = rand(f.number, ((row / 3) * 7 + c) as u32, 31);
                    let k = from_edge as f32 / (band + 1) as f32;
                    let torn = 0.3 + 0.6 * k + 0.35 * (tongue - 0.5) - 0.25 * s;
                    cover = cover.min(torn.clamp(0.15, 1.0));
                }
            }
            t.curtain.positions.push([x, out_y, z]);
            t.curtain.colours.push(if foamy {
                // A cascade is white water.
                let w = p.cascade_white;
                [
                    colour[0] + (0.85 - colour[0]) * w,
                    colour[1] + (0.85 - colour[1]) * w,
                    colour[2] + (0.82 - colour[2]) * w,
                    cover,
                ]
            } else {
                [colour[0], colour[1], colour[2], cover]
            });
            t.curtain.uvs.push([offset, d]);
            t.curtain.uvs2.push([speed, f.length_m + flag]);
            grounds.push(ground_at(x, z));
        }
    }
    // The back layer: the same grid, `back_gap_m` lower (but over the
    // ground), drawn darker and solid.
    let front = t.curtain.positions.len() - base as usize;
    // A wide fall is thicker, and its back layer lies behind the front
    // toward the cliff, not only under it: the water has a body.
    let wide_gap = (p.back_gap_m * (1.0 + f.width_m / 40.0)).min(p.back_gap_max_m);
    for (k, &ground) in grounds.iter().enumerate().take(front) {
        let i = base as usize + k;
        let [x, y, z] = t.curtain.positions[i];
        let edge = matches!(k % columns, 0) || k % columns == columns - 1;
        let (mut xb, mut zb) = (x, z);
        let yb = if edge {
            y
        } else if wide {
            let dir = frames[k / columns].1;
            // The sheet thickens as it falls, to about four times its
            // gap at the foot, so it has a body seen from the side.
            let s = ((top[1] - y) / f.height_m.max(1.0)).clamp(0.0, 1.0);
            let gap = wide_gap * (0.8 + 3.0 * s);
            xb -= dir[0] * gap;
            zb -= dir[1] * gap;
            (y - gap * 0.4)
                .max(ground_at(xb, zb) + 0.1)
                .max(ground + 0.1)
                .min(y)
        } else {
            (y - p.back_gap_m).max(ground + 0.1).min(y)
        };
        let colour = t.curtain.colours[i];
        let uv = t.curtain.uvs[i];
        let uv2 = t.curtain.uvs2[i];
        t.curtain.positions.push([xb, yb, zb]);
        t.curtain.colours.push(colour);
        t.curtain.uvs.push(uv);
        t.curtain.uvs2.push([uv2[0], uv2[1] + BACK_FLAG]);
    }
    for layer in 0..2 {
        let start = base + (layer * front) as i32;
        // The back layer has no edge strips.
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

/// One vertex of a curtain row while the row is built: position, volume
/// rise, the height it lies at, banked edge, cover, offset across, and
/// whether it is cascade white water.
type RowVertex = ([f32; 3], f32, f32, bool, f32, f32, bool);

/// A wide fall is drawn as one smooth face that hangs off its cliff. A
/// low one (under `wide_min_drop_m`) is a weir: it lies on its rock, as a
/// narrow fall does (2026-12-20: a 147 m wide fall 4 m high, drawn as a
/// hanging face, read as a pier or a fence).
fn is_wide(f: &Waterfall, p: &FallParams) -> bool {
    f.width_m >= p.smooth_face_m && f.height_m >= p.wide_min_drop_m
}

/// Gives true if (x, z) is on the sheet of a fall: within its half width
/// plus `margin_m` of its path.
fn inside_sheet(f: &Waterfall, x: f32, z: f32, margin_m: f32) -> bool {
    let mut run = 0.0;
    for w in f.path.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (dx, dz) = (b[0] - a[0], b[2] - a[2]);
        let len2 = dx * dx + dz * dz;
        if len2 < 1e-6 {
            continue;
        }
        let len = len2.sqrt();
        let u = (((x - a[0]) * dx + (z - a[2]) * dz) / len2).clamp(0.0, 1.0);
        let (px, pz) = (a[0] + dx * u, a[2] + dz * u);
        let half = f.width_at(run + len * u) * 0.5 + margin_m;
        if (x - px).powi(2) + (z - pz).powi(2) <= half * half {
            return true;
        }
        run += len;
    }
    false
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
    // The width of the fall at its foot.
    let foot_w = f.widths[f.widths.len() - 1];
    // The foam: round patches on the pool, a little over the water, one
    // for each 30 m of the foot. Each is about as wide as its part of the
    // river, so it does not lie over the banks (S-248).
    let patches = ((foot_w / 30.0).ceil() as usize).clamp(1, 6);
    let part = foot_w / patches as f32;
    let half = (part * 0.5 + f.height_m * 0.02).clamp(0.6, 28.0);
    for k in 0..patches {
        let across = ((k as f32 + 0.5) / patches as f32 - 0.5) * foot_w;
        let centre = [
            bottom[0] + side[0] * across + dir[0] * half * 0.35,
            bottom[1] + 0.04,
            bottom[2] + side[1] * across + dir[1] * half * 0.35,
        ];
        t.effects
            .flat_quad(centre, tint, half, KIND_FOAM + glow, rand(n, k as u32, 1));
        // A wider, thinner ring of foam that drifts down the pool.
        let ring = [
            bottom[0] + side[0] * across + dir[0] * half * 0.9,
            bottom[1] + 0.03,
            bottom[2] + side[1] * across + dir[1] * half * 0.9,
        ];
        t.effects.flat_quad(
            ring,
            tint,
            (half * 1.6).min(32.0),
            KIND_FOAM + glow,
            rand(n, k as u32, 8),
        );
    }

    // The splash: small cards at the foot that jump and fall.
    let splash = splash_count(f, p);
    let splash_size = (0.15 + f.height_m * 0.006).clamp(0.15, 0.4);
    for i in 0..splash {
        let across = (rand(n, i as u32, 2) - 0.5) * foot_w * 0.9;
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
    let mist_size = (3.0 + f.height_m * 0.18 + foot_w * 0.03).clamp(3.0, 14.0);
    for i in 0..mist {
        let across = ((i as f32 + 0.5) / mist as f32 - 0.5) * foot_w * 0.8;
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

    // A wide fall throws up a wall of spray across its foot: a card every
    // 6 m of the foot, rising to a fifth of its height (2026-12-20).
    if is_wide(f, p) {
        let cards = ((foot_w / 6.0).ceil() as usize).clamp(3, p.spray_max);
        let size = (5.0 + f.height_m * 0.12).clamp(5.0, 14.0);
        for i in 0..cards {
            let across = ((i as f32 + rand(n, 200 + i as u32, 10)) / cards as f32 - 0.5) * foot_w;
            let up = size * 0.5 + rand(n, 200 + i as u32, 11) * f.height_m * 0.2;
            let pos = [
                bottom[0] + side[0] * across + dir[0] * 1.5,
                bottom[1] + up,
                bottom[2] + side[1] * across + dir[1] * 1.5,
            ];
            t.effects.quad(
                pos,
                tint,
                size * (0.8 + 0.4 * rand(n, 200 + i as u32, 12)),
                KIND_MIST + glow,
                rand(n, 200 + i as u32, 13),
            );
        }
        t.mist += cards;
    }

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
        add_curtain(&mut t, f, &zone.water.falls, &zone.heights, &p);
        let columns = inner_columns(f.width_m, &p) + 2;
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
            assert!(s <= p.splash_max && (m == 0 || (3..=p.mist_max).contains(&m)));
            if f.thick {
                assert_eq!(m, 0);
            }
            if matches!(f.feature, FallFeature::Tall | FallFeature::Wide) {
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

#[cfg(test)]
mod dump {
    use super::*;
    use bf_worldgen::highlands::{generate, HighlandsParams};

    /// Prints the curtain of one fall: `BF_DUMP=seed,fall`.
    #[test]
    #[ignore]
    fn dump_curtain() {
        let spec = std::env::var("BF_DUMP").unwrap_or("1,45".into());
        let v: Vec<u32> = spec.split(',').map(|s| s.parse().unwrap()).collect();
        let zone = generate(v[0], 2048, 1.0, &HighlandsParams::default());
        let f = &zone.water.falls[v[1] as usize];
        println!(
            "fall {} h {:.1} len {:.1} widths {:?}",
            f.number, f.height_m, f.length_m, f.widths
        );
        println!(
            "colour {:?} thick {} glow {} dir {:?} feature {:?}",
            f.colour, f.thick, f.glow, f.dir, f.feature
        );
        for (k, p) in f.path.iter().enumerate() {
            println!("  path {k}: {:.1} {:.2} {:.1}", p[0], p[1], p[2]);
        }
        let p = FallParams::default();
        let mut t = TileFalls::default();
        add_curtain(&mut t, f, &zone.water.falls, &zone.heights, &p);
        let columns = inner_columns(f.width_m, &p) + 2;
        let front = t.curtain.positions.len() / 2;
        for r in 0..front / columns {
            let row: Vec<String> = (0..columns)
                .map(|c| {
                    let q = t.curtain.positions[r * columns + c];
                    let g = zone.heights.sample_world(q[0], q[2]);
                    if std::env::var("BF_GROUND").is_ok() {
                        format!("{g:+.1}")
                    } else {
                        format!("{:+.1}", q[1] - g)
                    }
                })
                .collect();
            let q = t.curtain.positions[r * columns + columns / 2];
            let (a, b) = (
                t.curtain.positions[r * columns],
                t.curtain.positions[r * columns + columns - 1],
            );
            println!(
                "d {:5.1} y {:6.1} w {:5.1} | {}",
                t.curtain.uvs[r * columns][1],
                q[1],
                (a[0] - b[0]).hypot(a[2] - b[2]),
                row.join(" ")
            );
        }
    }
}
