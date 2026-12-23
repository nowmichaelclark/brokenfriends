//! Overhead world maps for planning (2026-12-20). No Godot is necessary.
//!
//! Run: `cargo run --release -p bf-worldgen --example world_map -- --seeds 1,7,42 --out maps`
//! (or `tools/world-map.sh`, which also adds the labels and a contact sheet).
//!
//! The tool makes each zone as the game makes it (`fingerprint::game_zone`:
//! size 2048, spacing 1, all defaults, caves on) and only reads it. It
//! changes nothing in the generator.
//!
//! Options:
//! - `--seeds A,B,C` or `--seed N` (repeat it): the seeds. Default 1.
//! - `--px M`: metres for each pixel (default 2, so 1024 pixels).
//! - `--out DIR`: the output folder (default `world-maps`).
//! - `--seeded`: the seeded zones (the recipe, `plan/variety.md`).
//!
//! For each seed it writes three files. The images have no text; the
//! script `tools/world_map_sheet.py` adds the symbols, the legend and the
//! scale from the JSON file.
//! - `seed_N_map_base.png`: the ground from above. The colour is the
//!   height (low olive, high pale grey) with a shadow from the north-west,
//!   contour lines (about 40 thin lines over the relief, each fifth one
//!   darker; `contours_m` in the JSON), the water (lakes deep
//!   blue, ponds light blue, rivers mid blue), dry lake beds pale, the
//!   cave footprints as a purple tint and the mouth holes black.
//! - `seed_N_cave_depth_base.png`: the caves from above. The ground is
//!   grey. Cave air is coloured by the depth of its roof below the
//!   ground: yellow near the ground, red, purple, then dark blue at
//!   `DEPTH_MAX_M` (250 m) or more. A tall air column is a bit paler.
//! - `seed_N_features.json`: the numbers and the places of the parts:
//!   water bodies, river heads (where a river starts), rapids, falls,
//!   cave systems, mouths (wet or dry), water hooks of the caves, drop
//!   holes, rock forms in the caves, obstacles, large rocks, the start
//!   point and the safe circle.
//!
//! The image pixel (i, j) is the world point x = (i + 0.5) * px - half,
//! z = (j + 0.5) * px - half. +X is to the right and +Z is down.

use bf_worldgen::caves::{Caves, MouthKind, RockKind};
use bf_worldgen::fingerprint::{game_zone, GameZone};
use bf_worldgen::highlands::Zone;
use bf_worldgen::recipe::{zone_seed, Dial, Dials, Draw};
use bf_worldgen::scatter::{chunk_instances, exclusions, Class, ScatterParams};
use bf_worldgen::smoke::SmokeParams;
use bf_worldgen::water::WaterKind;
use rayon::prelude::*;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// The height colours, from low to high.
const RAMP: [[f32; 3]; 6] = [
    [0.36, 0.42, 0.26],
    [0.52, 0.56, 0.34],
    [0.74, 0.69, 0.46],
    [0.72, 0.56, 0.40],
    [0.60, 0.50, 0.46],
    [0.92, 0.91, 0.89],
];
const LAKE: [f32; 3] = [0.13, 0.36, 0.78];
const POND: [f32; 3] = [0.38, 0.66, 0.94];
const RIVER: [f32; 3] = [0.16, 0.52, 0.90];
const DRY_LAKE: [f32; 3] = [0.88, 0.84, 0.74];
const CAVE_TINT: [f32; 3] = [0.62, 0.20, 0.78];
/// The cave depth colours, from near the ground to deep.
const DEPTH_RAMP: [[f32; 3]; 6] = [
    [1.00, 0.95, 0.45],
    [0.99, 0.66, 0.20],
    [0.90, 0.33, 0.22],
    [0.72, 0.15, 0.48],
    [0.38, 0.12, 0.58],
    [0.10, 0.10, 0.36],
];
/// The cave depth of the last colour of `DEPTH_RAMP`, in metres.
pub const DEPTH_MAX_M: f32 = 250.0;
/// A rock prop at least this wide counts as a large rock.
const LARGE_ROCK_M: f32 = 2.5;

