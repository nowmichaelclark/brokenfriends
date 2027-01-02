// The cave walls (S-164, S-166). Rust gives the colour in the vertex colour
// (linear light): the ground colour near a mouth, the rock colour deeper.
// The alpha of the vertex colour is the sky visibility (0 to 1). UV.x is
// the glow of a mineral and UV.y is its hue (2: the face of a crystal).
// CUSTOM1.rgb is the light of glowing water and crystals near by (half of
// it), and CUSTOM1.a is 1 for a form with its own colour (pillars,
// rimstone, crystals): it takes no rock family.
// Near a mouth the light is the same as outside (Lambert, no specular),
// and the sky visibility goes to AO. Deep in a cave (the light pass) the
// sun and the sky of the zone do not reach: the rock has its own dim
// light, which is stronger on the tops of shapes and near the camera, so
// the cliffs and the depth show. The far parts of a big cave go into a
// dim haze, which also hides where the far walls stop (the haze end).
shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, diffuse_lambert, specular_disabled, fog_disabled;

// The grain texture of the ground (the same as on the terrain).
// The sky gives less light to a side that looks away from it (`BfAtmosphere`).
global uniform float bf_sky_shape;
uniform sampler2D grain : source_color, filter_linear_mipmap, repeat_enable;
// The grain repeats each 1 / grain_scale metres (the terrain uses 0.25).
uniform float grain_scale = 0.25;
uniform float grain_strength : hint_range(0.0, 1.0) = 1.0;
// The ground tile and the big shadows of the hills, as `terrain_light.gdshader`
// has them (the numbers too), so the ground of a mouth does not show as a ring.
uniform sampler2D ground_tile : source_color, hint_default_white, filter_linear_mipmap, repeat_enable;
uniform float ground_tile_m = 8.0;
// The shape of the ground of this rock (`ground_relief.rs`), 16 m wide: the
// grain, the slopes and the light. The walls have it as light only.
uniform float relief_on = 0.0;
uniform sampler2D relief_map : filter_linear_mipmap, repeat_enable;
uniform float ground_gain = 1.2;
// The mean of the tile (`grain_flat` of the terrain).
uniform float ground_flat = 0.72;
// The ripples of the sand, in a land of dunes only: the way of the wind.
uniform vec2 ripple_wind = vec2(0.0);
uniform sampler2D ripple_map : filter_linear_mipmap_anisotropic, repeat_enable;
uniform float ripple_map_m = 8.0;
uniform sampler2D sun_map : hint_default_white, filter_linear, repeat_disable;
uniform float sun_map_m = 2048.0;
// The layers in a steep ground (`strata_map` of the terrain).
uniform sampler2D bed_map : source_color, filter_linear_mipmap, repeat_disable;
uniform float bed_map_m = 0.0;
uniform float bed_low = 0.0;
uniform vec2 bed_lean = vec2(0.0);
uniform float brightness : hint_range(0.0, 2.0) = 1.0;
// The share of the sun and the sky of the zone that a wall with no sky
// gets (the AO floor). Low, so the light of the cave is its own.
uniform float dark_level : hint_range(0.0, 1.0) = 0.06;
// The darkness of the caves: the dim light of the rock itself where no
// sun or sky reaches. 0 is black; BfCaves `cave_light`.
uniform vec3 cave_ambient : source_color = vec3(0.62, 0.62, 0.64);
uniform float cave_light : hint_range(0.0, 4.0) = 1.0;
// The least part of the cave light that an eye outside sees in a mouth, and
// how fast the mouth gets dark with depth.
uniform float mouth_dark : hint_range(0.0, 1.0) = 0.06;
// The sky light falls by e over this way (`CaveParams::sky_falloff_m`).
uniform float sky_falloff_m = 24.0;
// How much higher the ground of a mouth looks for its shadow, in metres.
uniform float shadow_lift_m : hint_range(0.0, 1.0) = 0.15;
// The light that the ground before a mouth throws on its walls and its roof.
uniform float thrown_light : hint_range(0.0, 2.0) = 0.4;
uniform float mouth_dark_power : hint_range(0.0, 12.0) = 4.0;
// How much darker the lower faces of a shape are than its tops (0: the
// same, 1: black under an overhang). The tops of the ledges then show.
uniform float cave_under_dark : hint_range(0.0, 1.0) = 0.55;
// A soft light from one side (world direction), so the cliffs get a lit
// side and a shaded side.
uniform vec3 cave_key_dir = vec3(0.45, 0.6, 0.35);
uniform float cave_key_part : hint_range(0.0, 1.0) = 0.35;
// The light round the camera: near rock is lighter, so the depth shows.
// At `near_light_m` the extra light is half of `near_light_gain`.
uniform float near_light_m = 14.0;
uniform float near_light_gain = 1.2;
// The daylight that comes down a shaft: a warm light on the patch under
// a hole (the sky visibility of the cones in `Caves::beam_light`).
uniform vec3 sky_light : source_color = vec3(1.0, 0.9, 0.75);
uniform float sky_light_strength : hint_range(0.0, 4.0) = 1.2;
// The haze of a cave with no sky: its colour, where it starts and where
// it is full. 0 in `haze_on` turns it off (the test view).
uniform vec3 cave_fog_colour : source_color = vec3(0.016, 0.013, 0.011);
uniform float haze_start_m = 18.0;
uniform float haze_end_m = 130.0;
uniform float haze_on : hint_range(0.0, 1.0) = 1.0;
// How much the camera is in a cave now (0 to 1, smooth; BfCaves). From
// outside, a mouth has only the smog fog, as the ground around it.
uniform float camera_in_cave : hint_range(0.0, 1.0) = 1.0;
// The fog near the sky (the same as the smog fog outside).
uniform vec3 smog_fog_colour : source_color = vec3(0.74, 0.60, 0.42);
uniform float smog_fog_density = 0.006;
// The low smog of the environment: under this height it gets thicker.
uniform float smog_height = 90.0;
uniform float smog_height_density = 0.0;
// The glow of the smog toward the sun: the direction to the sun (world)
// and the sun colour times its energy and the scatter of the fog.
uniform vec3 sun_dir = vec3(0.0, 1.0, 0.0);
uniform vec3 sun_scatter = vec3(0.0);
// The main rock colour of the mesh (linear light). A wall of this colour
// gets the family colour; lighter or darker walls keep their tone.
uniform vec3 rock_base = vec3(0.16, 0.085, 0.05);
// The colour families of the rock in this zone (linear light): three
// families, chosen by the recipe weights in BfCaves. A slow noise in
// the world picks one of them for each part of the caves.
uniform vec3 family_a = vec3(0.16, 0.085, 0.05);
uniform vec3 family_b = vec3(0.16, 0.085, 0.05);
uniform vec3 family_c = vec3(0.16, 0.085, 0.05);
// 0: each family keeps its own lightness; 1: all families are as light
// as the main rock.
uniform float family_level : hint_range(0.0, 1.0) = 0.75;
// A layer of one family is this many bands thick.
uniform float family_layers = 4.0;
// The part of a layer over which its family blends into the next one.
uniform float family_edge : hint_range(0.01, 1.0) = 0.45;
// The size of one family region, in metres.
uniform float family_cell_m = 110.0;
// 0: the colour of the mesh only, 1: the family colour.
uniform float family_part : hint_range(0.0, 1.0) = 0.85;
// The minerals in the layers of a mineral world: three colours, the part of
// the beds that has one, and the thickness of a bed.
uniform vec3 seam_a = vec3(0.0);
uniform vec3 seam_b = vec3(0.0);
uniform vec3 seam_c = vec3(0.0);
uniform float seam_part : hint_range(0.0, 1.0) = 0.0;
uniform float seam_m = 0.7;
// Each band of rock gets a small change of tone, each `strata_m` metres.
uniform float strata_m = 3.5;
uniform float strata_part : hint_range(0.0, 1.0) = 0.12;
// Wet patches: darker and a little more saturated.
uniform float wet_part : hint_range(0.0, 1.0) = 0.35;
// The glowing minerals: two colours and the strength of the light.
uniform vec3 mineral_colour_a : source_color = vec3(0.15, 0.85, 0.75);
uniform vec3 mineral_colour_b : source_color = vec3(0.95, 0.55, 0.15);
uniform float mineral_strength = 2.0;
// Within this distance a mineral glows less (`mineral_near_part` of its
// strength at the camera), in metres.
uniform float mineral_sharpness = 5.0;
uniform float mineral_near_m = 16.0;
uniform float mineral_near_part : hint_range(0.0, 1.0) = 0.35;
// The light of glowing water and crystals on the rock (baked).
uniform float baked_light : hint_range(0.0, 8.0) = 3.0;
// Forms with their own colour: how strong the thin lines are that water
// drew down their sides.
uniform float flow_lines : hint_range(0.0, 1.0) = 0.5;
// The glow of the smoky air round the shafts of light: the three nearest
// shafts (BfCaves). xz: the middle, y: the radius of the glow, w: how
// strong it is now. `shaft_y`: the floor and the top of each one.
uniform vec4 shaft_air[3];
uniform vec2 shaft_y[3];
uniform vec3 shaft_colour : source_color = vec3(1.0, 0.86, 0.62);
// The cavern with the glowing points on its roof (`Caves::star_chamber`):
// its middle, its half size in each direction (0: no such cavern), the
// colour of the points and of the air, and the strength of their light.
uniform vec3 star_at;
uniform vec3 star_size = vec3(0.0);
uniform vec3 star_colour = vec3(0.10, 0.42, 0.62);
uniform float star_light : hint_range(0.0, 4.0) = 0.5;
uniform float star_haze : hint_range(0.0, 1.0) = 0.05;
uniform float star_glow : hint_range(0.0, 8.0) = 1.6;
// One point has a cell of this size, in metres.
uniform float star_cell_m = 2.2;
// A planet with a geology (`caves/grain.rs`): 1 turns this on. The rock then
// shows its beds and its cracks at the places where the mesh has them.
uniform float planet : hint_range(0.0, 1.0) = 0.0;
// The colours of the two rocks (linear light): the hard beds and the soft.
uniform vec3 rock_hard[2];
uniform vec3 rock_soft[2];
// For each rock: how flat its faces are, how strong its beds show, how strong
// its cracks show, the cracks for each block side.
uniform vec4 rock_break[2];
// For each rock: speckles, veins, the shine of ice, the drips of water.
uniform vec4 rock_look[2];
// For each rock: the form that its minerals or its layers draw on a wall
// (`Pattern` in caves.rs), and its size in metres.
uniform vec2 rock_form[2];
// The beds: hard part, how far it stands out, tone, colour.
uniform vec4 beds[16];
// The thickness of a bed, the rise of the beds (x, z), the side of a block.
uniform vec4 bed_lie = vec4(3.0, 0.0, 0.0, 3.0);
// The folds: the direction (x, z), the height, radians for each metre.
uniform vec4 bed_fold = vec4(1.0, 0.0, 0.0, 0.1);
// The skins (`SKINS` in caves/kinds/mod.rs): how much shows of the beds, the
// cracks, the drips and the veins; the colour of the coat and its part.
uniform vec4 skin_how[8];
uniform vec4 skin_coat[8];
// The two directions of the cracks (x, z).
uniform vec4 crack_ways = vec4(1.0, 0.0, 0.0, 1.0);
#ifdef FAR_WALLS
// The far walls show only past this distance from the camera, where the
// near walls may have no mesh (BfCaves `mesh_radius_m`).
uniform float near_cut_m = 80.0;
#endif

