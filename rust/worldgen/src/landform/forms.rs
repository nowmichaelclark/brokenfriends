//! The landforms: one function for each kind (`plan/bare-worlds.md`).
//!
//! Each function works out the smooth parts once and gives a function for the
//! height of a place. It also gives how much the gullies of the erosion filter
//! cut there (0: not at all).

use super::tools::{crack, eggs, poly, profile, river, Beds, Bends, Finder, Grid, Line};
use super::Kind;
use crate::detmath::{sin_cos, smoothstep};
use crate::geology::Geology;
use crate::highlands::{base_height, ridged, HighlandsParams};
use crate::noise::{fbm, gradient_noise, hash01, Sample};
use std::f32::consts::TAU;
use std::sync::OnceLock;

/// The rise of a wall: this many metres for each metre in. A height map of 1 m
/// shows a steeper one as saw teeth.
const WALL: f32 = 3.7;

/// A place: where it is, and the same place moved a little, so that no edge is
/// a ruler line.
#[derive(Clone, Copy)]
pub struct Spot {
    pub x: f32,
    pub z: f32,
    pub wx: f32,
    pub wz: f32,
}

/// The height of a place, and how much the gullies cut there.
pub type Form<'a> = Box<dyn Fn(Spot) -> [f32; 2] + Sync + 'a>;

/// The large river of a zone.
pub struct Stream {
    pub line: Line,
    /// How far each place is from the middle of the river, the way along it,
    /// and the height of its bed.
    pub d: Grid,
    pub s: Grid,
    pub y: Grid,
    /// Half of the width of the bed.
    pub half_m: f32,
}

/// What all landforms of a zone share.
pub struct Land<'a> {
    pub geo: &'a Geology,
    pub params: &'a HighlandsParams,
    pub seed: u32,
    /// The half width of the zone.
    pub half: f32,
    /// Weak gravity makes high cliffs: heights grow by this much.
    pub tall: f32,
    /// The way that the land goes down, and that the large river runs.
    pub down: [f32; 2],
    pub wobble: [Grid; 2],
    /// How wide the ledges of the walls are at each place, in metres.
    ledges: Grid,
    /// The low ground between the landforms.
    pub plain: Grid,
    pub stream: Option<Stream>,
    pub beds: Beds,
    /// Where the large river comes into the zone.
    pub inlet: OnceLock<[f32; 2]>,
    /// The heights where the layers of a stack end.
    pub breaks: OnceLock<Vec<f32>>,
    /// The way that the wind blows, and the ground under the sand.
    pub wind: [f32; 2],
    pub floor: OnceLock<Grid>,
    /// The level of the sea, for a land that is made round it.
    pub sea: OnceLock<f32>,
    /// The great fall of the land.
    pub cataract: OnceLock<crate::cataract::Plan>,
}

fn dot(a: [f32; 2], x: f32, z: f32) -> f32 {
    a[0] * x + a[1] * z
}

fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

/// How far a place is inside the line where a noise has the value `level`, in
/// the unit of the noise: the noise over its own slope. `least` is the least
/// slope, for the flat places.
fn inside(s: Sample, level: f32, least: f32) -> f32 {
    (s.value - level) / s.dx.hypot(s.dy).max(least)
}

/// The ground between the landforms: it goes down one way, with low swells, and
/// the river has its bed in it. With an `edge` the whole plain falls by a step.
fn plain_height(
    x: f32,
    z: f32,
    down: [f32; 2],
    half: f32,
    tilt: f32,
    edge: Option<(f32, f32)>,
    seed: u32,
) -> f32 {
    let f = dot(down, x, z);
    let swell = fbm(x / 330.0, z / 330.0, seed ^ 0x9A11, 4, 2.0, 0.6).value;
    let mut h = 14.0 + tilt * (1.1 * half - f) + 9.0 * swell;
    if let Some((at, drop)) = edge {
        let l = x * down[1] - z * down[0];
        let n = fbm(l / 260.0, f / 900.0, seed ^ 0x9A12, 3, 2.0, 0.5).value;
        let m = at + 150.0 * n - f;
        h += drop * (m / (drop / 3.2)).clamp(0.0, 1.0);
    }
    h
}

/// The river that a kind of land asks for: its bends, half its width and the
/// depth of its bed.
fn river_of(kind: Kind, geo: &Geology) -> Option<(Bends, f32, f32)> {
    let b = |turn: f32, wave_m: f32, half: f32, deep: f32| {
        let room_m = 6.0 * half + 30.0;
        let bends = Bends {
            turn,
            wave_m,
            room_m,
        };
        Some((bends, half, deep))
    };
    match kind {
        Kind::Towers if !drowned(kind, geo) => b(1.15, 640.0, 10.0, 4.0),
        Kind::Blades => b(0.8, 800.0, 7.0, 3.5),
        Kind::Fins => b(0.7, 900.0, 7.0, 3.5),
        Kind::Tables => b(0.9, 900.0, 9.0, 5.0),
        Kind::Hogbacks => b(0.6, 1000.0, 8.0, 5.0),
        Kind::Domes => b(0.8, 1000.0, 9.0, 4.0),
        Kind::Badlands => b(1.0, 800.0, 8.0, 4.0),
        _ => None,
    }
}

/// True for the tower lands and cone lands that stand in water.
pub fn drowned(kind: Kind, geo: &Geology) -> bool {
    kind == Kind::Towers && geo.wet > 0.45 && hash01(3, 1, geo.seed) < 0.6
}

impl<'a> Land<'a> {
    pub fn new(
        kind: Kind,
        geo: &'a Geology,
        params: &'a HighlandsParams,
        half: f32,
        wind: [f32; 2],
    ) -> Self {
        let seed = geo.seed ^ 0x1A2D_F023;
        let u = |k: i32| hash01(k, 0x0DD, seed);
        let (s, c) = sin_cos(u(1) * TAU);
        // The ridges lie across the river.
        let down = if kind == Kind::Hogbacks {
            geo.dip_dir
        } else {
            [c, s]
        };
        let tilt = match kind {
            Kind::Towers | Kind::Yardangs | Kind::Rims | Kind::Ridges => 0.004,
            Kind::Dunes => 0.003,
            Kind::Inverted => 0.008,
            Kind::Crater => 0.002,
            _ => 0.013,
        };
        let edge = matches!(kind, Kind::Tables | Kind::Blades | Kind::Badlands) && u(2) < 0.75;
        let edge = edge.then(|| (-300.0 + 700.0 * u(3), 14.0 + 26.0 * u(4)));
        let level = |x: f32, z: f32| plain_height(x, z, down, half, tilt, edge, seed);
        let wobble = [1u32, 2].map(|k| {
            // The last noise makes the ribs and clefts of the walls.
            Grid::with_cell(half, 2.0, move |x, z| {
                let s = seed ^ (0x30B << k);
                8.0 * gradient_noise(x / 88.0, z / 88.0, s).value
                    + 2.2 * gradient_noise(x / 25.0, z / 25.0, s ^ 7).value
                    + 0.8 * gradient_noise(x / 9.0, z / 9.0, s ^ 9).value
            })
        });
        let stream = river_of(kind, geo).map(|(bends, half_m, deep)| {
            let side = 260.0 * (u(5) - 0.5);
            let mut line = river(half, down, side, bends, seed);
            let mut low = f32::MAX;
            for (p, y) in line.p.iter().zip(line.y.iter_mut()) {
                low = low.min(level(p[0], p[1]) - deep);
                *y = low;
                low -= 0.004;
            }
            Stream::of(line, half, half_m)
        });
        let plain = Grid::new(half, |x, z| {
            let h = level(x, z);
            match &stream {
                Some(r) => {
                    let d = r.d.at(x, z);
                    let bank = r.y.at(x, z) + 0.45 * (d - r.half_m).max(0.0);
                    h.min(bank)
                }
                None => h,
            }
        });
        // Beds that lean much make ridges, not stairs.
        let dip = geo.dip.min(0.05);
        let lean = [geo.dip_dir[0] * -dip, geo.dip_dir[1] * -dip];
        let cliff = 0.35 + 0.4 * geo.rock.strength();
        Self {
            geo,
            params,
            seed,
            half,
            tall: (1.0 / geo.gravity.sqrt()).clamp(0.85, 1.6),
            down,
            wobble,
            ledges: Grid::new(half, |x, z| {
                let n = gradient_noise(x / 57.0, z / 57.0, seed ^ 0x1ED6).value;
                (1.6 + 6.5 * n).clamp(0.0, 5.5)
            }),
            plain,
            stream,
            beds: Beds::new(geo.bed_m.clamp(8.0, 26.0), cliff, lean, seed),
            inlet: OnceLock::new(),
            breaks: OnceLock::new(),
            wind,
            floor: OnceLock::new(),
            sea: OnceLock::new(),
            cataract: OnceLock::new(),
        }
    }

    /// Notes where a river comes in: the first point of its line in the zone.
    pub fn flows_in(&self, line: &Line) {
        let edge = self.half - 26.0;
        let first = line.p.iter().find(|q| q[0].abs().max(q[1].abs()) < edge);
        if let Some(q) = first {
            self.inlet.get_or_init(|| *q);
        }
    }

    /// Makes the ground higher behind the place where the river comes in, so it
    /// does not run back out of the zone.
    pub fn tip(&self, line: &mut Line) {
        let edge = self.half - 26.0;
        let first = line
            .p
            .iter()
            .position(|q| q[0].abs().max(q[1].abs()) < edge);
        let from = first.map_or(0.0, |i| line.s[i]);
        for (y, s) in line.y.iter_mut().zip(&line.s) {
            *y += 6.0 * smoothstep(from + 6.0, from - 30.0, *s);
        }
    }

    pub fn spot(&self, x: f32, z: f32) -> Spot {
        Spot {
            x,
            z,
            wx: x + self.wobble[0].at(x, z),
            wz: z + self.wobble[1].at(x, z),
        }
    }

    /// A random number of a kind.
    pub(super) fn u(&self, kind: Kind, k: i32) -> f32 {
        hash01(k, kind as i32 + 100, self.seed)
    }

    pub fn river_d(&self, x: f32, z: f32) -> f32 {
        self.stream.as_ref().map_or(9e3, |s| s.d.at(x, z))
    }

    /// The rise of a wall this far in from its foot: steep steps with a ledge on
    /// each, wide at one place and gone at the next. `part` scales the ledges.
    #[inline]
    fn wall(&self, d: f32, p: Spot, part: f32) -> f32 {
        if d <= 0.0 {
            return 0.0;
        }
        // One step is 11 m high.
        const STEP: f32 = 11.0;
        // A ledge of 1 m runs across the grid in teeth: there are none.
        let ledge = 1.6 * (part * self.ledges.at(p.x, p.z) - 1.5).max(0.0);
        let period = STEP / WALL + ledge;
        let k = (d / period).floor();
        let t = d - k * period;
        // A thin ledge is only a softer line in the wall.
        let clean = smoothstep(0.3, 2.4, ledge);
        let y = k * STEP + mix(STEP * t / period, (t * WALL).min(STEP), clean);
        // All ledges together are at most this wide: the wall gets to its top.
        y.max(WALL * (d - 12.0 * part.max(0.5)))
    }

