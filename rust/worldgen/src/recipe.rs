//! The recipe: how a seed chooses the character of a zone
//! (`plan/recipe.md`, S-210 and S-218).
//!
//! A recipe is the list of all values that a seed chooses for one zone.
//! The seed sets a few **dials** (wet, rugged, ...). One or two dials are
//! **heroes** and go far from the middle. Each system has **knobs**:
//! values with a hard range that a dial moves. `plain` gives the base
//! structs, so the zone is the same as the game makes today. `seeded`
//! gives the base moved by the dials.
//!
//! This module does not use Godot. It uses no `sin`, `cos` or `powf`.
//! The same seed gives the same recipe on all computers.
//!
//! S-218 builds the core. All knob tables are empty, so a seeded recipe
//! is the same as the plain one. The rows S-220 to S-225 fill the tables.

use crate::caves::{self, CaveParams};
use crate::highlands::{self, HighlandsParams};
use crate::looks::{self, LookParams};
use crate::mineral_water::mineral_water;
use crate::noise::{hash01, hash2};
use crate::obstacles::{self, ObstacleParams};
use crate::scatter::{self, ScatterParams};
use crate::smoke::{self, SmokeParams};
use crate::water;

/// The version of the recipe maths. Add 1 when a seeded zone of an old
/// build would be different in the new build. Store it in each playtest.
pub const RECIPE_VERSION: u32 = 1;

/// Salt of the zone numbers.
const ZONE_SALT: u32 = 0x20E5_EED5;
/// Salt of the named draws.
const DRAW_SALT: u32 = 0x5EC1_9E00;
/// Mixes the attempt number into the seed.
const ATTEMPT_MUL: u32 = 0x9E37_79B9;

// ---------------------------------------------------------------------
// Seeds and draws
// ---------------------------------------------------------------------

/// FNV-1a, 32 bits. We write it here because the hasher of the standard
/// library is not the same on each run.
pub fn fnv1a(text: &str) -> u32 {
    let mut h: u32 = 0x811C_9DC5;
    for b in text.bytes() {
        h ^= u32::from(b);
        h = h.wrapping_mul(0x0100_0193);
    }
    h
}

/// The seed of one zone. Zone 0 keeps the world seed, so the test worlds
/// do not change.
pub fn zone_seed(world_seed: u32, zone: u32) -> u32 {
    if zone == 0 {
        world_seed
    } else {
        hash2(zone as i32, ZONE_SALT as i32, world_seed)
    }
}

/// Seeded numbers that a caller reads by name. A name always gives the
/// same number. A new name never changes the number of an old name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Draw {
    seed: u32,
}

impl Draw {
    /// The draws of one zone. A new `attempt` gives other numbers for all
    /// names. Attempt 0 uses the zone seed as it is.
    pub fn new(zone_seed: u32, attempt: u32) -> Self {
        Self {
            seed: zone_seed ^ attempt.wrapping_mul(ATTEMPT_MUL),
        }
    }

    /// A number from 0 to 1 for a name, for example `"water.pond_part"`.
    pub fn unit(&self, name: &str) -> f32 {
        hash01(fnv1a(name) as i32, 0, self.seed ^ DRAW_SALT)
    }

    /// A number from -1 to 1. Most results are near 0.
    pub fn signed(&self, name: &str) -> f32 {
        let v = 2.0 * self.unit(name) - 1.0;
        v * v.abs()
    }

    /// The index of one entry of a weight list. A weight of 0 or less
    /// never wins. If no weight is above 0, the result is 0.
    pub fn pick(&self, name: &str, weights: &[f32]) -> usize {
        let total: f32 = weights.iter().map(|w| w.max(0.0)).sum();
        if total <= 0.0 {
            return 0;
        }
        let target = self.unit(name) * total;
        let mut sum = 0.0;
        let mut last = 0;
        for (i, w) in weights.iter().enumerate() {
            if *w > 0.0 {
                sum += w;
                last = i;
                if target < sum {
                    return i;
                }
            }
        }
        last
    }
}

// ---------------------------------------------------------------------
// Dials
// ---------------------------------------------------------------------

/// One property of the full zone that a player can feel.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dial {
    /// Low round hills (-1) to high sharp ranges (+1).
    Rugged,
    /// Almost dry (-1) to lake land (+1).
    Wet,
    /// One small cave system (-1) to many, with giant chambers (+1).
    Hollow,
    /// Few easy obstacles (-1) to many hard ones (+1).
    Danger,
    /// Bare ground (-1) to many rocks and shrubs (+1).
    Cover,
    /// Thin pale air (-1) to thick dark air (+1).
    Smog,
    /// Natural (0) to strange colours, looks and shapes (+1).
    Strange,
}

/// The number of dials.
pub const DIAL_COUNT: usize = 7;

impl Dial {
    /// All dials, in the order of `Dials::values` and `DIAL_TABLE`.
    pub const ALL: [Dial; DIAL_COUNT] = [
        Dial::Rugged,
        Dial::Wet,
        Dial::Hollow,
        Dial::Danger,
        Dial::Cover,
        Dial::Smog,
        Dial::Strange,
    ];

    /// The place of the dial in the lists.
    pub fn index(self) -> usize {
        self as usize
    }

    /// The name, for the draws and for the report.
    pub fn name(self) -> &'static str {
        match self {
            Dial::Rugged => "rugged",
            Dial::Wet => "wet",
            Dial::Hollow => "hollow",
            Dial::Danger => "danger",
            Dial::Cover => "cover",
            Dial::Smog => "smog",
            Dial::Strange => "strange",
        }
    }
}