varying vec2 grain_uv;
varying vec3 world_pos;
varying vec3 world_nrm;
varying vec4 baked;
// The skin of the wall, one for each triangle: between two corners with other
// skins the number went through the skins between, a bright fringe.
varying flat float skin_here;
// 1 on the rock of the other side of the contact, for each triangle too.
varying flat float side_here;
// The ground above the wall: its colour, and the depth of the wall under it
// in metres (at most GROUND_DEPTH_M).
varying vec4 ground;
const float GROUND_DEPTH_M = 4.0;

// A cheap hash and value noise (0 to 1) for the colour regions, the
// bands and the wet patches.
float hash3(vec3 p) {
	p = fract(p * vec3(0.1031, 0.1030, 0.0973));
	p += dot(p, p.yxz + 33.33);
	return fract((p.x + p.y) * p.z);
}

// The eight corners share their numbers: the same values as `hash3` of each
// corner, for less than half of the work.
float noise3(vec3 p) {
	vec3 i = floor(p);
	vec3 f = p - i;
	f = f * f * (3.0 - 2.0 * f);
	const vec3 k = vec3(0.1031, 0.1030, 0.0973);
	vec3 lo = fract(i * k);
	vec3 hi = fract((i + 1.0) * k);
	// The corners in x and y: (0, 0), (1, 0), (0, 1), (1, 1).
	vec4 x = vec4(lo.x, hi.x, lo.x, hi.x);
	vec4 y = vec4(lo.y, lo.y, hi.y, hi.y);
	vec4 flat_sum = x + y;
	vec4 mixed = 2.0 * x * y + 33.33 * flat_sum;
	vec2 z = vec2(lo.z, hi.z);
	vec2 up = z * (z + 33.33);
	vec4 d0 = mixed + up.x;
	vec4 d1 = mixed + up.y;
	vec4 n = mix(fract((flat_sum + 2.0 * d0) * (z.x + d0)), fract((flat_sum + 2.0 * d1) * (z.y + d1)), f.z);
	vec2 m = mix(n.xz, n.yw, f.x);
	return mix(m.x, m.y, f.y);
}

// The colour of the family for a noise value (0 to 1): a, then b, then c.
vec3 family_of(float r) {
	return r < 0.5 ? mix(family_a, family_b, smoothstep(0.3, 0.46, r))
		: mix(family_b, family_c, smoothstep(0.54, 0.7, r));
}

// The mineral of a bed (rgb), and 1 if it has one.
vec4 seam_of(float bed) {
	float r = hash3(vec3(bed, 29.0, 5.0));
	float which = fract(r * 57.0);
	vec3 c = which < 0.34 ? seam_a : (which < 0.67 ? seam_b : seam_c);
	// Some beds are strong and some are faint.
	return vec4(c, 1.0) * step(r, seam_part) * (0.35 + 0.65 * fract(r * 391.0));
}

// A thin dark line where `v` (in metres) is 0. `px` is one pixel in metres.
float line(float v, float wide, float px) {
	return (1.0 - smoothstep(wide * 0.5, wide * 0.5 + max(px, wide * 0.6), abs(v)))
		* min(1.0, 2.5 * wide / max(px, 0.0001));
}

// The cell of a grid of hexagons at `p` (its sides are 1 wide): the number of
// the cell, and 0 in its middle to 0.5 at its edge.
vec3 hexagon(vec2 p) {
	const vec2 s = vec2(1.0, 1.7320508);
	vec4 c = floor(vec4(p, p - vec2(0.5, 1.0)) / s.xyxy) + 0.5;
	vec4 h = vec4(p - c.xy * s, p - (c.zw + 0.5) * s);
	vec4 r = dot(h.xy, h.xy) < dot(h.zw, h.zw) ? vec4(h.xy, c.xy) : vec4(h.zw, c.zw + 9.73);
	vec2 q = abs(r.xy);
	return vec3(r.zw, max(dot(q, s * 0.5), q.x));
}

