//! The shape of the rivers: one smooth field for the water level and the
//! ground beside it (2026-12-21).
//!
//! Before, a river was a set of 2 m cells on a zigzag line (8 directions),
//! and its water ended half a bed width from that line, also where the
//! ground there was lower than the water. So a river sheet had saw-tooth
//! sides and stopped in the air. Now:
//!
//! - The cells of a river are **nodes** of a smooth line: each node moves
//!   toward the middle of the nodes before and after it. A fork shares its
//!   node, so three arms always meet.
//! - Each node has a level, a half width and a depth. The level goes only
//!   down. It starts at the level of the lake that feeds the river, and it
//!   ends at the level of the lake that it runs into.
//! - [`Channels::at`] gives the water at a place: the level (flat across the
//!   river) and `r`, the distance from the line in half widths. The shore is
//!   the line r = 1, a smooth curve that knows nothing of the grid.
//! - [`Channels::conform`] shapes the ground to it: the bed is below the
//!   water inside r = 1, and the bank is above the water outside. So the
//!   zero line of level minus ground is the shore, on every seed. Nothing
//!   can hang.
//!
//! The ground under a fall keeps its shape (`fall_shape.rs`): the curtain
//! draws the water there.

use crate::heightmap::HeightMap;
use crate::noise::gradient_noise;
use rayon::prelude::*;

/// The settings of the river channels. Lengths are in metres.
#[derive(Clone, Debug, PartialEq)]
pub struct ChannelParams {
    /// How often the line of a river is smoothed (each pass moves a node
    /// half way to the middle of its two neighbours).
    pub smooth_passes: usize,
    /// A node moves this far from its cell at most, as a part of the
    /// width of the bed.
    pub smooth_move_part: f32,
    /// The water is this much wider than the flat bed.
    pub width_part: f32,
    /// The river is at most this much wider than its water needs (the bed
    /// beside a wide fall is much wider).
    pub wide_part: f32,
    /// The width goes up and down along the river by this part (seeded
    /// noise), so the banks are not two parallel lines.
    pub width_wobble: f32,
    /// The least half width of a river that is not a fall.
    pub half_min_m: f32,
    /// The least depth in the middle of a river.
    pub depth_min_m: f32,
    /// The most depth in the middle of a river.
    pub depth_max_m: f32,
    /// The bank rises this much for each metre next to the water, at
    /// least, up to `bank_rise_m`.
    pub bank_slope: f32,
    /// The bank is at least this high over the water.
    pub bank_rise_m: f32,
    /// Behind the bank, ground that is lower falls away with this slope
    /// (a natural levee).
    pub levee_slope: f32,
    /// The bank rises by at most `bank_slope` for each metre at the
    /// water, and this much more for each metre squared (a bank that gets
    /// steeper away from the water).
    pub bank_curve: f32,
    /// The banks are shaped this far from the water.
    pub bank_reach_m: f32,
    /// How uneven the two banks of a bend are (0: both the same). The water
    /// eats the outer bank to a low cliff, and leaves a flat bar of gravel at the
    /// inner one.
    pub cut_bank: f32,
    /// A river starts at a point (a spring) and is full after this length.
    pub spring_length_m: f32,
    /// A part of the springs (this one, from 0 to 1) is a round pool that the river
    /// runs out of, and not a point.
    pub spring_pools: f32,
    /// The part of the steep streams that go down in steps, with a pool on each.
    pub stairs: f32,
    /// A river that ends on dry ground gets thin over this length and
    /// goes into the sand.
    pub fade_length_m: f32,
    /// The surface comes down to a lake with this slope at most (rise
    /// over run), and it is flat for this long above the lip of a fall.
    pub mouth_slope: f32,
    pub lip_flat_m: f32,
    /// A river gets wider away from a fall by this much on each side, for
    /// each metre. (At 1 or more, its round end would reach past the lip.)
    pub funnel_slope: f32,
    /// The river reaches this far past the line where a curtain starts, in
    /// metres, so that the mesh can cut it on that line.
    pub meet_m: f32,
    /// The round end of a river at a lip or a foot is this long: this part
    /// of the width, at least 3 m.
    pub pool_width_part: f32,
}

