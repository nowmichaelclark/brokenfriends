//! Lands of real size (2026-12-27).
//!
//! Mikey: "Why would it need to be scaled down? We want all sorts of types of
//! scales. The only thing that is limited a bit is the play area". So a zone
//! can be a piece of a much larger place: one side of a great canyon, one wall
//! of peaks, one fall of a wide river. The shapes and the numbers come from
//! real places (`plan/places.md`), but no zone copies one: the seed picks the
//! layers, the heights and the plan.

use super::forms::{Form, Land};
use super::tools::{river, Beds, Bends, Finder, Grid, Line};
use super::Kind;
use crate::detmath::{sin_cos, smoothstep};
use crate::highlands::ridged;
use crate::noise::{fbm, gradient_noise, hash01};

/// A cliff of hard rock, in metres up for each metre in.
const CLIFF: f32 = 4.6;
/// Loose rock and soft beds: 31 degrees.
const LOOSE: f32 = 0.6;

/// The side of a canyon as a list of (distance from the river, height over it).
/// Each layer keeps its height in the whole zone: that is what makes a canyon
/// of layers look real.
#[derive(Clone, Debug)]
pub struct Stack {
    pub points: Vec<(f32, f32)>,
    /// How far from the river the wide bench starts and ends.
    pub bench: (f32, f32),
    pub high: f32,
    pub wide: f32,
}

impl Stack {
    /// `u` gives a random number for each number.
    pub fn new(u: impl Fn(i32) -> f32, tall: f32) -> Self {
        let mut p = vec![(0.0f32, 0.0f32)];
        let mut go = |run: f32, up: f32| {
            let last = p[p.len() - 1];
            p.push((last.0 + run, last.1 + up));
            last.0 + run
        };
        let cliff = |up: f32| (up / CLIFF, up);
        // The oldest rock has no layers: a plain steep V down to the river.
        let inner = (120.0 + 230.0 * u(1)) * tall;
        go(inner / 1.05, inner);
        let (a, b) = cliff((38.0 + 62.0 * u(2)) * tall);
        go(a, b);
        // The soft layer over the hard lip went back: the wide bench.
        let from = go(6.0, 1.0);
        let to = go(170.0 + 260.0 * u(3), 14.0 + 16.0 * u(4));
        go(95.0 / LOOSE * tall * 0.9, 95.0 * tall);
        // Ledges, then the tallest cliff.
        for k in 0..3 {
            let (a, b) = cliff((9.0 + 16.0 * u(10 + k)) * tall);
            go(a, b);
            go(9.0 + 22.0 * u(20 + k), 7.0);
        }
        let (a, b) = cliff((95.0 + 80.0 * u(5)) * tall);
        go(a, b);
        go(7.0, 1.0);
        // Many small beds: a stair.
        for k in 0..(4.0 + 4.0 * u(6)) as i32 {
            let (a, b) = cliff((7.0 + 24.0 * u(30 + k) * u(40 + k)) * tall);
            go(a, b);
            let run = 8.0 + 34.0 * u(50 + k);
            go(run, run * 0.52);
        }
        // A smooth soft slope under a pale cliff, and the ragged rim.
        let soft = (55.0 + 60.0 * u(7)) * tall;
        go(soft / LOOSE, soft);
        let (a, b) = cliff((60.0 + 55.0 * u(8)) * tall);
        go(a, b);
        go(28.0, 13.0);
        let (a, b) = cliff((22.0 + 30.0 * u(9)) * tall);
        go(a, b);
        go(500.0, 9.0);
        let end = p[p.len() - 2];
        Self {
            bench: (from, to),
            high: end.1,
            wide: end.0,
            points: p,
        }
    }

    pub fn at(&self, d: f32) -> f32 {
        super::tools::profile(&self.points, d)
    }
}

