//! Prints free views of the falls of a seed for the look tour
//! (`tools/look-tour.sh --at ...`): the widest fall, a thin creek fall, a
//! fall that widens, one that narrows, the tallest, a glowing one, a
//! thick one and a fall that runs into another.
//!
//! `cargo run --release -p bf-worldgen --example fall_views -- 1 7 42`

use bf_worldgen::fall_shape::{class_name, FallShapeParams};
use bf_worldgen::fingerprint::{game_zone as plain_zone, game_zone_of, GameZone};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use bf_worldgen::water::WaterKind;
use bf_worldgen::waterfalls::Waterfall;
use bf_worldgen::HeightMap;

fn view(f: &Waterfall, h: &HeightMap, far: f32) -> (f32, f32, f32, f32, f32) {
    let (t, b) = (f.top(), f.bottom());
    let mid = [
        (t[0] + b[0]) * 0.5,
        (t[1] + b[1]) * 0.5,
        (t[2] + b[2]) * 0.5,
    ];
    let base = (0.7 * f.width_m + 0.5 * f.height_m).clamp(16.0, 160.0) * far;
    // The best eye: one that sees the middle and the lip of the fall over
    // the ground, downstream first.
    let mut best: Option<(f32, f32, f32, f32)> = None;
    for k in 0..16 {
        let turn = ((k + 1) / 2) as f32
            * if k % 2 == 0 { 1.0 } else { -1.0 }
            * std::f32::consts::FRAC_PI_8;
        let (s, c) = turn.sin_cos();
        let (dx, dz) = (f.dir[0] * c - f.dir[1] * s, f.dir[0] * s + f.dir[1] * c);
        for dist in [1.0f32, 0.75, 1.3, 0.55] {
            let d = base * dist;
            let (ex, ez) = (b[0] + dx * d, b[2] + dz * d);
            let g = h.sample_world(ex, ez);
            for above in [2.5f32, 6.0, 12.0, 20.0] {
                let ey = g.max(b[1]) + above;
                let sees = |p: [f32; 3]| {
                    (1..40).all(|i| {
                        let s = i as f32 / 40.0;
                        let (x, y, z) = (
                            ex + (p[0] - ex) * s,
                            ey + (p[1] - ey) * s,
                            ez + (p[2] - ez) * s,
                        );
                        h.sample_world(x, z) < y - 0.3
                    })
                };
                let lip = [t[0], t[1] + 0.5, t[2]];
                let foot = [b[0], b[1] + 0.5, b[2]];
                if sees(mid) && sees(lip) && sees(foot) {
                    let score = -(k as f32) * 0.5 - above * 0.2 - (dist - 1.0).abs() * 3.0;
                    if best.is_none_or(|bb| score > bb.3) {
                        best = Some((ex, ez, ey - g, score));
                    }
                    break;
                }
            }
        }
    }
    let (ex, ez, above) = match best {
        Some((x, z, a, _)) => (x, z, a),
        None => {
            let (ex, ez) = (b[0] + f.dir[0] * base, b[2] + f.dir[1] * base);
            (ex, ez, 20.0)
        }
    };
    let ey = h.sample_world(ex, ez) + above;
    let (lx, ly, lz) = (mid[0] - ex, mid[1] - ey, mid[2] - ez);
    let yaw = (-lx).atan2(-lz).to_degrees();
    let pitch = ly.atan2((lx * lx + lz * lz).sqrt()).to_degrees();
    (ex, ez, yaw, pitch, above)
}

/// The zone of a seed: plain, or the seeded recipe with `BF_SEEDED=1`.
fn game_zone(seed: u32) -> GameZone {
    if std::env::var("BF_SEEDED").is_ok() {
        game_zone_of(&ZoneRecipe::seeded(seed, 0, 0, &Base::default()))
    } else {
        plain_zone(seed)
    }
}

