//! The scatter and obstacle rules: things that float, lie under the ground
//! or stand under water.

use super::{Acc, Finding, Place, PARAMS};
use crate::fingerprint::GameZone;
use crate::obstacles::Kind;
use crate::scatter::{chunk_instances, exclusions, Class, ScatterParams};
use rayon::prelude::*;

/// The three scatter accumulators of one thread.
struct Scatter {
    float: Acc,
    buried: Acc,
    wet: Acc,
    inside: Acc,
    props: u64,
}

impl Scatter {
    fn new() -> Self {
        Self {
            float: Acc::new("scatter_float"),
            buried: Acc::new("scatter_buried"),
            wet: Acc::new("scatter_under_water"),
            inside: Acc::new("rock_prop_inside"),
            props: 0,
        }
    }
}

pub(super) fn run(
    g: &GameZone,
    forms: &crate::rocks::Rocks,
    facts: &mut Vec<(&'static str, String)>,
) -> Vec<(&'static str, Finding)> {
    let zone = &g.zone;
    let h = &zone.heights;
    let params: &ScatterParams = &g.scatter;
    let excl = exclusions(zone, &g.obstacles, params);
    let half = h.world_size() * 0.5;

    let mut jobs = Vec::new();
    // The reeds stand in the water, and the leaves float on it.
    for class in Class::ALL.into_iter().filter(|c| *c != Class::Reed) {
        let chunk = params.chunk_m(class);
        let n = (half / chunk).ceil() as i32;
        for cz in -n..n {
            for cx in -n..n {
                jobs.push((class, cx, cz));
            }
        }
    }
    let total = jobs
        .par_iter()
        .fold(Scatter::new, |mut s, &(class, cx, cz)| {
            let mut props = chunk_instances(zone, params, &excl, class, cx, cz);
            // As `BfScatter` does it.
            forms.clear_props(&mut props);
            for i in props {
                s.props += 1;
                let [x, y, z] = i.pos;
                let r = 0.5 * i.scale[0].max(i.scale[2]) * PARAMS.footprint_part;
                let mut lo = h.sample_world(x, z);
                for (dx, dz) in [(r, 0.0), (-r, 0.0), (0.0, r), (0.0, -r)] {
                    let g = h.sample_world(x + dx, z + dz);
                    lo = lo.min(g);
                }
                let top = y + i.scale[1];
                let place = |what: &str| Place {
                    x,
                    z,
                    note: format!(
                        "{} {what}, base y {y:.2}, size {:.2} m",
                        class.name(),
                        i.scale[1]
                    ),
                };
                s.float.see(y - lo, || place(&format!("ground {lo:.2}")));
                let mid = h.sample_world(x, z);
                s.buried
                    .see(mid - top, || place(&format!("ground {mid:.2}")));
                s.inside
                    .see(forms.prop_depth(&i).max(0.0), || place("in a rock form"));
                if let Some(w) = zone.water.at(h, x, z) {
                    s.wet.see(w.level - top, || {
                        place(&format!("water level {:.2}", w.level))
                    });
                }
            }
            s
        })
        .reduce(Scatter::new, |mut a, b| {
            a.float.merge(b.float);
            a.buried.merge(b.buried);
            a.wet.merge(b.wet);
            a.inside.merge(b.inside);
            a.props += b.props;
            a
        });
    facts.push(("props", format!("{}", total.props)));

    let mut o_float = Acc::new("obstacle_float");
    let mut o_buried = Acc::new("obstacle_buried");
    let mut o_wet = Acc::new("obstacle_in_water");
    for o in &g.obstacles {
        let [x, y, z] = o.pos;
        // A lid stands over its pit: the ground at the place is lower.
        let lid = match &o.kind {
            Kind::AshCrust { depth, .. } | Kind::SinkingSand { depth, .. } => *depth,
            _ => 0.0,
        };
        let ground = h.sample_world(x, z);
        let place = |what: String| Place {
            x,
            z,
            note: format!("{} #{}: {what}", o.kind.name(), o.id),
        };
        o_float.see(y - ground - lid, || {
            place(format!("y {y:.2}, ground {ground:.2}, lid {lid:.2}"))
        });
        o_buried.see(ground - y, || {
            place(format!("y {y:.2}, ground {ground:.2}"))
        });
        // Every obstacle, stepping stones too, keeps out of water
        // (2026-12-20: `obstacles::WATER_EDGE_M`).
        let depth = zone.water.at(h, x, z).map_or(0.0, |w| w.depth);
        o_wet.see(depth, || place(format!("water {depth:.2} m deep")));
    }
    facts.push(("obstacles", format!("{}", g.obstacles.len())));
    vec![
        total.float.finish(),
        total.buried.finish(),
        total.wet.finish(),
        total.inside.finish(),
        o_float.finish(),
        o_buried.finish(),
        o_wet.finish(),
    ]
}
