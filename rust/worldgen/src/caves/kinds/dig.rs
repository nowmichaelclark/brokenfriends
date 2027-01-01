//! The tools that the recipes of the kinds use: they dig passages, rooms,
//! shafts and ways out, and keep rock over them.
//!
//! All heights here are heights of a floor. A passage grows step by step and
//! turns away where the rock over it gets thin, so a recipe always gives a
//! cave that fits its hill. Where a passage goes out into the day, it becomes
//! a mouth.

use super::super::build::{dist2, Land, Rng};
use super::super::duct::{AirForm, AirOwner, Duct, Skin, Stone, StoneShape};
use super::super::field::grain_depth;
use super::super::forms::{PoolPlan, Sponge, DIP};
use super::super::grain::{Grain, GrainWorld};
use super::super::{
    CaveEdge, CaveExtra, CaveNode, CaveParams, EdgeKind, Mouth, MouthFront, MouthKind, NodeKind,
};
use super::{fronts, Place};
use crate::caves::noise3::noise3;
use crate::detmath::{sin_cos, smoothstep};
use crate::geology::{Geology, Rock};
use crate::noise::hash2;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub(super) type V3 = [f32; 3];

/// The rock over a cave of these kinds, away from its mouths, in metres. The
/// obstacles dig up to 0.55 m into the ground later.
pub(super) const ROOF_M: f32 = 5.0;
/// Under water the roof is this thick.
const WET_ROOF_M: f32 = 14.0;
/// From the open air to the place with a full roof: a longer way is a trench.
const THIN_MAX_M: f32 = 30.0;
/// The roof of a mouth is this part of the height of its passage.
const LIP_PART: f32 = 0.56;
/// The open part of the way in is at most so many widths long.
const OPEN_WIDTHS: f32 = 1.7;
const OPEN_LEAST_M: f32 = 6.0;
/// The ground is cut where the cave air is nearer than this.
const CRUST_M: f32 = 2.2;
/// How far the heading of a way out swings to both sides.
const SWING: f32 = 0.32;
/// The step of a way out, in metres.
const STEP_M: f32 = 3.0;

/// The lowest ground in square cells, for fast roof checks.
pub(super) struct LowMap {
    half: f32,
    fine: (f32, usize, Vec<f32>),
    coarse: (f32, usize, Vec<f32>),
}

impl LowMap {
    pub fn new(land: &Land) -> Self {
        let make = |cell: f32| {
            let n = (2.0 * land.half / cell).ceil() as usize;
            let mut low = vec![f32::MAX; n * n];
            let h = land.h;
            for (i, y) in h.data.iter().enumerate() {
                let x = (((i % h.size) as f32 * h.spacing) / cell) as usize;
                let z = (((i / h.size) as f32 * h.spacing) / cell) as usize;
                let c = &mut low[z.min(n - 1) * n + x.min(n - 1)];
                *c = c.min(*y);
            }
            (cell, n, low)
        };
        Self {
            half: land.half,
            fine: make(4.0f32.max(land.h.spacing)),
            coarse: make(20.0),
        }
    }

    /// The lowest ground in a square of half side `r`, or a little lower.
    pub fn at(&self, x: f32, z: f32, r: f32) -> f32 {
        let (cell, n, low) = if r > 26.0 { &self.coarse } else { &self.fine };
        let i = |v: f32| (((v + self.half) / cell).floor().max(0.0) as usize).min(n - 1);
        let mut out = f32::MAX;
        // One metre more: the ground between two samples of two cells.
        let r = r + 1.0;
        for iz in i(z - r)..=i(z + r) {
            for ix in i(x - r)..=i(x + r) {
                out = out.min(low[iz * n + ix]);
            }
        }
        out
    }
}

/// The ground of the zone, and what the caves made so far took of it.
pub(super) struct Ground<'a> {
    pub land: Land<'a>,
    pub low: LowMap,
    pub safe: f32,
    pub deep: f32,
    pub start: [f32; 2],
    /// All mouths (x, z, radius).
    pub mouths: Vec<[f32; 3]>,
    pub geology: &'a Geology,
    pub params: &'a CaveParams,
    /// The height of the lowest level where the water stood.
    pub level_y: f32,
    /// The halls of the caves so far.
    pub rooms: Vec<super::deep::Room>,
}

impl Ground<'_> {
    pub fn safe_at(&self, x: f32, z: f32, r: f32) -> bool {
        x.hypot(z) + r <= self.safe
    }

    pub fn deep_at(&self, x: f32, z: f32, r: f32) -> bool {
        x.hypot(z) + r <= self.deep
    }

    /// The nearest height where the water stood still. All systems of a world
    /// share these levels.
    pub fn level_near(&self, y: f32) -> f32 {
        let step = self.geology.stand_m;
        self.level_y + ((y - self.level_y) / step).round().max(0.0) * step
    }
}

/// The cross-section of a passage at one point.
#[derive(Clone, Copy, Debug)]
pub(super) struct Sect {
    pub half: f32,
    pub high: f32,
    pub prof: [f32; 4],
    pub lean: [f32; 2],
    pub round: f32,
}

impl Sect {
    /// Straight walls and a flat roof.
    pub fn slot(half: f32, high: f32) -> Self {
        Self {
            half,
            high,
            prof: [1.0; 4],
            lean: [0.0; 2],
            round: 0.4 * half.min(high * 0.5),
        }
    }

    /// Nearly round: a tube that water filled.
    pub fn oval(half: f32, high: f32) -> Self {
        Self {
            prof: [0.62, 1.0, 0.95, 0.5],
            round: 0.5 * half.min(high * 0.5),
            ..Self::slot(half, high)
        }
    }

    pub fn prof(mut self, prof: [f32; 4]) -> Self {
        self.prof = prof;
        self
    }

    pub fn round(mut self, m: f32) -> Self {
        self.round = m;
        self
    }

    pub fn lean(mut self, lean: [f32; 2]) -> Self {
        self.lean = lean;
        self
    }

    /// The radius of the ball that fits in it, for the graph.
    pub fn r(&self) -> f32 {
        let wide = self.half * (self.prof[0].max(self.prof[1]));
        wide.min(self.high * 0.5)
    }
}

/// A point of a passage: the floor and the section there.
pub(super) type Step = (V3, Sect);

/// The form of a stretch of a passage.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Form {
    /// As its kind made it.
    Pipe,
    /// The old round way, and the deep trench of the last stream under it.
    Keyhole,
    /// A weak bed that opened: wide and low.
    Bed,
    /// A crack that opened: narrow and tall.
    Crack,
    /// The roof fell in: a gallery like a hall.
    Gallery,
    /// The floor sinks under still water.
    Dip,
}

/// How often a rock has each form ([`Form::ALL`]).
fn forms_of(rock: Rock) -> [f32; 6] {
    match rock {
        Rock::Limestone | Rock::Marble | Rock::Gypsum => [1.0, 2.0, 1.5, 1.0, 1.0, 1.1],
        Rock::Salt | Rock::Ice => [1.0, 1.6, 0.4, 1.6, 0.8, 0.8],
        Rock::Sandstone | Rock::Mudstone | Rock::Ironstone => [1.0, 0.4, 2.0, 0.7, 1.5, 0.5],
        Rock::Granite | Rock::Quartzite | Rock::Basalt => [1.0, 0.2, 0.6, 2.0, 1.5, 0.5],
    }
}

impl Form {
    const ALL: [Self; 6] = [
        Self::Pipe,
        Self::Keyhole,
        Self::Bed,
        Self::Crack,
        Self::Gallery,
        Self::Dip,
    ];

    /// The section of a stretch, from the section of its kind. `k` (0 to 1) is
    /// the same for the whole stretch.
    fn at(self, (p, s): Step, k: f32) -> Step {
        match self {
            Self::Pipe => (p, s),
            Self::Keyhole => {
                let deep = 2.4 + 0.5 * s.high.min(8.0) + 3.0 * k;
                let high = s.high.min(9.0) + deep;
                // The upper third is the pipe, and the rest is the trench.
                let half = s.half.max(2.2);
                let slot = (1.15 / half).max(0.32);
                (
                    up(p, -deep),
                    Sect {
                        half,
                        high,
                        prof: [slot, slot, 1.0, 0.7],
                        round: 0.6,
                        ..s
                    },
                )
            }
            Self::Bed => (
                p,
                Sect {
                    half: (s.half * (1.9 + 1.1 * k)).clamp(4.0, 13.0),
                    high: 1.9 + 1.0 * k,
                    prof: [1.0, 1.0, 0.96, 0.9],
                    lean: [0.0; 2],
                    round: 0.3,
                },
            ),
            Self::Crack => (
                p,
                Sect {
                    half: (s.half * 0.5).clamp(1.15, 1.8),
                    high: (s.high * (1.6 + k) + 4.0).min(30.0),
                    prof: [0.95, 1.0, 0.95, 0.75],
                    round: 0.5,
                    ..s
                },
            ),
            Self::Gallery => (
                p,
                Sect {
                    half: (s.half * (1.5 + 0.7 * k)).clamp(4.0, 14.0),
                    high: (s.high * (1.2 + 0.6 * k)).clamp(6.0, 18.0),
                    prof: [1.0, 1.0, 0.8, 0.45],
                    lean: [0.0; 2],
                    round: 1.0,
                },
            ),
            Self::Dip => {
                let deep = 2.2 + 2.2 * k;
                (
                    up(p, -deep),
                    Sect {
                        half: s.half.clamp(2.2, 5.0),
                        high: deep + 1.5 + 0.8 * k,
                        prof: [0.8, 1.0, 0.9, 0.6],
                        lean: [0.0; 2],
                        round: 0.7,
                    },
                )
            }
        }
    }
}

/// The way in from the open air: the first place with a full roof.
#[derive(Clone, Copy)]
pub(super) struct Door {
    pub node: usize,
    pub at: V3,
    /// The heading into the hill.
    pub way: f32,
}

pub(super) fn dir(a: f32) -> [f32; 2] {
    let (s, c) = sin_cos(a);
    [c, s]
}

/// The heading of a direction on the ground.
pub(super) fn heading(d: [f32; 2]) -> f32 {
    // A small search: the caves use no `atan2` from the standard library.
    let mut best = (f32::MIN, 0.0);
    for i in 0..256 {
        let a = i as f32 * TAU / 256.0;
        let u = dir(a);
        let dot = u[0] * d[0] + u[1] * d[1];
        if dot > best.0 {
            best = (dot, a);
        }
    }
    best.1
}

pub(super) fn go(p: V3, a: f32, m: f32) -> V3 {
    let d = dir(a);
    [p[0] + d[0] * m, p[1], p[2] + d[1] * m]
}

pub(super) fn up(p: V3, m: f32) -> V3 {
    [p[0], p[1] + m, p[2]]
}

pub(super) fn flat(a: V3, b: V3) -> f32 {
    dist2([a[0], a[2]], [b[0], b[2]])
}