fn main() {
    let p = FallShapeParams::default();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.first().map(|a| a == "--near").unwrap_or(false) {
        let v: Vec<f32> = args[1..5].iter().map(|a| a.parse().unwrap()).collect();
        let g = game_zone(v[0] as u32);
        for f in &g.zone.water.falls {
            let d = f
                .path
                .iter()
                .map(|q| (q[0] - v[1]).hypot(q[2] - v[2]))
                .fold(f32::MAX, f32::min);
            if d < v[3] {
                println!(
                    "fall {} {:.0} m away, h {:.1}, w {:.1}",
                    f.number, d, f.height_m, f.width_m
                );
            }
        }
        for m in g.caves.mouths() {
            let d = (m.pos[0] - v[1]).hypot(m.pos[2] - v[2]);
            if d < v[3] * 2.0 {
                println!(
                    "mouth at ({:.0}, {:.0}, {:.0}) {:.0} m away",
                    m.pos[0], m.pos[1], m.pos[2], d
                );
            }
        }
        return;
    }
    // `--list seed`: each fall of a zone, one line.
    if args.first().map(|a| a == "--list").unwrap_or(false) {
        let g = game_zone(args[1].parse().expect("a seed"));
        for f in &g.zone.water.falls {
            println!(
                "#{} {} body {} h {:.1} len {:.1} w {:.1}->{:.1} at ({:.0},{:.0}) y {:.1}->{:.1} dir {:.1},{:.1} joins {:?} thick {} glow {}",
                f.number, f.feature.name(), f.body, f.height_m, f.length_m, f.widths[0],
                f.widths[f.widths.len() - 1], f.top()[0], f.top()[2], f.top()[1], f.bottom()[1],
                f.dir[0], f.dir[1], f.joins, f.thick, f.glow
            );
            println!("    form {} q {:.2}", f.form.name(), f.unit_flow);
        }
        return;
    }
    // `--fall seed n [far]`: the view of one fall, by its number.
    if args.first().map(|a| a == "--fall").unwrap_or(false) {
        let seed: u32 = args[1].parse().expect("a seed");
        let n: u32 = args[2].parse().expect("a fall number");
        let far: f32 = args.get(3).map(|a| a.parse().unwrap()).unwrap_or(1.0);
        let g = game_zone(seed);
        match g.zone.water.falls.iter().find(|f| f.number == n) {
            Some(f) => {
                let (x, z, yaw, pitch, hgt) = view(f, &g.zone.heights, far);
                println!(
                    "{seed} fall {n} {} h {:.1} len {:.1} w {:.1}->{:.1} glow {} thick {} joins {:?} feature {:?} at {:.0},{:.0} --at {seed},{x:.1},{z:.1},{yaw:.1},{pitch:.1},{hgt:.1}",
                    class_name(f.width_m, &p),
                    f.height_m,
                    f.length_m,
                    f.widths[0],
                    f.widths[f.widths.len() - 1],
                    f.glow,
                    f.thick,
                    f.joins,
                    f.feature,
                    f.top()[0],
                    f.top()[2],
                );
            }
            None => println!("{seed}: no fall {n}"),
        }
        return;
    }
    // `--ground seed x z r`: the ground and water around a place, 2 m apart.
    if args.first().map(|a| a == "--ground").unwrap_or(false) {
        let v: Vec<f32> = args[1..5].iter().map(|a| a.parse().unwrap()).collect();
        let g = game_zone(v[0] as u32);
        let (h, w) = (&g.zone.heights, &g.zone.water);
        let r = v[3] as i32;
        for dz in (-r..=r).step_by(2) {
            let row: Vec<String> = (-r..=r)
                .step_by(2)
                .map(|dx| {
                    let (x, z) = (v[1] + dx as f32, v[2] + dz as f32);
                    let y = h.sample_world(x, z);
                    let lvl = w
                        .nearest_sample(x, z)
                        .and_then(|(sx, sz)| w.level_at_sample(sx, sz));
                    match lvl {
                        Some(l) => format!("{:5.1}~{:<4.1}", y, l - y),
                        None => format!("{y:5.1}     "),
                    }
                })
                .collect();
            println!("{:+4} {}", dz, row.join(" "));
        }
        return;
    }
    // `--lakes seed...`: the lakes and ponds, to see that a change of the
    // falls did not move them (compare two commits with `diff`).
    if args.first().map(|a| a == "--lakes").unwrap_or(false) {
        for a in &args[1..] {
            let w = game_zone(a.parse().expect("a seed")).zone.water;
            for b in w.bodies.iter().filter(|b| b.kind != WaterKind::River) {
                println!(
                    "{a} {:?} level {:.2} spill {:.2} area {:.0} box {:?} {:?} samples {}",
                    b.kind,
                    b.level,
                    b.spill,
                    b.area_m2,
                    b.min,
                    b.max,
                    w.owner
                        .iter()
                        .filter(|&&o| o != 0 && std::ptr::eq(b, &w.bodies[o as usize - 1]))
                        .count()
                );
            }
            let rivers = w
                .bodies
                .iter()
                .filter(|b| b.kind == WaterKind::River)
                .count();
            println!(
                "{a} rivers {rivers} cells {} falls {}",
                w.river_cells.len(),
                w.falls.len()
            );
        }
        return;
    }
    // `--audit seed`: only the waterfall rules of the world audit.
    if args.first().map(|a| a == "--audit").unwrap_or(false) {
        let g = game_zone(args[1].parse().expect("a seed"));
        for (id, f) in bf_worldgen::audit::audit_falls(&g) {
            let p = f.place.as_ref().map_or(String::new(), |p| {
                format!("({:.0}, {:.0}) {}", p.x, p.z, p.note)
            });
            println!(
                "{id:14} seed {:>3} n {:>6} over {:>5} worst {:>7.2} {p}",
                args[1], f.checked, f.over, f.worst
            );
        }
        return;
    }
    // `--profile seed n`: the course of a fall, each metre: the distance,
    // the bed, the water, the ground there and the widths.
    if args.first().map(|a| a == "--profile").unwrap_or(false) {
        let g = game_zone(args[1].parse().expect("a seed"));
        let n: usize = args[2].parse().expect("a fall number");
        let f = g
            .zone
            .water
            .falls
            .iter()
            .find(|f| f.number as usize == n)
            .expect("no such fall");
        let c = &f.course;
        println!(
            "form {} lip {} foot {} shoe {:.1} q {:.2}",
            f.form.name(),
            c.lip,
            c.foot,
            c.horseshoe,
            f.unit_flow
        );
        for (i, p) in c.pts.iter().enumerate().step_by(2) {
            println!(
                "s {:6.1} bed {:7.2} water {:7.2} ground {:7.2} half {:5.1} pool {:4.1} at {:.1},{:.1}{}",
                c.s_of(i), p.bed, p.water, g.zone.heights.sample_world(p.x, p.z), p.half, p.pool, p.x, p.z,
                if c.steep_at(c.s_of(i)) { " steep" } else { "" }
            );
        }
        return;
    }
    if args.first().map(|a| a == "--map").unwrap_or(false) {
        let v: Vec<f32> = args[1..5].iter().map(|a| a.parse().unwrap()).collect();
        map(v[0] as u32, v[1], v[2], v[3], &args[5]);
        return;
    }
    for arg in args {
        let seed: u32 = arg.parse().expect("a seed");
        let g = game_zone(seed);
        let w = &g.zone.water;
        let falls: Vec<&Waterfall> = w.falls.iter().collect();
        let ratio = |f: &Waterfall| f.widths[f.widths.len() - 1] / f.widths[0];
        let mut picks: Vec<(&str, Option<&Waterfall>)> = vec![
            (
                "widest",
                falls
                    .iter()
                    .copied()
                    .filter(|f| f.height_m >= 3.0)
                    .max_by(|a, b| a.width_m.total_cmp(&b.width_m)),
            ),
            (
                "tallwide",
                falls
                    .iter()
                    .copied()
                    .filter(|f| f.width_m >= 30.0)
                    .max_by(|a, b| a.height_m.total_cmp(&b.height_m)),
            ),
            (
                "creek",
                falls
                    .iter()
                    .copied()
                    .filter(|f| f.height_m >= 6.0)
                    .min_by(|a, b| a.width_m.total_cmp(&b.width_m)),
            ),
            (
                "widening",
                falls
                    .iter()
                    .copied()
                    .filter(|f| f.height_m >= 6.0 && ratio(f) >= 1.4)
                    .max_by(|a, b| (a.height_m * ratio(a)).total_cmp(&(b.height_m * ratio(b)))),
            ),
            (
                "narrowing",
                falls
                    .iter()
                    .copied()
                    .filter(|f| f.height_m >= 6.0 && ratio(f) <= 0.75)
                    .max_by(|a, b| (a.height_m / ratio(a)).total_cmp(&(b.height_m / ratio(b)))),
            ),
            (
                "tallest",
                falls
                    .iter()
                    .copied()
                    .max_by(|a, b| a.height_m.total_cmp(&b.height_m)),
            ),
            (
                "glow",
                falls
                    .iter()
                    .copied()
                    .filter(|f| f.glow)
                    .max_by(|a, b| a.height_m.total_cmp(&b.height_m)),
            ),
            (
                "thick",
                falls
                    .iter()
                    .copied()
                    .filter(|f| f.thick)
                    .max_by(|a, b| a.height_m.total_cmp(&b.height_m)),
            ),
            (
                "fork",
                falls
                    .iter()
                    .copied()
                    .filter(|f| f.joins.is_some())
                    .max_by(|a, b| a.height_m.total_cmp(&b.height_m)),
            ),
        ];
        picks.retain(|(_, f)| f.is_some());
        for (name, f) in picks {
            let f = f.unwrap();
            let (x, z, yaw, pitch, hgt) = view(f, &g.zone.heights, 1.0);
            println!(
                "{seed} {name} fall {} {} h {:.1} w {:.1}->{:.1} at {:.0},{:.0} --at {seed},{x:.1},{z:.1},{yaw:.1},{pitch:.1},{hgt:.1}",
                f.number,
                class_name(f.width_m, &p),
                f.height_m,
                f.widths[0],
                f.widths[f.widths.len() - 1],
                f.top()[0],
                f.top()[2],
            );
        }
    }
}

