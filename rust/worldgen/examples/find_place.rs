//! Finds the seeds whose land is the nearest to a description.
//!
//! `cargo run --release -p bf-worldgen --example find_place -- FROM TO
//! relief=900 wall=170 water=0.03 ...`: the names are in `measure.rs`. A name
//! that is left out does not count. `kind=great-canyon` looks at the seeds of
//! one landform only, `colour=red` wants ground of that colour, and `rock=sandstone,limestone` at some rocks. `all`
//! prints the numbers of each seed. `views` also prints where to stand in the
//! best three for a picture, as `--bf-look-at` of the look tour takes it.

use bf_worldgen::landform::Kind;
use bf_worldgen::measure::{colour_off, Measures, NAMES};
use bf_worldgen::recipe::{Base, ZoneRecipe};
use rayon::prelude::*;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let (Some(from), Some(to)) = (
        args.first().and_then(|a| a.parse::<u32>().ok()),
        args.get(1).and_then(|a| a.parse::<u32>().ok()),
    ) else {
        eprintln!("give: FROM TO name=value ...");
        std::process::exit(2);
    };
    let mut want = [None; 12];
    let (mut kind, mut rocks, mut all, mut views) = (None, Vec::new(), false, false);
    let mut colour = None;
    for a in &args[2..] {
        match a.split_once('=') {
            Some(("kind", v)) => kind = Kind::by_name(v),
            Some(("rock", v)) => rocks = v.split(',').map(str::to_string).collect(),
            Some(("colour", v)) => colour = Some(v.to_string()),
            Some((name, v)) => match NAMES.iter().position(|n| n.0 == name) {
                Some(k) => want[k] = v.parse().ok(),
                None => eprintln!("no number has the name {name}"),
            },
            None if a == "views" => views = true,
            None => all = a == "all",
        }
    }
    // First the bare ground of each seed, which is quick: the water does not
    // count yet. Then the whole zone of the seeds that come nearest.
    let mut dry = want;
    dry[7..].fill(None);
    let mut near: Vec<_> = (from..to)
        .into_par_iter()
        .filter_map(|seed| {
            let r = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
            let (land, geo) = (r.highlands.land?, r.highlands.geology.as_ref()?);
            if kind.is_some_and(|k| k != land.kind)
                || !(rocks.is_empty() || rocks.iter().any(|n| n == geo.rock.name()))
            {
                return None;
            }
            if all {
                return Some((0.0, seed));
            }
            let ground = bf_worldgen::landform::base(&land, &r.highlands, 512, 4.0);
            Some((Measures::of_land(&ground.heights).off(&dry).0, seed))
        })
        .collect();
    near.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    println!("{} seeds looked at", near.len());
    if !all {
        near.truncate(24);
    }
    let mut found: Vec<_> = near
        .into_par_iter()
        .map(|(_, seed)| {
            let r = ZoneRecipe::seeded(seed, 0, 0, &Base::default());
            let (land, rock) = (
                r.highlands.land.map_or(String::new(), |l| l.describe()),
                r.highlands.geology.as_ref().map_or("", |g| g.rock.name()),
            );
            let z = bf_worldgen::highlands::generate(r.zone_seed(), 512, 4.0, &r.highlands);
            let m = Measures::of(&z);
            let (mut off, parts) = m.off(&want);
            if let Some(name) = &colour {
                let seen = z.ground_colours_in(&r.looks.ground);
                off += 0.6 * colour_off(&seen, name).expect("a colour of measure.rs");
            }
            (off, seed, format!("{land} on {rock}"), m, parts)
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    if all {
        found.sort_by_key(|f| f.1);
    }
    let most = if all { found.len() } else { 6 };
    for (off, seed, name, m, parts) in found.iter().take(most) {
        println!("seeded {seed}: off by {off:.2}, {name}");
        let line: Vec<String> = NAMES
            .iter()
            .zip(m.list())
            .zip(parts.iter().zip(&want))
            .map(|((n, v), (p, w))| match w {
                Some(w) => format!("{} {v:.2} (want {w}, off {p:.1})", n.0),
                None => format!("{} {v:.2}", n.0),
            })
            .collect();
        println!("  {}", line.join(", "));
    }
    // The spots need the zone of the game, so only for a few.
    for (_, seed, ..) in found.iter().take(if views { 3 } else { 0 }) {
        let r = ZoneRecipe::seeded(*seed, 0, 0, &Base::default());
        let z = bf_worldgen::highlands::generate(r.zone_seed(), 2048, 1.0, &r.highlands);
        let wet = want[7].map_or(0.08, |w| (w * 0.7).min(0.35));
        for v in bf_worldgen::vista::best(&z, wet, 3) {
            println!(
                "look {seed},{:.0},{:.0},{:.0},{:.0},2 (score {:.2})",
                v.x, v.z, v.yaw, v.pitch, v.score
            );
        }
    }
}