fn lerp(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

fn ramp(colours: &[[f32; 3]], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0) * (colours.len() - 1) as f32;
    let i = (t.floor() as usize).min(colours.len() - 2);
    lerp(colours[i], colours[i + 1], t - i as f32)
}

fn put(pixels: &mut [u8], i: usize, c: [f32; 3]) {
    for k in 0..3 {
        pixels[i * 3 + k] = (c[k].clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
    }
}

/// The cave air in one column: the top and the bottom of the air below
/// the ground, in metres of height.
#[derive(Clone, Copy)]
struct Column {
    top: f32,
    bottom: f32,
}

struct Ctx<'a> {
    g: &'a GameZone,
    px: f32,
    n: usize,
    half: f32,
}

impl Ctx<'_> {
    fn zone(&self) -> &Zone {
        &self.g.zone
    }
    fn caves(&self) -> &Caves {
        &self.g.caves
    }
    fn world(&self, i: usize) -> f32 {
        (i as f32 + 0.5) * self.px - self.half
    }
    fn sample(&self, w: f32) -> usize {
        let size = self.zone().heights.size;
        let s = w / self.zone().heights.spacing + size as f32 * 0.5;
        (s.max(0.0) as usize).min(size - 1)
    }
}

fn main() {
    let mut seeds: Vec<u32> = Vec::new();
    let mut px = 2.0f32;
    let mut out = PathBuf::from("world-maps");
    let mut seeded = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = || args.next().unwrap_or_else(|| panic!("{arg} needs a value"));
        match arg.as_str() {
            "--seeds" => seeds.extend(
                value()
                    .split(',')
                    .map(|s| s.trim().parse::<u32>().expect("a seed is a number")),
            ),
            "--seed" => seeds.push(value().parse().expect("a seed is a number")),
            "--px" => px = value().parse().expect("--px is a number"),
            "--out" => out = PathBuf::from(value()),
            "--seeded" => seeded = true,
            other => panic!("unknown option {other}"),
        }
    }
    if seeds.is_empty() {
        seeds.push(1);
    }
    std::fs::create_dir_all(&out).expect("could not make the output folder");
    for seed in seeds {
        let start = Instant::now();
        let g = if seeded {
            let base = bf_worldgen::recipe::Base::default();
            let recipe = bf_worldgen::recipe::ZoneRecipe::seeded(seed, 0, 0, &base);
            println!("{}", recipe.describe());
            bf_worldgen::fingerprint::game_zone_of(&recipe)
        } else {
            game_zone(seed)
        };
        let made = start.elapsed().as_secs_f32();
        let world = g.zone.heights.world_size();
        let n = (world / px).round() as usize;
        let ctx = Ctx {
            g: &g,
            px,
            n,
            half: world * 0.5,
        };
        let columns = cave_columns(&ctx);
        write_base(
            &ctx,
            &columns,
            &out.join(format!("seed_{seed}_map_base.png")),
        );
        write_depth(
            &ctx,
            &columns,
            &out.join(format!("seed_{seed}_cave_depth_base.png")),
        );
        let json = features(&ctx, &columns);
        std::fs::write(out.join(format!("seed_{seed}_features.json")), json)
            .expect("could not write the JSON file");
        println!(
            "seed {seed}: zone {made:.1} s, maps {:.1} s",
            start.elapsed().as_secs_f32() - made
        );
    }
    println!("The maps are in {}", out.display());
}

