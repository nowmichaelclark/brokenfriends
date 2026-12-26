//! Not used: Mikey does not want planets in the sky (`plan/decisions.md`, R33).
//!
//! What hangs in the sky of a world: a giant planet
//! with bands and maybe a ring, or some small moons.
//!
//! A big moon of a giant planet turns the same face to it, as Io does to
//! Jupiter. So the giant stands still over one place of the land, 30 to 60
//! times as wide as our moon. Each body gets its light from the sun of the
//! world, so its phase fits the place of the sun: near the sun it is a thin
//! crescent, and far from it, it is nearly full. By day the air shines in front
//! of the body, so its dark side has the colour of the sky.
//!
//! The picture is added to the sky (`sky_cover` of the procedural sky). It goes
//! by the seed of the world, so all zones of one world have the same sky.

use crate::detmath::sin_cos;
use crate::noise::{gradient_noise, hash01};

/// The size of the sky picture in pixels: all around, and from top to bottom.
pub const WIDE_PX: usize = 2048;
pub const HIGH_PX: usize = 1024;

/// One body in the sky.
#[derive(Clone, Debug, PartialEq)]
pub struct Body {
    /// Where it is: a unit vector.
    pub at: [f32; 3],
    /// Half of its width in degrees.
    pub half_deg: f32,
    /// How many bands it has. 0: a moon of rock.
    pub bands: f32,
    /// The inner and the outer edge of its ring, in radii of the body.
    pub ring: Option<(f32, f32)>,
    /// The way that its poles point: a unit vector.
    pub pole: [f32; 3],
    /// The two colours of its bands or of its rock.
    pub colours: [[f32; 3]; 2],
    seed: u32,
}

type V3 = [f32; 3];