impl<'a> Land<'a> {
    /// One side of a great canyon: a river in a dark V, a wide bench over it,
    /// and cliffs of unequal layers up to a rim that can be near the edge of
    /// the zone. Side canyons leave pointed headlands and lone hills between
    /// them.
    pub(super) fn canyon(&'a self) -> Form<'a> {
        let k = Kind::Canyon;
        let tall = self.tall.min(1.15);
        let stack = Stack::new(|i| self.u(k, 100 + i), tall);
        let half_m = 16.0 + 12.0 * self.u(k, 1);
        // The river runs on one side of the zone, so one wall is whole.
        let side =
            (0.18 + 0.34 * self.u(k, 2)) * self.half * if self.u(k, 3) < 0.5 { 1.0 } else { -1.0 };
        let bends = Bends {
            turn: 0.55 + 0.4 * self.u(k, 4),
            wave_m: 1100.0 + 700.0 * self.u(k, 5),
            room_m: 380.0,
        };
        let mut line = river(self.half, self.down, side, bends, self.seed ^ 0xCA0);
        line.fall(10.0, 0.0035, &[]);
        self.flows_in(&line);
        let long = line.long_m();
        // Side canyons, one for each 300 to 600 m of a bank.
        let mut sides: Vec<Line> = Vec::new();
        for i in 0..11 {
            let u = |s: i32| hash01(i, s, self.seed ^ 0xCA1);
            let s = long * (0.08 + 0.082 * i as f32 + 0.05 * (u(1) - 0.5));
            let (at, w) = line.point(s);
            let turn = if (i % 2 == 0) ^ (u(2) < 0.2) {
                1.0
            } else {
                -1.0
            };
            let mut way = [-w[1] * turn - 0.3 * w[0], w[0] * turn - 0.3 * w[1]];
            let l = way[0].hypot(way[1]);
            way = [way[0] / l, way[1] / l];
            let (mut p, mut q) = (vec![at], at);
            // A large one goes back to the rim, a small one ends at a cliff.
            let reach = stack.wide * (0.35 + 0.75 * u(3));
            for n in 0..(reach / 34.0) as i32 {
                let (s, c) = sin_cos(0.75 * (hash01(i, 50 + n, self.seed ^ 0xCA1) - 0.5));
                way = [way[0] * c - way[1] * s, way[0] * s + way[1] * c];
                q = [q[0] + way[0] * 34.0, q[1] + way[1] * 34.0];
                p.push(q);
            }
            let mut l = Line::new(p);
            // `y` is how far out on the stack its floor is: it is flat where
            // the bench is, and climbs at the cliffs.
            let end = reach * (0.86 + 0.1 * u(4));
            let all = l.long_m().max(1.0);
            for (y, s) in l.y.iter_mut().zip(&l.s) {
                let t = s / all;
                *y = end * t * (0.55 + 0.45 * t);
            }
            sides.push(l);
        }
        let ends: Vec<f32> = sides
            .iter()
            .map(|l| l.y.iter().copied().fold(1.0f32, f32::max))
            .collect();
        let near = Grid::with_cell(self.half, 4.0, |x, z| {
            let n = |m: f32, s: u32| fbm(x / m, z / m, self.seed ^ s, 3, 2.0, 0.5).value;
            let q = line.near(x, z);
            let mut e = (q.d - half_m).max(0.0);
            for (l, end) in sides.iter().zip(&ends) {
                let s = l.near(x, z);
                // Its walls are steeper than those of the main canyon.
                let d = s.y + 1.45 * (s.d - 3.0 - 9.0 * (1.0 - s.y / end)).max(0.0);
                e = e.min(d);
            }
            // Alcoves and points, wide in the soft layers. None in the V.
            let free = smoothstep(stack.bench.0 * 0.6, stack.bench.0 + 90.0, e);
            e + free * (120.0 * n(420.0, 0xCA2) + 62.0 * n(150.0, 0xCA3))
                + (6.0 + 12.0 * free) * n(44.0, 0xCA4)
        });
        let bed = Grid::new(self.half, |x, z| line.near(x, z).y);
        // The layers lean a little, all the same way.
        let lean = 0.35 * self.geo.dip.min(0.06);
        let d = self.geo.dip_dir;
        let rim = stack.high;
        Box::new(move |p| {
            // The small ribs of the walls come from the wobble of the spot.
            let e = near.at(p.wx * 0.7 + p.x * 0.3, p.wz * 0.7 + p.z * 0.3);
            let up = stack.at(e.max(0.0));
            let y = bed.at(p.x, p.z);
            let tilt = lean * (d[0] * p.x + d[1] * p.z) * smoothstep(60.0, 260.0, up);
            let top = 7.0
                * smoothstep(rim - 30.0, rim, up)
                * gradient_noise(p.x / 130.0, p.z / 130.0, self.seed ^ 0xCA5).value;
            [
                y + up + tilt + top,
                0.25 * smoothstep(0.0, 40.0, up) * smoothstep(stack.bench.0, 60.0, e),
            ]
        })
    }

    /// Peaks that ice cut from all sides: a wide flat trough, bowls with a
    /// sharp back wall and a small lake, thin crests between the bowls, and
    /// cones of loose rock at the foot of each wall.
    pub(super) fn horns(&'a self) -> Form<'a> {
        let k = Kind::Horns;
        let high = (620.0 + 330.0 * self.u(k, 1)) * self.tall.min(1.15);
        let floor_m = 120.0 + 90.0 * self.u(k, 2);
        let turn = if self.u(k, 3) < 0.5 { 1.0 } else { -1.0 };
        // The trough on one side of the zone, the crest on the other.
        let bends = Bends {
            turn: 0.3,
            wave_m: 2100.0,
            room_m: 420.0,
        };
        let side = turn * (0.46 + 0.14 * self.u(k, 4)) * self.half;
        let mut main = river(self.half, self.down, side, bends, self.seed ^ 0xB0A);
        main.fall(16.0, 0.007, &[]);
        self.flows_in(&main);
        let down = self.down;
        let across = [-down[1], down[0]];
        // The bowls stand on both sides of the crest, at uneven heights.
        type Bowl = ([f32; 2], f32, f32, [f32; 2]);
        let mut bowls: Vec<Bowl> = Vec::new();
        let crest = -turn * (0.16 + 0.12 * self.u(k, 5)) * self.half;
        for i in 0..14 {
            let u = |s: i32| hash01(i, s, self.seed ^ 0xB0B);
            let front = i % 2 == 0;
            let r = 118.0 + 125.0 * u(1);
            let f = (-1.02 + 0.3 * (i / 2) as f32 + 0.16 * (u(2) - 0.5)) * self.half;
            let to = if front { turn } else { -turn };
            // A thin wall stays between two bowls that stand back to back.
            let l = crest + to * (r + 26.0 + 55.0 * u(3));
            let at = [down[0] * f + across[0] * l, down[1] * f + across[1] * l];
            let low = high * (0.33 + 0.25 * u(4)) * if front { 1.0 } else { 0.92 };
            bowls.push((at, r, low, [across[0] * to, across[1] * to]));
        }
        let find = Finder::new(self.half, bowls.iter().map(|b| (b.0, 900.0)));
        // Loose rock first, then a wall that gets steeper to its sharp edge.
        let wall = |e: f32, talus: f32, steep: f32| {
            if e <= 0.0 {
                return 0.0;
            }
            let run = talus / LOOSE;
            let foot = 24.0;
            if e < foot {
                return e * e / (2.0 * foot) * LOOSE;
            }
            let e = e - 0.5 * foot;
            if e < run {
                e * LOOSE
            } else {
                talus + (e - run) * steep
            }
        };
        let smooth = Grid::with_cell(self.half, 4.0, |x, z| {
            let n = |m: f32, s: u32| fbm(x / m, z / m, self.seed ^ s, 3, 2.0, 0.5).value;
            let (wx, wz) = (x + 46.0 * n(190.0, 0xB01), z + 46.0 * n(190.0, 0xB02));
            // The old high land: peaks of unequal height along the crest.
            let l = across[0] * wx + across[1] * wz - crest;
            let f = down[0] * wx + down[1] * wz;
            let peak = 1.0
                + 0.34 * gradient_noise(f / 330.0, 7.7, self.seed ^ 0xB03).value
                + 0.10 * gradient_noise(f / 90.0, 2.2, self.seed ^ 0xB04).value;
            let r = ridged(wx / 380.0, wz / 380.0, self.seed ^ 0xB05, 3, 0.05, 0.6);
            let mut h = 16.0 + high * peak - 0.72 * l.abs() + 95.0 * (r - 0.5);
            // The trough.
            let q = main.near(wx, wz);
            let cone = 60.0 + 120.0 * (0.5 + n(260.0, 0xB06)).clamp(0.0, 1.0);
            h = h.min(q.y + wall(q.d - floor_m, cone, 1.35));
            for &i in find.near(wx, wz) {
                let (at, r, low, out) = &bowls[i as usize];
                let (dx, dz) = (wx - at[0], wz - at[1]);
                let d = dx.hypot(dz);
                // It is open to the front: the ice went out there.
                let ahead = dx * out[0] + dz * out[1];
                let lateral = (dx * out[1] - dz * out[0]).abs();
                let e = if ahead > 0.0 { lateral } else { d };
                let hollow = -13.0 * smoothstep(1.0, 0.4, d / (0.62 * r));
                let lip = 7.0 * smoothstep(0.25, 0.0, ((d / (0.75 * r)) - 1.0).abs());
                let slope = 0.30 * (ahead - 0.8 * r).max(0.0);
                let steep = 1.5 + 0.8 * hash01(i as i32, 9, self.seed ^ 0xB0B);
                h = h.min(low + hollow + lip - slope + wall(e - 0.72 * r, 0.16 * r, steep));
            }
            h
        });
        let bedded = self.geo.rock.bedded();
        // Layers go through all peaks at one lean. Rock with no layers has
        // upright ribs in place of them.
        let dip = self.geo.dip.clamp(0.08, 0.42);
        let lean = [self.geo.dip_dir[0] * -dip, self.geo.dip_dir[1] * -dip];
        let bands = Beds::new(19.0 + 16.0 * self.u(k, 7), 0.62, lean, self.seed ^ 0xB07);
        let js = self.geo.joints;
        Box::new(move |p| {
            let h = smooth.at(p.wx * 0.5 + p.x * 0.5, p.wz * 0.5 + p.z * 0.5);
            let e = 5.0;
            let gx = (smooth.at(p.x + e, p.z) - smooth.at(p.x - e, p.z)) / (2.0 * e);
            let gz = (smooth.at(p.x, p.z + e) - smooth.at(p.x, p.z - e)) / (2.0 * e);
            let steep = smoothstep(0.75, 1.15, gx.hypot(gz));
            let cut = if bedded {
                bands.cut(h, p.x, p.z) - h
            } else {
                let rib = |j: [f32; 2], m: f32, s: u32| {
                    let v = j[0] * p.wx + j[1] * p.wz;
                    gradient_noise(v / m, h / 260.0, self.seed ^ s).value
                };
                -16.0 * (0.4 + rib(js[0], 21.0, 0xB08)).max(0.0)
                    - 8.0 * (0.4 + rib(js[1], 11.0, 0xB09)).max(0.0)
            };
            [h + cut * steep, 0.3 * steep]
        })
    }

    /// A wide shallow river on a plain with no hills. It falls over the lip of
    /// one hard bed, and the fall went back up the river and left a gorge.
    pub(super) fn great_fall(&'a self) -> Form<'a> {
        let k = Kind::GreatFall;
        let drop = (44.0 + 34.0 * self.u(k, 1)) * self.tall.min(1.4);
        let wide = 0.5 * (260.0 + 330.0 * self.u(k, 2));
        // The gorge is narrower than the river over it.
        let gorge = 0.5 * (170.0 + 130.0 * self.u(k, 3));
        let bends = Bends {
            turn: 0.35,
            wave_m: 1500.0,
            room_m: 300.0,
        };
        let line = river(self.half, self.down, 0.0, bends, self.seed ^ 0xFA0);
        self.flows_in(&line);
        let long = line.long_m();
        let lip = long * (0.42 + 0.14 * self.u(k, 4));
        // A horseshoe: the middle went back faster than the sides.
        let bow = (0.35 + 0.9 * self.u(k, 5)) * wide;
        let top = 34.0 + drop;
        let shale = 0.35 + 0.25 * self.u(k, 6);
        // The talus of a fall with little water, or a clean deep pool.
        let island = self.u(k, 7);
        let smooth = Grid::with_cell(self.half, 2.0, |x, z| {
            let n = |m: f32, s: u32| fbm(x / m, z / m, self.seed ^ s, 3, 2.0, 0.5).value;
            let q = line.near(x, z);
            let land = top + 7.0 + 5.0 * n(420.0, 0xFA1);
            // Up the river: wide and flat, with low steps of rapids.
            let up = lip - q.s;
            let shore = wide * (1.0 + 0.22 * n(260.0, 0xFA2)) + 0.10 * up.max(0.0);
            let bed =
                top - 2.0 + 0.006 * up.max(0.0) + 1.3 * smoothstep(-0.1, 0.25, n(46.0, 0xFA3));
            let banks = bed + 0.35 * (q.d - shore).max(0.0);
            let mut h = land.min(banks);
            // An island at the lip parts the fall in two.
            if island < 0.6 {
                let (at, w) = line.point(lip - 30.0);
                let o = wide * (0.25 + 0.5 * island) * if island < 0.3 { 1.0 } else { -1.0 };
                let c = [at[0] - w[1] * o, at[1] + w[0] * o];
                let (dx, dz) = (x - c[0], z - c[1]);
                let (a, b) = (dx * w[0] + dz * w[1], dx * w[1] - dz * w[0]);
                let r = (a / 130.0).hypot(b / 34.0);
                h = h.max(top + 5.0 * smoothstep(1.15, 0.8, r) - 6.0 * smoothstep(0.9, 1.3, r));
            }
            // Down the river: the gorge, one cliff over a foot of soft rock.
            let side = (q.d / wide).min(1.2);
            let edge =
                -up + bow * (side * side - 0.35) + 16.0 * n(70.0, 0xFA4) + 5.0 * n(18.0, 0xFA5);
            let open = gorge + 26.0 * n(150.0, 0xFA6) + 9.0 * n(30.0, 0xFA7);
            // Just under the fall the gorge is as wide as the fall.
            let mouth = open + (wide - open).max(0.0) * smoothstep(1.5 * wide, 0.1 * wide, edge);
            let into = edge.min(1.0 * (mouth - q.d));
            if into > 0.0 {
                let floor = 34.0 - 0.004 * edge;
                let foot = shale * drop;
                // From the edge: the hard cap falls sheer, then soft rock.
                let cap = top - 5.5 * into;
                let soft = floor + (foot - LOOSE * (into - (drop - foot) / 5.5).max(0.0)).max(0.0);
                let river = (q.d - 0.55 * gorge).max(0.0) * 0.12;
                let scour =
                    14.0 * smoothstep(150.0, 40.0, edge) * smoothstep(wide, 0.5 * wide, q.d);
                h = h.min(cap.max(soft + river - scour));
            }
            h
        });
        Box::new(move |p| {
            [
                smooth.at(p.x * 0.8 + p.wx * 0.2, p.z * 0.8 + p.wz * 0.2),
                0.0,
            ]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stack_has_a_wide_bench_and_unequal_cliffs() {
        for seed in 0..40 {
            let s = Stack::new(|i| hash01(i, seed, 77), 1.0);
            assert!(s.high > 600.0 && s.high < 1300.0, "{}", s.high);
            assert!(s.bench.1 - s.bench.0 > 150.0);
            // It never goes down on the way out.
            assert!(s
                .points
                .windows(2)
                .all(|w| w[1].0 > w[0].0 && w[1].1 >= w[0].1));
            let mut cliffs: Vec<f32> = s
                .points
                .windows(2)
                .filter(|w| (w[1].1 - w[0].1) > 3.0 * (w[1].0 - w[0].0))
                .map(|w| w[1].1 - w[0].1)
                .collect();
            cliffs.sort_by(f32::total_cmp);
            assert!(cliffs[cliffs.len() - 1] > 4.0 * cliffs[0], "{cliffs:?}");
        }
    }
}