/// Finds the cave air under each pixel. It walks down each column from
/// the ground to the lowest cave air, 1 m at a time.
fn cave_columns(ctx: &Ctx) -> Vec<Option<Column>> {
    let caves = ctx.caves();
    let ground = &ctx.zone().heights;
    // The boxes of the systems on the ground plane, with a margin for
    // the wall bumps.
    let boxes: Vec<([f32; 4], f32, f32)> = caves
        .systems
        .iter()
        .map(|s| {
            let mut b = [f32::MAX, f32::MAX, f32::MIN, f32::MIN];
            for node in &s.nodes {
                let r = node.radius_m + 8.0;
                b[0] = b[0].min(node.pos[0] - r);
                b[1] = b[1].min(node.pos[2] - r);
                b[2] = b[2].max(node.pos[0] + r);
                b[3] = b[3].max(node.pos[2] + r);
            }
            for e in &s.edges {
                for (p, r) in e.path.iter().zip(&e.radii) {
                    b[0] = b[0].min(p[0] - r - 8.0);
                    b[1] = b[1].min(p[2] - r - 8.0);
                    b[2] = b[2].max(p[0] + r + 8.0);
                    b[3] = b[3].max(p[2] + r + 8.0);
                }
            }
            (b, s.lowest_y - 4.0, s.highest_y + 4.0)
        })
        .collect();
    let n = ctx.n;
    (0..n * n)
        .into_par_iter()
        .map(|k| {
            let (x, z) = (ctx.world(k % n), ctx.world(k / n));
            let h = ground.sample_world(x, z);
            let mut low = f32::MAX;
            let mut high = f32::MIN;
            for (b, lo, hi) in &boxes {
                if x >= b[0] && x <= b[2] && z >= b[1] && z <= b[3] {
                    low = low.min(*lo);
                    high = high.max(*hi);
                }
            }
            if low == f32::MAX {
                return None;
            }
            let mut y = (h - 0.5).min(high);
            let mut top: Option<f32> = None;
            let mut bottom = y;
            while y >= low {
                if caves.cave_value([x, y, z]) < 0.0 {
                    top.get_or_insert(y);
                    bottom = y;
                }
                y -= 1.0;
            }
            top.map(|t| Column { top: t, bottom })
        })
        .collect()
}

/// The height colour with the shadow and the contour lines, at a pixel.
fn ground_colour(ctx: &Ctx, i: usize, j: usize, lo: f32, hi: f32) -> [f32; 3] {
    let zone = ctx.zone();
    let (x, z) = (ctx.world(i), ctx.world(j));
    let (sx, sz) = (ctx.sample(x), ctx.sample(z));
    let h = zone.heights.get(sx as isize, sz as isize);
    let mut c = ramp(&RAMP, (h - lo) / (hi - lo).max(1.0));
    // The shadow: light from the north-west and above.
    let (dx, dz) = zone.slope(sx, sz);
    let len = (dx * dx + 1.0 + dz * dz).sqrt();
    let normal = [-dx / len, 1.0 / len, -dz / len];
    let sun = [-0.5f32, 0.7, -0.5];
    let sl = (sun[0] * sun[0] + sun[1] * sun[1] + sun[2] * sun[2]).sqrt();
    let lit = (normal[0] * sun[0] + normal[1] * sun[1] + normal[2] * sun[2]) / sl;
    let shade = 0.55 + 0.6 * lit.max(0.0);
    c = [c[0] * shade, c[1] * shade, c[2] * shade];
    // Contour lines: a pixel is on a line if the 10 m band changes to the
    // pixel on the right or below.
    let step = ctx.px / zone.heights.spacing;
    let (minor, major) = contour_step(hi - lo);
    let band = |h: f32, m: f32| (h / m).floor() as i32;
    let hr = zone.heights.get((sx as f32 + step) as isize, sz as isize);
    let hd = zone.heights.get(sx as isize, (sz as f32 + step) as isize);
    if band(h, major) != band(hr, major) || band(h, major) != band(hd, major) {
        c = [c[0] * 0.45, c[1] * 0.45, c[2] * 0.45];
    } else if band(h, minor) != band(hr, minor) || band(h, minor) != band(hd, minor) {
        c = [c[0] * 0.75, c[1] * 0.75, c[2] * 0.75];
    }
    c
}

/// The contour steps (thin, thick) in metres for a relief: about 40
/// thin lines from the lowest to the highest point.
pub fn contour_step(relief_m: f32) -> (f32, f32) {
    let minor = [5.0, 10.0, 20.0, 25.0, 50.0]
        .into_iter()
        .find(|m| relief_m / m <= 40.0)
        .unwrap_or(50.0);
    (minor, minor * 5.0)
}