/// The numbers of one dial in `DIAL_TABLE`.
#[derive(Clone, Copy, Debug)]
pub struct DialRow {
    pub dial: Dial,
    /// The weight of the dial when the seed picks a hero. 0 means that
    /// the dial is never a hero.
    pub hero_weight: f32,
    /// The chance that a hero goes to the plus side (0 to 1).
    pub plus_chance: f32,
}

/// A rule between two dials. If `low` is below `low_below` and `high` is
/// above `high_above`, then `high` goes down to `high_above`.
#[derive(Clone, Copy, Debug)]
pub struct DialRule {
    pub low: Dial,
    pub low_below: f32,
    pub high: Dial,
    pub high_above: f32,
}

/// All numbers of the way that a seed sets the dials. These are data, so
/// a session can change them from Mikey's notes.
#[derive(Clone, Copy, Debug)]
pub struct DialTable {
    /// The chance that a zone has one hero (else it has two).
    pub one_hero_chance: f32,
    /// The wildness of a zone is `unit ^ wild_power` (0 to 1). A power
    /// above 1 makes most zones calm or ordinary and a few extraordinary.
    pub wild_power: f32,
    /// In the wildest zone, a hero has a size from `hero_size_min` to
    /// `hero_size_max`.
    pub hero_size_min: f32,
    pub hero_size_max: f32,
    /// In the calmest zone, a hero has a size from `calm_hero_size` to
    /// `calm_hero_size + calm_hero_span`. The wildness moves the range
    /// between the two.
    pub calm_hero_size: f32,
    pub calm_hero_span: f32,
    /// A dial that is not a hero gets `scale * signed(name)`. The scale
    /// goes from `calm_other_scale` (wildness 0) to `other_scale` (1).
    pub other_scale: f32,
    pub calm_other_scale: f32,
    /// The chance of a second hero is `two_hero_calm` at wildness 0 and
    /// `two_hero_wild` at wildness 1.
    pub two_hero_calm: f32,
    pub two_hero_wild: f32,
    /// `strange` of zone n is `n * strange_per_zone`, up to 1.
    pub strange_per_zone: f32,
    /// A zone with a wildness above `wild_strange_at` gets some
    /// `strange` in zone 0 too: 0 at that wildness, `wild_strange_max`
    /// at wildness 1.
    pub wild_strange_at: f32,
    pub wild_strange_max: f32,
    pub rows: [DialRow; DIAL_COUNT],
    /// Pairs of dials that are bad together, and the repair. Keep short.
    pub rules: [DialRule; 1],
}

/// The table of the dials (`recipe.md`, "Dials"; the wildness:
/// `plan/variety.md`). The weights and the plus chances are a first
/// guess [unverified]; `game/assumed.md` lists them.
pub const DIAL_TABLE: DialTable = DialTable {
    one_hero_chance: 0.7,
    wild_power: 2.2,
    hero_size_min: 0.6,
    hero_size_max: 1.0,
    calm_hero_size: 0.15,
    calm_hero_span: 0.2,
    other_scale: 0.25,
    calm_other_scale: 0.1,
    two_hero_calm: 0.1,
    two_hero_wild: 0.6,
    strange_per_zone: 0.25,
    wild_strange_at: 0.65,
    wild_strange_max: 1.0,
    rows: [
        DialRow {
            dial: Dial::Rugged,
            hero_weight: 1.0,
            plus_chance: 0.5,
        },
        DialRow {
            dial: Dial::Wet,
            hero_weight: 1.0,
            plus_chance: 0.65,
        },
        DialRow {
            dial: Dial::Hollow,
            hero_weight: 1.0,
            plus_chance: 0.6,
        },
        DialRow {
            dial: Dial::Danger,
            hero_weight: 0.6,
            plus_chance: 0.4,
        },
        DialRow {
            dial: Dial::Cover,
            hero_weight: 0.8,
            plus_chance: 0.5,
        },
        DialRow {
            dial: Dial::Smog,
            hero_weight: 0.8,
            plus_chance: 0.5,
        },
        DialRow {
            dial: Dial::Strange,
            hero_weight: 0.0,
            plus_chance: 1.0,
        },
    ],
    // Thin air shows far terrain. Many props there cost too much.
    rules: [DialRule {
        low: Dial::Smog,
        low_below: -0.5,
        high: Dial::Cover,
        high_above: 0.5,
    }],
};

/// The dials of one zone, and the part of the knobs that is their own
/// random wobble.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dials {
    /// Each value is from -1 to 1 (`strange`: 0 to 1), in the order of
    /// `Dial::ALL`.
    pub values: [f32; DIAL_COUNT],
    /// 0 in the plain recipe, 1 in a seeded recipe. It scales the own
    /// random part of each knob.
    pub wobble: f32,
    /// The hero dials. The second is empty in a zone with one hero.
    pub heroes: [Option<Dial>; 2],
    /// How far the zone is from an ordinary one, 0 to 1. 0 in the plain
    /// recipe. Most seeded zones are below 0.45 (`WildClass`).
    pub wild: f32,
}

/// The four names of the wildness, for the dev menu and the report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WildClass {
    /// Below 0.15: close to the plain zone.
    Calm,
    /// 0.15 to 0.45.
    Ordinary,
    /// 0.45 to 0.8.
    Wild,
    /// 0.8 and more: big heroes and some `strange`.
    Extraordinary,
}

