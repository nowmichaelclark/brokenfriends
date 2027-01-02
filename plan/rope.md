# The rope with a spike

Status: draft, 2026-12-30. Mikey asked for a long rope with a spike. The
spike can be planted in floors, walls and other surfaces. The bear swings
from the rope and climbs it. Later, the other end can hold other things.
The rest of this page is a proposal. The three questions at the end are
Mikey's. He did not answer them yet: the picks are defaults behind tuning
values.

It is built. `game/systems/rope.md` says how it works and which file has
what.

## What it is

The bear carries a rope with a spike at one end. The other end is tied
around its belly. The rope is 15 m long, 37 times the height of the
bear (question 2).

The knot at the belly gives three things:

- The bear can hang with no paws on the rope.
- A planted spike is a safety line. It catches a bear that falls off a wall
  or walks over an edge.
- Later, the player can take this end off the belly and tie it to a
  different thing.

## How the bear wears it

From Mikey's drawing (2026-12-30): the rope lies as a sash. Loops go over
the right shoulder and across the chest, and come together at the left side.
The spike is on the other diagonal, tucked below the loops, and the rope is
tied to its ring. The green and the purple of the drawing are only labels.

The bear takes the spike out to use it. A loop goes for each 5 m of rope
that is out, and it comes back with the rope.

## What the player does

| Button | Does |
|---|---|
| RT, press and hold | Throws the spike at the best place ("The best place", below) and holds on. |
| RT, let go | Yanks the spike out (Mikey, 2027-01-01). Before the spike is in the rock, the yank waits for it. The menu has "keeps it, press again to yank". |
| LT, hold | Aims: a mark shows where the spike goes. RT then throws it there. |
| X | Plants the spike by hand: in the ground at the feet, or in the wall that the bear holds. In the air, it throws. |
| X, spike is planted | Goes down the rope, faster than up, and over an edge. |
| Y, on the rope | Climbs up the rope. |
| Left stick, on the rope | Pushes the swing. Push with each swing to go wider. |
| A, on the rope | With a wall at the feet: kicks off the wall and stays on the rope. In free air: leaps off with the speed of the swing and takes the spike along. |
| A, in the air | With the spike planted above: takes the rope. |
| B, on a wall | Lets go of the wall, as today (R21). With a planted spike, the rope catches the bear. |
| LB, hold, on the ground | Unties the rope: it stays here with its spike ("Leave it behind"). |
| B, on the rope | Lets go of the rope. The spike and the rope stay, and the bear can take the rope again. |

Keyboard and mouse: the left button throws and yanks as RT, and the right
button aims. R plants, throws and pulls back as the old X. Up is E, down is Q.

A bear that lets go of RT in a swing falls with its speed and has the spike
again. Then the next press throws it at the next place. This chains swings.

**The best place.** RT with no LT looks at about 60 lines up and around the
bear. Best is rock that holds, ahead on its way and near the look,
well up, at half of the reach. In the air, a soft catch counts more, and a
swing that stays over the ground and out of walls. With none, the
spike goes where the player looks.

## Throw and yank

Mikey's idea of Dec 30: the bear throws the spike with its arm, yanks it back,
and swings it up again. The player cannot spam the button, and the bear falls
a bit between two swings. The first way (the spike goes and comes at once)
stays as a setting, because we may go back to it.

- **The next press** can come early: the bear throws as soon as the spike is in its paw.
- **The sign.** A bear in the air that can throw, and a player who aims, always
  see what a press does now. A whole ring with a dot is on the rock where the
  spike will hold. An orange ring means that it will not save the bear for
  long: the spike comes out after a while, or the fall is so fast that the rope
  tears out of the paws. A broken red ring means that the rock is too far away.
  If the place is out of view, the ring stays at the edge of the screen on that
  side. It counts the wind-up, the flight and the fall, so a miss is a mistake
  of the player. In the first 0.2 s of a jump nothing shows, so a small hop has
  no sign. A press, a fall faster than 2 m/s or the way off a swing shows it at
  once. It fades in and out.
- **The fall is the price.** From one swing to the next, about 0.5 to 0.9 s
  go by. A bear that lets go on the way up drops up to 4 m. One that lets go
  late, or low over the ground, hits the ground.