/// One cave system while a recipe digs it.
pub(super) struct Dig<'a> {
    pub on: &'a Ground<'a>,
    pub rock: Rock,
    pub nodes: Vec<CaveNode>,
    pub edges: Vec<CaveEdge>,
    pub mouths: Vec<Mouth>,
    pub air: Vec<AirForm>,
    pub stones: Vec<Stone>,
    pub extra: CaveExtra,
    /// How smooth the walls are, next to the usual rock (1).
    pub rough: f32,
    pub seed: u32,
    /// The kind has its own rock wherever it is (lava).
    pub one_rock: bool,
    /// How much the size of a passage changes along its way (0 to 1).
    pub vary: f32,
    /// How often a way has a gallery along its wall, and how deep the trench in
    /// its floor is: 1 is normal.
    pub floors: [f32; 2],
}

impl<'a> Dig<'a> {
    pub fn new(on: &'a Ground<'a>, rock: Rock, seed: u32) -> Self {
        Self {
            on,
            rock,
            nodes: Vec::new(),
            edges: Vec::new(),
            mouths: Vec::new(),
            air: Vec::new(),
            stones: Vec::new(),
            extra: CaveExtra::default(),
            rough: 1.0,
            seed,
            one_rock: false,
            vary: 0.0,
            floors: [1.0; 2],
        }
    }

    /// The bumps of a wall in a passage of this size at `p`: the rock there
    /// gives them.
    pub fn skin(&self, p: V3, half: f32, high: f32) -> Skin {
        // The big bumps and the ridges as parts of the size. A hard rock has
        // few of them: its shape comes from its grain (`grain.rs`).
        let rock = if self.one_rock {
            self.rock
        } else {
            self.on.geology.rock_at(p[0], p[2])
        };
        let (bumps, rough): (f32, f32) = match rock {
            Rock::Limestone => (0.08, 0.0),
            Rock::Marble => (0.12, 0.0),
            Rock::Gypsum => (0.05, 0.0),
            Rock::Salt => (0.12, 0.05),
            Rock::Sandstone => (0.07, 0.0),
            Rock::Quartzite => (0.03, 0.0),
            Rock::Mudstone => (0.14, 0.08),
            Rock::Basalt => (0.06, 0.0),
            Rock::Granite => (0.03, 0.0),
            Rock::Ironstone => (0.1, 0.0),
            Rock::Ice => (0.1, 0.0),
        };
        let s = half.min(high * 0.5);
        let grain = GrainWorld::of(rock);
        let mut k = Skin {
            bumps: (bumps * s).min(2.5) * self.rough,
            rough: (rough * s).min(1.4) * self.rough,
            layers: grain_depth(grain, s),
        };
        // A narrow way stays open: 1 m voxels.
        let all = k.bumps + k.rough + 0.5 * k.layers;
        let most = if s < 1.6 { 0.25 * s } else { 0.4 * s };
        if all > most {
            let f = most / all;
            k = Skin {
                bumps: k.bumps * f,
                rough: k.rough * f,
                layers: k.layers * f,
            };
        }
        k
    }

    /// How much is dug so far, for [`Dig::back_to`].
    pub fn mark(&self) -> [usize; 5] {
        [
            self.nodes.len(),
            self.edges.len(),
            self.mouths.len(),
            self.air.len(),
            self.stones.len(),
        ]
    }

    /// Takes away all that was dug since the mark.
    pub fn back_to(&mut self, [nodes, edges, mouths, air, stones]: [usize; 5]) {
        self.nodes.truncate(nodes);
        self.edges.truncate(edges);
        self.mouths.truncate(mouths);
        self.air.truncate(air);
        self.stones.truncate(stones);
    }

    // ---- the ground ----

    pub fn ground(&self, p: V3) -> f32 {
        self.on.land.at(p[0], p[2])
    }

    /// The rock over a passage at a point.
    pub fn cover(&self, p: V3, s: &Sect) -> f32 {
        let wide = s.half * s.prof.iter().copied().fold(0.0, f32::max);
        let lean = s.lean[0].hypot(s.lean[1]) * s.high;
        self.on.low.at(p[0], p[2], wide + lean + 1.0) - p[1] - s.high
    }

    /// True if a passage fits here with a roof of `roof` metres.
    pub fn fits_with(&self, p: V3, s: &Sect, roof: f32) -> bool {
        let skin = self.skin(p, s.half, s.high);
        let cover = self.cover(p, s) - skin.bumps - 0.5 * skin.layers;
        cover >= roof
            && self.on.deep_at(p[0], p[2], s.half + 8.0)
            && (cover >= WET_ROOF_M || !self.wet(p, s.half + 2.0))
    }

    pub fn fits(&self, p: V3, s: &Sect) -> bool {
        self.fits_with(p, s, ROOF_M)
    }

    /// True if a new part of a passage fits from `a` to `b`, with rock beside
    /// it too: a steep hill can end just past its wall.
    pub fn has_room(&self, a: V3, b: V3, s: &Sect, roof: f32) -> bool {
        const BESIDE_M: f32 = 2.5;
        let wide = Sect {
            half: s.half + BESIDE_M,
            ..*s
        };
        [0.0, 0.5, 1.0].iter().all(|t| {
            let q = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
            self.fits_with(q, &wide, roof)
        })
    }

    /// Water near a point (the sheets of a fall too).
    pub fn wet(&self, p: V3, r: f32) -> bool {
        self.on.land.wet(p[0], p[2], r)
    }

    // ---- the graph ----

    fn node(&mut self, n: CaveNode) -> usize {
        self.nodes.push(n);
        self.nodes.len() - 1
    }

    /// A point where ways meet, `r` over the floor.
    pub fn joint(&mut self, floor: V3, s: &Sect) -> usize {
        let r = s.r();
        self.node(CaveNode {
            pos: up(floor, r),
            radius_m: r,
            half_height_m: 0.0,
            floor_y: floor[1] + r,
            relief_m: 0.0,
            kind: NodeKind::Joint,
            mouth_path_m: f32::INFINITY,
            own: false,
        })
    }

    /// A room with no air yet (`add`).
    pub fn room(&mut self, floor: V3, half: f32, high: f32) -> usize {
        self.node(CaveNode {
            pos: up(floor, high * 0.4),
            radius_m: half,
            half_height_m: high * 0.6,
            floor_y: floor[1],
            relief_m: 0.0,
            kind: NodeKind::Chamber,
            mouth_path_m: f32::INFINITY,
            own: true,
        })
    }

    /// A round room: a ball that a flat floor cuts at `cut` of its half
    /// height under the middle.
    pub fn ball(&mut self, c: V3, r: f32, flat: f32, cut: f32) -> usize {
        self.node(CaveNode {
            pos: c,
            radius_m: r,
            half_height_m: r * flat,
            floor_y: c[1] - cut * r * flat,
            relief_m: 0.0,
            kind: NodeKind::Chamber,
            mouth_path_m: f32::INFINITY,
            own: false,
        })
    }

    /// Adds air to a room: a line from `a` to `b` (the same point: round).
    pub fn add(&mut self, node: usize, a: V3, b: V3, s: Sect) {
        let skin = self.skin(a, s.half, s.high);
        self.air.push(AirForm {
            duct: Duct {
                a,
                b,
                half: [s.half; 2],
                high: [s.high; 2],
                prof: s.prof,
                lean: s.lean,
                round: s.round,
                facet: [0.0; 2],
            },
            owner: AirOwner::Room(node),
            skin,
            relief_m: 0.0,
        });
    }

    /// The relief of the floors of a room.
    pub fn rough_floor(&mut self, node: usize, m: f32) {
        self.nodes[node].relief_m = m;
        for f in &mut self.air {
            if f.owner == AirOwner::Room(node) {
                f.relief_m = m;
            }
        }
    }

    /// Links a room with a joint in it.
    pub fn inside(&mut self, a: usize, b: usize) {
        let path = vec![self.nodes[a].pos, self.nodes[b].pos];
        self.edge(a, b, path, vec![1.0; 2], EdgeKind::Inside, false);
    }

    fn edge(
        &mut self,
        a: usize,
        b: usize,
        path: Vec<V3>,
        radii: Vec<f32>,
        kind: EdgeKind,
        own: bool,
    ) -> usize {
        let length_m = path
            .windows(2)
            .map(|w| {
                let v = [w[1][0] - w[0][0], w[1][1] - w[0][1], w[1][2] - w[0][2]];
                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt()
            })
            .sum::<f32>()
            .max(0.01);
        self.edges.push(CaveEdge {
            a,
            b,
            radius_start_m: radii[0],
            radius_end_m: radii[radii.len() - 1],
            noise_seed: hash2(self.edges.len() as i32, 5, self.seed),
            kind,
            path,
            radii,
            length_m,
            own,
        });
        self.edges.len() - 1
    }

    /// The same passage in short steps: a long straight one is a pipe, with no
    /// place for a change.
    fn finer(&self, steps: &[Step]) -> Vec<Step> {
        const LONG_M: f32 = 7.0;
        let mut out = vec![steps[0]];
        for w in steps.windows(2) {
            let ((a, s), (b, t)) = (w[0], w[1]);
            let far = flat(a, b);
            let n = if self.vary > 0.0 && s.prof == t.prof && far > (a[1] - b[1]).abs() {
                (far / LONG_M).ceil().max(1.0) as i32
            } else {
                1
            };
            for i in 1..n {
                let k = i as f32 / n as f32;
                let mix = |x: f32, y: f32| x + (y - x) * k;
                out.push((
                    [0, 1, 2].map(|j| mix(a[j], b[j])),
                    Sect {
                        half: mix(s.half, t.half),
                        high: mix(s.high, t.high),
                        round: mix(s.round, t.round),
                        ..s
                    },
                ));
            }
            out.push(w[1]);
        }
        out
    }

