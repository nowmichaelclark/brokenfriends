//! The places where water and rock made each other (`plan/bare-worlds.md`).
//!
//! The rain only fills what is low. Here the land asks for a place to play: it
//! finds a cliff or a free field that fits, cuts and builds the shape that a
//! river, a spring or the sinking ground makes there, and brings the water.
//! `highlands.rs` cuts the shapes before the drainage, so the falls, the lakes
//! and the rivers of the place are the usual ones, with all their rules.
//!
//! | Place | What made it | What the bear does |
//! |---|---|---|
//! | Stair | A river cut back into a scarp, pool by pool | Up beside the falls, or from pool to pool |
//! | Slot | The same in a crack: a man could touch both walls | Squeezes, swims, climbs, looks up |
//! | Sink | The river goes into the ground and comes out of a cliff | Down a winding ledge into the pit, swims through the hill |
//! | Head | Springs ate a round hall into a cliff | Swims the lake, stands behind the fall |
//! | Fan | A warm spring laid down lime: steps of pools | Climbs from pool to pool |
//! | Loop | A river bend that drowned, round a tall rock | Swims the ring under two bridges, climbs the rock |
//! | Bay | A drowned field of towers | Swims from stack to stack and through the arches |

use crate::detmath::{atan2, sin_cos, smoothstep};
use crate::drainage::Basin;
use crate::geology::{Carve, CarveKind, Geology, Rock};
use crate::heightmap::HeightMap;
use crate::noise::{gradient_noise, hash01};
use crate::water::Water;
use rayon::prelude::*;
use std::f32::consts::TAU;

/// The rise of the walls of a place, in metres for each metre.
const WALL: f32 = 4.0;
/// Two places are at least this far apart, from edge to edge, in metres.
const APART_M: f32 = 26.0;
/// The middle of a place is at most this far from the middle of the zone: past
/// it is the wall of smoke.
const OUT_M: f32 = 590.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum PlaceKind {
    Stair,
    Slot,
    Sink,
    Head,
    Fan,
    Loop,
    Bay,
}

impl PlaceKind {
    pub const ALL: [PlaceKind; 7] = [
        PlaceKind::Stair,
        PlaceKind::Slot,
        PlaceKind::Sink,
        PlaceKind::Head,
        PlaceKind::Fan,
        PlaceKind::Loop,
        PlaceKind::Bay,
    ];

    pub fn name(self) -> &'static str {
        match self {
            PlaceKind::Stair => "gorge of pools",
            PlaceKind::Slot => "slot with pools",
            PlaceKind::Sink => "river under the hill",
            PlaceKind::Head => "spring under a cliff",
            PlaceKind::Fan => "stair of lime pools",
            PlaceKind::Loop => "drowned river bend",
            PlaceKind::Bay => "bay of stacks",
        }
    }

    /// True for a place that needs a cliff.
    fn at_a_cliff(self) -> bool {
        !matches!(self, PlaceKind::Loop | PlaceKind::Bay)
    }

    /// How well a place fits the rock and the basics of the planet.
    fn fits(self, rock: Rock, g: &Geology) -> f32 {
        use Rock::*;
        let goes = matches!(rock, Limestone | Marble | Gypsum | Salt);
        let hard = matches!(rock, Sandstone | Basalt | Quartzite | Ironstone | Granite);
        let pick = |yes: bool, a: f32, b: f32| if yes { a } else { b };
        match self {
            PlaceKind::Stair => pick(hard, 1.5, 0.8),
            PlaceKind::Slot => pick(matches!(rock, Sandstone | Limestone | Salt | Ice), 1.4, 0.4),
            PlaceKind::Sink => pick(goes || rock == Ice, 1.6, 0.35),
            PlaceKind::Head => 0.9 + 0.4 * g.wet,
            PlaceKind::Fan => pick(goes, 1.2, 0.25),
            PlaceKind::Loop => 1.1,
            PlaceKind::Bay => 0.45 + 0.5 * g.wet,
        }
    }
}

/// How high the water of a place stands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Stand {
    /// The hollow is full and runs over.
    Full,
    /// The water stands at this height, and nothing runs out.
    At(f32),
}

/// One place.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub kind: PlaceKind,
    /// The middle, and how far it reaches.
    pub at: [f32; 2],
    pub reach_m: f32,
    /// The way up the cliff, or the long side of a field.
    pub up: [f32; 2],
    /// The height of the low ground and of the high ground.
    pub low: f32,
    pub high: f32,
    pub seed: u32,
    shape: Shape,
}

/// The parts that a place is made of.
#[derive(Clone, Debug, PartialEq)]
enum Shape {
    Steps(Steps),
    Hall(Hall),
    Fan { drop: f32, tread: f32, count: i32 },
    Ring(Ring),
    Bay { water: f32, rocks: Vec<Stack> },
}

/// A chain of pools down a line.
#[derive(Clone, Debug, PartialEq)]
struct Steps {
    line: Path,
    /// Where each pool starts along the line, its water and its half width.
    pools: Vec<(f32, f32, f32)>,
    /// Half of the width at a lip, and how wide the ledges are.
    lip_m: f32,
    ledge_m: f32,
    deep_m: f32,
    rise: f32,
}

/// A round hall in a cliff with a lake. A pit behind it has the same water.
#[derive(Clone, Debug, PartialEq)]
struct Hall {
    /// The middle of the hall, its radius and the height of its water.
    at: [f32; 2],
    r: f32,
    water: f32,
    /// The bed of the stream on top, down to the edge.
    brook: Path,
    /// The pit: its middle and radius.
    pit: Option<([f32; 2], f32)>,
}

#[derive(Clone, Debug, PartialEq)]
struct Ring {
    r: f32,
    long: f32,
    half: f32,
    water: f32,
    /// The directions of the two dams with a way through, and of the ramp.
    dams: [f32; 2],
    ramp: f32,
    rock: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Stack {
    at: [f32; 2],
    way: [f32; 2],
    half: [f32; 2],
    top: f32,
}

/// A line with a height at each point.
#[derive(Clone, Debug, Default, PartialEq)]
struct Path {
    p: Vec<[f32; 2]>,
    s: Vec<f32>,
    y: Vec<f32>,
}

impl Path {
    fn new(p: Vec<[f32; 2]>) -> Self {
        let mut s = vec![0.0; p.len()];
        for i in 1..p.len() {
            s[i] = s[i - 1] + (p[i][0] - p[i - 1][0]).hypot(p[i][1] - p[i - 1][1]);
        }
        let y = vec![0.0; p.len()];
        Self { p, s, y }
    }

    fn long_m(&self) -> f32 {
        self.s[self.s.len() - 1]
    }

    fn point(&self, s: f32) -> [f32; 2] {
        let k = self
            .s
            .partition_point(|v| *v <= s)
            .clamp(1, self.s.len() - 1);
        let t = ((s - self.s[k - 1]) / (self.s[k] - self.s[k - 1]).max(1e-3)).clamp(0.0, 1.0);
        let (a, b) = (self.p[k - 1], self.p[k]);
        [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t]
    }

