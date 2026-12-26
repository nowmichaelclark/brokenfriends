# Mineral worlds: the science and what we took from it

Mikey, 2026-12-25: "What would alien worlds look like with different
minerals, formations, etc? Follow the science so that it still feels natural
to our universe." Our worlds are hot and full of smog, so frozen worlds do not
fit. Each world here has one real kind of chemistry. The chemistry gives the
ground, the layers of the rock, the smog and the rock forms together.

What lives in the worlds is in `living-worlds.md`.

## The worlds (`PALETTES` in `looks.rs`)

| Name | What it is | Colours in the layers |
|---|---|---|
| rainbow strata | sandstone and mudstone with iron in them | haematite red, goethite yellow, chlorite green, pale sand |
| salt pan | a sea that dried | white rock salt, orange potash salt, grey clay |
| copper | the weathered top of a copper ore | green malachite, blue azurite, turquoise chrysocolla, rust |
| olivine | rock from the mantle | white magnesite, black chromite, green olivine; the rock is dark serpentine |
| graphite | a planet with more carbon than oxygen | silicon carbide, pale seams with diamond, brown tar |
| sulphur | the plains of Io | orange sulphur, white frost, black lava |
| teal salt, violet | salts of an old lake; lithium mica with manganese | white, teal and rust; lilac, black and purple |

A plain world and the old natural families have no minerals in their layers.
About one seeded world in four is now a mineral world.

## Heights and hollows

A mineral also collects where the air or the water puts it. On Venus the
mountains shine in radar, maybe from a frost of metal that settles from the
hot air on the cooler heights. So the highest ground of some mineral worlds has a pale or shining cover. Water that dries
leaves salt in the lowest hollows, and heavy tar and black sand collect there.
The cover comes in patches (`ends` in `looks.rs`).

## The water (`mineral_water.rs`)

| World | Lakes and ponds | Rivers |
|---|---|---|
| salt pan | pink brine, milky, clear | clear, milky, pink |
| teal salt | milky, pink, turquoise | clear, milky, turquoise |
| sulphur | turquoise acid, yellow acid | yellow, rust, turquoise |
| copper | blue, rust, clear | rust, blue, clear |
| olivine | clear, pale turquoise | clear, turquoise |
| graphite | black oil, clear; small ones are tar | black oil, clear |
| rainbow strata | rust, clear, silty | rust, silty, clear |
| violet | turquoise, clear | clear, turquoise |

The caves have the same water (`mineral_cave_water`): pink pools under a salt
world, black oil under a graphite world.

Small living things with red and orange pigments make strong brine pink. The
lake in the crater of Kawah Ijen (Java) is turquoise acid beside yellow
sulphur. A lake that dries leaves rings of its mineral on the shore: white
salt, yellow sulphur, blue-green copper salts, tar. The rest is general
knowledge of mines and springs [unverified]. Tar is thick and tires the bear,
so only pools under 400 m² are tar. The rest is thin black oil.

## The rock forms (`kinds.rs`)

- **Chimneys.** Hot water that ran through olivine rock builds white carbonate
  towers at the floor of the sea: to 60 m high, with pinnacles that grow out of
  the walls and flat ledges (flanges) of 1 to 1.5 m. Ours stand where the sea
  is gone. They come in olivine, salt, copper, sulphur and teal salt worlds.
- **Blades.** The sun cuts rows of thin blades out of a solid that goes into the
  air. In the snow of the Andes they are to 5 m high, on Pluto (methane)
  hundreds of metres. They stand in lines from east to west and lean to the
  noon sun. Ours are of sulphur or salt: 5 to 20 m, in sulphur and salt worlds.