impl WildClass {
    /// The class of a wildness value.
    pub fn of(wild: f32) -> Self {
        if wild < 0.15 {
            WildClass::Calm
        } else if wild < 0.45 {
            WildClass::Ordinary
        } else if wild < 0.8 {
            WildClass::Wild
        } else {
            WildClass::Extraordinary
        }
    }

    /// The name, for the report.
    pub fn name(self) -> &'static str {
        match self {
            WildClass::Calm => "calm",
            WildClass::Ordinary => "ordinary",
            WildClass::Wild => "wild",
            WildClass::Extraordinary => "extraordinary",
        }
    }
}

fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

impl Dials {
    /// All dials in the middle, and no wobble.
    pub fn plain() -> Self {
        Self {
            values: [0.0; DIAL_COUNT],
            wobble: 0.0,
            heroes: [None, None],
            wild: 0.0,
        }
    }

    /// The class of the wildness of the zone.
    pub fn wild_class(&self) -> WildClass {
        WildClass::of(self.wild)
    }

    /// The value of one dial.
    pub fn get(&self, dial: Dial) -> f32 {
        self.values[dial.index()]
    }

    /// Sets one dial (for tests and tools). It is not clamped.
    pub fn set(&mut self, dial: Dial, value: f32) {
        self.values[dial.index()] = value;
    }

    /// True if the dial is a hero of the zone.
    pub fn is_hero(&self, dial: Dial) -> bool {
        self.heroes.contains(&Some(dial))
    }

    /// The dials of one zone. The wildness first, then the heroes, then
    /// the other dials, then `strange` from the zone number and the
    /// wildness, then the rules between dials.
    pub fn seeded(zone: u32, draw: &Draw) -> Self {
        let table = &DIAL_TABLE;
        let mut d = Dials::plain();
        d.wobble = 1.0;
        d.wild = draw
            .unit("dials.wild")
            .powf(table.wild_power)
            .clamp(0.0, 1.0);
        let wild = d.wild;

        let mut weights = [0.0f32; DIAL_COUNT];
        for row in &table.rows {
            weights[row.dial.index()] = row.hero_weight;
        }
        let first = draw.pick("dials.hero.1", &weights);
        d.heroes[0] = Some(Dial::ALL[first]);
        let two_chance = lerp(table.two_hero_calm, table.two_hero_wild, wild);
        if draw.unit("dials.hero_count") < two_chance {
            weights[first] = 0.0;
            let second = draw.pick("dials.hero.2", &weights);
            d.heroes[1] = Some(Dial::ALL[second]);
        }

        let size_lo = lerp(table.calm_hero_size, table.hero_size_min, wild);
        let size_hi = lerp(
            table.calm_hero_size + table.calm_hero_span,
            table.hero_size_max,
            wild,
        );
        let other = lerp(table.calm_other_scale, table.other_scale, wild);
        for row in &table.rows {
            if row.dial == Dial::Strange {
                continue;
            }
            let name = row.dial.name();
            let v = if d.is_hero(row.dial) {
                let size = size_lo + (size_hi - size_lo) * draw.unit(&format!("dials.{name}.size"));
                if draw.unit(&format!("dials.{name}.sign")) < row.plus_chance {
                    size
                } else {
                    -size
                }
            } else {
                other * draw.signed(&format!("dials.{name}.value"))
            };
            d.set(row.dial, v);
        }
        let from_zone = (table.strange_per_zone * zone as f32).min(1.0);
        let t = ((wild - table.wild_strange_at) / (1.0 - table.wild_strange_at)).clamp(0.0, 1.0);
        let from_wild = table.wild_strange_max * t * t * (3.0 - 2.0 * t);
        d.set(Dial::Strange, from_zone.max(from_wild).min(1.0));

        for rule in &table.rules {
            if d.get(rule.low) < rule.low_below && d.get(rule.high) > rule.high_above {
                d.set(rule.high, rule.high_above);
            }
        }
        d
    }
}

// ---------------------------------------------------------------------
// Knobs
// ---------------------------------------------------------------------

/// One seeded value of one system.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Knob {
    /// The name for the draws and the report, for example
    /// `"caves.chamber_width_max_m"`. Each name is used once.
    pub name: &'static str,
    /// The hard low end.
    pub lo: f32,
    /// The hard high end.
    pub hi: f32,
    /// The dial that moves the knob.
    pub dial: Dial,
    /// -1 to 1: a full dial moves the knob this far (a part of the way
    /// from `base` to an end). A negative value turns the direction.
    pub dial_part: f32,
    /// 0 to 1: the own random part of the knob.
    pub wobble: f32,
}

/// The value of a knob. `base` is the middle value: the tuned default of
/// today. The result is always from `lo` to `hi`. With all dials at 0 and
/// no wobble, the result is `base` exactly (if `base` is in the range).
pub fn value(k: &Knob, base: f32, dials: &Dials, draw: &Draw) -> f32 {
    let t = (k.dial_part * dials.get(k.dial) + k.wobble * dials.wobble * draw.signed(k.name))
        .clamp(-1.0, 1.0);
    let b = base.clamp(k.lo, k.hi);
    if t >= 0.0 {
        b + t * (k.hi - b)
    } else {
        b + t * (b - k.lo)
    }
}

/// The value of a knob that is a whole number: `value`, then rounded.
pub fn value_int(k: &Knob, base: i32, dials: &Dials, draw: &Draw) -> i32 {
    value(k, base as f32, dials, draw).round() as i32
}

