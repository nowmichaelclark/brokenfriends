//! Makes the seeded cave graph of a zone.
//!
//! The steps for each system:
//! 1. Find a hillside mouth on a slope with a hill behind it.
//! 2. Dig the entrance into the hill until the rock above is thick.
//! 3. Put the hall (a chamber of 100 m or more) at the end of a tunnel
//!    that the bear can walk.
//! 4. Put more chambers in a chain down to the bottom of the system
//!    (250 to 400 m below the mouth).
//!    One chamber of the chain can be a cavern (200 m wide or more).
//! 5. Give the chambers lobes: shelves, pits and bulges at other floor
//!    heights, for cliffs and edges.
//! 6. Add side tunnels (some high on a wall), loops, more hillside
//!    mouths, sinkholes of three sizes and a drop hole into the cavern.
//! 7. Give each chamber a floor (flat, rolling or broken), then put
//!    rock forms in the chambers: columns, stalagmites, stalactites
//!    (some in clusters), arches, boulders, mesas with cliffs, natural
//!    bridges over pits and stepped terraces up to high side tunnels.
//!    Then the hollows: alcoves in the walls, chimneys in the roofs and
//!    potholes in the floors.
//! 8. Bend the tunnels with noise, then move down each part of a
//!    tunnel that has a roof thinner than `roof_min_m`.
//!
//! A step that finds no good place tries again with other random
//! values. A system that fails is not made.

use super::{
    kinds, CaveEdge, CaveKind, CaveNode, CaveParams, CaveRock, CaveSystem, CaveVoid, EdgeKind,
    HookKind, Mouth, MouthCut, MouthFront, MouthKind, NodeKind, RockKind, VoidKind,
};
use crate::detmath::sin_cos;
use crate::heightmap::HeightMap;
use crate::highlands::Zone;
use crate::noise::{gradient_noise, hash01, hash2};
use crate::water::{Water, WaterKind};

/// The roof gets this much more rock than `roof_min_m`, for the
/// pits of the obstacles and for rounding.
const ROOF_SAFETY_M: f32 = 1.0;
/// A rock form nearer to the middle of a tunnel than this part of its
/// radius goes out again: it would close the way.
const WAY_FREE_PART: f32 = 0.7;
/// The distance between two candidate places for a hillside mouth.
const SITE_STEP_M: f32 = 8.0;
/// The rooms under a thin roof go down in steps of this height.
const ROOM_STEP_M: f32 = 2.0;
/// The step of the straight-line roof check of a tunnel.
const LINE_STEP_M: f32 = 8.0;

/// Seeded random numbers: a counter that goes through a hash.
pub(super) struct Rng {
    pub(super) seed: u32,
    stream: i32,
    n: i32,
}

impl Rng {
    pub(super) fn new(seed: u32, stream: i32) -> Self {
        Self { seed, stream, n: 0 }
    }

    /// Its own numbers for one step or one try. The step takes nothing from
    /// the numbers of the others, so a try that fails on changed ground does
    /// not move the rest of the caves.
    pub(super) fn fork(&self, tag: i32) -> Self {
        Self::new(hash2(tag, self.stream, self.seed), 0)
    }

    /// A number from 0 to 1.
    pub(super) fn f(&mut self) -> f32 {
        self.n += 1;
        hash01(self.n, self.stream, self.seed)
    }

    pub(super) fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.f()
    }

    /// A whole number from 0 to `n - 1`.
    pub(super) fn below(&mut self, n: u32) -> u32 {
        self.n += 1;
        hash2(self.n, self.stream, self.seed) % n.max(1)
    }

    /// An index into `weights`, chosen in proportion to the weights.
    /// All weights 0 (or none above 0) gives the first index.
    pub(super) fn pick(&mut self, weights: &[f32]) -> usize {
        let total: f32 = weights.iter().map(|w| w.max(0.0)).sum();
        let mut u = self.f() * total;
        for (i, w) in weights.iter().enumerate() {
            let w = w.max(0.0);
            if u < w {
                return i;
            }
            u -= w;
        }
        weights.iter().rposition(|w| *w > 0.0).unwrap_or(0)
    }
}

/// The ground heights with the helpers that the generator needs.
pub(super) struct Land<'a> {
    pub(super) h: &'a HeightMap,
    pub(super) water: &'a Water,
    pub(super) half: f32,
}