/// The water body at a pixel: the first wet sample of the pixel.
fn water_at(ctx: &Ctx, i: usize, j: usize) -> Option<WaterKind> {
    let w = &ctx.zone().water;
    if w.owner.is_empty() {
        return None;
    }
    let (x0, z0) = (
        ctx.sample(ctx.world(i) - ctx.px * 0.5),
        ctx.sample(ctx.world(j) - ctx.px * 0.5),
    );
    let span = (ctx.px / w.spacing).ceil().max(1.0) as usize;
    for z in z0..(z0 + span).min(w.size) {
        for x in x0..(x0 + span).min(w.size) {
            let o = w.owner[z * w.size + x];
            if o != 0 {
                return Some(w.bodies[o as usize - 1].kind);
            }
        }
    }
    None
}

fn write_base(ctx: &Ctx, columns: &[Option<Column>], path: &Path) {
    let n = ctx.n;
    let zone = ctx.zone();
    let (lo, hi) = zone.heights.min_max();
    let holes = ctx.caves().hole_mask(&zone.heights, 0);
    let mut pixels = vec![0u8; n * n * 3];
    pixels
        .par_chunks_mut(n * 3)
        .enumerate()
        .for_each(|(j, row)| {
            for i in 0..n {
                let (sx, sz) = (ctx.sample(ctx.world(i)), ctx.sample(ctx.world(j)));
                let s = sz * zone.heights.size + sx;
                let mut c = ground_colour(ctx, i, j, lo, hi);
                if zone.lakebed[s] > 128 {
                    c = lerp(c, DRY_LAKE, 0.45);
                }
                let cave = columns[j * n + i].is_some();
                if cave {
                    c = lerp(c, CAVE_TINT, 0.38);
                    // A thin outline where the cave footprint ends.
                    let edge = [(1i32, 0i32), (-1, 0), (0, 1), (0, -1)]
                        .iter()
                        .any(|(di, dj)| {
                            let (a, b) = (i as i32 + di, j as i32 + dj);
                            a >= 0
                                && b >= 0
                                && (a as usize) < n
                                && (b as usize) < n
                                && columns[b as usize * n + a as usize].is_none()
                        });
                    if edge {
                        c = lerp(c, CAVE_TINT, 0.8);
                    }
                }
                if let Some(kind) = water_at(ctx, i, j) {
                    c = match kind {
                        WaterKind::Lake => LAKE,
                        WaterKind::Pond => POND,
                        WaterKind::River => RIVER,
                    };
                }
                if holes[s] == 2 {
                    c = [0.03, 0.02, 0.03];
                }
                put(row, i, c);
            }
        });
    image::save_buffer(path, &pixels, n as u32, n as u32, image::ColorType::Rgb8)
        .expect("could not write the map");
}

fn write_depth(ctx: &Ctx, columns: &[Option<Column>], path: &Path) {
    let n = ctx.n;
    let zone = ctx.zone();
    let (lo, hi) = zone.heights.min_max();
    let mut pixels = vec![0u8; n * n * 3];
    pixels
        .par_chunks_mut(n * 3)
        .enumerate()
        .for_each(|(j, row)| {
            for i in 0..n {
                let g = ground_colour(ctx, i, j, lo, hi);
                let grey = (g[0] * 0.3 + g[1] * 0.5 + g[2] * 0.2) * 0.55 + 0.35;
                let mut c = [grey, grey, grey];
                if water_at(ctx, i, j).is_some() {
                    c = lerp(c, [0.45, 0.62, 0.85], 0.7);
                }
                if let Some(col) = columns[j * n + i] {
                    let h = zone.heights.sample_world(ctx.world(i), ctx.world(j));
                    let depth = (h - col.top).max(0.0);
                    c = ramp(&DEPTH_RAMP, depth / DEPTH_MAX_M);
                    // Thick air (a tall chamber) is brighter.
                    let tall = ((col.top - col.bottom) / 40.0).clamp(0.0, 1.0);
                    c = lerp(c, [1.0, 1.0, 1.0], tall * 0.18);
                }
                put(row, i, c);
            }
        });
    image::save_buffer(path, &pixels, n as u32, n as u32, image::ColorType::Rgb8)
        .expect("could not write the cave depth map");
}