    /// A passage with squeezes, wide low rooms and tall slots along its way,
    /// with no two places the same for long. Its two ends stay as they are, and
    /// so does each part where the rock over it is thin.
    ///
    /// Also gives the dips that hold water: a place in each, and the level.
    fn varied(&self, steps: &[Step]) -> (Vec<Step>, Vec<(V3, f32)>) {
        let (steps, wet) = self.stretches(steps);
        let mut out = steps.clone();
        let n = out.len();
        if self.vary <= 0.0 || n < 3 {
            return (out, wet);
        }
        for i in 1..n - 1 {
            // A dip keeps its shape: its water has a roof over it.
            if wet.iter().any(|w| flat(w.0, steps[i].0) < 12.0) {
                continue;
            }
            let (p, s) = steps[i];
            let (a, b) = (steps[i - 1].0, steps[i + 1].0);
            if (a[1] - b[1]).abs() > 0.8 * flat(a, b) || self.cover(p, &s) < ROOF_M + 3.0 {
                continue;
            }
            let v = |m: f32, k: u32| {
                let f = noise3(p[0] / m, p[1] / m, p[2] / m, self.seed ^ k);
                (1.9 * f).clamp(-1.0, 1.0) * self.vary
            };
            let (wide, tall) = (v(17.0, 0x5A1), v(23.0, 0x5A2));
            // A squeeze is nearly half as wide, and a room twice.
            let k = if wide < 0.0 {
                1.0 + 0.45 * wide
            } else {
                1.0 + 1.1 * wide
            };
            let l = if tall < 0.0 {
                1.0 + 0.4 * tall
            } else {
                1.0 + 1.2 * tall
            };
            // The wall leans in at the floor or at the roof: a keyhole, a tent, a
            // trough. A round pipe is only one of them.
            let (low, top) = (1.0 + 0.5 * v(19.0, 0x5A5), 1.0 + 0.65 * v(21.0, 0x5A6));
            let part = [low, 0.5 + 0.5 * low, 0.5 + 0.5 * top, top];
            let half = (s.half * k).max(s.half.min(1.3));
            let mut prof = s.prof;
            for (own, by) in prof.iter_mut().zip(part) {
                *own = (*own * by).clamp((0.9 / half).min(*own), 1.35);
            }
            let t = Sect {
                half,
                high: (s.high * l).max(s.high.min(1.7)),
                prof,
                ..s
            };
            // It winds from side to side, and its floor goes up and down.
            let far = flat(a, b).max(0.1);
            let side = v(18.0, 0x5A3) * (1.5 * s.half).min(5.0) / far;
            let rise = v(16.0, 0x5A4) * (0.3 * s.high).min(1.4);
            let q = [
                p[0] - (b[2] - a[2]) * side,
                p[1] + rise,
                p[2] + (b[0] - a[0]) * side,
            ];
            if self.fits_with(q, &t, ROOF_M + 2.0) {
                out[i] = (q, t);
            } else if t.half <= s.half && t.high <= s.high {
                out[i].1 = t;
            }
        }
        (out, wet)
    }

    /// Cuts a passage into stretches of 14 to 36 m, each with a form of its own.
    /// The rock says which forms are common. A pipe that water filled is only one
    /// of them: a stream saws a deep trench under it (a keyhole), a weak bed opens
    /// as a wide low slot, a crack as a tall narrow one, a thin roof falls and
    /// leaves a gallery, and a floor that sinks holds water.
    fn stretches(&self, steps: &[Step]) -> (Vec<Step>, Vec<(V3, f32)>) {
        let mut out = steps.to_vec();
        let mut wet = Vec::new();
        let n = out.len();
        if self.vary <= 0.0 || n < 4 {
            return (out, wet);
        }
        let first = steps[0].0;
        let place = |v: f32| (v * 4.0).round() as i32;
        let key = hash2(place(first[0]), place(first[2]), self.seed ^ 0x57E7);
        let mut rng = Rng::new(key, 21);
        let mut last = Form::Pipe;
        let mut i = 1;
        while i < n - 1 {
            // The steps of this stretch.
            let long = rng.range(14.0, 36.0);
            let mut far = 0.0;
            let mut to = i;
            while to < n - 1 && far < long {
                far += flat(steps[to - 1].0, steps[to].0);
                to += 1;
            }
            let (p, _) = steps[i];
            let rock = if self.one_rock {
                self.rock
            } else {
                self.on.geology.rock_at(p[0], p[2])
            };
            let mut w = forms_of(rock);
            // Two stretches with one form are one long pipe again.
            w[last as usize] = 0.0;
            let form = Form::ALL[rng.pick(&w)];
            let (a, b) = (steps[i - 1].0, steps[to.min(n - 1)].0);
            let run: f32 = steps[i - 1..=to.min(n - 1)]
                .windows(2)
                .map(|v| flat(v[0].0, v[1].0))
                .sum();
            let steep = (a[1] - b[1]).abs() > 0.55 * run;
            let k = rng.f();
            if !steep && rng.f() < 0.6 + 0.4 * self.vary {
                let made: Vec<Step> = (i..to).map(|j| form.at(steps[j], k)).collect();
                let deep_enough = to - i >= 2 || form != Form::Dip;
                if deep_enough
                    && made
                        .iter()
                        .all(|(q, s)| self.fits_with(*q, s, ROOF_M + 2.0))
                {
                    for (j, step) in made.into_iter().enumerate() {
                        out[i + j] = step;
                    }
                    if form == Form::Dip {
                        // The water stands under the floor at both ends.
                        let m = (i + to) / 2;
                        wet.push((up(out[m].0, 0.4), a[1].min(b[1]) - 0.35));
                    }
                    last = form;
                }
            }
            i = to;
        }
        (out, wet)
    }

    /// Digs a passage from node `a` to node `b` along the steps.
    pub fn way(&mut self, a: usize, b: usize, steps: &[Step]) -> usize {
        let (steps, wet) = self.varied(&self.finer(steps));
        let steps = &if self.vary > 0.0 {
            necked(&steps)
        } else {
            steps
        };
        let path: Vec<V3> = steps.iter().map(|(p, s)| up(*p, s.r())).collect();
        let radii = steps.iter().map(|(_, s)| s.r()).collect();
        let e = self.edge(a, b, path, radii, EdgeKind::Tunnel, true);
        self.along(e, steps);
        self.levels(e, steps);
        self.events(e, steps, (0.0, 1.0));
        for (at, level) in wet {
            self.pool(at, level);
            if let Some(p) = self.extra.pools.last_mut() {
                p.note = DIP;
            }
        }
        e
    }

    /// Digs a passage with exactly these steps.
    pub fn plain_way(&mut self, a: usize, b: usize, steps: &[Step]) -> usize {
        let steps = &necked(steps);
        let path: Vec<V3> = steps.iter().map(|(p, s)| up(*p, s.r())).collect();
        let radii = steps.iter().map(|(_, s)| s.r()).collect();
        let e = self.edge(a, b, path, radii, EdgeKind::Tunnel, true);
        self.along(e, steps);
        e
    }

    /// Things that break up a passage, one every few steps: a side loop round an
    /// island of rock, a blind alcove, a place where the roof fell in, a chimney.
    /// Water makes loops, and a hard rock falls in blocks.
    /// `over`: the part of the edge `e` that the steps are.
    pub fn events(&mut self, e: usize, steps: &[Step], over: (f32, f32)) {
        /// Two events are at least this far apart, and more in a wide passage.
        const APART_M: f32 = 7.0;
        let n = steps.len();
        if self.vary <= 0.0 || n < 3 {
            return;
        }
        let along = (n - 1) as f32;
        let parts = along / (over.1 - over.0).max(1e-3);
        let mut rng = Rng::new(hash2(e as i32, 0x6E1, self.seed), 9);
        let mut since = rng.range(0.0, 2.0 * APART_M);
        for i in 1..n - 1 {
            let ((o, _), (p, s), (q, _)) = (steps[i - 1], steps[i], steps[i + 1]);
            let far = flat(o, q);
            since += flat(o, p);
            let steep = (o[1] - q[1]).abs() > 0.6 * far;
            if steep || far < 1.0 || s.half < 1.2 || since < APART_M + 2.0 * s.half {
                continue;
            }
            // A lava tube and a grid of cracks have fewer of them.
            if rng.f() > 0.85 * self.vary {
                since = 0.5 * APART_M;
                continue;
            }
            let rock = if self.one_rock {
                self.rock
            } else {
                self.on.geology.rock_at(p[0], p[2])
            };
            let [looped, alcove, fall, chimney] = match rock {
                Rock::Limestone | Rock::Marble | Rock::Gypsum => [3.0, 1.5, 1.0, 1.5],
                Rock::Salt | Rock::Ice => [1.5, 1.0, 0.7, 2.5],
                Rock::Sandstone | Rock::Mudstone | Rock::Ironstone => [1.5, 2.5, 2.0, 0.5],
                Rock::Granite | Rock::Quartzite | Rock::Basalt => [1.0, 1.5, 3.0, 1.0],
            };
            let turn = heading([q[0] - o[0], q[2] - o[2]]);
            let side = turn
                + if rng.f() < 0.5 {
                    0.25 * TAU
                } else {
                    -0.25 * TAU
                };
            let part = over.0 + (over.1 - over.0) * i as f32 / along;
            let pick = rng.f() * (looped + alcove + fall + chimney);
            let before = self.air.len();
            if pick < looped {
                // The loop leaves the passage, goes round an island and comes back.
                let half = s.half * rng.range(0.45, 0.8);
                let out = s.half + half + rng.range(1.2, 2.2 + 0.5 * s.half);
                let rise = rng.range(-0.1, 0.4) * s.high;
                let c = Sect {
                    half: half.max(1.0),
                    high: (s.high * rng.range(0.5, 0.9)).max(1.9),
                    ..s
                };
                let m = up(go(p, side, out), rise);
                let len = (1.3 * out).max(0.4 * far);
                let (a, b) = (go(m, turn, -0.35 * len), go(m, turn, 0.35 * len));
                let (u, v) = (go(p, turn, -len), go(p, turn, len));
                if self.has_room(a, b, &c, ROOF_M + 1.0) {
                    // Its ends are in the passage only where that goes straight on.
                    let near = |k: V3, w: V3| if flat(k, p) > flat(w, p) { w } else { k };
                    let (u, v) = (near(u, o), near(v, q));
                    for (k, w) in [(u, a), (a, b), (b, v)] {
                        self.air.push(self.piece(e, (k, c), (w, c), part, parts));
                    }
                }
            } else if pick < looped + alcove {
                let half = (s.half * rng.range(0.5, 1.1)).max(1.0);
                let c = Sect {
                    half,
                    high: (s.high * rng.range(0.35, 0.8)).max(1.8),
                    ..s
                };
                let end = Sect {
                    half: 0.7 * half,
                    high: 0.7 * c.high,
                    ..c
                };
                // Now and then it is a balcony over the floor.
                let foot = up(p, rng.f().powi(2) * 0.5 * s.high);
                let k = go(
                    up(foot, rng.range(0.0, 0.15) * s.high),
                    side + rng.range(-0.5, 0.5),
                    s.half + rng.range(1.0, 2.4) * half,
                );
                if self.has_room(foot, k, &c, ROOF_M + 1.0) {
                    self.air
                        .push(self.piece(e, (foot, c), (k, end), part, parts));
                }
            } else if pick < looped + alcove + fall {
                // The roof came down: a dome over a pile that leaves a way round.
                let c = Sect {
                    half: s.half * rng.range(1.15, 1.6),
                    high: s.high * rng.range(1.3, 1.9) + 1.0,
                    prof: [1.0, 1.0, 0.85, 0.45],
                    ..s
                };
                let half = 0.6 * c.half;
                let (a, b) = (go(p, turn, -half), go(p, turn, half));
                if self.has_room(a, b, &c, ROOF_M + 2.0) {
                    self.air.push(self.piece(e, (a, c), (b, c), part, parts));
                    let m = go(p, side, 0.45 * c.half);
                    let size = (0.16 * c.half + 0.25, 0.42 * c.half + 0.35);
                    let n = 5 + (1.6 * c.half) as usize;
                    self.rubble(&mut rng, m, 0.95 * c.half, n.min(16), size, 0.25 * s.high);
                }
            } else {
                // Water came down here once: a bell in the roof that goes up.
                let half = (s.half * rng.range(0.45, 0.8)).clamp(1.0, 5.0);
                let c = Sect {
                    half,
                    high: s.high * rng.range(1.6, 2.8) + 2.0,
                    prof: [1.2, 1.1, 0.9, 0.5],
                    ..s
                };
                let k = go(p, side, rng.range(0.0, 0.7) * s.half);
                let b = go(k, turn, 0.4 * half);
                if self.has_room(k, b, &c, ROOF_M + 1.0) {
                    self.air.push(self.piece(e, (k, c), (b, c), part, parts));
                }
            }
            if self.air.len() > before {
                since = 0.0;
            }
        }
    }