    /// How deep the cracks are in a flat bare plateau: lanes that a bear can
    /// walk in, in patches.
    fn lanes(&self) -> impl Fn(Spot) -> f32 + Sync + '_ {
        let js = self.geo.joints;
        let patch = Grid::new(self.half, |x, z| {
            gradient_noise(x / 230.0, z / 230.0, self.seed ^ 0x55).value
        });
        move |p: Spot| {
            let t = smoothstep(-0.05, 0.3, patch.at(p.x, p.z));
            if t <= 0.0 {
                return 0.0;
            }
            let a = crack(dot(js[0], p.wx, p.wz), 38.0, self.seed ^ 0x56, |u| {
                2.0 + 5.0 * u * u
            });
            let b = crack(dot(js[1], p.wx, p.wz), 53.0, self.seed ^ 0x57, |u| {
                1.0 + 4.0 * u * u
            });
            let deep = |wall: f32, most: f32| (-WALL * wall + 1.0).clamp(0.0, most);
            t * deep(a.wall, 9.0).max(deep(b.wall, 6.0))
        }
    }

    /// Lets the large river through land that is not its own.
    pub fn valley(&self, x: f32, z: f32) -> f32 {
        self.stream.as_ref().map_or(f32::MAX, |s| {
            s.y.at(x, z) + 1.1 * (s.d.at(x, z) - s.half_m).max(0.0)
        })
    }

    pub fn form(&'a self, kind: Kind) -> Form<'a> {
        if let Some(s) = &self.stream {
            self.flows_in(&s.line);
        }
        match kind {
            Kind::Ranges => self.ranges(),
            Kind::Towers => self.towers(),
            Kind::Cockpit => self.cockpit(),
            Kind::Blades => self.blades(),
            Kind::Fins => self.fins(),
            Kind::Tables => self.tables(),
            Kind::Goosenecks => self.goosenecks(),
            Kind::LavaStairs => self.lava_stairs(),
            Kind::Glacial => self.glacial(),
            Kind::Hogbacks => self.hogbacks(),
            Kind::Grabens => self.grabens(),
            Kind::Coulees => self.coulees(),
            Kind::LakeStair => self.lake_stair(),
            Kind::Caldera => self.caldera(),
            Kind::Domes => self.domes(),
            Kind::Badlands => self.badlands(),
            Kind::Maze => self.maze(),
            Kind::Rims => self.rims(),
            Kind::Chaos => self.chaos(),
            Kind::Inverted => self.inverted(),
            Kind::Yardangs => self.yardangs(),
            Kind::Dunes => self.dunes(),
            Kind::IceFront => self.ice_front(),
            Kind::Coast => self.broken_coast(),
            Kind::Spires => self.spires(),
            Kind::Pools => self.pools(),
            Kind::Crater => self.crater(),
            Kind::Sheer => self.sheer(),
            Kind::Ridges => self.ridges(),
            Kind::Canyon => self.canyon(),
            Kind::Horns => self.horns(),
            Kind::GreatFall => self.great_fall(),
        }
    }

    /// Young ranges cut by rivers: ridged noise and gullies.
    fn ranges(&'a self) -> Form<'a> {
        Box::new(move |p| [base_height(p.x, p.z, self.seed, self.params), 1.0])
    }

    /// Old wet limestone: steep towers on a flat plain with a slow river, or
    /// islands in a shallow bay.
    fn towers(&'a self) -> Form<'a> {
        let k = Kind::Towers;
        let bay = drowned(k, self.geo);
        let mid = [self.down[0] * 400.0, self.down[1] * 400.0];
        let far = 640.0;
        let ground = Grid::new(self.half, |x, z| {
            let mut h = self.plain.at(x, z);
            if bay {
                let r = (x - mid[0]).hypot(z - mid[1]) / far;
                let n = fbm(x / 300.0, z / 300.0, self.seed ^ 0x70, 3, 2.0, 0.5).value;
                h -= 15.0 * smoothstep(1.0, 0.72, r + 0.22 * n);
            }
            h
        });
        const CELL: f32 = 122.0;
        let n = (self.half / CELL) as i32 + 1;
        // At, half of the length and width, direction, height.
        type Tower = ([f32; 2], [f32; 2], [f32; 2], f32, u32);
        let mut all: Vec<Tower> = Vec::new();
        for i in -n..=n {
            for j in -n..=n {
                let u = |s: u32| hash01(i, j, self.seed ^ s.wrapping_mul(0x85EB_CA6B));
                let x = (i as f32 + 0.86 * (u(1) - 0.5)) * CELL;
                let z = (j as f32 + 0.86 * (u(2) - 0.5)) * CELL;
                // They stand in groups, with free ground between.
                let group = fbm(x / 480.0, z / 480.0, self.seed ^ 0x71, 2, 2.0, 0.5).value;
                if u(3) > 0.42 + 1.5 * group {
                    continue;
                }
                let tall = (38.0 + 105.0 * u(4) * (1.0 + 0.7 * group)) * self.tall;
                let r = 13.0 + tall * (0.17 + 0.27 * u(5));
                if self.river_d(x, z) < r + 22.0 {
                    continue;
                }
                let way = self.geo.joints[usize::from(u(6) < 0.4)];
                let long = 1.0 + 0.9 * u(7) * u(7);
                all.push(([x, z], [r * long, r], way, tall, (u(8) * 9e6) as u32));
            }
        }
        let find = Finder::new(self.half, all.iter().map(|t| (t.0, t.1[0] * 1.9)));
        Box::new(move |p| {
            let mut h = 0.0f32;
            for &i in find.near(p.wx, p.wz) {
                let (at, r, way, tall, own) = &all[i as usize];
                let (dx, dz) = (p.wx - at[0], p.wz - at[1]);
                let (a, b) = (dot(*way, dx, dz), dx * way[1] - dz * way[0]);
                let q = (a * a / (r[0] * r[0]) + b * b / (r[1] * r[1])).sqrt();
                if q > 1.8 {
                    continue;
                }
                let wall = (1.0 - q) * r[1];
                // Some have a shoulder half way up.
                let step = if own % 3 == 0 { 9.0 } else { 0.0 };
                let low = 0.52 * tall;
                let mut y = self.wall(wall, p, 0.7);
                if y > low {
                    y = low + (y - low - WALL * step).max((y - low) * 0.06);
                }
                let top = tall * (1.0 - 0.3 * q * q);
                let apron = 0.1 * tall * (1.0 - (q - 1.0) / 0.45).clamp(0.0, 1.0).powi(2);
                h = h.max(y.min(top)).max(apron);
            }
            [ground.at(p.x, p.z) + h, 0.0]
        })
    }

    /// Limestone hills like eggs in a box, with closed star-shaped hollows.
    fn cockpit(&'a self) -> Form<'a> {
        let k = Kind::Cockpit;
        let cell = 150.0 + 50.0 * self.u(k, 1);
        let tall = (74.0 + 46.0 * self.u(k, 2)) * self.tall;
        let low = Grid::new(self.half, |x, z| {
            let n = fbm(x / 420.0, z / 420.0, self.seed ^ 0x80, 2, 2.0, 0.5).value;
            34.0 + 34.0 * n
        });
        let js = [
            self.geo.joints[0],
            [-self.geo.joints[0][1], self.geo.joints[0][0]],
        ];
        let bend = [7u32, 8].map(|k| {
            Grid::new(self.half, move |x, z| {
                60.0 * gradient_noise(x / 330.0, z / 330.0, self.seed ^ (0x83 << k)).value
            })
        });
        // One wide flat field with steep sides: a polje.
        let (s, c) = sin_cos(self.u(k, 3) * TAU);
        let field = [c * 480.0, s * 480.0];
        Box::new(move |p| {
            let (x, z) = (p.wx + bend[0].at(p.x, p.z), p.wz + bend[1].at(p.x, p.z));
            let (u, v) = (dot(js[0], x, z) / cell, dot(js[1], x, z) / cell);
            let (hill, own) = eggs(u, v, 0.8, self.seed ^ 0x81);
            let base = low.at(p.x, p.z);
            let mut h = base + 0.25 * tall + tall * 1.35 * hill;
            // The upper half is a cliff here and there.
            h = mix(
                h,
                self.beds.cut(h, p.x, p.z),
                0.75 * smoothstep(0.3, 0.6, own),
            );
            let q = (dot(js[0], p.wx - field[0], p.wz - field[1]) / 260.0)
                .hypot(dot(js[1], p.wx - field[0], p.wz - field[1]) / 170.0);
            let floor = base.min(20.0) + 0.012 * dot(js[0], p.x - field[0], p.z - field[1]);
            h = h.min(floor + 160.0 * 2.2 * (q - 1.0).max(0.0));
            [h.max(base - 6.0).max(floor.min(h)), 0.0]
        })
    }

    /// A plateau of limestone cut along two sets of cracks into sharp blades,
    /// with ways to walk between them that get wider to one side.
    fn blades(&'a self) -> Form<'a> {
        let k = Kind::Blades;
        let deep = (30.0 + 22.0 * self.u(k, 1)) * self.tall;
        let space = [24.0 + 8.0 * self.u(k, 2), 36.0 + 22.0 * self.u(k, 3)];
        let edge = Grid::new(self.half, |x, z| {
            let s = fbm(x / 520.0, z / 520.0, self.seed ^ 0x90, 3, 2.0, 0.42);
            let d = inside(s, -0.12, 0.8) * 520.0;
            // A free way along the river.
            d.min((self.river_d(x, z) - 46.0) * 1.2)
                .clamp(-200.0, 400.0)
        });
        let bend = [3u32, 4].map(|k| {
            Grid::new(self.half, move |x, z| {
                16.0 * gradient_noise(x / 170.0, z / 170.0, self.seed ^ (0x91 << k)).value
            })
        });
        let js = self.geo.joints;
        Box::new(move |p| {
            let (wx, wz) = (p.wx + bend[0].at(p.x, p.z), p.wz + bend[1].at(p.x, p.z));
            let d = edge.at(p.x, p.z);
            // Near the edge most of the rock is gone.
            let open = 1.0 - smoothstep(0.0, 230.0, d);
            let wide = |u: f32| (0.5 + 5.0 * u * u * u) + open * (3.0 + 15.0 * u);
            let a = crack(dot(js[0], wx, wz), space[0], self.seed ^ 0x92, wide);
            let b = crack(dot(js[1], wx, wz), space[1], self.seed ^ 0x93, wide);
            let own = hash01(a.block, b.block, self.seed ^ 0x94);
            let wall = a.wall.min(b.wall).min(d * 0.8);
            // Steep needles, and a few flat ones with a view.
            let high = deep * (0.62 + 0.5 * own) * (1.0 - 0.35 * open);
            let gone = own < 0.3 * open;
            let floor = self.plain.at(p.x, p.z) + 5.0 * smoothstep(0.0, 200.0, d)
                - 2.6 * (1.0 - open) * hash01(a.block, 77, self.seed);
            let rise = if gone {
                0.0
            } else {
                high.min(self.wall(wall, p, 0.0))
            };
            [floor + rise, 0.0]
        })
    }

    /// Long parallel walls of sandstone with floors of sand between them. They
    /// come out of a solid block at one side and get rare at the other.
    fn fins(&'a self) -> Form<'a> {
        let k = Kind::Fins;
        let high = (34.0 + 26.0 * self.u(k, 1)) * self.tall;
        let space = 30.0 + 16.0 * self.u(k, 2);
        let (j, across) = (
            self.geo.joints[0],
            [-self.geo.joints[0][1], self.geo.joints[0][0]],
        );
        let (s, c) = sin_cos(self.u(k, 3) * TAU);
        let thin = Grid::new(self.half, |x, z| {
            let n = fbm(x / 420.0, z / 420.0, self.seed ^ 0xA0, 2, 2.0, 0.5).value;
            let to = (c * x + s * z) / 1100.0 + 1.1 * n + 0.45;
            let free = 1.0 - smoothstep(20.0, 90.0, self.river_d(x, z));
            to.max(1.4 * free).clamp(0.0, 1.5)
        });
        Box::new(move |p| {
            // The fins bend very little along their way.
            let along = dot(j, p.x, p.z);
            let v0 = dot(across, p.x * 0.6 + p.wx * 0.4, p.z * 0.6 + p.wz * 0.4);
            let v = v0 + 40.0 * gradient_noise(along / 520.0, v0 / 700.0, self.seed ^ 0xA1).value;
            let t = thin.at(p.x, p.z);
            let wide = |u: f32| {
                let open = smoothstep(0.05, 1.0, t);
                0.6 + 3.0 * u * u + open * (4.0 + 40.0 * u * u * u)
            };
            let a = crack(v, space, self.seed ^ 0xA2, wide);
            // Each fin breaks here and there, and has its own height.
            let own = a.block * 37 + 5;
            let part = crack(
                along + 97.0 * (own % 11) as f32,
                290.0,
                self.seed ^ own as u32,
                |u| 2.0 + 60.0 * t * u,
            );
            let u = hash01(part.block, own, self.seed ^ 0xA3);
            let gone = u < 0.62 * smoothstep(0.35, 1.3, t);
            let wall = a.wall.min(part.wall);
            // A round top, lower to its ends.
            let end = smoothstep(0.0, 40.0, part.wall);
            let top = high * (0.72 + 0.4 * u) * (0.72 + 0.28 * end) * (1.0 - 0.2 * t);
            let wave = 1.0 + 0.07 * gradient_noise(along / 33.0, u * 9.0, self.seed).value;
            let floor = self.plain.at(p.x, p.z) + 2.0;
            if gone || wall <= 0.0 {
                return [floor, 0.0];
            }
            let y = self.wall(wall, p, 0.5);
            let top = top * wave;
            let k = 0.2 * top;
            let near = (1.0 - (y - top).abs() / k).max(0.0);
            [floor + y.min(top) - 0.25 * k * near * near, 0.0]
        })
    }

    /// Hard flat beds that are nearly gone: table mountains with walls, ledges
    /// and aprons of loose rock.
    fn tables(&'a self) -> Form<'a> {
        let k = Kind::Tables;
        let high = (105.0 + 120.0 * self.u(k, 1)) * self.tall;
        let level = mix(-0.12, 0.3, self.geo.age);
        let size = 430.0 + 180.0 * self.u(k, 2);
        let edge = Grid::new(self.half, |x, z| {
            let s = fbm(x / size, z / size, self.seed ^ 0xB0, 2, 2.1, 0.3);
            let bays = fbm(x / 95.0, z / 95.0, self.seed ^ 0xB4, 3, 2.0, 0.5).value;
            let d = inside(s, level, 0.75) * size + 30.0 * bays;
            d.min(0.8 * (self.river_d(x, z) - 90.0))
                .clamp(-260.0, 420.0)
        });
        // The tops lie at two or three levels.
        let top = Grid::new(self.half, |x, z| {
            let n = gradient_noise(x / 620.0, z / 620.0, self.seed ^ 0xB1).value;
            let m = fbm(x / 130.0, z / 130.0, self.seed ^ 0xB2, 2, 2.0, 0.5).value;
            high * (1.0 + 0.1 * n) + 4.0 * m + 0.03 * dot(self.geo.dip_dir, x, z)
        });
        let js = self.geo.joints;
        let blocks = [0.3 + 0.12 * self.u(k, 3), 0.72 + 0.1 * self.u(k, 4)];
        Box::new(move |p| {
            let d = edge.at(p.wx, p.wz);
            let base = self.plain.at(p.x, p.z);
            if d < -170.0 {
                return [base, 0.12];
            }
            let h = top.at(p.x, p.z);
            // The walls break along the cracks: corners and pillars.
            let (a, b) = (dot(js[0], p.x, p.z) / 24.0, dot(js[1], p.x, p.z) / 17.0);
            let corner = hash01(a.floor() as i32, b.floor() as i32, self.seed ^ 0xB3);
            let e = d + 9.0 * (corner - 0.5);
            let (h1, h2) = (blocks[0] * h, blocks[1] * h);
            // Loose rock, then three walls with a ledge between them.
            let apron = 0.2 * h * smoothstep(-0.45 * h, 0.0, d);
            let w1 = (h1 - 0.2 * h) / WALL;
            let w2 = (h2 - h1) / WALL;
            let ledge = 13.0;
            let wall = profile(
                &[
                    (0.0, 0.0),
                    (w1, h1 - 0.2 * h),
                    (w1 + ledge, h1 - 0.2 * h + 3.0),
                    (w1 + ledge + w2, h2 - 0.2 * h),
                    (w1 + w2 + 2.4 * ledge, h2 - 0.2 * h + 4.0),
                    (w1 + w2 + 2.4 * ledge + (h - h2) / WALL, 0.8 * h),
                ],
                e,
            );
            let gullies = if d < -6.0 { 0.5 } else { 0.0 };
            [base + apron + wall, gullies]
        })
    }

    /// A river that made loops on a plain and then cut down as the plain rose:
    /// a deep canyon that nearly meets itself.
    fn goosenecks(&'a self) -> Form<'a> {
        let k = Kind::Goosenecks;
        let deep = (95.0 + 75.0 * self.u(k, 1)) * self.tall;
        let half_m = 11.0;
        // The canyon is wide at the top: bends grow with its depth.
        let rim = half_m + deep / 1.75;
        let bends = Bends {
            turn: 1.55 + 0.35 * self.u(k, 2),
            wave_m: 3.9 * rim + 130.0,
            room_m: 1.55 * rim,
        };
        let mut line = river(self.half, self.down, 0.0, bends, self.seed ^ 0xC0);
        let long = line.long_m();
        let falls = [
            (
                long * (0.38 + 0.06 * self.u(k, 3)),
                9.0 + 12.0 * self.u(k, 4),
            ),
            (
                long * (0.55 + 0.08 * self.u(k, 5)),
                7.0 + 9.0 * self.u(k, 6),
            ),
        ];
        line.fall(12.0, 0.004, &falls);
        self.flows_in(&line);
        let y0 = 12.0 + 0.004 * long * 0.5 + 16.0;
        let main = Stream::of(line, self.half, half_m);
        // Side canyons come in from the plain, and hang over the river.
        let mut sides = Vec::new();
        for i in 0..5 {
            let u = |s: i32| hash01(i, s, self.seed ^ 0xC1);
            let s = long * (0.24 + 0.12 * i as f32 + 0.06 * u(1));
            let (at, w) = main.line.point(s);
            let turn = if u(2) < 0.5 { 1.0 } else { -1.0 };
            let mut way = [-w[1] * turn, w[0] * turn];
            let mut p = vec![at];
            let mut q = at;
            for n in 0..(12.0 + 14.0 * u(3)) as i32 {
                let (s, c) = sin_cos(0.5 * (hash01(i, 50 + n, self.seed ^ 0xC1) - 0.5) * 1.8);
                way = [way[0] * c - way[1] * s, way[0] * s + way[1] * c];
                q = [q[0] + way[0] * 22.0, q[1] + way[1] * 22.0];
                p.push(q);
            }
            let mut l = Line::new(p);
            let foot = main.line.near(at[0], at[1]).y + 10.0 + 26.0 * u(4);
            let rise = 0.55 * deep / l.long_m();
            for (y, s) in l.y.iter_mut().zip(&l.s) {
                *y = foot + rise * s;
            }
            sides.push(l);
        }
        let smooth = Grid::new(self.half, |x, z| {
            let n = fbm(x / 420.0, z / 420.0, self.seed ^ 0xC2, 3, 2.0, 0.45).value;
            let plain = y0 + deep + 26.0 * n;
            let alcove = 13.0 * fbm(x / 62.0, z / 62.0, self.seed ^ 0xC3, 2, 2.0, 0.5).value;
            let d = main.d.at(x, z);
            // The outer half of the canyon wall is a little less steep.
            let e = (d + alcove * smoothstep(half_m, 50.0, d) - half_m).max(0.0);
            let mut h = main.y.at(x, z) + 1.75 * e;
            for l in &sides {
                let q = l.near(x, z);
                h = h.min(q.y + 2.3 * (q.d - 3.0).max(0.0));
            }
            // A soft way from the wall to the plain.
            let t = (plain - h).clamp(-40.0, 40.0) / 40.0;
            h.min(plain) - 10.0 * (1.0 - t.abs()) * (1.0 - t.abs()) * 0.25
        });
        let (d, y) = (main.d, main.y);
        let lanes = self.lanes();
        // A few flat hills stand on the plain, from a bed that is gone.
        let hills = Grid::new(self.half, |x, z| {
            let s = fbm(x / 300.0, z / 300.0, self.seed ^ 0xC4, 2, 2.0, 0.4);
            let e = inside(s, 0.34, 0.8) * 300.0
                + 10.0 * fbm(x / 50.0, z / 50.0, self.seed, 2, 2.0, 0.5).value;
            e.min(0.7 * (d.at(x, z) - rim - 50.0)).clamp(-60.0, 120.0)
        });
        let butte = 34.0 * self.tall + 20.0 * self.u(k, 7);
        Box::new(move |p| {
            let h = smooth.at(p.wx, p.wz);
            let bed = y.at(p.x, p.z) + 0.4 * (d.at(p.x, p.z) - half_m).max(0.0);
            let cut = self.beds.cut(h, p.x, p.z);
            let far = smoothstep(rim + 4.0, rim + 24.0, d.at(p.x, p.z));
            let e = hills.at(p.wx, p.wz);
            let hill = 0.3 * butte * smoothstep(-30.0, 0.0, e) + (WALL * e).clamp(0.0, 0.7 * butte);
            [cut.max(bed.min(h)) + hill - far * lanes(p), 0.0]
        })
    }

    /// Flow on flow of lava: benches with a cliff at each edge, columns at the
    /// lip, and a pool where the water falls.
    fn lava_stairs(&'a self) -> Form<'a> {
        let k = Kind::LavaStairs;
        let step = (22.0 + 20.0 * self.u(k, 1)) * self.tall;
        let bench = 190.0 + 130.0 * self.u(k, 2);
        let ring = self.u(k, 3) < 0.45;
        let mid = [self.down[0] * 520.0, self.down[1] * 520.0];
        // The number of flows that lie at a place, with the part of the next.
        let count = |x: f32, z: f32| {
            let n = fbm(x / 460.0, z / 460.0, self.seed ^ 0xD0, 3, 2.1, 0.38).value;
            let way = if ring {
                (x - mid[0]).hypot(z - mid[1]) - 160.0
            } else {
                self.half - dot(self.down, x, z)
            };
            (way + 330.0 * n) / bench
        };
        let flows = Grid::new(self.half, count);
        let slope = Grid::new(self.half, |x, z| {
            let g = (count(x + 5.0, z) - count(x - 5.0, z))
                .hypot(count(x, z + 5.0) - count(x, z - 5.0));
            (g / 10.0).clamp(0.25 / bench, 4.0 / bench)
        });
        let pool = Grid::new(self.half, |x, z| {
            gradient_noise(x / 190.0, z / 190.0, self.seed ^ 0xD1).value
        });
        Box::new(move |p| {
            let raw = flows.at(p.wx, p.wz);
            let v = raw.max(0.0);
            let k = v.floor();
            let g = slope.at(p.x, p.z);
            let own = |k: f32| step * (0.7 + 0.6 * hash01(k as i32, 1, self.seed ^ 0xD2));
            let foot: f32 = (0..k as i32).map(|i| own(i as f32)).sum();
            let next = own(k);
            // The way to the wall of the next flow, and from the own lip.
            let up = (1.0 - (v - k)) / g;
            let lip = (v - k) / g;
            // Columns: six-sided steps near the wall and the lip.
            let mut wall = up;
            let mut knob = 0.0;
            if up < next / WALL + 16.0 || lip < 14.0 {
                let c = poly(p.x / 5.2, p.z / 4.6, 0.45, self.seed ^ 0xD3);
                let u = hash01(c.id.0, c.id.1, self.seed ^ 0xD4);
                wall += 5.0 * (u - 0.5);
                knob = 1.6 * u * (1.0 - smoothstep(4.0, 14.0, lip.min(up)));
            }
            let full = next / WALL;
            let rise = next * (1.0 - (wall / full).clamp(0.0, 1.0));
            let loose = 0.16 * next * (1.0 - (up - full) / (0.7 * next)).clamp(0.0, 1.0);
            // The water digs where it lands.
            let dig = smoothstep(0.18, 0.4, pool.at(p.x, p.z))
                * smoothstep(full + 4.0, full + 16.0, up)
                * (1.0 - smoothstep(48.0, 95.0, up))
                * smoothstep(10.0, 40.0, lip);
            let h = 16.0 + foot + 0.022 * lip.min(300.0) + rise.max(loose) - 10.0 * dig + knob
                // Past the last flow the ground still goes down.
                + 6.0 * raw.min(0.0);
            [h, 0.0]
        })
    }

    /// Ice dug one deep round valley and several shallow ones. The shallow ones
    /// now hang high over it, each with a bowl and a small lake at its head.
    fn glacial(&'a self) -> Form<'a> {
        let k = Kind::Glacial;
        let high = (230.0 + 110.0 * self.u(k, 1)) * self.tall.min(1.3);
        let b = Bends {
            turn: 0.42,
            wave_m: 1700.0,
            room_m: 300.0,
        };
        let mut main = river(self.half, self.down, 0.0, b, self.seed ^ 0xE0);
        main.fall(14.0, 0.012, &[]);
        self.flows_in(&main);
        let long = main.long_m();
        // The ice dug deeper where the rock was soft: long lakes behind bars.
        let dug = |s: f32| {
            let t = s / long * 4.0 + self.u(k, 2);
            let c = sin_cos(t * TAU).1;
            -17.0 * smoothstep(-0.2, 0.7, c)
        };
        let floor_m = 62.0 + 34.0 * self.u(k, 3);
        let mut sides: Vec<(Line, [f32; 2], f32, f32)> = Vec::new();
        for i in 0..7 {
            let u = |s: i32| hash01(i, s, self.seed ^ 0xE1);
            let s = long * (0.23 + 0.085 * i as f32 + 0.04 * (u(1) - 0.5));
            let (at, w) = main.point(s);
            let turn = if (i % 2 == 0) == (self.u(k, 4) < 0.5) {
                1.0
            } else {
                -1.0
            };
            // They come in from up the valley.
            let mut way = [-w[1] * turn - 0.45 * w[0], w[0] * turn - 0.45 * w[1]];
            let l = way[0].hypot(way[1]);
            way = [way[0] / l, way[1] / l];
            let mut p = vec![at];
            let mut q = at;
            for n in 0..(17.0 + 9.0 * u(2)) as i32 {
                let (s, c) = sin_cos(0.35 * (hash01(i, 50 + n, self.seed ^ 0xE1) - 0.5));
                way = [way[0] * c - way[1] * s, way[0] * s + way[1] * c];
                q = [q[0] + way[0] * 30.0, q[1] + way[1] * 30.0];
                p.push(q);
            }
            let mut l = Line::new(p);
            let lip = main.near(at[0], at[1]).y + high * (0.24 + 0.3 * u(3));
            for (y, s) in l.y.iter_mut().zip(&l.s) {
                // A rock step half way, and the bowl at the end.
                *y = lip + 0.05 * s + 26.0 * smoothstep(290.0, 320.0, *s);
            }
            let head = l.y[l.y.len() - 1];
            sides.push((l, q, head, 80.0 + 45.0 * u(4)));
        }
        let smooth = Grid::new(self.half, |x, z| {
            // The old land above: sharp ridges.
            let r = ridged(x / 620.0, z / 620.0, self.seed ^ 0xE2, 3, 0.05, 0.75);
            let mut h = 40.0 + high * (0.72 + 0.75 * r);
            // Ice does not dig with a pair of compasses.
            let n = |salt: u32| fbm(x / 170.0, z / 170.0, self.seed ^ salt, 3, 2.0, 0.5).value;
            let (x, z) = (x + 62.0 * n(0xE3), z + 62.0 * n(0xE4));
            let q = main.near(x, z);
            let wall = |d: f32, wide: f32, round: f32, steep: f32| {
                let e = (d - wide).max(0.0);
                // Round at the foot, then a straight steep wall.
                let bend = round * steep;
                if e < bend {
                    e * e / (2.0 * round)
                } else {
                    bend * steep * 0.5 + (e - bend) * steep
                }
            };
            h = h.min(
                q.y + dug(q.s) * (1.0 - smoothstep(0.35, 1.0, q.d / floor_m))
                    + wall(q.d, floor_m, 34.0, 1.95),
            );
            for (l, at, low, r) in &sides {
                let q = l.near(x, z);
                if q.d < 420.0 {
                    h = h.min(q.y + wall(q.d, 24.0, 32.0, 1.5));
                }
                let e = (x - at[0]).hypot(z - at[1]);
                if e < 420.0 {
                    let bowl = -15.0 * smoothstep(1.0, 0.55, e / r);
                    h = h.min(low + bowl + wall(e, *r, 14.0, 2.3));
                }
            }
            h
        });
        let bedded = if self.geo.rock.bedded() { 0.55 } else { 0.25 };
        let line_d = Grid::new(self.half, |x, z| main.near(x, z).d);
        Box::new(move |p| {
            let h = smooth.at(p.wx * 0.6 + p.x * 0.4, p.wz * 0.6 + p.z * 0.4);
            let low = smoothstep(floor_m + 10.0, floor_m + 60.0, line_d.at(p.x, p.z));
            let cut = mix(h, self.beds.cut(h, p.x, p.z), bedded * low);
            [cut, 0.35 * smoothstep(0.75, 1.1, h / (high + 40.0))]
        })
    }

    /// Beds that stand at a slope: long ridges with one gentle and one broken
    /// side, all the same way, and the river cuts through them. Or a dome that
    /// lost its top: the same ridges in rings.
    fn hogbacks(&'a self) -> Form<'a> {
        let k = Kind::Hogbacks;
        let ring = self.u(k, 1) < 0.5;
        let lean = self.geo.dip.clamp(0.34, 0.85);
        let space = 150.0 + 90.0 * self.u(k, 2);
        let d = self.geo.dip_dir;
        let mid = [-d[1] * 210.0, d[0] * 210.0];
        let across = Grid::new(self.half, |x, z| {
            let n = fbm(x / 640.0, z / 640.0, self.seed ^ 0xF0, 3, 2.0, 0.4).value;
            if ring {
                // Longer than wide, like a whale.
                let (a, b) = (
                    dot(d, x - mid[0], z - mid[1]),
                    (x - mid[0]) * d[1] - (z - mid[1]) * d[0],
                );
                (a * a + 0.38 * b * b).sqrt() + 70.0 * n
            } else {
                dot(d, x, z) + 150.0 * n
            }
        });
        let along = Grid::new(self.half, |x, z| {
            fbm(x / 300.0, z / 300.0, self.seed ^ 0xF1, 3, 2.0, 0.5).value
        });
        Box::new(move |p| {
            let v = across.at(p.wx * 0.5 + p.x * 0.5, p.wz * 0.5 + p.z * 0.5) / space;
            // The scarp of each ridge stands at an uneven place.
            let foot = |i: i32| i as f32 + 0.42 * (hash01(i, 2, self.seed ^ 0xF2) - 0.5);
            let mut i = v.floor() as i32;
            if v < foot(i) {
                i -= 1;
            } else if v >= foot(i + 1) {
                i += 1;
            }
            let from = (v - foot(i)) * space;
            let to = (foot(i + 1) - v) * space;
            let wide = from + to;
            let own = hash01(i, 3, self.seed ^ 0xF2);
            // A hard bed makes a high ridge.
            let high = (0.6 * wide * lean).min(105.0) * (0.45 + 0.75 * own) * self.tall;
            let high = high * (1.0 + 0.38 * along.at(p.x, p.z)).max(0.2);
            // From the foot: loose rock, a wall, then the long gentle side.
            let loose = 0.42 * high;
            let back = high - lean * (from - loose / 0.75 - 0.58 * high / 3.8);
            let front = profile(
                &[
                    (0.0, 0.0),
                    (loose / 0.75, loose),
                    (loose / 0.75 + 0.58 * high / 3.8, high),
                    (900.0, high * 1.5),
                ],
                from,
            );
            let floor = self.plain.at(p.x, p.z) + 0.03 * self.river_d(p.x, p.z).min(700.0);
            let h = floor + front.min(back).max(0.0);
            // A narrow gap where the river goes through.
            let gap = self.stream.as_ref().map_or(f32::MAX, |s| {
                s.y.at(p.wx, p.wz) + 3.4 * (s.d.at(p.wx, p.wz) - s.half_m - 7.0).max(0.0)
            });
            [h.min(gap.max(self.plain.at(p.x, p.z))), 0.12]
        })
    }

    /// Land that was pulled apart: strips between straight faults, each at its
    /// own height, with long lakes on the low ones and ramps between them.
    fn grabens(&'a self) -> Form<'a> {
        let k = Kind::Grabens;
        let throw = (82.0 + 66.0 * self.u(k, 1)) * self.tall;
        let space = 200.0 + 110.0 * self.u(k, 2);
        let j = self.geo.joints[0];
        let across = [-j[1], j[0]];
        let lean = 0.05 + 0.1 * self.u(k, 3);
        let seed = self.seed ^ 0x110;
        let lanes = self.lanes();
        Box::new(move |p| {
            let along = dot(j, p.x, p.z);
            let v = dot(across, p.x * 0.45 + p.wx * 0.55, p.z * 0.45 + p.wz * 0.55)
                + 26.0 * gradient_noise(along / 800.0, 1.7, seed).value;
            let at = |i: i32| (i as f32 + 0.6 * (hash01(i, 1, seed) - 0.5)) * space;
            let mut i = (v / space).floor() as i32;
            if v < at(i) {
                i -= 1;
            } else if v >= at(i + 1) {
                i += 1;
            }
            // The height of a strip changes slowly along it: a ramp goes from
            // one strip to the next where the two are level.
            let level = |i: i32| {
                let n = gradient_noise(along / 620.0, i as f32 * 7.31, seed ^ 1).value;
                let odd = if i.rem_euclid(2) == 0 { 0.32 } else { -0.32 };
                let own = hash01(i, 2, seed) - 0.5;
                throw * (0.62 + odd + 0.45 * own + 0.62 * n)
            };
            let (a, b) = (at(i), at(i + 1));
            // Small faults beside the large ones: low steps.
            let small = |v: f32| {
                let c = crack(v, 58.0, seed ^ 3, |_| 0.0);
                let u = hash01(c.block, 5, seed) - 0.5;
                let n = gradient_noise(along / 260.0, c.block as f32 * 3.7, seed ^ 4).value;
                13.0 * u + 16.0 * n
            };
            let own = level(i) + lean * (v - 0.5 * (a + b)) + small(v);
            // The higher side of a fault keeps its edge: the wall and its loose
            // rock stand on the lower side.
            let wall = |other: f32, d: f32| {
                let up = other - own;
                if up <= 0.0 {
                    return own;
                }
                let foot = 0.3 * up;
                let y = if d < (up - foot) / WALL {
                    up - WALL * d
                } else {
                    foot - 0.65 * (d - (up - foot) / WALL)
                };
                own + y.max(0.0)
            };
            let left = level(i - 1) + lean * (a - 0.5 * (a + at(i - 1))) + small(a - 1.0);
            let right = level(i + 1) + lean * (b - 0.5 * (b + at(i + 2))) + small(b + 1.0);
            let h = wall(left, v - a).max(wall(right, b - v));
            let base = 18.0 + 0.7 * (self.plain.at(p.x, p.z) - 14.0);
            if h > own + 1.0 {
                return [base + h, 0.0];
            }
            [base + h - lanes(p), 0.15]
        })
    }

    /// One great flood tore wide channels into flat lava: branches that meet
    /// again, dry falls with deep round lakes, and islands like ships.
    fn coulees(&'a self) -> Form<'a> {
        let k = Kind::Coulees;
        let deep = [
            (38.0 + 20.0 * self.u(k, 1)) * self.tall,
            (30.0 + 18.0 * self.u(k, 2)) * self.tall,
        ];
        let d = self.down;
        let (long, wide) = (760.0, 250.0);
        // A channel is where a stretched noise is near zero.
        let channel = |x: f32, z: f32, salt: u32, part: f32, size: f32| {
            let (a, b) = (dot(d, x, z), x * d[1] - z * d[0]);
            let s = fbm(
                a / (long * size),
                b / (wide * size),
                self.seed ^ salt,
                3,
                2.0,
                0.36,
            );
            let g = (s.dx / (long * size)).hypot(s.dy / (wide * size));
            (part - s.value.abs()) / g.max(0.35 / (wide * size))
        };
        let first = Grid::new(self.half, |x, z| {
            channel(x, z, 0x120, 0.19, 1.0).clamp(-150.0, 150.0)
        });
        let second = Grid::new(self.half, |x, z| {
            let e = channel(x, z, 0x121, 0.15, 0.8);
            e.min(first.at(x, z) - 16.0).clamp(-150.0, 150.0)
        });
        // The holes that the falls dug.
        let mut pits: Vec<([f32; 2], f32)> = Vec::new();
        for i in 0..260 {
            let u = |s: i32| hash01(i, s, self.seed ^ 0x122);
            let at = [
                (u(1) - 0.5) * 1.9 * self.half,
                (u(2) - 0.5) * 1.9 * self.half,
            ];
            let r = 20.0 + 42.0 * u(3) * u(3);
            let e = second.at(at[0], at[1]);
            // At the foot of a wall, and apart.
            let near = e > 0.4 * r && e < 1.2 * r + 18.0;
            let free = pits
                .iter()
                .all(|q| (q.0[0] - at[0]).hypot(q.0[1] - at[1]) > 1.3 * (r + q.1) + 24.0);
            if near && free && pits.len() < 22 {
                pits.push((at, r));
            }
        }
        let find = Finder::new(self.half, pits.iter().map(|p| (p.0, p.1 * 1.3)));
        let js = self.geo.joints;
        let lanes = self.lanes();
        Box::new(move |p| {
            let corner = hash01(
                (dot(js[0], p.x, p.z) / 9.0).floor() as i32,
                (dot(js[1], p.x, p.z) / 8.0).floor() as i32,
                self.seed ^ 0x123,
            ) * 3.4;
            let base = self.plain.at(p.x, p.z);
            // Each wall shows two flows with a ledge.
            let wall = |e: f32, deep: f32| {
                let w = 0.5 * deep / WALL;
                -profile(
                    &[
                        (0.0, 0.0),
                        (w, 0.5 * deep),
                        (w + 7.0, 0.55 * deep),
                        (2.0 * w + 7.0, 0.93 * deep),
                        (2.0 * w + 24.0, deep),
                    ],
                    e,
                )
            };
            let mut h = base + deep[0] + deep[1] + wall(first.at(p.wx, p.wz) + corner, deep[0]);
            h += wall(second.at(p.wx, p.wz) + corner, deep[1]);
            for &i in find.near(p.wx, p.wz) {
                let (at, r) = pits[i as usize];
                let q = (p.wx - at[0]).hypot(p.wz - at[1]) / r;
                h -= 17.0 * smoothstep(1.15, 0.7, q);
            }
            if first.at(p.x, p.z) < -12.0 {
                h -= lanes(p);
            }
            // The flood left waves of gravel on one floor.
            let f = first.at(p.x, p.z);
            if f > 34.0 && second.at(p.x, p.z) < -8.0 {
                let a = dot(d, p.x, p.z) + 14.0 * self.wobble[0].at(p.x, p.z) / 8.0;
                h += 2.4 * smoothstep(34.0, 52.0, f) * (0.5 + 0.5 * sin_cos(a / 46.0 * TAU).0);
            }
            [h, 0.0]
        })
    }

    /// Water that leaves its lime behind builds dams: a valley of lakes, each
    /// one falling into the next.
    fn lake_stair(&'a self) -> Form<'a> {
        let b = Bends {
            turn: 0.62,
            wave_m: 1350.0,
            room_m: 420.0,
        };
        let line = river(self.half, self.down, 0.0, b, self.seed ^ 0x130);
        self.flows_in(&line);
        let main = Stream::of(line, self.half, 9.0);
        // The dams, from the top of the valley.
        let mut dams = vec![0.0f32];
        let mut drops = vec![0.0f32];
        let mut i = 0;
        while dams[dams.len() - 1] < main.line.long_m() {
            let u = |s: i32| hash01(i, s, self.seed ^ 0x131);
            dams.push(dams[dams.len() - 1] + 120.0 + 170.0 * u(1));
            drops.push((5.0 + 24.0 * u(2) * u(2)) * self.tall);
            i += 1;
        }
        let whole: f32 = drops.iter().sum();
        let mut top = vec![16.0 + whole];
        for d in &drops[1..] {
            top.push(top[top.len() - 1] - d);
        }
        // The height of the valley for each way forward: the hills follow it.
        let ahead: Vec<f32> = main
            .line
            .p
            .iter()
            .map(|q| dot(self.down, q[0], q[1]))
            .collect();
        let hill_foot = Grid::new(self.half, |x, z| {
            let k = ahead
                .partition_point(|f| *f < dot(self.down, x, z))
                .min(ahead.len() - 1);
            let i = dams
                .partition_point(|v| *v <= main.line.s[k])
                .clamp(1, dams.len() - 1);
            let t = ((dams[i] - main.line.s[k]) / (dams[i] - dams[i - 1])).clamp(0.0, 1.0);
            mix(top[i.min(top.len() - 1)], top[i - 1], t)
        });
        // Half of the width of the valley floor, and the hills beside it.
        let wide = Grid::new(self.half, |x, z| {
            115.0 + 62.0 * fbm(x / 230.0, z / 230.0, self.seed ^ 0x132, 3, 2.0, 0.5).value
        });
        let hill = Grid::new(self.half, |x, z| {
            let r = fbm(x / 430.0, z / 430.0, self.seed ^ 0x133, 3, 2.0, 0.38).value;
            150.0 * self.tall * (0.62 + 0.75 * r).clamp(0.1, 1.2)
        });
        let bumps = Grid::new(self.half, |x, z| {
            gradient_noise(x / 47.0, z / 47.0, self.seed ^ 0x134).value
        });
        Box::new(move |p| {
            let d = main.d.at(p.x, p.z);
            // The dams bend down the valley in the middle.
            let s = main.s.at(p.x, p.z) + d * d / 420.0 + 0.7 * (p.wx - p.x) + 0.5 * (p.wz - p.z);
            let i = dams.partition_point(|v| *v <= s).clamp(1, dams.len() - 1);
            let (from, to) = (s - dams[i - 1], dams[i] - s);
            let (above, y) = (if i > 1 { top[i - 2] } else { top[0] }, top[i - 1]);
            let half_m = wide.at(p.wx, p.wz);
            let n = bumps.at(p.x, p.z);
            // The floor of the lake, and the dam at its end.
            let deep = (0.55 * (from - 6.0))
                .min(1.1 * (to - 7.0))
                .min(0.32 * (half_m - d))
                .min(12.0 + 6.0 * n);
            let islet = 15.0 * smoothstep(0.45, 0.62, n) * smoothstep(20.0, 60.0, from.min(to));
            let mut h = y - deep.max(-0.5) + islet;
            // The dam is not even: the water finds the low places.
            if to < 9.0 {
                h = y + 0.5 + 1.3 * n.abs();
            }
            // The wall of the dam above, with round knobs of lime.
            let wall = above + 0.4 - 3.4 * (from + 3.0 * n);
            h = h.max(wall.min(above + 0.6 + 1.3 * n.abs()));
            let side = (d - half_m).max(0.0);
            // The hills do not fall at each dam.
            let even =
                top[(i).min(top.len() - 1)] + (y - top[i.min(top.len() - 1)]) * (to / (from + to));
            let y = mix(y, even, smoothstep(6.0, 90.0, side));
            let slope = y + 0.12 * side.min(26.0) + 0.95 * (side - 26.0).max(0.0) + 1.0;
            let bank = slope.min(hill_foot.at(p.x, p.z) + hill.at(p.x, p.z));
            let bank = mix(
                bank,
                self.beds.cut(bank, p.x, p.z),
                smoothstep(30.0, 60.0, side),
            );
            if side > 0.0 {
                h = h.max(bank);
            }
            [h, 0.3 * smoothstep(60.0, 160.0, side)]
        })
    }

    /// A volcano that emptied itself and fell in: a ring wall round a deep lake
    /// with an island, and one gap where the water leaves.
    fn caldera(&'a self) -> Form<'a> {
        let k = Kind::Caldera;
        let r = 400.0 + 60.0 * self.u(k, 1);
        // The zone starts on the rim.
        let (s, c) = sin_cos(self.u(k, 2) * TAU);
        let mid = [c * r, s * r];
        let high = (120.0 + 80.0 * self.u(k, 3)) * self.tall;
        let gap = {
            let (s, c) = sin_cos((self.u(k, 2) + 0.5 + 0.3 * (self.u(k, 4) - 0.5)) * TAU);
            // To the far side: the short way out of the zone.
            [-c, -s]
        };
        let lake = 60.0;
        let mut out = Vec::new();
        for i in 0..60 {
            let t = i as f32 * 24.0;
            let n = 46.0
                * gradient_noise(t / 210.0, 5.5, self.seed ^ 0x140).value
                * smoothstep(0.0, 200.0, t - r);
            out.push([
                mid[0] + gap[0] * t - gap[1] * n,
                mid[1] + gap[1] * t + gap[0] * n,
            ]);
        }
        let mut out = Line::new(out);
        for (y, s) in out.y.iter_mut().zip(&out.s) {
            // Level to the rim, then down, with one more step.
            let past = (s - r - 30.0).max(0.0);
            *y = lake + 30.0 - 0.07 * past - 15.0 * smoothstep(0.0, 9.0, past - 60.0);
        }
        let side = [
            mid[0] + gap[0] * 0.35 * r - gap[1] * 0.75 * r,
            mid[1] + gap[1] * 0.35 * r + gap[0] * 0.75 * r,
        ];
        let island = [
            mid[0] - gap[0] * 0.25 * r - gap[1] * 0.2 * r,
            mid[1] - gap[1] * 0.25 * r + gap[0] * 0.2 * r,
        ];
        let smooth = Grid::new(self.half, |x, z| {
            let n = fbm(x / 150.0, z / 150.0, self.seed ^ 0x144, 3, 2.0, 0.5).value;
            let (dx, dz) = (x - mid[0], z - mid[1]);
            let far = dx.hypot(dz);
            let (ux, uz) = (dx / far.max(1.0), dz / far.max(1.0));
            let own = r
                * (1.0
                    + 0.16 * fbm(ux * 1.5 + 9.0, uz * 1.5, self.seed ^ 0x141, 3, 2.0, 0.55).value);
            let rim = lake
                + high
                    * (1.0
                        + 0.3 * gradient_noise(ux * 1.2, uz * 1.2 + 4.0, self.seed ^ 0x142).value);
            let two = (x - side[0]).hypot(z - side[1]) - 0.62 * r;
            let out_m = (far - own).min(two) + 26.0 * n;
            let mut h = if out_m > 0.0 {
                // The outside: steep near the rim, then flat.
                let t = (out_m / 900.0).min(1.0);
                22.0 + (rim - 22.0) * (1.0 - t) * (1.0 - t) * (1.0 - t)
            } else {
                // A wall, a shelf of fallen rock, and the deep floor.
                let e = -out_m;
                let shelf = 24.0
                    + 26.0
                        * gradient_noise(ux * 3.0, uz * 3.0, self.seed ^ 0x143)
                            .value
                            .max(0.0);
                let wall = rim - 1.9 * e;
                let low = lake + shelf - 0.42 * (e - 0.5 * high);
                wall.max(low).max(lake - 46.0).min(rim)
            };
            let q = (x - island[0]).hypot(z - island[1]);
            let q = q * (1.0 + 0.35 * n);
            let cone = lake - 40.0 + (125.0 + 40.0 * self.u(k, 5)) - 0.55 * q;
            let bowl = lake + 34.0 + 0.9 * (q - 20.0).max(0.0);
            h = h.max(cone.min(bowl));
            let g = out.near(x, z);
            h.min(g.y + 1.5 * (g.d - 9.0).max(0.0))
        });
        Box::new(move |p| {
            let h = smooth.at(p.wx, p.wz);
            let far = (p.x - mid[0]).hypot(p.z - mid[1]);
            let near = far.min((p.x - side[0]).hypot(p.z - side[1]) + 0.38 * r);
            let inner = 1.0 - smoothstep(r * 1.02, r * 1.1, near);
            let cut = mix(
                h,
                self.beds.cut(h, p.x, p.z),
                0.85 * inner * smoothstep(0.45, 0.6, far / r),
            );
            [cut, 0.75 * (1.0 - inner)]
        })
    }

    /// Bare domes of granite: smooth at the top, steep at the foot, with skins
    /// of rock that slid off. Some are cut in half along a crack.
    fn domes(&'a self) -> Form<'a> {
        let k = Kind::Domes;
        const CELL: f32 = 265.0;
        let n = (self.half / CELL) as i32 + 1;
        struct Dome {
            at: [f32; 2],
            r: [f32; 2],
            way: [f32; 2],
            high: f32,
            /// The way to the flat side, if it has one.
            cut: Option<f32>,
            seed: u32,
        }
        let mut all: Vec<Dome> = Vec::new();
        for i in -n..=n {
            for j in -n..=n {
                let u = |s: u32| hash01(i, j, self.seed ^ s.wrapping_mul(0x9E37_79B9));
                let at = [
                    (i as f32 + 0.8 * (u(1) - 0.5)) * CELL,
                    (j as f32 + 0.8 * (u(2) - 0.5)) * CELL,
                ];
                let r = 62.0 + 150.0 * u(3) * u(3) + 40.0 * self.u(k, 1);
                if u(4) > 0.86 || self.river_d(at[0], at[1]) < 0.72 * r + 24.0 {
                    continue;
                }
                let long = 1.0 + 0.8 * u(5);
                all.push(Dome {
                    at,
                    r: [r * long, r],
                    way: self.geo.joints[usize::from(u(6) < 0.5)],
                    high: r * (0.62 + 0.55 * u(7)) * self.tall,
                    cut: (u(8) < 0.36).then(|| (0.05 + 0.4 * u(9)) * r),
                    seed: (u(10) * 9e6) as u32,
                });
            }
        }
        let find = Finder::new(self.half, all.iter().map(|d| (d.at, d.r[0] * 1.04 + 12.0)));
        let lanes = self.lanes();
        let ground = Grid::new(self.half, |x, z| {
            let n = fbm(x / 190.0, z / 190.0, self.seed ^ 0x150, 2, 2.0, 0.5).value;
            let far = smoothstep(26.0, 90.0, self.river_d(x, z));
            self.plain.at(x, z) + far * (13.0 * n - 2.0)
        });
        Box::new(move |p| {
            let base = ground.at(p.x, p.z);
            let mut over = 0.0f32;
            for &i in find.near(p.x, p.z) {
                let m = &all[i as usize];
                let (x, z) = (p.x * 0.75 + p.wx * 0.25, p.z * 0.75 + p.wz * 0.25);
                let (dx, dz) = (x - m.at[0], z - m.at[1]);
                let (a, b) = (dot(m.way, dx, dz), dx * m.way[1] - dz * m.way[0]);
                let q = (a * a / (m.r[0] * m.r[0]) + b * b / (m.r[1] * m.r[1])).sqrt();
                if q >= 1.0 {
                    continue;
                }
                let round = m.high * (1.0 - q * q * q.sqrt()).sqrt();
                let mut h = round.min(WALL * 0.8 * (1.0 - q) * m.r[1]);
                // The skins: rings with a small step, broken by the noise.
                let ring = q * 7.0 + 1.3 * gradient_noise(dx / 46.0, dz / 46.0, m.seed).value;
                let t = ring - ring.floor();
                h += 6.0
                    * (t.min((1.0 - t) * 14.0) - 0.45)
                    * smoothstep(0.25, 0.45, q)
                    * smoothstep(1.0, 0.85, q);
                if let Some(cut) = m.cut {
                    let edge = cut + 7.0 * (hash01((a / 13.0).floor() as i32, 3, m.seed) - 0.5);
                    h = h.min(
                        self.wall(edge - b, p, 0.5)
                            .max(0.12 * m.high * (1.0 - (b - edge) / 40.0).clamp(0.0, 1.0)),
                    );
                }
                over = over.max(h);
            }
            if over > 14.0 {
                over -= 0.8 * lanes(p) * smoothstep(14.0, 30.0, over);
            }
            [base + over, 0.0]
        })
    }

    /// Soft mud under a thin hard cap: a high plain that ends in a wild edge of
    /// gullies, and capped hills that were left behind.
    fn badlands(&'a self) -> Form<'a> {
        let k = Kind::Badlands;
        let high = (62.0 + 44.0 * self.u(k, 1)) * self.tall;
        let edge = Grid::new(self.half, |x, z| {
            let s = fbm(x / 560.0, z / 560.0, self.seed ^ 0x160, 2, 2.2, 0.35);
            let bays = fbm(x / 120.0, z / 120.0, self.seed ^ 0x163, 3, 2.0, 0.5).value;
            let d = inside(s, 0.05, 0.8) * 560.0 + 52.0 * bays;
            d.min(0.9 * (self.river_d(x, z) - 60.0))
                .clamp(-260.0, 260.0)
        });
        const CELL: f32 = 74.0;
        Box::new(move |p| {
            let d = edge.at(p.wx, p.wz);
            let base = self.plain.at(p.x, p.z);
            let slope =
                high * (0.5 * smoothstep(-130.0, 60.0, d) + 0.5 * smoothstep(20.0, 60.0, d));
            // Hills with a cap, in front of the edge.
            let mut hill = 0.0;
            if d < 30.0 && d > -190.0 {
                let c = poly(p.wx / CELL, p.wz / CELL, 0.8, self.seed ^ 0x161);
                let own = hash01(c.id.0, c.id.1, self.seed ^ 0x162);
                if own < 0.55 {
                    let r = c.from[0].hypot(c.from[1]) * CELL;
                    let cap = 5.0 + 9.0 * own;
                    let y = high * (0.3 + 0.8 * own);
                    hill = if r < cap {
                        y
                    } else {
                        (y - 5.0 - 1.35 * (r - cap))
                            .min(y - WALL * (r - cap))
                            .max(y - 6.0 - 1.35 * (r - cap))
                    };
                }
            }
            let top = smoothstep(80.0, 120.0, d);
            let foot = smoothstep(-150.0, -60.0, d);
            [
                base + slope.max(hill),
                mix(0.05, 0.62, foot) * (1.0 - 0.9 * top),
            ]
        })
    }

    /// High flat land cut along its cracks into a maze of canyons, and the
    /// canyons stand under water.
    fn maze(&'a self) -> Form<'a> {
        let k = Kind::Maze;
        let deep = (72.0 + 46.0 * self.u(k, 1)) * self.tall;
        let space = [120.0 + 60.0 * self.u(k, 2), 150.0 + 80.0 * self.u(k, 3)];
        let js = self.geo.joints;
        let bend = [5u32, 6].map(|k| {
            Grid::new(self.half, move |x, z| {
                42.0 * gradient_noise(x / 380.0, z / 380.0, self.seed ^ (0x171 << k)).value
            })
        });
        // The whole land is a wide low bowl, so the water stays.
        let top = Grid::new(self.half, |x, z| {
            let n = fbm(x / 340.0, z / 340.0, self.seed ^ 0x170, 3, 2.0, 0.5).value;
            deep + 17.0 * n
        });
        // The canyons end before the edge of the zone, so the water stays in.
        let shut = Grid::new(self.half, |x, z| {
            let n = fbm(x / 210.0, z / 210.0, self.seed ^ 0x176, 3, 2.0, 0.5).value;
            let far = x.hypot(z) / self.half * (1.0 + 0.1 * n) + 0.16 * n;
            520.0 * (0.86 - far)
        });
        Box::new(move |p| {
            let (wx, wz) = (p.wx + bend[0].at(p.x, p.z), p.wz + bend[1].at(p.x, p.z));
            let (u, v) = (dot(js[0], wx, wz), dot(js[1], wx, wz));
            // A canyon is wide at one place and narrow at the next.
            let swell =
                1.0 + 0.75 * gradient_noise(p.x / 150.0, p.z / 150.0, self.seed ^ 0x177).value;
            let a = crack(u, space[0], self.seed ^ 0x172, |r| {
                (6.0 + 22.0 * r * r) * swell
            });
            let b = crack(v, space[1], self.seed ^ 0x173, |r| {
                (5.0 + 30.0 * r * r) * swell
            });
            // Some parts of a canyon never opened: dead ends.
            let shut_a = hash01(a.line, b.block, self.seed ^ 0x178) < 0.2;
            let shut_b = hash01(a.block, b.line, self.seed ^ 0x179) < 0.2;
            let wall_a = if shut_a {
                a.wall.max(b.wall.min(9.0))
            } else {
                a.wall
            };
            let wall_b = if shut_b {
                b.wall.max(a.wall.min(9.0))
            } else {
                b.wall
            };
            // Thin side cracks cut the blocks, but not to the water.
            let c = crack(u + 31.0, space[0] * 0.5, self.seed ^ 0x174, |r| {
                1.0 + 4.0 * r
            });
            let own = hash01(a.block, b.block, self.seed ^ 0x175);
            let all = top.at(p.x, p.z);
            let wall = wall_a.min(wall_b).max(-shut.at(p.x, p.z));
            let high = all * (0.8 + 0.3 * own);
            // Some blocks are gone: a wide bay with a low island.
            let bay = own < 0.1 && shut.at(p.x, p.z) > 90.0;
            let high = if bay { 0.36 * deep } else { high };
            let cleft = 0.55 * high + WALL * c.wall.max(0.0);
            let smooth = 3.6 * wall.max(0.0);
            let h = self
                .beds
                .cut(smooth, p.x, p.z)
                .max(0.0)
                .min(high)
                .min(cleft.max(0.0));
            [12.0 + h, 0.0]
        })
    }

    /// The ground fell in: round deep lakes with high rims, each with its own
    /// water level.
    fn rims(&'a self) -> Form<'a> {
        struct Bowl {
            at: [f32; 2],
            r: f32,
            deep: f32,
            rim: f32,
            seed: u32,
        }
        let mut all: Vec<Bowl> = Vec::new();
        for i in 0..240 {
            let u = |s: i32| hash01(i, s, self.seed ^ 0x180);
            let r = if all.len() < 4 {
                130.0 + 95.0 * u(3)
            } else {
                34.0 + 95.0 * u(3) * u(3)
            };
            let at = [
                (u(1) - 0.5) * 1.75 * self.half,
                (u(2) - 0.5) * 1.75 * self.half,
            ];
            // Two of them can touch, and then share a wall.
            let free = all
                .iter()
                .all(|q| (q.at[0] - at[0]).hypot(q.at[1] - at[1]) > 1.02 * (r + q.r) + 12.0);
            if free && at[0].hypot(at[1]) > r + 40.0 && all.len() < 17 {
                all.push(Bowl {
                    at,
                    r,
                    deep: (0.3 + 0.35 * u(4)) * r.min(120.0) + 12.0,
                    rim: (12.0 + 34.0 * u(5)) * self.tall * (r / 110.0).clamp(0.6, 1.2),
                    seed: (u(6) * 9e6) as u32,
                });
            }
        }
        let find = Finder::new(
            self.half,
            all.iter().map(|b| (b.at, 1.3 * b.r + 3.2 * b.rim + 20.0)),
        );
        let ground = Grid::new(self.half, |x, z| {
            let n = fbm(x / 300.0, z / 300.0, self.seed ^ 0x181, 3, 2.0, 0.5).value;
            self.plain.at(x, z) + 45.0 + 22.0 * n
        });
        Box::new(move |p| {
            let base = ground.at(p.x, p.z);
            let (mut up, mut low) = (0.0f32, f32::MAX);
            for &i in find.near(p.x, p.z) {
                let b = &all[i as usize];
                let (dx, dz) = (p.wx - b.at[0], p.wz - b.at[1]);
                let far = dx.hypot(dz);
                let (ux, uz) = (dx / far.max(1.0), dz / far.max(1.0));
                let own =
                    b.r * (1.0 + 0.2 * gradient_noise(ux * 1.7 + 3.0, uz * 1.7, b.seed).value);
                let m = far - own;
                let mid = ground.at(b.at[0], b.at[1]);
                let lip =
                    b.rim * (1.0 + 0.3 * gradient_noise(ux * 2.6, uz * 2.6 + 8.0, b.seed).value);
                // Outside, the rim goes down gently. Inside is a wall.
                let out = lip * (1.0 - (m / (2.7 * b.rim)).clamp(0.0, 1.0)).powi(2);
                up = up.max(mix(out, out + (mid - base), 1.0 - smoothstep(0.0, 60.0, m)));
                if m < 0.0 {
                    let wall = mid + lip + 2.9 * m;
                    let floor = mid - b.deep + 0.16 * (m + 0.5 * own).max(-20.0);
                    low = low.min(self.beds.cut(wall, p.x, p.z).max(floor));
                }
            }
            [(base + up).min(low), 0.18]
        })
    }

    /// A plateau that lost what held it up: flat blocks, tilted and pushed
    /// apart. They fit like a puzzle at one side and are islands at the other.
    fn chaos(&'a self) -> Form<'a> {
        let k = Kind::Chaos;
        let cell = 105.0 + 45.0 * self.u(k, 1);
        let high = (62.0 + 40.0 * self.u(k, 2)) * self.tall;
        let js = self.geo.joints;
        let (s, c) = sin_cos(self.u(k, 3) * TAU);
        let apart = Grid::new(self.half, |x, z| {
            let n = fbm(x / 480.0, z / 480.0, self.seed ^ 0x190, 2, 2.0, 0.5).value;
            ((c * x + s * z) / 1500.0 + 0.45 + 0.5 * n).clamp(0.0, 1.0)
        });
        let floor = Grid::new(self.half, |x, z| {
            let n = fbm(x / 210.0, z / 210.0, self.seed ^ 0x191, 3, 2.0, 0.5).value;
            26.0 + 13.0 * n
        });
        Box::new(move |p| {
            let (x, z) = (p.x * 0.55 + p.wx * 0.45, p.z * 0.55 + p.wz * 0.45);
            let (u, v) = (dot(js[0], x, z) / cell, dot(js[1], x, z) / (cell * 1.2));
            let c = poly(u, v, 0.8, self.seed ^ 0x192);
            let own = |s: u32| hash01(c.id.0, c.id.1, self.seed ^ s);
            let t = apart.at(p.x, p.z);
            let gap = 3.0 + 46.0 * t * t * (0.5 + 0.8 * own(0x193));
            let wall = c.edge * cell - 0.5 * gap;
            // The blocks lean more where they are free.
            let lean = 0.1 + 0.42 * t;
            let (lu, lv) = (own(0x194) - 0.5, own(0x195) - 0.5);
            let tilt = lean * cell * (lu * c.from[0] + lv * c.from[1]);
            let sunk = high * 0.75 * t * own(0x196);
            let base = floor.at(p.x, p.z);
            let gone = own(0x197) < 0.35 * t * t;
            let top = 26.0 + high - sunk + tilt * 1.6;
            // A step in the wall where a slab broke away.
            let slab = if own(0x198) < 0.5 { 6.0 } else { 0.0 };
            let foot = base + 0.12 * high * (1.0 + wall / 16.0).clamp(0.0, 1.0);
            let y = foot + self.wall(wall, p, 0.8);
            let half_way = foot + 0.5 * (top - foot);
            let y = if y > half_way {
                (y - WALL * slab).max(half_way)
            } else {
                y
            };
            [
                if gone {
                    base
                } else {
                    y.min(top).max(foot.min(base + 9.0))
                },
                0.0,
            ]
        })
    }

    /// Old rivers left hard beds, and the wind took the soft land round them:
    /// winding walls with a flat road on top.
    fn inverted(&'a self) -> Form<'a> {
        let k = Kind::Inverted;
        let high = (27.0 + 22.0 * self.u(k, 1)) * self.tall;
        let b = Bends {
            turn: 1.25,
            wave_m: 560.0,
            room_m: 120.0,
        };
        let mut lines = vec![river(self.half, self.down, 0.0, b, self.seed ^ 0x1A0)];
        let long = lines[0].long_m();
        for i in 0..5 {
            let u = |s: i32| hash01(i, s, self.seed ^ 0x1A1);
            let (at, w) = lines[0].point(long * (0.2 + 0.14 * i as f32 + 0.08 * u(1)));
            let turn = if i % 2 == 0 { 1.0 } else { -1.0 };
            let mut way = [-w[1] * turn, w[0] * turn];
            let (mut p, mut q) = (vec![at], at);
            for n in 0..34 {
                let a = 0.38 * sin_cos(n as f32 * 0.55 + 6.0 * u(2)).0;
                let (s, c) = sin_cos(a);
                way = [way[0] * c - way[1] * s, way[0] * s + way[1] * c];
                q = [q[0] + way[0] * 24.0, q[1] + way[1] * 24.0];
                p.push(q);
            }
            lines.push(Line::new(p));
        }
        let d = Grid::new(self.half, |x, z| {
            // The side beds are narrower.
            lines
                .iter()
                .enumerate()
                .map(|(i, l)| l.near(x, z).d + if i > 0 { 6.0 } else { 0.0 })
                .fold(9e3, f32::min)
        });
        // Here and there the bed broke.
        let whole = Grid::new(self.half, |x, z| {
            let n = gradient_noise(x / 92.0, z / 92.0, self.seed ^ 0x1A2).value;
            smoothstep(0.62, 0.48, n)
        });
        let ground = Grid::new(self.half, |x, z| {
            let n = fbm(x / 240.0, z / 240.0, self.seed ^ 0x1A3, 3, 2.0, 0.5).value;
            self.plain.at(x, z) + 12.0 * n
        });
        let half_m = 13.0 + 7.0 * self.u(k, 2);
        Box::new(move |p| {
            let base = ground.at(p.x, p.z);
            let e = d.at(p.wx, p.wz) - half_m;
            // The hard bed is a wall, and the soft rock under it a slope.
            let cap = 0.55 * high;
            let up = if e < 0.0 {
                high
            } else {
                (high - WALL * e)
                    .max((high - cap) - 0.72 * (e - cap / WALL))
                    .max(0.0)
            };
            let up = up.min(mix(0.3 * high, high, whole.at(p.x, p.z)));
            let level = self.plain.at(p.x, p.z);
            [mix(base, level, (up / high).clamp(0.0, 1.0)) + up, 0.12]
        })
    }

    /// The wind blew one way for ages: hulls like ships in rows, with pools
    /// between them.
    fn yardangs(&'a self) -> Form<'a> {
        let k = Kind::Yardangs;
        let w = self.down;
        let row = 84.0 + 40.0 * self.u(k, 1);
        let tall = (34.0 + 26.0 * self.u(k, 2)) * self.tall;
        // At (along and across), half of the length and width, height.
        let mut all: Vec<([f32; 2], [f32; 2], f32)> = Vec::new();
        let n = (1.45 * self.half / row) as i32;
        for j in -n..=n {
            let mut a = -1.45 * self.half + 300.0 * hash01(j, 1, self.seed ^ 0x1B0);
            let mut i = 0;
            while a < 1.45 * self.half {
                let u = |s: i32| hash01(j * 1000 + i, s, self.seed ^ 0x1B1);
                let half_l = 60.0 + 230.0 * u(1) * u(1);
                let half_w = (half_l * 0.26).clamp(17.0, 0.56 * row);
                let across = (j as f32 + 0.4 * (u(2) - 0.5)) * row;
                let at = [
                    w[0] * (a + half_l) - w[1] * across,
                    w[1] * (a + half_l) + w[0] * across,
                ];
                let group = gradient_noise(at[0] / 420.0, at[1] / 420.0, self.seed ^ 0x1B2).value;
                if u(3) < 0.8 + 0.7 * group {
                    let high =
                        tall * (0.45 + 0.9 * u(4)) * (0.6 + half_w / row) * (1.0 + 0.4 * group);
                    all.push((at, [half_l, half_w], high));
                }
                a += 2.0 * half_l + 14.0 + 60.0 * u(5);
                i += 1;
            }
        }
        let find = Finder::new(self.half, all.iter().map(|h| (h.0, h.1[0] * 1.05)));
        let ground = Grid::new(self.half, |x, z| {
            let (a, b) = (dot(w, x, z), x * w[1] - z * w[0]);
            // Long shallow hollows down the wind hold water.
            let n = fbm(a / 520.0, b / 150.0, self.seed ^ 0x1B3, 2, 2.0, 0.5).value;
            self.plain.at(x, z) + 9.5 * n
        });
        Box::new(move |p| {
            let mut up = 0.0f32;
            for &i in find.near(p.x, p.z) {
                let (at, r, high) = all[i as usize];
                let (x, z) = (p.x * 0.5 + p.wx * 0.5, p.z * 0.5 + p.wz * 0.5);
                let (dx, dz) = (x - at[0], z - at[1]);
                let (a, b) = (dot(w, dx, dz) / r[0], (dx * w[1] - dz * w[0]).abs());
                if a.abs() >= 1.0 {
                    continue;
                }
                // Blunt to the wind, thin at the lee end.
                let hull = if a < -0.45 {
                    let t = (a + 0.45) / 0.55;
                    (1.0 - t * t).sqrt()
                } else {
                    let t = (a + 0.45) / 1.45;
                    1.0 - t * t
                };
                let side = (r[1] * hull - b).min(r[0] * (1.0 + a));
                // The top goes down to the lee end, like the back of a whale.
                let top = high * (1.0 - 0.75 * ((a + 0.6) / 1.6).max(0.0).powi(2));
                up = up.max((3.4 * side).min(top));
            }
            [ground.at(p.x, p.z) + up, 0.0]
        })
    }

    /// Ice that cracked again and again: double ridges with a trench between
    /// them, the young ones over the old ones. They shut in lakes.
    fn ridges(&'a self) -> Form<'a> {
        let k = Kind::Ridges;
        let n = 9 + (6.0 * self.u(k, 1)) as i32;
        // Each one is a part of a wide circle: middle, radius, half width, height.
        let mut all: Vec<([f32; 2], f32, f32, f32)> = Vec::new();
        for i in 0..n {
            let u = |s: i32| hash01(i, s, self.seed ^ 0x1C0);
            let (s, c) = sin_cos((0.32 * (i % 3) as f32 + 0.12 * u(1) + self.u(k, 2)) * TAU);
            let far = 1500.0 + 4200.0 * u(2);
            let past = (u(3) - 0.5) * 1.5 * self.half;
            let wide = 17.0 + 30.0 * u(4) * u(4) + 6.0;
            all.push((
                [c * (far + past), s * (far + past)],
                far,
                wide,
                (0.85 + 0.35 * u(5)) * wide * self.tall,
            ));
        }
        // Loose plates that turned and froze again.
        let plates = Grid::new(self.half, |x, z| {
            fbm(x / 520.0, z / 520.0, self.seed ^ 0x1C1, 2, 2.0, 0.5).value
        });
        let smooth = Grid::new(self.half, |x, z| {
            let mut h = 0.0f32;
            for (at, far, wide, high) in &all {
                let own =
                    10.0 * gradient_noise(x / 260.0, z / 260.0, self.seed ^ (*far as u32)).value;
                let d = ((x - at[0]).hypot(z - at[1]) - far + own).abs() / wide;
                if d > 3.2 {
                    continue;
                }
                let along =
                    1.0 + 0.32 * gradient_noise(x / 190.0, z / 190.0, self.seed ^ 0x1C2).value;
                let high = high * along;
                // Two crests at 1, a trench between, long outer sides.
                let y = if d < 1.0 {
                    0.12 + 0.88 * d
                } else {
                    1.0 - (d - 1.0) / 1.35
                };
                let y = high * y.max(0.0);
                // The young ridge breaks the old one.
                h = mix(h.max(y), y, 1.0 - smoothstep(0.8, 1.5, d));
            }
            self.plain.at(x, z) + h
        });
        Box::new(move |p| {
            let h = smooth.at(p.x, p.z);
            let t = plates.at(p.x, p.z);
            if t < 0.22 {
                return [h, 0.16];
            }
            let c = poly(p.wx / 74.0, p.wz / 66.0, 0.85, self.seed ^ 0x1C3);
            let own = |s: u32| hash01(c.id.0, c.id.1, self.seed ^ s);
            let base = self.plain.at(p.x, p.z);
            let lean = 34.0 * ((own(1) - 0.5) * c.from[0] + (own(2) - 0.5) * c.from[1]);
            let top = 8.0 + 26.0 * own(3) + lean;
            let y = base + top.min(4.0 * (c.edge * 66.0 - 5.0)).max(-5.0);
            [mix(h, y.max(base - 5.0), smoothstep(0.22, 0.25, t)), 0.0]
        })
    }
}

impl Stream {
    pub fn of(line: Line, half: f32, half_m: f32) -> Self {
        // One look for each cell gives the three maps.
        let all = Grid::new(half, |_, _| 0.0);
        let n = all.data.len();
        let side = (n as f32).sqrt().round() as usize;
        let reach = (side - 1) as f32 * 0.5 * super::tools::CELL_M;
        use rayon::prelude::*;
        let near: Vec<super::tools::Near> = (0..n)
            .into_par_iter()
            .map(|i| {
                let at = |k: usize| k as f32 * super::tools::CELL_M - reach;
                line.near(at(i % side), at(i / side))
            })
            .collect();
        let map = |f: &dyn Fn(&super::tools::Near) -> f32| {
            let mut g = all.clone();
            for (v, q) in g.data.iter_mut().zip(&near) {
                *v = f(q);
            }
            g
        };
        Self {
            d: map(&|q| q.d),
            s: map(&|q| q.s),
            y: map(&|q| q.y),
            line,
            half_m,
        }
    }
}
