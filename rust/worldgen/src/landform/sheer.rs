//! Valleys with walls of a kilometre (2027-01-02).
//!
//! Ice, a rift or a river that kept its place cut one deep trough into high hard
//! land. Yosemite, the fjords of Norway, the rifts of Mars and the cliffs of
//! Miranda are all this shape, and the finder had no seed near them: the highest
//! wall in 200 worlds was 350 m. So this land has walls of 450 to 1100 m, in
//! their real size. Their sources are in `plan/places.md`.
//!
//! What the seed picks: the height, the width of the floor, how the wall breaks
//! (prows and bays, ledges that come and go, ribs along the cracks), the small
//! valleys that hang over the trough with a fall each, the domes on the rim, and
//! if the floor is a valley with lakes or a fjord.

use super::forms::{Form, Land};
use super::tools::{river, Bends, Finder, Grid, Line};
use super::Kind;
use crate::detmath::{sin_cos, smoothstep};
use crate::geology::Geology;
use crate::highlands::ridged;
use crate::noise::{fbm, gradient_noise, hash01};

/// A wall of hard rock, in metres up for each metre in: the least and the most.
const FACE: (f32, f32) = (2.2, 5.4);
/// Loose rock: 31 degrees.
const LOOSE: f32 = 0.6;
/// The foot of the loose rock is round for this far, in metres.
const FOOT_M: f32 = 26.0;

/// The part of the floor that is under the sea, 0 for a valley with a river.
pub fn fjord(geo: &Geology) -> f32 {
    let u = |k: i32| hash01(k, 0x54EE, geo.seed);
    if geo.wet > 0.34 && u(1) < 0.6 {
        0.45 + 0.4 * u(2)
    } else {
        0.0
    }
}

/// One side of the trough: the height over the floor, this far in from the edge
/// of the floor. `cone` is the height of the loose rock at the foot, and `ledge`
/// the height and the width of a ledge in the wall.
fn side(e: f32, face: f32, cone: f32, ledge: [(f32, f32); 2]) -> f32 {
    if e <= 0.0 {
        return 0.0;
    }
    if e < FOOT_M {
        return e * e / (2.0 * FOOT_M) * LOOSE;
    }
    let e = e - 0.5 * FOOT_M;
    let run = cone / LOOSE;
    if e < run {
        return e * LOOSE;
    }
    let (mut y, mut e) = (cone, e - run);
    for (at, wide) in ledge {
        let to = (at - y).max(0.0) / face;
        if e < to {
            return y + e * face;
        }
        y += to * face;
        e -= to;
        // The ledge itself slopes out.
        if e < wide {
            return y + 0.35 * e;
        }
        y += 0.35 * wide;
        e -= wide;
    }
    y + e * face
}

/// The lower of two heights, with a round edge of `r` metres between them.
fn soft_min(a: f32, b: f32, r: f32) -> f32 {
    let t = (0.5 + 0.5 * (b - a) / r).clamp(0.0, 1.0);
    b + (a - b) * t - r * t * (1.0 - t)
}

/// A small valley that ends high in the wall.
struct Hanging {
    line: Line,
    half_m: f32,
}

