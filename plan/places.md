# Places

Mikey, 2026-12-27: "it would be cool if I could hypothetically show you an
image of some place like the grand canyon or the rocky mountains or Niagra
falls [...] and then you could pull up a seed that would have generated
something like that already". And: "Why would it need to be scaled down? We want
all sorts of types of scales. The only thing that is limited a bit is the play
area".

No seed is made for a place. The rules make the places, and a finder looks for
them.

## The finder

- `tools/find-place.sh grand-canyon` looks at 200 seeds and prints the nearest
  six, with each number and how far it is off. `tools/find-place.sh list` gives
  the names. More seeds: `tools/find-place.sh grand-canyon 200 600`.
- `views` at the end also prints where to stand in the best three
  (`rust/worldgen/src/vista.rs`): `tools/find-place.sh grand-canyon 0 200 views`.
  Give that line to the look tour as `--at`.
- A colour counts too: `colour=red`. The names are in `measure.rs`.
- For a picture, write its numbers down as in `tools/places.txt`: relief, wall,
  steep, flat, benches, tops, spacing, water, lake, fall, fall_width,
  river_width. `rust/worldgen/src/measure.rs` says what each one is.
- To see which places are still missing, run the example `find_place` with
  `0 200 places=../tools/places.txt`. It gives the best seed of each place, the
  worst place last.
- It looks at the bare ground of each seed first, and then builds the 24
  nearest zones with their water. There is no rendering.

## The ground close by

The height map has one sample for each metre. `rust/worldgen/src/ground_relief.rs`
holds the shape between the samples, from 0.3 to 3 m, and the rock makes it: mud
plates that curl up, salt ridges, thin steps of sandstone, deep clefts between
blocks of limestone, lumps of old lava, cups in ice. The terrain shader moves the
ground near the eye down by it, up to 0.36 m, and never up. So the collision stays
as it was, and the drawn bear goes down with the ground (`BfTerrain::relief_under`).
A cliff near the eye has it too. Cave walls and far ground have it as light only.
Hard rock splits along long straight joints with short ones between them, and in
parts it is whole. Only mud, salt and lava have cells. Turf hides most of it.

## Rock that stands out

A height map has one height for each place, so it has no overhang.
`rust/worldgen/src/rocks/lintel.rs` adds the rock that hangs out:

- **Outcrops:** the bare rock round the cave mouths on steep slopes, with a hard part over the way
  in and more rock at one side than at the other.
- **Shelves:** up to 260 in a world, on faces of 48 degrees and more, 8 m high. A
  hard bed stands out, and the bear can stand on it. Where the cliff stands in a
  lake or the sea, the shelf is the roof of a notch about 1 m over the water, and
  the bear can swim in under it.

- **Banks of a fall:** the hard bed that holds the river up goes on at both sides
  of each leap, with a broken edge (`beside_falls`).

An outcrop is the face of the hill itself, moved out, so it has the form of its
slope. `outcrop.gdshader` gives it the layers and the cracks of that hill. (Rock
forms put on a slope looked like a wall that somebody had built.)

## Falls and cliffs (2026-12-31)

- `leap_widths` in `fall_site.rs`: a brink is a notch that the water wore. The
  water leaves it in a narrow jet, spreads on the rock under it, and the next
  notch gathers it again. The ground, the river and the sheet read the same width.
- Between two steps of a fall the water stays white (`waterfall_mesh.rs`).
- `hollow_light` in `ground_relief.rs`: the back of a gully and the foot of a ledge
  are dark on a cliff, and an edge is light. Rock at the water is dark and wet.
- The blocks of the ground lie at different heights, with a step between them. A
  dark line round each block looked like a drawing.

## Valleys (2026-12-31)

- `landform/valleys.rs`: rain cuts one net of valleys into each land of rock
  (stream power, with hard and soft layers). Large rivers get a flat floor.
- `landform/benches.rs`: a slope turns into cliffs with level ground between them.
  Low steps on each hillside hid its shape, so `cliffs.rs` works on walls only.