    /// The distance to the line, the way along it, the height there, and the
    /// side (-1 or 1).
    fn near(&self, x: f32, z: f32) -> (f32, f32, f32, f32) {
        let mut best = (f32::MAX, 0.0, 0.0, 1.0);
        for i in 1..self.p.len() {
            let (a, b) = (self.p[i - 1], self.p[i]);
            let (dx, dz) = (b[0] - a[0], b[1] - a[1]);
            let t = ((x - a[0]) * dx + (z - a[1]) * dz) / (dx * dx + dz * dz).max(1e-6);
            let t = t.clamp(0.0, 1.0);
            let (ox, oz) = (x - a[0] - dx * t, z - a[1] - dz * t);
            let d = ox * ox + oz * oz;
            if d < best.0 {
                let side = if dx * oz - dz * ox < 0.0 { -1.0 } else { 1.0 };
                let s = self.s[i - 1] + (self.s[i] - self.s[i - 1]) * t;
                best = (d, s, self.y[i - 1] + (self.y[i] - self.y[i - 1]) * t, side);
            }
        }
        (best.0.sqrt(), best.1, best.2, best.3)
    }
}

/// All places of a zone, and what they ask of the water and of the caves.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Places {
    pub list: Vec<Place>,
    /// Springs: where, and how much land they drain, in square metres.
    pub springs: Vec<([f32; 2], f32)>,
    /// Hollows with a water of their own: a point of the deep part, how far
    /// from it the hollow may start, and the height of the water.
    pub stands: Vec<([f32; 2], f32, Stand)>,
    /// More points of the same water, behind a dam of rock.
    pub behind: Vec<[f32; 2]>,
    /// Ways through the rock that hold water up to this height.
    pub ways: Vec<(Carve, f32)>,
}

/// A foot of a cliff with a free field in front and high ground behind.
#[derive(Clone, Copy)]
struct Cliff {
    at: [f32; 2],
    up: [f32; 2],
    low: f32,
    high: f32,
}

fn add(a: [f32; 2], w: [f32; 2], s: f32) -> [f32; 2] {
    [a[0] + w[0] * s, a[1] + w[1] * s]
}

fn far(a: [f32; 2], b: [f32; 2]) -> f32 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// The smaller of two shapes, with a round seam of this many metres.
fn soft_min(a: f32, b: f32, k: f32) -> f32 {
    let t = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - 0.25 * k * t * t
}

/// Finds the cliffs of a map.
fn cliffs(h: &HeightMap, seed: u32) -> Vec<Cliff> {
    let room = OUT_M;
    (0..2600)
        .into_par_iter()
        .filter_map(|t| {
            let u = |k: i32| hash01(t, k, seed ^ 0xC11F);
            let at = [(2.0 * u(1) - 1.0) * room, (2.0 * u(2) - 1.0) * room];
            let y = |p: [f32; 2]| h.sample_world(p[0], p[1]);
            let low = y(at);
            if at[0].hypot(at[1]) > room {
                return None;
            }
            // Even ground at the foot.
            let even = (0..6).all(|k| {
                let (s, c) = sin_cos(k as f32 / 6.0 * TAU);
                (y(add(at, [c, s], 9.0)) - low).abs() < 7.0
            });
            if !even {
                return None;
            }
            let (mut up, mut best) = ([1.0, 0.0], 0.0);
            for k in 0..16 {
                let (s, c) = sin_cos((k as f32 + u(3)) / 16.0 * TAU);
                let rise = y(add(at, [c, s], 55.0)) - low;
                if rise > best {
                    (up, best) = ([c, s], rise);
                }
            }
            if best < 20.0 {
                return None;
            }
            // High ground behind, not a thin wall, and low ground in front.
            let behind = [65.0, 90.0, 118.0].map(|s| y(add(at, up, s)));
            let high = behind.into_iter().fold(f32::MAX, f32::min);
            let side = [-up[1], up[0]];
            let wide = [-34.0, 34.0].map(|s| y(add(add(at, up, 85.0), side, s)));
            let front = [25.0, 60.0].map(|s| y(add(at, up, -s)));
            let ok = high - low > 18.0
                && wide.into_iter().all(|v| v - low > 14.0)
                && front.into_iter().all(|v| v < low + 5.0);
            ok.then_some(Cliff { at, up, low, high })
        })
        .collect()
}

/// Finds free even fields of this radius: the middle, and the lowest and the
/// highest ground of the edge.
fn fields(h: &HeightMap, seed: u32, r: f32, uneven: f32) -> Vec<([f32; 2], f32, f32)> {
    let room = OUT_M - 0.3 * r;
    (0..700)
        .into_par_iter()
        .filter_map(|t| {
            let u = |k: i32| hash01(t, k, seed ^ 0xF1E1);
            let at = [(2.0 * u(1) - 1.0) * room, (2.0 * u(2) - 1.0) * room];
            if at[0].hypot(at[1]) > room {
                return None;
            }
            let (mut lo, mut hi) = (f32::MAX, f32::MIN);
            for k in 0..28 {
                let (s, c) = sin_cos(k as f32 / 28.0 * TAU);
                let far = if k % 2 == 0 { r } else { 0.72 * r };
                let y = h.sample_world(at[0] + c * far, at[1] + s * far);
                (lo, hi) = (lo.min(y), hi.max(y));
            }
            (hi - lo < uneven).then_some((at, lo, hi))
        })
        .collect()
}

/// How deep the water could stand at each place of a coarse grid.
struct Lakes {
    n: usize,
    cell: f32,
    deep: Vec<f32>,
}

impl Lakes {
    fn of(h: &HeightMap) -> Self {
        const CELL_M: f32 = 8.0;
        let n = (h.world_size() / CELL_M) as usize;
        let half = h.world_size() * 0.5;
        let at = |i: usize| (i as f32 + 0.5) * CELL_M - half;
        let low: Vec<f32> = (0..n * n)
            .map(|i| h.sample_world(at(i % n), at(i / n)))
            .collect();
        let full = crate::drainage::fill_basins(&low, n, 0.0, None);
        let deep = full.iter().zip(&low).map(|(f, l)| f - l).collect();
        Self {
            n,
            cell: CELL_M,
            deep,
        }
    }

    /// The deepest water that could stand near a point.
    fn deep(&self, at: [f32; 2], r: f32) -> f32 {
        let half = self.n as f32 * 0.5;
        let k = (r / self.cell) as i32;
        let (x, z) = (
            (at[0] / self.cell + half) as i32,
            (at[1] / self.cell + half) as i32,
        );
        let mut most = 0.0f32;
        for dz in -k..=k {
            for dx in -k..=k {
                let c = [x + dx, z + dz].map(|v| v.clamp(0, self.n as i32 - 1) as usize);
                most = most.max(self.deep[c[1] * self.n + c[0]]);
            }
        }
        most
    }
}

/// The deep colour (sRGB) and the clarity in metres of a lake.
pub type LakeLook = ([f32; 3], f32);

/// The water just past one end of a way: the end is point `k`, and `next` is the
/// point after it.
fn water_at(
    c: &Carve,
    k: usize,
    next: usize,
    h: &HeightMap,
    water: &Water,
) -> Option<(f32, LakeLook)> {
    let (a, b) = (c.path[k], c.path[next]);
    let l = (a[0] - b[0]).hypot(a[2] - b[2]).max(0.1);
    let w = [(a[0] - b[0]) / l, (a[2] - b[2]) / l];
    (0..6).find_map(|m| {
        let s = 2.0 * m as f32;
        let here = water.at(h, a[0] + w[0] * s, a[2] + w[1] * s)?;
        Some((here.level, (here.body.deep_colour, here.body.clarity_m)))
    })
}