- **A throw can miss.** With no rock in reach, the spike flies out and has to
  come back first. That costs about a second, and nothing saves the bear.
- **Hard cases.** A wall or a tumble stops a wind-up. The spike comes back
  around the same corners as the rope. One arm takes 1.5 times as long. A bear
  with no arms does not throw. The plant by hand on the ground is as before.

### Throw like a real rope

Mikey on Dec 31: the throw and the yank feel "too much like web slinging". So
the bear now works for each throw. The dev menu has three throws, page "Bear
and rope". Mikey picked "Like a heavy rope" (2027-01-01).

| | Like a rope | Like a heavy rope (start) | Fast, as before |
|---|---|---|---|
| The bear swings the spike around | 0.55 s | 0.95 s | no, 0.15 s of wind-up |
| The spike flies | 17 m/s, in an arc | 12.5 m/s, in an arc | 40 m/s, straight |
| Reach | 13 m | 11 m | 15 m |
| The bear leans back and pulls | 0.42 s | 0.65 s | 0.1 s |
| It hauls the rope in | 15 m/s | 10 m/s | 50 m/s |

- **The rope has weight.** The drawn rope trails behind the spike, hangs down,
  lies on the ground, and whips when the bear pulls. This is only the look. It
  never moves the bear.
- **A falling bear hurries.** It throws after a shorter swing. The swing also
  gets faster when the fall starts after the press, so an early press is never
  the later throw.
- **A pull on the rope lifts the bear.** A bear that hangs and pulls the spike
  out goes up a little first, and then it flies on with its speed.
- **It lands before the throw.** The spike still goes to the place that it had
  in view, if that is in reach.

## Plant

- **By hand.** The spike goes in at the place that the paws reach: 0.35 m.
  It works on the ground, on a wall during a climb, and on the bed of a
  lake.
- **By a throw.** The spike flies up in an arc at 17 m/s and reaches 13 m
  ("Throw like a real rope", below). With the fast throw it goes in a straight
  line at 40 m/s, as far as the rope is long. The aim is the direction of the camera. If the spike
  holds at the middle of the screen, it goes there. If not, the game looks
  up to 15 degrees around the aim. It takes the best place: a firm one first,
  then a high one. *Flinthook* helps the player in the same way (hub wiki,
  `Background/Swinging and grappling in games`).

## What holds the spike

Each surface already has a grip from 0 to 1. The spike uses the same number.

| Surface | Grip | The spike |
|---|---|---|
| Rust rock, soil, cave walls, loose rocks | 0.8 to 1.0 | holds for ever |
| Ash rock | 0.45 | holds the bear for about 12 s, then comes out |
| Sinking sand, the crust over a hole | 0.3 to 0.5 | holds for 5 to 15 s |
| River sand | 0.1 | does not hold: the spike falls and comes back |

The time counts only while the rope pulls. The player must see it: the spike
wiggles and dust falls, more and more, before it comes out. If an obstacle
goes away or breaks, a spike in it comes out too.

## Walk, fall and hang

- **The rope pays out.** While the bear walks, climbs or swims, the rope
  follows it with no pull. At 15 m it stops the bear.
- **The rope catches.** When the bear falls 0.3 m below its last step and
  there is no ground to stand on within 1 m below it, the rope stops. Now the
  bear hangs. A normal jump does not stop the rope. If the spike is above the
  bear, the rope stops at the top of the jump, so a run goes into a swing.
- **Over the ground.** In a swing, the bear pulls itself up at 5 m/s, so that
  the lowest place of the swing is 0.6 m over the ground. On a slope, it does
  this for a third of its rope and then lands. Down (X) turns it off.
- **Swing.** The rope is one distance to its last bend. The height of the
  swing sets its speed. A small drag makes a swing of 60 degrees lose about
  30% of its height in 10 s. The lab compared this with chains of points
  and of bodies, which stretch and cost 50 to 1000 times more (hub wiki,
  `Lab/A rope with a spike`).
- **Bends.** Where the rope meets rock, it gets a bend. The bend goes when the
  way is free again. The rope then takes in the slack, so the bear does not
  drop.
