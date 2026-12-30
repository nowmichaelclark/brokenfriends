//! The bear sight check: can the player see the bear on each kind of ground?
//!
//! It finds places on the zone (each kind of ground in the sun and in the
//! shade, the foot of a wall, a rise against the sky, a cave, deep water),
//! puts the bear there and takes a picture from the follow camera at its
//! normal distance. Then it measures how much the edge of the bear differs
//! from the picture around it.
//!
//! `godot --path game --resolution 1280x720 --fixed-fps 60 -- --bf-test=bear-sight --bf-sight-seed=1 --bf-sight-out=DIR`
//!
//! The report has a line for each place: the mean colour difference (CIE76,
//! about 2 is the least that an eye sees side by side) and the part of the
//! outline that is lost (a difference below `LOST_DE`). It needs a window.
//!
//! `--bf-sight-sets=rim:0.5,sheen:0.2;rim:1` compares values of
//! `BfBearModel` at each place, with no new build. The first set, number 0,
//! is always the bear of the game. A value is a number or a colour (#7a5530). `--bf-sight-places=slope,sky` takes only
//! some places (the start of a name). `--bf-sight-at=x,y,z,heading;...` adds
//! places of your own, also in the air: the bear is there for 0.2 s.
//! `--bf-sight-near=1` also takes a near picture of each. Use
//! `--bf-recipe=seeded` for the worlds of play: each has its own colours.

use crate::bear::{BfBear, BEAR_GROUP};
use crate::bear_model::BfBearModel;
use crate::follow_camera::{BfFollowCamera, FOLLOW_CAMERA_GROUP};
use crate::overlay::OVERLAY_GROUP;
use crate::terrain::{BfTerrain, TERRAIN_GROUP};
use godot::classes::base_material_3d::{Flags, ShadingMode};
use godot::classes::image::Format;
use godot::classes::{
    DirectionalLight3D, INode, Image, Material, MeshInstance3D, Os, RenderingServer,
    StandardMaterial3D,
};
use godot::prelude::*;

/// Below this colour difference, a part of the outline is lost.
const LOST_DE: f32 = 7.0;
/// The part of the view that a near picture shows.
const NEAR_LENS: f32 = 0.34;
/// The parts of the outline that the check looks at.
const SECTORS: usize = 24;
/// The step of the search for places, in metres, and its reach.
const GRID_M: f32 = 9.0;
const REACH_M: f32 = 560.0;

#[derive(Clone, Copy, Debug, PartialEq)]
enum Water {
    Dry,
    Dive,
}

#[derive(Clone, Debug)]
struct Place {
    name: String,
    at: Vector3,
    /// The way the bear looks (x, z). The camera is behind it.
    look: Vector2,
    pitch_deg: f32,
    water: Water,
    /// The steps of the game before the picture.
    ticks: u32,
}

struct Active {
    places: Vec<Place>,
    index: usize,
    tick: u32,
    out: String,
    seed: i64,
    report: Vec<String>,
    /// The values to try, after the bear of the game.
    sets: Vec<Vec<(String, Variant)>>,
}

/// The bear sight test.
#[derive(GodotClass)]
#[class(base = Node, init)]
pub struct BfBearSight {
    pending: bool,
    requested: bool,
    wait: f32,
    active: Option<Active>,
    base: Base<Node>,
}

fn arg(name: &str) -> Option<String> {
    let prefix = format!("--bf-sight-{name}=");
    Os::singleton()
        .get_cmdline_user_args()
        .as_slice()
        .iter()
        .find_map(|a| a.to_string().strip_prefix(&prefix).map(str::to_string))
}

/// A number, or a colour as `#rrggbb`.
fn value(text: &str) -> Option<Variant> {
    if text.starts_with('#') {
        return Some(Color::from_html(text)?.to_variant());
    }
    Some(text.parse::<f64>().ok()?.to_variant())
}