/// Chooses the places of a zone.
///
/// `fill` is how full the lakes of this land are.
/// `free` says if a circle is free of the great water of the land.
pub fn choose(
    h: &HeightMap,
    geo: &Geology,
    fill: f32,
    great: bool,
    free: impl Fn([f32; 2], f32) -> bool,
) -> Places {
    let lakes = Lakes::of(h);
    let seed = geo.seed ^ 0x91AC_E500;
    let u = |k: i32| hash01(k, 0x91, seed);
    let mut out = Places::default();
    let want = 2 + (5.0 * u(1)) as usize;
    let mut cliffs = cliffs(h, seed);
    // The foot of a cliff can stand in a lake: then the water is the low ground.
    let mut wet: Vec<f32> = Vec::new();
    cliffs.retain_mut(|c| {
        let deep = fill * lakes.deep(c.at, 0.0);
        c.low += deep;
        let ok = deep < 24.0 && c.high - c.low > 18.0;
        if ok {
            wet.push(fill * lakes.deep(add(c.at, c.up, 20.0), 30.0));
        }
        ok
    });
    let mut weights: Vec<f32> = PlaceKind::ALL
        .iter()
        .enumerate()
        .map(|(i, k)| {
            // Not each world has each of them. In a land of real size the ring
            // lakes and the drowned mazes are rare: it is a place of its own.
            let field = matches!(k, PlaceKind::Loop | PlaceKind::Bay);
            let chance = if great && field { 0.15 } else { 0.62 };
            if hash01(i as i32, 0x94, seed) < chance {
                k.fits(geo.rock, geo)
            } else {
                0.0
            }
        })
        .collect();
    let mut left = [2, 1, 1, 1, 1, 1, 1];
    for t in 0..24 {
        if out.list.len() >= want {
            break;
        }
        let whole: f32 = weights.iter().sum();
        if whole <= 0.0 {
            break;
        }
        let mut v = whole * hash01(t, 0x92, seed);
        let mut i = 0;
        while i + 1 < weights.len() && v >= weights[i] {
            v -= weights[i];
            i += 1;
        }
        let kind = PlaceKind::ALL[i];
        let own = (hash01(t, 0x93, seed) * 9.0e6) as u32 ^ seed;
        let clear = |at: [f32; 2], r: f32| {
            free(at, r)
                && out
                    .list
                    .iter()
                    .all(|p| far(p.at, at) > p.reach_m + r + APART_M)
        };
        let found = if kind.at_a_cliff() {
            // The one that suits best: a clear step, not too high.
            let mut some: Vec<(f32, &Cliff)> = cliffs
                .iter()
                .enumerate()
                .filter(|(n, _)| {
                    let dry = !matches!(kind, PlaceKind::Stair | PlaceKind::Slot);
                    !dry || wet[*n] < 2.5
                })
                .map(|(n, c)| {
                    let rise = c.high - c.low;
                    let best = if kind == PlaceKind::Fan { 32.0 } else { 52.0 };
                    let off = (rise - best).abs() / best;
                    let edge = far(c.at, [0.0, 0.0]) / 1400.0;
                    (off + edge + 0.8 * hash01(n as i32, t, seed), c)
                })
                .collect();
            some.sort_by(|a, b| a.0.total_cmp(&b.0));
            some.iter()
                .take(60)
                .find_map(|(_, c)| at_cliff(kind, h, c, own).filter(|p| clear(p.at, p.reach_m)))
        } else {
            let (r, uneven) = if kind == PlaceKind::Loop {
                (112.0, 34.0)
            } else {
                (150.0, 26.0)
            };
            let mut some = fields(h, own, r, uneven);
            some.retain(|f| fill * lakes.deep(f.0, r) < 5.0);
            some.sort_by(|a, b| {
                let v = |f: &([f32; 2], f32, f32)| (f.2 - f.1) + far(f.0, [0.0, 0.0]) / 25.0;
                v(a).total_cmp(&v(b))
            });
            some.iter()
                .find(|f| clear(f.0, r))
                .map(|f| in_field(kind, f, r, geo, own))
        };
        left[i] -= 1;
        if left[i] == 0 || found.is_none() {
            weights[i] = 0.0;
        } else {
            weights[i] *= 0.45;
        }
        if let Some(p) = found {
            p.asks(&mut out);
            out.list.push(p);
        }
    }
    out
}