    /// Old water left more than one floor: a gallery along the wall, some way up,
    /// that the bear can climb to, and a trench that the last stream cut into the
    /// floor. Both start and end at nothing.
    fn levels(&mut self, e: usize, steps: &[Step]) {
        let n = steps.len();
        if self.vary <= 0.0 || n < 4 {
            return;
        }
        let along = (n - 1) as f32;
        let mut add: Vec<AirForm> = Vec::new();
        for i in 0..n - 1 {
            let ((a, s), (b, t)) = (steps[i], steps[i + 1]);
            // Not at the ends, where other ways meet this one.
            let mid = |k: usize| k > 0 && k + 1 < n;
            let far = flat(a, b);
            if !(mid(i) || mid(i + 1)) || far < 1.5 || (a[1] - b[1]).abs() > 0.5 * far {
                continue;
            }
            let at = |p: V3, m: f32, k: u32| {
                noise3(p[0] / m, p[1] / m, p[2] / m, self.seed ^ k) * self.vary.min(1.0)
            };
            let side = [-(b[2] - a[2]) / far, (b[0] - a[0]) / far];
            // The gallery: on one side for the whole way.
            let left = if hash2(e as i32, 0x6A1, self.seed) & 1 == 0 {
                1.0
            } else {
                -1.0
            };
            let shelf = |k: usize, p: V3, s: &Sect| {
                let on = if mid(k) {
                    smoothstep(
                        0.02,
                        0.2,
                        at(p, 31.0, 0x6A2) + 0.12 * (self.floors[0] - 1.0),
                    )
                } else {
                    0.0
                };
                let high = (0.42 * s.high).clamp(1.7, 3.2);
                let up = (0.45 * s.high).clamp(1.8, 5.0);
                let half = (0.55 * s.half).clamp(0.9, 2.6);
                let out = left * (s.half * 0.85 + 0.75 * half * on - half * (1.0 - on));
                let foot = [p[0] + side[0] * out, p[1] + up, p[2] + side[1] * out];
                (
                    foot,
                    Sect {
                        half,
                        high,
                        prof: [1.0, 1.0, 0.9, 0.6],
                        lean: [0.0; 2],
                        ..*s
                    },
                    on,
                )
            };
            let (p, q) = (shelf(i, a, &s), shelf(i + 1, b, &t));
            if s.high.min(t.high) > 4.0
                && p.2.max(q.2) > 0.0
                && self.fits_with(p.0, &p.1, ROOF_M + 1.0)
                && self.fits_with(q.0, &q.1, ROOF_M + 1.0)
            {
                add.push(self.piece(e, (p.0, p.1), (q.0, q.1), i as f32 / along, along));
            }
            // The trench winds in the floor.
            let slot = |k: usize, p: V3, s: &Sect| {
                let on = if mid(k) {
                    smoothstep(0.0, 0.22, at(p, 37.0, 0x6A3))
                } else {
                    0.0
                };
                let deep = on * (0.35 * s.half + 0.7).min(2.6) * self.floors[1];
                let half = (0.3 * s.half).clamp(0.7, 1.8);
                let out = at(p, 9.0, 0x6A4) * (s.half * s.prof[0] - half).max(0.0);
                let foot = [p[0] + side[0] * out, p[1] - deep, p[2] + side[1] * out];
                (
                    foot,
                    Sect {
                        half,
                        high: deep + 1.0,
                        prof: [0.8, 0.9, 1.0, 1.1],
                        lean: [0.0; 2],
                        ..*s
                    },
                    on,
                )
            };
            let (p, q) = (slot(i, a, &s), slot(i + 1, b, &t));
            if self.floors[1] > 0.0 && s.half.min(t.half) > 2.0 && p.2.max(q.2) > 0.0 {
                add.push(self.piece(e, (p.0, p.1), (q.0, q.1), i as f32 / along, along));
            }
        }
        self.air.extend(add);
    }

    /// One piece of air along the edge `e`, from the part `t` of it on.
    fn piece(&self, e: usize, (a, s): Step, (b, t): Step, from: f32, along: f32) -> AirForm {
        AirForm {
            duct: Duct {
                a,
                b,
                half: [s.half, t.half],
                high: [s.high, t.high],
                prof: s.prof,
                lean: s.lean,
                round: s.round.min(t.round),
                facet: [0.0; 2],
            },
            owner: AirOwner::Way(e, from, from + 1.0 / along),
            skin: self.skin(a, s.half.min(t.half), s.high.min(t.high)),
            relief_m: 0.0,
        }
    }

    /// Digs a long passage as a row of edges, each of `every` steps. Gives
    /// the joints with their floors, the far end last.
    pub fn chain(&mut self, from: usize, steps: &[Step], every: usize) -> Vec<(usize, V3)> {
        let mut out = Vec::new();
        let (mut node, mut i) = (from, 0);
        while i + 1 < steps.len() {
            let k = (i + every).min(steps.len() - 1);
            let next = self.joint(steps[k].0, &steps[k].1);
            self.way(node, next, &steps[i..=k]);
            out.push((next, steps[k].0));
            (node, i) = (next, k);
        }
        out
    }

    /// Adds more air along the edge `e`.
    pub fn along(&mut self, e: usize, steps: &[Step]) {
        let n = steps.len().saturating_sub(1).max(1) as f32;
        for (i, w) in steps.windows(2).enumerate() {
            let ((a, s), (b, t)) = (w[0], w[1]);
            let skin = self.skin(a, s.half.min(t.half), s.high.min(t.high));
            self.air.push(AirForm {
                duct: Duct {
                    a,
                    b,
                    half: [s.half, t.half],
                    high: [s.high, t.high],
                    prof: s.prof,
                    lean: s.lean,
                    round: s.round.min(t.round),
                    facet: [0.0; 2],
                },
                owner: AirOwner::Way(e, i as f32 / n, (i + 1) as f32 / n),
                skin,
                relief_m: 0.0,
            });
        }
    }

    /// A round tunnel (capsules) between two nodes.
    pub fn tube(&mut self, a: usize, b: usize, ra: f32, rb: f32) {
        let path = vec![self.nodes[a].pos, self.nodes[b].pos];
        self.edge(a, b, path, vec![ra, rb], EdgeKind::Tunnel, false);
    }

    /// An upright shaft: from the node `low` (floor at `floor`) up to `top_y`.
    /// Gives the node at its top.
    pub fn shaft(&mut self, low: usize, floor: V3, top_y: f32, s: Sect) -> usize {
        let high = top_y - floor[1];
        let s = Sect { high, ..s };
        let r = s.half * s.prof[3].min(s.prof[2]);
        let top = [
            floor[0] + s.lean[0] * high,
            top_y - r.min(high * 0.4),
            floor[2] + s.lean[1] * high,
        ];
        let n = self.node(CaveNode {
            pos: top,
            radius_m: r,
            half_height_m: 0.0,
            floor_y: top[1],
            relief_m: 0.0,
            kind: NodeKind::Joint,
            mouth_path_m: f32::INFINITY,
            own: false,
        });
        let from = self.nodes[low].pos;
        let foot = [floor[0], from[1].max(floor[1] + 0.5), floor[2]];
        let path = vec![top, foot, from];
        let radii = vec![r, s.half * s.prof[0], self.nodes[low].radius_m.min(s.half)];
        let e = self.edge(n, low, path, radii, EdgeKind::Shaft, true);
        let mut skin = self.skin(floor, s.half, s.half * 2.0);
        skin.layers *= 0.5;
        self.air.push(AirForm {
            duct: Duct {
                a: floor,
                b: floor,
                half: [s.half; 2],
                high: [high; 2],
                prof: s.prof,
                lean: s.lean,
                round: s.round,
                facet: self.block_way(floor, s.half),
            },
            owner: AirOwner::Way(e, 1.0, 0.0),
            skin,
            relief_m: 0.0,
        });
        n
    }

    /// The outline of a shaft: hard rock falls out between its cracks, so the
    /// hole is a block. Water and lava leave a round one.
    fn block_way(&self, at: V3, half: f32) -> [f32; 2] {
        let g = &self.on.geology;
        let hard = matches!(
            GrainWorld::of(g.rock_at(at[0], at[2])),
            Grain::Slabs | Grain::Blocks | Grain::Columns | Grain::Beds
        );
        if self.one_rock || !hard || half < 1.4 {
            return [0.0; 2];
        }
        let v = (at[0] * 0.37 + at[2] * 0.61).rem_euclid(1.0);
        g.joints[usize::from(v < 0.4)].map(|j| j * (1.0 + 0.5 * v))
    }

    // ---- the day ----

    fn mouth_free(&self, x: f32, z: f32, r: f32) -> bool {
        let near = |m: &[f32; 3]| dist2([m[0], m[1]], [x, z]) < m[2] + r + 16.0;
        !self.on.mouths.iter().any(near)
            && !self
                .mouths
                .iter()
                .any(|m| near(&[m.pos[0], m.pos[2], m.radius_m]))
            && dist2(self.on.start, [x, z]) > r + 34.0
    }

    /// True if an opening here comes up to the opening of another mouth than the
    /// last one: two holes that touch have a blade of ground between them.
    fn by_another(&self, p: V3, half: f32) -> bool {
        const GAP_M: f32 = 9.0;
        let near = |x: f32, z: f32, r: f32| dist2([x, z], [p[0], p[2]]) < r + half + GAP_M;
        let own = self.mouths.len().saturating_sub(1);
        self.on.mouths.iter().any(|m| near(m[0], m[1], m[2]))
            || self.mouths[..own].iter().any(|m| {
                let r = m.radius_m.max((m.exempt_radius_m - 5.0) / 1.4);
                near(m.pos[0], m.pos[2], r)
            })
    }

    /// A hole in the ground over a shaft: a pit. `floor` is the floor under
    /// it, `half` its half width at the ground. Gives false if it does not
    /// fit (water, a mouth beside it, a steep slope).
    pub fn pit(&mut self, low: usize, floor: V3, s: Sect) -> bool {
        let r = s.half * s.prof[3];
        let (x, z) = (floor[0], floor[2]);
        if !self.on.safe_at(x, z, r + 10.0) || !self.mouth_free(x, z, r) || self.wet(floor, r + 3.0)
        {
            return false;
        }
        let y = self.ground(floor);
        let (_, slope) = self.on.land.uphill(x, z);
        if slope > 1.3 || y - floor[1] < 4.0 {
            return false;
        }
        let top = y + 1.5 + slope * (r + 2.0);
        let node = self.shaft(low, floor, top, s);
        self.nodes[node].pos = [x, y + r, z];
        self.mouths.push(Mouth {
            pos: [x, y, z],
            kind: MouthKind::Sinkhole,
            radius_m: r,
            node,
            facing: [0.0, 0.0],
            exempt_radius_m: r * 1.4 + 5.0 + slope * 3.0,
            front: MouthFront::Ground,
        });
        if let Some(e) = self.edges.last_mut() {
            e.path[0] = [x, y + r, z];
        }
        let wide = self.break_rim([x, y, z], y - floor[1], r, slope);
        if let Some(m) = self.mouths.last_mut() {
            m.exempt_radius_m += 1.4 * (wide - r).max(0.0);
        }
        true
    }