impl Default for ChannelParams {
    fn default() -> Self {
        Self {
            smooth_passes: 10,
            smooth_move_part: 0.45,
            width_part: 1.2,
            wide_part: 1.5,
            width_wobble: 0.22,
            half_min_m: 1.3,
            depth_min_m: 0.35,
            depth_max_m: 2.2,
            bank_slope: 0.45,
            bank_rise_m: 0.35,
            levee_slope: 0.55,
            bank_curve: 0.25,
            bank_reach_m: 16.0,
            cut_bank: 0.0,
            spring_length_m: 14.0,
            spring_pools: 0.0,
            stairs: 0.0,
            fade_length_m: 18.0,
            mouth_slope: 0.35,
            lip_flat_m: 4.0,
            funnel_slope: 0.55,
            meet_m: 1.6,
            pool_width_part: 0.25,
        }
    }
}

/// One node of a river line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Node {
    /// The place on the sample grid (x, z).
    pub at: [f32; 2],
    /// The height of the water surface in metres.
    pub level: f32,
    /// Half the width of the water in metres. 0: the river starts or ends.
    pub half_m: f32,
    /// How much the width wobbles here, from 0 (as wide as `half_m`: at a
    /// fall and in a lake) to 1.
    pub wobble: f32,
    /// The depth in the middle of the river, in metres.
    pub depth_m: f32,
    /// The next node downstream, or `u32::MAX`.
    pub next: u32,
    /// The river system.
    pub system: u32,
    /// The water of the link to the next node is a fall (a curtain).
    pub fall: bool,
    /// Half the width of the curtain here, in metres (a node of a fall).
    pub curtain_m: f32,
    /// The pool above the lip of the next fall downstream, if it is near,
    /// or `u32::MAX`. The water of this node ends at the line of that lip.
    pub lip: u32,
    /// The pool at the foot of the last fall upstream, if it is near, or
    /// `u32::MAX`. The water of this node starts at the line of that foot.
    pub foot: u32,
    /// The flow in metres each second (x, z).
    pub flow: [f32; 2],
    /// The foam from 0 to 1.
    pub foam: f32,
}

/// The water along the lip or the foot of a fall: half of an oval, as wide
/// as the curtain and flat on the side of the curtain. A fall can be 100 m
/// wide over a river of 6 m: the river itself cannot be that wide there (its
/// round end would fill the valley).
#[derive(Clone, Debug, PartialEq)]
pub struct Pool {
    /// The middle of the lip or the foot, on the sample grid.
    pub at: [f32; 2],
    /// The direction away from the curtain (a unit vector).
    pub away: [f32; 2],
    /// Half the width along the curtain, in metres.
    pub half_m: f32,
    /// How far it reaches from the curtain, in metres.
    pub len_m: f32,
    pub depth_m: f32,
    /// The level of the river at each metre away from the curtain.
    pub levels: Vec<f32>,
    pub flow: [f32; 2],
    pub foam: f32,
    pub system: u32,
    /// The node of the lip or the foot.
    pub node: u32,
    /// At the foot of a fall, not at its lip.
    pub foot: bool,
}

impl Pool {
    /// The distance to the shore of the pool in metres (negative in the
    /// water) and the distance from the curtain. `None` past the curtain.
    fn beside(&self, x: f32, z: f32, spacing: f32) -> Option<(f32, f32)> {
        let (dx, dz) = ((x - self.at[0]) * spacing, (z - self.at[1]) * spacing);
        let s = dx * self.away[0] + dz * self.away[1];
        if s < 0.0 {
            return None;
        }
        let a = (dx * self.away[1] - dz * self.away[0]).abs();
        let (u, v) = (a / self.half_m, s / self.len_m);
        let r = (u.powf(OVAL) + v.powf(OVAL)).powf(1.0 / OVAL);
        let small = self.half_m.min(self.len_m);
        if r < 0.05 {
            return Some((-small, s));
        }
        let g = |q: f32, l: f32| (q / r).powf(OVAL - 1.0) / l;
        let slope = g(u, self.half_m).hypot(g(v, self.len_m));
        Some((((r - 1.0) / slope).max(-small), s))
    }

