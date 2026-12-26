//! The recipe audit (S-227; `plan/recipe.md`, "How the world audit checks
//! a recipe"): rules on the numbers that a seed chooses, before and after
//! a zone is made from them.
//!
//! - **Level 1** ([`check_recipes`]) makes many recipes and no zone. Each
//!   knob is inside its range, each rule between values ([`VALUE_RULES`])
//!   holds, the heroes come as often as the table says, and the plain
//!   recipe is the base.
//! - **Level 2** is the zone audit on seeded zones
//!   ([`super::audit_seeded`]).
//! - **Level 3** ([`corner_recipes`]) sets one knob to one end of its
//!   range and leaves all other values plain. The zone audit then finds a
//!   range that is too wide.
//!
//! Run: `cargo run --release -p bf-worldgen --example recipe_audit`.
//!
//! Traits and promises (S-226) and cost numbers (S-228) are not built, so
//! the audit does not check them.

use super::{SeedAudit, RULES};
use crate::recipe::{
    all_knobs, value, Base, Dial, Dials, Draw, Knob, Mode, WildClass, ZoneRecipe, DIAL_COUNT,
    DIAL_TABLE,
};
use crate::{caves, highlands, looks, obstacles, scatter, smoke, water};
use std::fmt::Write as _;
use std::time::Instant;

/// Reads the value of a knob from a recipe.
type Get = fn(&ZoneRecipe) -> f32;
/// Writes the value of a knob into a recipe.
type Set = fn(&mut ZoneRecipe, f32);

/// The place of a knob in the recipe.
#[derive(Clone, Copy)]
pub struct Field {
    pub get: Get,
    pub set: Set,
}

/// A knob and its place in the recipe. `None`: the recipe does not keep
/// the value (for example the warmth, which goes into each colour).
#[derive(Clone, Copy)]
pub struct Port {
    pub knob: Knob,
    pub field: Option<Field>,
}

macro_rules! field {
    ($($path:tt)+) => {
        Some(Field {
            get: |r| r.$($path)+,
            set: |r, v| r.$($path)+ = v,
        })
    };
}

/// The place of each knob. A new knob needs a line here: the test
/// `each_knob_has_a_place` fails without it.
fn field_of(name: &str) -> Option<Option<Field>> {
    Some(match name {
        "terrain.relief_m" => field!(highlands.relief_m),
        "terrain.ridge_sharpness" => field!(highlands.ridge_sharpness),
        "terrain.ridge_rounding" => field!(highlands.ridge_rounding),
        "terrain.erosion_strength" => field!(highlands.erosion.strength),
        "terrain.detail_height_m" => field!(highlands.detail_height_m),
        "terrain.river_min_area_m2" => field!(highlands.river_min_area_m2),
        "terrain.shallow_basin_m" => field!(highlands.shallow_basin_m),
        "terrain.crag_share" => field!(highlands.crags.share),
        "water.full_lake_chance" => field!(highlands.water.full_lake_chance),
        "water.lake_part_min" => field!(highlands.water.lake_part_min),
        "water.pond_part" => field!(highlands.water.pond_part),
        "water.wet_min_area_m2" => field!(highlands.water.wet_min_area_m2),
        "scatter.rock_chance" => field!(scatter.rock.chance),
        "scatter.shrub_chance" => field!(scatter.shrub.chance),
        "scatter.rock_size_max_m" => field!(scatter.rock.size_max_m),
        "looks.fog_scale" => field!(looks.fog_scale),
        "looks.sun_shift_deg" => field!(looks.sun_shift_deg),
        // These two go into each colour of the palette.
        "looks.warmth" | "looks.brightness" => None,
        _ => return None,
    })
}

/// All knobs of the game with their places.
pub fn ports() -> Vec<Port> {
    all_knobs()
        .into_iter()
        .map(|k| Port {
            knob: *k,
            field: field_of(k.name).flatten(),
        })
        .collect()
}