    /// The rim of a pit falls in, bed by bed, more on one side: shelves that go
    /// down round the pit, some open to the sky and some under an overhang. The
    /// hole gets an uneven outline, and the bear can climb out from shelf to
    /// shelf. Gives how far the open part goes from the middle. `at` is the
    /// middle on the ground.
    fn break_rim(&mut self, at: V3, deep: f32, r: f32, slope: f32) -> f32 {
        /// From shelf to shelf, in metres.
        const DROP_M: f32 = 3.4;
        let mut rng = Rng::new(
            self.seed ^ (at[0] * 8.0) as i32 as u32,
            (at[2] * 8.0) as i32,
        );
        // Lava leaves round pits, and some pits are young.
        if self.one_rock || deep < 5.0 || rng.f() < 0.08 {
            return r;
        }
        let e = self.edges.len() - 1;
        let mut wide = r;
        let form = rng.f();
        let mut slid = false;
        if form < 0.55 {
            // One side slid in: a slope of rubble that the bear can walk down.
            let far = self.slump(&mut rng, at, deep, r, slope, e);
            slid = far > r;
            wide = wide.max(far);
        }
        if !slid && form < 0.8 {
            // The roof broke along a joint: the hole is a long gash.
            let way = self.on.geology.joints[usize::from(rng.f() < 0.4)];
            let long = r * rng.range(1.2, 2.4) + 1.0;
            let (back, on) = (long * rng.range(0.6, 1.0), long * rng.range(0.6, 1.0));
            let floor = at[1] - deep * rng.range(0.45, 0.85);
            let end = |t: f32| [at[0] + way[0] * t, floor, at[2] + way[1] * t];
            // As wide as the pit in the middle and narrow at both ends, so its
            // sides run on from the wall of the pit with no sharp corner.
            for t in [-back, on] {
                let tip = (r * rng.range(0.4, 0.7)).clamp(2.4, 4.5).min(r);
                if self.open_cut(end(t), end(0.0), [tip, 0.93 * r], slope, e, 0.6) {
                    wide = wide.max(t.abs() + tip);
                }
            }
        }
        let n = ((deep / DROP_M) as usize).clamp(1, 6);
        let turn = rng.range(0.9, 1.5) * if rng.f() < 0.5 { 1.0 } else { -1.0 };
        let mut way = rng.range(0.0, TAU);
        let open = usize::from(!slid) + usize::from(rng.f() < 0.6);
        for k in 0..n {
            // The open ones are wide steps on the side that fell in.
            let (far, half) = if k < open {
                (
                    r * rng.range(0.5, 0.85),
                    (r * rng.range(0.8, 1.0)).clamp(1.6, 9.0),
                )
            } else {
                (
                    r * rng.range(0.75, 1.1),
                    (r * rng.range(0.5, 0.8)).clamp(0.9, 4.5),
                )
            };
            let d = dir(way);
            way += turn;
            let c = [at[0] + d[0] * far, at[2] + d[1] * far];
            let ground = self.ground([c[0], at[1], c[1]]);
            let floor = at[1] - deep * (k as f32 + rng.range(0.45, 0.8)) / (n as f32 + 0.3);
            if !self.on.safe_at(c[0], c[1], half + 8.0)
                || self.wet([c[0], floor, c[1]], half + 3.0)
                || (k < open && self.by_another([c[0], floor, c[1]], half))
                || ground - floor < 1.0
            {
                continue;
            }
            let high = if k < open {
                wide = wide.max(far + half);
                ground - floor + 1.5 + slope * (half + 2.0)
            } else {
                // A roof of rock stays over it.
                let most = ground - floor - 2.5 - slope * (half + 1.0);
                let high = rng.range(2.4, 4.2).min(most);
                if high < 1.8 {
                    continue;
                }
                high
            };
            let s =
                Sect::slot(half, high).prof([1.0, 0.95, 0.95, if k < open { 1.15 } else { 0.7 }]);
            let foot = [c[0], floor, c[1]];
            let skin = self.skin(foot, half, high.min(half * 2.0));
            self.air.push(AirForm {
                duct: Duct {
                    a: foot,
                    b: foot,
                    half: [s.half; 2],
                    high: [s.high; 2],
                    prof: s.prof,
                    lean: s.lean,
                    round: s.round,
                    facet: [0.0; 2],
                },
                owner: AirOwner::Way(e, ((ground - floor) / deep).min(1.0), 0.0),
                skin,
                relief_m: 0.0,
            });
        }
        wide
    }

    /// A slope of fallen rock from the ground down into a pit. Gives how far it
    /// goes from the middle of the pit.
    fn slump(&mut self, rng: &mut Rng, at: V3, deep: f32, r: f32, slope: f32, e: usize) -> f32 {
        let steep = rng.range(0.5, 0.8);
        let long = (deep * rng.range(0.55, 0.9) / steep).min(19.0);
        let first = rng.range(0.0, TAU);
        for k in 0..10 {
            // The last tries are shorter: a small bite out of the rim.
            let long = if k < 5 { long } else { 0.55 * long };
            let d = dir(first + k as f32 * 2.4);
            let out = [at[0] + d[0] * (r + long), at[1], at[2] + d[1] * (r + long)];
            // It starts with a step: an edge as thin as soil has no clear line.
            let top = self.ground(out) - 1.4;
            // Not up a hill: the trench would be as deep as the pit.
            if (top - at[1]).abs() > 0.25 * long {
                continue;
            }
            let half = [
                (r * rng.range(0.75, 1.15)).clamp(2.8, 6.0),
                r * rng.range(0.85, 0.95),
            ];
            let foot = [at[0], top - steep * (r + long), at[2]];
            if foot[1] < at[1] - deep + 0.5 {
                continue;
            }
            if self.open_cut([out[0], top, out[2]], foot, half, slope, e, 0.3) {
                // The rock of the slope lies on it, the most of it low down.
                for t in [0.2f32, 0.42, 0.68] {
                    let q = [0, 1, 2].map(|k| foot[k] + ([out[0], top, out[2]][k] - foot[k]) * t);
                    let n = ((1.1 - t) * (4.0 + 0.5 * long)) as usize;
                    let big = (0.6, 2.4 - 1.4 * t);
                    self.rubble(rng, q, 0.75 * half[1], n, big, 0.25);
                }
                return r + long + half[0];
            }
        }
        r
    }

    /// Air that is open to the sky from `a` to `b`, for the rim of a pit.
    fn open_cut(&mut self, a: V3, b: V3, half: [f32; 2], slope: f32, e: usize, t: f32) -> bool {
        let wide = half[0].max(half[1]);
        let mut over = 0.0f32;
        for i in 0..=6 {
            let f = i as f32 / 6.0;
            let p = [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * f);
            if !self.on.safe_at(p[0], p[2], wide + 8.0)
                || self.wet(p, wide + 3.0)
                || self.by_another(p, wide)
            {
                return false;
            }
            // The roof is a straight line over the ends, and the ground is not.
            let ends = [a, b].map(|q| self.ground(q) - q[1]);
            let need = self.ground(p) - p[1];
            over = over.max(need - (ends[0] + (ends[1] - ends[0]) * f));
        }
        let more = over + 1.5 + slope * (wide + 2.0);
        let high = [a, b].map(|q| (self.ground(q) - q[1]).max(0.0) + more);
        let skin = self.skin(b, wide, wide * 1.5);
        self.air.push(AirForm {
            duct: Duct {
                a,
                b,
                half,
                high,
                prof: [0.8, 0.95, 1.0, 1.15],
                lean: [0.0; 2],
                round: 0.4,
                facet: [0.0; 2],
            },
            owner: AirOwner::Way(e, t, 0.0),
            skin,
            relief_m: 0.0,
        });
        true
    }

    /// The steps of a way out from `from`, or `None`. The way keeps its roof
    /// until the slope cuts it.
    /// Its roof comes down toward the day, so the opening is no long trench.
    fn way_out(&self, from: V3, way: f32, s: &Sect, max_m: f32, fall: f32) -> Option<Vec<Step>> {
        let low = Sect {
            high: (s.high * LIP_PART).max(2.8).min(s.high),
            ..*s
        };
        let most = (OPEN_WIDTHS * 2.0 * s.half.min(3.0)).max(OPEN_LEAST_M);
        // The lowest ground over the way and its two sides.
        let least = |q: V3, way: f32| {
            let side = |m: f32| self.ground(go(q, way + 0.5 * PI, m * s.half));
            self.ground(q).min(side(0.8)).min(side(-0.8))
        };
        let mut open = 0.0;
        let mut out: Vec<Step> = Vec::new();
        let (mut p, mut thin) = (from, 0.0);
        let n = (max_m / STEP_M).ceil() as i32;
        // A long way out swings a little: it is no pipe.
        let phase = (from[0] * 0.37 + from[2] * 0.61).rem_euclid(TAU);
        let heading = way;
        for i in 0..=n {
            let bend =
                sin_cos(phase + i as f32 * 0.19).0 + 0.6 * sin_cos(i as f32 * 0.53 - phase).0;
            let way = heading + SWING * bend;
            let g = self.ground(p);
            if g <= p[1] + 0.2 && i > 0 {
                // Out. The ground in front stays low, so it is no hollow.
                let q = go(p, way, 5.0 + s.half * 0.5);
                // A wide way ends in a wide round front: it would cut a hole in
                // the other side of a gully.
                let meets = |k: i32| {
                    let far = s.half + 2.5;
                    let q = go(p, way + 0.35 * k as f32, far);
                    self.ground(q) > p[1] + 1.0
                };
                if s.half > 3.0 && (-3..=3).any(meets) {
                    return None;
                }
                if self.ground(q) > p[1] + 1.0 || !self.on.safe_at(p[0], p[2], s.half + 12.0) {
                    return None;
                }
                if !self.mouth_free(p[0], p[2], s.half.min(6.0)) || self.wet(p, s.half + 3.0) {
                    return None;
                }
                // In a sheer cliff no sample of the ground lies in a low
                // opening, so there would be a door with no hole.
                let seen = |k: &i32| {
                    let g = self.ground(go(p, way, 1.0 - *k as f32));
                    g > p[1] - 0.3 && g < p[1] + low.high - 0.3
                };
                if (0..9).filter(seen).count() < 2 {
                    return None;
                }
                out.push((go(p, way, 1.0), low));
                let n = out.len();
                for (i, st) in out.iter_mut().enumerate() {
                    let t = ((n - 1 - i) as f32 / 4.0).min(1.0);
                    st.1.high = low.high + (s.high - low.high) * t;
                }
                // With its real heights: only a short part is open.
                let bare = |(q, t): &&Step| least(*q, way) < q[1] + t.high + CRUST_M;
                if out.iter().filter(bare).count() as f32 * STEP_M > most + STEP_M {
                    return None;
                }
                return Some(out);
            }
            // No roof here, or a crust that the mouth takes away: only a short
            // part of the way may be so.
            // A gully beside the way takes the roof too.
            if least(p, way) < p[1] + low.high + CRUST_M {
                open += STEP_M;
                if open > most {
                    return None;
                }
            }
            if !self.on.safe_at(p[0], p[2], s.half + 8.0) {
                return None;
            }
            if self.cover(p, s) < ROOF_M {
                thin += STEP_M;
                if thin > THIN_MAX_M || self.wet(p, s.half + 2.0) {
                    return None;
                }
            } else if thin > 6.0 {
                // Under the next hill again: no.
                return None;
            }
            out.push((p, *s));
            p = go(p, way, STEP_M);
            p[1] += fall * STEP_M;
        }
        None
    }