    fn level(&self, s: f32) -> f32 {
        let last = self.levels.len() - 1;
        let k = (s as usize).min(last);
        let (a, b) = (self.levels[k], self.levels[(k + 1).min(last)]);
        a + (b - a) * (s - k as f32).clamp(0.0, 1.0)
    }
}

/// The shape of a pool: 2 is an ellipse, more is nearer to a box.
const OVAL: f32 = 2.5;
/// Two shores that meet get a round corner of about this size, in metres.
const FILLET_M: f32 = 2.5;

/// The water of the rivers at one place.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelHere {
    /// The distance from the river line, in half widths (1: the shore).
    pub r: f32,
    /// The distance from the shore across the ground in metres (negative
    /// in the water).
    pub beside_m: f32,
    pub level: f32,
    pub half_m: f32,
    pub depth_m: f32,
    pub flow: [f32; 2],
    pub foam: f32,
    pub system: u32,
    /// The nearest node.
    pub node: u32,
    /// The nearest link is a fall.
    pub fall: bool,
    /// In a pool, at its line along a curtain (`ChannelParams::meet_m`).
    pub meet: bool,
    /// Beside a bend: 1 at the outer bank of a sharp one, -1 at the inner.
    pub bend: f32,
}

/// The nearest point of one link.
#[derive(Clone, Copy)]
struct Near {
    d: f32,
    t: f32,
    a: u32,
    half: f32,
}

/// The river lines of a zone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Channels {
    pub nodes: Vec<Node>,
    pub pools: Vec<Pool>,
    pub spacing: f32,
    pub seed: u32,
}

/// The size of a square of the search grid, in samples.
const BIN: usize = 16;

/// A search grid over the links of the rivers.
pub struct Finder<'a> {
    ch: &'a Channels,
    params: &'a ChannelParams,
    bins: Vec<Vec<u32>>,
    /// The pools in each square.
    pools: Vec<Vec<u32>>,
    side: usize,
}

impl Channels {
    /// Gives a search grid. A link is in each square that its water and
    /// its banks reach.
    pub fn finder<'a>(&'a self, params: &'a ChannelParams, size: usize) -> Finder<'a> {
        let side = size.div_ceil(BIN).max(1);
        let mut bins = vec![Vec::new(); side * side];
        for (i, a) in self.nodes.iter().enumerate() {
            if a.half_m < 0.0 {
                continue;
            }
            let b = self.nodes.get(a.next as usize).unwrap_or(a);
            let wide = if a.fall {
                a.curtain_m.max(b.curtain_m)
            } else {
                a.half_m.max(b.half_m)
            };
            let reach =
                (wide * (1.0 + params.width_wobble) + params.bank_reach_m) / self.spacing + 1.0;
            let bin = |v: f32| ((v / BIN as f32).floor().max(0.0) as usize).min(side - 1);
            let (x0, x1) = (
                bin(a.at[0].min(b.at[0]) - reach),
                bin(a.at[0].max(b.at[0]) + reach),
            );
            let (z0, z1) = (
                bin(a.at[1].min(b.at[1]) - reach),
                bin(a.at[1].max(b.at[1]) + reach),
            );
            for z in z0..=z1 {
                for x in x0..=x1 {
                    bins[z * side + x].push(i as u32);
                }
            }
        }
        let mut pools = vec![Vec::new(); side * side];
        for (i, q) in self.pools.iter().enumerate() {
            if self.nodes[q.node as usize].half_m < 0.0 {
                continue;
            }
            let reach = (q.half_m.max(q.len_m) + params.bank_reach_m) / self.spacing + 1.0;
            let bin = |v: f32| ((v / BIN as f32).floor().max(0.0) as usize).min(side - 1);
            for z in bin(q.at[1] - reach)..=bin(q.at[1] + reach) {
                for x in bin(q.at[0] - reach)..=bin(q.at[0] + reach) {
                    pools[z * side + x].push(i as u32);
                }
            }
        }
        Finder {
            ch: self,
            params,
            bins,
            pools,
            side,
        }
    }
}