impl Land<'_> {
    /// True if water (a lake, a pond or a river) is in a disc of radius
    /// `r` around (x, z), or near it. A mouth there would put a water
    /// surface over a hole.
    pub(super) fn wet(&self, x: f32, z: f32, r: f32) -> bool {
        // The face of a fall has no wet samples, but its sheet is there, and
        // the ground beside it is a cliff.
        const FALL_M: f32 = 15.0;
        let falls = self.water.falls.iter().any(|f| {
            // Each fourth point (2 m) is enough.
            let near = |c: &crate::fall_site::CoursePoint| {
                (c.x - x).hypot(c.z - z) < c.half + c.pool + r + FALL_M
            };
            f.course.pts.iter().step_by(4).any(near)
        });
        if falls {
            return true;
        }
        let reach = r + 6.0;
        let step = 3.0_f32;
        let n = (reach / step).ceil() as i32;
        for iz in -n..=n {
            for ix in -n..=n {
                let (dx, dz) = (ix as f32 * step, iz as f32 * step);
                if dx * dx + dz * dz > reach * reach {
                    continue;
                }
                if self.water.at(self.h, x + dx, z + dz).is_some() {
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn at(&self, x: f32, z: f32) -> f32 {
        self.h.sample_world(x, z)
    }

    /// The lowest ground in a disc. It reads each sample near the disc,
    /// so the bilinear ground between the samples is never lower.
    fn min_disc(&self, x: f32, z: f32, r: f32) -> f32 {
        let sp = self.h.spacing;
        let reach = r + sp * 1.5;
        let to_i = |w: f32| (w / sp + self.half / sp).floor() as isize;
        let (x0, x1) = (to_i(x - reach), to_i(x + reach) + 1);
        let (z0, z1) = (to_i(z - reach), to_i(z + reach) + 1);
        let mut lo = f32::INFINITY;
        for iz in z0..=z1 {
            let wz = iz as f32 * sp - self.half;
            for ix in x0..=x1 {
                let wx = ix as f32 * sp - self.half;
                let (dx, dz) = (wx - x, wz - z);
                if dx * dx + dz * dz <= reach * reach {
                    lo = lo.min(self.h.get(ix, iz));
                }
            }
        }
        lo.min(self.at(x, z))
    }

    /// The uphill direction and the slope at a point.
    pub(super) fn uphill(&self, x: f32, z: f32) -> ([f32; 2], f32) {
        let d = 2.0 * self.h.spacing;
        let gx = (self.at(x + d, z) - self.at(x - d, z)) / (2.0 * d);
        let gz = (self.at(x, z + d) - self.at(x, z - d)) / (2.0 * d);
        let s = (gx * gx + gz * gz).sqrt();
        if s > 1e-6 {
            ([gx / s, gz / s], s)
        } else {
            ([1.0, 0.0], 0.0)
        }
    }
}

pub(super) fn dist2(a: [f32; 2], b: [f32; 2]) -> f32 {
    let (dx, dz) = (a[0] - b[0], a[1] - b[1]);
    (dx * dx + dz * dz).sqrt()
}

pub(super) fn rotate(d: [f32; 2], angle: f32) -> [f32; 2] {
    let (s, c) = sin_cos(angle);
    [d[0] * c - d[1] * s, d[0] * s + d[1] * c]
}

fn lerp3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// A chamber that the generator placed, for the space checks.
#[derive(Clone, Copy)]
struct Placed {
    c: [f32; 3],
    rx: f32,
    hy: f32,
    /// The chamber and its lobes share a family: (system attempt, node).
    family: (usize, usize),
}

/// The shared state of the generator for one zone.
struct Ctx<'a> {
    land: Land<'a>,
    p: &'a CaveParams,
    seed: u32,
    safe: f32,
    deep: f32,
    start: [f32; 2],
    placed: Vec<Placed>,
    mouths: Vec<[f32; 2]>,
    /// All mouths of all systems (x, z, radius), for the space between
    /// two mouths.
    all_mouths: Vec<[f32; 3]>,
}

/// A tunnel before it gets its bent path.
struct Plan {
    a: usize,
    b: usize,
    ra: f32,
    rb: f32,
    kind: EdgeKind,
    /// The mouth tunnel and the shafts keep their path, and they may
    /// have a thin roof.
    fixed: bool,
    /// A side tunnel, a loop or the tunnel of an extra mouth: it is left
    /// out if its roof cannot be made thick enough.
    optional: bool,
    /// The step that made it (`Draft::step`).
    step: i32,
    path: Vec<[f32; 3]>,
}

/// A place for a water hook before the cave field exists. `Caves`
/// checks it against the field and finds the floors.
#[derive(Clone, Debug)]
pub(crate) struct HookDraft {
    pub kind: HookKind,
    pub system: usize,
    /// A sink: a point in the shaft under the hole. A spring: a point
    /// in the air above the lip. A ledge or an outlet: a point in the
    /// air above the high floor, where the walk toward `to` starts.
    pub from: [f32; 3],
    /// The end of the walk on the ground plane (x, z). A spring: the
    /// ground point below the lip.
    pub to: [f32; 2],
    pub width_m: f32,
    pub mouth: Option<usize>,
}

/// A system while the generator makes it.
#[derive(Default)]
struct Draft {
    nodes: Vec<CaveNode>,
    plans: Vec<Plan>,
    mouths: Vec<Mouth>,
    /// The chambers of the chain (the hall first), not the lobes.
    chambers: Vec<usize>,
    /// The lobes, with the chamber that each one bulges out of.
    lobes: Vec<(usize, usize)>,
    /// A number for each room that a change of the other rooms does not
    /// move: (the node, the number).
    tags: Vec<(usize, i32)>,
    /// The step that adds tunnels now, for the seed of their bends.
    step: i32,
    rocks: Vec<CaveRock>,
    voids: Vec<CaveVoid>,
    cuts: Vec<MouthCut>,
    cavern: Option<usize>,
    drop: Option<usize>,
    hooks: Vec<HookDraft>,
    /// The side tunnels that leave a chamber high on its wall: (the
    /// chamber, the door point, the tunnel radius).
    high_doors: Vec<(usize, [f32; 3], f32)>,
}

impl Draft {
    /// The steady number of a room.
    fn tag(&self, room: usize) -> i32 {
        self.tags
            .iter()
            .find(|t| t.0 == room)
            .map_or(room as i32, |t| t.1)
    }

    fn joint(&mut self, pos: [f32; 3], r: f32) -> usize {
        self.nodes.push(CaveNode {
            pos,
            radius_m: r,
            half_height_m: 0.0,
            floor_y: pos[1],
            relief_m: 0.0,
            kind: NodeKind::Joint,
            mouth_path_m: f32::INFINITY,
            own: false,
        });
        self.nodes.len() - 1
    }

    fn chamber(&mut self, c: [f32; 3], rx: f32, hy: f32, floor_y: f32) -> usize {
        let i = self.room(c, rx, hy, floor_y);
        self.chambers.push(i);
        i
    }

    /// A chamber node that is not in the chain list (a lobe).
    fn room(&mut self, c: [f32; 3], rx: f32, hy: f32, floor_y: f32) -> usize {
        self.nodes.push(CaveNode {
            pos: c,
            radius_m: rx,
            half_height_m: hy,
            floor_y,
            relief_m: 0.0,
            kind: NodeKind::Chamber,
            mouth_path_m: f32::INFINITY,
            own: false,
        });
        self.nodes.len() - 1
    }

    /// The lowest air of the draft so far: the floors of the chambers and
    /// joints, and the bottoms of the potholes and chimneys.
    fn lowest(&self) -> f32 {
        let nodes = self
            .nodes
            .iter()
            .map(|n| match n.kind {
                NodeKind::Chamber => n.floor_y,
                NodeKind::Joint => n.pos[1] - n.radius_m,
            })
            .fold(f32::INFINITY, f32::min);
        self.voids.iter().map(|v| v.base[1]).fold(nodes, f32::min)
    }

    /// All chamber nodes: the chain and the lobes.
    fn rooms(&self) -> Vec<usize> {
        let mut all = self.chambers.clone();
        all.extend(self.lobes.iter().map(|l| l.0));
        all
    }

    /// The chamber of the chain that a room belongs to.
    fn family_of(&self, room: usize) -> usize {
        self.lobes
            .iter()
            .find(|l| l.0 == room)
            .map_or(room, |l| l.1)
    }

    fn link(&mut self, a: usize, b: usize, ra: f32, rb: f32, kind: EdgeKind) {
        let path = vec![self.nodes[a].pos, self.nodes[b].pos];
        self.plans.push(Plan {
            a,
            b,
            ra,
            rb,
            kind,
            fixed: kind != EdgeKind::Tunnel,
            optional: false,
            step: self.step,
            path,
        });
    }

    /// The same as `link`, for a tunnel that the system can do without.
    fn link_optional(&mut self, a: usize, b: usize, ra: f32, rb: f32) {
        self.link(a, b, ra, rb, EdgeKind::Tunnel);
        if let Some(plan) = self.plans.last_mut() {
            plan.optional = true;
        }
    }
}

impl Ctx<'_> {
    fn noise_of(&self, r: f32) -> f32 {
        (self.p.tunnel_noise_part * r).min(self.p.noise_max_m)
    }

    /// How far above the centre line of a tunnel its air can reach.
    fn tube_top(&self, r: f32) -> f32 {
        let rough = (self.p.tunnel_rough_part * r).min(self.p.rough_max_m);
        r * (1.0 + self.p.radius_wobble)
            + self.noise_of(r)
            + rough
            + 0.25 * self.p.strata_depth_m
            + self.p.smooth_m
    }

    /// How far above the top of its ball the air of a chamber with half
    /// height `hy` can reach (the bumps and the smooth join).
    fn chamber_bumps(&self, hy: f32) -> f32 {
        let p = self.p;
        (p.chamber_noise_part * hy).min(p.noise_max_m)
            + (p.chamber_rough_part * hy).min(p.rough_max_m)
            + 0.5 * p.strata_depth_m
            + p.smooth_m
    }

    /// The highest centre height of a tunnel point with radius `r` and a
    /// roof of `roof_min_m` in a disc of radius `around` + the tunnel.
    fn tube_y_max(&self, x: f32, z: f32, r: f32, around: f32) -> f32 {
        let top = self.tube_top(r);
        self.land.min_disc(x, z, around + top) - self.p.roof_min_m - ROOF_SAFETY_M - top
    }

    /// How far a straight tunnel from `a` to `b` must go down at the
    /// worst place to keep its roof. 0 if the roof is thick enough.
    fn line_lowering(&self, a: [f32; 3], b: [f32; 3], r: f32) -> f32 {
        let length = dist2([a[0], a[2]], [b[0], b[2]]);
        let steps = (length / LINE_STEP_M).ceil().max(1.0) as usize;
        let around = LINE_STEP_M + self.p.bend_m;
        let mut worst: f32 = 0.0;
        for i in 1..steps {
            let q = lerp3(a, b, i as f32 / steps as f32);
            let y_max = self.tube_y_max(q[0], q[2], r, around) - self.p.bend_up_m;
            worst = worst.max(q[1] - y_max);
        }
        worst
    }

    /// True if a disc of radius `r` around (x, z) is in the safe part,
    /// where the mouths and the holes in the ground go.
    fn safe_at(&self, x: f32, z: f32, r: f32) -> bool {
        (x * x + z * z).sqrt() + r <= self.safe
    }

    /// True if a disc of radius `r` around (x, z) is in the part where the
    /// rooms and tunnels under the ground can go. It reaches under the
    /// smoke: there is no smoke under the ground.
    fn deep_at(&self, x: f32, z: f32, r: f32) -> bool {
        (x * x + z * z).sqrt() + r <= self.deep
    }

    /// True if a chamber here keeps a gap of `gap` m to all other chambers.
    fn chamber_free(&self, c: [f32; 3], rx: f32, hy: f32, gap: f32) -> bool {
        self.chamber_free_but(c, rx, hy, gap, None)
    }

    /// The same as `chamber_free`, but the chambers of `family` do not count.
    fn chamber_free_but(
        &self,
        c: [f32; 3],
        rx: f32,
        hy: f32,
        gap: f32,
        family: Option<(usize, usize)>,
    ) -> bool {
        self.placed.iter().all(|o| {
            if Some(o.family) == family {
                return true;
            }
            let side = dist2([c[0], c[2]], [o.c[0], o.c[2]]) >= rx + o.rx + gap;
            let above = (c[1] - o.c[1]).abs() >= hy + o.hy + gap;
            side || above
        })
    }

    /// True if no mouth is within `gap` m of the edge of a mouth of
    /// radius `r` at (x, z).
    fn mouth_free(&self, x: f32, z: f32, r: f32, gap: f32) -> bool {
        self.all_mouths
            .iter()
            .all(|m| dist2([m[0], m[1]], [x, z]) >= m[2] + r + gap)
    }

    /// A hillside mouth radius from the size weights.
    fn mouth_radius(&self, rng: &mut Rng) -> f32 {
        let p = self.p;
        let w = match rng.pick(&p.mouth_weights) {
            0 => rng.range(p.crack_width_min_m, p.mouth_width_min_m),
            1 => rng.range(p.mouth_width_min_m, p.mouth_width_max_m),
            _ => rng.range(p.huge_mouth_width_min_m, p.huge_mouth_width_max_m),
        };
        (w * 0.5).min(p.tunnel_width_max_m * 0.5)
    }

    /// The cavern sizes: (half width, half height).
    fn cavern_size(&self, rng: &mut Rng) -> (f32, f32) {
        let p = self.p;
        let w = rng.range(p.cavern_width_min_m, p.cavern_width_max_m);
        let h = rng
            .range(p.cavern_height_min_m, p.cavern_height_max_m)
            .clamp(w * p.chamber_flat_min, w * p.chamber_flat_max)
            .clamp(p.cavern_height_min_m, p.cavern_height_max_m);
        (w * 0.5, h * 0.5)
    }

    /// The chamber sizes: (half width, half height).
    fn chamber_size(&self, rng: &mut Rng, min_width: f32, shrink: f32) -> (f32, f32) {
        let p = self.p;
        let u = rng.f();
        let w_max = (p.chamber_width_max_m * shrink).max(min_width);
        // The size class: a small room, a medium room or a large hall.
        let (lo, hi) = match rng.pick(&p.room_weights) {
            0 => (min_width, p.room_small_max_m),
            1 => (p.room_small_max_m, p.room_large_min_m),
            _ => (p.room_large_min_m, w_max),
        };
        let (lo, hi) = (lo.max(min_width), hi.min(w_max));
        let (lo, hi) = if lo < hi {
            (lo, hi)
        } else {
            (min_width, w_max)
        };
        let w = lo + (hi - lo) * u;
        let h = rng
            .range(p.chamber_height_min_m, p.chamber_height_max_m)
            .clamp(w * p.chamber_flat_min, w * p.chamber_flat_max)
            .clamp(p.chamber_height_min_m, p.chamber_height_max_m);
        (w * 0.5, h * 0.5)
    }

    /// A tunnel radius, most often a small one. It fits the chamber of
    /// half height `hy`.
    fn tunnel_radius(&self, rng: &mut Rng, hy: f32) -> f32 {
        let p = self.p;
        let u = rng.f();
        let w = match rng.pick(&p.tunnel_weights) {
            0 => p.squeeze_width_min_m + (p.tunnel_width_min_m - p.squeeze_width_min_m) * u,
            1 => p.tunnel_width_min_m + (p.gallery_width_min_m - p.tunnel_width_min_m) * u * u,
            _ => p.gallery_width_min_m + (p.tunnel_width_max_m - p.gallery_width_min_m) * u * u,
        };
        (w * 0.5).min(hy * 0.6).max(p.squeeze_width_min_m * 0.5)
    }

    /// The chamber centre height for a wanted floor height. The centre
    /// moves down if the roof is too thin. Gives (centre y, floor y).
    fn chamber_y(&self, x: f32, z: f32, rx: f32, hy: f32, floor_want: f32) -> (f32, f32) {
        let p = self.p;
        let bumps = self.chamber_bumps(hy);
        let top = hy + bumps;
        let ground = self.land.min_disc(x, z, rx + bumps);
        // In whole steps, so a small change of the ground does not move the
        // room (and all that hangs on it).
        let ground = (ground / ROOM_STEP_M).floor() * ROOM_STEP_M;
        let y_max = ground - p.roof_min_m - ROOF_SAFETY_M - top;
        let cy = (floor_want + p.floor_cut * hy).min(y_max);
        (cy, cy - p.floor_cut * hy)
    }
}

/// A place for a hillside mouth.
struct Site {
    x: f32,
    z: f32,
    uphill: [f32; 2],
    key: u32,
    /// The order of the site: the seeded key, divided by the preference
    /// of the world joins (a river below, a steep face). Lower first.
    rank: f64,
    /// A mouth over water, behind a waterfall or on a lake: its largest
    /// radius, and the height that counts as its ground (the cliff is too
    /// steep to read it).
    over: Option<(f32, f32)>,
    front: MouthFront,
}

/// The curtain is at least this wide and this high for a cave behind it, in
/// metres.
const VEIL_WIDE_M: f32 = 7.0;
const VEIL_HIGH_M: f32 = 11.0;
/// The water in front of the cave is nearly level for this far, in metres.
const VEIL_POOL_M: f32 = 12.0;
/// The site of a cave behind a fall is this far over the pool (its floor falls
/// about 0.3 m on the way to the face): the water
/// stays out, and the bear can climb in.
const VEIL_FLOOR_M: f32 = 0.55;
/// The floor of a cave over water falls at most this far on the way to the
/// face, in metres.
const OVER_FALL_M: f32 = 0.4;

/// The places for a mouth behind the curtain of a waterfall, the best falls
/// first. The mouth is in the cliff at the foot of the fall, just over the
/// pool.
fn veil_sites(ctx: &Ctx) -> Vec<Site> {
    let mut sites = Vec::new();
    for f in ctx.land.water.falls.iter().filter(|f| !f.thick) {
        let pts = &f.course.pts;
        // The foot of the cliff: up from the end, the first place where the
        // ground climbs VEIL_HIGH_M in as many metres.
        let Some(i) = (0..pts.len()).rev().find(|&i| {
            let c = &pts[i];
            let up = |m: f32| ctx.land.at(c.x - c.dir[0] * m, c.z - c.dir[1] * m);
            up(VEIL_HIGH_M) - c.water > VEIL_HIGH_M && up(3.0) - c.water > 2.0
        }) else {
            continue;
        };
        let c = &pts[i];
        let wide = 2.0 * c.half;
        if wide < VEIL_WIDE_M {
            continue;
        }
        // The pool: a step of a cascade has none.
        let pool = pts[i..].iter().take(VEIL_POOL_M as usize * 2);
        let level = pool.map(|q| q.water).fold(f32::MAX, f32::min);
        if c.water - level > 2.0 || pts.len() - i < VEIL_POOL_M as usize {
            continue;
        }
        let r = (0.36 * wide).min(4.2);
        let uphill = [-c.dir[0], -c.dir[1]];
        // Up the cliff to the height of the floor (`find_cut` puts the floor
        // 0.45 radii under the site).
        let want = level + VEIL_FLOOR_M + 0.45 * r;
        let Some(s) = (0..40)
            .map(|k| k as f32 * 0.25)
            .find(|s| ctx.land.at(c.x + uphill[0] * s, c.z + uphill[1] * s) >= want)
        else {
            continue;
        };
        let (x, z) = (c.x + uphill[0] * s, c.z + uphill[1] * s);
        if !ctx.safe_at(x, z, 10.0) {
            continue;
        }
        let key = hash2(f.number as i32, 77, ctx.seed ^ 0x0517_E5EE);
        sites.push(Site {
            x,
            z,
            uphill,
            key,
            rank: -f64::from(f.height_m.min(60.0) + wide),
            over: Some((r, want)),
            front: MouthFront::Fall,
        });
    }
    sites.sort_by(|a, b| a.rank.total_cmp(&b.rank).then(a.key.cmp(&b.key)));
    sites
}

/// The cliff over a grotto climbs this far in as many metres, and so does the
/// shore GROTTO_SIDE_M to its left and right: only a bear that swims finds it.
const GROTTO_HIGH_M: f32 = 10.0;
const GROTTO_SIDE_M: f32 = 9.0;
/// The lake in front of it goes at least this far.
const GROTTO_LAKE_M: f32 = 30.0;
/// The samples of a lake that the search reads.
const GROTTO_STEP_M: f32 = 3.0;
const GROTTO_TRIES: usize = 6;
/// The radius of its arch as a part of the height of the cliff 16 m in, and
/// the largest radius.
const GROTTO_ARCH_PART: f32 = 0.38;
const GROTTO_RADIUS_MAX_M: f32 = 7.5;

/// The places for a mouth in a cliff on the shore of a lake, just over the
/// water. The steepest shores come first.
fn grotto_sites(ctx: &Ctx) -> Vec<Site> {
    let (water, land) = (ctx.land.water, &ctx.land);
    let lakes = water.bodies.iter().filter(|b| b.kind == WaterKind::Lake);
    let mut sites = Vec::new();
    for b in lakes {
        let own = |x: f32, z: f32| water.body_at(x, z).is_some_and(|o| o.number == b.number);
        let step = GROTTO_STEP_M as usize;
        for iz in (b.min.1..=b.max.1).step_by(step) {
            for ix in (b.min.0..=b.max.0).step_by(step) {
                let (x, z) = water.world(ix, iz);
                if !own(x, z) || !ctx.safe_at(x, z, 10.0) {
                    continue;
                }
                let (up, _) = land.uphill(x, z);
                // From here to the foot of the cliff.
                let Some(s) = (1..=12)
                    .map(|k| k as f32 * 0.5)
                    .find(|s| !own(x + up[0] * s, z + up[1] * s))
                else {
                    continue;
                };
                let (fx, fz) = (x + up[0] * s, z + up[1] * s);
                let side = [-up[1] * GROTTO_SIDE_M, up[0] * GROTTO_SIDE_M];
                let climb = |t: f32| {
                    let (x, z) = (fx + side[0] * t, fz + side[1] * t);
                    let at = |m: f32| land.at(x + up[0] * m, z + up[1] * m) - b.level;
                    at(GROTTO_HIGH_M).min(at(GROTTO_HIGH_M * 0.5) * 2.0)
                };
                let low = climb(0.0).min(climb(-1.0)).min(climb(1.0));
                let open = (1..=6).all(|k| {
                    let d = k as f32 * GROTTO_LAKE_M / 6.0;
                    own(fx - up[0] * d, fz - up[1] * d)
                });
                let deep = b.level - land.at(fx - up[0] * 6.0, fz - up[1] * 6.0);
                if low < GROTTO_HIGH_M || !open || deep < 0.5 {
                    continue;
                }
                let key = hash2(ix as i32, iz as i32, ctx.seed ^ 0x0517_E5EF);
                // A high cliff has a great arch, which shows from far over the
                // lake.
                let high = land.at(fx + up[0] * 16.0, fz + up[1] * 16.0) - b.level;
                let part = 0.6 + 0.4 * (key % 1000) as f32 / 1000.0;
                let r = (high * GROTTO_ARCH_PART).min(GROTTO_RADIUS_MAX_M) * part;
                let r = r.max(2.4);
                // The floor of a wide mouth falls more on the way to the face.
                let want = b.level + VEIL_FLOOR_M + 0.1 + 0.03 * r + 0.45 * r;
                let Some(s) = (0..24)
                    .map(|k| k as f32 * 0.25)
                    .find(|s| land.at(fx + up[0] * s, fz + up[1] * s) >= want)
                else {
                    continue;
                };
                sites.push(Site {
                    x: fx + up[0] * s,
                    z: fz + up[1] * s,
                    uphill: up,
                    key,
                    rank: -f64::from(low),
                    over: Some((r, want)),
                    front: MouthFront::Lake,
                });
            }
        }
    }
    sites.sort_by(|a, b| a.rank.total_cmp(&b.rank).then(a.key.cmp(&b.key)));
    // One try for each stretch of shore.
    let mut kept: Vec<Site> = Vec::new();
    for s in sites {
        if kept.len() < GROTTO_TRIES && kept.iter().all(|k| dist2([k.x, k.z], [s.x, s.z]) > 40.0) {
            kept.push(s);
        }
    }
    kept
}

/// The preference of a hillside site (world joins, 2026-12-20): a river
/// below the mouth makes a spring, a steep face makes a mouth in a
/// cliff. Gives the factor 1 + weights.
fn site_preference(ctx: &Ctx, x: f32, z: f32, uphill: [f32; 2], slope: f32) -> f32 {
    let p = ctx.p;
    let ground = ctx.land.at(x, z);
    let river = p.spring_site_weight > 0.0
        && crate::joins::river_near(
            ctx.land.water,
            x,
            z,
            p.spring_reach_m * 0.45,
            |c, dx, dz| {
                let d = (dx * dx + dz * dz).sqrt().max(1e-3);
                c.foam <= 0.5
                    && c.level < ground - 2.0
                    && d > 16.0
                    && -(dx * uphill[0] + dz * uphill[1]) / d > 0.3
            },
        )
        .is_some();
    let span = (p.hill_slope_max - p.hill_slope_min).max(1e-3);
    let cliff = ((slope - p.hill_slope_min) / span).clamp(0.0, 1.0);
    1.0 + if river { p.spring_site_weight } else { 0.0 } + p.cliff_site_weight * cliff
}

fn find_sites(ctx: &Ctx) -> Vec<Site> {
    let p = ctx.p;
    let n = (ctx.safe / SITE_STEP_M).floor() as i32;
    let mut sites = Vec::new();
    for iz in -n..=n {
        for ix in -n..=n {
            let (x, z) = (ix as f32 * SITE_STEP_M, iz as f32 * SITE_STEP_M);
            if !ctx.safe_at(x, z, 10.0) {
                continue;
            }
            let (up, slope) = ctx.land.uphill(x, z);
            if slope < p.hill_slope_min || slope > p.hill_slope_max {
                continue;
            }
            // A real hill behind the mouth, not a small bank.
            let h0 = ctx.land.at(x, z);
            let behind = ctx.land.at(x + up[0] * 40.0, z + up[1] * 40.0);
            if behind - h0 < 12.0 {
                continue;
            }
            let key = hash2(ix, iz, ctx.seed ^ 0x0517_E5ED);
            let rank = key as f64 / site_preference(ctx, x, z, up, slope) as f64;
            sites.push(Site {
                x,
                z,
                uphill: up,
                key,
                rank,
                over: None,
                front: MouthFront::Ground,
            });
        }
    }
    sites.sort_by(|a, b| a.rank.total_cmp(&b.rank).then(a.key.cmp(&b.key)));
    sites
}

/// How often a planet has great halls, where its rock goes into water at once.
const HALLS_CHANCE: f32 = 0.45;

/// The great halls of a planet with a geology: a shorter throat.
fn great_halls(p: &CaveParams) -> CaveParams {
    CaveParams {
        systems_min: 1,
        systems_max: 1,
        hall_way_m: (18.0, 80.0),
        // No long straight view: a way winds round the hard rock.
        bend_m: 34.0,
        bend_wavelength_m: 42.0,
        segment_m: 5.0,
        ..p.clone()
    }
}

/// The caves behind a waterfall and in the shore of a lake: a few small rooms,
/// not a system of halls.
fn hidden_caves(p: &CaveParams) -> CaveParams {
    CaveParams {
        hall_way_m: (12.0, 40.0),
        bend_m: 26.0,
        bend_wavelength_m: 34.0,
        segment_m: 5.0,
        link_way_min_m: 14.0,
        depth_min_m: 18.0,
        depth_max_m: 80.0,
        link_drop_m: 30.0,
        hall_width_min_m: 18.0,
        chamber_width_min_m: 14.0,
        chamber_width_max_m: 44.0,
        chamber_height_min_m: 7.0,
        chamber_height_max_m: 26.0,
        room_small_max_m: 22.0,
        room_large_min_m: 34.0,
        tier_min_m: 3.0,
        tier_max_m: 10.0,
        cavern_chance: 0.0,
        lobes_max: 2,
        drop_chance: 0.0,
        sinkhole_chance: 0.25,
        extra_mouth_reach_m: 140.0,
        entrance_weights: [0.4, 0.4, 0.2, 0.0, 0.0, 0.0, 0.0, 0.0],
        ..p.clone()
    }
}

/// Makes all systems of a zone. Gives the systems, the number of roof
/// faults and the places for water hooks.
pub(crate) fn build(
    zone: &Zone,
    safe: f32,
    deep: f32,
    p: &CaveParams,
) -> (Vec<CaveSystem>, usize, Vec<HookDraft>) {
    // A planet with a geology has many kinds of caves (`kinds/`). The plan of
    // this file is then only one of them.
    let planet = zone.geology.as_ref();
    let (old, hidden) = (great_halls(p), hidden_caves(p));
    let all_p = p;
    let p = if planet.is_some() { &old } else { p };
    let (sx, sz) = zone.start_point();
    let mut ctx = Ctx {
        land: Land {
            h: &zone.heights,
            water: &zone.water,
            half: zone.heights.world_size() * 0.5,
        },
        p,
        seed: zone.seed ^ 0xCA7E_0000,
        safe,
        deep,
        start: [sx, sz],
        placed: Vec::new(),
        mouths: Vec::new(),
        all_mouths: Vec::new(),
    };
    let sites = find_sites(&ctx);
    let mut used = vec![false; sites.len()];
    let mut rng = Rng::new(ctx.seed, -1);
    let span = p.systems_max.saturating_sub(p.systems_min) + 1;
    let want = (p.systems_min + rng.below(span)) as usize;
    let want = match (planet, all_p.only_kind) {
        (None, _) => want,
        (Some(_), Some(kind)) => (kind == CaveKind::Halls) as usize,
        (Some(g), None) => (rng.f() < HALLS_CHANCE * (0.4 + g.rock.soluble())) as usize,
    };
    let mut systems = Vec::new();
    let mut hooks = Vec::new();
    let mut faults = 0;
    // Many sites are refused: a mouth there would be a long trench.
    for attempt in 0..want * 16 {
        if systems.len() >= want {
            break;
        }
        // The first free site in key order. The first system takes a
        // site near the start point if the zone has one.
        let free = |near: bool, ctx: &Ctx, used: &[bool]| {
            (0..sites.len()).find(|&i| {
                let s = &sites[i];
                let d = dist2([s.x, s.z], ctx.start);
                !used[i]
                    && d >= p.start_clear_m
                    && (!near || d <= p.near_mouth_m)
                    && ctx
                        .mouths
                        .iter()
                        .all(|m| dist2(*m, [s.x, s.z]) >= p.system_spacing_m)
                    && ctx.mouth_free(s.x, s.z, 0.0, 30.0)
            })
        };
        let found = if systems.is_empty() {
            free(true, &ctx, &used).or_else(|| free(false, &ctx, &used))
        } else {
            free(false, &ctx, &used)
        };
        let Some(i) = found else { break };
        used[i] = true;
        let index = systems.len();
        // The numbers come from the place of the mouth, not from the number
        // of the try: the same mouth gives the same system.
        let mut srng = Rng::new(ctx.seed ^ sites[i].key, 1000);
        let saved = ctx.placed.len();
        let saved_mouths = ctx.all_mouths.len();
        let saved_used = used.clone();
        match build_system(&mut ctx, &sites, &mut used, i, index, attempt, &mut srng) {
            Some((system, f, h)) => {
                ctx.mouths.push([sites[i].x, sites[i].z]);
                faults += f;
                systems.push(system);
                hooks.extend(h);
            }
            None => {
                ctx.placed.truncate(saved);
                ctx.all_mouths.truncate(saved_mouths);
                used = saved_used;
                used[i] = true;
            }
        }
    }
    // The caves behind the falls and in the shores come last: the other
    // systems stay as they are.
    let p = if planet.is_some() { &hidden } else { p };
    ctx.p = p;
    let fronts = if all_p.only_kind.is_some() {
        &[][..]
    } else {
        &[MouthFront::Fall, MouthFront::Lake][..]
    };
    for &front in fronts {
        let (most, mut sites) = match front {
            MouthFront::Fall if p.veils_max > 0 => (p.veils_max, veil_sites(&ctx)),
            MouthFront::Lake if p.grottos_max > 0 => (p.grottos_max, grotto_sites(&ctx)),
            _ => continue,
        };
        let veils = sites.len();
        // Such a cave can have another way out on an open hillside.
        sites.extend(find_sites(&ctx));
        let mut used = vec![false; sites.len()];
        let mut left = most;
        for i in 0..veils {
            let s = &sites[i];
            if left == 0 {
                break;
            }
            if !ctx.mouth_free(s.x, s.z, 0.0, 30.0) {
                continue;
            }
            let index = systems.len();
            let (saved, saved_mouths) = (ctx.placed.len(), ctx.all_mouths.len());
            // Some seeds of the system fit under the river, others do not.
            for t in 0..6 {
                let mut srng = Rng::new(ctx.seed ^ s.key ^ t, 1000);
                let attempt = want * 16 + i;
                let made = build_system(&mut ctx, &sites, &mut used, i, index, attempt, &mut srng);
                if let Some((system, f, h)) = made {
                    ctx.mouths.push([s.x, s.z]);
                    faults += f;
                    systems.push(system);
                    hooks.extend(h);
                    left -= 1;
                    break;
                }
                ctx.placed.truncate(saved);
                ctx.all_mouths.truncate(saved_mouths);
            }
        }
    }
    if let Some(g) = planet {
        kinds::build(zone, g, safe, deep, all_p, &ctx.all_mouths, &mut systems);
    }
    let ways: Vec<_> = systems.iter().flat_map(|s| ways_of(&s.edges)).collect();
    for s in &mut systems {
        free_the_ways(p, &mut s.rocks, &ways);
    }
    (systems, faults, hooks)
}

/// A dug entrance: the path from the outer end, the inner end, the
/// ground height at the mouth and the cut in front of it, if it has one.
struct Entry {
    path: Vec<[f32; 3]>,
    inner: [f32; 3],
    ground: f32,
    cut: Option<MouthCut>,
}

/// Finds the cut in front of a hillside mouth: the face is the first
/// place uphill of the site where the hill stands `lip` over the top of
/// the tunnel, and the floor goes out from the foot of the face until it
/// meets the slope. Gives the cut and the distance from the site to the
/// face, or `None` on ground too gentle for a face.
fn find_cut(ctx: &Ctx, site: &Site, r0: f32, y_c: f32) -> Option<(MouthCut, f32)> {
    let p = ctx.p;
    let up = site.uphill;
    let at = |s: f32| ctx.land.at(site.x + up[0] * s, site.z + up[1] * s);
    let lip = (p.mouth_lip_part * r0).max(p.mouth_lip_min_m);
    let steps = p.mouth_cut_max_m.max(0.0).floor() as i32;
    let face = (0..=steps)
        .map(|j| j as f32)
        .find(|&s| at(s) >= y_c - p.entry_descent * s + r0 + lip)?;
    // The floor is a little above the bottom of the round tunnel, so the
    // tunnel floor and the cut floor meet with no step.
    let floor = y_c - p.entry_descent * face - 0.8 * r0;
    let length = (1..=120)
        .map(|j| j as f32)
        .find(|&k| at(face - k) <= floor + 0.3)?;
    let front = face - length;
    if !ctx.safe_at(site.x + up[0] * front, site.z + up[1] * front, r0 + 10.0) {
        return None;
    }
    let w = r0 * p.mouth_cut_width_part + 1.0;
    let side = [-up[1], up[0]];
    let mut top = floor;
    for j in 0..=8 {
        let s = face - length * j as f32 / 8.0;
        for f in [-1.0, 0.0, 1.0] {
            let x = site.x + up[0] * s + side[0] * w * f;
            let z = site.z + up[1] * s + side[1] * w * f;
            top = top.max(ctx.land.at(x, z));
        }
    }
    let cut = MouthCut {
        back: [site.x + up[0] * face, floor, site.z + up[1] * face],
        out: [-up[0], -up[1]],
        length_m: length,
        half_width_m: w,
        top_y: top + 4.0,
    };
    Some((cut, face))
}

/// Digs the entrance of a hillside mouth into the hill, until the rock
/// above it is thick. Where the slope is steep enough, the entrance
/// starts at the face of a cut, so it opens in rock with rock over it.
fn dig_entry(ctx: &Ctx, site: &Site, r0: f32) -> Option<Entry> {
    let p = ctx.p;
    let k = p.smooth_m;
    let ground = match site.over {
        // `want` was for the largest radius.
        Some((most, want)) => want - 0.45 * (most - r0),
        None => ctx.land.at(site.x, site.z),
    };
    let up = site.uphill;
    let mut y_c = ground + 0.35 * r0;
    let mut found = find_cut(ctx, site, r0, y_c);
    if let Some((most, want)) = site.over {
        // The floor falls on the way to the face. Where the face is far in,
        // the way starts higher, so the water in front stays out.
        let least = want - 0.45 * most - OVER_FALL_M;
        for _ in 0..3 {
            let Some((cut, _)) = &found else { break };
            if cut.back[1] >= least {
                break;
            }
            y_c += least - cut.back[1] + 0.05;
            found = find_cut(ctx, site, r0, y_c);
        }
    }
    // The tunnel starts 1 m out from the face of the cut, or (with no
    // cut) one radius down the slope from the site.
    let front = found.as_ref().map(|(cut, face)| face - cut.length_m);
    let (start, cut) = match found {
        Some((cut, face)) => (face - 1.0, Some(cut)),
        None => (-r0, None),
    };
    let y0 = y_c - p.entry_descent * start.max(0.0);
    let out = [site.x + up[0] * start, y0, site.z + up[1] * start];
    let mut path = vec![out];
    let base = start.max(0.0);
    // The way in has no rock over it from the front of the cut to the place
    // where the hill covers the tunnel. A long one is a trench, not a cave.
    let front = front.unwrap_or(start);
    let open_to = (0..)
        .map(|j| start + j as f32)
        .take_while(|s| s - front <= p.mouth_open_widths * 2.0 * r0)
        .find(|s| {
            let (x, z) = (site.x + up[0] * s, site.z + up[1] * s);
            ctx.land.at(x, z) > y_c - p.entry_descent * s.max(0.0) + r0
        });
    open_to?;
    let mut in_the_hill = false;
    for j in 1..=24 {
        let s = base + j as f32 * 8.0;
        let q = [
            site.x + up[0] * s,
            y_c - p.entry_descent * s,
            site.z + up[1] * s,
        ];
        if !ctx.deep_at(q[0], q[2], r0 + 10.0) {
            return None;
        }
        path.push(q);
        // The same top of the air as the tunnel that goes on from here.
        let top = ctx.tube_top(r0).max(r0 + ctx.noise_of(r0) + k);
        let roof = ctx.land.min_disc(q[0], q[2], 8.0 + top) - (q[1] + top);
        if j >= 2 && roof >= p.roof_min_m + ROOF_SAFETY_M {
            return Some(Entry {
                path,
                inner: q,
                ground,
                cut,
            });
        }
        // Once the hill covers the tunnel, it must stay covered. Without
        // this test a tunnel under a ridge came out in the gorge behind it
        // and went into the next wall, with no mouth on either side.
        if in_the_hill && roof <= 0.0 {
            return None;
        }
        in_the_hill |= roof > 0.0;
    }
    None
}

/// Puts a hillside mouth with its entrance into the draft. Gives the
/// node at the inner end of the entrance.
fn add_entry(
    ctx: &mut Ctx,
    d: &mut Draft,
    site: &Site,
    r0: f32,
    entry: Entry,
    index: usize,
) -> usize {
    let Entry {
        path,
        inner,
        ground,
        cut,
    } = entry;
    let mouth_node = d.joint(path[0], r0);
    let entry = d.joint(inner, r0);
    d.plans.push(Plan {
        a: mouth_node,
        b: entry,
        ra: r0,
        rb: r0,
        kind: EdgeKind::Tunnel,
        fixed: true,
        optional: false,
        step: d.step,
        path,
    });
    let mut exempt = dist2([site.x, site.z], [inner[0], inner[2]]) + ctx.tube_top(r0) + 2.0;
    // The water of a mouth with a cut leaves from the foot of its face.
    let mut from = [site.x, ground + 1.0, site.z];
    if let Some(c) = cut {
        let front = [
            c.back[0] + c.out[0] * c.length_m,
            c.back[2] + c.out[1] * c.length_m,
        ];
        let reach =
            dist2([site.x, site.z], front).max(dist2([site.x, site.z], [c.back[0], c.back[2]]));
        exempt = exempt.max(reach + c.half_width_m + 2.0);
        from = [c.back[0], c.back[1] + 1.0, c.back[2]];
        d.cuts.push(c);
    }
    d.mouths.push(Mouth {
        pos: [site.x, ground, site.z],
        kind: MouthKind::Hillside,
        radius_m: r0,
        node: mouth_node,
        facing: site.uphill,
        exempt_radius_m: exempt,
        front: site.front,
    });
    ctx.all_mouths.push([site.x, site.z, r0]);
    // Water from the cave can leave over the lip and down the slope.
    let up = site.uphill;
    if site.over.is_some() {
        // This mouth has its water already.
        return entry;
    }
    d.hooks.push(HookDraft {
        kind: HookKind::Spring,
        system: index,
        from,
        to: [site.x - up[0] * (r0 + 8.0), site.z - up[1] * (r0 + 8.0)],
        width_m: r0 * 1.2,
        mouth: Some(d.mouths.len() - 1),
    });
    entry
}

/// Makes one system from a hillside site. Gives `None` if it does not fit.
fn build_system(
    ctx: &mut Ctx,
    sites: &[Site],
    used: &mut [bool],
    site_index: usize,
    index: usize,
    attempt: usize,
    rng: &mut Rng,
) -> Option<(CaveSystem, usize, Vec<HookDraft>)> {
    let p = ctx.p;
    let site = &sites[site_index];
    let mut d = Draft::default();
    let k = p.smooth_m;

    // 1 and 2: the mouth and the entrance.
    let r0 = ctx.mouth_radius(rng);
    let r0 = match site.over {
        // The arch over a lake is as large as its cliff can hold.
        Some((most, _)) if site.front == MouthFront::Lake => most,
        Some((most, _)) => r0.clamp(2.2, most),
        None if ctx.land.wet(site.x, site.z, r0) => return None,
        None => r0,
    };
    let dug = dig_entry(ctx, site, r0)?;
    let (inner, ground) = (dug.inner, dug.ground);
    let entry = add_entry(ctx, &mut d, site, r0, dug, index);
    let up = site.uphill;
    let top_y = ground;
    let depth = rng.range(p.depth_min_m + 5.0, p.depth_max_m - 10.0);
    let rng = &*rng;
    let bottom = top_y - depth;
    // No air goes deeper than this (the depth rule of the system).
    let deepest = top_y - p.depth_max_m + 2.0;

    // 3: the hall.
    let mut hall = None;
    let mut best: Option<(f32, [f32; 3], f32, f32, f32, f32)> = None;
    for attempt in 0..24 {
        let rng = &mut rng.fork(100 + attempt);
        let shrink = if attempt < 12 { 1.0 } else { 0.6 };
        let (rx, hy) = ctx.chamber_size(rng, p.hall_width_min_m, shrink);
        let rt = ctx.tunnel_radius(rng, hy).max(r0 * 0.8);
        let dir = rotate(up, rng.range(-1.2, 1.2));
        let length = rng.range(p.hall_way_m.0, p.hall_way_m.1);
        let door_xz = [inner[0] + dir[0] * length, inner[2] + dir[1] * length];
        let c_xz = [
            door_xz[0] + dir[0] * 0.7 * rx,
            door_xz[1] + dir[1] * 0.7 * rx,
        ];
        let noise = (p.chamber_noise_part * hy).min(p.noise_max_m);
        if !ctx.deep_at(c_xz[0], c_xz[1], rx + noise + k + 2.0) {
            continue;
        }
        let floor_want = inner[1] - r0 - p.walk_slope * 0.8 * length;
        let (cy, floor_y) = ctx.chamber_y(c_xz[0], c_xz[1], rx, hy, floor_want);
        if floor_y < bottom || !ctx.chamber_free([c_xz[0], cy, c_xz[1]], rx, hy, 15.0) {
            continue;
        }
        let door = [door_xz[0], floor_y + rt, door_xz[1]];
        let lower = ctx.line_lowering(inner, door, rt.max(r0));
        let slope = ((inner[1] - r0) - floor_y + lower) / length;
        if slope < 0.0 {
            continue;
        }
        if slope <= p.walk_slope && lower <= 0.0 {
            hall = Some(([c_xz[0], cy, c_xz[1]], rx, hy, floor_y, rt));
            break;
        }
        if slope <= p.steep_slope && best.is_none_or(|b| slope < b.0) {
            best = Some((slope, [c_xz[0], cy, c_xz[1]], rx, hy, floor_y, rt));
        }
    }
    let (hc, hrx, hhy, hfloor, hrt) = hall.or(best.map(|b| (b.1, b.2, b.3, b.4, b.5)))?;
    let hall_node = d.chamber(hc, hrx, hhy, hfloor);
    d.tags.push((hall_node, 0));
    ctx.placed.push(Placed {
        c: hc,
        rx: hrx,
        hy: hhy,
        family: (attempt, hall_node),
    });
    let hall_dir = {
        let v = [hc[0] - inner[0], hc[2] - inner[2]];
        let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-3);
        [v[0] / l, v[1] / l]
    };
    let hall_door = d.joint(
        [
            hc[0] - hall_dir[0] * 0.7 * hrx,
            hfloor + hrt,
            hc[2] - hall_dir[1] * 0.7 * hrx,
        ],
        hrt,
    );
    d.link(entry, hall_door, r0, hrt, EdgeKind::Tunnel);
    d.link(hall_door, hall_node, hrt, hrt, EdgeKind::Inside);

    // 4: the chain of chambers down to the bottom. One of them can be
    // the cavern.
    let drop = hfloor - bottom;
    let links = ((drop / p.link_drop_m).ceil() as usize).clamp(1, 4);
    // The cavern comes early in the chain more often, so a drop hole
    // into it is not too long a fall.
    let cavern_at = {
        let rng = &mut rng.fork(200);
        let u = rng.f();
        (rng.f() < p.cavern_chance).then_some(1 + ((u * u) * links as f32) as usize)
    };
    let mut prev = hall_node;
    for i in 1..=links {
        let floor_want = hfloor + (bottom - hfloor) * (i as f32 / links as f32);
        let pc = d.nodes[prev];
        let mut made = None;
        for attempt in 0..40 {
            let rng = &mut rng.fork(1000 * i as i32 + attempt);
            let cavern = cavern_at == Some(i) && attempt < 20;
            let shrink = 1.0 - ((attempt % 20) / 8) as f32 * 0.25;
            let (rx, hy) = if cavern {
                ctx.cavern_size(rng)
            } else {
                ctx.chamber_size(rng, p.chamber_width_min_m, shrink)
            };
            let rt = ctx.tunnel_radius(rng, hy.min(pc.half_height_m));
            let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
            let fall = pc.floor_y - floor_want;
            let mut length = (fall / rng.range(0.35, p.steep_slope)).clamp(p.link_way_min_m, 300.0);
            if cavern {
                // A cavern needs room beside the chamber before it.
                length = length.max(0.3 * (pc.radius_m + rx) + 20.0);
            }
            let door_a_xz = [
                pc.pos[0] + dir[0] * 0.7 * pc.radius_m,
                pc.pos[2] + dir[1] * 0.7 * pc.radius_m,
            ];
            let door_b_xz = [
                door_a_xz[0] + dir[0] * length,
                door_a_xz[1] + dir[1] * length,
            ];
            let c_xz = [
                door_b_xz[0] + dir[0] * 0.7 * rx,
                door_b_xz[1] + dir[1] * 0.7 * rx,
            ];
            let noise = (p.chamber_noise_part * hy).min(p.noise_max_m);
            if !ctx.deep_at(c_xz[0], c_xz[1], rx + noise + k + 2.0) {
                continue;
            }
            let (cy, floor_y) = ctx.chamber_y(c_xz[0], c_xz[1], rx, hy, floor_want);
            let sink_limit = if cavern { 160.0 } else { 40.0 };
            let low_limit = if cavern { deepest + 4.0 } else { bottom - 1.0 };
            if floor_y < low_limit || floor_want - floor_y > sink_limit {
                continue;
            }
            if !ctx.chamber_free([c_xz[0], cy, c_xz[1]], rx, hy, 15.0) {
                continue;
            }
            let a = [door_a_xz[0], pc.floor_y + rt, door_a_xz[1]];
            let b = [door_b_xz[0], floor_y + rt, door_b_xz[1]];
            let slope = (a[1] - b[1]) / length;
            if slope > p.steep_slope * 1.15 {
                continue;
            }
            let lower = ctx.line_lowering(a, b, rt);
            if lower > 25.0 || b[1] - lower < low_limit {
                continue;
            }
            made = Some(([c_xz[0], cy, c_xz[1]], rx, hy, floor_y, rt, a, b, cavern));
            break;
        }
        let (c, rx, hy, floor_y, rt, a, b, cavern) = made?;
        let node = d.chamber(c, rx, hy, floor_y);
        d.tags.push((node, i as i32));
        d.step = i as i32;
        if cavern {
            d.cavern = Some(node);
        }
        ctx.placed.push(Placed {
            c,
            rx,
            hy,
            family: (attempt, node),
        });
        let da = d.joint(a, rt);
        let db = d.joint(b, rt);
        d.link(prev, da, rt, rt, EdgeKind::Inside);
        d.link(da, db, rt, rt, EdgeKind::Tunnel);
        d.link(db, node, rt, rt, EdgeKind::Inside);
        prev = node;
    }

    // 5: the lobes of the chambers.
    for ci in d.chambers.clone() {
        d.step = 100 + d.tag(ci);
        let rng = &mut rng.fork(10_000 + d.tag(ci));
        add_lobes(ctx, &mut d, rng, ci, attempt, deepest, index);
    }

    // 6: side tunnels (some high on a wall), loops, more mouths,
    // sinkholes and the drop hole.
    let branches = rng.fork(300).below(p.branch_max + 1);
    for i in 0..branches as i32 {
        d.step = 200 + i;
        add_branch(ctx, &mut d, &mut rng.fork(310 + i), bottom, index);
    }
    for i in 0..p.links_max as i32 {
        d.step = 300 + i;
        let rng = &mut rng.fork(400 + i);
        if rng.f() < p.loop_chance {
            add_link(ctx, &mut d, rng);
        }
    }
    // The first mouth is made; the weights give the rest. A try that
    // finds no free site is tried again, a few times.
    let extra = rng.fork(500).pick(&p.entrance_weights) as u32;
    // In behind the waterfall, and out on the other side of the hill.
    let extra = extra.max(site.over.is_some() as u32);
    let mut made = 0;
    for i in 0..extra as i32 * 3 {
        if made >= extra {
            break;
        }
        d.step = 400 + i;
        let rng = &mut rng.fork(510 + i);
        made += add_extra_mouth(ctx, &mut d, rng, sites, used, bottom, index) as u32;
    }
    if rng.fork(600).f() < p.drop_chance {
        // The cavern first, then the other big rooms, widest first.
        let mut rooms: Vec<usize> = d
            .rooms()
            .into_iter()
            .filter(|&r| d.nodes[r].radius_m * 2.0 >= p.drop_room_min_m)
            .collect();
        rooms.sort_by(|&a, &b| {
            (Some(b) == d.cavern)
                .cmp(&(Some(a) == d.cavern))
                .then(d.nodes[b].radius_m.total_cmp(&d.nodes[a].radius_m))
        });
        // A system under high, steep ground gets a longer fall when no
        // short one fits (a second try with the far limits).
        'drop: for far in [false, true] {
            for &r in rooms.iter().take(4) {
                let rng = &mut rng.fork(610 + 1000 * far as i32 + 10_000 * d.tag(r));
                add_drop(ctx, &mut d, rng, r, index, far);
                if d.drop.is_some() {
                    break 'drop;
                }
            }
        }
    }
    let sinks = {
        let rng = &mut rng.fork(700);
        let n = 1 + rng.below(p.sinkholes_max.max(1));
        if rng.f() < p.sinkhole_chance {
            n
        } else {
            0
        }
    };
    for i in 0..sinks.min(p.sinkholes_max) as i32 {
        let rng = &mut rng.fork(710 + i);
        let (lo, hi) = match rng.pick(&p.sinkhole_weights) {
            0 => (p.drop_width_min_m, p.shaft_width_min_m),
            1 => (p.shaft_width_min_m, p.shaft_width_max_m),
            _ => (p.pit_width_min_m, p.pit_width_max_m),
        };
        add_sinkhole(ctx, &mut d, rng, bottom, lo, hi, index);
    }

    // 7: the floors, the rock forms and the hollows.
    for ci in d.rooms() {
        let w = d.nodes[ci].radius_m * 2.0;
        let size = (w / 120.0).clamp(0.25, 1.0);
        let rng = &mut rng.fork(20_000 + d.tag(ci));
        d.nodes[ci].relief_m = match rng.pick(&p.floor_weights) {
            0 => 0.0,
            1 => p.rolling_relief_m * rng.range(0.6, 1.0) * size,
            _ => p.broken_relief_m * rng.range(0.6, 1.0) * size,
        };
    }
    for ci in d.rooms() {
        let rng = &mut rng.fork(30_000 + d.tag(ci));
        add_stairs(ctx, &mut d, rng, ci);
    }
    for ci in d.rooms() {
        let tag = d.tag(ci);
        add_mesas(ctx, &mut d, &mut rng.fork(40_000 + tag), ci);
        add_high_bridges(ctx, &mut d, &mut rng.fork(50_000 + tag), ci);
        add_bridges(ctx, &mut d, &mut rng.fork(60_000 + tag), ci);
        add_rocks(ctx, &mut d, &mut rng.fork(70_000 + tag), ci);
        add_giants(ctx, &mut d, &mut rng.fork(170_000 + tag), ci);
    }
    // The depth rule counts from the highest mouth, so a hillside mouth
    // above the first one raises the limit for the hollows.
    let high_mouth = d.mouths.iter().map(|m| m.pos[1]).fold(top_y, f32::max);
    let deepest = deepest.max(high_mouth - p.depth_max_m + 2.0);
    for ci in d.rooms() {
        let tag = d.tag(ci);
        add_chimneys(ctx, &mut d, &mut rng.fork(80_000 + tag), ci);
        add_potholes(ctx, &mut d, &mut rng.fork(90_000 + tag), ci, deepest, index);
    }
    for ci in d.chambers.clone() {
        let rng = &mut rng.fork(100_000 + d.tag(ci));
        add_alcoves(ctx, &mut d, rng, ci, attempt, deepest);
    }

    // 8: bend the tunnels and keep their roofs.
    let sys_seed = hash2(site.key as i32, 77, ctx.seed);
    let mut edges = Vec::new();
    let mut faults = 0;
    let mut before = std::collections::BTreeMap::new();
    for plan in &d.plans {
        // The place of the tunnel in its step, not in the full list.
        let n = before.entry(plan.step).or_insert(0);
        *n += 1;
        let noise_seed = hash2(plan.step * 100 + *n, 5, sys_seed);
        let (path, radii) = if plan.kind == EdgeKind::Inside {
            (plan.path.clone(), vec![plan.ra, plan.rb])
        } else if plan.fixed {
            let n = plan.path.len();
            let radii = (0..n)
                .map(|j| plan.ra + (plan.rb - plan.ra) * j as f32 / (n - 1).max(1) as f32)
                .collect();
            (plan.path.clone(), radii)
        } else {
            let (bent, radii0) = bend(ctx, plan, noise_seed);
            // A wide tunnel that cannot keep its roof gets narrower in
            // its middle (its ends belong to the nodes).
            let mut best = None;
            for scale in [1.0_f32, 0.75, 0.55] {
                let n = radii0.len();
                let radii: Vec<f32> = radii0
                    .iter()
                    .enumerate()
                    .map(|(j, &r)| {
                        if j == 0 || j + 1 == n {
                            r
                        } else {
                            (r * scale).max(p.squeeze_width_min_m * 0.5)
                        }
                    })
                    .collect();
                let mut path = bent.clone();
                let f = keep_roof(ctx, &mut path, &radii, bottom);
                let done = f == 0;
                if best.as_ref().is_none_or(|b: &(usize, _, _)| f < b.0) {
                    best = Some((f, path, radii));
                }
                if done {
                    break;
                }
            }
            let (f, path, radii) = best.expect("one try");
            if f > 0 && plan.optional {
                continue;
            }
            faults += f;
            (path, radii)
        };
        let length_m = path
            .windows(2)
            .map(|w| {
                let v = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
            })
            .sum();
        edges.push(CaveEdge {
            a: plan.a,
            b: plan.b,
            radius_start_m: plan.ra,
            radius_end_m: plan.rb,
            noise_seed,
            kind: plan.kind,
            path,
            radii,
            length_m,
            own: false,
        });
    }
    let mut nodes = d.nodes;
    let (lowest, highest) = measure(p, &mut nodes, &edges, &d.mouths, &d.voids);
    let lobes = d.lobes.iter().map(|l| l.0).collect();
    Some((
        CaveSystem {
            index,
            key: hash2(site.key as i32, 78, ctx.seed),
            nodes,
            edges,
            mouths: d.mouths,
            rocks: d.rocks,
            voids: d.voids,
            cuts: d.cuts,
            lobes,
            cavern: d.cavern,
            drop: d.drop,
            lowest_y: lowest,
            highest_y: highest,
            extra: Default::default(),
            kind: CaveKind::Halls,
            air: Vec::new(),
            stones: Vec::new(),
        },
        faults,
        d.hooks,
    ))
}

