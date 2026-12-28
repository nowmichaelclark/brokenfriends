//! The dark caps in the ways into the caves (wave "nature", mouths).
//!
//! The cave walls have a mesh only near the camera. An eye outside that
//! looks into a mouth from far away would see the sky behind the last wall.
//! So one dark disc closes the way in of each mouth: past the part that is
//! always shown (`porch_m`), or `reach` metres from the eye if that is
//! deeper. The disc faces out, so an eye in the cave does not see it.

use bf_worldgen::caves::mouths::{along, porch_m, way_in};
use bf_worldgen::caves::Caves;
use godot::classes::geometry_instance_3d::ShadowCastingSetting;
use godot::classes::{ArrayMesh, Camera3D, MeshInstance3D, ShaderMaterial};
use godot::prelude::*;

/// The corners of a disc.
const SIDES: usize = 14;

struct Cap {
    node: Gd<MeshInstance3D>,
    /// The place of its mouth.
    mouth: [f32; 3],
    way: Vec<([f32; 3], f32)>,
    length_m: f32,
    porch_m: f32,
    /// The place along the way now, in metres (negative: not placed yet).
    at_m: f32,
}

/// A cap moves along the way in steps of this many metres.
const STEP_M: f32 = 2.0;

/// A cap reaches at most this far from the way in, in metres, if no rock
/// stops it before.
const CAP_MOST_M: f32 = 34.0;

/// An eye outside sees no more than this of a way in, in metres: farther in it
/// is black, and the rock there cost time for nothing.
const SEEN_M: f32 = 44.0;

/// The caps of one zone.
#[derive(Default)]
pub struct MouthCaps {
    caps: Vec<Cap>,
}

/// The positions and the triangles of a flat disc that faces +Z (clockwise
/// seen from the front, as Godot wants). `radius` gives the radius in each
/// direction (cos, sin).
pub fn disc(radius: impl Fn(f32, f32) -> f32) -> (Vec<Vector3>, Vec<i32>) {
    let mut points = vec![Vector3::ZERO];
    let mut tris = Vec::new();
    for i in 0..SIDES {
        let a = i as f32 / SIDES as f32 * std::f32::consts::TAU;
        let r = radius(a.cos(), a.sin());
        points.push(Vector3::new(a.cos() * r, a.sin() * r, 0.0));
        let next = 1 + (i + 1) % SIDES;
        tris.extend([0, next as i32, 1 + i as i32]);
    }
    (points, tris)
}

/// The place of a cap along the way in, or `None` for no cap: the eye is
/// near enough to see the end of the way with its own walls.
pub fn cap_place(eye_to_mouth_m: f32, reach_m: f32, porch_m: f32, length_m: f32) -> Option<f32> {
    let want = (reach_m - eye_to_mouth_m).max(porch_m);
    if want > length_m && eye_to_mouth_m + length_m < reach_m {
        return None;
    }
    Some(want.min(length_m - 0.5).max(0.5))
}