fn dot(a: V3, b: V3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(v: V3) -> V3 {
    let l = dot(v, v).sqrt().max(1e-6);
    v.map(|c| c / l)
}

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// The way to a place of the sky, from its angle around (from +Z to +X) and its
/// height, in degrees.
pub fn way(around_deg: f32, up_deg: f32) -> V3 {
    let (s, c) = sin_cos(around_deg.to_radians());
    let (h, k) = sin_cos(up_deg.to_radians());
    [k * s, h, k * c]
}

/// The bodies of a world. `sun_around_deg` keeps them away from the sun.
pub fn bodies(world_seed: u32, sun_around_deg: f32) -> Vec<Body> {
    let seed = world_seed.wrapping_mul(0x9E37_79B9) ^ 0x5B0D_1E50;
    let r = |i: i32, salt: i32| hash01(i, salt, seed);
    let kind = r(0, 0);
    let mut out: Vec<Body> = Vec::new();
    // Bands of ammonia and of methane; ochre, rose, blue and grey.
    const GIANTS: [[V3; 2]; 5] = [
        [[1.00, 0.88, 0.70], [0.78, 0.50, 0.32]],
        [[1.00, 0.86, 0.80], [0.74, 0.44, 0.40]],
        [[0.72, 0.90, 1.00], [0.38, 0.58, 0.88]],
        [[0.96, 0.93, 0.84], [0.66, 0.60, 0.50]],
        [[0.80, 0.96, 0.88], [0.44, 0.70, 0.62]],
    ];
    const ROCKS: [[V3; 2]; 4] = [
        [[0.95, 0.93, 0.90], [0.55, 0.53, 0.52]],
        [[0.98, 0.86, 0.72], [0.62, 0.42, 0.32]],
        [[0.92, 0.96, 1.00], [0.60, 0.68, 0.76]],
        [[1.00, 0.95, 0.70], [0.70, 0.52, 0.26]],
    ];
    let pole = |i: i32| {
        let (s, c) = sin_cos(r(i, 7) * std::f32::consts::TAU);
        unit([0.55 * s, 1.0, 0.55 * c])
    };
    if kind < 0.32 {
        let half_deg = 7.5 + 8.5 * r(1, 1);
        let ring = r(1, 2) < 0.45;
        let side = if r(1, 3) < 0.5 { 1.0 } else { -1.0 };
        out.push(Body {
            at: way(
                sun_around_deg + side * (65.0 + 95.0 * r(1, 4)),
                half_deg + 9.0 + 18.0 * r(1, 5),
            ),
            half_deg: if ring { half_deg * 0.72 } else { half_deg },
            bands: 5.0 + 7.0 * r(1, 6),
            ring: ring.then(|| (1.3 + 0.2 * r(1, 8), 1.95 + 0.5 * r(1, 9))),
            pole: pole(1),
            colours: GIANTS[(r(1, 10) * GIANTS.len() as f32) as usize % GIANTS.len()],
            seed: seed ^ 0x61A7,
        });
    }
    // Small moons, in some of the worlds with no giant too.
    let moons = match kind {
        k if k < 0.32 => (2.4 * r(2, 0)) as i32,
        k if k < 0.70 => 1 + (2.2 * r(2, 0)) as i32,
        _ => 0,
    };
    for i in 3..3 + moons {
        let half_deg = 0.6 + 2.6 * r(i, 1) * r(i, 1);
        let at = way(
            sun_around_deg + 40.0 + 280.0 * r(i, 2),
            half_deg + 14.0 + 40.0 * r(i, 3),
        );
        let clear = |b: &Body| {
            let near = (b.half_deg * b.ring.map_or(1.0, |q| q.1) + half_deg + 3.0).to_radians();
            dot(b.at, at) < sin_cos(near).1
        };
        if out.iter().all(clear) {
            out.push(Body {
                at,
                half_deg,
                bands: 0.0,
                ring: None,
                pole: pole(i),
                colours: ROCKS[(r(i, 4) * ROCKS.len() as f32) as usize % ROCKS.len()],
                seed: seed ^ (i as u32).wrapping_mul(0x517C_C1B7),
            });
        }
    }
    out
}

impl Body {
    /// The light of the body from one way of the sky: a colour from 0 to 1.
    /// `sun` is the way to the sun.
    fn light(&self, way: V3, sun: V3) -> Option<V3> {
        let c = self.at;
        let cos = dot(way, c);
        if cos <= 0.0 {
            return None;
        }
        // Where the way meets the plane of the body, in radii of it.
        let size = {
            let (s, k) = sin_cos(self.half_deg.to_radians());
            s / k
        };
        let p = [0, 1, 2].map(|k| (way[k] / cos - c[k]) / size);
        let far = dot(p, p).sqrt();
        if far > self.ring.map_or(1.1, |r| r.1 + 0.1) {
            return None;
        }
        // One pixel of the picture, in radii.
        let px = 360.0 / WIDE_PX as f32 / self.half_deg;
        let mut out = [0.0f32; 3];
        let on = 1.0 - smooth(1.0 - px, 1.0 + px, far);
        if on > 0.0 {
            let deep = (1.0 - far * far).max(0.0).sqrt();
            // The side to us.
            let n = [0, 1, 2].map(|k| p[k] - c[k] * deep);
            let shine = smooth(-0.06, 0.5, dot(n, sun)) * (0.55 + 0.45 * deep);
            let tone = self.tone(n);
            out = [0, 1, 2].map(|k| {
                let [a, b] = self.colours;
                (b[k] + (a[k] - b[k]) * tone) * shine * on
            });
        }
        if let Some((inner, outer)) = self.ring {
            // Where the way meets the plane of the ring.
            let t = -dot(p, self.pole) / dot(c, self.pole);
            let q = [0, 1, 2].map(|k| p[k] + c[k] * t);
            let r = dot(q, q).sqrt();
            let edge = 2.0 * px / dot(c, self.pole).abs().max(0.2);
            let band =
                smooth(inner - edge, inner + edge, r) * smooth(outer + edge, outer - edge, r);
            if band > 0.0 && (t < 0.0 || on < 1.0) {
                let fine = gradient_noise(r * 9.0, 0.5, self.seed ^ 3).value;
                let gap = smooth(0.0, 0.05, (r - inner - 0.68 * (outer - inner)).abs());
                let along = dot(q, sun);
                let off = [0, 1, 2].map(|k| q[k] - sun[k] * along);
                let dark = if along < 0.0 {
                    smooth(0.95, 1.05, dot(off, off).sqrt())
                } else {
                    1.0
                };
                let thick = band * gap * (0.62 + 0.5 * fine).clamp(0.0, 1.0);
                let over = if t < 0.0 { thick } else { thick * (1.0 - on) };
                let lit = 0.8 * dark;
                out = [0, 1, 2].map(|k| {
                    let own = 0.5 + 0.5 * self.colours[0][k];
                    out[k] * (1.0 - 0.8 * over) + own * lit * over
                });
            }
        }
        Some(out)
    }

    /// Where the surface is between its two colours, 0 to 1.
    fn tone(&self, n: V3) -> f32 {
        let side = unit(cross(self.pole, [0.3, 0.1, 0.9]));
        let up = dot(n, self.pole);
        let a = dot(n, side);
        let b = dot(n, cross(self.pole, side));
        let noise = |f: f32, g: f32, salt: u32| {
            gradient_noise(a * f + b * g * 0.6, up * g + b * f * 0.7, self.seed ^ salt).value
        };
        if self.bands > 0.0 {
            // The wind pulls the clouds along the bands.
            let wave = 0.05 * noise(2.5, 9.0, 1) + 0.015 * noise(9.0, 22.0, 2);
            let v = gradient_noise((up + wave) * self.bands, 3.5, self.seed ^ 7).value;
            return (0.5 + 1.1 * v + 0.12 * noise(4.0, 26.0, 4)).clamp(0.0, 1.0);
        }
        // Dark seas of old lava, and pale spots where something hit.
        let seas = smooth(-0.12, 0.22, noise(1.7, 1.9, 1) + 0.4 * noise(4.1, 4.4, 2));
        (0.25 + 0.6 * seas + 0.35 * noise(9.0, 9.5, 5)).clamp(0.0, 1.0)
    }
}

/// The picture of the sky, RGB, to add to the colour of the air. `sun` is the
/// way to the sun. The picture goes around from -Z by +X, and from the top down.
pub fn paint(bodies: &[Body], sun: V3) -> Vec<u8> {
    use rayon::prelude::*;
    let mut out = vec![0u8; WIDE_PX * HIGH_PX * 3];
    let rows = out.par_chunks_mut(WIDE_PX * 3).enumerate();
    rows.for_each(|(y, row)| {
        let (s, up) = sin_cos((y as f32 + 0.5) / HIGH_PX as f32 * std::f32::consts::PI);
        // Low in the sky the light goes through more of the air.
        let clear = smooth(0.0, 0.42, up);
        if clear <= 0.0 {
            return;
        }
        let up_deg = 90.0 - (y as f32 + 0.5) / HIGH_PX as f32 * 180.0;
        let near = |b: &&Body| {
            let reach = b.half_deg * b.ring.map_or(1.1, |r| r.1 + 0.2) * 1.1 + 1.0;
            let sin = b.at[1];
            // The sine changes less than the angle does.
            (sin - up).abs() < reach.to_radians() && up_deg > 0.0
        };
        let here: Vec<&Body> = bodies.iter().filter(near).collect();
        if here.is_empty() {
            return;
        }
        for (x, px) in row.chunks_mut(3).enumerate() {
            let (a, b) = sin_cos((x as f32 + 0.5) / WIDE_PX as f32 * std::f32::consts::TAU);
            let way = [a * s, up, -b * s];
            for body in &here {
                let Some(light) = body.light(way, sun) else {
                    continue;
                };
                for k in 0..3 {
                    let v = f32::from(px[k]) + light[k] * clear * 255.0;
                    px[k] = v.min(255.0) as u8;
                }
            }
        }
    });
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_worlds_have_a_giant_and_some_have_an_empty_sky() {
        let all: Vec<Vec<Body>> = (1..200).map(|s| bodies(s, 30.0)).collect();
        let giants = all
            .iter()
            .filter(|b| b.iter().any(|b| b.bands > 0.0))
            .count();
        let empty = all.iter().filter(|b| b.is_empty()).count();
        assert!((45..85).contains(&giants), "{giants}");
        assert!((40..80).contains(&empty), "{empty}");
        for b in all.iter().flatten() {
            assert!((dot(b.at, b.at) - 1.0).abs() < 1e-3);
            // It stands free of the horizon and away from the sun.
            assert!(b.at[1] > sin_cos(b.half_deg.to_radians()).0);
            assert!(dot(b.at, way(30.0, 45.0)) < 0.93, "{b:?}");
        }
    }

    #[test]
    fn a_body_beside_the_sun_is_a_crescent() {
        let share = |around: f32| {
            let body = Body {
                at: way(around, 30.0),
                half_deg: 10.0,
                bands: 0.0,
                ring: None,
                pole: [0.0, 1.0, 0.0],
                colours: [[1.0; 3]; 2],
                seed: 5,
            };
            let sky = paint(&[body], way(0.0, 30.0));
            let lit = sky.chunks(3).filter(|p| p[0] > 60).count();
            lit as f32
        };
        let (near, across) = (share(40.0), share(170.0));
        assert!(near > 0.0 && near < 0.45 * across, "{near} {across}");
    }
}