/// The last step of all kinds of systems: writes the distance to the nearest
/// mouth in each node, and gives the lowest and the highest cave air.
pub(super) fn measure(
    p: &CaveParams,
    nodes: &mut [CaveNode],
    edges: &[CaveEdge],
    mouths: &[Mouth],
    voids: &[CaveVoid],
) -> (f32, f32) {
    // The distance to the nearest mouth for each node (Dijkstra).
    for m in mouths {
        nodes[m.node].mouth_path_m = 0.0;
    }
    let mut done = vec![false; nodes.len()];
    loop {
        let next = (0..nodes.len())
            .filter(|&i| !done[i] && nodes[i].mouth_path_m.is_finite())
            .min_by(|&a, &b| nodes[a].mouth_path_m.total_cmp(&nodes[b].mouth_path_m));
        let Some(i) = next else { break };
        done[i] = true;
        for e in edges {
            let other = if e.a == i {
                e.b
            } else if e.b == i {
                e.a
            } else {
                continue;
            };
            let w = match e.kind {
                EdgeKind::Tunnel => e.length_m,
                EdgeKind::Shaft => e.length_m * p.shaft_light_scale,
                EdgeKind::Inside => e.length_m * 0.5,
            };
            let via = nodes[i].mouth_path_m + w;
            if via < nodes[other].mouth_path_m {
                nodes[other].mouth_path_m = via;
            }
        }
    }

    let mut lowest = f32::INFINITY;
    let mut highest = f32::NEG_INFINITY;
    for n in nodes.iter() {
        if n.kind == NodeKind::Chamber {
            lowest = lowest.min(n.floor_y);
            highest = highest.max(n.pos[1] + n.half_height_m);
        }
    }
    for e in edges {
        if e.kind == EdgeKind::Inside {
            continue;
        }
        for (q, r) in e.path.iter().zip(&e.radii) {
            lowest = lowest.min(q[1] - r);
            highest = highest.max(q[1] + r);
        }
    }
    for v in voids {
        lowest = lowest.min(v.base[1]);
        highest = highest.max(v.base[1] + v.height_m);
    }
    (lowest, highest)
}