fn num(v: f32) -> String {
    if v.is_finite() {
        format!("{v:.1}")
    } else {
        "null".into()
    }
}

/// The distance from a point to the nearest wet sample, up to `reach` m.
fn water_distance(ctx: &Ctx, x: f32, z: f32, reach: f32) -> f32 {
    let w = &ctx.zone().water;
    if w.owner.is_empty() {
        return f32::INFINITY;
    }
    let r = (reach / w.spacing) as isize;
    let (cx, cz) = (ctx.sample(x) as isize, ctx.sample(z) as isize);
    let mut best = f32::INFINITY;
    for dz in -r..=r {
        for dx in -r..=r {
            let (sx, sz) = (cx + dx, cz + dz);
            if sx < 0 || sz < 0 || sx >= w.size as isize || sz >= w.size as isize {
                continue;
            }
            if w.owner[sz as usize * w.size + sx as usize] != 0 {
                best = best.min(((dx * dx + dz * dz) as f32).sqrt() * w.spacing);
            }
        }
    }
    best
}

fn features(ctx: &Ctx, columns: &[Option<Column>]) -> String {
    let zone = ctx.zone();
    let caves = ctx.caves();
    let w = &zone.water;
    let seed = zone.seed;
    let (lo, hi) = zone.heights.min_max();
    let size = zone.heights.size;
    let mut j = String::new();
    let _ = write!(
        j,
        "{{\n\"seed\": {seed},\n\"px_m\": {},\n\"pixels\": {},\n\"world_m\": {},\n",
        ctx.px,
        ctx.n,
        zone.heights.world_size()
    );
    // The seeded recipe dials. The knob tables are empty for now, so they
    // do not change the zone; they show what the seed would ask for.
    let draw = Draw::new(zone_seed(seed, 0), 0);
    let dials = Dials::seeded(0, &draw);
    j += "\"dials\": {";
    for (k, d) in Dial::ALL.iter().enumerate() {
        let _ = write!(
            j,
            "{}\"{:?}\": {:.2}",
            if k > 0 { ", " } else { "" },
            d,
            dials.get(*d)
        );
    }
    j += "},\n\"heroes\": [";
    let heroes: Vec<String> = dials
        .heroes
        .iter()
        .flatten()
        .map(|d| format!("\"{d:?}\""))
        .collect();
    j += &heroes.join(", ");
    j += "],\n";

    // The ground.
    let mut walk = 0usize;
    let mut climb = 0usize;
    for z in (0..size).step_by(2) {
        for x in (0..size).step_by(2) {
            let (sx, sz) = zone.slope(x, z);
            let s = (sx * sx + sz * sz).sqrt();
            if s < 0.7 {
                walk += 1;
            } else if s > 1.19 {
                climb += 1;
            }
        }
    }
    let quarter = (size / 2) * (size / 2);
    let dry_lake = zone.lakebed.iter().filter(|&&v| v > 128).count();
    let dry_river = zone.riverbed.iter().filter(|&&v| v > 128).count();
    let (sx, sz) = zone.start_point();
    let _ = write!(
        j,
        "\"ground\": {{\"low_m\": {}, \"high_m\": {}, \"walk_pct\": {:.1}, \"climb_pct\": {:.1}, \
         \"dry_lake_bed_pct\": {:.2}, \"dry_riverbed_pct\": {:.2}}},\n\
         \"start\": [{}, {}],\n\"safe_radius_m\": {},\n\"reach_radius_m\": {},\n",
        num(lo),
        num(hi),
        walk as f32 / quarter as f32 * 100.0,
        climb as f32 / quarter as f32 * 100.0,
        dry_lake as f32 / (size * size) as f32 * 100.0,
        dry_river as f32 / (size * size) as f32 * 100.0,
        num(sx),
        num(sz),
        num(caves.safe_radius_m),
        num(caves.reach_radius_m)
    );
    // The smoke front at the start (time 0), as the game draws it.
    let half = zone.heights.world_size() * 0.5;
    let edge = bf_worldgen::smoke::SmokeEdge::new(seed as i64, half, SmokeParams::default());
    let front: Vec<String> = (0..128)
        .map(|k| {
            let a = k as f32 / 128.0 * std::f32::consts::TAU;
            let r = edge.sample(a, 0.0).front_m;
            format!("[{}, {}]", num(r * a.cos()), num(r * a.sin()))
        })
        .collect();
    let _ = writeln!(j, "\"smoke_front\": [{}],", front.join(", "));

    let (minor, major) = contour_step(hi - lo);
    let _ = writeln!(
        j,
        "\"contours_m\": [{minor}, {major}],\n\"depth_max_m\": {DEPTH_MAX_M},"
    );
    // The water bodies.
    let half = size as f32 * 0.5;
    let world = |s: (u32, u32)| {
        (
            (s.0 as f32 - half) * zone.heights.spacing,
            (s.1 as f32 - half) * zone.heights.spacing,
        )
    };
    j += "\"bodies\": [\n";
    let mut first = true;
    for b in &w.bodies {
        let (dx, dz) = world(b.deepest_sample);
        let (mx, mz) = world(b.min);
        let (xx, xz) = world(b.max);
        let _ = write!(
            j,
            "{}  {{\"number\": {}, \"kind\": \"{}\", \"look\": \"{}\", \"glow\": {}, \"colour\": [{:.2}, {:.2}, {:.2}], \
             \"level\": {}, \"area_m2\": {:.0}, \"max_depth_m\": {}, \"flow_mps\": {}, \"deepest\": [{}, {}], \
             \"box\": [{}, {}, {}, {}]}}",
            if first { "" } else { ",\n" },
            b.number,
            b.kind.name(),
            b.look.name(),
            b.look.glows(),
            b.deep_colour[0],
            b.deep_colour[1],
            b.deep_colour[2],
            num(b.level),
            b.area_m2,
            num(b.max_depth_m),
            num(b.flow_mps),
            num(dx),
            num(dz),
            num(mx),
            num(mz),
            num(xx),
            num(xz)
        );
        first = false;
    }
    j += "\n],\n";

    // River heads: cells that no other cell flows into.
    let mut fed = vec![false; w.river_cells.len()];
    for c in &w.river_cells {
        if (c.next as usize) < fed.len() {
            fed[c.next as usize] = true;
        }
    }
    j += "\"river_heads\": [";
    let heads: Vec<String> = w
        .river_cells
        .iter()
        .zip(&fed)
        .filter(|(_, f)| !**f)
        .map(|(c, _)| {
            let (x, z) = (c.at[0], c.at[1]);
            format!("[{}, {}, {}, {}]", num(x), num(z), num(c.level), c.body)
        })
        .collect();
    j += &heads.join(", ");
    j += "],\n";
    // River mouths: where a river ends.
    j += "\"river_mouths\": [";
    let mouths: Vec<String> = w
        .river_cells
        .iter()
        .filter(|c| c.next == u32::MAX)
        .map(|c| {
            let (x, z) = (c.at[0], c.at[1]);
            format!("[{}, {}, {}, {}]", num(x), num(z), num(c.level), c.body)
        })
        .collect();
    j += &mouths.join(", ");
    j += "],\n";
    j += "\"rapids\": [";
    let rapids: Vec<String> = w
        .river_steps
        .iter()
        .filter(|s| !s.fall)
        .map(|s| {
            let (x, z) = {
                let c = &w.river_cells[s.from as usize];
                (c.at[0], c.at[1])
            };
            format!("[{}, {}, {}]", num(x), num(z), num(s.drop_m))
        })
        .collect();
    j += &rapids.join(", ");
    j += "],\n";
    j += "\"river_length_m\": ";
    let river_len: f32 = w
        .river_cells
        .iter()
        .filter(|c| (c.next as usize) < w.river_cells.len())
        .map(|c| {
            let (ax, az) = (c.at[0], c.at[1]);
            let (bx, bz) = {
                let n = &w.river_cells[c.next as usize];
                (n.at[0], n.at[1])
            };
            (bx - ax).hypot(bz - az)
        })
        .sum();
    j += &format!("{river_len:.0},\n");

    // The falls.
    j += "\"falls\": [\n";
    let mut first = true;
    for f in &w.falls {
        let (t, b) = (f.top(), f.bottom());
        let _ = write!(
            j,
            "{}  {{\"number\": {}, \"feature\": \"{}\", \"top\": [{}, {}, {}], \"bottom\": [{}, {}, {}], \
             \"height_m\": {}, \"width_m\": {}, \"thick\": {}, \"glow\": {}, \"colour\": [{:.2}, {:.2}, {:.2}], \"body\": {}}}",
            if first { "" } else { ",\n" },
            f.number,
            f.feature.name(),
            num(t[0]),
            num(t[1]),
            num(t[2]),
            num(b[0]),
            num(b[1]),
            num(b[2]),
            num(f.height_m),
            num(f.width_m),
            f.thick,
            f.glow,
            f.colour[0],
            f.colour[1],
            f.colour[2],
            f.body
        );
        first = false;
    }
    j += "\n],\n";

    // The caves.
    j += "\"cave_systems\": [\n";
    let mut first = true;
    for s in &caves.systems {
        let widest = s
            .chambers()
            .map(|i| s.nodes[i].radius_m * 2.0)
            .fold(0.0, f32::max);
        let mut rocks = [0usize; 8];
        for r in &s.rocks {
            rocks[r.kind as usize] += 1;
        }
        let cavern = s.cavern.map(|i| {
            let node = &s.nodes[i];
            format!(
                "[{}, {}, {}, {}]",
                num(node.pos[0]),
                num(node.pos[2]),
                num(node.floor_y),
                num(node.radius_m)
            )
        });
        let chambers: Vec<String> = s
            .chambers()
            .map(|i| {
                let node = &s.nodes[i];
                let h = zone.heights.sample_world(node.pos[0], node.pos[2]);
                format!(
                    "[{}, {}, {}, {}, {}]",
                    num(node.pos[0]),
                    num(node.pos[2]),
                    num(node.floor_y),
                    num(node.radius_m),
                    num(h - node.floor_y)
                )
            })
            .collect();
        let _ = write!(
            j,
            "{}  {{\"index\": {}, \"chambers\": {}, \"mouths\": {}, \"widest_m\": {}, \"lowest_y\": {}, \
             \"highest_y\": {}, \"depth_m\": {}, \"cavern\": {}, \"voids\": {}, \
             \"rocks\": {{\"column\": {}, \"stalagmite\": {}, \"stalactite\": {}, \"arch\": {}, \"boulder\": {}, \
             \"mesa\": {}, \"bridge\": {}, \"ledge\": {}}}, \"chamber_list\": [{}]}}",
            if first { "" } else { ",\n" },
            s.index,
            s.chambers().count(),
            s.mouths.len(),
            num(widest),
            num(s.lowest_y),
            num(s.highest_y),
            num(s.highest_mouth_y() - s.lowest_y),
            cavern.unwrap_or_else(|| "null".into()),
            s.voids.len(),
            rocks[RockKind::Column as usize],
            rocks[RockKind::Stalagmite as usize],
            rocks[RockKind::Stalactite as usize],
            rocks[RockKind::Arch as usize],
            rocks[RockKind::Boulder as usize],
            rocks[RockKind::Mesa as usize],
            rocks[RockKind::Bridge as usize],
            rocks[RockKind::Ledge as usize],
            chambers.join(", ")
        );
        first = false;
    }
    j += "\n],\n";
    j += "\"mouths\": [\n";
    let mut first = true;
    for s in &caves.systems {
        for (k, m) in s.mouths.iter().enumerate() {
            let near = water_distance(ctx, m.pos[0], m.pos[2], 40.0);
            let wet = near <= m.radius_m + 6.0;
            let kind = match m.kind {
                MouthKind::Hillside => "hillside",
                MouthKind::Sinkhole => "sinkhole",
                MouthKind::CrumblingFloor => "crumbling",
            };
            let _ = write!(
                j,
                "{}  {{\"system\": {}, \"kind\": \"{}\", \"drop\": {}, \"pos\": [{}, {}, {}], \"radius_m\": {}, \
                 \"facing\": [{:.2}, {:.2}], \"water_m\": {}, \"wet\": {}}}",
                if first { "" } else { ",\n" },
                s.index,
                kind,
                s.drop == Some(k),
                num(m.pos[0]),
                num(m.pos[1]),
                num(m.pos[2]),
                num(m.radius_m),
                m.facing[0],
                m.facing[1],
                num(near),
                wet
            );
            first = false;
        }
    }
    j += "\n],\n";
    j += "\"hooks\": [";
    let hooks: Vec<String> = caves
        .hooks
        .iter()
        .map(|h| {
            format!(
                "{{\"kind\": \"{:?}\", \"system\": {}, \"top\": [{}, {}, {}], \"drop_m\": {}, \"width_m\": {}}}",
                h.kind,
                h.system,
                num(h.top[0]),
                num(h.top[1]),
                num(h.top[2]),
                num(h.drop_m()),
                num(h.width_m)
            )
        })
        .collect();
    j += &hooks.join(",\n  ");
    j += "],\n";
    // Cave footprint numbers.
    let cave_px = columns.iter().filter(|c| c.is_some()).count();
    let mut deepest_roof = 0.0f32;
    let mut shallow = 0usize;
    for (k, c) in columns.iter().enumerate() {
        if let Some(c) = c {
            let h = zone
                .heights
                .sample_world(ctx.world(k % ctx.n), ctx.world(k / ctx.n));
            let d = h - c.top;
            deepest_roof = deepest_roof.max(d);
            if d < 8.0 {
                shallow += 1;
            }
        }
    }
    let _ = writeln!(
        j,
        "\"cave_footprint\": {{\"area_m2\": {:.0}, \"pct\": {:.2}, \"roof_under_8m_m2\": {:.0}, \"deepest_roof_m\": {}}},",
        cave_px as f32 * ctx.px * ctx.px,
        cave_px as f32 / (ctx.n * ctx.n) as f32 * 100.0,
        shallow as f32 * ctx.px * ctx.px,
        num(deepest_roof)
    );

    // The obstacles.
    j += "\"obstacles\": [";
    let obs: Vec<String> = ctx
        .g
        .obstacles
        .iter()
        .map(|o| {
            format!(
                "[\"{}\", {}, {}]",
                o.kind.name(),
                num(o.pos[0]),
                num(o.pos[2])
            )
        })
        .collect();
    j += &obs.join(", ");
    j += "],\n";

    // The rock props: all of them are counted, the large ones are listed.
    let params = ScatterParams::default();
    let excl = exclusions(zone, &ctx.g.obstacles, &params);
    let chunk = params.chunk_m(Class::Rock);
    let k = (zone.heights.world_size() * 0.5 / chunk).ceil() as i32 + 1;
    let all: Vec<_> = (-k..=k)
        .into_par_iter()
        .flat_map_iter(|cz| {
            let excl = &excl;
            let params = &params;
            (-k..=k).flat_map(move |cx| chunk_instances(zone, params, excl, Class::Rock, cx, cz))
        })
        .collect();
    let large: Vec<String> = all
        .iter()
        .filter(|r| r.scale[0].max(r.scale[2]) >= LARGE_ROCK_M)
        .map(|r| {
            format!(
                "[{}, {}, {:.1}]",
                num(r.pos[0]),
                num(r.pos[2]),
                r.scale[0].max(r.scale[2])
            )
        })
        .collect();
    let _ = writeln!(
        j,
        "\"rock_props\": {{\"count\": {}, \"large_count\": {}, \"large\": [{}]}},",
        all.len(),
        large.len(),
        large.join(", ")
    );
    j += &format!(
        "\"chambers_total\": {},\n\"caverns\": {}\n}}\n",
        caves
            .systems
            .iter()
            .map(|s| s.chambers().count())
            .sum::<usize>(),
        caves.systems.iter().filter(|s| s.cavern.is_some()).count()
    );
    j
}