fn smooth01(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

impl Finder<'_> {
    /// The rows of squares that have no river at all.
    pub fn is_empty_at(&self, x: usize, z: usize) -> bool {
        let k = (z / BIN).min(self.side - 1) * self.side + (x / BIN).min(self.side - 1);
        self.bins[k].is_empty() && self.pools[k].is_empty()
    }

    /// Gives the river water at a place on the sample grid, if a river
    /// or its bank is near.
    pub fn at(&self, x: f32, z: f32) -> Option<ChannelHere> {
        if x < 0.0 || z < 0.0 {
            return None;
        }
        let (bx, bz) = (x as usize / BIN, z as usize / BIN);
        if bx >= self.side || bz >= self.side {
            return None;
        }
        let list = &self.bins[bz * self.side + bx];
        let pools = &self.pools[bz * self.side + bx];
        if list.is_empty() && pools.is_empty() {
            return None;
        }
        let nodes = &self.ch.nodes;
        let sp = self.ch.spacing;
        // On the far side of the line across the lip or the foot.
        let beyond = |pool: u32| {
            self.ch
                .pools
                .get(pool as usize)
                .is_some_and(|q| (x - q.at[0]) * q.away[0] + (z - q.at[1]) * q.away[1] < 0.0)
        };
        // The nearest point of a link, if its water can be here.
        let near = |i: u32| -> Option<Near> {
            let a = &nodes[i as usize];
            let b = nodes.get(a.next as usize).unwrap_or(a);
            let (dx, dz) = (b.at[0] - a.at[0], b.at[1] - a.at[1]);
            let len2 = dx * dx + dz * dz;
            let line = if len2 > 1e-6 {
                ((x - a.at[0]) * dx + (z - a.at[1]) * dz) / len2
            } else {
                0.0
            };
            if a.fall {
                // A curtain has no round ends. It starts where the pool at
                // its lip stops, and ends where the pool at its foot starts.
                let before = |pool: u32| pool != u32::MAX && !beyond(pool);
                if !(-1.0..=2.0).contains(&line) || before(a.lip) || before(a.foot) {
                    return None;
                }
            } else if beyond(a.lip) || beyond(a.foot) {
                return None;
            }
            let t = line.clamp(0.0, 1.0);
            let (qx, qz) = (x - a.at[0] - dx * t, z - a.at[1] - dz * t);
            let (ha, hb) = if a.fall {
                (a.curtain_m, b.curtain_m)
            } else {
                (a.half_m, b.half_m)
            };
            Some(Near {
                d: (qx * qx + qz * qz).sqrt() * sp,
                t,
                a: i,
                half: ha + (hb - ha) * t,
            })
        };
        // The width wobbles with the place, not with the node: both arms of
        // a fork agree.
        let wave = |half: f32| {
            // Two fixed wavelengths: one that grew with the width would run
            // through its whole phase from node to node.
            let n = |l: f32, salt: u32| {
                gradient_noise(x * sp / l, z * sp / l, self.ch.seed ^ salt).value
            };
            let wide = smooth01((half - 3.0) / 9.0);
            let v = (1.0 - wide) * n(9.0, 0x51AB_0C3D) + wide * n(28.0, 0x2C1B_3C6D);
            (1.0 + self.params.width_wobble * v.clamp(-1.0, 1.0)).max(0.45)
        };
        // The nearest link: the least distance past its shore, for each
        // half width. A thin link (a spring) is not nearest far away.
        let mut best: Option<(f32, Near)> = None;
        for &i in list {
            let Some(n) = near(i) else { continue };
            let key = n.d - n.half;
            if best.is_none_or(|(k, b)| key < k || (key == k && n.a < b.a)) {
                best = Some((key, n));
            }
        }
        // The nearest pool.
        let mut basin: Option<(f32, f32, &Pool)> = None;
        for &i in pools {
            let q = &self.ch.pools[i as usize];
            if let Some((d, s)) = q.beside(x, z, sp) {
                if basin.is_none_or(|b| d < b.0) {
                    basin = Some((d, s, q));
                }
            }
        }
        let line = best.map(|(key, first)| self.along(list, &near, &wave, key, first));
        let still = basin.map(|(d, s, q)| ChannelHere {
            r: 0.0,
            beside_m: d,
            level: q.level(s),
            half_m: q.half_m.min(q.len_m),
            depth_m: q.depth_m,
            flow: q.flow,
            foam: q.foam,
            system: q.system,
            node: q.node,
            fall: false,
            meet: s < self.params.meet_m + 0.5,
            bend: 0.0,
        });
        let mut h = match (line, still) {
            (Some(a), None) => a,
            (None, Some(b)) => b,
            (None, None) => return None,
            // Beside a curtain, the nearer of the two.
            (Some(a), Some(b)) if a.fall || a.system != b.system => {
                if a.beside_m <= b.beside_m {
                    a
                } else {
                    b
                }
            }
            (Some(a), Some(b)) => {
                // The shore of the two together, with a round corner.
                let k = (1.0 - (a.beside_m - b.beside_m).abs() / FILLET_M).max(0.0);
                let shore = a.beside_m.min(b.beside_m) - k * k * FILLET_M * 0.25;
                let t = smooth01(0.5 + (a.beside_m - b.beside_m) / (2.0 * FILLET_M));
                let mix = |p: f32, q: f32| p + (q - p) * t;
                ChannelHere {
                    r: 0.0,
                    bend: 0.0,
                    beside_m: shore,
                    level: mix(a.level, b.level),
                    half_m: mix(a.half_m, b.half_m),
                    depth_m: mix(a.depth_m, b.depth_m),
                    flow: [mix(a.flow[0], b.flow[0]), mix(a.flow[1], b.flow[1])],
                    foam: mix(a.foam, b.foam),
                    system: a.system,
                    node: if t < 0.5 { a.node } else { b.node },
                    fall: false,
                    meet: b.meet,
                }
            }
        };
        h.r = if h.half_m > 1e-3 {
            ((h.beside_m + h.half_m) / h.half_m).max(0.0)
        } else {
            f32::MAX
        };
        // The water is slower beside its bank.
        let slow = 1.0 - 0.6 * smooth01((h.r - 0.3) / 0.7);
        h.flow = [h.flow[0] * slow, h.flow[1] * slow];
        Some(h)
    }

    /// The water of the river lines at a place whose nearest link is
    /// `first`.
    fn along(
        &self,
        list: &[u32],
        near: &impl Fn(u32) -> Option<Near>,
        wave: &impl Fn(f32) -> f32,
        key: f32,
        first: Near,
    ) -> ChannelHere {
        let nodes = &self.ch.nodes;
        let system = nodes[first.a as usize].system;
        let fall = nodes[first.a as usize].fall;
        // Links that are nearly as near share the level. In a bend, the
        // nearest link jumps from one arm to the other: the mix has no
        // step there. On the river line only the nearest link counts.
        let tau = (0.35 * first.d + 0.02).min(3.0);
        let (mut w, mut level, mut half, mut depth, mut foam) = (0.0f32, 0.0, 0.0, 0.0, 0.0);
        let mut wobble = 0.0f32;
        let mut flow = [0.0f32; 2];
        for &i in list {
            let a = &nodes[i as usize];
            if a.system != system || a.fall != fall {
                continue;
            }
            let Some(n) = near(i) else { continue };
            let k = 1.0 - (n.d - n.half - key) / tau;
            if k <= 0.0 {
                continue;
            }
            let k = k * k;
            let b = nodes.get(a.next as usize).unwrap_or(a);
            let mix = |p: f32, q: f32| p + (q - p) * n.t;
            w += k;
            level += k * mix(a.level, b.level);
            half += k * n.half;
            wobble += k * mix(a.wobble, b.wobble);
            depth += k * mix(a.depth_m, b.depth_m);
            foam += k * mix(a.foam, b.foam);
            flow[0] += k * mix(a.flow[0], b.flow[0]);
            flow[1] += k * mix(a.flow[1], b.flow[1]);
        }
        let half = half / w;
        let more = half * (wave(half) - 1.0) * wobble / w;
        ChannelHere {
            meet: false,
            bend: 0.0,
            r: 0.0,
            // From the distance to the shore, not from the half width of the
            // nearest link: that one jumps from node to node (a saw tooth of
            // 2 m).
            beside_m: key - more,
            level: level / w,
            half_m: half + more,
            depth_m: depth / w,
            flow: [flow[0] / w, flow[1] / w],
            foam: foam / w,
            system,
            fall,
            node: if first.t < 0.5 {
                first.a
            } else {
                nodes[first.a as usize].next.min(nodes.len() as u32 - 1)
            },
        }
    }

    /// The lowest and the highest ground that the river allows at a place.
    /// In the water: up to the bed. Beside it: a bank over the water that
    /// is not a wall at the shore.
    pub fn ground_range(&self, h: &ChannelHere) -> (f32, f32) {
        let p = self.params;
        // The bed is a bowl. A wide river has a flat bed with sloped sides.
        // Its slope at the shore is the slope of the bank there, so the
        // ground has no kink at the water line and the line stays smooth on
        // a grid of 1 m.
        let edge = (p.bank_slope * h.half_m).max(1e-3);
        if h.r < 1.0 {
            let e = -h.beside_m;
            // Down from the shore with the bank slope, then level at the
            // depth.
            let d = h.depth_m.min(edge * 0.9).max(0.02);
            let bed = d * (1.0 - (-p.bank_slope * e / d).exp());
            // A hole in the old bed is filled: just beside a bank it made
            // the shore jump from sample to sample (a saw tooth).
            let deep = (p.bank_slope * e + p.bank_curve * e * e).min(1.6 * h.depth_m + 0.3);
            return (h.level - deep.max(bed), h.level - bed);
        }
        let e = h.beside_m;
        let up = p.bank_slope * e;
        let back = (e - 2.0).max(0.0);
        let lo = up.min(p.bank_rise_m) - (p.levee_slope + 0.1 * back) * back;
        let hi = up + p.bank_curve * e * e;
        // The first metre is the same all along, so the shore stays smooth.
        let past = (e - 1.3).max(0.0);
        let (lo, hi) = if h.bend > 0.0 {
            (lo, hi + h.bend * 2.4 * past)
        } else if h.bend < 0.0 {
            // A bar as wide as a part of the river, then the slope again.
            let bar = (1.1 * h.half_m).clamp(2.0, 9.0) * -h.bend;
            let on = (e - 0.7).clamp(0.0, bar);
            let e = e - on;
            let flat = p.bank_slope * e + p.bank_curve * e * e + 0.07 * on;
            (lo.min(flat), flat)
        } else {
            (lo, hi)
        };
        // Where the river starts or ends in dry ground, the ground over it
        // stays. The old bed there still gets its low bank: without it, the
        // water ran on into the bed.
        let gone = 4.0 * (1.0 - smooth01(h.half_m / p.half_min_m)) * smooth01(e - 0.5);
        (h.level + lo, h.level + hi + gone)
    }
}

