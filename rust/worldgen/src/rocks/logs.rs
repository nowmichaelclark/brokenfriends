//! Logs of a petrified forest (`plan/mineral-worlds.md`).
//!
//! A flood carried trees down a river and buried them in ash and mud. Water
//! with silica went through the wood and turned it to quartz, cell by cell.
//! Iron, carbon and manganese coloured it. Quartz is brittle, so the trunks
//! broke straight across into drums when the land rose. The soft rock wore
//! away, and they lie on it. Most of them point the way that the flood ran.
//!
//! As the columns of basalt, the drums are not cut from voxels: each one is an
//! own closed solid, and its cut ends have rings of colour.

use super::mesh::{Ground, RockMesh};
use super::sdf::{add, cross, dot, length, normalize, scale, sub, V3};
use super::{Form, Palette};
use crate::detmath::{sin_cos, smoothstep};
use crate::noise::{gradient_noise, hash01};

/// One drum, in the local frame of the form.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drum {
    /// The middles of the two ends, and the radius there.
    pub ends: [V3; 2],
    pub radius: [f32; 2],
    /// The number of its tree: the drums of one tree have one pattern.
    pub tree: u32,
}

/// The drums of a form.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Logs {
    pub drums: Vec<Drum>,
}

/// The colours of the stone in the wood: iron red, ochre, white quartz,
/// purple from manganese, blue grey, and black from carbon. A dark middle looks
/// like a hollow log, so the last two are only in a ring.
const STONE: [V3; 6] = [
    [0.80, 0.22, 0.11],
    [0.95, 0.60, 0.17],
    [0.97, 0.90, 0.80],
    [0.58, 0.28, 0.50],
    [0.42, 0.54, 0.66],
    [0.22, 0.15, 0.15],
];
/// The sides of a drum, near and far.
const SIDES: [usize; 2] = [11, 6];
/// The rings of a cut end, as a part of the radius.
const RINGS: [f32; 3] = [1.0, 0.84, 0.44];

impl Drum {
    fn distance(&self, p: V3) -> f32 {
        let [a, b] = self.ends;
        let long = length(sub(b, a)).max(1e-3);
        let axis = scale(sub(b, a), 1.0 / long);
        let along = dot(sub(p, a), axis);
        let out = length(sub(sub(p, a), scale(axis, along)));
        let t = (along / long).clamp(0.0, 1.0);
        let r = self.radius[0] + (self.radius[1] - self.radius[0]) * t;
        (out - r).max(-along).max(along - long)
    }
}

impl Logs {
    /// The signed distance from a local point (about).
    pub fn distance(&self, p: V3) -> f32 {
        self.drums
            .iter()
            .map(|d| d.distance(p))
            .fold(f32::MAX, f32::min)
    }

    /// The highest point.
    pub fn top(&self) -> f32 {
        let high = |d: &Drum| (d.ends[0][1] + d.radius[0]).max(d.ends[1][1] + d.radius[1]);
        self.drums.iter().map(high).fold(0.0, f32::max)
    }

    /// The radius that holds all drums.
    pub fn radius(&self) -> f32 {
        self.drums
            .iter()
            .flat_map(|d| [0, 1].map(|k| super::flat(d.ends[k][0], d.ends[k][2]) + d.radius[k]))
            .fold(0.0, f32::max)
    }

    /// The number of triangles of the near mesh.
    pub fn triangles(&self) -> f32 {
        let ring = SIDES[0] * 2;
        (self.drums.len() * (ring + 2 * (ring * (RINGS.len() - 1) + SIDES[0]))) as f32
    }