/// Runs the `fix` of each system, in the order of `ZoneRecipe::seeded`.
fn fix_all(r: &mut ZoneRecipe) {
    highlands::fix(&mut r.highlands);
    water::fix(&mut r.highlands.water);
    caves::fix(&mut r.caves);
    obstacles::fix(&mut r.obstacles);
    scatter::fix(&mut r.scatter);
    smoke::fix(&mut r.smoke);
    looks::fix(&mut r.looks);
}

/// A rule between the values of a recipe: its text, and the check.
pub type ValueRule = (&'static str, fn(&ZoneRecipe) -> bool);

/// The rules that each recipe must hold after `fix`.
pub const VALUE_RULES: &[ValueRule] = &[
    ("the smallest rock is not over the largest", |r| {
        r.scatter.rock.size_min_m > 0.0 && r.scatter.rock.size_min_m <= r.scatter.rock.size_max_m
    }),
    ("the smallest shrub is not over the largest", |r| {
        r.scatter.shrub.size_min_m > 0.0 && r.scatter.shrub.size_min_m <= r.scatter.shrub.size_max_m
    }),
    ("a rock is not wider than its scatter cell", |r| {
        r.scatter.rock.size_max_m <= r.scatter.rock.cell_m
    }),
    ("each chance of the scatter is from 0 to 1", |r| {
        [
            r.scatter.rock.chance,
            r.scatter.pebble.chance,
            r.scatter.shrub.chance,
        ]
        .iter()
        .all(|c| (0.0..=1.0).contains(c))
    }),
    ("each part and chance of the water is from 0 to 1", |r| {
        let w = &r.highlands.water;
        [
            w.lake_part_min,
            w.full_lake_chance,
            w.pond_part,
            w.river_part_min,
            w.river_part_max,
        ]
        .iter()
        .all(|c| (0.0..=1.0).contains(c))
    }),
    ("a river has its least and its most in order", |r| {
        let (h, w) = (&r.highlands, &r.highlands.water);
        w.river_part_min <= w.river_part_max
            && w.flow_min_mps <= w.flow_max_mps
            && h.river_min_width_m <= h.river_max_width_m
    }),
    ("the relief is over 0", |r| r.highlands.relief_m > 0.0),
    ("the sun is not low in thick smog", |r| {
        r.looks.fog_scale <= 1.4 || r.looks.sun_shift_deg >= -10.0
    }),
    ("thin smog has no hero of cover (`DIAL_TABLE.rules`)", |r| {
        DIAL_TABLE
            .rules
            .iter()
            .all(|u| r.dials.get(u.low) >= u.low_below || r.dials.get(u.high) <= u.high_above)
    }),
];

/// What level 1 saw of one knob.
#[derive(Clone, Debug)]
pub struct KnobSpread {
    pub name: &'static str,
    pub dial: Dial,
    pub lo: f32,
    pub hi: f32,
    pub base: f32,
    pub min: f32,
    pub max: f32,
    /// The zones in each fifth of the range.
    pub fifths: [u32; 5],
}

/// The result of level 1.
#[derive(Clone, Debug)]
pub struct RecipeAudit {
    pub recipes: u32,
    pub seconds: f32,
    /// The zones in each fifth of the range of each dial (-1 to 1, and
    /// 0 to 1 for `strange`).
    pub dial_fifths: [[u32; 5]; DIAL_COUNT],
    /// How often each dial is a hero, and how often on the plus side.
    pub heroes: [u32; DIAL_COUNT],
    pub plus: [u32; DIAL_COUNT],
    pub two_heroes: u32,
    /// Calm, ordinary, wild, extraordinary.
    pub classes: [u32; 4],
    pub knobs: Vec<KnobSpread>,
    /// Each kind of fault: its text, the count, and the first seed.
    pub faults: Vec<(String, u32, u32)>,
}

impl RecipeAudit {
    fn fault(&mut self, seed: u32, text: String) {
        match self.faults.iter_mut().find(|f| f.0 == text) {
            Some(f) => f.1 += 1,
            None => self.faults.push((text, 1, seed)),
        }
    }
}

fn fifth(t: f32) -> usize {
    ((t * 5.0) as usize).min(4)
}

/// The base value of a knob. A value that the recipe does not keep has
/// the middle that `looks::seeded` gives it: 0 warmth, 1 times brightness.
fn base_of(port: &Port, plain: &ZoneRecipe) -> f32 {
    match (port.field, port.knob.name) {
        (Some(f), _) => (f.get)(plain),
        (None, "looks.brightness") => 1.0,
        (None, _) => 0.0,
    }
}

/// Level 1: makes the recipes of the seeds 0 to `count - 1` and checks
/// them. It makes no zone.
pub fn check_recipes(count: u32, ports: &[Port], base: &Base) -> RecipeAudit {
    let t = Instant::now();
    let plain = ZoneRecipe::plain(1, base);
    let mut a = RecipeAudit {
        recipes: count,
        seconds: 0.0,
        dial_fifths: [[0; 5]; DIAL_COUNT],
        heroes: [0; DIAL_COUNT],
        plus: [0; DIAL_COUNT],
        two_heroes: 0,
        classes: [0; 4],
        knobs: ports
            .iter()
            .map(|p| KnobSpread {
                name: p.knob.name,
                dial: p.knob.dial,
                lo: p.knob.lo,
                hi: p.knob.hi,
                base: base_of(p, &plain),
                min: f32::INFINITY,
                max: f32::NEG_INFINITY,
                fifths: [0; 5],
            })
            .collect(),
        faults: Vec::new(),
    };
    check_plain(&plain, base, &mut a);
    for i in 0..ports.len() {
        let k = &a.knobs[i];
        if !(k.lo..=k.hi).contains(&k.base) {
            let text = format!(
                "`{}`: the base {} is not in the range {} to {}",
                k.name, k.base, k.lo, k.hi
            );
            a.fault(0, text);
        }
    }

    let mut first_heroes = [0u32; DIAL_COUNT];
    for seed in 0..count {
        let r = ZoneRecipe::seeded(seed, 0, 0, base);
        count_dials(&r.dials, &mut a, &mut first_heroes);

        // The values as the table of the audit says them. They must be
        // the values that the system wrote into the recipe.
        let draw = Draw::new(r.zone_seed(), r.attempt);
        let mut want = r.clone();
        for (p, base) in ports.iter().zip(a.knobs.iter().map(|k| k.base)) {
            if let Some(f) = p.field {
                (f.set)(&mut want, value(&p.knob, base, &r.dials, &draw));
            }
        }
        fix_all(&mut want);
        for (i, p) in ports.iter().enumerate() {
            let v = match p.field {
                Some(f) => {
                    let v = (f.get)(&want);
                    if v != (f.get)(&r) {
                        a.fault(
                            seed,
                            format!("`{}`: the recipe does not use the knob", p.knob.name),
                        );
                    }
                    v
                }
                None => value(&p.knob, a.knobs[i].base, &r.dials, &draw),
            };
            let k = &mut a.knobs[i];
            k.min = k.min.min(v);
            k.max = k.max.max(v);
            // `value` can be over an end by the rounding of its last bit.
            let slack = 1e-6 * k.lo.abs().max(k.hi.abs());
            if (k.lo - slack..=k.hi + slack).contains(&v) {
                let span = (k.hi - k.lo).max(f32::MIN_POSITIVE);
                k.fifths[fifth((v - k.lo) / span)] += 1;
            } else {
                let text = format!("`{}`: a value is not in the range", k.name);
                a.fault(seed, text);
            }
        }
        for (text, holds) in VALUE_RULES {
            if !holds(&want) {
                a.fault(seed, format!("rule: {text}"));
            }
        }
    }
    check_heroes(count, &first_heroes, &mut a);
    a.seconds = t.elapsed().as_secs_f32();
    a
}

/// The plain recipe is the base, and `fix` does not change it.
fn check_plain(plain: &ZoneRecipe, base: &Base, a: &mut RecipeAudit) {
    let mut fixed = plain.clone();
    fix_all(&mut fixed);
    if fixed != *plain {
        a.fault(0, "`fix` changes the plain recipe".into());
    }
    let same = plain.mode == Mode::Plain
        && plain.dials == Dials::plain()
        && plain.highlands == base.highlands
        && plain.caves == base.caves
        && plain.obstacles == base.obstacles
        && plain.scatter == base.scatter
        && plain.smoke == base.smoke
        && plain.looks == base.looks;
    if !same {
        a.fault(0, "the plain recipe is not the base".into());
    }
}

fn count_dials(d: &Dials, a: &mut RecipeAudit, first_heroes: &mut [u32; DIAL_COUNT]) {
    for dial in Dial::ALL {
        let v = d.get(dial);
        let t = if dial == Dial::Strange {
            v
        } else {
            (v + 1.0) / 2.0
        };
        a.dial_fifths[dial.index()][fifth(t.clamp(0.0, 1.0))] += 1;
        if d.is_hero(dial) {
            a.heroes[dial.index()] += 1;
            a.plus[dial.index()] += u32::from(v > 0.0);
        }
    }
    if let Some(h) = d.heroes[0] {
        first_heroes[h.index()] += 1;
    }
    a.two_heroes += u32::from(d.heroes[1].is_some());
    a.classes[match d.wild_class() {
        WildClass::Calm => 0,
        WildClass::Ordinary => 1,
        WildClass::Wild => 2,
        WildClass::Extraordinary => 3,
    }] += 1;
}

/// The heroes and their sides come as often as [`DIAL_TABLE`] says. The
/// tolerance is 4 times the noise of a count, so a good table passes.
fn check_heroes(count: u32, first: &[u32; DIAL_COUNT], a: &mut RecipeAudit) {
    let total: f32 = DIAL_TABLE.rows.iter().map(|r| r.hero_weight).sum();
    let far = |got: u32, of: u32, want: f32| {
        let n = of.max(1) as f32;
        let noise = (want * (1.0 - want) / n).sqrt();
        (got as f32 / n - want).abs() > 4.0 * noise + 1e-6
    };
    for row in &DIAL_TABLE.rows {
        let i = row.dial.index();
        if far(first[i], count, row.hero_weight / total) {
            a.fault(
                0,
                format!(
                    "hero `{}`: its count does not agree with its weight",
                    row.dial.name()
                ),
            );
        }
        if a.heroes[i] > 0 && far(a.plus[i], a.heroes[i], row.plus_chance) {
            a.fault(
                0,
                format!(
                    "hero `{}`: its plus side does not agree with the table",
                    row.dial.name()
                ),
            );
        }
    }
}

/// One recipe of level 3: one knob at one end, all else plain.
#[derive(Clone, Debug)]
pub struct Corner {
    /// For example `terrain.relief_m = 300 (lo)`.
    pub name: String,
    pub recipe: ZoneRecipe,
    /// The value rules that the corner breaks.
    pub broken: Vec<&'static str>,
}

/// Level 3: the corner recipes of the knobs that change the shape of the
/// zone (the looks do not). Two parts are not plain, because each seeded
/// zone has them: the fine search for the start point and the check that
/// a prop fits the ground.
pub fn corner_recipes(seed: u32, ports: &[Port], base: &Base) -> Vec<Corner> {
    let mut out = Vec::new();
    for p in ports.iter().filter(|p| !p.knob.name.starts_with("looks.")) {
        let Some(f) = p.field else {
            continue;
        };
        for (end, v) in [("lo", p.knob.lo), ("hi", p.knob.hi)] {
            let mut r = ZoneRecipe::plain(seed, base);
            r.highlands.fine_start = true;
            r.scatter.drop_bad_fit = true;
            (f.set)(&mut r, v);
            fix_all(&mut r);
            out.push(Corner {
                name: format!("{} = {v} ({end})", p.knob.name),
                broken: VALUE_RULES
                    .iter()
                    .filter(|(_, holds)| !holds(&r))
                    .map(|(text, _)| *text)
                    .collect(),
                recipe: r,
            });
        }
    }
    out
}

/// The part `part` (0 to `parts - 1`) of a list, so that a nightly job
/// can do another part each night. All parts together are the full list.
pub fn part_of<T>(list: Vec<T>, part: usize, parts: usize) -> Vec<T> {
    let parts = parts.max(1);
    list.into_iter()
        .enumerate()
        .filter(|(i, _)| i % parts == part % parts)
        .map(|(_, x)| x)
        .collect()
}

/// The gates of the zones with a landform (`landform/mod.rs`): the rule, the
/// count and the worst. These rules count samples on steep banks, and a drowned
/// maze has walls along kilometres of shore. The other gates came from the old
/// ranges with their gentle shores. The numbers are the worst of 20 seeds
/// (2026-12-26) and a little more. A change must not make them larger.
const LAND_GATES: [(&str, u64, f32); 13] = [
    ("cave_rim_step", 6, 0.2),
    // The slit of a salt canyon is a trench by nature.
    ("mouth_open_top", 8, 5.0),
    ("bank_ribs", 14_500, 57.4),
    ("rim_crest", 2600, 28.3),
    ("water_shore_jag", 350, 3.4),
    ("lake_floor_wall", 30, 62.5),
    ("lake_mouth_dry", 110, 0.4),
    ("water_query", 2, 0.08),
    ("water_colour_edge", 75, 0.26),
    ("water_end_in_air", 5, 0.7),
    ("ground_spike", 1500, 59.0),
    ("mouth_ring_gap", 260, 50.0),
    ("rock_foot_light", 6, 60.0),
];

/// The rules that a zone breaks, with the gates of the 50 seeds. The seeds
/// 1, 7 and 42 have tighter gates of their own (`BASELINE_SEEDS`), but
/// those are the numbers of their plain zones. A seeded zone of the same
/// seed is another zone.
pub fn wide_gate_faults(a: &SeedAudit) -> Vec<String> {
    RULES
        .iter()
        .zip(&a.findings)
        .filter(|(r, f)| {
            let own = LAND_GATES.iter().find(|g| g.0 == r.id);
            let (count, worst) = own.map_or((r.gate_count, r.gate_worst), |g| (g.1, g.2));
            // A planet has five times the mouths of a plain zone, and many are
            // in the steep walls of fins and mazes: the gates for their
            // outlines count for each point of them.
            let more = match r.id {
                "mouth_outline_jag" => f.checked / 20,
                "mouth_ring_gap" => f.checked / 8,
                _ => 0,
            };
            f.over > count.max(more) || (f.over > 0 && f.worst > worst)
        })
        .map(|(r, f)| {
            let place = f.place.as_ref();
            format!(
                "seed {}: {} has {} over the limit {} (gate {}), worst {:.3} {} (gate {}) at {}",
                a.seed,
                r.id,
                f.over,
                r.limit,
                r.gate_count,
                f.worst,
                r.unit,
                r.gate_worst,
                place.map_or(String::new(), |p| format!(
                    "({:.0}, {:.0}) {}",
                    p.x, p.z, p.note
                )),
            )
        })
        .collect()
}

/// The audit of the zone of one corner.
#[derive(Clone, Debug)]
pub struct CornerAudit {
    pub name: String,
    pub zone_s: f32,
    pub faults: Vec<String>,
}

/// Makes the zone of a corner and runs the shape rules on it.
pub fn audit_corner(c: &Corner) -> CornerAudit {
    let t = Instant::now();
    let g = crate::fingerprint::game_zone_of(&c.recipe);
    let zone_s = t.elapsed().as_secs_f32();
    let a = super::audit_zone(c.recipe.world_seed, &g, zone_s);
    let mut faults: Vec<String> = c.broken.iter().map(|t| format!("rule: {t}")).collect();
    faults.extend(wide_gate_faults(&a));
    CornerAudit {
        name: c.name.clone(),
        zone_s,
        faults,
    }
}

/// The "Recipes" section of `audit.md`.
pub fn recipe_report(a: &RecipeAudit, corners: &[CornerAudit], all_corners: usize) -> String {
    let mut out = String::from("## Recipes\n\n");
    let share = |n: u32, of: u32| format!("{:.0}%", 100.0 * n as f32 / of.max(1) as f32);
    let _ = writeln!(
        out,
        "{} seeded recipes in {:.2} s (level 1, no zone). Wildness: calm {}, ordinary {}, \
         wild {}, extraordinary {}. Zones with two heroes: {}.\n",
        a.recipes,
        a.seconds,
        share(a.classes[0], a.recipes),
        share(a.classes[1], a.recipes),
        share(a.classes[2], a.recipes),
        share(a.classes[3], a.recipes),
        share(a.two_heroes, a.recipes),
    );
    if a.faults.is_empty() {
        out.push_str("Level 1: **pass**.\n\n");
    } else {
        out.push_str("Level 1: **FAIL**\n\n");
        for (text, n, seed) in &a.faults {
            let _ = writeln!(out, "- {text} ({n} times, first at seed {seed})");
        }
        out.push('\n');
    }
    out.push_str(
        "### The dials: the zones in each fifth of the range\n\n\
         | Dial | Fifth 1 (low) | 2 | 3 (middle) | 4 | 5 (high) | Hero | Hero on the plus side |\n\
         |---|---|---|---|---|---|---|---|\n",
    );
    for dial in Dial::ALL {
        let i = dial.index();
        let f = a.dial_fifths[i].map(|n| share(n, a.recipes));
        let _ = writeln!(
            out,
            "| `{}` | {} | {} | {} |",
            dial.name(),
            f.join(" | "),
            share(a.heroes[i], a.recipes),
            if a.heroes[i] > 0 {
                share(a.plus[i], a.heroes[i])
            } else {
                "–".into()
            }
        );
    }
    out.push_str(
        "\n### The knobs: the values that the seeds reach\n\n\
         | Knob | Dial | Range | Base | Reached | Zones in each fifth of the range |\n\
         |---|---|---|---|---|---|\n",
    );
    for k in &a.knobs {
        let _ = writeln!(
            out,
            "| `{}` | {} | {} to {} | {} | {:.3} to {:.3} | {} |",
            k.name,
            k.dial.name(),
            k.lo,
            k.hi,
            k.base,
            k.min,
            k.max,
            k.fifths.map(|n| share(n, a.recipes)).join(", "),
        );
    }
    if !corners.is_empty() {
        let bad = corners.iter().filter(|c| !c.faults.is_empty()).count();
        let _ = writeln!(
            out,
            "\n### The corners: one knob at an end, all else plain\n\n\
             {} of the {all_corners} corners. {bad} have a fault.\n\n\
             | Corner | Zone s | Faults |\n|---|---|---|",
            corners.len(),
        );
        for c in corners {
            let _ = writeln!(
                out,
                "| `{}` | {:.1} | {} |",
                c.name,
                c.zone_s,
                if c.faults.is_empty() {
                    "none".into()
                } else {
                    c.faults.join("; ").replace('|', "/")
                }
            );
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn find<'a>(ports: &'a mut [Port], name: &str) -> &'a mut Port {
        ports.iter_mut().find(|p| p.knob.name == name).expect(name)
    }

    #[test]
    fn each_knob_has_a_place() {
        for k in all_knobs() {
            assert!(
                field_of(k.name).is_some(),
                "{}: add its place to `field_of`",
                k.name
            );
        }
    }

    #[test]
    fn ten_thousand_recipes_pass() {
        let a = check_recipes(10_000, &ports(), &Base::default());
        assert!(a.faults.is_empty(), "{:#?}", a.faults);
        assert_eq!(a.classes.iter().sum::<u32>(), 10_000);
        for (dial, f) in Dial::ALL.iter().zip(&a.dial_fifths) {
            assert_eq!(f.iter().sum::<u32>(), 10_000, "{dial:?}");
        }
        for k in &a.knobs {
            assert_eq!(k.fifths.iter().sum::<u32>(), 10_000, "{}", k.name);
        }
        let text = recipe_report(&a, &[], 0);
        assert!(text.contains("Level 1: **pass**"));
        assert!(text.contains("| `wet` |") && text.contains("| `water.pond_part` |"));
    }

    #[test]
    fn a_range_that_breaks_a_rule_fails() {
        // Rocks of 0.1 m at most, with a smallest rock of 0.18 m.
        let mut p = ports();
        find(&mut p, "scatter.rock_size_max_m").knob.lo = 0.1;
        let a = check_recipes(2_000, &p, &Base::default());
        // The seeds do not reach the end, but the corner does.
        let corners = corner_recipes(3, &p, &Base::default());
        let corner = corners
            .iter()
            .find(|c| c.name.starts_with("scatter.rock_size_max_m = 0.1 "))
            .expect("the corner");
        assert_eq!(corner.broken, ["the smallest rock is not over the largest"]);
        assert!(
            a.faults
                .iter()
                .any(|f| f.0.contains("does not use the knob")),
            "{:?}",
            a.faults
        );

        // A chance over 1: level 1 finds it on many seeds.
        let mut p = ports();
        let k = &mut find(&mut p, "scatter.rock_chance").knob;
        (k.lo, k.hi) = (0.3, 6.0);
        let a = check_recipes(2_000, &p, &Base::default());
        let f = a
            .faults
            .iter()
            .find(|f| f.0.contains("each chance of the scatter"))
            .expect("the rule fails");
        assert!(f.1 > 100, "{f:?}");
        assert!(recipe_report(&a, &[], 0).contains("Level 1: **FAIL**"));
    }

    #[test]
    fn a_base_that_is_not_in_the_range_is_a_fault() {
        let mut p = ports();
        find(&mut p, "terrain.relief_m").knob.hi = 310.0;
        let a = check_recipes(10, &p, &Base::default());
        assert!(
            a.faults[0].0.starts_with("`terrain.relief_m`: the base"),
            "{:?}",
            a.faults
        );
    }

    #[test]
    fn the_corners_hold_the_value_rules() {
        let base = Base::default();
        let corners = corner_recipes(3, &ports(), &base);
        let shape = ports()
            .iter()
            .filter(|p| !p.knob.name.starts_with("looks."))
            .count();
        assert_eq!(corners.len(), 2 * shape);
        for c in &corners {
            assert!(c.broken.is_empty(), "{}: {:?}", c.name, c.broken);
        }
        // Each corner changes its own value, and only that.
        let mut plain = ZoneRecipe::plain(3, &base);
        plain.highlands.fine_start = true;
        plain.scatter.drop_bad_fit = true;
        for (c, p) in corners.chunks(2).zip(ports()) {
            let f = p.field.expect("a shape knob has a place");
            for (corner, end) in c.iter().zip([p.knob.lo, p.knob.hi]) {
                assert_eq!((f.get)(&corner.recipe), end, "{}", corner.name);
                let mut back = corner.recipe.clone();
                (f.set)(&mut back, (f.get)(&plain));
                assert_eq!(back, plain, "{}", corner.name);
            }
        }
    }

    /// Level 2 on the seeds 1, 7 and 42: the seeded zones hold the shape
    /// rules. 50 seeds run each night.
    #[test]
    fn the_seeded_zones_of_seeds_1_7_42_are_inside_the_gates() {
        let audits: Vec<_> = super::super::BASELINE_SEEDS
            .iter()
            .map(|&s| super::super::audit_seeded(s))
            .collect();
        let faults: Vec<String> = audits.iter().flat_map(wide_gate_faults).collect();
        assert!(faults.is_empty(), "{}", faults.join("\n"));
    }

    #[test]
    fn a_zone_over_a_wide_gate_is_a_fault() {
        let i = RULES.iter().position(|r| r.id == "start_wet").unwrap();
        let mut a = SeedAudit {
            seed: 1,
            findings: vec![crate::audit::Finding::default(); RULES.len()],
            reach: Vec::new(),
            zone_s: 0.0,
            audit_s: 0.0,
            facts: Vec::new(),
        };
        assert!(wide_gate_faults(&a).is_empty());
        a.findings[i].over = RULES[i].gate_count + 1;
        a.findings[i].worst = 0.4;
        let faults = wide_gate_faults(&a);
        assert_eq!(faults.len(), 1);
        assert!(faults[0].starts_with("seed 1: start_wet"), "{faults:?}");
    }

    #[test]
    fn the_parts_of_the_nights_are_the_full_list() {
        let mut all: Vec<u32> = (0..3)
            .flat_map(|n| part_of((0..28).collect(), n, 3))
            .collect();
        all.sort_unstable();
        assert_eq!(all, (0..28).collect::<Vec<_>>());
        assert_eq!(part_of(vec![1, 2, 3], 7, 1), [1, 2, 3]);
    }
}