    /// Digs a way out to the day from `node` with its floor at `from`. It
    /// tries the headings in their order.
    pub fn exit(&mut self, node: usize, from: V3, ways: &[f32], s: Sect, max_m: f32) -> bool {
        for &w in ways {
            for fall in [-0.03, -0.25] {
                if let Some(steps) = self.way_out(from, w, &s, max_m, fall) {
                    self.open(node, &steps, w);
                    return true;
                }
            }
        }
        false
    }

    /// Digs more ways out, of different forms, until the system has `goal`
    /// mouths: a large cave is a way through its hill. `most_m` is the longest
    /// of them.
    pub fn more_doors(&mut self, rng: &mut Rng, goal: usize, most_m: f32) {
        // From the joints nearest to the day first.
        let mut spots: Vec<(f32, usize, V3)> = (0..self.nodes.len())
            .filter(|n| self.mouths.iter().all(|m| m.node != *n))
            .map(|n| {
                let c = &self.nodes[n];
                let y = if c.kind == NodeKind::Chamber {
                    c.floor_y
                } else {
                    c.pos[1] - c.radius_m
                };
                let p = [c.pos[0], y, c.pos[2]];
                let near = |m: f32| {
                    (0..8)
                        .map(|k| self.ground(go(p, k as f32 * 0.785, m)) - y)
                        .fold(f32::MAX, f32::min)
                };
                let day = near(25.0).min(near(50.0) + 15.0).min(near(90.0) + 40.0);
                (day + 12.0 * rng.f(), n, p)
            })
            .collect();
        spots.sort_by(|a, b| a.0.total_cmp(&b.0));
        for (k, &(_, node, p)) in spots.iter().take(40).enumerate() {
            if self.mouths.len() >= goal {
                break;
            }
            let apart = self
                .mouths
                .iter()
                .all(|m| dist2([m.pos[0], m.pos[2]], [p[0], p[2]]) > 24.0);
            if !apart {
                continue;
            }
            let form = (k as u32 + rng.below(4)) % 4;
            let s = match form {
                0 => {
                    Sect::slot(rng.range(1.2, 1.7), rng.range(4.0, 8.0)).prof([1.0, 1.0, 0.85, 0.5])
                }
                1 => Sect::slot(rng.range(3.0, 5.0), rng.range(2.8, 3.6)).round(1.0),
                2 => Sect::oval(rng.range(1.7, 3.2), rng.range(3.2, 5.2)),
                // From above.
                _ => Sect::slot(rng.range(1.8, 4.2), 10.0).prof([1.1, 1.0, 0.9, 0.95]),
            };
            if form == 3 && self.ground(p) - p[1] < 55.0 {
                self.pit(node, p, s);
                continue;
            }
            let at = rng.range(0.0, TAU);
            let ways: Vec<f32> = (0..7).map(|k| at + k as f32 * 0.9).collect();
            // The day side first: the shortest way wins.
            for m in [30.0, 60.0, most_m] {
                if m <= most_m && self.exit(node, p, &ways, s, m) {
                    break;
                }
            }
        }
    }

    /// Makes the mouth of a way out.
    fn open(&mut self, node: usize, steps: &[Step], way: f32) {
        let (last, s) = steps[steps.len() - 1];
        let end = self.joint(last, &s);
        let mut back: Vec<Step> = steps.to_vec();
        back.reverse();
        // The mouth is the edge from the outside in.
        let e = self.way(end, node, &back);
        // On the ground where the slope meets the floor.
        let foot = back
            .iter()
            .position(|(p, _)| self.ground(*p) > p[1] + 0.35 * s.high)
            .unwrap_or(1);
        let foot = back[foot].0;
        let covered = back
            .iter()
            .find(|(p, s)| self.cover(*p, s) >= ROOF_M)
            .map_or(back[back.len() - 1].0, |q| q.0);
        let reach = flat(foot, covered).max(flat(foot, last));
        let line: Vec<V3> = back.iter().map(|q| q.0).collect();
        let wide = self.flare(e, foot, &line, &s);
        let d = dir(way);
        self.mouths.push(Mouth {
            pos: [foot[0], self.ground(foot), foot[2]],
            kind: MouthKind::Hillside,
            radius_m: s.r().min(9.0),
            node: end,
            facing: [-d[0], -d[1]],
            exempt_radius_m: reach + wide + 6.0,
            front: MouthFront::Ground,
        });
    }

    /// Opens the last metres of a way to an arch that is wider than the way:
    /// frost and rain broke the rock away there, and it lies on one side. Gives
    /// how far the mouth reaches from its foot. `foot`: where the floor comes to the
    /// day. `line`: the floor of the way, from the outside in.
    fn flare(&mut self, e: usize, foot: V3, line: &[V3], s: &Sect) -> f32 {
        let mut rng = Rng::new(hash2(e as i32, 0xF1A, self.seed), 5);
        let half = (s.half * rng.range(1.4, 2.5) + rng.range(0.3, 1.8)).min(8.0);
        // A few mouths stay as the water left them. A round hole in a wall looks
        // drilled, so it is always broken.
        let round = s.half > 1.5 && s.prof[0] < 0.8 && s.prof[3] < 0.7;
        if !round && (rng.f() > 0.75 || half < s.half + 0.8) {
            return s.half;
        }
        let half = half.max((1.25 * s.half).min(9.0));
        if self.wet(foot, half + 4.0) {
            return s.half;
        }
        let high = (half * rng.range(0.8, 1.3)).clamp(2.2, 1.25 * s.high.max(3.0));
        let long = half * rng.range(0.8, 1.4);
        let [half, far] = self.break_open(e, foot, line, s, [half, high, long], &mut rng);
        half + far
    }

    /// Opens a mouth of `size` (half its width, its height, how far it goes in) in
    /// the outline of its rock, where the rock closes over the way: `line` is the floor of
    /// the way from the outside in, and `foot` a place on it. Gives half the width of
    /// the mouth, and how far from its foot the rock closes.
    pub fn break_open(
        &mut self,
        e: usize,
        foot: V3,
        line: &[V3],
        s: &Sect,
        [half, high, long]: [f32; 3],
        rng: &mut Rng,
    ) -> [f32; 2] {
        /// The rock may come over the way this far from its foot.
        const CUT_MAX_M: f32 = 34.0;
        let mut floor = Vec::new();
        for w in line.windows(2) {
            let n = (flat(w[0], w[1]) / 0.5).ceil().max(1.0) as usize;
            floor.extend((0..n).map(|i| {
                let t = i as f32 / n as f32;
                [0, 1, 2].map(|k| w[0][k] + t * (w[1][k] - w[0][k]))
            }));
        }
        let Some(start) =
            (0..floor.len()).min_by(|a, b| flat(floor[*a], foot).total_cmp(&flat(floor[*b], foot)))
        else {
            return [s.half, 0.0];
        };
        let far = |i: usize| flat(floor[i], foot);
        // The face of the hill: where the rock closes over the way. Its inner end
        // has a roof: if not, the mouth is a trench. In a low bank it is smaller.
        let place = [1.0f32, 0.75, 0.55].into_iter().find_map(|k| {
            let (half, high) = ((k * half).max(1.1 * s.half), k * high);
            let face = (start..floor.len())
                .take_while(|i| far(*i) < CUT_MAX_M)
                .find(|i| self.ground(floor[*i]) - floor[*i][1] >= high + 0.5)?;
            let inner = Sect {
                half: s.half.min(half),
                high: s.high.min(high),
                ..*s
            };
            let end = (face..floor.len())
                .take_while(|i| flat(floor[*i], floor[face]) < 1.8 * k * long)
                .find(|i| {
                    flat(floor[*i], floor[face]) >= 0.5 * k * long
                        && self.cover(floor[*i], &inner) >= 1.5
                })?;
            Some((half, high, face, floor[end]))
        });
        let Some((half, high, face, end)) = place else {
            return [s.half, 0.0];
        };
        // The ground in front of the face broke away with it.
        let first = (start..=face)
            .find(|i| flat(floor[*i], floor[face]) <= half)
            .unwrap_or(face);
        let (out, face) = (floor[first], floor[face]);
        let way = flat(out, end).max(0.1);
        let into = heading([(end[0] - out[0]) / way, (end[2] - out[2]) / way]);
        let side = into
            + if rng.f() < 0.5 {
                0.25 * TAU
            } else {
                -0.25 * TAU
            };
        // The air of the arch goes on in front of it. Where the other side of a
        // gully stands there, it would cut a hole in that.
        let front = go(out, into, -1.5);
        let meets = |half: f32| {
            (1..=4).any(|k| {
                let far = 2.0 + (half + 2.0) * k as f32 / 4.0;
                [-0.9f32, -0.45, 0.0, 0.45, 0.9]
                    .iter()
                    .any(|a| self.ground(go(front, into + PI + a, far)) > front[1] + 0.8)
            })
        };
        let Some(part) = [1.0f32, 0.75, 0.55, 0.4]
            .into_iter()
            .find(|k| half * k >= 1.1 * s.half.min(half / 1.1) && !meets(half * k))
        else {
            return [s.half, 0.0];
        };
        let (half, high) = (part * half, part * high);
        // More to one side: no arch is even.
        let off = rng.range(0.0, 0.5) * (half - s.half).max(0.0);
        let out = go(go(out, side, off), into, -1.5);
        if !self.on.safe_at(face[0], face[2], half + 8.0) {
            return [s.half, 0.0];
        }
        let own = self.on.geology.rock_at(foot[0], foot[2]);
        let own = if self.one_rock { self.rock } else { own };
        for p in fronts::parts(own, rng, half, high, side) {
            // Inside, the pieces come together to the way.
            let deep = Sect {
                half: p.sect.half.min(s.half),
                high: p.sect.high.min(s.high),
                ..p.sect
            };
            let to = go(end, side, (0.4 * p.side).clamp(-0.6 * s.half, 0.6 * s.half));
            let from = (go(out, side, p.side), p.sect);
            self.air.push(self.piece(e, from, (to, deep), 0.0, 4.0));
        }
        let pile = go(go(face, side, 0.62 * half), into, 0.25 * long);
        let size = (0.12 * half + 0.25, 0.32 * half + 0.35);
        self.rubble(rng, pile, 0.5 * half, 4 + half as usize, size, 0.12 * half);
        let middle = up(face, 0.5 * high);
        self.extra.faces.push((middle, half.max(0.6 * high) + 2.0));
        [half, flat(foot, face)]
    }