impl Channels {
    /// Makes the river thinner where its water would reach past its valley:
    /// where the ground beside it is lower than the water by more than
    /// `TRIM_LOW_M`. The bank there would be a dam. `keep` gives the half
    /// width that a node keeps in any case.
    pub fn trim(&mut self, heights: &HeightMap, keep: &[f32]) {
        let sp = self.spacing;
        let nodes = &self.nodes;
        let most: Vec<f32> = (0..nodes.len())
            .into_par_iter()
            .map(|i| {
                let a = &nodes[i];
                if a.half_m <= keep[i] {
                    return a.half_m;
                }
                let f = (a.flow[0] * a.flow[0] + a.flow[1] * a.flow[1]).sqrt();
                if f < 1e-4 {
                    return a.half_m;
                }
                let side = [-a.flow[1] / f, a.flow[0] / f];
                let mut o = keep[i];
                while o < a.half_m {
                    let low = [1.0f32, -1.0].iter().any(|s| {
                        let (x, z) = (
                            a.at[0] + side[0] * s * o / sp,
                            a.at[1] + side[1] * s * o / sp,
                        );
                        heights.get(x.round() as isize, z.round() as isize)
                            < a.level - a.depth_m - TRIM_LOW_M
                    });
                    if low {
                        return (o - 1.0).max(keep[i]);
                    }
                    o += 1.0;
                }
                a.half_m
            })
            .collect();
        for (a, h) in self.nodes.iter_mut().zip(most) {
            a.half_m = h;
        }
    }
}