/// Gives the floor (y) and the half width of the air of a chamber at
/// a horizontal distance `t` (a part of its half width) from its centre:
/// (floor, roof). The roof is the top of the ball without the bumps.
fn room_span(c: &CaveNode, t: f32) -> (f32, f32) {
    let roof = c.pos[1] + c.half_height_m * (1.0 - t * t).max(0.0).sqrt();
    (c.floor_y, roof)
}

/// Adds the lobes of the chamber `ci`: shelves, pits and bulges.
fn add_lobes(
    ctx: &mut Ctx,
    d: &mut Draft,
    rng: &mut Rng,
    ci: usize,
    attempt: usize,
    deepest: f32,
    index: usize,
) {
    let p = ctx.p;
    let c = d.nodes[ci];
    let k = p.smooth_m;
    let max = if c.radius_m < 30.0 {
        p.lobes_max.min(1)
    } else if c.radius_m * 2.0 >= p.cavern_width_min_m {
        p.lobes_max + 2
    } else {
        p.lobes_max
    };
    let count = rng.below(max + 1);
    let r_min = p.chamber_width_min_m * 0.5;
    for li in 0..count as i32 {
        for t in 0..6 {
            let rng = &mut rng.fork(10 * li + t);
            let kind = rng.pick(&p.lobe_weights);
            let rx = (c.radius_m * rng.range(0.35, 0.65)).max(r_min);
            let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
            // A pit is a hole in the floor with its wall at the middle
            // height of its ball, so the edge is steep. A shelf has its
            // floor near the middle height of the chamber, where the
            // chamber wall is steep.
            let (hy, floor_want, off) = match kind {
                0 => {
                    let depth = rng.range(p.tier_min_m, p.tier_max_m);
                    let hy = (depth / p.floor_cut)
                        .min(rx * p.chamber_flat_max)
                        .max(p.chamber_height_min_m * 0.5);
                    (hy, c.floor_y - p.floor_cut * hy, rng.range(0.15, 0.6))
                }
                1 => {
                    let hy = (rx * rng.range(p.chamber_flat_min, p.chamber_flat_max))
                        .clamp(p.chamber_height_min_m * 0.5, c.half_height_m);
                    (hy, c.floor_y + rng.range(-2.0, 2.0), rng.range(0.75, 1.0))
                }
                _ => {
                    let step = (p.floor_cut * c.half_height_m * rng.range(0.75, 1.0))
                        .clamp(p.tier_min_m, p.tier_max_m);
                    let hy = (rx * rng.range(p.chamber_flat_min, p.chamber_flat_max))
                        .clamp(p.chamber_height_min_m * 0.5, p.chamber_height_max_m * 0.5);
                    (hy, c.floor_y + step, rng.range(0.8, 1.05))
                }
            };
            let off = off * c.radius_m;
            let xz = [c.pos[0] + dir[0] * off, c.pos[2] + dir[1] * off];
            let noise = (p.chamber_noise_part * hy).min(p.noise_max_m);
            if !ctx.deep_at(xz[0], xz[1], rx + noise + k + 2.0) {
                continue;
            }
            let (cy, floor_y) = ctx.chamber_y(xz[0], xz[1], rx, hy, floor_want);
            if floor_y < deepest {
                continue;
            }
            let centre = [xz[0], cy, xz[1]];
            if !ctx.chamber_free_but(centre, rx, hy, 15.0, Some((attempt, ci))) {
                continue;
            }
            let node = d.room(centre, rx, hy, floor_y);
            d.lobes.push((node, ci));
            d.tags.push((node, 100 * (li + 1) + d.tag(ci)));
            ctx.placed.push(Placed {
                c: centre,
                rx,
                hy,
                family: (attempt, ci),
            });
            let length = dist2([c.pos[0], c.pos[2]], xz);
            d.plans.push(Plan {
                a: ci,
                b: node,
                ra: 1.0,
                rb: 1.0,
                kind: EdgeKind::Inside,
                fixed: true,
                optional: false,
                step: d.step,
                path: vec![c.pos, [xz[0], c.pos[1], xz[1]]],
            });
            let _ = length;
            // The step between the two floors can hold a fall.
            let step = floor_y - c.floor_y;
            if step.abs() >= p.hook_fall_min_m {
                let (hi_xz, hi_floor, lo_xz) = if step > 0.0 {
                    (xz, floor_y, [c.pos[0], c.pos[2]])
                } else {
                    ([c.pos[0], c.pos[2]], c.floor_y, xz)
                };
                d.hooks.push(HookDraft {
                    kind: HookKind::Ledge,
                    system: index,
                    from: [hi_xz[0], hi_floor + 3.0, hi_xz[1]],
                    to: lo_xz,
                    width_m: rx * 0.5,
                    mouth: None,
                });
            }
            break;
        }
    }
}