// The forms of the rocks (`Pattern` in caves.rs). Each changes the colour of
// the stone and how far its surface stands out, in metres. `at` is the place on
// the wall (across, up), `h` the height over the beds, `px` a pixel in metres.
void draw_form(int form, float size, vec3 p, vec3 n, vec2 at, float h, float px,
		vec3 pale, inout vec3 stone, inout float relief) {
	float seen = 1.0 - smoothstep(0.1, 0.4, px / size);
	if (seen <= 0.0) {
		return;
	}
	if (form == 2) {
		// Granite: three sets of cracks. No two lie the same way apart, each
		// one opens and closes along its way, and some are only a hair wide.
		vec3 q = vec3(dot(p.xz, crack_ways.xy), h * 0.8, dot(p.xz, crack_ways.zw)) / size;
		q += 0.09 * sin(q.yzx * 1.9 + 2.0);
		vec3 k = floor(q);
		vec3 at_k = 0.15 + 0.7 * vec3(hash3(vec3(k.x, 1.0, 5.0)), hash3(vec3(k.y, 2.0, 5.0)),
				hash3(vec3(k.z, 3.0, 5.0)));
		vec3 off = fract(q) - at_k;
		vec3 block = k + step(vec3(0.0), off);
		vec3 d = abs(off) * size;
		// A face does not show the set of cracks that it lies along.
		vec3 lies = abs(vec3(dot(n.xz, crack_ways.xy), n.y, dot(n.xz, crack_ways.zw)));
		vec3 open_to = vec3(noise3(vec3(k.x * 5.3, q.yz * 0.7)), noise3(vec3(k.y * 5.3, q.zx * 0.7)),
				noise3(vec3(k.z * 5.3, q.xy * 0.7)));
		// (It fades out as the face turns: a sudden end was a line of dots.)
		open_to = smoothstep(vec3(0.42), vec3(0.75), open_to) * (1.0 - smoothstep(vec3(0.55), vec3(0.8), lies));
		vec3 wide = 0.008 + 0.07 * open_to * open_to;
		vec3 gap = (1.0 - smoothstep(wide * 0.4, wide + px, d)) * smoothstep(vec3(0.0), vec3(0.3), open_to);
		gap *= wide / max(wide, vec3(px));
		float crack = max(gap.x, max(gap.y, gap.z));
		// (The next set of cracks starts at 0.15 of a block. Where the round edge went
		// past that, it stopped at once: a line of stitches.)
		vec3 round_off = (1.0 - smoothstep(vec3(0.0), vec3(min(0.32, 0.14 * size)), d)) * open_to;
		float worn = max(round_off.x, max(round_off.y, round_off.z));
		// Dust fills the cracks of a floor: with their full depth they looked
		// like hoses that lie there.
		float dusty = 1.0 - 0.75 * smoothstep(0.55, 0.85, n.y);
		crack *= dusty;
		worn *= dusty;
		float own = hash3(block + 2.0);
		stone *= 1.0 + ((own - 0.5) * 0.12 - 0.5 * crack - 0.1 * worn) * seen;
		// (A crack is as thin as a pixel: as a shape it was a row of teeth.)
		relief -= 0.16 * worn * worn * seen;
		float near = (1.0 - smoothstep(0.008, 0.03, px)) * (1.0 - crack);
		if (near > 0.0) {
			float gem = smoothstep(0.68, 0.78, noise3(p * 26.0));
			stone = mix(stone, pale * 1.15, gem * 0.35 * near);
		}
	} else if (form == 3) {
		// Salt: a floor that dried in plates, with white ridges that the salt
		// pushed up between them. On a wall, nests of cubes whose faces are pits
		// with square steps, because the edges of a cube grow faster.
		float floor_part = smoothstep(0.6, 0.85, n.y);
		if (floor_part > 0.0) {
			vec2 q = p.xz / (size * 1.7);
			q += 0.3 * sin(q.yx * 1.9 + 1.5 * sin(q * 0.9));
			vec3 cell = hexagon(q);
			float high = noise3(vec3(q * 1.3, 4.0));
			float ridge = smoothstep(0.47 - 0.07 * high - px / size, 0.5, cell.z) * smoothstep(0.2, 0.5, high);
			stone = mix(stone, pale * 1.25, (0.12 + 0.5 * ridge) * seen * floor_part);
			relief += 0.07 * ridge * seen * floor_part;
		}
		float nest = smoothstep(0.57, 0.64, noise3(p * 0.21 + 9.0)) * (1.0 - floor_part) * seen;
		if (nest > 0.0) {
			vec2 q = at / size * 1.6;
			vec2 cell = floor(q);
			float own = hash3(vec3(cell, 6.0));
			// Some places have four small cubes in the place of a large one.
			float half_size = own < 0.45 ? 2.0 : 1.0;
			vec2 f = abs(fract(q * half_size) - 0.5) * 2.0;
			float e = max(f.x, f.y);
			float steps = floor(e * 4.0) / 4.0;
			float grown = step(0.3, hash3(vec3(floor(q * half_size), 2.0)));
			stone = mix(stone, pale * (0.8 + 0.4 * own), 0.55 * nest);
			stone *= 1.0 + (steps - 0.5) * 0.4 * grown * nest;
			relief += steps * 0.1 / half_size * grown * nest;
		}
	} else if (form == 4) {
		// Sandstone: old dunes. Each set of thin beds leans its own way, and the
		// next set cuts it off.
		float u = h / size + 0.35 * sin(p.x * 0.11) + 0.3 * sin(p.z * 0.09);
		float k = floor(u);
		float a = 6.283 * hash3(vec3(k, 3.0, 9.0));
		float lean = 0.25 + 0.4 * hash3(vec3(k, 8.0, 1.0));
		float c = (h + lean * dot(p.xz, vec2(cos(a), sin(a)))) / 0.17;
		float thin = 1.0 - smoothstep(0.03, 0.12, px);
		float wave = 0.5 + 0.5 * sin(c * 6.283);
		float band = hash3(vec3(floor(c * 0.25), k, 5.0)) - 0.5;
		float cut = 1.0 - smoothstep(0.0, 0.05, fract(u));
		// The thin beds stand out in patches that the wind wore, never on a floor:
		// all over the rock they were the stripes of a zebra.
		float wall = 1.0 - smoothstep(0.5, 0.75, n.y);
		thin *= wall;
		if (thin > 0.0) {
			thin *= smoothstep(0.4, 0.66, noise3(p * 0.16 + k * 3.7));
		}
		float low = 0.45 + 0.55 * wall;
		stone *= 1.0 + (0.1 * (wave - 0.5) * thin + 0.26 * band * low - 0.4 * cut * low) * seen;
		// The light needs a few pixels for each bed: with less, it drew them as
		// hard stripes.
		relief += 0.008 * wave * thin * seen * (1.0 - smoothstep(0.006, 0.02, px));
	} else if (form == 5) {
		// Ice: white sheets of old cracks, and rows of bubbles between them.
		vec3 b = p + 0.35 * sin(p.yzx * 0.8);
		vec2 far = vec2(dot(b, vec3(0.62, 0.55, 0.56)), dot(b, vec3(-0.51, 0.74, 0.44))) / size;
		vec2 d = abs(fract(far) - 0.5) * size;
		vec2 open_to = step(vec2(hash3(vec3(floor(far), 2.0)), hash3(vec3(floor(far), 7.0))), vec2(0.7));
		vec2 white = (1.0 - smoothstep(vec2(0.0), vec2(0.05 + px, 0.16 + px), d)) * open_to;
		stone = mix(stone, pale * 1.45, max(white.x, 0.5 * white.y) * 0.7 * seen);
		relief += 0.04 * white.x * seen;
	} else if (form == 6) {
		// Gypsum: a crust of long blades, in patches. Between them the beds of
		// the rock stay bare, and feet wore the blades of a floor flat.
		float crust = smoothstep(0.46, 0.6, noise3(p * 0.16 + 3.0));
		crust *= mix(1.0, 0.3, smoothstep(0.5, 0.8, n.y));
		crust *= 1.0 - smoothstep(0.03, 0.12, px / size);
		if (crust > 0.0) {
			vec3 cell = hexagon(at / size + 0.25 * sin(at.yx * 1.1));
			float turn = 6.283 * hash3(vec3(cell.xy, 5.0));
			vec2 q = at / size + 0.12 * sin(at.yx / size * 2.0);
			float across = dot(q, vec2(cos(turn), sin(turn))) * 6.0;
			// It is 0 where one blade ends and the next starts: they do not stand
			// out alike, and a jump there was a dashed line.
			float blade = 1.0 - abs(fract(across) - 0.5) * 2.0;
			float own = hash3(vec3(floor(across), cell.x, cell.y));
			float rim = smoothstep(0.36, 0.5, cell.z);
			stone = mix(stone, pale * (0.92 + 0.22 * own), 0.4 * crust);
			// Some blades stand out and the most lie flat. All of them alike, the
			// wall had the stripes of a zebra.
			float stands = (0.2 + 0.8 * own * own) * (1.0 - smoothstep(0.012, 0.05, px / size));
			stone *= 1.0 + (0.1 * (blade - 0.5) * stands - 0.1 * rim) * crust;
			// The slope of the wall comes from this: a jump in it is a dark line.
			relief += (0.055 * blade * stands * (1.0 - rim) - 0.07 * rim) * crust;
		}
	} else if (form == 7) {
		// Mud: plates with open cracks between them, curled up at the edge. On a
		// wall only the thin beds show.
		float floor_part = smoothstep(0.6, 0.85, n.y);
		if (floor_part > 0.0) {
			vec2 q = p.xz / size;
			q += 0.24 * sin(q.yx * 2.3 + 1.7 * sin(q * 1.1));
			vec3 cell = hexagon(q);
			float own = hash3(vec3(cell.xy, 4.0));
			float gap = 0.02 + 0.045 * noise3(vec3(p.xz * 0.3, 7.0));
			float crack = smoothstep(0.485 - gap - 0.5 * px / size, 0.505 - gap, cell.z);
			float curl = smoothstep(0.28, 0.45 - gap, cell.z) * (1.0 - crack);
			stone *= 1.0 + (0.2 * (own - 0.5) + 0.14 * curl - 0.68 * crack) * seen * floor_part;
			relief += (0.05 * curl - 0.08 * crack) * seen * floor_part;
		}
	} else if (form == 8) {
		// Ironstone: a box of thin hard plates stays where the soft rock between
		// them went. It comes in nests, small and large. The rest is smooth, with
		// rings of rust.
		float where_to = noise3(p * 0.15 + 21.0);
		float nest = smoothstep(0.47, 0.56, where_to) * (1.0 - 0.75 * smoothstep(0.6, 0.85, n.y)) * seen;
		float ring = abs(fract(where_to * 9.0) - 0.5) * 2.0;
		stone *= 1.0 + 0.28 * (ring - 0.5) * (1.0 - nest) * seen;
		if (nest > 0.0) {
			vec2 q = at / size * (where_to > 0.62 ? 1.0 : 1.8);
			q += 0.24 * sin(q.yx * 2.1 + 1.2 * sin(q * 0.8));
			vec3 cell = hexagon(q);
			float own = hash3(vec3(cell.xy, 4.0));
			float wide = 0.03 + 0.05 * own;
			float fin = smoothstep(0.5 - wide - px / size, 0.5 - wide * 0.5, cell.z);
			stone *= 1.0 + (0.3 * (own - 0.5) - 0.42 * (1.0 - fin) * smoothstep(0.0, 0.4, cell.z)) * nest;
			stone = mix(stone, pale * 1.1, 0.45 * fin * nest);
			relief += 0.16 * fin * nest;
		}
	} else if (form == 9) {
		// Limestone: running water leaves hollows like the print of a spoon, with
		// sharp rims. Fast water makes small ones, slow water large ones. Where
		// it only drips, it cuts grooves with ribs between them.
		float where_to = noise3(p * vec3(0.17, 0.3, 0.17) + 11.0);
		float steep = 1.0 - smoothstep(0.55, 0.8, abs(n.y));
		// Mud fills the hollows of a floor: only their rims still show.
		float spoon = smoothstep(0.47, 0.58, where_to) * seen * (1.0 - 0.65 * smoothstep(0.55, 0.85, n.y));
		float groove = smoothstep(0.44, 0.34, where_to) * steep * (1.0 - smoothstep(0.03, 0.11, px));
		if (spoon > 0.0) {
			float grow = where_to > 0.66 ? 0.55 : 1.15;
			vec2 q = at / (size * grow) * vec2(0.75, 1.1);
			q += 0.26 * sin(q.yx * 1.7 + 1.4 * sin(q * 0.9));
			vec3 cell = hexagon(q);
			float bowl = min(cell.z * 2.0, 1.0);
			bowl *= bowl;
			float own = hash3(vec3(cell.xy, 4.0));
			stone *= 1.0 + (0.34 * bowl * bowl - 0.16 + 0.12 * (own - 0.5)) * spoon;
			relief += 0.17 * size * grow * bowl * spoon;
		}
		if (groove > 0.0) {
			float across = at.x + 0.12 * sin(h * 0.9 + at.x) + 0.05 * sin(h * 2.7);
			float rib = abs(fract(across / 0.42) - 0.5) * 2.0;
			rib *= rib;
			stone *= 1.0 + (0.3 * rib - 0.12) * groove;
			relief += 0.075 * rib * groove;
		}
		// Rows of flint, dark and round, in some of the beds.
		float row = floor(h / 2.3);
		if (hash3(vec3(row, 2.0, 7.0)) > 0.6 && steep > 0.0 && px < 0.2) {
			float x = at.x / 0.9 + 3.0 * hash3(vec3(row, 5.0, 1.0));
			float own = hash3(vec3(floor(x), row, 3.0));
			vec2 d = vec2((fract(x) - 0.5) * 0.9, (fract(h / 2.3) - 0.35 - 0.1 * own) * 2.3);
			float knob = 1.0 - smoothstep(0.05 + 0.13 * own, 0.09 + 0.16 * own + px, length(d * vec2(0.7, 1.4)));
			knob *= step(0.35, own) * steep;
			stone *= 1.0 - 0.62 * knob;
			relief += 0.05 * knob;
		}
	}
}