/// The ground beside a river can be this much lower than its bed.
const TRIM_LOW_M: f32 = 1.2;

/// A sample of a river: wet, or dry at its shore.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChannelSample {
    pub sample: u32,
    pub wet: bool,
    /// Under or beside the curtain of a fall: the mesh leaves it out.
    pub fall: bool,
    /// The river reaches past the line of a curtain here: the mesh cuts it.
    pub meet: bool,
    pub system: u32,
    pub node: u32,
    pub level: f32,
    pub flow: [f32; 2],
    pub foam: f32,
}

/// A dry sample this near to the shore keeps the level of the river, in
/// metres: the mesh and the query find the shore between it and the water.
const EDGE_M: f32 = 2.5;
/// A river comes to the level of a lake over this distance from it, in
/// metres,
const LAKE_BLEND_M: f32 = 7.0;
/// if the two differ by less than this, in metres.
const LAKE_STEP_M: f32 = 4.0;
/// Under a fall, the data has this much water at most (the curtain is
/// thin), in metres.
const FALL_DEPTH_M: f32 = 0.35;

impl Channels {
    /// How much the river turns at each node: the sine of the angle over the
    /// next few nodes, plus to the left. The bank wears down a little past the
    /// middle of a bend.
    fn turns(&self) -> Vec<f32> {
        const AHEAD: usize = 12;
        let mut turns = vec![0.0f32; self.nodes.len()];
        for (i, a) in self.nodes.iter().enumerate() {
            let (mut at, mut mid) = (i, i);
            for k in 0..AHEAD {
                let next = self.nodes[at].next as usize;
                if next >= self.nodes.len() || self.nodes[at].fall {
                    break;
                }
                at = next;
                if k == AHEAD / 2 {
                    mid = at;
                }
            }
            let (f, g) = (a.flow, self.nodes[at].flow);
            let long = (f[0].hypot(f[1]) * g[0].hypot(g[1])).max(1e-4);
            turns[mid] = (f[0] * g[1] - f[1] * g[0]) / long;
        }
        turns
    }