#[godot_api]
impl INode for BfBearSight {
    fn ready(&mut self) {
        self.pending = Os::singleton()
            .get_cmdline_user_args()
            .as_slice()
            .iter()
            .any(|a| *a == "--bf-test=bear-sight");
        let on = self.pending;
        self.base_mut().set_process(on);
        self.base_mut().set_physics_process(on);
        self.base_mut().set_physics_process_priority(100);
    }

    fn process(&mut self, delta: f64) {
        if self.pending {
            self.try_start(delta as f32);
        }
    }

    fn physics_process(&mut self, _delta: f64) {
        self.step();
    }
}

impl BfBearSight {
    fn node<T: Inherits<Node>>(&self, group: &str) -> Option<Gd<T>> {
        self.base()
            .get_tree()
            .get_first_node_in_group(group)?
            .try_cast::<T>()
            .ok()
    }

    fn try_start(&mut self, delta: f32) {
        let Some(mut terrain) = self.node::<BfTerrain>(TERRAIN_GROUP) else {
            return;
        };
        let busy = terrain.call("is_generating", &[]).booleanize()
            || terrain.call("generation_seconds", &[]).to::<f32>() <= 0.0;
        if busy {
            return;
        }
        let seed = arg("seed").and_then(|s| s.parse().ok()).unwrap_or(1_i64);
        if !self.requested {
            self.requested = true;
            if terrain.call("current_seed", &[]).to::<i64>() != seed {
                terrain.call("make_zone", &[seed.to_variant()]);
                return;
            }
        }
        self.wait += delta;
        if self.wait < 1.5 {
            return;
        }
        self.pending = false;
        let out = arg("out").unwrap_or_else(|| "/tmp/bear-sight".into());
        let _ = std::fs::create_dir_all(&out);
        let root = self.base().get_tree().get_root();
        let sun = root
            .find_children_ex("*")
            .type_("DirectionalLight3D")
            .recursive(true)
            .owned(false)
            .done()
            .iter_shared()
            .next()
            .and_then(|n| n.try_cast::<DirectionalLight3D>().ok())
            .map_or(Vector3::UP, |l| l.get_global_transform().basis.col_c());
        if let Some(mut overlay) = self.node::<Node>(OVERLAY_GROUP) {
            overlay.set("visible", &false.to_variant());
        }
        for name in ["StaminaRing", "Orb"] {
            let found = root.find_child_ex(name).recursive(true).owned(false).done();
            if let Some(mut node) = found {
                node.queue_free();
            }
        }
        let places = find_places(&terrain.bind(), Vector2::new(sun.x, sun.z));
        let only: Vec<String> = arg("places")
            .map(|s| s.split(',').map(str::to_string).collect())
            .unwrap_or_default();
        let places: Vec<Place> = places
            .into_iter()
            .filter(|p| only.is_empty() || only.iter().any(|o| p.name.starts_with(o.as_str())))
            .collect();
        let mut places = places;
        for (k, text) in arg("at").iter().flat_map(|s| s.split(';')).enumerate() {
            let n: Vec<f32> = text.split(',').filter_map(|v| v.parse().ok()).collect();
            if let [x, y, z, heading] = n[..] {
                let way = heading.to_radians();
                places.push(Place {
                    name: format!("at-{k}"),
                    at: Vector3::new(x, y, z),
                    look: Vector2::new(way.sin(), -way.cos()),
                    pitch_deg: -20.0,
                    water: Water::Dry,
                    ticks: 12,
                });
            }
        }
        let mut sets = vec![Vec::new()];
        for text in arg("sets").iter().flat_map(|s| s.split(';')) {
            sets.push(
                text.split(',')
                    .filter_map(|v| v.split_once(':'))
                    .filter_map(|(n, v)| Some((n.to_string(), value(v)?)))
                    .collect(),
            );
        }
        for p in &places {
            godot_print!("BfBearSight: {} at {:.0}", p.name, p.at);
        }
        self.active = Some(Active {
            places,
            index: 0,
            tick: 0,
            out,
            seed,
            report: Vec::new(),
            sets,
        });
        RenderingServer::singleton().set_render_loop_enabled(false);
    }