    /// A mouth at the open end `node` of a way that is there already.
    pub fn open_end(&mut self, node: usize, q: V3, s: &Sect, facing: [f32; 2], reach: f32) {
        self.mouths.push(Mouth {
            pos: [q[0], self.ground(q), q[2]],
            kind: MouthKind::Hillside,
            radius_m: s.r().min(9.0),
            node,
            facing,
            exempt_radius_m: reach,
            front: MouthFront::Ground,
        });
    }

    /// The way in at a place on a slope: goes into the hill until the roof
    /// is full, and `throat` metres on.
    pub fn door(&mut self, at: &Place, s: Sect, throat: f32) -> Option<Door> {
        self.door_at(at, at.y - 0.4, s, throat)
    }

    /// The way in from flat land: a hole that fell in, with a pile of rock at
    /// its foot. The cave starts at the foot.
    fn drop_in(&mut self, at: &Place, s: Sect, throat: f32) -> Option<Door> {
        let mut r = Rng::new(self.seed, 77);
        let way = r.range(0.0, TAU);
        let roof = ROOF_M + 3.0 + r.range(0.0, 26.0) + throat * 0.4;
        let hole = Sect::slot(r.range(1.8, 3.2) + 3.6 * r.f() * r.f(), 10.0);
        // Straight walls: the bear climbs out again.
        let hole = hole.prof([1.0, r.range(0.85, 1.1), 1.0, r.range(1.0, 1.25)]);
        for part in [1.0, 0.65, 0.35] {
            let deep = s.high + (roof * part).max(ROOF_M + 2.0);
            let floor = [at.x, at.y - deep, at.z];
            if !self.fits(floor, &s) {
                continue;
            }
            let node = self.joint(floor, &s);
            if !self.pit(node, floor, hole) {
                return None;
            }
            let side = go(floor, way + PI, hole.half * 0.4);
            let n = 4 + (hole.half * 2.0) as usize;
            self.rubble(&mut r, side, hole.half * 1.1, n, (0.8, 2.4), 1.6);
            return Some(Door {
                node,
                at: floor,
                way,
            });
        }
        None
    }

    pub fn door_at(&mut self, at: &Place, y: f32, s: Sect, throat: f32) -> Option<Door> {
        if at.flat() {
            return self.drop_in(at, s, throat);
        }
        let way = heading(at.up);
        let mut p = [at.x, y, at.z];
        let mut m = 0.0;
        while !self.fits(p, &s) {
            p = go(p, way, 2.0);
            m += 2.0;
            if m > THIN_MAX_M {
                return None;
            }
        }
        let first = p;
        let mut m = 0.0;
        while m < throat {
            let q = go(p, way, 2.0);
            if !self.fits(q, &s) {
                break;
            }
            p = q;
            m += 2.0;
        }
        let steps = self.way_out(first, way + PI, &s, THIN_MAX_M + 12.0, -0.02)?;
        let node = self.joint(p, &s);
        let steps: Vec<Step> = if flat(first, p) > 1.0 {
            std::iter::once((p, s)).chain(steps).collect()
        } else {
            steps
        };
        self.open(node, &steps, way + PI);
        Some(Door { node, at: p, way })
    }

    /// Goes on from a door until a bigger section fits. Gives the new end.
    pub fn deeper(&mut self, d: Door, small: Sect, need: &Sect, max_m: f32) -> Option<Door> {
        if self.fits(d.at, need) {
            return Some(d);
        }
        for turn in [0.0, 0.5, -0.5] {
            let mut p = d.at;
            let mut m = 0.0;
            while m < max_m {
                p = go(p, d.way + turn, 2.0);
                m += 2.0;
                if !self.fits(p, &small) {
                    break;
                }
                if self.fits(p, need) {
                    let node = self.joint(p, &small);
                    self.way(d.node, node, &[(d.at, small), (p, small)]);
                    return Some(Door {
                        node,
                        at: p,
                        way: d.way + turn,
                    });
                }
            }
        }
        None
    }

    // ---- growth ----

    /// Grows a passage from `from`: `next(i)` gives the section, the turn of
    /// the heading and the rise of the floor for the step `i`. It turns away
    /// where it does not fit, and ends where nothing fits.
    pub fn grow(
        &self,
        from: V3,
        mut way: f32,
        n: usize,
        step: f32,
        mut next: impl FnMut(usize) -> (Sect, f32, f32),
    ) -> (Vec<Step>, f32) {
        let mut out: Vec<Step> = Vec::new();
        let mut p = from;
        for i in 0..=n {
            let (s, turn, rise) = next(i);
            if i == 0 {
                out.push((p, s));
                continue;
            }
            way += turn;
            let found = [0.0f32, 0.35, -0.35, 0.8, -0.8, 1.3, -1.3]
                .iter()
                .find_map(|t| {
                    let mut q = go(p, way + t, step);
                    q[1] += rise;
                    let far = go(q, way + t, step * 0.8);
                    (self.fits(q, &s) && self.fits(far, &s)).then_some((q, way + t))
                });
            let Some((q, w)) = found else { break };
            (p, way) = (q, w);
            out.push((p, s));
        }
        (out, way)
    }

    // ---- things that stand and lie in a room ----

    /// A block of rock: its middle, half its sizes, its heading and tilt.
    pub fn block(&mut self, c: V3, mut half: V3, turn: f32, tilt: f32) {
        half.sort_by(|a, b| b.total_cmp(a));
        let (sy, cy) = sin_cos(turn);
        let (st, ct) = sin_cos(tilt);
        let e = [cy * ct, st, sy * ct];
        let u = [-cy * st, ct, -sy * st];
        let w = [
            e[1] * u[2] - e[2] * u[1],
            e[2] * u[0] - e[0] * u[2],
            e[0] * u[1] - e[1] * u[0],
        ];
        self.stones.push(Stone {
            shape: StoneShape::Block {
                c,
                axes: [e, w, u],
                half,
            },
            skin: Skin {
                bumps: 0.12 * half[2],
                rough: 0.1 * half[2],
                layers: 0.0,
            },
        });
    }

    /// Blocks that lie on a round floor of radius `r`. A pile is higher in
    /// the middle by `heap` metres.
    pub fn rubble(&mut self, rng: &mut Rng, c: V3, r: f32, n: usize, size: (f32, f32), heap: f32) {
        for _ in 0..n {
            let a = rng.range(0.0, TAU);
            let t = rng.f().max(rng.f() * 0.8);
            let big = size.0 + (size.1 - size.0) * rng.f() * rng.f();
            let q = go(c, a, t * r);
            let y = c[1] + heap * (1.0 - t) + big * rng.range(0.0, 0.35);
            let half = [big, big * rng.range(0.6, 0.95), big * rng.range(0.4, 0.75)];
            self.block(
                [q[0], y, q[2]],
                half,
                rng.range(0.0, TAU),
                rng.range(-0.5, 0.5),
            );
        }
    }

    /// A solid of rock with the shape of a duct.
    pub fn pillar(&mut self, a: V3, b: V3, s: Sect) {
        let mut skin = self.skin(a, s.half, s.half * 2.0);
        skin.bumps = skin.bumps.min(0.18 * s.half);
        self.stones.push(Stone {
            shape: StoneShape::Duct(Duct {
                a,
                b,
                half: [s.half; 2],
                high: [s.high; 2],
                prof: s.prof,
                lean: s.lean,
                round: s.round,
                facet: [0.0; 2],
            }),
            skin,
        });
    }

    pub fn pool(&mut self, at: V3, level: f32) {
        self.extra.pools.push(PoolPlan {
            at,
            level,
            gour: None,
            note: "a pool of a kind",
            lake: None,
        });
    }

    /// Rock like a sponge round a room: `lanes` stay open.
    pub fn sponge(&mut self, at: V3, rx: f32, hy: f32, cell: f32, lanes: Vec<(V3, V3, f32)>) {
        let u = |k: i32| hash2(k, self.stones.len() as i32, self.seed) as f32 / u32::MAX as f32;
        self.extra.sponges.push(Arc::new(Sponge {
            at,
            rx,
            hy,
            cell_m: cell,
            level: 0.55,
            mix: 0.3,
            shift: [u(1) * 40.0, u(2) * 40.0, u(3) * 40.0],
            lanes,
            seed: self.seed ^ 0x590,
        }));
    }

    /// Puts the blocks on what lies under them: the floor of a hollow, or a
    /// block below. A block that hangs a little over a floor makes a wedge that
    /// the bear gets stuck in. `more_air`: rooms that are not in this dig. A gap
    /// up to `far_m` closes: over it a block can be a bridge.
    pub fn settle_the_blocks(&mut self, more_air: &[Duct], far_m: f32) {
        const GAP_M: f32 = 0.15;
        /// It lies this deep in what holds it: a floor is not even.
        const SINK_M: f32 = 0.35;
        const STEP_M: f32 = 0.15;
        let air: Vec<(V3, V3, Duct)> = self
            .air
            .iter()
            .map(|f| f.duct)
            .chain(more_air.iter().copied())
            .map(|d| {
                let (lo, hi) = d.bounds();
                (lo, hi, d)
            })
            .collect();
        let mut balls: Vec<(V3, f32)> = self.stones.iter().map(|s| s.shape.ball()).collect();
        let mut order: Vec<usize> = (0..self.stones.len())
            .filter(|i| matches!(self.stones[*i].shape, StoneShape::Block { .. }))
            .collect();
        order.sort_by(|a, b| balls[*a].0[1].total_cmp(&balls[*b].0[1]).then(a.cmp(b)));
        for i in order {
            let StoneShape::Block { c, axes, half } = self.stones[i].shape else {
                continue;
            };
            // How far the block goes down under its middle.
            let deep = (0..3)
                .map(|a| half[a] / axes[a][1].abs().max(1e-3))
                .fold(f32::INFINITY, f32::min);
            let foot = up(c, -deep);
            let near: Vec<&Duct> = air
                .iter()
                .filter(|(lo, hi, _)| lo[0] < c[0] && hi[0] > c[0] && lo[2] < c[2] && hi[2] > c[2])
                .map(|f| &f.2)
                .collect();
            let under: Vec<usize> = (0..balls.len())
                .filter(|k| {
                    let ((b, r), d) = (balls[*k], balls[i].1 + far_m);
                    *k != i && flat(b, c) < r && b[1] < c[1] && c[1] - b[1] < r + d
                })
                .collect();
            let free = |down: f32| {
                let p = up(foot, -down);
                near.iter().any(|d| {
                    let (wall, floor) = d.parts(p);
                    wall.max(floor) < 0.0
                }) && under.iter().all(|k| self.stones[*k].shape.dist(p) > 0.0)
            };
            let steps = (far_m / STEP_M) as usize + 1;
            let Some(gap) = (0..=steps).map(|k| k as f32 * STEP_M).find(|d| !free(*d)) else {
                continue;
            };
            if gap > GAP_M {
                if let StoneShape::Block { c, .. } = &mut self.stones[i].shape {
                    c[1] -= gap + SINK_M;
                    balls[i].0[1] -= gap + SINK_M;
                }
            }
        }
    }