/// The weight of one entry of a weight list, moved by a dial:
/// `base * max(0, 1 + bias * dial)`. Example: with `strange` at 1, tar
/// water has a bias of +2 and clear water has a bias of -0.5.
pub fn biased_weight(base: f32, bias: f32, dial_value: f32) -> f32 {
    base * (1.0 + bias * dial_value).max(0.0)
}

/// `biased_weight` for a whole list. `bias` has one entry for each
/// weight. Give the result to `Draw::pick`.
pub fn biased_weights(base: &[f32], bias: &[f32], dial_value: f32) -> Vec<f32> {
    base.iter()
        .zip(bias)
        .map(|(w, b)| biased_weight(*w, *b, dial_value))
        .collect()
}

/// The knob tables of all systems, for the tests and the audit.
pub fn all_knobs() -> Vec<&'static Knob> {
    [
        highlands::KNOBS,
        water::KNOBS,
        caves::KNOBS,
        obstacles::KNOBS,
        scatter::KNOBS,
        smoke::KNOBS,
        looks::KNOBS,
    ]
    .into_iter()
    .flatten()
    .collect()
}

// ---------------------------------------------------------------------
// The recipe
// ---------------------------------------------------------------------

/// The way that the recipe was made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// All dials in the middle. The base structs, as they are.
    Plain,
    /// The seed sets the dials and the knobs.
    Seeded,
}

/// The middle values of all systems: the `Default` of each struct, or
/// the `#[export]` fields of the game nodes. A seed moves values around
/// them (R10).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Base {
    pub highlands: HighlandsParams,
    pub caves: CaveParams,
    pub obstacles: ObstacleParams,
    pub scatter: ScatterParams,
    pub smoke: SmokeParams,
    pub looks: LookParams,
}

/// All values that a seed chooses for one zone.
#[derive(Clone, Debug, PartialEq)]
pub struct ZoneRecipe {
    pub version: u32,
    pub world_seed: u32,
    pub zone: u32,
    pub attempt: u32,
    pub mode: Mode,
    pub dials: Dials,
    /// Has the `WaterParams` in it.
    pub highlands: HighlandsParams,
    pub caves: CaveParams,
    pub obstacles: ObstacleParams,
    pub scatter: ScatterParams,
    pub smoke: SmokeParams,
    pub looks: LookParams,
}

impl ZoneRecipe {
    /// The plain recipe: zone 0, all dials in the middle, the base
    /// structs as they are.
    pub fn plain(world_seed: u32, base: &Base) -> Self {
        Self {
            version: RECIPE_VERSION,
            world_seed,
            zone: 0,
            attempt: 0,
            mode: Mode::Plain,
            dials: Dials::plain(),
            highlands: base.highlands.clone(),
            caves: base.caves.clone(),
            obstacles: base.obstacles.clone(),
            scatter: base.scatter.clone(),
            smoke: base.smoke,
            looks: base.looks.clone(),
        }
    }

    /// The seeded recipe of one zone. Only the seed (the world seed, the
    /// zone number and the attempt) and the base set the result.
    pub fn seeded(world_seed: u32, zone: u32, attempt: u32, base: &Base) -> Self {
        Self::seeded_with(world_seed, zone, attempt, base, None)
    }