impl MouthCaps {
    /// Makes the caps of a zone as children of `parent`.
    pub fn new(caves: &Caves, parent: &mut Gd<Node3D>, material: &Gd<ShaderMaterial>) -> Self {
        let mut caps = Vec::new();
        for sys in &caves.systems {
            for m in &sys.mouths {
                let way = way_in(sys, m);
                let length_m = way
                    .windows(2)
                    .map(|w| {
                        let d = [0, 1, 2].map(|k| w[1].0[k] - w[0].0[k]);
                        (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt()
                    })
                    .sum::<f32>();
                if length_m < 2.0 {
                    continue;
                }
                let mut node = MeshInstance3D::new_alloc();
                node.set_name("MouthCap");
                node.set_material_override(material);
                node.set_cast_shadows_setting(ShadowCastingSetting::OFF);
                node.set_visible(false);
                parent.add_child(&node);
                caps.push(Cap {
                    node,
                    mouth: m.pos,
                    way,
                    length_m,
                    porch_m: porch_m(m.radius_m),
                    at_m: -1.0,
                });
            }
        }
        Self { caps }
    }

    /// Frees the nodes.
    pub fn free(&mut self) {
        for mut cap in self.caps.drain(..) {
            if cap.node.is_instance_valid() {
                cap.node.queue_free();
            }
        }
    }

    /// How far in the cap of the mouth at `mouth` closes the way for the eye now,
    /// in metres. `None` if the eye can see the end of the way.
    pub fn closed_at(&self, mouth: [f32; 3]) -> Option<f32> {
        let cap = self.caps.iter().find(|c| c.mouth == mouth)?;
        (cap.at_m >= 0.0 && cap.node.is_visible()).then_some(cap.at_m)
    }

    /// Puts each cap in its place for the camera. `reach_m` is how far the
    /// walls near the camera surely have a mesh. An eye at a cave
    /// (`camera_near_cave`) sees that far, and one outside less. `make` gives the mesh of
    /// a disc that is so many metres in.
    pub fn update(
        &mut self,
        camera: &Gd<Camera3D>,
        caves: &Caves,
        camera_in_cave: bool,
        camera_near_cave: bool,
        reach_m: f32,
        make: impl Fn(Vec<Vector3>, Vec<i32>, f32) -> Gd<ArrayMesh>,
    ) {
        let eye = camera.get_global_position();
        for cap in &mut self.caps {
            let first = cap.way[0].0;
            let mouth = Vector3::new(first[0], first[1], first[2]);
            let dist = eye.distance_to(mouth);
            // An eye in the way in, before the cap, must not see it.
            let place = if camera_in_cave && dist < reach_m + cap.porch_m {
                None
            } else {
                let reach_m = if camera_near_cave {
                    reach_m
                } else {
                    reach_m.min(dist + SEEN_M)
                };
                cap_place(dist, reach_m, cap.porch_m, cap.length_m)
            };
            let shown = place.is_some();
            if cap.node.is_visible() != shown {
                cap.node.set_visible(shown);
            }
            let Some(s) = place else {
                continue;
            };
            if (s - cap.at_m).abs() < STEP_M {
                continue;
            }
            let Some((at, dir, r)) = along(&cap.way, s) else {
                continue;
            };
            cap.at_m = s;
            let z = -Vector3::new(dir[0], dir[1], dir[2]);
            let side = if z.y.abs() > 0.9 {
                Vector3::RIGHT
            } else {
                Vector3::UP
            };
            let x = side.cross(z).normalized();
            let y = z.cross(x);
            // Out to a metre in the rock on each side, so the edge does not
            // show. A fixed radius came out of the ground over a thin roof.
            let (points, tris) = disc(|cos, sin| {
                let d = x * cos + y * sin;
                let mut q = 0.5;
                // A canyon is many times as high as it is wide.
                while q < (r * 2.5 + 3.0).max(CAP_MOST_M) {
                    let p = [at[0] + d.x * q, at[1] + d.y * q, at[2] + d.z * q];
                    if caves.cave_value(p) > 0.8 {
                        break;
                    }
                    q += 0.4;
                }
                q
            });
            cap.node.set_mesh(&make(points, tris, s));
            let basis = Basis::from_cols(x, y, z);
            let origin = Vector3::new(at[0], at[1], at[2]);
            cap.node
                .set_global_transform(Transform3D::new(basis, origin));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cap_stays_behind_the_porch_and_moves_in_as_the_eye_comes() {
        // Far away: right behind the part that always shows.
        assert_eq!(cap_place(300.0, 80.0, 18.0, 120.0), Some(18.0));
        // Near: as far from the eye as the walls reach.
        assert_eq!(cap_place(30.0, 80.0, 18.0, 120.0), Some(50.0));
        // A deep way whose end is past the reach: at its end.
        assert_eq!(cap_place(10.0, 80.0, 18.0, 71.0), Some(70.0));
        // The end of a short way is in reach: the eye sees the room.
        assert_eq!(cap_place(10.0, 80.0, 18.0, 60.0), None);
        // A way shorter than the porch, seen from far.
        assert_eq!(cap_place(300.0, 80.0, 18.0, 12.0), Some(11.5));
    }

    #[test]
    fn the_disc_faces_z() {
        let (p, t) = disc(|_, _| 1.0);
        assert_eq!(t.len(), SIDES * 3);
        let [a, b, c] = [p[t[0] as usize], p[t[1] as usize], p[t[2] as usize]];
        // Clockwise from the front: the cross product points away from +Z.
        assert!((b - a).cross(c - a).z < 0.0);
    }
}