/// A place at the foot of a cliff.
fn at_cliff(kind: PlaceKind, h: &HeightMap, c: &Cliff, seed: u32) -> Option<Place> {
    let u = |k: i32| hash01(k, 0x94, seed);
    let y = |p: [f32; 2]| h.sample_world(p[0], p[1]);
    let rise = c.high - c.low;
    let side = [-c.up[1], c.up[0]];
    // A lake at the foot needs even ground in front of it.
    let even = |r: f32| {
        (0..15).all(|k| {
            let (sin, cos) = sin_cos((k % 5 - 2) as f32 * 0.72);
            let far = r * (0.9 + 0.35 * (k / 5) as f32);
            let mid = add(c.at, c.up, 0.35 * r);
            let q = add(add(mid, c.up, -cos * far), side, sin * far);
            let off = y(q) - c.low;
            (-2.6..7.0).contains(&off)
        })
    };
    let place = |at: [f32; 2], reach_m: f32, shape: Shape| Place {
        kind,
        at,
        reach_m,
        up: c.up,
        low: c.low,
        high: c.high,
        seed,
        shape,
    };
    match kind {
        PlaceKind::Stair | PlaceKind::Slot => {
            let slot = kind == PlaceKind::Slot;
            if !(22.0..120.0).contains(&rise) {
                return None;
            }
            let run = if slot {
                (150.0 + 1.6 * rise).min(270.0)
            } else {
                (90.0 + 2.2 * rise).min(260.0)
            };
            // It winds, from the high ground down to the foot.
            let wave = if slot { 13.0 } else { 20.0 } * if u(1) < 0.5 { -1.0 } else { 1.0 };
            let turns = if slot { run / 62.0 } else { run / 110.0 };
            let n = (run / 8.0) as usize;
            let p: Vec<[f32; 2]> = (0..=n)
                .map(|i| {
                    let t = i as f32 / n as f32;
                    let s = run * (1.0 - t) - 26.0;
                    let ends = smoothstep(0.0, 0.12, t) * smoothstep(1.0, 0.86, t);
                    let v = wave * ends * sin_cos(t * turns * TAU + 6.0 * u(2)).0
                        + 5.0 * ends * (hash01(i as i32, 5, seed) - 0.5);
                    add(add(c.at, c.up, s), side, v)
                })
                .collect();
            let line = Path::new(p);
            let long = line.long_m();
            // The ground along the line, never up again on the way down.
            let ground = |s: f32| {
                [-7.0f32, 0.0, 7.0]
                    .iter()
                    .map(|o| y(add(line.point(s), side, *o)))
                    .fold(f32::MAX, f32::min)
            };
            let top = ground(0.0).min(ground(6.0)) - 1.5;
            let end = c.low - 0.6;
            if top - end < 16.0 {
                return None;
            }
            let count = if slot {
                (long / 24.0) as usize
            } else {
                ((top - end) / 8.5).round().clamp(3.0, 7.0) as usize
            };
            let mut pools = Vec::new();
            let mut s = 0.0;
            let mut last = f32::MAX;
            for k in 0..count {
                let part = (0.75 + 0.5 * hash01(k as i32, 6, seed)) / count as f32;
                let next = (s + long * part).min(long);
                let want = mix(top, end, k as f32 / (count - 1).max(1) as f32);
                let low = (0..=6)
                    .map(|i| ground(s + (next - s) * i as f32 / 6.0))
                    .fold(f32::MAX, f32::min);
                let water = want.min(low - 0.8).min(last - 1.2).max(end);
                let r = if slot {
                    2.2 + 5.5 * hash01(k as i32, 7, seed).powi(3)
                } else {
                    8.0 + 7.0 * hash01(k as i32, 7, seed)
                };
                pools.push((s, water, r.min(0.42 * (next - s))));
                (s, last) = (next, water);
                if s >= long - 14.0 {
                    break;
                }
            }
            let mid = line.point(0.5 * long);
            Some(place(
                mid,
                0.5 * run + 24.0,
                Shape::Steps(Steps {
                    line,
                    pools,
                    lip_m: if slot { 1.7 } else { 3.0 },
                    ledge_m: if slot { 0.0 } else { 5.0 },
                    deep_m: if slot { 2.6 } else { 5.0 },
                    rise: if slot { 5.2 } else { WALL },
                }),
            ))
        }
        PlaceKind::Sink | PlaceKind::Head => {
            let sink = kind == PlaceKind::Sink;
            if !(24.0..110.0).contains(&rise) {
                return None;
            }
            let r = if sink { 24.0 } else { 34.0 + 14.0 * u(1) };
            if !even(r) {
                return None;
            }
            let at = add(c.at, c.up, 0.35 * r);
            // Behind a lip of 2 m the water stands also where a river cuts it.
            let water = c.low - if sink { 2.6 } else { 1.0 };
            // The pit is as deep as the hall is low: its wall needs room.
            let pit_r = 15.0 + (rise + 8.0) / WALL + 5.0;
            let back = r + 0.3 * rise + pit_r + 26.0;
            let pit = sink.then(|| (add(add(at, c.up, back), side, 40.0 * (u(2) - 0.5)), pit_r));
            let (from, to) = match pit {
                Some((q, pr)) => (add(q, c.up, pr + 85.0), add(q, c.up, pr - 6.0)),
                None => (add(at, c.up, r + 105.0), add(at, c.up, r - 2.0)),
            };
            let half = h.world_size() * 0.5 - 40.0;
            if from[0].abs().max(from[1].abs()) > half {
                return None;
            }
            let n = 12;
            let mut brook = Path::new(
                (0..=n)
                    .map(|i| {
                        let t = i as f32 / n as f32;
                        let bend = 16.0 * sin_cos(t * 5.0 + 6.0 * u(3)).0 * (1.0 - t) * t * 4.0;
                        let q = [mix(from[0], to[0], t), mix(from[1], to[1], t)];
                        add(q, side, bend)
                    })
                    .collect(),
            );
            let mut low = f32::MAX;
            for i in 0..=n {
                low = low.min(y(brook.p[i]) - 1.6) - 0.15;
                brook.y[i] = low;
            }
            // The brook must stay high: else it is a gorge.
            if low < c.low + 0.6 * rise.min(40.0) || y(from) > low + 26.0 {
                return None;
            }
            let (mid, reach) = match pit {
                Some((_, pr)) => (
                    [0.5 * (at[0] + from[0]), 0.5 * (at[1] + from[1])],
                    0.5 * far(at, from) + r.max(pr) + 0.35 * rise,
                ),
                None => (add(at, c.up, 30.0), r + 85.0 + 0.2 * rise),
            };
            Some(place(
                mid,
                reach,
                Shape::Hall(Hall {
                    at,
                    r,
                    water,
                    brook,
                    pit,
                }),
            ))
        }
        PlaceKind::Fan => {
            if !(16.0..70.0).contains(&rise) {
                return None;
            }
            let drop = 4.0 + 2.6 * u(1);
            let tread = 17.0 + 5.0 * u(2);
            let count = ((rise / drop).floor() as i32).min(9);
            let drop = rise / count as f32;
            let long = tread * count as f32;
            Some(place(
                add(c.at, c.up, 14.0),
                0.5 * long + 40.0,
                Shape::Fan { drop, tread, count },
            ))
        }
        _ => None,
    }
}

/// A place in an even field.
fn in_field(kind: PlaceKind, f: &([f32; 2], f32, f32), r: f32, geo: &Geology, seed: u32) -> Place {
    let u = |k: i32| hash01(k, 0x95, seed);
    let up = geo.joints[usize::from(u(1) < 0.5)];
    let (at, low, high) = *f;
    let shape = if kind == PlaceKind::Loop {
        let half = 10.0 + 4.0 * u(2);
        let from = u(3);
        Shape::Ring(Ring {
            r: 58.0 + 8.0 * u(4),
            long: 1.12 + 0.18 * u(5),
            half,
            water: low - 15.0 - 9.0 * u(6),
            dams: [from, from + 0.38 + 0.24 * u(7)],
            ramp: from + 0.16 + 0.08 * u(8),
            rock: 8.0 + 20.0 * u(9),
        })
    } else {
        let water = low - 3.0;
        let mut rocks: Vec<Stack> = Vec::new();
        for i in 0..70 {
            let v = |k: i32| hash01(i, k, seed ^ 0xBA7);
            let (s, c) = sin_cos(v(1) * TAU);
            let d = 0.72 * r * v(2).sqrt();
            // The first ones are long walls that the water broke through.
            let wall = rocks.len() < 3;
            let half = if wall {
                [23.0 + 12.0 * v(3), 8.0 + 2.0 * v(4)]
            } else {
                let w = 7.0 + 10.0 * v(3) * v(3);
                [w * (1.0 + 0.7 * v(4)), w]
            };
            let q = [at[0] + c * d, at[1] + s * d];
            let free = rocks
                .iter()
                .all(|o| far(o.at, q) > 0.8 * (o.half[0] + half[0]) + 9.0);
            if free && rocks.len() < 13 {
                rocks.push(Stack {
                    at: q,
                    way: geo.joints[usize::from(v(5) < 0.35)],
                    half,
                    top: if wall {
                        15.0 + 9.0 * v(6)
                    } else {
                        7.0 + 45.0 * v(6) * v(6)
                    },
                });
            }
        }
        Shape::Bay { water, rocks }
    };
    Place {
        kind,
        at,
        reach_m: r,
        up,
        low,
        high,
        seed,
        shape,
    }
}

/// The land round a place goes down to it at most this steep, in metres for
/// each metre.
const ROUND_SLOPE: f32 = 4.0;