    /// The seeded recipe with a landform of our choice (for pictures and
    /// tests). `None`: the landform that the seed chooses.
    pub fn seeded_with(
        world_seed: u32,
        zone: u32,
        attempt: u32,
        base: &Base,
        land: Option<crate::landform::Kind>,
    ) -> Self {
        let draw = Draw::new(zone_seed(world_seed, zone), attempt);
        let dials = Dials::seeded(zone, &draw);

        let mut highlands = highlands::seeded(&base.highlands, &dials, &draw);
        highlands.water = water::seeded(&highlands.water, &dials, &draw);
        let mut caves = caves::seeded(&base.caves, &dials, &draw);
        let mut obstacles = obstacles::seeded(&base.obstacles, &dials, &draw);
        let mut scatter = scatter::seeded(&base.scatter, &dials, &draw);
        let mut smoke = smoke::seeded(&base.smoke, &dials, &draw);
        let mut looks = looks::seeded(&base.looks, &dials, &draw);

        highlands.geology = Some(crate::geology::Geology::seeded(
            looks.palette_name(),
            &dials,
            &draw,
        ));

        // The rules between values run after all knobs, one system at a
        // time, in this fixed order.
        highlands::fix(&mut highlands);
        water::fix(&mut highlands.water);
        caves::fix(&mut caves);
        obstacles::fix(&mut obstacles);
        scatter::fix(&mut scatter);
        smoke::fix(&mut smoke);
        looks::fix(&mut looks);
        highlands.water.mineral = match &looks.mineral {
            Some(own) => Some(own.water()),
            None => mineral_water(looks.palette_name()),
        };
        crate::dunes::with_ground(&mut highlands, looks.palette_name(), &draw);
        let ground = &looks.ground;
        highlands.dunes.dust = [0, 1, 2].map(|k| 0.5 * (ground.flat2[k] + ground.sand[k]));
        crate::holes::with_ground(&mut highlands, looks.palette_name(), &draw);
        crate::karst::with_ground(&mut highlands, looks.palette_name(), &draw);
        crate::cones::with_ground(&mut highlands, looks.palette_name(), &draw);
        crate::lava::with_ground(&mut highlands, looks.palette_name(), &draw);
        crate::slots::with_ground(&mut highlands, looks.palette_name(), &draw);
        // The landform comes last: it switches off what does not fit it.
        crate::landform::with_ground(&mut highlands, &draw, land);
        looks.clear = crate::looks::CLEAR_AIR
            * highlands
                .geology
                .as_ref()
                .map_or(1.0, |g| crate::landform::air(g, highlands.land));
        if highlands.land.map(|l| l.kind) == Some(crate::landform::Kind::IceFront) {
            looks.ground.of_ice(draw.unit("looks.ice"));
        }
        if highlands.land.map(|l| l.kind) == Some(crate::landform::Kind::Pools) {
            looks.ground.of_lime(draw.unit("looks.lime"));
            // The spring runs over each dam, so most of the pools are full.
            let water = &mut highlands.water;
            water.pond_part = water.pond_part.max(0.9);
            water.full_lake_chance = water.full_lake_chance.max(0.8);
        }
        looks.ground.not_black();
        // Loose rock has the colours of the cliff that it fell from.
        let ground = &looks.ground;
        let mix = |a: [f32; 3], b: [f32; 3]| [0, 1, 2].map(|k| 0.65 * a[k] + 0.35 * b[k]);
        scatter.rock_tones = [ground.rock, ground.band];
        scatter.pebble_tones = [mix(ground.rock, ground.sand), mix(ground.sand, ground.band)];
        scatter.plants = crate::plants::of_world(&draw, ground.flat);
        scatter.reeds = crate::plants::of_shores(&scatter.plants);
        // The crusts of a mineral world have colours of their own.
        let living = scatter.plants[1].is_some() && highlands.water.mineral.is_none();
        highlands.water.hot_lakes = crate::hot_lakes::of_world(&draw, living);
        if scatter.reeds[0].is_some() {
            scatter.reed.chance = 0.9;
        }
        let land = crate::stones::Land {
            lava: highlands.lava.flows > 0,
            dunes: highlands.dunes.height_m > 0.0,
            slots: highlands.slots.most > 0,
            holes: highlands.holes.most > 0,
        };
        scatter.stones = crate::stones::of_world(&draw, land);
        caves::with_mineral(&mut caves, looks.palette_name(), looks.mineral.as_ref());

        Self {
            version: RECIPE_VERSION,
            world_seed,
            zone,
            attempt,
            mode: Mode::Seeded,
            dials,
            highlands,
            caves,
            obstacles,
            scatter,
            smoke,
            looks,
        }
    }

    /// The seed of the zone (`zone_seed`).
    pub fn zone_seed(&self) -> u32 {
        zone_seed(self.world_seed, self.zone)
    }

