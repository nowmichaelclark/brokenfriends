//! Things for the look of the bear that the game does not use by default.
//!
//! - **Sizes to try:** `--bf-bear-sizes=FILE.json` gives other values of
//!   `bear_shape::Recipe`, with no new build. A size that is not in the
//!   file keeps its default.
//! - **Limbs that bend:** `--bf-bear-bend=DEG` is `limb_bend_deg` of
//!   `BfBearModel` (0: stiff limbs).
//! - **Long fur:** `long_fur_layers` on `BfBearModel` (0: off), or
//!   `--bf-bear-fur`. Copies of the fur, one over the other, look like
//!   hair that stands off the cloth. It draws about ten times as many
//!   triangles, so it is off (Mikey, 2026-12-30: a graphics setting for
//!   later). With it off, the mesh and the shader have no part of it.

use crate::bear_shape::{Part, PartDef, PartId, PartMesh, Piece, Recipe};
use glam::Vec3;
use godot::classes::Os;
use godot::obj::Singleton;

/// The length of the long fur, in metres.
pub const LONG_FUR_M: f32 = 0.006;
/// The layers of the long fur with `--bf-bear-fur`.
pub const LONG_FUR_LAYERS: u32 = 8;

fn args() -> Vec<String> {
    let args = Os::singleton().get_cmdline_user_args();
    args.as_slice().iter().map(|a| a.to_string()).collect()
}

/// Tells if the command line turns the long fur on.
pub fn fur_from_args() -> bool {
    args().iter().any(|a| a == "--bf-bear-fur")
}

/// The most that a limb bends, in degrees, from the command line.
pub fn bend_from_args() -> Option<f32> {
    args()
        .iter()
        .find_map(|a| a.strip_prefix("--bf-bear-bend="))?
        .parse()
        .ok()
}

/// The sizes from the command line, if there are some.
pub fn recipe_from_args() -> Option<Recipe> {
    let args = args();
    let file = args
        .iter()
        .find_map(|a| a.strip_prefix("--bf-bear-sizes="))?;
    let read = std::fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()));
    match read {
        Ok(recipe) => Some(recipe),
        Err(e) => {
            godot::global::godot_error!("--bf-bear-sizes: {e}");
            None
        }
    }
}

/// The triangles of a part with layers of long fur.
pub struct FurLayers {
    /// For each vertex: its number in the part, its layer (0 is the cloth,
    /// 1 the ends of the hair) and how long the fur is there (0 to 1).
    pub vertices: Vec<(u32, f32, f32)>,
    pub indices: Vec<u32>,
}

/// Copies the fur of a part `layers` times. `pile` is from [`pile_scale`].
pub fn fur_layers(mesh: &PartMesh, pile: &[f32], layers: u32) -> FurLayers {
    let count = mesh.positions.len() as u32;
    let long = |i: u32| pile.get(i as usize).copied().unwrap_or(0.0);
    let mut out = FurLayers {
        vertices: Vec::new(),
        indices: Vec::new(),
    };
    for layer in 0..=layers {
        let start = out.vertices.len() as u32;
        let place = layer as f32 / layers.max(1) as f32;
        out.vertices.extend((0..count).map(|i| (i, place, long(i))));
        for tri in mesh.indices.chunks_exact(3) {
            // The felt, the thread and the buttons have no fur.
            let furry = |i: u32| long(i) > 0.05 && mesh.looks[i as usize][0] > 0.5;
            if layer == 0 || tri.iter().any(|&i| furry(i)) {
                out.indices.extend(tri.iter().map(|&i| start + i));
            }
        }
    }
    out
}

/// The fur is short on the snout and the ears, and there is none next to
/// the felt, the thread and the buttons, so it does not cover them.
pub fn pile_scale(def: &PartDef, part: &Part, pile: f32) -> Vec<f32> {
    let bare: Vec<&Piece> = def.pieces.iter().skip(1).collect();
    part.mesh
        .positions
        .iter()
        .zip(&part.mesh.looks)
        .map(|(pos, look)| {
            let at = Vec3::from_array(*pos) + def.joint;
            let mut k: f32 = match def.id {
                PartId::LeftEar | PartId::RightEar => 0.6,
                PartId::Head => 0.8 - 1.6 * look[1],
                _ => 1.0,
            };
            // A thread lies in the fur: half of the fur next to it.
            for tube in &def.tubes {
                for q in &tube.points {
                    let d = q.distance(at) / (pile * 0.9 + 0.001);
                    k = k.min(0.28 + 0.72 * d.clamp(0.0, 1.0));
                }
            }
            for piece in &bare {
                let d = (piece.distance(at) - 0.0005) / (pile * 0.9 + 0.001);
                k = k.min(d.clamp(0.0, 1.0));
            }
            k.max(0.0)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bear_shape::{build, define};

    #[test]
    fn the_long_fur_copies_the_fur_and_not_the_felt() {
        let recipe = Recipe::default();
        let defs = define(&recipe);
        for (def, part) in defs.iter().zip(&build(&recipe)) {
            let pile = pile_scale(def, part, LONG_FUR_M);
            let fur = fur_layers(&part.mesh, &pile, 3);
            assert_eq!(fur.vertices.len(), 4 * part.mesh.positions.len());
            let triangles = fur.indices.len() / 3;
            assert!(triangles > part.mesh.triangles(), "{:?}", part.id);
            assert!(triangles <= 4 * part.mesh.triangles());
            assert!(fur
                .indices
                .iter()
                .all(|&i| (i as usize) < fur.vertices.len()));
        }
    }

    #[test]
    fn sizes_that_are_not_in_the_file_keep_their_default() {
        let recipe: Recipe = serde_json::from_str(r#"{"arm": 0.2}"#).unwrap();
        assert_eq!(recipe.arm, 0.2);
        assert_eq!(recipe.ear, Recipe::default().ear);
    }
}