- **It gives.** A rope that stops a fall gets longer for a moment and pulls back
  softly. After a fall of 2.5 m, that is about 0.3 m. A calm swing stays as it
  was.
- **It slides.** A bend slips along the edge of the rock after a bear that goes
  to the side. The rock holds it a little, so it stays behind.
- **Climb.** Up is 1.1 m/s, a little faster than on a wall. Down is 1.6 m/s. A shorter
  rope makes a swing wider and faster. With the run button, up is 1.6 times as
  fast and costs more strength, and down in the free air is 3.4 m/s.
- **The top.** At the top of the rope, the bear looks for a place to stand
  behind the edge or beside the spike. It moves there as it does from a wall
  today.
- **A wall.** If the bear pushes into a wall, it grabs the wall as today. The
  rope stays on it as a safety line.
- **Rest at a wall.** A bear that lets go near its spike hangs at once, also on
  steep rock. It takes the wall again after a new push of the stick. If it
  fell off, it rests to about 60% of its strength and then goes on by itself.
- **Down a wall (rappel).** With X at a wall, the feet stand on the rock and
  the body leans back. One paw holds the rope over the head, and one brakes at
  the hip. The stick to the side steps to the side. With the run button too, the bear
  goes down in bounds: it pushes off, the rope runs, and the feet land again.
  Without X, it stops. A kicks off the wall, as before.
- **At the end of the rope at a wall.** With up, the bear takes the wall again
  and climbs on, with no stick or the stick to any side. Only a stick that
  points away from the wall keeps it on the rope.
- **Take the spike along.** On rock 2 m or more from its spike, below it or to
  the side, one press yanks the spike, and the bear plants it where it is then.
  It has no rope for that moment. Nearer to the spike, or well below it, a
  press only pulls it back.
- **A tired bear pants.** A bear that comes off the rock with about a third of
  its strength or less hangs on its rope and pants until it has half of it. Its
  head hangs, its body goes with each breath, and the ring of its strength is
  red. It can swing, go down and let go, but not go up or take the rock. The
  fall before stays as it is.
- **One push up is one way up.** The push that took the bear from its rope onto
  the rock or the top does not take the rope again. The player lets go of the
  button first.
- **The spike is far below.** A climber with less than half of its strength and
  its spike 4 m or more below sees an orange ring at the spike, or at the edge
  of the screen on that side: a rest can be a long fall now, about two times as
  far as the spike is below.
- **Near the spike.** In the free air, the bear stops 0.6 m below its spike,
  and the swing dies there. It does not whirl.
- **The spike comes out.** If the bear pulls at the end of its rope for 1.5 s,
  on the ground or in water, the spike comes out and the bear goes on.
- **Let go in a swing.** The bear keeps the speed of the swing, as in each
  jump. It stretches, tucks, and opens for the landing.
- **A hard hit.** The feet take a wall up to 12 m/s. Faster, the bear
  tumbles, and the rope holds the ragdoll. After 0.9 s, the bear has the rope
  in its paws again.

## What a spike in the floor gives

- **A way down.** Plant the spike at the top of a cliff or a shaft, at most
  1 m from the edge, and press X again. The bear turns around, goes over the edge
  backwards and hangs with its feet on the wall. It can also walk over the edge.
  Then it falls 0.3 m before the rope holds it. At the end of the rope, the bear grabs the wall, pulls the spike out
  from below, and plants it again.
- **A way back.** The same rope is the way up, if the spike stays.
- **A safe try.** The bear can climb down or walk on a narrow edge, and a
  mistake costs no limb.

## A way out of the caves

The lab found places with no way back in 99 of 100 seeded worlds, nearly all
in caves (hub wiki, `Lab/A way back from each place`). In 570 of these 766
places, the wall is only too high. One full stamina climbs about 21 m. The
middle one of these walls is about 27 m high.

A spike in the wall is a place to rest, if hanging gives stamina back
(question 3). Then the bear climbs, plants, rests and climbs on. In the unit
test, this gets the bear up a shaft of 60 m with three plants or fewer.
Without the rest, it stays below 22 m in a shaft of 27 m.