impl Place {
    /// Adds what the place asks of the water and of the caves.
    fn asks(&self, out: &mut Places) {
        let u = |k: i32| hash01(k, 0x96, self.seed);
        match &self.shape {
            Shape::Steps(s) => {
                let slot = self.kind == PlaceKind::Slot;
                let area = if slot {
                    34_000.0
                } else {
                    90_000.0 + 120_000.0 * u(1)
                };
                out.springs.push((s.line.point(6.0), area));
                for (k, p) in s.pools.iter().enumerate() {
                    let next = s.pools.get(k + 1).map_or(s.line.long_m(), |q| q.0);
                    let at = s.line.point(mix(p.0, next, 0.55));
                    out.stands.push((at, 0.5 * (next - p.0) + 9.0, Stand::Full));
                }
            }
            Shape::Hall(h) => {
                out.springs.push((h.brook.p[0], 60_000.0 + 60_000.0 * u(1)));
                let stand = if h.pit.is_some() {
                    Stand::At(h.water)
                } else {
                    Stand::Full
                };
                out.stands.push((h.at, 1.25 * h.r, stand));
                if let Some((q, pr)) = h.pit {
                    // The river goes into the pit, stands in both lakes, and
                    // comes up again in front of the hall. An outlet would cut
                    // the lip, and the lake would sink under the way.
                    out.springs
                        .push((add(h.at, self.up, -h.r - 36.0), 190_000.0));
                    out.stands.push((q, pr, Stand::At(h.water)));
                    let r = 5.0;
                    let l = far(h.at, q);
                    let w = [(q[0] - h.at[0]) / l, (q[1] - h.at[1]) / l];
                    let side = [-w[1], w[0]];
                    let (from, to) = (h.r - 3.0, l - 9.0);
                    let n = ((to - from) / 6.0).ceil() as i32;
                    let path = (0..=n)
                        .map(|i| {
                            let t = i as f32 / n as f32;
                            let v = 9.0
                                * sin_cos(t * TAU * 0.8).0
                                * smoothstep(0.0, 0.2, t)
                                * smoothstep(1.0, 0.8, t);
                            let p = add(add(h.at, w, mix(from, to, t)), side, v);
                            [p[0], h.water + 0.12 * r, p[1]]
                        })
                        .collect::<Vec<_>>();
                    let radii = (0..=n)
                        .map(|i| r * (0.85 + 0.45 * hash01(i, 0x97, self.seed)))
                        .collect();
                    let kind = CarveKind::Tube;
                    out.ways.push((
                        Carve {
                            kind,
                            path,
                            radii,
                            tall_m: None,
                        },
                        h.water,
                    ));
                }
            }
            Shape::Fan { tread, count, .. } => {
                let half = 0.5 * tread * *count as f32;
                let top = add(self.at, self.up, half - 4.0);
                out.springs.push((top, 70_000.0 + 50_000.0 * u(1)));
                out.stands.push((self.at, half + 34.0, Stand::Full));
            }
            Shape::Ring(g) => {
                let whole = g.r * g.long + 2.0 * g.half;
                out.stands.push((self.at, whole, Stand::At(g.water)));
                let (a, b) = (g.dams[0], g.dams[1]);
                for t in [0.5 * (a + b), 0.5 * (a + b + 1.0)] {
                    out.behind.push(self.on_ring(g, t, 0.0));
                }
                // The way through each dam.
                for (i, d) in g.dams.iter().enumerate() {
                    let r = 4.6 + 1.6 * hash01(i as i32, 0x98, self.seed);
                    let step = 5.0 / (g.r * TAU);
                    let path = (-3..=3)
                        .map(|k| {
                            let p = self.on_ring(g, d + step * k as f32, 0.0);
                            [p[0], g.water + 0.1 * r, p[1]]
                        })
                        .collect();
                    let kind = CarveKind::Bridge;
                    let radii = vec![r; 7];
                    out.ways.push((
                        Carve {
                            kind,
                            path,
                            radii,
                            tall_m: None,
                        },
                        g.water,
                    ));
                }
            }
            Shape::Bay { water, rocks } => {
                out.stands.push((self.at, self.reach_m, Stand::At(*water)));
                for s in rocks.iter().take(3) {
                    let across = [-s.way[1], s.way[0]];
                    let r = 3.6 + 1.2 * u(3);
                    let at = add(s.at, s.way, (u(4) - 0.5) * s.half[0]);
                    let l = s.half[1] + 3.0;
                    let path = (-2..=2)
                        .map(|k| {
                            let p = add(at, across, l * 0.5 * k as f32);
                            [p[0], water + 0.15 * r, p[1]]
                        })
                        .collect();
                    let kind = CarveKind::Bridge;
                    let radii = vec![r; 5];
                    out.ways.push((
                        Carve {
                            kind,
                            path,
                            radii,
                            tall_m: None,
                        },
                        *water,
                    ));
                }
            }
        }
    }

    /// A point of the ring: `t` goes once round from 0 to 1.
    fn on_ring(&self, g: &Ring, t: f32, off: f32) -> [f32; 2] {
        let (s, c) = sin_cos(t * TAU);
        let side = [-self.up[1], self.up[0]];
        let r = g.r + off;
        add(add(self.at, self.up, c * r * g.long), side, s * r)
    }

    /// Good views of the place, for pictures: where to stand and the point to
    /// look at (x, z).
    pub fn views(&self) -> Vec<([f32; 2], [f32; 2])> {
        match &self.shape {
            Shape::Steps(s) => (0..s.pools.len().saturating_sub(1))
                .rev()
                .map(|k| {
                    // From the far end of a pool up to the fall into it.
                    let (a, b) = (s.pools[k].0, s.pools[k + 1].0);
                    (s.line.point(b - 4.0), s.line.point(a))
                })
                .collect(),
            Shape::Hall(h) => {
                let mut out = vec![(add(h.at, self.up, -h.r - 14.0), add(h.at, self.up, h.r))];
                if let Some((q, r)) = h.pit {
                    out.push((add(q, self.up, r - 2.0), add(q, self.up, -0.5 * r)));
                    out.push((add(q, self.up, 6.0), add(q, self.up, -20.0)));
                    out.push((add(h.at, self.up, -6.0), add(h.at, self.up, h.r)));
                } else {
                    out.push((add(h.at, self.up, h.r + 12.0), add(h.at, self.up, -h.r)));
                }
                out
            }
            Shape::Fan { tread, count, .. } => {
                let half = 0.5 * tread * *count as f32;
                let low = add(self.at, self.up, -half - 8.0);
                let top = add(self.at, self.up, half);
                vec![
                    (low, top),
                    (add(self.at, self.up, 0.2 * half), top),
                    (top, low),
                ]
            }
            Shape::Ring(g) => {
                let mut out = Vec::new();
                for d in g.dams {
                    out.push((self.on_ring(g, d + 0.09, 0.0), self.on_ring(g, d, 0.0)));
                }
                out.push((self.on_ring(g, g.ramp, 40.0), self.at));
                out
            }
            Shape::Bay { rocks, .. } => rocks
                .iter()
                .take(3)
                .map(|s| (add(s.at, [-s.way[1], s.way[0]], 34.0), s.at))
                .collect(),
        }
    }