/// Adds a dead-end side tunnel. Some leave the wall high above the floor.
fn add_branch(ctx: &mut Ctx, d: &mut Draft, rng: &mut Rng, bottom: f32, index: usize) {
    let p = ctx.p;
    let rooms = d.rooms();
    let ci = rooms[rng.below(rooms.len() as u32) as usize];
    let c = d.nodes[ci];
    let rt = ctx.tunnel_radius(rng, c.half_height_m) * 0.7;
    let rt = rt.max(p.tunnel_width_min_m * 0.5);
    let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
    let length = rng.range(30.0, 90.0);
    let (floor, roof) = room_span(&c, 0.7);
    let ledge = rng.f() < p.ledge_exit_chance && roof - floor > 2.0 * rt + 10.0;
    let lift = if ledge {
        rng.range(0.35, 0.75) * (roof - floor - 2.0 * rt - 2.0)
    } else {
        0.0
    };
    let a = [
        c.pos[0] + dir[0] * 0.7 * c.radius_m,
        floor + rt + lift,
        c.pos[2] + dir[1] * 0.7 * c.radius_m,
    ];
    let mut b = [
        a[0] + dir[0] * length,
        a[1] + rng.range(-10.0, 6.0),
        a[2] + dir[1] * length,
    ];
    if !ctx.deep_at(b[0], b[2], ctx.tube_top(rt) + 2.0) {
        return;
    }
    b[1] = b[1].min(ctx.tube_y_max(b[0], b[2], rt, p.segment_m));
    if b[1] < bottom || ctx.line_lowering(a, b, rt) > 15.0 {
        return;
    }
    let ja = d.joint(a, rt);
    let jb = d.joint(b, rt * 0.8);
    d.link(ci, ja, rt, rt, EdgeKind::Inside);
    d.link_optional(ja, jb, rt, rt * 0.8);
    if ledge {
        d.high_doors.push((ci, a, rt));
    }
    if ledge && lift >= p.hook_fall_min_m {
        // Start in the tunnel, past the chamber wall, and walk back
        // toward the middle of the chamber.
        let into = 8.0_f32.min(length * 0.3);
        d.hooks.push(HookDraft {
            kind: HookKind::WallOutlet,
            system: index,
            from: [
                a[0] + dir[0] * (0.25 * c.radius_m + into),
                a[1] - rt + 1.5,
                a[2] + dir[1] * (0.25 * c.radius_m + into),
            ],
            to: [c.pos[0], c.pos[2]],
            width_m: rt * 1.4,
            mouth: None,
        });
    }
}

/// Adds a tunnel between two chambers that are not neighbours in the
/// chain, so the system has more than one way through it.
fn add_link(ctx: &mut Ctx, d: &mut Draft, rng: &mut Rng) {
    let p = ctx.p;
    let rooms = d.rooms();
    let chain_pos = |room: usize, d: &Draft| {
        let fam = d.family_of(room);
        d.chambers.iter().position(|&c| c == fam).unwrap_or(0) as i32
    };
    let mut pairs = Vec::new();
    for (i, &u) in rooms.iter().enumerate() {
        for &v in &rooms[i + 1..] {
            let (pu, pv) = (chain_pos(u, d), chain_pos(v, d));
            if (pu - pv).abs() >= 2 || (pu != pv && (d.family_of(u) != u || d.family_of(v) != v)) {
                pairs.push((u, v));
            }
        }
    }
    if pairs.is_empty() {
        return;
    }
    for t in 0..4 {
        let rng = &mut rng.fork(t);
        let (u, v) = pairs[rng.below(pairs.len() as u32) as usize];
        let (c0, c2) = (d.nodes[u], d.nodes[v]);
        let vx = [c2.pos[0] - c0.pos[0], c2.pos[2] - c0.pos[2]];
        let l = (vx[0] * vx[0] + vx[1] * vx[1]).sqrt().max(1e-3);
        let dir = [vx[0] / l, vx[1] / l];
        let rt = ctx.tunnel_radius(rng, c0.half_height_m.min(c2.half_height_m));
        let a = [
            c0.pos[0] + dir[0] * 0.7 * c0.radius_m,
            c0.floor_y + rt,
            c0.pos[2] + dir[1] * 0.7 * c0.radius_m,
        ];
        let b = [
            c2.pos[0] - dir[0] * 0.7 * c2.radius_m,
            c2.floor_y + rt,
            c2.pos[2] - dir[1] * 0.7 * c2.radius_m,
        ];
        let length = dist2([a[0], a[2]], [b[0], b[2]]);
        let slope = (a[1] - b[1]).abs() / length.max(1.0);
        if length > 20.0
            && length < 350.0
            && slope <= p.steep_slope
            && ctx.line_lowering(a, b, rt) <= 15.0
        {
            let ja = d.joint(a, rt);
            let jb = d.joint(b, rt);
            d.link(u, ja, rt, rt, EdgeKind::Inside);
            d.link_optional(ja, jb, rt, rt);
            d.link(jb, v, rt, rt, EdgeKind::Inside);
            return;
        }
    }
}

/// Adds one more hillside mouth with a tunnel to the nearest chamber.
fn add_extra_mouth(
    ctx: &mut Ctx,
    d: &mut Draft,
    rng: &mut Rng,
    sites: &[Site],
    used: &mut [bool],
    bottom: f32,
    index: usize,
) -> bool {
    let p = ctx.p;
    let rooms = d.rooms();
    let near_room = |x: f32, z: f32, d: &Draft| {
        rooms
            .iter()
            .map(|&r| (dist2([x, z], [d.nodes[r].pos[0], d.nodes[r].pos[2]]), r))
            .min_by(|a, b| a.0.total_cmp(&b.0))
    };
    // The free sites near the system, in an order that comes from the place
    // of each site, so a site that comes or goes does not move the others.
    let mut candidates: Vec<usize> = (0..sites.len())
        .filter(|&i| {
            let s = &sites[i];
            !used[i]
                && dist2([s.x, s.z], ctx.start) >= p.start_clear_m
                && near_room(s.x, s.z, d).is_some_and(|(dd, _)| dd <= p.extra_mouth_reach_m)
        })
        .collect();
    if candidates.is_empty() {
        return false;
    }
    let turn = rng.below(u32::MAX);
    let near = |i: usize| {
        let s = &sites[i];
        // The preference of the site stays: a river below, a steep face.
        let prefer = s.rank / (s.key as f64 + 1.0);
        hash2(s.key as i32, 3, turn) as f64 * prefer
    };
    candidates.sort_by(|&a, &b| near(a).total_cmp(&near(b)).then(a.cmp(&b)));
    for &si in candidates.iter().take(40) {
        let site = &sites[si];
        let rng = &mut rng.fork(site.key as i32);
        let r0 = ctx.mouth_radius(rng);
        if !ctx.mouth_free(site.x, site.z, r0, 40.0) || ctx.land.wet(site.x, site.z, r0) {
            continue;
        }
        let Some(dug) = dig_entry(ctx, site, r0) else {
            continue;
        };
        let (inner, ground) = (dug.inner, dug.ground);
        if ground - d.lowest().min(bottom) > p.depth_max_m - 5.0 {
            continue;
        }
        let Some((_, ri)) = near_room(inner[0], inner[2], d) else {
            return false;
        };
        let c = d.nodes[ri];
        let v = [inner[0] - c.pos[0], inner[2] - c.pos[2]];
        let l = (v[0] * v[0] + v[1] * v[1]).sqrt().max(1e-3);
        let dir = [v[0] / l, v[1] / l];
        let rt = r0
            .min(c.half_height_m * 0.6)
            .max(p.tunnel_width_min_m * 0.5);
        let door = [
            c.pos[0] + dir[0] * 0.7 * c.radius_m,
            c.floor_y + rt,
            c.pos[2] + dir[1] * 0.7 * c.radius_m,
        ];
        let length = dist2([inner[0], inner[2]], [door[0], door[2]]);
        if length < 20.0 {
            continue;
        }
        // The bends of the tunnel make parts of it steeper than its
        // ends, so an extra mouth keeps room for them.
        let slope = ((inner[1] - r0) - (door[1] - rt)).abs() / length;
        if slope > p.steep_slope * 0.7 || ctx.line_lowering(inner, door, rt.max(r0)) > 10.0 {
            continue;
        }
        used[si] = true;
        let entry = add_entry(ctx, d, site, r0, dug, index);
        let jd = d.joint(door, rt);
        d.link_optional(entry, jd, r0, rt);
        d.link(jd, ri, rt, rt, EdgeKind::Inside);
        return true;
    }
    false
}

/// Adds a vertical shaft from the ground (x, z) down into the roof of
/// the chamber `ci`, with a sinkhole mouth.
fn add_shaft(
    ctx: &mut Ctx,
    d: &mut Draft,
    ci: usize,
    x: f32,
    z: f32,
    rs: f32,
    index: usize,
) -> usize {
    let c = d.nodes[ci];
    let h = ctx.land.at(x, z);
    let t = (dist2([x, z], [c.pos[0], c.pos[2]]) / c.radius_m).min(1.0);
    let (_, ceiling) = room_span(&c, t);
    let bottom_y = ceiling - (c.half_height_m * 0.3).min(5.0);
    let low = d.joint([x, bottom_y, z], rs);
    let high = d.joint([x, h + rs, z], rs);
    d.link(high, low, rs, rs, EdgeKind::Shaft);
    d.link(low, ci, rs, rs, EdgeKind::Inside);
    d.mouths.push(Mouth {
        pos: [x, h, z],
        kind: MouthKind::Sinkhole,
        radius_m: rs,
        node: high,
        facing: [0.0, 0.0],
        exempt_radius_m: ctx.tube_top(rs) + 2.0,
        front: MouthFront::Ground,
    });
    ctx.all_mouths.push([x, z, rs]);
    d.hooks.push(HookDraft {
        kind: HookKind::Sink,
        system: index,
        from: [x, h - 1.0, z],
        to: [x, z],
        width_m: rs * 2.0,
        mouth: Some(d.mouths.len() - 1),
    });
    d.mouths.len() - 1
}