float luma(vec3 c) {
	return dot(c, vec3(0.2126, 0.7152, 0.0722));
}

void vertex() {
	// One planar map: the plane that faces the normal most.
	vec3 n = abs(NORMAL);
	vec3 p = VERTEX * grain_scale;
	grain_uv = n.y >= max(n.x, n.z) ? p.xz : (n.x >= n.z ? p.zy : p.xy);
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	world_nrm = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
	baked = CUSTOM1;
	side_here = baked.a > 0.2 && baked.a < 0.7 ? 1.0 : 0.0;
	skin_here = floor(max(-UV.y - 1.0, 0.0) + 0.02);
	// The colour is stored as its square root (8 bits hold dark tones better).
	ground = vec4(CUSTOM0.rgb * CUSTOM0.rgb, CUSTOM0.a * GROUND_DEPTH_M);
	// On the ground of a mouth the grain lies as on the terrain, also on a
	// steep slope.
	if (ground.a < 0.05) {
		grain_uv = p.xz;
	}
	// The ground of a mouth lies a few centimetres under the terrain, and the
	// triangles of the two cut each other: scraps of it lay on the slope. So its
	// depth is that of a point behind it. Its place on the screen stays, and
	// through the hole in the terrain it looks the same.
	vec4 seen = MODELVIEW_MATRIX * vec4(VERTEX, 1.0);
	POSITION = PROJECTION_MATRIX * seen;
	float back = planet * (1.0 - smoothstep(0.6, 1.8, ground.a));
	if (back > 0.0) {
		bool flat_view = PROJECTION_MATRIX[3][3] > 0.5;
		float far_m = flat_view ? 0.0 : length(seen.xyz);
		vec3 along = flat_view ? vec3(0.0, 0.0, -1.0) : seen.xyz / max(far_m, 0.01);
		vec4 behind = PROJECTION_MATRIX * vec4(seen.xyz + along * back * (0.6 + 0.02 * far_m), 1.0);
		POSITION.z = behind.z / behind.w * POSITION.w;
	}
}