    /// Makes the mesh. The far mesh has fewer sides, and one ring in its ends.
    pub fn mesh(&self, form: &Form, palette: &Palette, ground: &Ground, far: bool) -> RockMesh {
        let mut m = RockMesh {
            voxel_m: 0.1,
            ..RockMesh::default()
        };
        let sides = SIDES[usize::from(far)];
        let bark = [0, 1, 2].map(|k| 0.45 * palette.soft[k] + 0.55 * [0.40, 0.25, 0.19][k]);
        for (number, d) in self.drums.iter().enumerate() {
            let key = form.seed ^ d.tree.wrapping_mul(0x9E37);
            let pick = |salt: i32| (hash01(d.tree as i32, salt, form.seed) * 5.99) as usize;
            let middle = pick(1) % 4;
            let ring = (middle + 1 + pick(2) % 3) % 4;
            let inner = [STONE[pick(3)], STONE[ring], STONE[middle]];
            let ends = d.ends.map(|e| form.to_world(e));
            let axis = normalize(sub(ends[1], ends[0]));
            let help = if axis[1].abs() > 0.8 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let u = normalize(cross(help, axis));
            let v = cross(axis, u);
            // The trunk is not round, and its shape changes slowly along it.
            let around: Vec<(V3, [f32; 2])> = (0..sides)
                .map(|k| {
                    let (sn, cs) = sin_cos(k as f32 / sides as f32 * std::f32::consts::TAU);
                    let lump = |e: usize| {
                        let own = d.ends[e][0] * 0.35;
                        1.0 + 0.24 * gradient_noise(cs * 1.2 + 7.0, sn * 1.2 + own, key).value
                    };
                    (add(scale(u, cs), scale(v, sn)), [lump(0), lump(1)])
                })
                .collect();
            let mut put = |p: V3, n: V3, c: V3| {
                // Sand lies at the foot, and dust on the top.
                let above = p[1] - ground.height(p[0], p[2]);
                let low = 1.0 - smoothstep(0.0, 0.22, above);
                let dusty = 0.45 * smoothstep(0.75, 1.0, n[1]);
                let sand = ground.colour(p[0], p[2]).unwrap_or(palette.dust);
                let k = low.max(dusty);
                let deep = 0.7 + 0.3 * smoothstep(0.0, 0.7, above);
                let c = [0, 1, 2].map(|i| (c[i] + (sand[i] - c[i]) * k) * deep.max(low));
                m.positions.push(p);
                m.normals.push(n);
                m.colours.push([c[0], c[1], c[2], 0.0]);
                m.uvs.push([0.0, 0.5]);
                m.positions.len() as u32 - 1
            };
            let mut tri: Vec<[u32; 3]> = Vec::new();
            // The bark: grooves run along the trunk.
            let mut side: Vec<[u32; 2]> = Vec::new();
            for (k, (out, wide)) in around.iter().enumerate() {
                let tone = 0.78 + 0.42 * hash01(k as i32, d.tree as i32, form.seed ^ 0xBA);
                // Where the outer wood is gone, the coloured stone shows.
                let gone = hash01(k as i32, number as i32, form.seed ^ 0xBB);
                let part = 0.75 * smoothstep(0.45, 0.8, gone);
                let own = inner[1 + (gone * 97.0) as usize % 2];
                side.push([0, 1].map(|e| {
                    let p = add(ends[e], scale(*out, d.radius[e] * wide[e]));
                    put(
                        p,
                        *out,
                        [0, 1, 2].map(|i| (bark[i] + (own[i] - bark[i]) * part) * tone),
                    )
                }));
            }
            for k in 0..sides {
                let (a, b) = (side[k], side[(k + 1) % sides]);
                tri.push([a[0], b[0], b[1]]);
                tri.push([a[0], b[1], a[1]]);
            }
            for e in 0..2 {
                let n = if e == 0 { scale(axis, -1.0) } else { axis };
                let rings: &[f32] = if far { &RINGS[..1] } else { &RINGS };
                let mut last: Vec<u32> = Vec::new();
                for (ri, part) in rings.iter().enumerate() {
                    let here: Vec<u32> = around
                        .iter()
                        .enumerate()
                        .map(|(k, (out, wide))| {
                            let p = add(ends[e], scale(*out, d.radius[e] * wide[e] * part));
                            // The colours run into each other in spots.
                            let spot = hash01(k as i32 / 2, ri as i32, key ^ (number as u32 & 1));
                            let c = match ri {
                                0 if !far => bark.map(|c| c * 1.15),
                                _ => {
                                    let i = ri.saturating_sub(1) + usize::from(spot > 0.72);
                                    inner[i % 3].map(|c| c * (0.86 + 0.26 * spot))
                                }
                            };
                            put(p, n, c)
                        })
                        .collect();
                    for k in 0..if ri == 0 { 0 } else { sides } {
                        let j = (k + 1) % sides;
                        let quad = [last[k], last[j], here[j], here[k]];
                        let fan = [[quad[0], quad[1], quad[2]], [quad[0], quad[2], quad[3]]];
                        tri.extend(fan);
                    }
                    last = here;
                }
                let mid = put(ends[e], n, inner[2]);
                tri.extend((0..sides).map(|k| [last[k], last[(k + 1) % sides], mid]));
            }
            // Clockwise seen from the air, whatever way the corners go round.
            for t in tri {
                let q = t.map(|i| m.positions[i as usize]);
                let n = m.normals[t[0] as usize];
                if dot(cross(sub(q[1], q[0]), sub(q[2], q[0])), n) > 0.0 {
                    m.indices.extend([t[0], t[2], t[1]]);
                } else {
                    m.indices.extend(t);
                }
            }
        }
        m
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drum() -> Drum {
        Drum {
            ends: [[0.0, 0.5, 0.0], [3.0, 0.7, 0.0]],
            radius: [1.0, 0.9],
            tree: 0,
        }
    }

    #[test]
    fn the_distance_is_less_than_zero_in_the_wood_only() {
        let logs = Logs {
            drums: vec![drum()],
        };
        assert!(logs.distance([1.5, 0.6, 0.0]) < -0.8);
        assert!(logs.distance([1.5, 0.6, 1.5]) > 0.4);
        assert!(logs.distance([4.0, 0.7, 0.0]) > 0.9);
        assert!(logs.top() > 1.5 && logs.radius() > 3.8);
    }

    #[test]
    fn the_logs_of_a_world_are_closed_solids_near_and_far() {
        // The first world from 30 on that has logs.
        let (zone, rocks) = (30..60)
            .filter_map(|seed| {
                let recipe = crate::recipe::ZoneRecipe::seeded(seed, 0, 0, &Default::default());
                let style = super::super::RockStyle::for_recipe(&recipe);
                if style.weights[super::super::Kind::Logs.index()] <= 0.0 {
                    return None;
                }
                let zone =
                    crate::highlands::generate(recipe.zone_seed(), 2048, 1.0, &recipe.highlands);
                let rocks = super::super::place(&zone, None, &[], &recipe);
                let own =
                    |f: &super::super::Form| matches!(&f.own, Some(super::super::Own::Logs(_)));
                rocks.forms.iter().any(own).then_some((zone, rocks))
            })
            .next()
            .expect("a world with logs");
        let ground = Ground {
            heights: &zone.heights,
            colours: &[],
        };
        let mut seen = 0;
        for f in &rocks.forms {
            let Some(super::super::Own::Logs(logs)) = &f.own else {
                continue;
            };
            seen += 1;
            for far in [false, true] {
                let m = logs.mesh(f, &rocks.style.palette, &ground, far);
                if !far {
                    assert_eq!(m.indices.len() / 3, logs.triangles() as usize);
                }
                // The volume of a closed solid with its faces out is right.
                let v: f32 = m
                    .indices
                    .chunks_exact(3)
                    .map(|t| {
                        let q = [0, 1, 2].map(|k| sub(m.positions[t[k] as usize], f.origin));
                        -dot(q[0], cross(q[1], q[2])) / 6.0
                    })
                    .sum();
                let want: f32 = logs
                    .drums
                    .iter()
                    .map(|d| {
                        let r = 0.5 * (d.radius[0] + d.radius[1]);
                        std::f32::consts::PI * r * r * length(sub(d.ends[1], d.ends[0]))
                    })
                    .sum();
                assert!((0.6..1.25).contains(&(v / want)), "{v} m3 and not {want}");
            }
        }
        assert!(seen > 0);
    }
}