    fn step(&mut self) {
        let (Some(mut bear), Some(mut camera)) = (
            self.node::<BfBear>(BEAR_GROUP),
            self.node::<BfFollowCamera>(FOLLOW_CAMERA_GROUP),
        ) else {
            return;
        };
        let tree = self.base().get_tree();
        let Some(a) = &mut self.active else {
            return;
        };
        let Some(place) = a.places.get(a.index).cloned() else {
            let text = a.report.join("\n") + "\n";
            let _ = std::fs::write(format!("{}/report-{}.txt", a.out, a.seed), &text);
            godot_print!("BfBearSight: seed {} done\n{text}", a.seed);
            RenderingServer::singleton().set_render_loop_enabled(true);
            self.active = None;
            tree.clone().quit();
            return;
        };
        if a.tick == 0 {
            let mut b = bear.bind_mut();
            b.make_wet(0.0);
            b.go_to_facing(place.at + Vector3::new(0.0, 0.1, 0.0), place.look);
        }
        let dive = place.water == Water::Dive;
        let (wish, down) = match a.tick {
            30..=100 if dive => (place.look * 0.5, -1.0),
            101.. if dive => (place.look, 0.0),
            // Two steps, so it is a pose of the game and not only the rest.
            60.. => (place.look, 0.0),
            _ => (Vector2::ZERO, 0.0),
        };
        {
            let mut b = bear.bind_mut();
            b.set_test_input(wish, false);
            b.set_test_dive(down);
        }
        let behind = (-place.look.x).atan2(-place.look.y);
        camera
            .bind_mut()
            .set_look(behind, place.pitch_deg.to_radians());
        a.tick += 1;
        if a.tick < place.ticks {
            return;
        }
        let shot = |tree: &Gd<SceneTree>| -> Option<Gd<Image>> {
            RenderingServer::singleton().force_draw();
            let mut image = tree.get_root().get_texture()?.get_image()?;
            image.convert(Format::RGB8);
            Some(image)
        };
        let Some(mut model) = bear
            .get_node_or_null("Model")
            .and_then(|m| m.try_cast::<BfBearModel>().ok())
        else {
            return;
        };
        let mut seen = Vec::new();
        for (k, set) in a.sets.iter().enumerate() {
            let old: Vec<(String, Variant)> = set
                .iter()
                .map(|(n, _)| (n.clone(), model.get(n.as_str())))
                .collect();
            for (n, v) in set {
                model.set(n.as_str(), v);
            }
            if !set.is_empty() {
                model.call("refresh_look", &[]);
            }
            let _ = shot(&tree);
            let Some(image) = shot(&tree) else {
                return;
            };
            let file = format!("{}/{}-{}-{k}.png", a.out, a.seed, place.name);
            let _ = image.save_png(&GString::from(file.as_str()));
            seen.push(image);
            // The same view through a long lens.
            let camera = tree.get_root().get_camera_3d();
            if let (true, Some(mut camera)) = (arg("near").is_some(), camera) {
                let wide = camera.get_fov();
                camera.set_fov(wide * NEAR_LENS);
                if let Some(image) = shot(&tree) {
                    let file = format!("{}/{}-{}-{k}-near.png", a.out, a.seed, place.name);
                    let _ = image.save_png(&GString::from(file.as_str()));
                }
                camera.set_fov(wide);
            }
            for (n, v) in &old {
                model.set(n.as_str(), v);
            }
            if !set.is_empty() {
                model.call("refresh_look", &[]);
            }
        }
        // The same picture with a flat, bright bear tells where the bear is.
        let parts: Vec<Gd<MeshInstance3D>> = model
            .find_children_ex("*")
            .type_("MeshInstance3D")
            .recursive(true)
            .owned(false)
            .done()
            .iter_shared()
            .filter_map(|n| n.try_cast().ok())
            .collect();
        let mut flat = StandardMaterial3D::new_gd();
        flat.set_shading_mode(ShadingMode::UNSHADED);
        flat.set_flag(Flags::DISABLE_FOG, true);
        flat.set_albedo(Color::from_rgb(1.0, 0.0, 1.0));
        let kept: Vec<Option<Gd<Material>>> =
            parts.iter().map(|p| p.get_material_override()).collect();
        for p in &parts {
            p.clone()
                .set_material_override(&flat.clone().upcast::<Material>());
        }
        let _ = shot(&tree);
        let mask = shot(&tree);
        for (p, m) in parts.iter().zip(&kept) {
            p.clone().set_material_override(m.as_ref());
        }
        for (k, seen) in seen.iter().enumerate() {
            let Some(mask) = &mask else {
                break;
            };
            let (w, h) = (seen.get_width() as usize, seen.get_height() as usize);
            let s = sight(&seen.get_data().to_vec(), &mask.get_data().to_vec(), w, h);
            let line = match s {
                Some(s) => format!(
                    "{:<20} set {k}: difference {:5.1}, weakest quarter {:5.1}, lost {:3.0}% of the outline, {:3} px tall",
                    place.name, s.mean, s.weak, s.lost * 100.0, s.tall
                ),
                None => format!("{:<20} set {k}: no bear in the picture", place.name),
            };
            godot_print!("BfBearSight: {line}");
            a.report.push(line);
        }
        a.index += 1;
        a.tick = 0;
    }
}