void fragment() {
	float dist = length(VERTEX);
#ifdef FAR_WALLS
	if (dist < near_cut_m) {
		discard;
	}
#endif
	float g = texture(grain, grain_uv).r;
	float sky = clamp(COLOR.a, 0.0, 1.0);
	// 1 deep in the cave, 0 at a mouth in the open light.
	float inside = 1.0 - smoothstep(0.35, 0.85, sky);

	// The colour: the mesh colour keeps its tone (layers, cracks), and
	// deep in a cave its hue comes from the family of this region.
	vec3 base = COLOR.rgb;
	// The ground colour goes over the lip and ends about a metre down. A
	// flat floor under the open sky keeps some of its dust.
	vec3 nw = normalize(world_nrm);
	// How far the small rock stands out here, in metres (planets only).
	float relief = 0.0;
	// 0.5 where the wall turns from one plane of the grain to the next one.
	float next_to = 0.0;
	// The rock of the other side of the contact has 0.4 here.
	int side = 0;
	if (planet > 0.5) {
		side = int(side_here + 0.5);
		// Flat faces: the normal of the triangle itself.
		vec3 face = normalize(cross(dFdx(VERTEX), dFdy(VERTEX)));
		face = (INV_VIEW_MATRIX * vec4(face, 0.0)).xyz;
		face *= dot(face, nw) < 0.0 ? -1.0 : 1.0;
		// Only a true edge of a block gets them. On a wall that bends slowly each
		// triangle of the mesh had a light of its own, like a heap of paper.
		float edge_here = smoothstep(0.05, 0.24, 1.0 - dot(face, nw));
		nw = normalize(mix(nw, face, rock_break[side].x * edge_here * smoothstep(0.25, 1.8, ground.a)));
		NORMAL = normalize((VIEW_MATRIX * vec4(nw, 0.0)).xyz);
		// The grain lies on the plane that the wall faces most, and between two
		// planes it goes over from one to the other. (One plane for each triangle
		// made patches with hard edges.) Close to the eye it gets a finer layer.
		vec3 flat_to = abs(nw);
		vec3 gp = world_pos * grain_scale;
		vec2 guv;
		vec2 guv_2;
		if (flat_to.y >= max(flat_to.x, flat_to.z)) {
			guv = gp.xz;
			guv_2 = flat_to.x >= flat_to.z ? gp.zy : gp.xy;
			next_to = flat_to.y - max(flat_to.x, flat_to.z);
		} else if (flat_to.x >= flat_to.z) {
			guv = gp.zy;
			guv_2 = flat_to.y >= flat_to.z ? gp.xz : gp.xy;
			next_to = flat_to.x - max(flat_to.y, flat_to.z);
		} else {
			guv = gp.xy;
			guv_2 = flat_to.y >= flat_to.x ? gp.xz : gp.zy;
			next_to = flat_to.z - max(flat_to.y, flat_to.x);
		}
		next_to = 0.5 - 0.5 * smoothstep(0.0, 0.2, next_to);
		float fine = 1.0 - smoothstep(3.0, 14.0, dist);
		// (The size of a pixel by its length: a sum of the axes is 0 on some
		// slopes, and the fine grain was drawn there as stripes.)
		vec2 pixel_x = vec2(length(dFdx(gp)), 0.0);
		vec2 pixel_y = vec2(0.0, length(dFdy(gp)));
		float rough_g = textureGrad(grain, guv * 1.7, pixel_x * 1.7, pixel_y * 1.7).r;
		bool two = next_to > 0.01 && dist < 45.0;
		if (two) {
			rough_g = mix(rough_g, textureGrad(grain, guv_2 * 1.7, pixel_x * 1.7, pixel_y * 1.7).r, next_to);
		}
		float fine_g = 0.8;
		if (fine > 0.0) {
			fine_g = textureGrad(grain, guv.yx * 11.0, pixel_x * 11.0, pixel_y * 11.0).r;
			if (two) {
				fine_g = mix(fine_g, textureGrad(grain, guv_2.yx * 11.0, pixel_x * 11.0, pixel_y * 11.0).r, next_to);
			}
		}
		// Far away only the large blots of the grain are left: they looked like a
		// picture out of focus.
		float blot = 0.55 * (1.0 - 0.7 * smoothstep(5.0, 18.0, dist));
		g = mix(mix(1.0, 0.8, 0.55), mix(1.0, rough_g, 0.55), blot / 0.55) * mix(1.0, 0.35 + 1.1 * fine_g, 0.7 * fine);
		// Some rock is worn smooth, and some is rough.
		float worn_to = smoothstep(0.3, 0.7, noise3(world_pos * 0.23 + 60.0));
		// One bump all over looked like leather. A floor of dust is nearly flat.
		worn_to *= worn_to * (1.0 - 0.6 * smoothstep(0.75, 0.95, nw.y));
		relief = rough_g * mix(0.01, 0.07, worn_to) + fine_g * mix(0.003, 0.014, worn_to) * fine;
		// With the tile of the rock, the grain is a tone and hardly a shape: the
		// texels of it, so large, were a weave of small ridges on the wall.
		relief *= relief_on > 0.0 ? 0.2 : 1.0;
	}
	vec2 tile = world_pos.xz / ground_tile_m;
	vec2 tile_dx = dFdx(tile);
	vec2 tile_dy = dFdy(tile);
	if (ground.a < GROUND_DEPTH_M - 0.01) {
		float edge_m = ground.a + (noise3(world_pos * 0.9) - 0.5) * 0.9 * min(ground.a * 2.0, 1.0);
		float bare = smoothstep(0.12, 1.3, edge_m);
		// The dust fades out before the depth is at its limit. Without the
		// fade it stopped at once there: a floor patch with a zigzag edge.
		float dust = smoothstep(0.55, 0.9, nw.y) * smoothstep(0.7, 0.95, sky)
			* (1.0 - smoothstep(1.5, GROUND_DEPTH_M - 0.1, ground.a));
		float own_rock = bare * (1.0 - 0.6 * dust);
		// The terrain has its own tile, near as it is and far as patches.
		mat2 far_turn = mat2(vec2(0.83, 0.56), vec2(-0.56, 0.83)) * 0.11;
		float patchy = textureLod(ground_tile, far_turn * tile, 2.5).r / ground_flat - 1.0;
		patchy = (clamp(patchy * 9.0, -1.0, 1.0) - 1.0) * 0.17;
		// On a wall the tile lies on the wall and the layers show by height, as
		// the terrain has them (`terrain_light.gdshader`).
		float cliff = planet * (1.0 - smoothstep(0.52, 0.76, nw.y));
		if (cliff > 0.5) {
			tile = (abs(nw.x) > abs(nw.z) ? world_pos.zy : world_pos.xy) / ground_tile_m;
			tile_dx = vec2(length(dFdx(world_pos)), 0.0) / ground_tile_m;
			tile_dy = vec2(0.0, length(dFdy(world_pos))) / ground_tile_m;
		}
		float near_grain = textureGrad(ground_tile, tile, tile_dx, tile_dy).r;
		// The grit near the eye, with the numbers of the terrain: without it the
		// ground of a mouth showed as a smooth ring.
		float level = 0.5 * log2(max(max(dot(tile_dx, tile_dx), dot(tile_dy, tile_dy)), 1e-10) * 65536.0);
		if (planet > 0.5 && own_rock < 0.95 && level < 0.6) {
			float grit = textureLod(ground_tile, tile.yx * 5.3, max(round(level + 2.4), 0.0)).r;
			near_grain *= mix(1.0, grit / ground_flat, 0.8 * (1.0 - smoothstep(-0.6, 0.6, level)));
			if (level < -1.6) {
				grit = textureLod(ground_tile, tile * 23.0, max(round(level + 4.5), 0.0)).r;
				near_grain *= mix(1.0, grit / ground_flat, 0.8 * (1.0 - smoothstep(-2.8, -1.6, level)));
			}
		}
		float near_tone = 1.0 + (near_grain * ground_gain - 1.0) * mix(1.5, 1.0, cliff);
		vec3 land = ground.rgb * (1.0 + patchy * vec3(0.55, 0.8, 1.05));
		if (cliff > 0.0 && bed_map_m > 0.0) {
			float bed_at = world_pos.y + 1.5 * sin(world_pos.x * 0.071 + 1.3 * sin(world_pos.z * 0.043))
				+ 0.8 * sin(world_pos.z * 0.19 + world_pos.x * 0.05) - dot(bed_lean, world_pos.xz) - bed_low;
			float bed_px = (abs(dFdx(world_pos.y)) + abs(dFdy(world_pos.y))) / bed_map_m * 2048.0;
			vec3 bed = textureLod(bed_map, vec2(0.5, bed_at / bed_map_m), log2(max(bed_px, 1.0))).rgb;
			land = mix(land, bed, 0.8 * cliff);
		}
		if (ripple_wind != vec2(0.0) && own_rock < 1.0) {
			// Sand to the edge of the rock, as the terrain has it.
			vec2 across = vec2(-ripple_wind.y, ripple_wind.x);
			vec2 at = vec2(dot(world_pos.xz, ripple_wind), dot(world_pos.xz, across));
			vec3 r = texture(ripple_map, at / ripple_map_m).rgb * 2.0 - 1.0;
			land *= 1.0 + r.r;
			near_tone = mix(near_tone, 1.0, 0.75);
			vec2 lean = (ripple_wind * r.g + across * r.b) * (1.0 - own_rock);
			nw = normalize(nw - vec3(lean.x, 0.0, lean.y));
			NORMAL = normalize((VIEW_MATRIX * vec4(nw, 0.0)).xyz);
		}
		base = mix(land, base, own_rock);
		g = mix(near_tone, g, own_rock);
	}
	float tone = luma(base) / max(luma(rock_base), 0.001);
	// The open front of a mouth is the same cliff: the beds of the land go on
	// in it until the light ends.
	if (planet > 0.5 && bed_map_m > 0.0 && inside < 0.98 && ground.a > 0.8) {
		float bed_at = world_pos.y + 1.5 * sin(world_pos.x * 0.071 + 1.3 * sin(world_pos.z * 0.043))
			+ 0.8 * sin(world_pos.z * 0.19 + world_pos.x * 0.05) - dot(bed_lean, world_pos.xz) - bed_low;
		float bed_px = (abs(dFdx(world_pos.y)) + abs(dFdy(world_pos.y))) / bed_map_m * 2048.0;
		vec3 bed = textureLod(bed_map, vec2(0.5, bed_at / bed_map_m), log2(max(bed_px, 1.0))).rgb;
		base = mix(base, bed * 0.9, 0.8 * (1.0 - inside) * smoothstep(0.8, 2.0, ground.a));
	}
	// The families go in thick layers of rock: in height a family
	// changes only at the edge of a layer (a line on a wall, as in real
	// rock); across a layer it changes slowly, over `family_cell_m`.
	// The edge of a layer is wavy and soft (`family_edge` of a layer),
	// so on a column it does not look like a painted line.
	float broad = noise3(world_pos * 0.04);
	// Only the plain worlds have the bands and the families.
	float warp = planet > 0.5 ? 0.0 : broad * 6.0 + (noise3(world_pos * 0.3) - 0.5) * 2.0;
	vec3 family = vec3(0.0);
	if (planet > 0.5) {
		// The rock of a planet has its own colours, below.
	} else if (seam_part > 0.0) {
		// In a mineral world the beds of the minerals make the layers.
		family = family_of(broad);
	} else {
		float lt = (world_pos.y + warp) / (strata_m * family_layers);
		float layer = floor(lt);
		float edge = clamp((fract(lt) - (1.0 - family_edge)) / family_edge, 0.0, 1.0);
		vec2 cell = world_pos.xz / family_cell_m;
		family = mix(family_of(noise3(vec3(cell.x, layer * 0.37, cell.y))),
			family_of(noise3(vec3(cell.x, (layer + 1.0) * 0.37, cell.y))), edge);
	}
	// A light family is made a little darker and a dark one a little
	// lighter, so no region glows in the dim light.
	family *= pow(luma(rock_base) / max(luma(family), 0.001), family_level);
	float own = planet > 0.5 ? clamp(baked.a * 2.5 - 1.5, 0.0, 1.0) : baked.a;
	bool crystal = UV.y > 1.5;
	// Under 0 is the skin of the wall (`with_skin` in cave_mesh.rs).
	float coded = max(-UV.y - 1.0, 0.0);
	int skin = min(int(skin_here + 0.5), 7);
	vec3 rock = mix(base, family * tone, family_part * inside * (1.0 - own));
	// The minerals of the world, in beds. The rock of a cave is dim: a white
	// bed is made darker, so it does not glow. Far away the beds go over
	// into their mean.
	if (planet > 0.5) {
		vec4 how = rock_break[side];
		vec4 look = rock_look[side];
		vec4 worn = skin_how[skin];
		how.yz *= worn.xy;
		look.yw *= vec2(worn.w, worn.z);
		vec2 at = world_pos.xz;
		float steep = 1.0 - smoothstep(0.75, 0.95, abs(nw.y));
		// The height over the lowest bed (`GrainWorld::bed_base`).
		float h = world_pos.y + bed_fold.z * sin(dot(at, bed_fold.xy) * bed_fold.w) - dot(at, bed_lie.yz);
		float u = h / bed_lie.x;
		float px = fwidth(h);
		float k = floor(u);
		float f = u - k;
		vec4 bed = beds[int(mod(k, 16.0))];
		float soft = clamp(px / bed_lie.x, 0.015, 0.5);
		float hard = smoothstep(0.0, soft, f) * (1.0 - smoothstep(bed.x, bed.x + soft, f));
		// Far away the beds go over into their mean.
		hard = mix(hard, 0.5, smoothstep(0.2, 0.7, px / bed_lie.x));
		float part = mix(0.5 + 0.5 * (broad - 0.3), hard, how.y);
		vec3 stone = mix(rock_soft[side], rock_hard[side], part);
		stone *= 1.0 + bed.z * 0.16 * how.y;
		// The upper edge of a hard bed is worn light, and the soft bed under
		// the next one lies in its shade.
		stone *= 1.0 + 0.35 * how.y * steep * hard * smoothstep(bed.x - 0.12, bed.x, f);
		stone *= 1.0 - 0.5 * how.y * (1.0 - hard) * smoothstep(mix(bed.x, 1.0, 0.35), 1.0, f);
		// Thin beds in the thick ones.
		float thin_m = bed_lie.x * mix(0.09, 0.2, bed.w);
		float v = h / thin_m;
		float seam = line((fract(v) - 0.5) * thin_m, 0.022, px);
		stone *= 1.0 - (0.5 * hash3(vec3(floor(v), 3.0, 1.0)) + 0.15) * seam * how.y * mix(0.35, 1.0, steep);
		// The cracks: upright planes. In a bedded rock those of one bed do not
		// meet those of the next.
		if (how.z < 0.0 && own < 0.5 && !crystal) {
			// Columns of lava, six-sided and upright. Each has its own tone, and
			// breaks at its own heights.
			vec2 lava = at / how.w;
			lava += 0.17 * sin(lava.yx * 1.9 + 1.3 * sin(lava * 0.7));
			vec3 cell = hexagon(lava);
			float cell_px = max(length(fwidth(at)), 0.001) / how.w;
			float near_cell = (1.0 - smoothstep(0.12, 0.45, cell_px)) * -how.z;
			float own_r = hash3(vec3(cell.xy, 4.0));
			float wide = max(0.03 + 0.04 * own_r, cell_px);
			float groove = smoothstep(0.5 - wide, 0.5 - wide * 0.3, cell.z);
			float tall = 1.3 + 2.2 * hash3(vec3(cell.yx, 8.0));
			float joint = line((fract(world_pos.y / tall + own_r) - 0.5) * tall, 0.045, px) * steep;
			stone *= 1.0 + (0.42 * (own_r - 0.5) - 0.62 * max(groove, 0.7 * joint)) * near_cell;
			relief -= 0.1 * max(groove, joint) * near_cell;
		}
		int form = int(rock_form[side].x + 0.5);
		if (form > 1 && own < 0.5 && !crystal) {
			// The plane that the face lies on most: a map of it has no seams in
			// a flat wall.
			vec3 to = abs(nw);
			vec2 on = to.y > max(to.x, to.z) ? world_pos.xz : (to.x > to.z ? world_pos.zy : world_pos.xy);
			float pixel = max(length(dFdx(world_pos)), length(dFdy(world_pos)));
			vec3 plain = stone;
			float level = relief;
			draw_form(form, rock_form[side].y, world_pos, nw, on, h, pixel, rock_hard[side], stone, relief);
			// A glazed or a coated wall has less of it.
			float bare_part = mix(0.35, 1.0, clamp(max(worn.x, worn.y), 0.0, 1.0));
			stone = mix(plain, stone, bare_part);
			// The two maps of a form do not meet: there it lies flat.
			relief = mix(level, relief, bare_part * (1.0 - smoothstep(0.1, 0.45, next_to)));
		}
		if (how.z > 0.0) {
			float shift = how.y > 0.5 ? 0.5 * mod(k, 2.0) : 0.0;
			vec2 q = vec2(dot(at, crack_ways.xy), dot(at, crack_ways.zw)) / bed_lie.w * how.w + shift;
			vec2 off = (fract(q) - 0.5) * bed_lie.w / how.w;
			vec2 w = fwidth(q) * bed_lie.w / how.w;
			// The line is rough, and not each crack opened: it runs over one
			// bed or a few blocks, and ends.
			// (Not by the grain: with that, a crack was a band of dots.)
			off += (noise3(world_pos * 1.7 + 30.0) - 0.5) * 0.3;
			vec2 cell = floor(q);
			float row = how.y > 0.5 ? k : floor(h / (bed_lie.w * 1.3));
			vec2 open = step(vec2(hash3(vec3(cell.x, row, 5.0 + cell.y)), hash3(vec3(cell.y, row, 9.0 + cell.x))), vec2(0.6));
			// A wall that lies along a crack does not get dark all over.
			vec2 along = 1.0 - pow(abs(vec2(dot(nw.xz, crack_ways.xy), dot(nw.xz, crack_ways.zw))), vec2(4.0));
			// It gets thin and fades out, so it does not look drawn.
			float gone = smoothstep(0.3, 0.62, broad);
			float c = max(line(off.x, 0.012 + 0.02 * gone, w.x) * along.x * open.x, line(off.y, 0.012 + 0.02 * gone, w.y) * along.y * open.y);
			// It is a cut, so the light shows it. As a dark line it looked drawn. (With
			// the tile of the rock there are cuts enough, and this one is a stain.)
			c *= how.z * gone * mix(0.15, 1.0, steep);
			relief -= relief_on > 0.0 ? 0.0 : 0.09 * c;
			stone *= 1.0 - (relief_on > 0.0 ? 0.3 : 0.14) * c;
		}
		// Speckles of a grainy rock.
		stone *= 1.0 + look.x * (g - 0.7) * 1.3;
		// Veins and drips are lines in a slow swirl.
		if (look.y > 0.0) {
			// Broad grey clouds, and thin dark lines that come and go.
			float cloud = noise3(world_pos * vec3(0.16, 0.3, 0.16) + 40.0);
			float swirl = dot(world_pos, vec3(0.45, 0.6, 0.38)) + 7.0 * cloud + (g - 0.7) * 0.12;
			// A vein gets thin and wide again, as the crack it filled.
			float wide = 0.008 + 0.075 * smoothstep(0.3, 0.75, noise3(world_pos * 0.7 + 90.0));
			float vein = line((fract(swirl * 0.4) - 0.5) / 0.4, wide, fwidth(swirl));
			vein *= smoothstep(0.35, 0.65, broad + 0.4 * (cloud - 0.5));
			// A wall that lies along a vein does not get a blot.
			vec3 lean = vec3(0.45, 0.6, 0.38);
			vein *= smoothstep(0.12, 0.4, length(lean - nw * dot(lean, nw)));
			stone = mix(rock_hard[side], rock_soft[side], smoothstep(0.45, 0.8, cloud) * 0.8 * look.y);
			stone = mix(stone, rock_soft[side] * 0.55, vein * look.y * 0.85);
		}
		vec4 coat = skin_coat[skin];
		// The water that left the coat ran through this rock, so the coat has some
		// of its colour. Cream on pink was a pattern of camouflage.
		coat.rgb = mix(coat.rgb, rock_hard[side] * dot(coat.rgb, vec3(1.0)) / max(dot(rock_hard[side], vec3(1.0)), 0.05), rock_form[side].x == 5.0 ? 0.92 : 0.6);
		float drip = 0.55;
		if (look.w + worn.z + coat.a > 0.01) {
			drip = noise3(vec3(world_pos.x * 1.7, world_pos.y * 0.13, world_pos.z * 1.7));
			stone *= 1.0 + (drip - 0.55) * (look.w + 0.25 * worn.z) * steep;
		}
		if (coat.a > 0.0) {
			// The coat is thin at its edge. Where water runs it has
			// folds, and elsewhere it has knobs.
			bool run = worn.z > 0.9;
			float knob = dist > 45.0 ? 0.5 : noise3(world_pos * (run ? vec3(3.4, 0.22, 3.4) : vec3(2.6)) + 5.0);
			// Water brings the mineral. In a wall it comes out under a bed and runs
			// down, and on a roof and a floor it comes out of a net of cracks. An
			// even noise had made it round spots, like those of a cow.
			float cloud = noise3(world_pos * vec3(0.34, 0.5, 0.34) + 17.0);
			float net = 0.86 - 1.5 * abs(noise3(world_pos * 0.46 + 71.0) - 0.5);
			float runs = drip * 0.62 + cloud * 0.38 + 0.26 * (f - 0.5);
			float where = mix(mix(cloud, net * 0.72, 0.65), runs, steep);
			where += 0.5 * (broad - 0.5) + (drip - 0.55) * 0.5 * worn.z * steep;
			// (Not the grain: a coat with an edge that fine was a cloud of dots.)
			where += (knob - 0.5) * 0.3;
			float e = where + coat.a - 0.88;
			float worn_off = 1.0 - 0.6 * smoothstep(0.75, 0.95, nw.y);
			// Round the crust the rock is only stained: the mineral soaked into it.
			// A crust with a sharp edge alone was paint in a camouflage pattern.
			// Water that made most of a wall also soaked the rest of it: without this,
			// the last gaps were dark spots on each pillar.
			float all_wet = 0.85 * smoothstep(0.7, 0.92, coat.a);
			float stain = mix(smoothstep(-0.95, 0.0, e), 1.0, all_wet) * worn_off;
			// The stain is nearly as pale as the crust, or each gap in the crust is a
			// dark spot, as on a giraffe.
			vec3 soaked = mix(coat.rgb * mix(dot(stone, vec3(0.42)), 0.92, 0.9), stone, 0.15);
			stone = mix(stone, soaked, stain);
			float on = smoothstep(0.02, 0.3, e) * worn_off;
			// From afar the knobs were soft blots.
			float lit = mix(0.72 + 0.56 * knob, 0.86 + 0.2 * g, smoothstep(4.0, 16.0, dist));
			stone = mix(stone, coat.rgb * lit * (0.86 + 0.3 * where), on);
			relief += on * (0.05 + 0.12 * knob);
		}
		// The small rock turns the light. The slope comes from the pixels
		// beside this one.
		// The dust at a mouth lies on the rock: its forms start under the lip.
		float seen = (1.0 - smoothstep(18.0, 50.0, dist)) * smoothstep(0.1, 1.4, ground.a);
		if (seen > 0.0) {
			vec3 px_x = dFdx(world_pos);
			vec3 px_y = dFdy(world_pos);
			vec3 r1 = cross(px_y, nw);
			vec3 r2 = cross(nw, px_x);
			float det = dot(px_x, r1);
			// Where one form ends and the next starts, the relief jumps: such a
			// line had a row of dark dashes.
			vec2 rise = vec2(dFdx(relief), dFdy(relief));
			rise *= step(abs(rise), vec2(mix(1.4, 0.45, smoothstep(4.0, 14.0, dist)) * max(length(px_x), length(px_y))));
			vec3 turn = sign(det) * (rise.x * r1 + rise.y * r2);
			nw = normalize(abs(det) * nw - turn * seen);
			NORMAL = normalize((VIEW_MATRIX * vec4(nw, 0.0)).xyz);
		}
		// The same rock as on the land: its tile lies on the walls too. Noise
		// alone was a soft blur close by, and a mouth was a patch of other rock.
		float tiled = own < 0.5 ? 1.0 - smoothstep(14.0, 30.0, dist) : 0.0;
		if (tiled > 0.0) {
			vec3 way = abs(nw);
			vec2 at = (way.y > max(way.x, way.z) ? world_pos.xz : (way.x > way.z ? world_pos.zy : world_pos.xy)) / ground_tile_m;
			float lv = log2(max(dist, 0.3) * 0.05);
			// The grain and the shape of the rock are in one tile (16 m wide).
			vec4 shape = vec4(1.0);
			if (relief_on > 0.0) {
				shape = textureLod(relief_map, at * (nw.y < -0.6 ? 0.29 : (way.y > max(way.x, way.z) ? 0.5 : 0.35)), max(lv + 1.0, 0.0));
			}
			float part = (relief_on > 0.0 ? shape.r : textureLod(ground_tile, at, max(lv, 0.0)).r) / ground_flat;
			if (lv < 0.6) {
				part *= mix(1.0, textureLod(ground_tile, at.yx * 5.3, max(lv + 2.4, 0.0)).r / ground_flat, 0.7 * (1.0 - smoothstep(-0.6, 0.6, lv)));
			}
			stone *= mix(1.0, clamp(part, 0.45, 1.5), 0.75 * tiled);
			// Silt lies on a level floor and fills its joints: bare rock comes
			// through it in parts only. A roof has none, and its plates are larger.
			float silt = relief_on * smoothstep(0.86, 0.97, nw.y)
				* smoothstep(0.47, 0.57, noise3(world_pos * 0.31 + 21.0) + 0.16 * (broad - 0.5));
			stone = mix(stone, vec3(luma(stone)) * vec3(0.86, 0.8, 0.72), 0.5 * silt * tiled);
			if (relief_on > 0.0) {
				// Plates, clefts and steps of the size of the bear. Where the tile
				// turns to the next side of the rock, it fades out. Some parts of a
				// cave have hardly any: water wore them smooth. (It was one net over all walls.)
				bool flat_on = way.y > max(way.x, way.z);
				bool to_x = way.x > way.z;
				float second = flat_on ? max(way.x, way.z) : max(way.y, min(way.x, way.z));
				float k = tiled * smoothstep(0.0, 0.16, max(way.y, max(way.x, way.z)) - second)
					* (0.12 + 0.88 * smoothstep(0.42, 0.56, broad)) * (1.0 - 0.92 * silt);
				vec2 lean = (shape.gb * 2.0 - 1.0) * 2.0 * k * (flat_on ? 0.85 : 0.7);
				nw = normalize(nw - (flat_on ? vec3(lean.x, 0.0, lean.y)
					: (to_x ? vec3(0.0, lean.y, lean.x) : vec3(lean.x, lean.y, 0.0))));
				NORMAL = normalize((VIEW_MATRIX * vec4(nw, 0.0)).xyz);
				stone *= mix(1.0, shape.a, k);
			}
		}
		// The colour of a crust or a sinter runs over into the last triangle of
		// the rock. As a tone it made a bright fringe there.
		float plain_tone = side == 1 ? tone : mix(tone, min(tone, 1.0), smoothstep(0.02, 0.2, baked.a));
		rock = mix(base, stone * plain_tone, family_part * inside * (1.0 - own));
		// In the open light the beds keep a part of their tone.
		rock *= mix(1.0, luma(stone) / max(luma(mix(rock_soft[side], rock_hard[side], 0.5)), 0.001),
			0.55 * (1.0 - inside) * (1.0 - own) * smoothstep(0.3, 1.5, ground.a));
	} else if (seam_part > 0.0) {
		float u = (world_pos.y + warp) / seam_m;
		// Some beds are thick, and the most are thin.
		u += 1.2 * sin(u * 0.37) + 0.5 * sin(u * 0.83 + 2.0);
		float soft = clamp(fwidth(u), 0.12, 1.0);
		float k = floor(u + 0.5);
		float over = smoothstep(-0.5 * soft, 0.5 * soft, u - k + 0.0001);
		vec4 bed = mix(seam_of(k - 1.0), seam_of(k), over);
		vec4 mean = vec4((seam_a + seam_b + seam_c) / 3.0, 1.0) * seam_part * 0.68;
		bed = mix(bed, mean, smoothstep(0.35, 1.0, fwidth(u)));
		if (bed.a > 0.001) {
			vec3 stone = bed.rgb / bed.a;
			stone *= pow(luma(rock_base) / max(luma(stone), 0.001), 0.6);
			stone = mix(vec3(luma(stone)), stone, 0.8);
			// On a flat floor the beds do not show, and on a flat roof
			// less. Some parts of a cave have more of them.
			float wall = (1.0 - smoothstep(0.7, 0.95, nw.y)) * (1.0 - 0.6 * smoothstep(0.6, 0.95, -nw.y));
			wall *= 0.45 + 0.55 * smoothstep(0.3, 0.6, broad);
			rock = mix(rock, stone * tone, bed.a * 0.9 * wall * inside * (1.0 - own));
		}
	}
	// The bands: a small change of tone for each band of rock. Not on a
	// floor: there its low bumps cross the bands, and each crossing showed
	// as a flat patch with a hard edge.
	if (planet < 0.5) {
		float band = floor((world_pos.y + warp) / strata_m);
		float s = hash3(vec3(band, 7.0, 3.0)) * 2.0 - 1.0;
		rock *= 1.0 + s * strata_part * inside * (1.0 - own) * (1.0 - smoothstep(0.75, 0.97, nw.y));
	}
	// Wet patches.
	float wet = 0.0;
	if (wet_part * inside * (1.0 - own) > 0.0) {
		wet = smoothstep(0.62, 0.72, noise3(world_pos * 0.09 + vec3(11.0))) * wet_part * inside * (1.0 - own);
	}
	if (own > 0.5 && !crystal) {
		// Water ran down the side: thin upright lines, and darker folds.
		float steep = 1.0 - smoothstep(0.5, 0.85, abs(normalize(world_nrm).y));
		float thin = noise3(vec3(world_pos.x * 2.6, world_pos.y * 0.16, world_pos.z * 2.6));
		float fold = noise3(vec3(world_pos.x * 0.8, world_pos.y * 0.07, world_pos.z * 0.8) + 5.0);
		rock *= 1.0 + ((thin - 0.5) * 0.9 + (fold - 0.5) * 0.7) * flow_lines * steep * inside;
	}
	float l = luma(rock);
	rock = mix(rock, max(mix(vec3(l), rock, 1.3), vec3(0.0)) * 0.6, wet);
	vec3 albedo = rock * mix(1.0, g, crystal ? 0.15 : grain_strength) * brightness;

	// An eye in the daylight sees a cave darker with depth. The sky light
	// falls slowly with the way in (0.7 at 9 m, 0.4 at 24 m), so its power
	// gives the dark. In a cave the eye is used to the dark: no change.
	// The first 4 m have the full daylight: with a dark lip, each mouth
	// looked drilled, with soot round it.
	float eye = mix(pow(min(sky * 1.18, 1.0), mouth_dark_power * 1.25), 1.0, camera_in_cave);
	AO = mix(dark_level, 1.0, smoothstep(0.0, 0.85, sky)) * eye;
	AO *= 1.0 - bf_sky_shape * sky * (0.5 - 0.5 * dot((INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).xyz, vec3(0.34, 0.90, 0.27)));
	AO_LIGHT_AFFECT = 1.0;

	// The ground of a mouth lies 2 cm under the cut edge of the terrain. In
	// a low sun that edge drew a thin dotted shadow on it. So the ground
	// there looks for its shadow a little higher, over the edge.
	float over_edge = shadow_lift_m * (1.0 - smoothstep(0.05, 0.5, ground.a));
	LIGHT_VERTEX = VERTEX + (VIEW_MATRIX * vec4(0.0, over_edge, 0.0, 0.0)).xyz;
	// The rock in the open sun drew its own shadow on itself, in thin stripes.
	LIGHT_VERTEX += NORMAL * planet * (0.06 + 0.004 * min(dist, 60.0)) * (1.0 - inside);

	// The glow is a small sharp core in a faint halo, in two colours.
	// The glow of a mineral spans metres of rock (`mineral_radius_m`), so
	// a soft core would read as a big blurry gem: the core takes only the
	// middle (`mineral_sharpness`). Near the camera it is dimmer too.
	float far_g = smoothstep(mineral_near_m * 0.2, mineral_near_m, dist);
	float glow = pow(UV.x, mineral_sharpness);
	if (planet > 0.5 && UV.x > 0.05) {
		// A nest of small gems with sharp sides, and not one soft blot.
		vec3 at = world_pos * 2.6 + (noise3(world_pos * 1.3) - 0.5) * 0.8;
		vec3 cell = floor(at);
		float h1 = hash3(cell + 3.0);
		vec3 o = abs(at - cell - 0.5 - 0.3 * (vec3(h1, hash3(cell + 11.0), hash3(cell + 23.0)) - 0.5));
		float r = 0.16 + 0.3 * h1 * h1;
		float gem = 1.0 - smoothstep(r * 0.82, r, dot(o, vec3(1.0, 0.7, 1.0)));
		gem *= step(hash3(cell + 41.0), UV.x * 1.1) * (0.35 + 0.9 * h1);
		glow = mix(gem, glow * 0.6, smoothstep(25.0, 60.0, dist));
	}
	glow *= crystal ? 0.0 : 1.0;
	float hue = UV.y < 0.0 ? 2.0 * fract(coded + 0.001) : UV.y;
	vec3 mineral = mix(mineral_colour_a, mineral_colour_b, step(0.5, hue));
	vec3 emission = mineral * (glow * mineral_strength + UV.x * UV.x * 0.25) * mix(mineral_near_part, 1.0, far_g);

	// The light of the cave itself: tops lighter than undersides, one
	// lit side, and more light near the camera.
	float up = nw.y * 0.5 + 0.5;
	float shape = mix(1.0 - cave_under_dark, 1.0, up);
	shape *= mix(1.0, 0.55 + 0.9 * max(dot(nw, normalize(cave_key_dir)), 0.0), cave_key_part);
	float q = dist / max(near_light_m, 0.1);
	float near = 1.0 + near_light_gain / (1.0 + q * q);
	float gleam_ice = 0.0;
	if (planet > 0.5) {
		// The light round the camera falls on the faces that look at it, so
		// each ledge and corner shows.
		float facing = max(dot(nw, normalize(CAMERA_POSITION_WORLD - world_pos)), 0.0);
		near = 1.25 + near_light_gain * (0.2 + 3.2 * facing * facing) / (1.0 + q * q);
		shape = mix(0.32, 1.0, up * up) * (0.5 + 0.95 * max(dot(nw, normalize(cave_key_dir)), 0.0));
		// The near light is warm, and the light from far off is cool.
		albedo *= mix(vec3(0.9, 0.98, 1.12), vec3(1.08, 1.0, 0.88), facing / (1.0 + q * q));
		float edge = 1.0 - facing;
		gleam_ice = rock_look[side].z * edge * edge * edge * inside * (1.0 - own);
	}
	// Under the lip of a mouth the sun does not come, and the light of the
	// cave starts deeper. The bright ground below throws light up there:
	// without it, the lip was a dark band with teeth.
	float bounce = 0.8 * (1.0 - smoothstep(-0.35, 0.25, nw.y));
	emission += albedo * cave_ambient * cave_light * shape * near * max(inside, bounce * smoothstep(0.4, 0.8, sky)) * max(eye, mouth_dark);
	// The daylight that the ground in front throws up into a mouth: without it
	// the rock at the lip was darker than the rock behind it.
	float thrown = planet * smoothstep(0.3, 0.7, sky) * (1.0 - smoothstep(0.2, 0.75, nw.y))
		* smoothstep(0.2, 1.4, ground.a);
	emission += albedo * smog_fog_colour * thrown_light * thrown * max(eye, mouth_dark);
	emission += rock_hard[side] * gleam_ice * 0.22;
	// The cavern with the stars: small points on the roof in long drifts,
	// and their cool light from above on all below.
	float in_star = 0.0;
	if (star_size.x > 0.0) {
		vec3 sp = (world_pos - star_at) / star_size;
		in_star = 1.0 - smoothstep(0.8, 1.15, length(sp));
		if (in_star > 0.0) {
			emission += albedo * star_colour * star_light * (0.15 + 0.85 * max(nw.y, 0.0)) * in_star;
			// Only the roof: not the hollows of a pillar.
			float roof = smoothstep(0.3, 0.65, -nw.y) * smoothstep(-0.1, 0.25, sp.y) * in_star;
			if (roof > 0.0 && !crystal) {
				vec2 sc = world_pos.xz / star_cell_m;
				vec2 si = floor(sc);
				float h1 = hash3(vec3(si, 3.0));
				float h2 = hash3(vec3(si, 17.0));
				float h3 = hash3(vec3(si, 41.0));
				// Dense in the drifts, rare between them.
				float drift = noise3(vec3(world_pos.xz * vec2(0.021, 0.034), 9.0));
				float dense = smoothstep(0.42, 0.75, drift);
				float here = step(h3, mix(0.05, 0.7, dense));
				vec2 o = (fract(sc) - (vec2(h1, h2) * 0.6 + 0.2)) * star_cell_m;
				// At least about a pixel wide, so far points do not flicker.
				float rad = max(0.05 + 0.16 * h1 * h1, dist * 0.0014);
				float point = 1.0 - smoothstep(rad * 0.4, rad, length(o));
				float slow = 0.8 + 0.2 * sin(TIME * (0.4 + h1) + h2 * 40.0);
				// Each star has its own tint, the haze between them has one
				// tint: with the tint of the cell it showed as squares.
				vec3 tint = mix(star_colour, vec3(luma(star_colour) * 1.6), h2 * 0.5);
				emission += (tint * point * (0.15 + 1.5 * h1 * h1) * slow * here
					+ star_colour * 0.03 * dense) * star_glow * roof;
			}
		}
	}
	// The light of glowing water and crystals.
	emission += baked.rgb * 2.0 * (crystal ? vec3(1.0) : (albedo + 0.012) * baked_light);
	if (crystal) {
		// A clear body: the edges that turn away from the eye are light,
		// and the light of the cave shows a little through it.
		vec3 to_eye = normalize(CAMERA_POSITION_WORLD - world_pos);
		float rim = 1.0 - abs(dot(nw, to_eye));
		emission += albedo * cave_ambient * cave_light * near * inside * (0.15 + 0.55 * rim * rim);
		// Each flat face has its own tone.
		emission *= 0.45 + 0.75 * max(dot(nw, normalize(vec3(0.55, 0.62, -0.35))), 0.0) + 0.2 * nw.y;
		// The inside: the eye looks along a bent ray to clouds and thin
		// cracks behind the face. They move against the face when the eye
		// moves, so the body has depth.
		vec3 in_ray = refract(-to_eye, nw, 0.65);
		vec3 p1 = world_pos + in_ray * 0.35;
		vec3 p2 = world_pos + in_ray * 1.3;
		float cloud = noise3(p1 * vec3(1.9, 0.8, 1.9)) * 0.45 + noise3(p2 * vec3(0.9, 0.35, 0.9)) * 0.55;
		// The cracks are flat: two sets of planes, a part of each plane.
		vec2 sheets = vec2(dot(p1, vec3(0.62, 0.55, 0.56)), dot(p2, vec3(-0.51, 0.74, 0.44)));
		vec2 off = abs(fract(sheets / vec2(1.7, 2.6)) - 0.5) * vec2(1.7, 2.6);
		vec2 thin = 1.0 - smoothstep(vec2(0.0), vec2(0.035, 0.09), off);
		float crack = max(thin.x * smoothstep(0.5, 0.75, noise3(p1 * 0.9 + 31.0)),
			0.6 * thin.y * smoothstep(0.45, 0.7, noise3(p2 * 0.6 + 7.0)));
		float clear = 1.0 - smoothstep(25.0, 60.0, dist);
		emission *= mix(1.0, 0.4 + 1.2 * cloud + 0.7 * crack, clear);
		// Polished faces: a light window that slides over them.
		vec3 back = reflect(-to_eye, nw);
		float gleam = smoothstep(0.80, 0.97, dot(back, normalize(vec3(0.35, 0.85, 0.25))));
		emission += (0.35 + 0.65 * albedo) * gleam * 0.10 * inside;
	}
	// The daylight of a shaft, for the dim patches under the holes, not
	// for the open ground at a mouth, which the sun lights.
	float shaft = smoothstep(0.03, 0.3, sky) * (1.0 - smoothstep(0.6, 0.9, sky));
	emission += albedo * sky_light * sky_light_strength * shaft * mix(0.6, 1.0, up) * eye;

	// The haze. In a cave it starts at `haze_start_m` and is full at
	// `haze_end_m`, where the far walls stop. Only at a mouth (much sky)
	// does it take the smog colour.
	// From outside, the smog is in front of the whole mouth.
	float near_sky = max(smoothstep(0.5, 0.9, sky), 1.0 - camera_in_cave);
	float h = clamp((dist - haze_start_m) / max(haze_end_m - haze_start_m, 1.0), 0.0, 1.0);
	float cave_fog = h * h * (3.0 - 2.0 * h) * haze_on * camera_in_cave;
	// The same depth fog and height fog as the environment.
	// The smog has daylight in it only up to the mouth. For an eye outside,
	// the way inside the hill (from `sky`) adds no light: with it, a throat
	// was a pale disc. The smog before the mouth counts less there too, as an
	// eye sees a dark hole: with all of it, a mouth 20 m away was as pale as
	// the cliff around it. Far away it counts in full.
	float way_in_m = -sky_falloff_m * log(max(sky, 0.1)) * (1.0 - camera_in_cave);
	float lit_way = clamp(1.0 - way_in_m / max(dist, 1.0), 0.0, 1.0);
	float smog_fog = 1.0 - exp(min(0.0, -dist * lit_way * smog_fog_density));
	if (abs(smog_height_density) >= 0.0001) {
		smog_fog = max(smog_fog, 1.0 - exp(min(0.0, (world_pos.y - smog_height) * smog_height_density)));
	}
	smog_fog *= lit_way;
	// From inside a cave, a lit patch far away (under a hole, at a
	// mouth) gets at least the cave haze, so it does not float in it.
	float fog = mix(cave_fog, max(smog_fog, cave_fog), near_sky);
	vec3 view_w = normalize(world_pos - CAMERA_POSITION_WORLD);
	vec3 smog_colour = smog_fog_colour + sun_scatter * pow(max(dot(view_w, normalize(sun_dir)), 0.0), 8.0);
	// `cave_fog_colour` has the haze of the stars in it for an eye there.
	vec3 fog_colour = mix(mix(cave_fog_colour, star_colour * star_haze, in_star), smog_colour, near_sky);
	ALBEDO = albedo * (1.0 - fog);
	EMISSION = emission * (1.0 - fog) + fog_colour * fog;
	// The air round a shaft: how near the way of the eye comes to the
	// middle line of the shaft, in front of this rock.
	float flat2 = max(dot(view_w.xz, view_w.xz), 0.0001);
	float air = 0.0;
	for (int i = 0; i < 3; i++) {
		// They come nearest first: past an empty one there is no more.
		if (shaft_air[i].w <= 0.0) {
			break;
		}
		vec2 o = CAMERA_POSITION_WORLD.xz - shaft_air[i].xz;
		float t = clamp(-dot(o, view_w.xz) / flat2, 0.0, dist);
		vec2 off = o + view_w.xz * t;
		float y = CAMERA_POSITION_WORLD.y + view_w.y * t;
		float r2 = shaft_air[i].y * shaft_air[i].y;
		float past = max(shaft_y[i].x - y, y - shaft_y[i].y);
		past = max(past, 0.0);
		// Only air between the eye and the shaft glows: an eye in the
		// light sees no haze.
		air += shaft_air[i].w * r2 / (r2 + dot(off, off) + past * past) * min(t * 0.02, 1.0);
	}
	EMISSION += shaft_colour * air * camera_in_cave;
}

// The same as `diffuse_lambert`, but the sun does not reach a mouth behind a
// hill: the shadow map of the renderer ends at 100 m.
void light() {
	float shine = ATTENUATION;
	if (LIGHT_IS_DIRECTIONAL) {
		shine = min(shine, textureLod(sun_map, world_pos.xz / sun_map_m + 0.5, 0.0).r);
	}
	DIFFUSE_LIGHT += clamp(dot(NORMAL, LIGHT), 0.0, 1.0) * shine * LIGHT_COLOR / PI;
}