    /// The new height of a place.
    fn shape(&self, x: f32, z: f32, h: f32) -> f32 {
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let along = dx * self.up[0] + dz * self.up[1];
        let across = dz * self.up[0] - dx * self.up[1];
        let noise = |m: f32, k: u32| gradient_noise(x / m, z / m, self.seed ^ k).value;
        match &self.shape {
            Shape::Steps(s) => s.cut(x, z, h, noise(21.0, 1), noise(8.0, 2)),
            Shape::Hall(g) => g.cut(x, z, h, self, noise(24.0, 1)),
            Shape::Fan { drop, tread, count } => self.fan(
                along,
                across,
                h,
                *drop,
                *tread,
                *count,
                [noise(26.0, 1), noise(9.0, 2)],
            ),
            Shape::Ring(g) => self.ring(g, along, across, h, [noise(34.0, 1), noise(13.0, 2)]),
            Shape::Bay { water, rocks } => self.bay(
                x,
                z,
                along,
                across,
                h,
                *water,
                rocks,
                [noise(60.0, 1), noise(17.0, 2)],
            ),
        }
    }

    /// Steps of lime with a pool on each. The rims bulge down the hill.
    #[allow(clippy::too_many_arguments)]
    fn fan(
        &self,
        along: f32,
        across: f32,
        h: f32,
        drop: f32,
        tread: f32,
        n: i32,
        w: [f32; 2],
    ) -> f32 {
        let half = 0.5 * tread * n as f32;
        // The steps are rings round a point behind the spring.
        let back = 46.0;
        let (a, b) = (half + back - along, across);
        let round = a.hypot(b);
        let v0 = (round - back) / tread;
        let k0 = v0.floor();
        let wide = 25.0 + 24.0 * hash01(k0 as i32, 4, self.seed);
        // Each step has bowls side by side, set off from the step before.
        let turn = b / round.max(1.0) * (round + 20.0);
        let u = turn / wide + 0.5 * k0.rem_euclid(2.0) + 0.3 * hash01(k0 as i32, 3, self.seed);
        let f = u - u.floor();
        let bulge = 4.0 * f * (1.0 - f);
        let v = v0 - (6.5 * (bulge - 0.5) + 6.0 * w[0] + 1.2 * w[1]) / tread;
        let k = v.floor().clamp(-1.0, n as f32);
        // The width of the fan grows down the hill.
        let edge = 26.0 + 0.45 * (round - back).max(0.0) + 6.0 * w[0];
        let off = b.abs() - edge;
        let y = self.high - 1.0 - k * drop;
        let from = (v - k) * tread;
        let to = tread - from;
        let made = if k < 0.0 {
            h.min(self.high - 0.6 + 0.6 * (-v * tread).max(0.0))
        } else if k >= n as f32 {
            // The last wall, and out over the field.
            (y + drop - WALL * from).max(h.min(y + drop))
        } else {
            let wall = y + drop + 0.3 - WALL * from;
            // Low dams between the bowls of one step.
            let dam = (f.min(1.0 - f) * wide - 1.6).max(0.0);
            let deep = (1.1 * (from - 0.25 * drop - 0.5))
                .min(1.2 * (to - 3.0))
                .min(0.9 * dam)
                .min(3.6);
            wall.max(y - deep.max(-0.5))
        };
        if off <= 0.0 {
            made
        } else if h > made {
            h.min(made + 0.5 + 1.6 * off)
        } else {
            h.max(made - 1.5 * off)
        }
    }

    /// A drowned bend round a rock, with two dams that have a way through.
    fn ring(&self, g: &Ring, along: f32, across: f32, h: f32, w: [f32; 2]) -> f32 {
        let (a, b) = (along / g.long, across);
        let r = a.hypot(b);
        let t = atan2(b, a) / TAU;
        let turn = |to: f32| {
            let d = t - to;
            (d - (d + 0.5).floor()).abs()
        };
        // Wide at one place, narrow at the next.
        let half = g.half * (1.0 + 0.55 * w[0]) + 1.4 * w[1];
        let d = (r - g.r + 7.0 * w[0]).abs() - half;
        let inner = r < g.r;
        let floor = g.water - 8.0 - 3.0 * w[0];
        // A ledge just over the water, wide here and gone there, then a wall
        // with a second ledge.
        let low = (2.0 + 7.0 * w[0].abs() * if inner { 1.6 } else { 1.0 }).min(6.0);
        let second = 9.0 + 5.0 * w[0];
        let wall = |d: f32| {
            let under = floor + 2.6 * (d + 5.0).max(0.0);
            if d < 0.0 {
                return under.min(g.water + 0.9);
            }
            let d = d - low;
            if d < 0.0 {
                return g.water + 0.9 + 0.12 * (d + low);
            }
            let y = g.water + 1.2 + WALL * d;
            let top = g.water + 1.2 + second;
            if y < top {
                y
            } else {
                let past = d - second / WALL;
                top + 0.2 * past.min(3.5) + WALL * (past - 3.5).max(0.0)
            }
        };
        // The rock in the middle stands over the land.
        let ground = if inner {
            let deep = (g.r - r).max(0.0);
            h.max(self.high.min(h + 20.0)) + g.rock * smoothstep(24.0, 46.0, deep)
        } else {
            h
        };
        let mut out = wall(d).min(ground);
        // The dams: rock right across the water.
        for (i, to) in g.dams.iter().enumerate() {
            let m = turn(*to) * TAU * g.r * 1.06 - 7.5 - 1.5 * w[1];
            let top = (g.water + 15.0 + 5.0 * i as f32).min(h);
            out = out.max((top - WALL * m.max(0.0)).min(ground.max(top)));
        }
        // A ramp from the land down to the water.
        if !inner {
            let m = turn(g.ramp) * TAU * r - 3.0;
            let y = g.water + 0.8 + 0.62 * (d - 2.0).max(0.0) + WALL * m.max(0.0);
            out = soft_min(out, y.max(g.water + 0.8), 1.0).max(wall(d.min(0.0)));
        }
        out
    }