impl<'a> Land<'a> {
    pub(super) fn sheer(&'a self) -> Form<'a> {
        let k = Kind::Sheer;
        let seed = self.seed ^ 0x54EE_0000;
        let u1 = self.u(k, 1);
        let high = ((470.0 + 560.0 * u1) * self.tall.min(1.25)).clamp(460.0, 1100.0);
        let floor_m = 95.0 + 170.0 * self.u(k, 2);
        let wet = fjord(self.geo);
        let bends = Bends {
            turn: 0.24 + 0.2 * self.u(k, 3),
            wave_m: 1900.0 + 900.0 * self.u(k, 4),
            room_m: 420.0,
        };
        let aside = 0.24 * (self.u(k, 5) - 0.5) * self.half;
        let mut main = river(self.half, self.down, aside, bends, seed ^ 1);
        // The floor of a fjord comes up out of the sea at its head.
        let slope = if wet > 0.0 { 0.045 } else { 0.007 };
        main.fall(16.0, slope, &[]);
        self.tip(&mut main);
        self.flows_in(&main);
        if wet > 0.0 {
            let inside = |p: &[f32; 2]| p[0].abs().max(p[1].abs()) < self.half;
            let first = main.p.iter().position(inside).unwrap_or(0);
            let last = main.p.iter().rposition(inside).unwrap_or(main.p.len() - 1);
            let at = last - ((last - first) as f32 * wet) as usize;
            let _ = self.sea.set(main.y[at]);
        }
        let long = main.long_m();
        let mut hanging = Vec::new();
        let most = 4 + (3.0 * self.u(k, 6)) as i32;
        for i in 0..most {
            let u = |s: i32| hash01(i, s, seed ^ 2);
            let s = long * (0.30 + 0.42 * (i as f32 + 0.7 * u(1)) / most as f32);
            let (at, w) = main.point(s);
            let turn = if (i % 2 == 0) == (self.u(k, 7) < 0.5) {
                1.0
            } else {
                -1.0
            };
            let lean = 0.3 + 0.5 * u(2);
            let mut way = [-w[1] * turn - lean * w[0], w[0] * turn - lean * w[1]];
            let l = way[0].hypot(way[1]);
            way = way.map(|v| v / l);
            let (mut p, mut q) = (vec![at], at);
            for n in 0..30 {
                let (s, c) = sin_cos(0.5 * (hash01(i, 50 + n, seed ^ 2) - 0.5));
                way = [way[0] * c - way[1] * s, way[0] * s + way[1] * c];
                q = [q[0] + way[0] * 30.0, q[1] + way[1] * 30.0];
                p.push(q);
                // One that left the zone and came back was a hole of 300 m.
                if q[0].abs().max(q[1].abs()) > self.half {
                    break;
                }
            }
            let mut line = Line::new(p);
            // The ice of a small valley was thin: it cut less deep.
            let lip = main.near(at[0], at[1]).y + high * (0.34 + 0.42 * u(3));
            for (y, s) in line.y.iter_mut().zip(&line.s) {
                *y = lip + 0.09 * s + 34.0 * smoothstep(470.0, 500.0, *s);
            }
            hanging.push(Hanging {
                line,
                half_m: 16.0 + 26.0 * u(4),
            });
        }
        // Domes on the rim: half of each fell into the trough.
        let mut domes = Vec::new();
        for i in 0..(5.0 * self.u(k, 8)) as i32 {
            let u = |s: i32| hash01(i, s, seed ^ 3);
            let (at, w) = main.point(long * (0.3 + 0.4 * u(1)));
            let to = if u(2) < 0.5 { 1.0 } else { -1.0 };
            let off = to * (floor_m + high / FACE.1 + 60.0 + 130.0 * u(3));
            let r = 120.0 + 120.0 * u(4);
            domes.push((
                [at[0] - w[1] * off, at[1] + w[0] * off],
                r,
                r * (0.5 + 0.5 * u(5)),
            ));
        }
        let find = Finder::new(self.half, domes.iter().map(|d| (d.0, d.1 + 8.0)));
        // How far a place is in from the edge of the floor: prows and bays.
        let into = Grid::with_cell(self.half, 4.0, |x, z| {
            let n = |m: f32, s: u32| fbm(x / m, z / m, seed ^ s, 3, 2.0, 0.5).value;
            let q = main.near(x + 24.0 * n(140.0, 4), z + 24.0 * n(140.0, 5));
            q.d - floor_m * (1.0 + 0.35 * gradient_noise(q.s / 420.0, 3.3, seed ^ 6).value)
                + 120.0 * n(430.0, 7)
                + 34.0 * n(110.0, 8)
        })
        .to_line();
        let bed = self.along_plane(&main);
        // The high land, with its own small valleys.
        let over = Grid::with_cell(self.half, 4.0, |x, z| {
            let n = |m: f32, s: u32| fbm(x / m, z / m, seed ^ s, 3, 2.0, 0.5).value;
            let r = ridged(x / 520.0, z / 520.0, seed ^ 9, 3, 0.05, 0.7);
            let mut h = bed.at(x, z) + high * (0.9 + 0.26 * (r - 0.4) + 0.10 * n(600.0, 10));
            for &i in find.near(x, z) {
                let (at, r, up) = &domes[i as usize];
                let d = (x - at[0]).hypot(z - at[1]) / r;
                if d < 1.0 {
                    h += up * (1.0 - d * d).sqrt();
                }
            }
            let (x, z) = (x + 18.0 * n(90.0, 11), z + 18.0 * n(90.0, 12));
            for v in &hanging {
                let q = v.line.near(x, z);
                if q.d < 340.0 {
                    let e = (q.d - v.half_m).max(0.0);
                    h = soft_min(h, q.y + e * e / (e + 30.0) * 1.9, 20.0);
                }
            }
            h
        });
        let bedded = self.geo.rock.bedded();
        let round = if bedded { 14.0 } else { 46.0 };
        let js = self.geo.joints;
        Box::new(move |p| {
            let (wx, wz) = (p.wx * 0.3 + p.x * 0.7, p.wz * 0.3 + p.z * 0.7);
            let e0 = into.at(wx, wz);
            let n = |m: f32, s: u32| gradient_noise(p.x / m, p.z / m, seed ^ s).value;
            // Ribs and clefts go up the whole wall, along the cracks of the rock.
            let rib = |j: [f32; 2], m: f32, s: u32| {
                gradient_noise((j[0] * p.wx + j[1] * p.wz) / m, 0.4, seed ^ s).value
            };
            let wall = smoothstep(40.0, 110.0, e0);
            let e = e0 + wall * (10.0 * rib(js[0], 46.0, 13) + 2.4 * rib(js[1], 17.0, 14));
            // Sheer at the prows, and here and there a wall that a bear can climb.
            let face = FACE.0
                + (FACE.1 - FACE.0) * smoothstep(-0.6, 0.45, n(520.0, 20));
            let cone = high * (0.05 + 0.16 * (0.5 + 0.9 * n(150.0, 15)).clamp(0.0, 1.0));
            let ledge = [
                (
                    high * (0.42 + 0.06 * n(380.0, 16)),
                    (34.0 * n(210.0, 17) + 4.0).max(0.0),
                ),
                (
                    high * (0.70 + 0.05 * n(330.0, 18)),
                    (44.0 * n(240.0, 19) + 5.0).max(0.0),
                ),
            ];
            let wall = side(e, face, cone, ledge);
            // Also a wall with a wide foot of loose rock gets to the top: without
            // this, a part of one went on behind the rim as a pit of 300 m.
            let late = (e - 150.0).max(0.0);
            let y = bed.at(p.x, p.z) + wall + 0.012 * late * late;
            let top = over.at(wx, wz);
            let h = soft_min(y, top, round);
            let steep = smoothstep(cone * 0.9, cone * 1.2, wall);
            let cut = if bedded && steep > 0.0 {
                (self.beds.cut(h, p.x, p.z) - h) * 0.2 * steep
            } else {
                0.0
            };
            [h + cut, 0.25 * steep]
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wall_never_goes_down_and_has_its_ledge() {
        let at = |e: f32| side(e, 5.5, 60.0, [(300.0, 20.0), (600.0, 0.0)]);
        let mut last = 0.0;
        for i in 0..4000 {
            let h = at(i as f32 * 0.1);
            assert!(h >= last - 1e-3, "{h} under {last}");
            last = h;
        }
        assert!(last > 900.0, "{last}");
        // Somewhere on it there are 20 m with little slope.
        let flat = (0..4000)
            .filter(|i| at(*i as f32 * 0.1 + 0.1) - at(*i as f32 * 0.1) < 0.04)
            .count();
        assert!(flat > 200, "{flat}");
    }
}