    /// Takes away the blocks that hang in the air (see [`drop_the_loose`]).
    pub fn drop_the_loose_blocks(&mut self) {
        let air: Vec<Boxed> = self.air.iter().map(|f| boxed(f.duct)).collect();
        let mut stones = std::mem::take(&mut self.stones);
        drop_the_loose(&mut stones, &air, |p| self.ground(p));
        self.stones = stones;
    }

    /// Keeps all the ways through a sponge open, also the ones that came after
    /// it.
    pub fn free_the_sponges(&mut self) {
        for s in &mut self.extra.sponges {
            let mut new = Sponge::clone(s);
            for e in self.edges.iter().filter(|e| e.own) {
                for (w, r) in e.path.windows(2).zip(e.radii.windows(2)) {
                    if flat(w[0], s.at).min(flat(w[1], s.at)) < s.rx + 14.0 {
                        new.lanes.push((w[0], w[1], r[0].max(r[1]) + 1.2));
                    }
                }
            }
            *s = Arc::new(new);
        }
    }

    /// Takes away the stones that close a way.
    pub fn free_the_ways(&mut self) {
        let mut ways = tunnels(&self.edges);
        // A shaft stays open down to the pile under it.
        for e in self.edges.iter().filter(|e| e.kind == EdgeKind::Shaft) {
            let (top, foot) = (e.path[0], e.path[1]);
            // No block lies on the place where the ways go on.
            if let Some(low) = e.path.get(2) {
                ways.push((*low, 1.2));
            }
            let mut y = foot[1] + 4.0;
            while y < top[1] {
                ways.push(([foot[0], y, foot[2]], (0.8 * e.radii[0]).min(1.8)));
                y += 1.5;
            }
        }
        // Nor on a place where two ways meet.
        let joints = self.nodes.iter().filter(|n| n.kind == NodeKind::Joint);
        ways.extend(joints.map(|n| (n.pos, 1.0)));
        // No block fills the middle of a room.
        let rooms: Vec<V3> = self
            .nodes
            .iter()
            .filter(|n| n.kind == NodeKind::Chamber)
            .map(|n| n.pos)
            .collect();
        self.stones.retain(|s| {
            let block = matches!(s.shape, StoneShape::Block { .. });
            !(block && rooms.iter().any(|q| s.shape.dist(*q) < 1.0) || closes(s, &ways))
        });
    }
}

/// The middle lines of the tunnels: points, and how much room each needs.
pub(super) fn tunnels(edges: &[CaveEdge]) -> Vec<(V3, f32)> {
    let mut ways: Vec<(V3, f32)> = Vec::new();
    for e in edges.iter().filter(|e| e.kind == EdgeKind::Tunnel) {
        for (w, r) in e.path.windows(2).zip(e.radii.windows(2)) {
            let n = (flat(w[0], w[1]).max((w[0][1] - w[1][1]).abs()) / 1.5)
                .ceil()
                .max(1.0);
            for k in 0..=n as i32 {
                let t = k as f32 / n;
                let q = [0, 1, 2].map(|i| w[0][i] + (w[1][i] - w[0][i]) * t);
                ways.push((q, (0.55 * r[0].min(r[1])).clamp(0.9, 1.8)));
            }
        }
    }
    ways
}

/// The middle lines of the tunnels of all caves.
pub(super) fn all_ways(made: &[super::super::CaveSystem]) -> Vec<(V3, f32)> {
    made.iter().flat_map(|s| tunnels(&s.edges)).collect()
}

/// True if a stone stands in one of the ways.
pub(super) fn closes(s: &Stone, ways: &[(V3, f32)]) -> bool {
    let (c, r) = s.shape.ball();
    ways.iter().any(|(q, free)| {
        let d = [q[0] - c[0], q[1] - c[1], q[2] - c[2]];
        let far = r + free;
        d[0] * d[0] + d[1] * d[1] + d[2] * d[2] < far * far && s.shape.dist(*q) < *free
    })
}

/// The network of a sponge room has open lanes for the ways of all caves.
pub(super) fn open_the_lanes(made: &mut [super::super::CaveSystem]) {
    let lines: Vec<Vec<(V3, V3, f32)>> = made
        .iter()
        .map(|s| {
            let ways = s.edges.iter().filter(|e| e.kind == EdgeKind::Tunnel);
            ways.flat_map(|e| e.path.windows(2).zip(e.radii.windows(2)))
                .map(|(w, r)| (w[0], w[1], r[0].max(r[1]) + 1.2))
                .collect()
        })
        .collect();
    for s in made.iter_mut() {
        for sponge in &mut s.extra.sponges {
            let (at, r) = (sponge.at, sponge.rx + 14.0);
            let new: Vec<_> = lines
                .iter()
                .flatten()
                .filter(|l| flat(l.0, at).min(flat(l.1, at)) < r)
                .filter(|l| !sponge.lanes.iter().any(|k| k.0 == l.0 && k.1 == l.1))
                .copied()
                .collect();
            if !new.is_empty() {
                Arc::make_mut(sponge).lanes.extend(new);
            }
        }
    }
}

/// Two caves can run into each other: takes away the stones of one that close
/// a way of the other.
pub(super) fn free_the_others(made: &mut [super::super::CaveSystem]) {
    let ways: Vec<Vec<(V3, f32)>> = made.iter().map(|s| tunnels(&s.edges)).collect();
    let boxes: Vec<[V3; 2]> = ways
        .iter()
        .map(|w| {
            w.iter()
                .fold([[f32::MAX; 3], [f32::MIN; 3]], |[lo, hi], (q, _)| {
                    [
                        [0, 1, 2].map(|k| lo[k].min(q[k])),
                        [0, 1, 2].map(|k| hi[k].max(q[k])),
                    ]
                })
        })
        .collect();
    open_the_lanes(made);
    for (i, s) in made.iter_mut().enumerate() {
        s.stones.retain(|stone| {
            let (c, r) = stone.shape.ball();
            let near =
                |b: &[V3; 2]| (0..3).all(|k| c[k] > b[0][k] - r - 2.0 && c[k] < b[1][k] + r + 2.0);
            // A way that joined two caves later can go through a pile of its own.
            let pile = matches!(stone.shape, StoneShape::Block { .. });
            !(0..ways.len()).any(|j| (j != i || pile) && near(&boxes[j]) && closes(stone, &ways[j]))
        });
    }
}

/// A duct with the corners of its box.
pub(super) type Boxed = (V3, V3, Duct);

pub(super) fn boxed(d: Duct) -> Boxed {
    let (lo, hi) = d.bounds();
    (lo, hi, d)
}

/// Takes away the blocks that hang in the air: a block stays if it goes
/// into the rock, or lies on one that stays.
pub(super) fn drop_the_loose(stones: &mut Vec<Stone>, air: &[Boxed], ground: impl Fn(V3) -> f32) {
    /// Two points of a block are this deep in the rock that holds it. The
    /// bumps of a wall take less away.
    const HOLD_M: f32 = 0.4;
    /// One stone goes this deep into another that holds it: the voxels do not
    /// show a corner that only touches.
    const TOUCH_M: f32 = 0.25;
    let points = |s: &StoneShape| -> Vec<V3> {
        let (c, axes, half) = match s {
            StoneShape::Block { c, axes, half } => (c, axes, half),
            // The foot and the top of a pillar, at its two ends.
            StoneShape::Duct(d) => {
                return [(d.a, d.high[0]), (d.b, d.high[1])]
                    .iter()
                    .flat_map(|(q, high)| [up(*q, 0.1), up(*q, high - 0.1)])
                    .collect();
            }
        };
        let at = |k: [f32; 3]| {
            [0, 1, 2].map(|i| c[i] + (0..3).map(|a| axes[a][i] * half[a] * k[a]).sum::<f32>())
        };
        let mut out = Vec::with_capacity(14);
        for a in [-0.9, 0.9] {
            out.extend([at([a, 0.0, 0.0]), at([0.0, a, 0.0]), at([0.0, 0.0, a])]);
            for b in [-0.75, 0.75] {
                out.extend([at([a * 0.8, b, -0.75]), at([a * 0.8, b, 0.75])]);
            }
        }
        out
    };
    let mut held: Vec<bool> = Vec::with_capacity(stones.len());
    for s in stones.iter() {
        let (c, r) = s.shape.ball();
        let near: Vec<&Duct> = air
            .iter()
            .filter(|(lo, hi, _)| (0..3).all(|i| lo[i] < c[i] + r && hi[i] > c[i] - r))
            .map(|f| &f.2)
            .collect();
        let in_rock = |p: &V3| {
            p[1] < ground(*p) - 0.2
                && near.iter().all(|d| {
                    let (wall, floor) = d.parts(*p);
                    wall.max(floor) > HOLD_M
                })
        };
        let need = match s.shape {
            StoneShape::Block { .. } => 2,
            StoneShape::Duct(_) => 1,
        };
        held.push(points(&s.shape).iter().filter(|p| in_rock(p)).count() >= need);
    }
    // From the ones that the rock holds to the ones that lie on them.
    let balls: Vec<(V3, f32)> = stones.iter().map(|s| s.shape.ball()).collect();
    let mut open: Vec<usize> = (0..held.len()).filter(|i| held[*i]).collect();
    while let Some(i) = open.pop() {
        for k in 0..held.len() {
            if held[k] {
                continue;
            }
            let ((a, ra), (b, rb)) = (balls[i], balls[k]);
            let d = [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
            let far = ra + rb;
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > far * far {
                continue;
            }
            let on = &stones[i].shape;
            if points(&stones[k].shape)
                .iter()
                .any(|p| on.dist(*p) < -TOUCH_M)
            {
                held[k] = true;
                open.push(k);
            }
        }
    }
    let mut k = 0;
    stones.retain(|_| {
        k += 1;
        held[k - 1]
    });
}
/// Puts a neck between a tall narrow place and a low wide one. A straight mix of
/// the two makes a fin of air, wide and tall and thinner than a hand.
fn necked(steps: &[Step]) -> Vec<Step> {
    const MUCH: f32 = 1.5;
    let mut out = Vec::with_capacity(steps.len() + 4);
    for (i, &(q, t)) in steps.iter().enumerate() {
        if let Some(&(p, s)) = i.checked_sub(1).and_then(|j| steps.get(j)) {
            let (wide, tall) = (t.half / s.half, t.high / s.high);
            if (wide > MUCH && tall < 1.0 / MUCH) || (wide < 1.0 / MUCH && tall > MUCH) {
                let mut n = if s.half < t.half { s } else { t };
                n.high = s.high.min(t.high);
                out.push(([0, 1, 2].map(|k| 0.5 * (p[k] + q[k])), n));
            }
        }
        out.push((q, t));
    }
    out
}