    /// One line for the dev menu and the report, for example
    /// `Seed 7: wet +0.8, hollow -0.2`. It lists the dials that are 0.05
    /// or more from the middle, the largest first.
    pub fn describe(&self) -> String {
        let mut s = format!("Seed {}", self.world_seed);
        if self.zone > 0 {
            s += &format!(" zone {}", self.zone);
        }
        if self.attempt > 0 {
            s += &format!(" try {}", self.attempt + 1);
        }
        if self.mode == Mode::Seeded {
            s += &format!(
                " ({} {:.2})",
                self.dials.wild_class().name(),
                self.dials.wild
            );
        }
        let mut list: Vec<(Dial, f32)> = Dial::ALL
            .iter()
            .map(|d| (*d, self.dials.get(*d)))
            .filter(|(_, v)| v.abs() >= 0.05)
            .collect();
        list.sort_by(|a, b| b.1.abs().total_cmp(&a.1.abs()));
        if self.mode == Mode::Plain || list.is_empty() {
            s += ": plain";
        } else {
            let parts: Vec<String> = list
                .iter()
                .map(|(d, v)| format!("{} {:+.1}", d.name(), v))
                .collect();
            s += ": ";
            s += &parts.join(", ");
        }
        if let Some(own) = &self.looks.mineral {
            s += &format!(", {}", own.name());
        }
        if let Some(g) = &self.highlands.geology {
            s += &format!(". Ground: {}", g.describe());
        }
        if let Some(l) = &self.highlands.land {
            s += &format!(". Land: {}", l.describe());
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fnv_is_fnv1a_32() {
        // The published test values of FNV-1a 32: "" and "a".
        assert_eq!(fnv1a(""), 0x811C_9DC5);
        assert_eq!(fnv1a("a"), 0xE40C_292C);
        assert_eq!(fnv1a("foobar"), 0xBF9C_F968);
    }

    #[test]
    fn same_name_same_number() {
        let a = Draw::new(42, 0);
        let b = Draw::new(42, 0);
        for name in ["water.pond_part", "caves.systems", "x"] {
            assert_eq!(a.unit(name), b.unit(name));
            assert_eq!(a.signed(name), b.signed(name));
            assert_eq!(a.unit(name), a.unit(name));
        }
    }

    #[test]
    fn two_names_two_numbers() {
        let d = Draw::new(42, 0);
        assert_ne!(d.unit("water.pond_part"), d.unit("water.pond_part2"));
        assert_ne!(d.unit("a"), d.unit("b"));
        // 2000 names make 2000 different numbers (24 bits each).
        let mut seen: Vec<u32> = (0..2000)
            .map(|i| d.unit(&format!("knob.{i}")).to_bits())
            .collect();
        seen.sort_unstable();
        seen.dedup();
        assert!(seen.len() >= 1995, "{} different numbers", seen.len());
    }

    #[test]
    fn seed_and_attempt_change_the_numbers() {
        assert_ne!(Draw::new(1, 0).unit("a"), Draw::new(2, 0).unit("a"));
        assert_ne!(Draw::new(1, 0).unit("a"), Draw::new(1, 1).unit("a"));
        assert_ne!(Draw::new(1, 1).unit("a"), Draw::new(1, 2).unit("a"));
    }

    #[test]
    fn unit_and_signed_are_in_range_and_spread() {
        let mut sum = 0.0f64;
        let n = 10_000;
        for i in 0..n {
            let d = Draw::new(i as u32, 0);
            let u = d.unit("test.value");
            assert!((0.0..1.0).contains(&u));
            let s = d.signed("test.value");
            assert!((-1.0..=1.0).contains(&s));
            sum += f64::from(u);
        }
        let mean = sum / f64::from(n);
        assert!((mean - 0.5).abs() < 0.01, "mean {mean}");
    }

    #[test]
    fn pick_follows_the_weights() {
        let weights = [1.0, 0.0, 3.0, -2.0];
        let mut count = [0usize; 4];
        for i in 0..10_000u32 {
            count[Draw::new(i, 0).pick("test.pick", &weights)] += 1;
        }
        assert_eq!(count[1], 0);
        assert_eq!(count[3], 0);
        let share = count[2] as f32 / 10_000.0;
        assert!((share - 0.75).abs() < 0.02, "share {share}");
        assert_eq!(Draw::new(1, 0).pick("x", &[0.0, 0.0]), 0);
        assert_eq!(Draw::new(1, 0).pick("x", &[]), 0);
    }

    #[test]
    fn zone_zero_keeps_the_world_seed() {
        for seed in [1, 7, 42, 0xFFFF_FFFF] {
            assert_eq!(zone_seed(seed, 0), seed);
            assert_ne!(zone_seed(seed, 1), seed);
            assert_ne!(zone_seed(seed, 1), zone_seed(seed, 2));
        }
    }

    fn test_knob(dial_part: f32, wobble: f32) -> Knob {
        Knob {
            name: "test.knob",
            lo: 10.0,
            hi: 50.0,
            dial: Dial::Wet,
            dial_part,
            wobble,
        }
    }

    #[test]
    fn value_with_plain_dials_is_base() {
        let draw = Draw::new(9, 0);
        for base in [10.0, 17.3, 30.0, 49.9, 50.0] {
            // Any dial_part and any wobble: the dials are 0 and the wobble
            // scale is 0.
            for (dp, wb) in [(1.0, 1.0), (-0.7, 0.5), (0.0, 1.0)] {
                let v = value(&test_knob(dp, wb), base, &Dials::plain(), &draw);
                assert_eq!(v, base);
            }
        }
        // A base outside the range is pulled into it.
        assert_eq!(
            value(&test_knob(1.0, 1.0), 99.0, &Dials::plain(), &draw),
            50.0
        );
    }

    #[test]
    fn value_reaches_the_ends_and_keeps_the_direction() {
        let draw = Draw::new(9, 0);
        let mut d = Dials::plain();
        d.set(Dial::Wet, 1.0);
        assert_eq!(value(&test_knob(1.0, 0.0), 30.0, &d, &draw), 50.0);
        assert_eq!(value(&test_knob(-1.0, 0.0), 30.0, &d, &draw), 10.0);
        assert_eq!(value(&test_knob(0.5, 0.0), 30.0, &d, &draw), 40.0);
        d.set(Dial::Wet, -1.0);
        assert_eq!(value(&test_knob(1.0, 0.0), 30.0, &d, &draw), 10.0);
        // Another dial does not move the knob.
        let mut d = Dials::plain();
        d.set(Dial::Rugged, 1.0);
        assert_eq!(value(&test_knob(1.0, 0.0), 30.0, &d, &draw), 30.0);
    }

    #[test]
    fn value_stays_in_range_for_10000_draws() {
        let knob = test_knob(0.9, 1.0);
        for i in 0..10_000u32 {
            let draw = Draw::new(i, i % 3);
            let rec = ZoneRecipe::seeded(i, i % 5, 0, &Base::default());
            let mut dials = rec.dials;
            // Push a dial out of range on purpose: the clamp must hold.
            dials.set(Dial::Wet, (i % 7) as f32 - 3.0);
            for base in [5.0, 10.0, 30.0, 50.0, 80.0] {
                let v = value(&knob, base, &dials, &draw);
                assert!((10.0..=50.0).contains(&v), "{v} from base {base}");
            }
        }
    }

    #[test]
    fn value_int_rounds() {
        let draw = Draw::new(9, 0);
        let mut d = Dials::plain();
        d.set(Dial::Wet, 0.5);
        // 30 + 0.5 * 20 = 40
        assert_eq!(value_int(&test_knob(1.0, 0.0), 30, &d, &draw), 40);
        d.set(Dial::Wet, 0.33);
        // 30 + 0.33 * 20 = 36.6
        assert_eq!(value_int(&test_knob(1.0, 0.0), 30, &d, &draw), 37);
    }

    #[test]
    fn biased_weights_move_with_the_dial() {
        assert_eq!(biased_weight(2.0, 2.0, 0.0), 2.0);
        assert_eq!(biased_weight(2.0, 2.0, 1.0), 6.0);
        assert_eq!(biased_weight(2.0, -0.5, 1.0), 1.0);
        // A weight never goes below 0.
        assert_eq!(biased_weight(2.0, -2.0, 1.0), 0.0);
        assert_eq!(
            biased_weights(&[1.0, 2.0], &[1.0, -1.0], 0.5),
            vec![1.5, 1.0]
        );
        // With the dial at 0, the weights are the base weights.
        let base = [0.3, 0.9, 0.0, 4.0];
        assert_eq!(biased_weights(&base, &[5.0, -5.0, 1.0, 2.0], 0.0), base);
    }

    #[test]
    fn knob_tables_are_valid() {
        let knobs = all_knobs();
        let mut names: Vec<&str> = knobs.iter().map(|k| k.name).collect();
        for k in &knobs {
            assert!(k.lo <= k.hi, "{}: lo above hi", k.name);
            assert!((-1.0..=1.0).contains(&k.dial_part), "{}: dial_part", k.name);
            assert!((0.0..=1.0).contains(&k.wobble), "{}: wobble", k.name);
        }
        names.sort_unstable();
        let n = names.len();
        names.dedup();
        assert_eq!(names.len(), n, "a knob name is used twice");
    }

    #[test]
    fn dial_table_is_valid() {
        let t = &DIAL_TABLE;
        for (i, row) in t.rows.iter().enumerate() {
            assert_eq!(row.dial.index(), i, "rows are in the order of Dial::ALL");
            assert_eq!(Dial::ALL[i], row.dial);
            assert!((0.0..=1.0).contains(&row.plus_chance));
        }
        assert_eq!(t.rows[Dial::Strange.index()].hero_weight, 0.0);
        assert!(t.hero_size_min <= t.hero_size_max && t.hero_size_max <= 1.0);
    }

    #[test]
    fn seeded_dials_follow_the_table() {
        let t = &DIAL_TABLE;
        let n = 10_000u32;
        let mut first = [0u32; DIAL_COUNT];
        let mut plus = [0u32; DIAL_COUNT];
        let mut heroes_of = [0u32; DIAL_COUNT];
        for seed in 0..n {
            let d = Dials::seeded(0, &Draw::new(seed, 0));
            let h0 = d.heroes[0].expect("each zone has a hero");
            assert_ne!(d.heroes[0], d.heroes[1], "two heroes differ");
            assert_ne!(h0, Dial::Strange);
            assert!((0.0..=1.0).contains(&d.wild));
            first[h0.index()] += 1;
            let size_lo = lerp(t.calm_hero_size, t.hero_size_min, d.wild);
            let size_hi = lerp(t.calm_hero_size + t.calm_hero_span, t.hero_size_max, d.wild);
            let other = lerp(t.calm_other_scale, t.other_scale, d.wild);
            for dial in Dial::ALL {
                let v = d.get(dial);
                if dial == Dial::Strange {
                    assert!((0.0..=1.0).contains(&v));
                    if d.wild <= t.wild_strange_at {
                        assert_eq!(v, 0.0, "a zone 0 that is not wild is natural");
                    }
                    continue;
                }
                assert!((-1.0..=1.0).contains(&v));
                if d.is_hero(dial) {
                    // The rule between dials can lower a hero (cover to 0.5).
                    let capped = dial == t.rules[0].high && v == t.rules[0].high_above;
                    assert!(
                        (capped || v.abs() >= size_lo - 1e-5) && v.abs() <= size_hi + 1e-5,
                        "{dial:?} hero {v} at wild {}",
                        d.wild
                    );
                    heroes_of[dial.index()] += 1;
                    if v > 0.0 {
                        plus[dial.index()] += 1;
                    }
                } else {
                    assert!(v.abs() <= other + 1e-6, "{dial:?} {v}");
                }
            }
            assert_eq!(d.wobble, 1.0);
        }
        let total: f32 = t.rows.iter().map(|r| r.hero_weight).sum();
        for row in &t.rows {
            let i = row.dial.index();
            let want = row.hero_weight / total;
            let got = first[i] as f32 / n as f32;
            assert!(
                (got - want).abs() < 0.02,
                "{:?}: first hero {got}, weight says {want}",
                row.dial
            );
            if heroes_of[i] > 500 {
                let p = plus[i] as f32 / heroes_of[i] as f32;
                assert!(
                    (p - row.plus_chance).abs() < 0.05,
                    "{:?}: plus {p}, table says {}",
                    row.dial,
                    row.plus_chance
                );
            }
        }
    }

    #[test]
    fn most_zones_are_ordinary_and_a_few_extraordinary() {
        let n = 10_000u32;
        let mut count = [0u32; 4];
        let mut two = [0u32; 2];
        for seed in 0..n {
            let d = Dials::seeded(0, &Draw::new(seed, 0));
            count[d.wild_class() as usize] += 1;
            if d.heroes[1].is_some() {
                two[usize::from(d.wild >= 0.45)] += 1;
            }
        }
        let share = |c: u32| c as f32 / n as f32;
        // unit ^ 2.2: calm 42%, ordinary 28%, wild 20%, extraordinary 10%.
        assert!(share(count[0] + count[1]) > 0.6, "{count:?}");
        assert!((0.04..0.15).contains(&share(count[3])), "{count:?}");
        assert!(share(count[2]) > 0.1, "{count:?}");
        // Wild zones have two heroes more often.
        let calm_two = two[0] as f32 / (count[0] + count[1]) as f32;
        let wild_two = two[1] as f32 / (count[2] + count[3]) as f32;
        assert!(wild_two > calm_two + 0.15, "{calm_two} {wild_two}");
    }

    #[test]
    fn strange_grows_with_the_zone() {
        // A seed that is not wild: its zone 0 is natural.
        let seed = (0..100u32)
            .find(|s| Dials::seeded(0, &Draw::new(*s, 0)).wild < 0.3)
            .expect("a calm seed");
        let at = |zone| Dials::seeded(zone, &Draw::new(seed, 0)).get(Dial::Strange);
        assert_eq!(at(0), 0.0);
        assert!(at(1) > 0.0);
        assert!(at(2) > at(1));
        assert_eq!(at(100), 1.0);
    }

    #[test]
    fn rule_between_dials_repairs_cover() {
        let mut found = 0;
        for seed in 0..10_000u32 {
            let d = Dials::seeded(0, &Draw::new(seed, 0));
            assert!(
                !(d.get(Dial::Smog) < -0.5 && d.get(Dial::Cover) > 0.5 + 1e-6),
                "seed {seed}: thin smog with many props"
            );
            if d.get(Dial::Smog) < -0.5 && d.get(Dial::Cover) == 0.5 {
                found += 1;
            }
        }
        assert!(found > 0, "the rule never ran in 10,000 seeds");
    }

    #[test]
    fn plain_gives_the_base_structs() {
        let mut base = Base::default();
        // A changed base (as an `#[export]` would do) comes through.
        base.highlands.relief_m = 123.0;
        base.caves.systems_max = 9;
        base.obstacles.density = 0.5;
        base.scatter.density = 0.25;
        base.smoke.front_fraction = 0.5;
        for seed in [1, 7, 42] {
            let r = ZoneRecipe::plain(seed, &base);
            assert_eq!(r.version, RECIPE_VERSION);
            assert_eq!(r.mode, Mode::Plain);
            assert_eq!((r.world_seed, r.zone, r.attempt), (seed, 0, 0));
            assert_eq!(r.dials, Dials::plain());
            assert_eq!(r.highlands, base.highlands);
            assert_eq!(r.caves, base.caves);
            assert_eq!(r.obstacles, base.obstacles);
            assert_eq!(r.scatter, base.scatter);
            assert_eq!(r.smoke, base.smoke);
            assert_eq!(r.looks, base.looks);
            assert_eq!(r.zone_seed(), seed);
        }
    }

    #[test]
    fn plain_of_the_defaults_is_the_default_of_each_struct() {
        let r = ZoneRecipe::plain(7, &Base::default());
        assert_eq!(r.highlands, HighlandsParams::default());
        assert_eq!(r.caves, CaveParams::default());
        assert_eq!(r.obstacles, ObstacleParams::default());
        assert_eq!(r.scatter, ScatterParams::default());
        assert_eq!(r.smoke, SmokeParams::default());
    }

    #[test]
    fn seeded_is_deterministic_and_has_a_version() {
        let base = Base::default();
        let a = ZoneRecipe::seeded(7, 0, 0, &base);
        let b = ZoneRecipe::seeded(7, 0, 0, &base);
        assert_eq!(a, b);
        assert_eq!(a.mode, Mode::Seeded);
        assert_eq!(a.version, RECIPE_VERSION);
        assert_ne!(a.dials, ZoneRecipe::seeded(8, 0, 0, &base).dials);
        assert_ne!(a.dials, ZoneRecipe::seeded(7, 0, 1, &base).dials);
        assert_ne!(a.dials, ZoneRecipe::seeded(7, 1, 0, &base).dials);
    }

    #[test]
    fn seeded_systems_with_no_knobs_give_the_base() {
        // These systems have empty knob tables still. A system row that
        // fills a table removes the system from this test.
        let base = Base::default();
        for seed in [1, 7, 42] {
            let r = ZoneRecipe::seeded(seed, 0, 0, &base);
            // The caves of a seeded zone differ from the base only in the
            // chances of the special forms and in the caves over water.
            let caves = CaveParams {
                forms: base.caves.forms.clone(),
                veils_max: base.caves.veils_max,
                grottos_max: base.caves.grottos_max,
                groves_max: base.caves.groves_max,
                ..r.caves.clone()
            };
            assert_eq!(caves, base.caves);
            assert_eq!(r.obstacles, base.obstacles);
            assert_eq!(r.smoke, base.smoke);
        }
    }

    #[test]
    fn describe_is_one_short_line() {
        let base = Base::default();
        assert_eq!(ZoneRecipe::plain(7, &base).describe(), "Seed 7: plain");
        let mut r = ZoneRecipe::seeded(7, 0, 0, &base);
        r.dials.values = [0.0; DIAL_COUNT];
        r.dials.set(Dial::Wet, 0.8);
        r.dials.set(Dial::Hollow, -0.2);
        r.dials.set(Dial::Cover, 0.01);
        r.dials.wild = 0.5;
        // The words for the ground and the land come after the dials.
        assert!(r.describe().contains(". Ground: ") && r.describe().contains(". Land: "));
        r.highlands.geology = None;
        r.highlands.land = None;
        assert_eq!(r.describe(), "Seed 7 (wild 0.50): wet +0.8, hollow -0.2");
        r.zone = 2;
        r.attempt = 1;
        assert_eq!(
            r.describe(),
            "Seed 7 zone 2 try 2 (wild 0.50): wet +0.8, hollow -0.2"
        );
        let line = ZoneRecipe::seeded(42, 0, 0, &base).describe();
        assert!(!line.contains('\n') && line.starts_with("Seed 42 ("));
    }
}