/// `--map seed x z half out.png`: a top view of the ground (grey by
/// height), the water (blue, darker when deep) and the fall paths (red).
#[allow(dead_code)]
pub fn map(seed: u32, cx: f32, cz: f32, half: f32, out: &str) {
    let g = game_zone(seed);
    let (h, w) = (&g.zone.heights, &g.zone.water);
    let zoom = (780.0 / (half * 2.0)).clamp(1.0, 8.0);
    let n = (half * 2.0 * zoom) as u32;
    let size = h.size;
    let mid = size as f32 * 0.5;
    let (mut lo, mut hi) = (f32::MAX, f32::MIN);
    for z in 0..n {
        for x in 0..n {
            let v = h.sample_world(cx - half + x as f32 / zoom, cz - half + z as f32 / zoom);
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let mut img = image::RgbImage::new(n, n);
    for z in 0..n {
        for x in 0..n {
            let (wx, wz) = (cx - half + x as f32 / zoom, cz - half + z as f32 / zoom);
            let v = h.sample_world(wx, wz);
            let s = ((wx / h.spacing + mid).round() as usize).min(size - 1)
                + ((wz / h.spacing + mid).round() as usize).min(size - 1) * size;
            // A light from the upper left, over a slow grey by height.
            let (gx, gz) = (
                h.sample_world(wx + 0.7, wz) - h.sample_world(wx - 0.7, wz),
                h.sample_world(wx, wz + 0.7) - h.sample_world(wx, wz - 0.7),
            );
            let l = (gx + gz + 1.0) / (1.0 + gx * gx + gz * gz).sqrt();
            let grey = (v - lo) / (hi - lo).max(1.0) * 60.0 + 60.0 + 90.0 * l;
            let t = grey.clamp(0.0, 255.0) as u8;
            let mut px = [t, t, t];
            if w.owner[s] != 0 {
                let level = w.at(h, wx, wz).map(|a| a.depth).unwrap_or(0.0);
                let d = (level * 40.0).min(150.0) as u8;
                px = [20, 80u8.saturating_add(100 - d.min(100)), 255 - d];
            }
            img.put_pixel(x, z, image::Rgb(px));
        }
    }
    for f in &w.falls {
        for p in &f.path {
            let (x, z) = ((p[0] - cx + half) * zoom, (p[2] - cz + half) * zoom);
            if x >= 0.0 && z >= 0.0 && (x as u32) < n && (z as u32) < n {
                img.put_pixel(x as u32, z as u32, image::Rgb([255, 0, 0]));
            }
        }
    }
    img.save(out).unwrap();
    println!("map {seed} around ({cx}, {cz}): ground {lo:.0} to {hi:.0} m -> {out}");
}