## Large caves (2026-12-31)

- `caves/kinds/fallen.rs`: where ways of two or three levels pass close to each
  other, the rock between them falls. The room has balconies, a ledge from level
  to level, a hill of blocks, a lake and in some a hole up to the day.
- `Form` in `caves/kinds/dig.rs`: each 14 to 36 m of a passage has a form of its
  own (keyhole, low slot, crack, gallery, a dip with water). The rock says which.
- `--example relief` shows the shape of a land from above. `--example fallen` lists
  the fallen rooms and draws cuts through them.

## River caves (2027-01-01)

- `caves/kinds/river.rs`: a river takes the short way through a hill, from a wall
  on one side to a wall on the other. One cave has the water from mouth to mouth,
  halls where it was slow, and dry ledges over it. A world has one or two.
- No cave mesh comes nearer to open air than 1.8 m, but for the mouths
  (`keep_the_crust` in `cave_mesh.rs`).
- A great canyon has one river with one bed from side to side (`open_way` in
  `landform/valleys.rs`). Its walls have ledges and side canyons.
- A river that ends on dry ground gets a winding bed down to the lake or the
  river below it (`river_ends.rs`), and a basin that a river reaches holds a lake.
  A river starts in a round spring pool, and its banks are uneven.
- A river cave is narrow where a hard band crosses it, and opens into halls
  with a lake or a stream below ledges (`caves/kinds/river.rs`). Old river beds
  are balconies in the wall. Two river caves keep apart.
- The river cuts a trench in the floor. It winds from wall to wall, and the old
  floor stays as shelves. One cave has one colour of water.
- The trench has levels. Where it goes up a step of 2 to 4 m, the river falls into
  a pool (`river_down` in `cave_water.rs`).
- Soft beds make ledges in the walls. They are level, and the river goes down, so
  the bear walks out on one and ends high over the water.
- In a high hall the roof came down in places, in blocks as large as a car.
- Water in a cave stops before an opening in a wall, and does not hang there.

## Rock with no layers (2027-01-02)

Granite, marble and quartzite have no beds. Cracks cut them in slabs.

- `landform/facets.rs` cuts a steep slope along two nets of cracks: slabs 17 to
  32 m wide, and small ones of 9 by 5 m. Granite gets the full cut, and basalt
  40% of it. Domes stay round, because they shed curved sheets.
- The ground colour of such rock has slab tones and upright veins, not layers.
- The baked light knows the edges, the cracks and the side to the sky
  (`face_light` in `crags.rs`). A mountain 800 m away shows its faces at no cost
  for each frame.
- Two falls that follow each other down one cliff are one fall
  (`join_split_falls` in `rims.rs`).

## Scale

- Each landform has a range of sizes (`Kind::sizes` in `landform/mod.rs`), and
  the seed picks one. The same rule makes a maze of gullies or one large wall.
- `landform/great.rs` has lands that are at real size already. A zone is
  2,048 m wide, and the bear can go about 600 m from the middle. So a zone is one
  piece of the place.

- A land can now go from its lowest to its highest place by up to 1,800 m
  (Mikey, 2026-12-27; it was 750 m). The seed picks how deep a great canyon is
  (560 to 1,450 m) and how high the horn peaks are.

| Land | The place | What it has |
|---|---|---|
| Great canyon | Grand Canyon | one wall: a river 90 m wide, a dark V, a bench, uneven cliffs to a rim up to 1,450 m up |
| Horn peaks | Rocky Mountains | one crest over a flat ice valley, bowls with small lakes, thin ridges |
| Wide falls | Niagara | a river 300 to 700 m wide on a plain, a curved edge, a deep pool, a gorge (`cataract.rs`) |

Four lands that came later (`landform/coasts.rs`, 2026-12-29). They take about 8%
of the seeds, and the other seeds keep their land.