    /// A bay with stacks of rock.
    #[allow(clippy::too_many_arguments)]
    fn bay(
        &self,
        x: f32,
        z: f32,
        along: f32,
        across: f32,
        h: f32,
        water: f32,
        rocks: &[Stack],
        w: [f32; 2],
    ) -> f32 {
        let r = along.hypot(across);
        let edge = 0.8 * self.reach_m + 26.0 * w[0] + 4.0 * w[1];
        // One side is a beach, the other a low cliff.
        let beach = smoothstep(-0.3, 0.5, along / r.max(1.0));
        let d = r - edge;
        let floor = water - 7.5 + 2.5 * w[0];
        let y = if d < 0.0 {
            (water + mix(2.0, 0.6, beach) + mix(2.4, 0.26, beach) * d).max(floor)
        } else {
            water + mix(2.0, 0.6, beach) + mix(WALL, 0.3, beach) * d
        };
        let mut out = h.min(y);
        for s in rocks {
            let (dx, dz) = (x - s.at[0], z - s.at[1]);
            let (a, b) = (
                (dx * s.way[0] + dz * s.way[1]).abs(),
                (dz * s.way[0] - dx * s.way[1]).abs(),
            );
            if a > s.half[0] + 14.0 || b > s.half[1] + 14.0 {
                continue;
            }
            // A block with worn corners, and bays where the waves dug along its
            // cracks. No two have the same outline.
            let bite = |v: f32, s: f32| crate::noise::gradient_noise(v / 7.0, s, 0x57AC).value;
            let own = s.at[0] * 0.37 + s.at[1] * 0.61;
            let (a0, b0) = (dx * s.way[0] + dz * s.way[1], dz * s.way[0] - dx * s.way[1]);
            let bites = 3.4 * bite(a0, own + b0.signum() * 9.0)
                + 2.6 * bite(b0, own + a0.signum() * 5.0 + 30.0);
            let round = 0.7 * s.half[1];
            let (p, q) = (a - s.half[0] + round, b - s.half[1] + round);
            let m = p.max(0.0).hypot(q.max(0.0)) + p.max(q).min(0.0) - round - 1.6 * w[1] + bites;
            // Each has its own walls and its own top: a thin pillar, a slab that
            // lies askew, a table, or two halves with a crack between them.
            let v = |k: i32| {
                hash01(
                    (s.at[0] * 4.0) as i32,
                    (s.at[1] * 4.0) as i32 + k * 977,
                    0x57AC,
                )
            };
            let steep = mix(4.0, 8.5, v(1));
            let askew = if v(2) < 0.4 { 0.55 * (v(3) - 0.5) } else { 0.0 };
            let mut top = water + s.top * (1.0 + 0.25 * w[1]) + 0.12 * a + askew * a0;
            if v(4) < 0.45 && s.half[0] > 9.0 {
                let crack = (a0 - (v(5) - 0.5) * s.half[0] + 0.25 * b0 + 1.5 * w[1]).abs();
                let low = water + s.top * mix(0.15, 0.6, v(6));
                top = top.min(low + steep.max(3.5) * (crack - 1.6).max(0.0));
            }
            // A shelf over the water, and one part of the way up on one side.
            let up = -m;
            let shelf = mix(0.8, 3.4, v(7));
            let step = s.top * mix(0.3, 0.7, v(8));
            let side = a0 * (v(9) - 0.5) + b0 * (v(10) - 0.5);
            let back = mix(1.5, 4.5, v(11)) * smoothstep(-0.5, 0.5, side);
            let y = if up < 0.0 {
                water + 1.0 + 3.0 * up
            } else if up < shelf {
                water + 1.0 + 0.2 * up
            } else {
                let rise = steep * (up - shelf);
                water
                    + 1.5
                    + rise
                        .min(step + 0.15 * (up - shelf))
                        .max(rise - steep * back)
            };
            top = top.max(water + 1.6);
            out = out.max(y.min(top));
        }
        out
    }
}

impl Steps {
    fn cut(&self, x: f32, z: f32, h: f32, w: f32, w2: f32) -> f32 {
        let (d, s, _, side) = self.line.near(x, z);
        if d > 60.0 {
            return h;
        }
        let k = self.pools.partition_point(|p| p.0 <= s).max(1) - 1;
        let (from, water, r) = self.pools[k];
        let last = k + 1 == self.pools.len();
        let end = if last {
            self.line.long_m()
        } else {
            self.pools[k + 1].0
        };
        let below = if last {
            water - 1.0
        } else {
            self.pools[k + 1].1
        };
        let above = if k > 0 {
            self.pools[k - 1].1
        } else {
            water + 2.0
        };
        let t = ((s - from) / (end - from).max(1.0)).clamp(0.0, 1.0);
        // The pool is widest a little after the fall.
        let bump = (4.0 * t * (1.0 - t)).sqrt();
        let half = (mix(self.lip_m, r, bump) + (0.9 * w + 0.5 * w2) * bump.max(0.3)).max(1.4);
        let deep = (1.0 * (s - from))
            .min(1.1 * (end - s - 2.0))
            .min(1.3 * (half - d) + 0.4)
            .clamp(0.0, self.deep_m);
        // The wall that the water falls down.
        let fall = above - 0.3 - WALL * (s - from);
        let bed = (water - 0.25 - deep).max(fall.min(above - 0.3));
        if d <= half {
            return bed.min(h);
        }
        // The ledge at one side goes down beside the next fall; the other side
        // is a wall.
        let out = d - half;
        let wide = if (side > 0.0) == (k % 2 == 0) {
            self.ledge_m
        } else {
            0.4 * self.ledge_m
        };
        let path = mix(water, below, smoothstep(0.62, 1.0, t)).max(fall + 1.0) + 1.0;
        let path = if t < 0.25 && k > 0 {
            mix(
                path.max(mix(above, water, 0.5 + 2.0 * t) + 1.0),
                path,
                4.0 * t,
            )
        } else {
            path
        };
        let up = if out < 1.0 {
            mix(bed, path.max(bed), out)
        } else {
            path.max(bed) + 0.1 * (out - 1.0).min(wide) + self.rise * (out - 1.0 - wide).max(0.0)
        };
        // Where the land is lower than the water, a low bank holds it.
        let bank = path - 1.2 * (out - 1.0 - wide).max(0.0);
        if h < bank {
            bank.min(up)
        } else {
            soft_min(h, up, 1.5)
        }
    }
}

impl Hall {
    fn cut(&self, x: f32, z: f32, h: f32, p: &Place, w: f32) -> f32 {
        let mut out = h;
        // The brook on the high ground.
        let (d, s, y, _) = self.brook.near(x, z);
        if d < 40.0 {
            let half = 2.0 + 0.8 * w;
            let ends = smoothstep(0.0, 14.0, s);
            out = out.min(mix(h, y + 0.55 * (d - half).max(0.0), ends).max(y));
        }
        // The hall: a wall round the lake with two ledges, open to the field.
        let (dx, dz) = (x - self.at[0], z - self.at[1]);
        let r = dx.hypot(dz);
        let front = -(dx * p.up[0] + dz * p.up[1]) / r.max(1.0);
        let edge = self.r * (1.0 + 0.16 * w);
        let m = r - edge;
        let bowl = self.water - (0.85 * -(m + 3.0)).clamp(-3.0, 9.0);
        let first = 5.0 + 3.0 * w;
        let wall = if m < 3.0 {
            self.water + 1.0 + 0.1 * m.max(0.0)
        } else {
            let u = m - 3.0;
            let one = first + 5.0;
            let y = WALL * u;
            let y = if y < one {
                y
            } else {
                one + 0.15 * (u - one / WALL).min(4.5) + WALL * (u - one / WALL - 4.5).max(0.0)
            };
            self.water + 1.3 + y
        };
        let hall = if m < 0.0 {
            bowl.max(self.water - 9.0)
        } else {
            wall
        };
        // In front the lake runs out over a low lip, or stays behind it.
        let notch = if self.pit.is_some() { 0.0 } else { 0.9 };
        let lip = self.water + (if self.pit.is_some() { 2.5 } else { 0.9 })
            - notch * smoothstep(5.0, 2.0, (dx * p.up[1] - dz * p.up[0]).abs());
        if m < 0.0 {
            out = out.min(hall.max(if front > 0.3 { bowl } else { f32::MIN }));
            if h < hall {
                out = hall;
            }
        } else {
            // Where the land is low, a bank holds the lake.
            let bank = lip - 0.9 * (m - 8.0).max(0.0);
            let wall = if front > 0.55 {
                h
            } else {
                soft_min(h, hall, 1.5)
            };
            out = out.min(wall).max(bank.min(lip));
        }
        if let Some((q, pr)) = self.pit {
            out = out.min(self.pit_wall(x - q[0], z - q[1], pr, h, p, w));
        }
        out
    }