/// Finds the places on a zone. `sun` is the way to the sun (x, z).
fn find_places(t: &BfTerrain, sun: Vector2) -> Vec<Place> {
    let sun = sun.normalized_or_zero();
    let start = t.start_point();
    let h = |p: Vector2| t.height_at(p.x, p.y);
    let grade = |p: Vector2| {
        let d = 1.2;
        Vector2::new(
            h(p + Vector2::new(d, 0.0)) - h(p - Vector2::new(d, 0.0)),
            h(p + Vector2::new(0.0, d)) - h(p - Vector2::new(0.0, d)),
        ) / (2.0 * d)
    };
    let depth = |p: Vector2| {
        let level = t.water_level_at(p.x, p.y);
        if level.is_nan() {
            -1.0
        } else {
            level - h(p)
        }
    };
    let n = (REACH_M / GRID_M) as i32;
    let mut grid: Vec<Vector2> = (-n..=n)
        .flat_map(|x| (-n..=n).map(move |z| Vector2::new(x as f32, z as f32) * GRID_M))
        .collect();
    grid.sort_by(|a, b| a.length().total_cmp(&b.length()));
    let mut places: Vec<Place> = Vec::new();
    let mut add = |name: String, p: Vector2, look: Vector2, pitch: f32, water: Water, y: f32| {
        if places.iter().all(|q| q.name != name) {
            places.push(Place {
                name,
                at: Vector3::new(p.x, y, p.y),
                look,
                pitch_deg: pitch,
                water,
                ticks: if water == Water::Dive { 130 } else { 84 },
            });
        }
    };
    for o in grid {
        let p = start + o;
        let wet = depth(p);
        if wet > 5.0 {
            let look = Vector2::new(0.6, 0.8);
            if [-6.0, 6.0].iter().all(|&k| depth(p + look * k) > 4.0) {
                let level = t.water_level_at(p.x, p.y);
                add("water-deep".into(), p, look, 12.0, Water::Dive, level);
            }
            continue;
        }
        if wet > -0.3 {
            continue;
        }
        let g = grade(p);
        let up = g.normalized_or_zero();
        let slope = g.length().atan().to_degrees();
        let ground = t.ground_name_at(p.x, p.y).to_string();
        // The slope that the camera sees has the light of the sun, or not.
        let lit = -up.dot(sun);
        let light = if lit > 0.6 {
            Some("sun")
        } else if lit < -0.6 {
            Some("shade")
        } else {
            None
        };
        if let Some(light) = light {
            let ahead = grade(p + up * 4.0).length().atan().to_degrees();
            if (24.0..36.0).contains(&slope) && ahead > 24.0 {
                let y = h(p);
                add(
                    format!("slope-{ground}-{light}"),
                    p,
                    up,
                    18.0,
                    Water::Dry,
                    y,
                );
            }
            let wall = (h(p + up * 3.0) - h(p + up * 1.5)) / 1.5;
            if slope < 25.0 && wall > 1.7 && h(p + up * 6.0) - h(p) > 5.0 {
                add(format!("wall-{light}"), p, up, 12.0, Water::Dry, h(p));
            }
        }
        // A rise: the ground goes down in front, so the sky is behind.
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let look = Vector2::new(a.sin(), a.cos());
            let y = h(p);
            let drops = [4.0, 10.0, 25.0, 60.0, 140.0]
                .iter()
                .all(|&d| h(p + look * d) < y - 0.25 * d.min(20.0));
            if slope < 30.0 && drops && h(p - look * 3.5) < y + 0.3 {
                let light = if look.dot(sun) > 0.3 { "sun" } else { "away" };
                add(format!("sky-{light}"), p, look, 6.0, Water::Dry, y);
            }
        }
        // A cave: a floor under the ground with room behind the bear.
        for down in [8.0, 16.0, 28.0, 45.0] {
            let y = h(p) - down;
            if !t.in_cave(p.x, y, p.y) {
                continue;
            }
            let floor = t.floor_at(p.x, y, p.y);
            let from = Vector3::new(p.x, floor + 0.8, p.y);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::FRAC_PI_4;
                let d = Vector3::new(a.sin(), 0.0, a.cos());
                let next = t.floor_at(p.x + d.x, floor + 1.0, p.y + d.z);
                let flat = (next - floor).abs() < 0.5;
                let water = depth(p) > 0.0 && t.water_level_at(p.x, p.y) > floor;
                if flat
                    && !water
                    && t.cave_ray(from, -d, 8.0) > 5.0
                    && t.cave_ray(from, d, 12.0) > 4.0
                {
                    let name = if t.cave_ray(from, d, 40.0) > 20.0 {
                        "cave-wide"
                    } else {
                        "cave-narrow"
                    };
                    let look = Vector2::new(d.x, d.z);
                    add(name.into(), p, look, 14.0, Water::Dry, floor);
                    break;
                }
            }
        }
    }
    places.sort_by(|a, b| a.name.cmp(&b.name));
    places
}

