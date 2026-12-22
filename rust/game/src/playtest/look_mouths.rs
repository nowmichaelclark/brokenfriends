//! The Look tour views of the ways into the caves: a hillside mouth from
//! 60 to 400 m, where the terrain is made of coarse rings, and the
//! sinkholes from near and far.

use super::look::{eye_that_sees, ground, spec, widest_mouth, KindSpec, LookWorld, Raw};
use bf_worldgen::caves::{Caves, Mouth, MouthKind};

/// The distances of the far mouth views, in metres.
const FAR_M: [f32; 4] = [60.0, 120.0, 250.0, 400.0];
/// The heights of the eye that a far view tries, in metres.
const LIFTS_M: [f32; 6] = [3.0, 8.0, 20.0, 40.0, 70.0, 110.0];

pub fn kinds() -> Vec<KindSpec> {
    let mut out = Vec::new();
    for d in FAR_M {
        out.push(spec(
            &format!("mouth_{d:.0}"),
            &format!("Cave mouth from {d:.0} m"),
            "The widest hillside mouth from far: a dark opening in the hill with a smooth outline. No sky through or around it, no saw-tooth, no sheets.",
            true,
            None,
        ));
    }
    for (id, title) in [
        ("sinkhole", "Sinkhole from its edge"),
        ("sinkhole_60", "Sinkhole from 60 m"),
        ("sinkhole_250", "Sinkhole from 250 m"),
    ] {
        out.push(spec(
            id,
            title,
            "The widest hole in the ground: the ground bends down into rock walls. No sky in it, no ring, no saw-tooth.",
            true,
            None,
        ));
    }
    out
}

/// The view of a kind of this module, or `None` if the kind is not here.
pub fn view(world: &LookWorld, id: &str) -> Option<Result<Raw, String>> {
    if let Some(d) = id.strip_prefix("mouth_").and_then(|d| d.parse().ok()) {
        return Some(mouth_view(world, d));
    }
    match id {
        "sinkhole" => Some(hole_view(world, None)),
        _ => id
            .strip_prefix("sinkhole_")
            .and_then(|d| d.parse().ok())
            .map(|d| hole_view(world, Some(d))),
    }
}

fn caves_of<'a>(world: &'a LookWorld) -> Result<&'a Caves, String> {
    world
        .caves
        .ok_or_else(|| "the zone has no caves".to_string())
}

fn mouth_view(world: &LookWorld, dist: f32) -> Result<Raw, String> {
    let caves = caves_of(world)?;
    let (si, m) = widest_mouth(caves).ok_or("the zone has no hillside mouth")?;
    Ok(far_view(
        world,
        m,
        dist,
        &format!("hillside mouth of cave system {si}"),
    ))
}

fn hole_view(world: &LookWorld, dist: Option<f32>) -> Result<Raw, String> {
    let caves = caves_of(world)?;
    let m = caves
        .mouths()
        .filter(|m| m.kind == MouthKind::Sinkhole)
        .max_by(|a, b| a.radius_m.total_cmp(&b.radius_m))
        .ok_or("the zone has no hole")?;
    if let Some(d) = dist {
        return Ok(far_view(world, m, d, "widest hole"));
    }
    let r = m.radius_m;
    let (eye, hidden) = eye_that_sees(
        world.zone,
        [m.pos[0], m.pos[2]],
        [1.0, 0.0],
        r * 1.6 + 6.0,
        &[2.5, 4.0, 7.0],
        &[[m.pos[0], m.pos[1] + 0.5, m.pos[2]]],
    );
    Ok(Raw {
        place: format!(
            "widest hole at ({:.0}, {:.0}, {:.0}), radius {r:.1} m, from its edge",
            m.pos[0], m.pos[1], m.pos[2]
        ),
        eye,
        target: [m.pos[0], m.pos[1] - r * 0.6, m.pos[2]],
        bear: None,
        hidden,
    })
}

fn far_view(world: &LookWorld, m: &Mouth, dist: f32, what: &str) -> Raw {
    let subject = [m.pos[0], m.pos[1] + m.radius_m * 0.6 + 0.5, m.pos[2]];
    // A hole in the ground faces up, so it has no direction of its own.
    let level = m.facing[0].hypot(m.facing[1]);
    let dir = if level > 0.1 { m.facing } else { [1.0, 0.0] };
    let (eye, hidden) = eye_that_sees(
        world.zone,
        [m.pos[0], m.pos[2]],
        dir,
        dist,
        &LIFTS_M,
        &[subject],
    );
    Raw {
        place: format!(
            "{what} at ({:.0}, {:.0}, {:.0}), radius {:.1} m, from {dist:.0} m, {:.0} m over the ground",
            m.pos[0],
            m.pos[1],
            m.pos[2],
            m.radius_m,
            eye[1] - ground(world.zone, eye[0], eye[2])
        ),
        eye,
        target: subject,
        bear: None,
        hidden,
    }
}