| Land | The place | What it has |
|---|---|---|
| Broken coast | Twelve Apostles, Moher | a high plain that the sea cuts along the cracks: inlets, stacks, stumps, sand in the bays |
| Stone spires | Bryce Canyon | the edge of a high plain, cut in fins, and the fins in spires, with lanes between them |
| White steps | Pamukkale, Huanglong | 100 to 200 pools on a fan of lime, each behind a round dam |
| Impact crater | Tycho, Victoria Crater | a bowl with walls that slid down in steps, a flat floor or a lake, and peaks in the middle |

## Rules that hold for nearly all places

1. One stack of layers for each world. A layer keeps its level in the whole
   zone, or on one leaning plane.
2. A hard layer is a cliff and a soft one is a slope of 25 to 35 degrees. Over a
   hard layer the soft one goes back: that is a bench.
3. Slopes come in groups: floor, loose rock, cliff. There is little between.
4. The space between the cracks sets the form: fins, towers or domes.
5. The tops stand at one level, because one flat land was cut.
6. A flat floor has a reason: water, sand, ice or a hard layer.
7. A fall moves back and leaves a gorge.

## The places

The name in the finder, a source and a picture. Many of the reliefs, slopes and
water parts in `tools/places.txt` are estimates [unverified].

- `grand-canyon`: [source](https://en.wikipedia.org/wiki/Geology_of_the_Grand_Canyon_area), [picture](https://www.usgs.gov/media/images/south-rim-tour-inner-gorge-grand-canyon-phantom-ranch-area)
- `rockies-teton-granite`: [source](https://en.wikipedia.org/wiki/Teton_Range), [picture](https://commons.wikimedia.org/wiki/File:Cascade_Canyon_from_Jackson_Hole.jpg)
- `rockies-canadian-layered`: [source](https://en.wikipedia.org/wiki/Mount_Rundle), [picture](https://commons.wikimedia.org/wiki/File:Moraine_Lake-Banff_NP.JPG)
- `niagara-falls`: [source](https://pubs.usgs.gov/gf/190/text.pdf), [picture](https://www.usgs.gov/media/images/american-and-horseshoe-falls-niagara-falls)
- `zhangjiajie`: [source](https://revistas.unal.edu.co/index.php/esrj/article/viewFile/85206/pdf), [picture](https://commons.wikimedia.org/wiki/File:Piliers_de_gr%C3%A8s_des_monts_Tianzi,_Zhangjiajie_%282026%29.jpg)
- `ha-long-bay`: [source](https://en.wikipedia.org/wiki/H%E1%BA%A1_Long_Bay), [picture](https://commons.wikimedia.org/wiki/File:Ha_Long_Bay_in_2019.jpg)
- `guilin-yangshuo`: [source](https://www.mdpi.com/2072-4292/11/16/1950), [picture](https://commons.wikimedia.org/wiki/File:Yangshuo-Li-River-2019-Luka-Peternel.jpg)
- `yosemite`: [source](https://en.wikipedia.org/wiki/Yosemite_Valley), [picture](https://commons.wikimedia.org/wiki/Category:Tunnel_View)
- `antelope-canyon`: [source](https://en.wikipedia.org/wiki/Antelope_Canyon), [picture](https://commons.wikimedia.org/wiki/Category:Lower_Antelope_Canyon)
- `bryce-canyon`: [source](https://en.wikipedia.org/wiki/Bryce_Canyon_National_Park), [picture](https://www.usgs.gov/media/images/bryce-canyon-amphitheater-hoodoos)
- `monument-valley`: [source](https://en.wikipedia.org/wiki/Monument_Valley), [picture](https://commons.wikimedia.org/wiki/File:West_Mitten_Butte,_East_Mitten_Butte,_and_Merrick_Butte.jpg)
- `iguazu`: [source](https://en.wikipedia.org/wiki/Iguazu_Falls), [picture](https://commons.wikimedia.org/wiki/File:IguazuFallsAerial.jpg)
- `victoria-falls`: [source](https://en.wikipedia.org/wiki/Victoria_Falls), [picture](https://commons.wikimedia.org/wiki/File:Victoria_Falls_-_oblique_aerial_view_-_2016-06-26_A.jpg)
- `plitvice`: [source](https://en.wikipedia.org/wiki/Plitvice_Lakes_National_Park), [picture](https://commons.wikimedia.org/wiki/Category:Plitvice_Lakes_National_Park)
- `angel-falls-auyan`: [source](https://en.wikipedia.org/wiki/Angel_Falls), [picture](https://commons.wikimedia.org/wiki/File:SaltoAngel4.jpg)
- `pamukkale`: [source](https://en.wikipedia.org/wiki/Pamukkale), [picture](https://commons.wikimedia.org/wiki/File:Pamukkale_02.jpg)
- `giants-causeway`: [source](https://en.wikipedia.org/wiki/Giant%27s_Causeway), [picture](https://commons.wikimedia.org/wiki/File:Columnar_Basalt_Giants_Causeway_Northern_Ireland.jpg)
- `dallol-danakil`: [source](https://en.wikipedia.org/wiki/Dallol_%28volcano%29), [picture](https://commons.wikimedia.org/wiki/File:The_hydrothermal_system_of_Dallol.png)
- `tsingy-bemaraha`: [source](https://iugs-geoheritage.org/geoheritage_sites/tsingy-of-bemaraha/), [picture](https://commons.wikimedia.org/wiki/File:Tsingy_de_Bemaraha.jpg)
- `wadi-rum`: [source](https://en.wikipedia.org/wiki/Wadi_Rum), [picture](https://commons.wikimedia.org/wiki/File:Wadi_Rum,_Jordan,_Mountains.jpg)
- `naeroyfjord`: [source](https://en.wikipedia.org/wiki/N%C3%A6r%C3%B8yfjord), [picture](https://commons.wikimedia.org/wiki/Category:N%C3%A6r%C3%B8yfjord)
- `fjadrargljufur`: [source](https://en.wikipedia.org/wiki/Fja%C3%B0r%C3%A1rglj%C3%BAfur), [picture](https://commons.wikimedia.org/wiki/File:Fja%C3%B0r%C3%A1rglj%C3%BAfur.JPG)
- `lencois`: [source](https://en.wikipedia.org/wiki/Len%C3%A7%C3%B3is_Maranhenses_National_Park), [picture](https://commons.wikimedia.org/wiki/File:Len%C3%A7%C3%B3is_Maranhenses_2018.jpg)
- `cappadocia`: [source](https://open.metu.edu.tr/bitstream/handle/11511/17659/index.pdf), [picture](https://commons.wikimedia.org/wiki/File:G%C3%B6reme_Valley_in_Cappadocia_edit1.jpg)
- `meteora`: [source](https://en.wikipedia.org/wiki/Meteora), [picture](https://commons.wikimedia.org/wiki/Category:Views_of_the_Meteora)
- `arches-fins`: [source](https://en.wikipedia.org/wiki/Arches_National_Park), [picture](https://www.usgs.gov/media/images/rock-fins-fin-canyon)
- `xiaozhai-tiankeng`: [source](https://en.wikipedia.org/wiki/Xiaozhai_Tiankeng), [picture](https://commons.wikimedia.org/wiki/File:Xiaozhaitiankeng.jpg)
- `bungle-bungle`: [source](https://whc.unesco.org/uploads/nominations/1094.pdf), [picture](https://commons.wikimedia.org/wiki/Category:Bungle_Bungle_Range)
- `perito-moreno`: [source](https://en.wikipedia.org/wiki/Perito_Moreno_Glacier), [picture](https://commons.wikimedia.org/wiki/Category:Perito_Moreno_Glacier)
- `valles-marineris`: [source](https://en.wikipedia.org/wiki/Valles_Marineris), [picture](https://science.nasa.gov/photojournal/layers-exposed-on-slope-in-echus-chasma-region/)
- `mars-chaos`: [source](https://arxiv.org/pdf/2104.12033), [picture](https://hirise.lpl.arizona.edu/ESP_016869_1775)
- `victoria-crater`: [source](https://pubs.usgs.gov/publication/70032716), [picture](https://www.jpl.nasa.gov/images/pia08813-victoria-crater-at-meridiani-planum/)
- `titan-vid-kraken`: [source](https://www.jpl.nasa.gov/news/cassini-finds-flooded-canyons-on-titan/), [picture](https://www.esa.int/spaceinimages/Images/2016/09/Methane-flooded_canyons_on_Titan)
- `titan-huygens`: [source](https://pubs.usgs.gov/publication/70031552), [picture](https://science.nasa.gov/photojournal/mosaic-of-river-channel-and-ridge-area-on-titan/)
- `titan-rimmed-lakes`: [source](https://arxiv.org/pdf/2502.02556), [picture](https://www.jpl.nasa.gov/news/new-models-suggest-titan-lakes-are-explosion-craters/)
- `io-chaac-boosaule`: [source](https://pirlwww.lpl.arizona.edu/~jani/radebaugh-pateraeio-jgr01.pdf), [picture](https://www.jpl.nasa.gov/images/pia02552-stereo-image-of-tvashtar-catena-io/)
- `miranda-verona-rupes`: [source](https://en.wikipedia.org/wiki/Verona_Rupes), [picture](https://science.nasa.gov/photojournal/miranda-high-resolution-of-large-fault/)
- `europa-chaos`: [source](https://arxiv.org/pdf/2104.12033), [picture](https://www.jpl.nasa.gov/images/pia01177-chaotic-terrain-on-europa-in-very-high-resolution/)
- `pluto-sputnik`: [source](https://arxiv.org/pdf/2104.12033), [picture](https://science.nasa.gov/photojournal/the-mountainous-shoreline-of-sputnik-planum/)
- `comet-67p`: [source](https://arxiv.org/pdf/1509.02707), [picture](https://commons.wikimedia.org/wiki/File:Hathor_and_Seth_%E2%80%93_NavCam.jpg)
- `moon-hadley-rille`: [source](https://en.wikipedia.org/wiki/Hadley%E2%80%93Apennine), [picture](https://commons.wikimedia.org/wiki/Category:Rima_Hadley)

## Terraces beside the rivers (2027-01-02)

- `landform/gorges.rs`: a river cut a gorge in the floor of its own valley, and the
  old floor stays as one or two flat terraces. The water does not move. The ground
  comes up beside it, as far as the sides of the valley hold it.
- In about half of these worlds the gorge is deep (to 32 m in seeded 42). A high
  wall has a ledge in it, and the bear can walk along that ledge.
- There is no terrace near a lake or a fall, and the gorge opens here and there, so
  the bear can walk down to the water.
- The joints of bare rock are straight (`ground_relief.rs`). The edge of a bed goes
  along them.

## Valleys with walls of a kilometre (2027-01-02)

- `landform/sheer.rs`: one deep trough between walls of 450 to 1100 m, in real size.
  It is the land of `yosemite`, `naeroyfjord`, `angel-falls-auyan`,
  `miranda-verona-rupes` and the rifts of Mars. Before it, the highest wall in 200
  worlds was 350 m.
- The seed picks the height, the width of the floor, the prows and bays of the wall,
  its ledges, the small valleys that hang over the trough with a thin fall each, and
  the domes on the rim. On a wet planet the sea fills the lower part: a fjord.
- The wall is measured from the line of its foot (`Grid::to_line`). If not, the slope
  of the noise made it sheer at one place and a hill at the next.
- `no_steeper` takes ground away where a wall rises more than 9.5 m for each metre:
  the mesh has one point for each metre.

## Light in the shade (2027-01-02)

- The sky gives less light to a side that looks away from it (`bf_sky_shape`), so a
  cliff in the shade keeps its shape. No rock is darker than wet basalt. Plain
  worlds do not change.
- A stream on a steep slope comes down in falls and pools (`rivers.rs`), not as a
  smooth ribbon.