In the other 196, the bear can hold no wall on the way up. An example is a
shaft that opens in the middle of a wide roof. There, a throw at the edge of
the hole can help, if the roof is less than 15 m above the floor. Nobody has
tested this.

## Stamina

- The way up uses stamina: 40 s for a full one, a little less than a wall.
- A bear that hangs, swings or goes down gets it back in 8 s (question 3).
- With no stamina, the bear cannot climb up. It never falls off the rope.

## Missing limbs (R12)

| Limbs | Plant and throw | Up the rope | Down | Swing |
|---|---|---|---|---|
| Two arms | full | full speed | full speed | full with two legs |
| One arm | plants; throws 60% as far | half speed, 1.6 times the stamina | 70% | the same |
| No arms | no | no | half speed | the same |
| One leg | – | – | – | 70% of the push |
| No legs | – | – | – | 40% of the push |

A bear that loses its arms on the rope still hangs, because the rope is tied
to its belly. It can go down, pull the spike back and let go.

## Water

- **On the surface**, the bear can throw the spike at a bank or a rock, half
  as far as on land. The rope then holds it against the current, and Y pulls
  it to the bank.
- **Under water**, the bear can plant by hand but not throw. The rope is a
  line back to the place where it went in.
- **In a waterfall**, the push of the water acts on the swing. The rope holds
  the bear in the curtain.
- The float and the swim stay as the swim rules make them. The rope only takes
  away the part of the speed that goes past its end.

## Leave it behind

Mikey (2027-01-01): "can there also be the option that the rope + stake stays
somewhere and the bear can walk away from it?", and "just one rope". LB is the button
for the paws (it puts limbs back on, too). B makes the bear roll on the ground, and X
takes it over an edge. All of this is a pick until Mikey has played it.

- **Leave it.** Stand with the spike planted and hold LB (F) for 0.7 s. The bear unties
  the knot, and the rope falls down. Near an edge it goes over it and hangs there. A
  sign says what the button does, and letting go early stops it.
- **Walk away.** The bear wears no rope, so the player sees that it is gone. It
  stays as long as the player likes, and it can't throw in this time.
- **Use it.** At the rope, Y goes up it and X goes down it. A bear that jumps at it
  takes it. The bear holds it with its paws only. When it steps off, lets go or leaps,
  the rope stays.
- **Take it.** LB at the rope ties it on again. Then RT yanks the spike out, as always.
- **Far away.** RT, LT or X shows where it is, and how far. Hold RT for 1 s, and the rope
  comes back from anywhere. Thus no place holds a bear that left its rope.
- A spike in soft ground still works loose under a load. Then the rope comes back.

## The other end, later

Not built now. In the code, the end of the rope is only a place and a
velocity, so a different thing can be there. Three ideas to start from:

- A second spike makes a line between two walls.
- The bear pulls a lost limb or a rock.
- A rolling stone pulls the bear.

## What is left

1. The camera on the rope is built as a switch, and it is off (S-272). Mikey says
   if it stays.
2. A bot task that goes down a cliff and up again (a scripted check exists:
   `tools/rope-film.sh check`).
3. The sound of the rope and the spike.

## What is not known

- Nobody has played any of this. The numbers come from scripted runs.
- The walls of a cave are solid only within 20 m of the bear. A rope of 15 m
  stays inside that.
- The cost: 3 to 7 rays in a normal step and about 12 for a new bend. The cost
  in the game is not measured.
- A rope that starts behind a rock can go through it. A throw always starts
  with a free line, so this needs a push from outside.

## Questions for Mikey

1. **Can the bear throw the spike?** Pick: yes. With a throw, the bear can
   swing from a roof that it cannot reach. If it only plants by hand, it must
   climb to each place first. That is slower and harder.
2. **How long is the rope?** Pick: 15 m. From 91% of the places in caves,
   that finds a hold at least 5 m up. With 10 m it is 84%, and with 20 m it is
   93%. On steep land, the numbers for a hold 2 m up are 48%, 54% and 59%. At 20 m, the far end can miss cave walls that
   are not solid yet.
3. **Does hanging give stamina back?** Pick: yes, in 8 s. Then a bear can
   climb any wall that it can hold. It should also get out of most deep caves
   [unverified in the game]. If not, height stays a hard limit, as today.