    /// Where a place lies at a bend, from the outer bank (1) to the inner (-1).
    fn bend_at(&self, turns: &[f32], h: &ChannelHere, x: f32, z: f32) -> f32 {
        let i = h.node as usize;
        let Some(a) = self.nodes.get(i) else {
            return 0.0;
        };
        // The mean of the nodes about here: it changes slowly along the bank.
        let (mut at, mut sum, mut n) = (i, 0.0, 0.0);
        for _ in 0..9 {
            sum += turns[at];
            n += 1.0;
            let next = self.nodes[at].next as usize;
            if next >= turns.len() {
                break;
            }
            at = next;
        }
        let side = a.flow[0] * (z - a.at[1]) - a.flow[1] * (x - a.at[0]);
        let bend = -(sum / n) * side.signum() * 1.8;
        // An almost straight river has two even banks.
        let much = smooth01((bend.abs() - 0.12) / 0.5);
        bend.signum() * much * smooth01((h.beside_m - 0.5) / 1.5)
    }

    /// Shapes the ground to the rivers and gives their samples, from low to
    /// high. `owner` has the still water (0: none); its samples keep their
    /// ground. `lake_level` gives the level of an owner.
    pub fn conform(
        &self,
        params: &ChannelParams,
        heights: &mut HeightMap,
        owner: &[u16],
        lake_level: &(impl Fn(u16) -> f32 + Sync),
    ) -> Vec<ChannelSample> {
        let size = heights.size;
        let find = self.finder(params, size);
        // The still water near each sample: the distance in samples and its
        // level.
        let reach = (LAKE_BLEND_M / self.spacing).ceil() as usize;
        let mut lake: Vec<(f32, f32)> = vec![(f32::MAX, 0.0); size * size];
        for z in 0..size {
            for x in 0..size {
                let i = z * size + x;
                let id = owner[i];
                if id == 0 || find.is_empty_at(x, z) {
                    continue;
                }
                let inner = x > 0
                    && z > 0
                    && x + 1 < size
                    && z + 1 < size
                    && [i - 1, i + 1, i - size, i + size]
                        .iter()
                        .all(|&j| owner[j] == id);
                if inner {
                    continue;
                }
                let l = lake_level(id);
                for zz in z.saturating_sub(reach)..=(z + reach).min(size - 1) {
                    for xx in x.saturating_sub(reach)..=(x + reach).min(size - 1) {
                        let d = (xx as f32 - x as f32).hypot(zz as f32 - z as f32);
                        let n = &mut lake[zz * size + xx];
                        if d < n.0 || (d == n.0 && l > n.1) {
                            *n = (d, l);
                        }
                    }
                }
            }
        }
        let lake = &lake;
        let turns = self.turns();
        let rows: Vec<Vec<ChannelSample>> = heights
            .data
            .par_chunks_mut(size)
            .enumerate()
            .map(|(z, row)| {
                let mut out = Vec::new();
                for (x, ground) in row.iter_mut().enumerate() {
                    if find.is_empty_at(x, z) || owner[z * size + x] != 0 {
                        continue;
                    }
                    let Some(mut h) = find.at(x as f32, z as f32) else {
                        continue;
                    };
                    // Beside a lake, the river comes to the level of the
                    // lake: the two are one surface.
                    let (near, still) = lake[z * size + x];
                    let near = near * self.spacing;
                    if near < LAKE_BLEND_M && !h.fall && (h.level - still).abs() < LAKE_STEP_M {
                        let t = smooth01((near - self.spacing) / (LAKE_BLEND_M - self.spacing));
                        h.level = still + (h.level - still) * t;
                    }
                    let mut level = h.level;
                    let inside = h.r < 1.0;
                    if !h.fall && h.beside_m < params.bank_reach_m {
                        h.bend = self.bend_at(&turns, &h, x as f32, z as f32) * params.cut_bank;
                        let (lo, hi) = find.ground_range(&h);
                        *ground = ground.min(hi).max(lo);
                        // The bank between a river and a lake beside it is
                        // not lower than the lake.
                        if !inside && near < 1.5 * self.spacing {
                            *ground = ground.max(still + 0.05);
                        }
                    } else if h.fall {
                        level = level.min(*ground + FALL_DEPTH_M);
                    }
                    if h.beside_m > EDGE_M || (h.fall && !inside) {
                        continue;
                    }
                    out.push(ChannelSample {
                        sample: (z * size + x) as u32,
                        wet: inside && level > *ground,
                        fall: h.fall,
                        meet: h.meet,
                        system: h.system,
                        node: h.node,
                        level,
                        flow: h.flow,
                        foam: h.foam,
                    });
                }
                out
            })
            .collect();
        rows.into_iter().flatten().collect()
    }
}