/// Adds the drop hole: a small hole high above the cavern floor, with a
/// shaft into the cavern roof. The bear falls through the shaft and on
/// through the open cavern.
fn add_drop(ctx: &mut Ctx, d: &mut Draft, rng: &mut Rng, cav: usize, index: usize, far: bool) {
    let p = ctx.p;
    let (slope_max, shaft_max, fall_max) = if far {
        (p.drop_far_slope, p.drop_far_shaft_m, p.drop_far_fall_m)
    } else {
        (0.9, p.drop_shaft_max_m, p.drop_fall_max_m)
    };
    let c = d.nodes[cav];
    // Of the places that fit, the one with the shortest fall: the
    // lowest ground over the cavern.
    let mut best: Option<(f32, f32, f32, f32)> = None;
    for t in 0..48 {
        let rng = &mut rng.fork(t);
        let rs = rng.range(p.drop_width_min_m, p.drop_width_max_m) * 0.5;
        let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let off = rng.range(0.0, 0.6) * c.radius_m;
        let (x, z) = (c.pos[0] + dir[0] * off, c.pos[2] + dir[1] * off);
        let h = ctx.land.at(x, z);
        let (_, slope) = ctx.land.uphill(x, z);
        let t = off / c.radius_m;
        let (floor, ceiling) = room_span(&c, t);
        let ok = dist2([x, z], ctx.start) >= p.start_clear_m
            && ctx.safe_at(x, z, rs + 10.0)
            && slope < slope_max
            && ctx.mouth_free(x, z, rs, 30.0)
            && !ctx.land.wet(x, z, rs)
            && h - ceiling >= p.roof_min_m
            && h - ceiling <= shaft_max
            && h - floor >= p.drop_fall_min_m
            && h - floor <= fall_max
            && h - d.lowest().min(floor) <= p.depth_max_m - 5.0;
        if ok && best.is_none_or(|b| h - floor < b.0) {
            best = Some((h - floor, x, z, rs));
        }
    }
    if let Some((_, x, z, rs)) = best {
        d.drop = Some(add_shaft(ctx, d, cav, x, z, rs, index));
    }
}

/// Adds a sinkhole shaft from the ground down into a chamber. The width
/// is from `w_min` to `w_max`.
fn add_sinkhole(
    ctx: &mut Ctx,
    d: &mut Draft,
    rng: &mut Rng,
    bottom: f32,
    w_min: f32,
    w_max: f32,
    index: usize,
) {
    let p = ctx.p;
    // The chamber with the thinnest roof gets the shaft.
    let mut order: Vec<(f32, usize)> = d
        .rooms()
        .iter()
        .map(|&ci| {
            let c = d.nodes[ci];
            let roof = ctx.land.min_disc(c.pos[0], c.pos[2], c.radius_m * 0.5)
                - (c.pos[1] + c.half_height_m);
            (roof, ci)
        })
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    // World joins: of the places that fit, the one with a river above
    // it in reach comes first (`sink_site_weight`), else the first one.
    let mut best: Option<(f32, usize, f32, f32, f32)> = None;
    for (k, &(_, ci)) in order.iter().take(3).enumerate() {
        let c = d.nodes[ci];
        for n in 0..8usize {
            let rng = &mut rng.fork(100 * d.tag(ci) + n as i32);
            let rs = rng.range(w_min, w_max) * 0.5;
            if rs > c.radius_m * 0.3 {
                continue;
            }
            let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
            let off = rng.range(0.0, 0.5) * c.radius_m;
            let (x, z) = (c.pos[0] + dir[0] * off, c.pos[2] + dir[1] * off);
            let h = ctx.land.at(x, z);
            let (_, slope) = ctx.land.uphill(x, z);
            let free = dist2([x, z], ctx.start) >= p.start_clear_m
                && ctx.safe_at(x, z, rs + 10.0)
                && slope < 0.6
                && ctx.mouth_free(x, z, rs, 30.0)
                && !ctx.land.wet(x, z, rs)
                && h - d.lowest().min(bottom) <= p.depth_max_m - 5.0;
            if !free {
                continue;
            }
            let t = off / c.radius_m;
            let (_, ceiling) = room_span(&c, t);
            if h - ceiling > p.shaft_length_max_m || h - ceiling < p.roof_min_m {
                continue;
            }
            if p.sink_site_weight <= 0.0 {
                add_shaft(ctx, d, ci, x, z, rs, index);
                return;
            }
            let river =
                crate::joins::river_near(ctx.land.water, x, z, p.sink_reach_m, |c, _, _| {
                    c.foam <= 0.5 && c.level > h + 1.0
                })
                .is_some();
            // Earlier tries score a little higher, so with no river the
            // place is the first try that fits.
            let order_part = (k * 8 + n) as f32 * 1e-3;
            let score = if river { p.sink_site_weight } else { 0.0 } - order_part;
            if best.is_none_or(|b| score > b.0) {
                best = Some((score, ci, x, z, rs));
            }
        }
    }
    if let Some((_, ci, x, z, rs)) = best {
        add_shaft(ctx, d, ci, x, z, rs, index);
    }
}

/// The lowest floor and the highest roof of the other rooms of the draft
/// over (x, z), with a margin for their bumps and smooth joins. With no
/// other room there: (infinity, minus infinity).
fn others_at(d: &Draft, ci: usize, x: f32, z: f32) -> (f32, f32) {
    let mut low = f32::INFINITY;
    let mut high = f32::NEG_INFINITY;
    for r in d.rooms() {
        if r == ci {
            continue;
        }
        let o = &d.nodes[r];
        let dd = dist2([x, z], [o.pos[0], o.pos[2]]);
        if dd >= o.radius_m + 10.0 {
            continue;
        }
        let t = (dd / o.radius_m).min(1.0);
        let (f, roof) = room_span(o, t);
        low = low.min(f);
        high = high.max(roof);
    }
    (low, high)
}