    /// A pit with a ledge that winds down round it to the water.
    fn pit_wall(&self, dx: f32, dz: f32, r0: f32, h: f32, p: &Place, w: f32) -> f32 {
        let r = dx.hypot(dz);
        let deep = r0 - r + 1.6 * w;
        if deep < 0.0 {
            return h;
        }
        let top = p.high.max(self.water + 20.0);
        let t = atan2(dz, dx) / TAU;
        let turn = t - hash01(1, 0x99, p.seed);
        let turn = turn - turn.floor();
        // The ledge goes once round, from the rim down to the shore.
        let ledge = mix(top - 1.0, self.water + 1.0, (turn * 1.08).min(1.0));
        let y = top - WALL * deep;
        let y = if y > ledge {
            y
        } else {
            (ledge - 0.1 * (deep - (top - ledge) / WALL)).min(y + WALL * 4.5)
        };
        let y = y.max(self.water - 6.0);
        // A shore at the foot of the ledge.
        y.min(h)
    }
}

impl Places {
    /// Cuts the shapes of all places into the land.
    pub fn stamp(&self, map: &mut HeightMap) {
        let (n, spacing) = (map.size, map.spacing);
        let half = n as f32 * 0.5;
        let index = |w: f32| (w / spacing + half).clamp(0.0, n as f32 - 1.0) as usize;
        for p in &self.list {
            let r = p.reach_m + 45.0;
            let (x0, x1) = (index(p.at[0] - r), index(p.at[0] + r));
            let (z0, z1) = (index(p.at[1] - r), index(p.at[1] + r));
            map.data
                .par_chunks_mut(n)
                .enumerate()
                .skip(z0)
                .take(z1 - z0 + 1)
                .for_each(|(z, row)| {
                    let wz = (z as f32 - half) * spacing;
                    for (x, h) in row.iter_mut().enumerate().take(x1 + 1).skip(x0) {
                        let wx = (x as f32 - half) * spacing;
                        let far = (wx - p.at[0]).hypot(wz - p.at[1]);
                        if far < r {
                            // It ends softly in the land round it.
                            let t = smoothstep(r, r - 14.0, far);
                            let more = (p.shape(wx, wz, *h) - *h) * t;
                            // A deep cut ends in a steep slope, not in a
                            // sheer wall round the whole place.
                            let most = ROUND_SLOPE * (r - far);
                            *h += more.clamp(-most, most);
                        }
                    }
                });
        }
    }

    /// The cells where a hollow stays a hollow, though it is not deep. `at`
    /// gives the place of a row or a column.
    pub fn keep(&self, n: usize, at: impl Fn(usize) -> f32) -> Option<Vec<bool>> {
        if self.stands.is_empty() {
            return None;
        }
        let mut out = vec![false; n * n];
        for (p, r, _) in &self.stands {
            for z in (0..n).filter(|z| (at(*z) - p[1]).abs() <= *r) {
                for x in (0..n).filter(|x| (at(*x) - p[0]).abs() <= *r) {
                    out[z * n + x] |= (at(x) - p[0]).hypot(at(z) - p[1]) <= *r;
                }
            }
        }
        Some(out)
    }

    /// How full the hollows of the places are, by the floor cell of each basin.
    pub fn stands_of(&self, basins: &[Basin], at: impl Fn(usize) -> [f32; 2]) -> Vec<(u32, f32)> {
        let mut out: Vec<(u32, f32)> = Vec::new();
        if self.stands.is_empty() {
            return out;
        }
        for b in basins.iter().filter(|b| b.deep) {
            let q = at(b.floor_cell as usize);
            let near = self.stands.iter().find(|s| far(s.0, q) <= s.1);
            let part = |y: f32| ((y - b.floor) / (b.spill - b.floor).max(0.1)).clamp(0.0, 1.0);
            let part = match near {
                None => continue,
                Some((_, _, Stand::Full)) => 1.0,
                Some((_, _, Stand::At(y))) => part(*y),
            };
            out.push((b.floor_cell, part));
        }
        out.sort_by(|a, b| a.0.cmp(&b.0).then(b.1.total_cmp(&a.1)));
        out.dedup_by_key(|s| s.0);
        out
    }

    /// The hollows whose water is on both sides of a dam: the same basin once
    /// more, with the floor cell at the other side.
    pub fn behind_of(&self, basins: &[Basin], cell_at: impl Fn([f32; 2]) -> usize) -> Vec<Basin> {
        let twin = |p: &[f32; 2]| {
            let cell = cell_at(*p) as u32;
            let has = |b: &&Basin| b.deep && b.cells.binary_search(&cell).is_ok();
            let b = basins.iter().find(has)?;
            (b.floor_cell != cell).then(|| Basin {
                floor_cell: cell,
                ..b.clone()
            })
        };
        self.behind.iter().filter_map(twin).collect()
    }

    /// The ways of the places, at the height that their water got.
    pub fn dug(&self, h: &HeightMap, water: &Water) -> Vec<Carve> {
        let mut out = Vec::new();
        for (c, planned) in &self.ways {
            let mut c = c.clone();
            let n = c.path.len() - 1;
            let ends = [
                water_at(&c, 0, 1, h, water),
                water_at(&c, n, n - 1, h, water),
            ];
            let level = match ends.map(|e| e.map(|v| v.0)) {
                [Some(a), Some(b)] => a.min(b),
                [a, b] => a.or(b).unwrap_or(*planned),
            };
            for q in &mut c.path {
                q[1] += level - planned;
            }
            out.push(c);
        }
        out
    }

    /// The ways that have a lake at both ends, and the height of its water.
    pub fn swims(
        &self,
        all: &[Carve],
        h: &HeightMap,
        water: &Water,
    ) -> Vec<(usize, f32, LakeLook)> {
        all.iter()
            .enumerate()
            .filter_map(|(i, c)| {
                let n = c.path.len() - 1;
                let (a, colour) = water_at(c, 0, 1, h, water)?;
                let (b, _) = water_at(c, n, n - 1, h, water)?;
                // The two waters are one, and there is air over it.
                let low = c.path[n / 2][1] - 0.9 * c.radii[n / 2];
                let ok =
                    (a - b).abs() < 1.6 && a > low && a < c.path[n / 2][1] + 0.3 * c.radii[n / 2];
                ok.then_some((i, a.min(b), colour))
            })
            .collect()
    }

    /// One line for each place, for the reports.
    pub fn describe(&self) -> Vec<String> {
        self.list
            .iter()
            .map(|p| {
                format!(
                    "{} at {:.0} {:.0}, {:.0} m wide, from {:.0} to {:.0} m, way up {:.2} {:.2}",
                    p.kind.name(),
                    p.at[0],
                    p.at[1],
                    2.0 * p.reach_m,
                    p.low,
                    p.high,
                    p.up[0],
                    p.up[1]
                )
            })
            .collect()
    }
}