- **Lake towers.** In many seeded worlds, springs come up in the shallow
  part of a lake that is full of lime, and knobbly pale towers stand in it, 3 to
  10 m high, in up to three places. The tufa towers of Mono Lake grow under water
  where a spring with calcium meets carbonate, to 9 m high. They show since the
  lake went down
  ([Mono Lake Committee](https://monolake.org/learn/aboutmonolake/naturalhistory/tufa/)).

## The terraces (`terraces.rs`)

Hot water that comes up through limestone loses gas and gets less able to hold
its mineral. The mineral falls out, most of it where the water runs fast: over
the rim of a pool. So the rim grows, stays level, and a slope turns into stairs
of pools. Gentle slopes get the largest pools. Ours are on slopes of 4 to 12
degrees, one to three in a zone: pale stone, pools of 0.3 to 0.75 m, orange
streaks of living mats. Copper, salt, sulphur, olivine and teal salt worlds have
them. That salt and copper water builds the same stairs is our guess
[unverified].

The highest pool of each terrace is a geyser: it throws its water 7 to 15 m up for
9 s, each 47 s. It is a picture only, and it does not push the bear.

## The salt flats and the frost (`salt_cells.rs`)

Salt water stands just under the crust of a salt flat. It dries at the top, gets
heavy and sinks in rolls, side by side. The salt grows ridges over their edges:
a honeycomb of cells of 1 to 2 m, on salt flats all over the Earth. Ours lies on
the white, flat ground of the two salt worlds. Frozen ground on Mars has the
same kind of net, with cells of some metres and furrows in place of ridges. Ours
is in the white frost of the sulphur worlds. That sulphur dioxide frost cracks
like this is our guess [unverified].

## The impact craters (`craters.rs`)

A stone from space digs a round bowl. New, it is about 1/5 as deep as it is
wide, and its rim stands about 4% of the width over the plain. The thrown rock
gets thin with the cube of the distance. Rain makes a crater flatter: Lonar
(India) is 1.7 km wide and 230 to 245 m deep. Ours are 150 to 380 m wide and
about 15% as deep, in about 30% of the seeded zones, one to three in a zone.
They are in the ground before the erosion and the rivers, so most of them hold
a round lake, and a rim in a larger lake is a ring of islands.

## The caves (`caves/forms.rs`, `cave.gdshader`)

The walls of the salt mine of Realmonte (Sicily) have rings and stripes of light
and dark salt, from summers and winters when a sea dried. So the walls of a cave show the minerals of
the world in wavy beds, and its rocks have the colours of the cliffs. Each
mineral grows in its own shape:

| World | Crystal | Shape |
|---|---|---|
| salt pan, teal salt | rock salt | cubes that grow into each other |
| sulphur | sulphur | two high pyramids, foot to foot |
| rainbow strata | amethyst and citrine (quartz) | six-sided prisms |
| violet | kunzite (a lithium mineral) | long prisms |
| copper | dioptase, blue vitriol | short thick prisms |
| olivine | peridot | short thick prisms |
| graphite | diamond | octahedra |

The shapes are general knowledge of minerals [unverified]. Crystals of 11 m are
real: the gypsum in the cave of Naica (Mexico) grew in warm, still water for
hundreds of thousands of years. Ours are up to 9 m, and each mineral has them.

## The sand dunes (`dunes.rs`)

A wind that blows one way piles sand up in ridges across it. The side to the
wind is long and soft. The far side is as steep as loose sand can lie, 30 to
35 degrees. A small dune goes faster than a large one, so the low parts of a ridge
run ahead and its crest bends into horns
([Wikipedia](https://en.wikipedia.org/wiki/Barchan)). White dunes of gypsum come out of dry salt lakes, and
Mars has dark dunes. So the sand has the colours of the rock of the world.

Our highlands have little flat ground. A world with dunes gets a plain, 230 to
340 m in radius, before the erosion and the drainage. It lies over the level of
the lakes, and it is a little higher in the middle, so rivers go round it. The
dunes are up to 9 m high, and small ripples cover them. A world with dunes has
no crater.

Hot sand sends up dust devils. Up to four of them stand over the dunes, 22 to 52 m
high, in the colour of the sand. Each lives half a minute, walks a little, and
comes back at another place. They do not touch the bear.

## The hot lakes (`hot_lakes.rs`)

A world with living plants and no mineral of its own can have up to three hot
lakes with rings of colour, as the Grand Prismatic Spring. The water is about
87 °C in the middle: nearly nothing lives there, so it is clear and blue. As it
cools, other small living things grow: yellow at about 74 °C, orange at 65 °C,
brown at 55 °C. The water runs off in streams, so the outer rings reach out in
fingers, further down a slope than up.

The generator takes round lakes and ponds from 90 to 9 000 m² with a flat shore,
in the part of the world that the smoke does not hide. It changes the water, the
colour of the ground and the steam, and not the land. The water does not hurt
the bear.

## The petrified forest (`rocks/logs.rs`)

An old river buried trees in mud and ash. Silica went into the wood and turned
it to quartz, and iron, carbon and manganese coloured it. Quartz is brittle, so
the trunks broke straight across. Now they lie on the soft rock and in the sand.

A world with slot canyons has such trunks 7 times in 10, and a world with dunes
only 4 times in 10. A patch has three to six trunks on flat ground, most of them
in one direction, and now and then a stump. The drums are solids with sharp
edges, so the bear can climb them. Their cut ends have rings of colour. The width
of the largest is 3 to 4 m, more than on Earth.

## The invented minerals (`chemistry.rs`)

Mikey, 2026-12-25: "Invent minerals too". Three in four mineral worlds now have
a mineral that the seed invents. The others keep one of the eight kinds that
were written by hand, and seeded 8, 48, 66 and 139 are among these.

1. The family of ground colours gives the place: a dry sea, a volcano, the top
   of an ore, rock of the mantle, granite, old river sand, or a carbon planet.
2. The place gives the partners that can be there, such as chloride in a dry sea
   and sulphide at a volcano.
3. The seed takes one partner and two of 15 metals.
4. The metal gives the colour of the crystals, the rock layers and the water: an
   ion of cobalt is pink, nickel is green, vanadium is blue.
5. The partner gives the shape of the crystals (11 shapes), how pale they are,
   and how much of the mineral is in the water and in the hollows. It also gives
   the chimneys and the blades.

The dust of the mineral colours the ground and the haze. The dev menu shows the
name, such as "cobalt chloride". The colours of the ions come from a table (see
the sources). The colours of the sulphides and the shapes are general knowledge
of minerals [unverified].

## The round holes (`holes.rs`)

Water dissolves limestone, gypsum and salt. A cave grows until its roof falls
in, and a round hole with steep walls stays, with a lake at its foot: a cenote.
Ours are 50 to 90 m wide and 20 to 40 m deep, and a ledge winds down to the
water. One to three stand in half of the worlds of chalk, moss and salt, and in
fewer of the others. These worlds have no craters.

## The lava flows (`lava.rs`)

Lava runs down the way of the water. Its sides cool first and stand up as banks,
and the hot rock runs between them. The skin cools to a black crust that cracks,
and the largest cracks glow. At the end the flow spreads to a thick toe, where
fresh rock breaks out [unverified]. Ours start at a cone 3 m high, run 70 to
360 m and are up to 30 m wide. White smoke stands over the
cone. They keep away from water, caves and the start. Dark rock has them most: about one seeded world in ten, and never one with
dunes. The bear can walk on them (`game/assumed.md`).

## The slot canyons (`slots.rs`)

A flood finds a crack in soft layered rock. The sand in it saws the crack down,
so the way gets deep long before it gets wide. The water swirls: the walls wave,
the way winds, and round rooms open where it turned [unverified]. Ours go through
a ridge from side to side, so the bear walks in at one end and out at the other.
They are 55 to 190 m long, up to 38 m deep, and 3 to 5 m wide at the floor. One
seeded world in five has them, red rock most of all, and none with lava. In
these worlds each steep wall shows its beds: a tile of layers in
`terrain_light.gdshader`, by the height. The bot walks through one (the task
`slot` of the tour).

## The plants (`plants.rs`)

Seven in ten seeded worlds have living plants in place of one or both of the dead
shrubs. The seed picks from eight shapes (stalks, fans, tufts, rosettes, coral,
coils, parasols, barrels) and one pigment for all plants of the world: green
chlorophyll, purple retinal, orange carotene, red, black, wax or pale. A plant
under a dim red star may be black, to take all of the light
([Physics World](https://physicsworld.com/a/plants-like-we-have-never-seen/)). They
are up to three times as high as a shrub. They sway in the wind, and they bend
away from the bear, which walks through them (as the fungus of the caves). Loose
rocks and pebbles have the colours of the cliffs of their world. Plain worlds
stay as they were.

## The shores (`scatter.rs`, `reeds`)

The lakes and ponds of a living world have belts of reeds, with open shore between
them. They stand from 0.2 m over the water to 0.8 m under it, and in deeper water,
to 2.6 m, flat leaves float with a small flower. They have the pigment of the
plants of the world. The bear pushes them aside. Hot springs, brine, acid, oil and
rivers have none. They show to 55 m.

## The stone towers (`karst.rs`)

Rain takes limestone away along its cracks, and quickest at the wet foot of a
hill. In warm wet lands towers with steep walls stay on a plain, as in Guilin, and
where the sea came in they are islands, as in Ha Long Bay
([Wikipedia, Karst](https://en.wikipedia.org/wiki/Karst)). One seeded world in five
has one or two fields of 25 to 75 towers, 22 to 92 m high, mostly where the rock is
chalk or bears moss or grass. Rivers go round them, and lakes come up to their
walls. The bear can climb them.

## The ash volcanoes (`cones.rs`)

A vent throws out ash, which slides until its slope is about 31 degrees. So an ash
volcano has nearly the same shape everywhere: a height of 0.18 of its width and a
bowl of 0.4 of it ([Wikipedia](https://en.wikipedia.org/wiki/Cinder_cone)). Rain cuts
gullies down its sides, as on Mount Batok in Java. About one seeded world in ten has
one to three, 48 to 128 m high, mostly on dark rock. The bowls hold low round lakes.
In a world with lava, the first one holds a lake of lava with a column of steam, as
Erta Ale does. The lakes, the ledges and the obstacles keep away from the lava.

## The loose rocks (`stones.rs`)

Most seeded worlds have two rock shapes of their own, from the way rock breaks and
wears: stumps of basalt columns, shards and bombs near lava, stones cut by the wind
in dune worlds, slabs, balls and blocks in the worlds of the slots, and any of the
eight shapes elsewhere. Each has at most 80 triangles, as the rocks before. Their
collision has the same shape. Plain worlds keep their rocks.

## Sources

- Pink water: [Wikipedia, Pink lake](https://en.wikipedia.org/wiki/Pink_lake). Acid
  lake: [NASA](https://science.nasa.gov/earth/earth-observatory/acid-lake-in-java-84305/).
- Salt mine: [Amusing Planet](https://www.amusingplanet.com/2015/11/the-realmonte-salt-mine-in-sicily.html).
  Crystal cave: [National Geographic](https://www.nationalgeographic.com/science/article/giant-crystal-cave-mexico-mystery-solved).
- Io: [JPL PIA00715](https://www.jpl.nasa.gov/images/pia00715-full-disk-views-of-io-natural-and-enhanced-color/)
  (red and yellow plains, white sulphur dioxide frost, dark flows).
- Rainbow rock: [NASA Earth Observatory](https://science.nasa.gov/earth/earth-observatory/red-rocks-and-rainbow-ridges-148234)
  (iron oxide makes the red, other oxides the brown, yellow and green). The
  names of the minerals are [unverified].
- Metal frost: [Science Daily, 2014](https://www.sciencedaily.com/releases/2014/10/141020133912.htm)
  (radar gets brighter from 2.4 to 4.5 km, dark again over 4.7 km; "a heavy
  metal compound" is one explanation, not proved).
- Chimneys: [Kelley 2005, Oceanography](https://tos.org/oceanography/assets/docs/18-3_kelley.pdf).
- Blades: [Wikipedia, Penitente](https://en.wikipedia.org/wiki/Penitente_(snow_formation)).
  The paper on Pluto is [Moores 2017](https://arxiv.org/pdf/1707.06670) (not read).
  The blades of sulphur and salt are our guess [unverified].
- Carbon planets: [Scientific American](https://www.scientificamerican.com/article/carbon-planets-turn-earths-chemistry-on-its-head/)
  (a crust of graphite, diamond below). Silicon carbide at the surface is
  [unverified].
- Terraces: [USGS](https://www.usgs.gov/center-news/outlier-yellowstones-thermal-areas-travertine-mammoth-hot-springs)
  (gas, pools), [Hammer 2010](https://sseh.uchicago.edu/doc/Hammer_et_al_2010.pdf)
  (rims, slopes). The living mats are general knowledge [unverified].
- Hot lakes: [Smithsonian](https://www.smithsonianmag.com/travel/science-behind-yellowstones-rainbow-hot-spring-180950483/)
  (the rings and their temperatures). The green ring is our guess [unverified].
- Petrified forest: [National Park Service](https://www.nps.gov/pefo/learn/nature/petrified-wood.htm).
- Salt cells: [Max Planck Society](https://www.mpg.de/19957475/0301-stro-honeycombs-in-the-desert-154350-x).
  Mars: [JPL PIA10658](https://www.jpl.nasa.gov/images/pia10658-polygon-patterned-ground-on-mars-and-on-earth/).
- Craters: [Melosh, chapter 6](https://sseh.uchicago.edu/doc/Melosh_ch_6.pdf) (shape),
  [USGS](https://www.usgs.gov/publications/morphology-lonar-crater-india-comparisons-and-implications) (Lonar).
- Metals: [Wikipedia, Color of chemicals](https://en.wikipedia.org/wiki/Color_of_chemicals)
  (the ions of titanium to copper, and some salts).
- Holes: [Wikipedia, Cenote](https://en.wikipedia.org/wiki/Cenote).
- Lava: USGS, [a crack that glows](https://www.usgs.gov/media/images/view-surface-inflating-pahoehoe-flow),
  [banks of a channel](https://www.usgs.gov/media/images/sluggish-p-hoehoe-briefly-surges-over-levees-well-establ).
- Dunes: [Wikipedia, Dune](https://en.wikipedia.org/wiki/Dune) (the soft and
  the steep side, White Sands), [ASU](https://marsed.asu.edu/mep/dunes) (Mars).
- Copper, olivine and salt: general knowledge of ores and rocks [unverified].