/// The distance from a point to a segment, on all three axes.
pub(super) fn seg_dist(q: [f32; 3], a: [f32; 3], b: [f32; 3]) -> f32 {
    let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    let aq = [q[0] - a[0], q[1] - a[1], q[2] - a[2]];
    let l2 = (ab[0] * ab[0] + ab[1] * ab[1] + ab[2] * ab[2]).max(1e-6);
    let t = ((aq[0] * ab[0] + aq[1] * ab[1] + aq[2] * ab[2]) / l2).clamp(0.0, 1.0);
    let v = [aq[0] - ab[0] * t, aq[1] - ab[1] * t, aq[2] - ab[2] * t];
    (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
}

/// Puts rock forms in the chamber `ci`. They keep clear of the doors of
/// the tunnels and of the shafts, so no way is closed.
fn add_rocks(ctx: &Ctx, d: &mut Draft, rng: &mut Rng, ci: usize) {
    let p = ctx.p;
    let c = d.nodes[ci];
    let lobe = d.lobes.iter().any(|l| l.0 == ci);
    let area = std::f32::consts::PI * c.radius_m * c.radius_m;
    let mut count = p.rock_density * area / 10_000.0 * rng.range(0.5, 1.5);
    if lobe {
        count *= 0.5;
    }
    let count = (count.round() as u32).min(p.rocks_max);
    if count == 0 {
        return;
    }
    let keep = keep_list(d, &c);
    let noise = (p.chamber_noise_part * c.half_height_m).min(p.noise_max_m) + c.relief_m;
    // The mesas, terraces and bridges of this chamber are there already.
    let mut placed: Vec<([f32; 3], f32)> = d
        .rocks
        .iter()
        .filter(|r| r.node == ci)
        .flat_map(|r| {
            r.path
                .iter()
                .zip(&r.radii)
                .map(|(q, rr)| (*q, *rr))
                .collect::<Vec<_>>()
        })
        .collect();
    let big = c.radius_m * 2.0 >= p.cavern_width_min_m;
    let tip = p.rock_tip_min_m;
    let mut made = 0;
    for t in 0..count as i32 * 4 {
        if made >= count {
            break;
        }
        let rng = &mut rng.fork(t);
        let kind = match rng.pick(&p.rock_weights) {
            0 => RockKind::Column,
            1 => RockKind::Stalagmite,
            2 => RockKind::Stalactite,
            3 => RockKind::Arch,
            _ => RockKind::Boulder,
        };
        let t = rng.f().sqrt() * 0.75;
        let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let (x, z) = (
            c.pos[0] + dir[0] * t * c.radius_m,
            c.pos[2] + dir[1] * t * c.radius_m,
        );
        let (floor, roof) = room_span(&c, t);
        let height = roof - floor;
        if height < 8.0 {
            continue;
        }
        // Another room over the place (a pit, a lobe with a higher
        // roof) would leave the foot or the top of a form in the air.
        let (low, high) = others_at(d, ci, x, z);
        let foot_ok = low >= floor - 1.0;
        let top_ok = high <= roof + 1.0;
        let ok = match kind {
            RockKind::Column => foot_ok && top_ok,
            RockKind::Stalagmite | RockKind::Boulder => foot_ok,
            RockKind::Stalactite => top_ok,
            RockKind::Arch => true,
            RockKind::Mesa | RockKind::Bridge | RockKind::Ledge => false,
        };
        if !ok {
            continue;
        }
        let r_cap = 0.08 * c.radius_m + 1.5;
        let rb = rng
            .range(p.rock_radius_min_m, p.rock_radius_max_m)
            .min(r_cap)
            .max(p.rock_radius_min_m);
        let embed = noise + 3.0;
        let lean = |rng: &mut Rng, s: f32| [rng.range(-s, s), rng.range(-s, s)];
        let (path, radii) = match kind {
            RockKind::Column => {
                // In a cavern, some columns are huge.
                let rb = if big && rng.f() < 0.3 {
                    rng.range(8.0, 16.0).min(r_cap * 1.5)
                } else {
                    rb
                };
                let rb = rb.max(height * 0.05).min(r_cap * 1.5);
                let j = lean(rng, rb * 0.4);
                (
                    vec![
                        [x, floor - embed, z],
                        [x + j[0], floor + height * rng.range(0.4, 0.6), z + j[1]],
                        [x, roof + embed, z],
                    ],
                    vec![rb * 1.4, rb * rng.range(0.4, 0.7), rb * rng.range(0.9, 1.3)],
                )
            }
            RockKind::Stalagmite => {
                let h = (height * rng.range(0.15, 0.45)).clamp(3.0, 30.0);
                let j = lean(rng, h * 0.1);
                (
                    vec![
                        [x, floor - embed * 0.5, z],
                        [x + j[0] * 0.5, floor + h * 0.5, z + j[1] * 0.5],
                        [x + j[0], floor + h, z + j[1]],
                    ],
                    vec![rb.max(tip * 1.5), (rb * 0.5).max(tip), tip],
                )
            }
            RockKind::Stalactite => {
                let h = (height * rng.range(0.1, 0.35)).clamp(3.0, 25.0);
                if rng.f() < p.cluster_chance {
                    // A cluster: a few thin ones around a bigger one.
                    let n = 3 + rng.below(5);
                    for _ in 0..n {
                        let dir2 = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
                        let off = rng.range(2.5, 7.0);
                        let (cx, cz) = (x + dir2[0] * off, z + dir2[1] * off);
                        let hh = h * rng.range(0.25, 0.8);
                        let rr = rng.range(tip, tip * 1.8);
                        let foot = [cx, roof + embed, cz];
                        let end = [cx, roof - hh, cz];
                        let clear = keep.iter().all(|k| {
                            seg_dist(k.at, foot, end) > rr + k.r + 4.0
                                && seg_dist(end, k.low, k.at) > rr + k.r + 4.0
                        });
                        if clear && hh > 1.5 && ctx.deep_at(cx, cz, rr + 4.0) {
                            d.rocks.push(CaveRock {
                                kind: RockKind::Stalactite,
                                node: ci,
                                path: vec![foot, [cx, roof - hh * 0.5, cz], end],
                                radii: vec![rr * 1.6, rr * 1.1, tip],
                            });
                        }
                    }
                }
                (
                    vec![
                        [x, roof + embed, z],
                        [x, roof - h * 0.5, z],
                        [x, roof - h, z],
                    ],
                    vec![rb.max(tip * 1.5), (rb * 0.45).max(tip), tip],
                )
            }
            RockKind::Arch => {
                if height < 16.0 {
                    continue;
                }
                let y = floor + rng.range(0.3, 0.55) * (c.pos[1] + c.half_height_m - floor);
                let q = (y - c.pos[1]) / c.half_height_m;
                let xw = c.radius_m * (1.0 - q * q).max(0.0).sqrt();
                let half = (p.arch_span_max_m * 0.5).min(xw * 0.9);
                // The chord at `side` from the middle is no longer than
                // `arch_span_max_m`: it is past the chord of that length.
                let s0 = (xw * xw - half * half).max(0.0).sqrt();
                let side = s0 + (xw - s0) * rng.range(0.0, 0.6);
                let along = (xw * xw - side * side).max(0.0).sqrt() + embed;
                let perp = [-dir[1], dir[0]];
                let mid = [c.pos[0] + perp[0] * side, c.pos[2] + perp[1] * side];
                let span = 2.0 * along;
                let r = rng.range(2.5, 5.0);
                // Seven points on a sagging curve; the arch is thick where
                // it meets the walls and thin in the middle, with a small
                // wobble, so it reads as rock and not as a pipe.
                let mut path = Vec::with_capacity(7);
                let mut radii = Vec::with_capacity(7);
                for i in 0..7 {
                    let s = i as f32 / 6.0 * 2.0 - 1.0;
                    let wob = rng.range(-0.15, 0.15) * r;
                    path.push([
                        mid[0] + dir[0] * along * s + perp[0] * wob,
                        y + span * 0.05 * s * s - span * 0.04 * (1.0 - s * s) + wob,
                        mid[1] + dir[1] * along * s + perp[1] * wob,
                    ]);
                    radii.push(r * (1.0 + 0.8 * s * s) * rng.range(0.85, 1.15));
                }
                (path, radii)
            }
            RockKind::Boulder => {
                let r = rng.range(2.0, 8.0).min(0.15 * c.radius_m).max(1.5);
                let j = lean(rng, r * 0.5);
                (
                    vec![
                        [x, floor + r * 0.3, z],
                        [x + j[0], floor + r * 0.4, z + j[1]],
                    ],
                    vec![r, r * 0.8],
                )
            }
            RockKind::Mesa | RockKind::Bridge | RockKind::Ledge => continue,
        };
        // Keep clear of the doors and shafts, and of the other rocks.
        let r_max = radii.iter().cloned().fold(0.0, f32::max);
        let blocked = path.windows(2).any(|w| {
            keep.iter().any(|k| {
                let gap = r_max + k.r + 6.0;
                seg_dist(k.at, w[0], w[1]) < gap
                    || seg_dist(w[0], k.low, k.at) < gap
                    || seg_dist(w[1], k.low, k.at) < gap
            })
        });
        let crowded = kind != RockKind::Arch
            && placed
                .iter()
                .any(|(q, r)| dist2([q[0], q[2]], [x, z]) < r + r_max + 3.0);
        let crowded = crowded
            || (kind == RockKind::Arch
                && placed.iter().any(|(q, r)| {
                    path.windows(2)
                        .any(|w| seg_dist(*q, w[0], w[1]) < r + r_max + 2.0)
                }));
        if blocked || crowded {
            continue;
        }
        if !path.iter().all(|q| ctx.deep_at(q[0], q[2], r_max + 4.0)) {
            continue;
        }
        placed.push(([x, floor, z], r_max));
        d.rocks.push(CaveRock {
            kind,
            node: ci,
            path,
            radii,
        });
        made += 1;
    }
}

/// Puts giant pillars in a cavern, from the floor to the roof: marks that
/// the eye finds from every side. The bear goes round them and sees the
/// cavern bit by bit. The giant columns of `add_rocks` count.
fn add_giants(ctx: &Ctx, d: &mut Draft, rng: &mut Rng, ci: usize) {
    let p = ctx.p;
    let c = d.nodes[ci];
    if c.radius_m * 2.0 < p.cavern_width_min_m || p.giant_spacing_m <= 0.0 {
        return;
    }
    let waist = |r: &CaveRock| r.radii.iter().cloned().fold(f32::INFINITY, f32::min);
    let has = d
        .rocks
        .iter()
        .filter(|r| r.node == ci && r.kind == RockKind::Column && waist(r) >= 5.0)
        .count() as f32;
    let want = (c.radius_m * 2.0 / p.giant_spacing_m).round() - has;
    if want < 1.0 {
        return;
    }
    let keep = keep_list(d, &c);
    let noise = (p.chamber_noise_part * c.half_height_m).min(p.noise_max_m) + c.relief_m;
    let embed = noise + 4.0;
    let mut made = 0.0;
    for t in 0..want as i32 * 12 {
        if made >= want {
            break;
        }
        let rng = &mut rng.fork(t);
        // Not in the middle: there it hides the whole cavern.
        let t = rng.range(0.3, 0.72);
        let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let (x, z) = (
            c.pos[0] + dir[0] * t * c.radius_m,
            c.pos[2] + dir[1] * t * c.radius_m,
        );
        let (floor, roof) = room_span(&c, t);
        let height = roof - floor;
        let (low, high) = others_at(d, ci, x, z);
        if height < 25.0 || low < floor - 1.0 || high > roof + 1.0 {
            continue;
        }
        let r = rng.range(7.0, 6.0 + 0.06 * c.radius_m).min(height * 0.35);
        let foot = r * rng.range(1.5, 1.9);
        let top = r * rng.range(1.2, 1.7);
        let wide = foot.max(top);
        if !clear_of(&keep, x, z, wide, 8.0)
            || !clear_of_rocks(d, ci, x, z, wide, 4.0)
            || !ctx.deep_at(x, z, wide + 4.0)
        {
            continue;
        }
        let j = [rng.range(-0.4, 0.4) * r, rng.range(-0.4, 0.4) * r];
        d.rocks.push(CaveRock {
            kind: RockKind::Column,
            node: ci,
            path: vec![
                [x, floor - embed, z],
                [x + j[0] * 0.5, floor + height * 0.22, z + j[1] * 0.5],
                [x + j[0], floor + height * rng.range(0.5, 0.7), z + j[1]],
                [x, roof + embed, z],
            ],
            radii: vec![foot, r, r * rng.range(0.75, 0.95), top],
        });
        made += 1.0;
    }
}

/// A place that the rock forms and the hollows of a chamber keep clear of.
#[derive(Clone, Copy)]
struct Keep {
    at: [f32; 3],
    /// The lower end of the air under it that stays clear too.
    low: [f32; 3],
    r: f32,
    /// The door that it belongs to.
    door: [f32; 3],
}

/// The places that a rock form or a hollow keeps clear of in the chamber
/// `c`: each joint near it (a door or the foot of a shaft), with the column
/// of air under it (so a fall from a shaft does not end on a rock), and the
/// first part of its tunnel. A door is inside the ball of the chamber, so
/// the tunnel still goes through the space at the wall, where the terraces
/// and the arches end. Without it they closed one tunnel in twelve.
fn keep_list(d: &Draft, c: &CaveNode) -> Vec<Keep> {
    let reach = c.radius_m + 30.0;
    let from_c = |q: &[f32; 3]| dist2([q[0], q[2]], [c.pos[0], c.pos[2]]);
    let mut out = Vec::new();
    for pl in d.plans.iter().filter(|pl| pl.kind != EdgeKind::Inside) {
        let (a, b) = (d.nodes[pl.a].pos, d.nodes[pl.b].pos);
        for (q, far, r) in [(a, b, pl.ra), (b, a, pl.rb)] {
            if from_c(&q) > reach {
                continue;
            }
            out.push(Keep {
                at: q,
                low: [q[0], q[1] - 400.0, q[2]],
                r,
                door: q,
            });
            if pl.kind != EdgeKind::Tunnel || from_c(&far) <= from_c(&q) {
                continue;
            }
            let length = dist2([q[0], q[2]], [far[0], far[2]]).max(1e-3);
            for k in 1..64 {
                let t = k as f32 * 4.0 / length;
                let at = lerp3(q, far, t.min(1.0));
                if t > 1.0 || from_c(&at) > c.radius_m + 14.0 {
                    break;
                }
                out.push(Keep {
                    at,
                    low: at,
                    r,
                    door: q,
                });
            }
        }
    }
    out
}

/// True if a round form of radius `r` at (x, z) keeps `gap` m from all
/// places of `keep` (on the ground plane: the air under a door or a
/// shaft goes all the way down).
fn clear_of(keep: &[Keep], x: f32, z: f32, r: f32, gap: f32) -> bool {
    keep.iter()
        .all(|k| dist2([k.at[0], k.at[2]], [x, z]) >= r + k.r + gap)
}

/// The middle line of the tunnels, each metre, with the radius there.
fn ways_of(edges: &[CaveEdge]) -> Vec<([f32; 3], f32)> {
    let parts = edges
        .iter()
        .filter(|e| e.kind == EdgeKind::Tunnel)
        .flat_map(|e| e.path.windows(2).zip(e.radii.windows(2)));
    parts
        .flat_map(|(w, r)| {
            let l = seg_dist(w[1], w[0], w[0]);
            let n = l.ceil().max(1.0) as usize;
            (0..=n).map(move |k| {
                let t = k as f32 / n as f32;
                (lerp3(w[0], w[1], t), r[0] + (r[1] - r[0]) * t)
            })
        })
        .collect()
}

/// Takes out the rock forms that close a tunnel. The forms keep clear of the
/// straight line of a tunnel of their system, but the tunnel bends after
/// that, and a tunnel of another system can cross the room.
fn free_the_ways(p: &CaveParams, rocks: &mut Vec<CaveRock>, ways: &[([f32; 3], f32)]) {
    rocks.retain(|rock| {
        let r_max = rock.radii.iter().cloned().fold(0.0, f32::max);
        let upright = matches!(rock.kind, RockKind::Mesa | RockKind::Ledge);
        !ways.iter().any(|(q, r)| {
            // The distance from the line of the tunnel to the rock.
            let d = if upright {
                let (foot, top) = (rock.path[0], rock.path[1]);
                let side = dist2([foot[0], foot[2]], [q[0], q[2]]) - r_max;
                side.max(q[1] - top[1])
            } else {
                // Arches and bridges are flat slabs, wider than thick.
                let flat = matches!(rock.kind, RockKind::Arch | RockKind::Bridge);
                let wide = if flat {
                    p.slab_width_part.max(1.0)
                } else {
                    1.0
                };
                rock.path
                    .windows(2)
                    .zip(rock.radii.windows(2))
                    .map(|(w, rr)| seg_dist(*q, w[0], w[1]) - wide * rr[0].max(rr[1]))
                    .fold(f32::INFINITY, f32::min)
            };
            d < WAY_FREE_PART * r
        })
    });
}

/// True if a round form of radius `r` at (x, z) keeps `gap` m from the
/// rock forms of the chamber `ci`.
fn clear_of_rocks(d: &Draft, ci: usize, x: f32, z: f32, r: f32, gap: f32) -> bool {
    d.rocks.iter().filter(|k| k.node == ci).all(|k| {
        k.path
            .iter()
            .zip(&k.radii)
            .all(|(q, rr)| dist2([q[0], q[2]], [x, z]) >= r + rr + gap)
    })
}

/// The horizontal radius of the ball of a chamber at the height `y`.
fn wall_radius(c: &CaveNode, y: f32) -> f32 {
    let q = ((y - c.pos[1]) / c.half_height_m).clamp(-1.0, 1.0);
    c.radius_m * (1.0 - q * q).max(0.0).sqrt()
}

/// A unit vector from the chamber centre toward (x, z), or (1, 0).
fn toward(c: &CaveNode, x: f32, z: f32) -> [f32; 2] {
    let v = [x - c.pos[0], z - c.pos[2]];
    let l = v[0].hypot(v[1]);
    if l > 1e-3 {
        [v[0] / l, v[1] / l]
    } else {
        [1.0, 0.0]
    }
}

/// Puts a mesa (or a terrace step) of radius `r` with its top at `top` in
/// the chamber `ci`: a main block with a wider foot, and one to three
/// smaller blocks beside it with lower tops, so the outline is lobed and
/// the top has steps. `kind` is `Mesa` or `Ledge`.
#[allow(clippy::too_many_arguments)]
fn push_mesa(
    d: &mut Draft,
    rng: &mut Rng,
    ci: usize,
    kind: RockKind,
    x: f32,
    z: f32,
    r: f32,
    foot: f32,
    top: f32,
) {
    if kind == RockKind::Ledge {
        // A terrace step is one block with near upright sides, so its
        // edge reads as a step and not as a lump.
        d.rocks.push(CaveRock {
            kind,
            node: ci,
            path: vec![[x, foot, z], [x, top, z]],
            radii: vec![r * rng.range(1.04, 1.12), r * rng.range(0.95, 1.0)],
        });
        return;
    }
    d.rocks.push(CaveRock {
        kind,
        node: ci,
        path: vec![[x, foot, z], [x, top, z]],
        radii: vec![r * rng.range(1.15, 1.35), r * rng.range(0.8, 1.0)],
    });
    let extra = 1 + rng.below(3);
    for _ in 0..extra {
        let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let off = r * rng.range(0.45, 0.85);
        let rr = r * rng.range(0.45, 0.75);
        let h = (top - foot) * rng.range(0.55, 0.95);
        let (sx, sz) = (x + dir[0] * off, z + dir[1] * off);
        d.rocks.push(CaveRock {
            kind,
            node: ci,
            path: vec![[sx, foot, sz], [sx, foot + h, sz]],
            radii: vec![rr * rng.range(1.15, 1.35), rr * rng.range(0.8, 1.0)],
        });
    }
}

/// Adds the mesas of a large chamber: rock blocks with a flat top and
/// steep sides that stand on the floor. A few are tall and thin (towers).
fn add_mesas(ctx: &Ctx, d: &mut Draft, rng: &mut Rng, ci: usize) {
    let p = ctx.p;
    let c = d.nodes[ci];
    if c.radius_m * 2.0 < 120.0 || p.mesa_density <= 0.0 {
        return;
    }
    let area = std::f32::consts::PI * c.radius_m * c.radius_m;
    let count = (p.mesa_density * area / 10_000.0 * rng.range(0.4, 1.4)).round() as u32;
    let count = count.min(6);
    let keep = keep_list(d, &c);
    let mut made = 0;
    for t in 0..count as i32 * 5 {
        if made >= count {
            break;
        }
        let rng = &mut rng.fork(t);
        let tower = rng.f() < 0.3;
        let t = rng.range(0.15, 0.7);
        let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let (x, z) = (
            c.pos[0] + dir[0] * t * c.radius_m,
            c.pos[2] + dir[1] * t * c.radius_m,
        );
        let (floor, roof) = room_span(&c, t);
        let height = roof - floor;
        let (low, _) = others_at(d, ci, x, z);
        if low < floor - 1.0 {
            continue;
        }
        let r_cap = (t * c.radius_m - 8.0) / 1.2;
        let (r, h) = if tower {
            (rng.range(3.0, 6.5), height * rng.range(0.35, 0.65))
        } else {
            (
                rng.range(p.mesa_radius_min_m, p.mesa_radius_max_m)
                    .min(0.18 * c.radius_m),
                rng.range(p.mesa_height_min_m, p.mesa_height_max_m),
            )
        };
        let h = h.min(height * 0.6);
        let r = r.min(r_cap);
        if h < p.mesa_height_min_m || r < 3.0 {
            continue;
        }
        // The foot and the side blocks reach out to about 1.8 radii.
        let r0 = r * 1.8;
        if !clear_of(&keep, x, z, r0, 6.0)
            || !clear_of_rocks(d, ci, x, z, r0, 4.0)
            || !ctx.deep_at(x, z, r0 + 6.0)
        {
            continue;
        }
        push_mesa(
            d,
            rng,
            ci,
            RockKind::Mesa,
            x,
            z,
            r,
            floor - c.relief_m - 4.0,
            floor + h,
        );
        made += 1;
    }
}

/// Adds a stair of terraces (mesas against the wall) from the floor of
/// the chamber `ci` up to the height `top`, toward the wall in the
/// direction `to` (a unit vector on the ground plane). The places in
/// `skip` (a door that the stair leads to) need not be kept clear. Gives
/// true if the whole stair fits; else nothing is added.
fn add_stair(
    ctx: &Ctx,
    d: &mut Draft,
    rng: &mut Rng,
    ci: usize,
    to: [f32; 2],
    top: f32,
    skip: Option<[f32; 3]>,
) -> bool {
    let c = d.nodes[ci];
    let rise = top - c.floor_y;
    if rise < 6.0 {
        return false;
    }
    let steps = ((rise / 7.0).ceil() as usize).clamp(1, 7);
    // The door that the stair leads to does not count.
    let keep: Vec<_> = keep_list(d, &c)
        .into_iter()
        .filter(|k| skip.is_none_or(|s| dist2([k.door[0], k.door[2]], [s[0], s[2]]) > 0.1))
        .collect();
    let first = if rng.f() < 0.5 { 1.0 } else { -1.0 };
    for side in [first, -first] {
        let mut made = Vec::with_capacity(steps);
        let mut angle = 0.0;
        // From the top step down to the lowest one.
        for i in (0..steps).rev() {
            let y_top = c.floor_y + rise * (i + 1) as f32 / steps as f32;
            let ri = rng.range(8.0, 14.0);
            // The step sits a little into the wall, so it grows out of it.
            let ring = (wall_radius(&c, y_top) + ri * 0.3).clamp(0.45 * c.radius_m, c.radius_m);
            let dir = rotate(to, angle);
            let (x, z) = (c.pos[0] + dir[0] * ring, c.pos[2] + dir[1] * ring);
            // The next step down is a little more than one radius around
            // the wall.
            angle += side * ri * 1.3 / ring.max(1.0);
            let (low, _) = others_at(d, ci, x, z);
            if low < c.floor_y - 1.0
                || !ctx.deep_at(x, z, ri + 6.0)
                || !clear_of(&keep, x, z, ri, 4.0)
            {
                made.clear();
                break;
            }
            made.push((x, z, ri, y_top));
        }
        if made.len() == steps {
            for (x, z, ri, y_top) in made {
                push_mesa(
                    d,
                    rng,
                    ci,
                    RockKind::Ledge,
                    x,
                    z,
                    ri,
                    c.floor_y - c.relief_m - 4.0,
                    y_top,
                );
            }
            return true;
        }
    }
    false
}

/// Adds the stairs of the chamber `ci`: up to each side tunnel high on
/// its wall, up to its shelf lobes, and in a large chamber up to a
/// lookout high on the wall.
fn add_stairs(ctx: &Ctx, d: &mut Draft, rng: &mut Rng, ci: usize) {
    let p = ctx.p;
    let c = d.nodes[ci];
    let mut made = 0;
    let doors: Vec<_> = d.high_doors.iter().filter(|h| h.0 == ci).copied().collect();
    for (i, (_, door, rt)) in doors.into_iter().enumerate() {
        let rng = &mut rng.fork(i as i32);
        if rng.f() < p.ledge_path_chance {
            let to = toward(&c, door[0], door[2]);
            made += add_stair(ctx, d, rng, ci, to, door[1] - rt - 0.5, Some(door)) as u32;
        }
    }
    let shelves: Vec<usize> = d
        .lobes
        .iter()
        .filter(|l| l.1 == ci && d.nodes[l.0].floor_y > c.floor_y + 6.0)
        .map(|l| l.0)
        .collect();
    for s in shelves {
        let rng = &mut rng.fork(100 + d.tag(s));
        if rng.f() < p.stair_chance {
            let q = d.nodes[s];
            let to = toward(&c, q.pos[0], q.pos[2]);
            made += add_stair(ctx, d, rng, ci, to, q.floor_y - 0.5, None) as u32;
        }
    }
    if made == 0 && c.radius_m * 2.0 >= 120.0 && rng.f() < p.stair_chance {
        let to = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let (floor, roof) = room_span(&c, 0.8);
        let top = floor + (roof - floor) * rng.range(0.3, 0.5);
        add_stair(ctx, d, rng, ci, to, top, None);
    }
}

/// Adds high natural bridges between the tops of two mesas of the chamber
/// `ci` that stand near each other at about the same height.
fn add_high_bridges(ctx: &Ctx, d: &mut Draft, rng: &mut Rng, ci: usize) {
    let p = ctx.p;
    let mesas: Vec<([f32; 3], f32)> = d
        .rocks
        .iter()
        .filter(|r| r.node == ci && matches!(r.kind, RockKind::Mesa | RockKind::Ledge))
        .map(|r| (r.path[1], r.radii[1]))
        .collect();
    let mut used = vec![false; mesas.len()];
    for i in 0..mesas.len() {
        for j in i + 1..mesas.len() {
            if used[i] || used[j] {
                continue;
            }
            let ((a, ra), (b, rb)) = (mesas[i], mesas[j]);
            let gap = dist2([a[0], a[2]], [b[0], b[2]]) - ra - rb;
            if !(8.0..=45.0).contains(&gap) || (a[1] - b[1]).abs() > 4.0 {
                continue;
            }
            if rng.f() >= p.high_bridge_chance {
                continue;
            }
            let v = [b[0] - a[0], b[2] - a[2]];
            let l = v[0].hypot(v[1]).max(1e-3);
            let dir = [v[0] / l, v[1] / l];
            let r = rng.range(2.2, 3.5);
            let y = a[1].min(b[1]) + 0.3 - r;
            let e0 = [a[0] + dir[0] * ra * 0.6, a[2] + dir[1] * ra * 0.6];
            let e1 = [b[0] - dir[0] * rb * 0.6, b[2] - dir[1] * rb * 0.6];
            let perp = [-dir[1], dir[0]];
            let mut path = Vec::with_capacity(7);
            let mut radii = Vec::with_capacity(7);
            for k in 0..7 {
                let s = k as f32 / 6.0 * 2.0 - 1.0;
                let u = (s + 1.0) * 0.5;
                let wob = rng.range(-0.3, 0.3) * r;
                path.push([
                    e0[0] + (e1[0] - e0[0]) * u + perp[0] * wob,
                    // The ends sink into the tops, so they are not knobs.
                    y - r * 0.3 * (1.0 - s * s) - r * 0.9 * s * s,
                    e0[1] + (e1[1] - e0[1]) * u + perp[1] * wob,
                ]);
                radii.push(r * (1.0 + 0.25 * s * s) * rng.range(0.9, 1.1));
            }
            used[i] = true;
            used[j] = true;
            d.rocks.push(CaveRock {
                kind: RockKind::Bridge,
                node: ci,
                path,
                radii,
            });
        }
    }
}

/// Adds natural bridges over the pit lobes of the chamber `ci`, with
/// their top near the chamber floor.
fn add_bridges(ctx: &Ctx, d: &mut Draft, rng: &mut Rng, ci: usize) {
    let p = ctx.p;
    let c = d.nodes[ci];
    let pits: Vec<usize> = d
        .lobes
        .iter()
        // A shallow pit leaves no air under the span: it reads as a lip.
        .filter(|l| l.1 == ci && d.nodes[l.0].floor_y < c.floor_y - 10.0)
        .map(|l| l.0)
        .collect();
    for pit in pits {
        let rng = &mut rng.fork(d.tag(pit));
        if rng.f() >= p.bridge_chance {
            continue;
        }
        let q = d.nodes[pit];
        let out = toward(&c, q.pos[0], q.pos[2]);
        let perp = [-out[1], out[0]];
        // A wide pit gets its bridge across a chord near its inner edge,
        // so no span is longer than `bridge_span_max_m`.
        let reach = q.radius_m * 1.05 + 6.0;
        let half = reach.min(p.bridge_span_max_m * 0.5);
        let shift = (reach * reach - half * half).max(0.0).sqrt();
        let mid = [q.pos[0] - out[0] * shift, q.pos[2] - out[1] * shift];
        let e0 = [mid[0] - perp[0] * half, mid[1] - perp[1] * half];
        let e1 = [mid[0] + perp[0] * half, mid[1] + perp[1] * half];
        let inside = |e: [f32; 2]| dist2(e, [c.pos[0], c.pos[2]]) <= 0.85 * c.radius_m;
        if !inside(e0) || !inside(e1) {
            continue;
        }
        let rb = rng.range(2.5, 4.0);
        let y = c.floor_y + 0.4 - rb;
        let mut path = Vec::with_capacity(7);
        let mut radii = Vec::with_capacity(7);
        for i in 0..7 {
            let s = i as f32 / 6.0 * 2.0 - 1.0;
            let u = (s + 1.0) * 0.5;
            let wob = rng.range(-0.3, 0.3);
            path.push([
                e0[0] + (e1[0] - e0[0]) * u + out[0] * wob * rb,
                // The ends sink into the floor, so they do not sit on
                // it like knobs.
                y - rb * 0.25 * (1.0 - s * s) - rb * 1.2 * s * s,
                e0[1] + (e1[1] - e0[1]) * u + out[1] * wob * rb,
            ]);
            radii.push(rb * (1.0 + 0.25 * s * s) * rng.range(0.9, 1.1));
        }
        if !path.iter().all(|q| ctx.deep_at(q[0], q[2], rb * 2.0 + 4.0)) {
            continue;
        }
        d.rocks.push(CaveRock {
            kind: RockKind::Bridge,
            node: ci,
            path,
            radii,
        });
    }
}

/// Adds chimneys to the roof of the chamber `ci`: narrow shafts that go
/// up and end in the rock.
fn add_chimneys(ctx: &Ctx, d: &mut Draft, rng: &mut Rng, ci: usize) {
    let p = ctx.p;
    let c = d.nodes[ci];
    if c.radius_m < 15.0 {
        return;
    }
    let count = rng.below(p.chimneys_max + 1);
    let mut made = 0;
    for t in 0..count as i32 * 4 {
        if made >= count {
            break;
        }
        let rng = &mut rng.fork(t);
        let t = rng.range(0.0, 0.6);
        let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let (x, z) = (
            c.pos[0] + dir[0] * t * c.radius_m,
            c.pos[2] + dir[1] * t * c.radius_m,
        );
        let (_, roof) = room_span(&c, t);
        let r0 = rng.range(1.5, 5.0).min(0.08 * c.radius_m + 1.0);
        let (_, high) = others_at(d, ci, x, z);
        if high > roof + 1.0 || !ctx.deep_at(x, z, ctx.tube_top(r0) + 2.0) {
            continue;
        }
        let bottom = roof - 3.0;
        let y_top = ctx.tube_y_max(x, z, r0, 0.0) + r0 * (1.0 + p.radius_wobble);
        let h = (y_top - bottom).min(rng.range(10.0, 60.0));
        if h < 8.0 {
            continue;
        }
        d.voids.push(CaveVoid {
            kind: VoidKind::Chimney,
            node: ci,
            base: [x, bottom, z],
            height_m: h,
            radius_bottom_m: r0,
            radius_top_m: r0 * rng.range(0.4, 0.8),
        });
        made += 1;
    }
}

/// Adds potholes to the floor of the chamber `ci`: round holes with
/// steep walls. The edge of each can hold a fall.
fn add_potholes(ctx: &Ctx, d: &mut Draft, rng: &mut Rng, ci: usize, deepest: f32, index: usize) {
    let p = ctx.p;
    let c = d.nodes[ci];
    if c.radius_m * 2.0 < 30.0 {
        return;
    }
    let count = rng.below(p.potholes_max + 1);
    let keep = keep_list(d, &c);
    let bumps = (p.chamber_noise_part * c.half_height_m).min(p.noise_max_m) * 0.3
        + (p.chamber_rough_part * c.half_height_m).min(p.rough_max_m) * 0.3
        + c.relief_m;
    let mut made = 0;
    for t in 0..count as i32 * 4 {
        if made >= count {
            break;
        }
        let rng = &mut rng.fork(t);
        let t = rng.range(0.1, 0.65);
        let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let (x, z) = (
            c.pos[0] + dir[0] * t * c.radius_m,
            c.pos[2] + dir[1] * t * c.radius_m,
        );
        let r = rng.range(2.0, 7.0).min(0.1 * c.radius_m + 1.5);
        // The middle of the chamber stays clear (the tests and the views
        // look there).
        if t * c.radius_m < r + 8.0 {
            continue;
        }
        let depth = rng.range(4.0, p.pothole_depth_max_m.max(4.5));
        let (floor, _) = room_span(&c, t);
        let (low, _) = others_at(d, ci, x, z);
        let bottom = floor - bumps - depth;
        if low < floor - 1.0
            || bottom < deepest + 2.0
            || !clear_of(&keep, x, z, r, 4.0)
            || !clear_of_rocks(d, ci, x, z, r, 2.0)
            || !ctx.deep_at(x, z, r + 8.0)
        {
            continue;
        }
        let top = floor + bumps + 3.0;
        d.voids.push(CaveVoid {
            kind: VoidKind::Pothole,
            node: ci,
            base: [x, bottom, z],
            height_m: top - bottom,
            radius_bottom_m: r * rng.range(0.7, 1.0),
            radius_top_m: r,
        });
        let side = rotate(dir, rng.range(0.0, std::f32::consts::TAU));
        d.hooks.push(HookDraft {
            kind: HookKind::Ledge,
            system: index,
            from: [
                x + side[0] * (r + 5.0),
                floor + 3.0,
                z + side[1] * (r + 5.0),
            ],
            to: [x, z],
            width_m: r,
            mouth: None,
        });
        made += 1;
    }
}

/// Adds alcoves to the wall of the chamber `ci`: small rooms that bulge
/// out of the wall, from the floor to high up.
fn add_alcoves(
    ctx: &mut Ctx,
    d: &mut Draft,
    rng: &mut Rng,
    ci: usize,
    attempt: usize,
    deepest: f32,
) {
    let p = ctx.p;
    let c = d.nodes[ci];
    if c.radius_m < 20.0 {
        return;
    }
    let count = rng.below(p.alcoves_max + 1);
    let mut made = 0;
    for t in 0..count as i32 * 3 {
        if made >= count {
            break;
        }
        let rng = &mut rng.fork(t);
        let rx = rng.range(p.alcove_width_min_m, p.alcove_width_max_m) * 0.5;
        let hy = rx * rng.range(0.55, 0.85);
        let dir = rotate([1.0, 0.0], rng.range(0.0, std::f32::consts::TAU));
        let span = (c.pos[1] + c.half_height_m * 0.6 - c.floor_y).max(0.0);
        let floor_want = c.floor_y + rng.range(0.0, 0.8) * span;
        let cy_guess = floor_want + p.floor_cut * hy;
        let off = wall_radius(&c, cy_guess) + rx * 0.35;
        let (x, z) = (c.pos[0] + dir[0] * off, c.pos[2] + dir[1] * off);
        let bumps = ctx.chamber_bumps(hy);
        if !ctx.deep_at(x, z, rx + bumps + 2.0) {
            continue;
        }
        let (cy, floor_y) = ctx.chamber_y(x, z, rx, hy, floor_want);
        if floor_y < deepest || floor_want - floor_y > 4.0 {
            continue;
        }
        let centre = [x, cy, z];
        if !ctx.chamber_free_but(centre, rx, hy, 6.0, Some((attempt, ci))) {
            continue;
        }
        let node = d.room(centre, rx, hy, floor_y);
        d.lobes.push((node, ci));
        ctx.placed.push(Placed {
            c: centre,
            rx,
            hy,
            family: (attempt, ci),
        });
        d.plans.push(Plan {
            a: ci,
            b: node,
            ra: 1.0,
            rb: 1.0,
            kind: EdgeKind::Inside,
            fixed: true,
            optional: false,
            step: d.step,
            path: vec![c.pos, [x, c.pos[1], z]],
        });
        made += 1;
    }
}

/// Gives the bent path of a tunnel and the radius at each point.
fn bend(ctx: &Ctx, plan: &Plan, seed: u32) -> (Vec<[f32; 3]>, Vec<f32>) {
    let p = ctx.p;
    let (a, b) = (plan.path[0], plan.path[plan.path.len() - 1]);
    let flat = dist2([a[0], a[2]], [b[0], b[2]]);
    let dy = a[1] - b[1];
    let full = (flat * flat + dy * dy).sqrt();
    let n = ((full / p.segment_m).ceil() as usize).max(1);
    let side = if flat > 1e-3 {
        [-(b[2] - a[2]) / flat, (b[0] - a[0]) / flat]
    } else {
        [1.0, 0.0]
    };
    let r_lo = p.squeeze_width_min_m * 0.5;
    let r_hi = p.tunnel_width_max_m * 0.5;
    let mut path = Vec::with_capacity(n + 1);
    let mut radii = Vec::with_capacity(n + 1);
    for j in 0..=n {
        let t = j as f32 / n as f32;
        let window = (4.0 * t * (1.0 - t)).min(1.0);
        let s = t * full;
        let wave =
            |salt: u32, wavelength: f32| gradient_noise(s / wavelength, 0.5, seed ^ salt).value;
        let mut q = lerp3(a, b, t);
        let lateral = p.bend_m * window * wave(0x1, p.bend_wavelength_m);
        q[0] += side[0] * lateral;
        q[2] += side[1] * lateral;
        q[1] += p.bend_up_m * window * wave(0x2, p.bend_wavelength_m * 0.7);
        // Keep the bent tunnel in the part of the zone for caves.
        let r_flat = (q[0] * q[0] + q[2] * q[2]).sqrt();
        let limit = ctx.deep - ctx.tube_top(plan.ra.max(plan.rb)) - 1.0;
        if r_flat > limit && r_flat > 0.0 {
            q[0] *= limit / r_flat;
            q[2] *= limit / r_flat;
        }
        let r = plan.ra + (plan.rb - plan.ra) * t;
        let r = r * (1.0 + p.radius_wobble * window * wave(0x3, 30.0));
        path.push(q);
        radii.push(r.clamp(r_lo, r_hi));
    }
    (path, radii)
}

/// Moves the inner points of a tunnel down where its roof is too thin.
/// Gives the number of parts that still have a thin roof.
fn keep_roof(ctx: &Ctx, path: &mut [[f32; 3]], radii: &[f32], bottom: f32) -> usize {
    let p = ctx.p;
    let n = path.len();
    if n < 2 {
        return 0;
    }
    for _ in 0..8 {
        let mut moved = false;
        for j in 0..n - 1 {
            let (a, b) = (path[j], path[j + 1]);
            let mid = [(a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5];
            let half = dist2([a[0], a[2]], [b[0], b[2]]) * 0.5;
            let r = radii[j].max(radii[j + 1]);
            let top = ctx.tube_top(r);
            let y_max =
                ctx.land.min_disc(mid[0], mid[1], half + top) - p.roof_min_m - ROOF_SAFETY_M - top;
            let need = a[1].max(b[1]) - y_max;
            if need <= 0.0 {
                continue;
            }
            // Only the inner points move. The ends belong to nodes.
            for i in [j, j + 1] {
                if i > 0 && i < n - 1 && path[i][1] > y_max {
                    path[i][1] = y_max.max(bottom + radii[i]);
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    let mut faults = 0;
    for j in 0..n - 1 {
        let (a, b) = (path[j], path[j + 1]);
        let mid = [(a[0] + b[0]) * 0.5, (a[2] + b[2]) * 0.5];
        let half = dist2([a[0], a[2]], [b[0], b[2]]) * 0.5;
        let r = radii[j].max(radii[j + 1]);
        let top = ctx.tube_top(r);
        let y_max = ctx.land.min_disc(mid[0], mid[1], half + top) - p.roof_min_m - top;
        if a[1].max(b[1]) > y_max + 0.01 {
            faults += 1;
        }
    }
    faults
}