/// How well the outline of the bear shows in one picture.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Sight {
    /// The mean colour difference between the two sides of the outline.
    mean: f32,
    /// The mean of the weakest quarter of the outline.
    weak: f32,
    /// The part of the outline with a difference below `LOST_DE`.
    lost: f32,
    /// The height of the bear in the picture, in pixels.
    tall: usize,
}

/// CIE Lab (D65) of an sRGB pixel.
fn lab(rgb: [f32; 3]) -> [f32; 3] {
    let c = rgb.map(|v| {
        let v = v / 255.0;
        if v <= 0.04045 {
            v / 12.92
        } else {
            ((v + 0.055) / 1.055).powf(2.4)
        }
    });
    let f = |v: f32| {
        if v > 0.008856 {
            v.cbrt()
        } else {
            7.787 * v + 16.0 / 116.0
        }
    };
    let x = f((0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2]) / 0.95047);
    let y = f(0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2]);
    let z = f((0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2]) / 1.08883);
    [116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)]
}

/// Measures the outline. `seen` and `mask` are RGB8 pictures; the bear is
/// magenta in the mask.
fn sight(seen: &[u8], mask: &[u8], w: usize, h: usize) -> Option<Sight> {
    let is_bear = |x: usize, y: usize| {
        let i = 3 * (y * w + x);
        let (r, g, b) = (mask[i] as i32, mask[i + 1] as i32, mask[i + 2] as i32);
        r.min(b) - g > 90
    };
    let on: Vec<bool> = (0..w * h).map(|i| is_bear(i % w, i / w)).collect();
    let count = on.iter().filter(|b| **b).count();
    if count < 60 {
        return None;
    }
    let (mut cx, mut cy) = (0.0, 0.0);
    let (mut top, mut low) = (h, 0);
    for (i, _) in on.iter().enumerate().filter(|(_, b)| **b) {
        cx += (i % w) as f32;
        cy += (i / w) as f32;
        top = top.min(i / w);
        low = low.max(i / w);
    }
    let (cx, cy) = (cx / count as f32, cy / count as f32);
    let near = |x: usize, y: usize, r: i32, what: bool| {
        (-r..=r).any(|dy| {
            (-r..=r).any(|dx| {
                let (x, y) = (x as i32 + dx, y as i32 + dy);
                x >= 0
                    && y >= 0
                    && (x as usize) < w
                    && (y as usize) < h
                    && on[y as usize * w + x as usize] == what
            })
        })
    };
    // For each part of the outline: the ground, the edge of the bear, and
    // the fur a little inside it. The bear shows if one of the two differs.
    let mut sums = [[[0.0_f32; 4]; 3]; SECTORS];
    for y in top.saturating_sub(9)..(low + 10).min(h) {
        for x in 0..w {
            let inside = on[y * w + x];
            // Not the outermost pixels: they are a mix of both sides.
            let band = match inside {
                false if near(x, y, 7, true) && !near(x, y, 2, true) => 0,
                true if near(x, y, 1, false) => continue,
                true if near(x, y, 3, false) => 1,
                true if near(x, y, 8, false) => 2,
                _ => continue,
            };
            let turn = (y as f32 - cy).atan2(x as f32 - cx) / std::f32::consts::TAU + 0.5;
            let s = ((turn * SECTORS as f32) as usize).min(SECTORS - 1);
            let i = 3 * (y * w + x);
            for c in 0..3 {
                sums[s][band][c] += seen[i + c] as f32;
            }
            sums[s][band][3] += 1.0;
        }
    }
    let mut found: Vec<f32> = sums
        .iter()
        .filter(|s| s[0][3] > 0.0 && s[1][3] > 0.0)
        .map(|s| {
            let mean = |k: usize| lab([0, 1, 2].map(|c| s[k][c] / s[k][3].max(1.0)));
            let ground = mean(0);
            let from = |k: usize| {
                let bear = mean(k);
                let sum: f32 = (0..3).map(|c| (bear[c] - ground[c]).powi(2)).sum();
                if s[k][3] > 0.0 {
                    sum.sqrt()
                } else {
                    0.0
                }
            };
            from(1).max(from(2))
        })
        .collect();
    if found.is_empty() {
        return None;
    }
    found.sort_by(f32::total_cmp);
    let mean_of = |v: &[f32]| v.iter().sum::<f32>() / v.len().max(1) as f32;
    Some(Sight {
        mean: mean_of(&found),
        weak: mean_of(&found[..(found.len() / 4).max(1)]),
        lost: found.iter().filter(|d| **d < LOST_DE).count() as f32 / found.len() as f32,
        tall: low + 1 - top,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square bear of one colour on a ground of another colour.
    fn picture(bear: [u8; 3], ground: [u8; 3]) -> Vec<u8> {
        (0..64 * 64)
            .flat_map(|i| {
                let (x, y) = (i % 64, i / 64);
                let inside = (20..44).contains(&x) && (16..48).contains(&y);
                if inside {
                    bear
                } else {
                    ground
                }
            })
            .collect()
    }

    #[test]
    fn a_bear_with_the_colour_of_the_ground_is_lost() {
        let mask = picture([255, 0, 255], [90, 60, 40]);
        let s = sight(&picture([92, 61, 41], [90, 60, 40]), &mask, 64, 64).unwrap();
        assert!(s.lost > 0.99 && s.mean < 2.0, "{s:?}");
        assert_eq!(s.tall, 32);
        let s = sight(&picture([200, 160, 110], [90, 60, 40]), &mask, 64, 64).unwrap();
        assert!(s.lost < 0.01 && s.weak > 30.0, "{s:?}");
        let none = picture([90, 60, 40], [90, 60, 40]);
        assert_eq!(sight(&none, &none, 64, 64), None);
    }
}
