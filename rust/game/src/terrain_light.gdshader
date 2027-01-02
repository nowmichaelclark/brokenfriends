// The light terrain shader of Broken Friends (S-139).
//
// It is made from the "minimum" and "lightweight" shaders of Terrain3D
// v1.1.0 (MIT licence, Copyright (c) 2023-2026 Cory Petkovsek, Roope
// Palmroos, and Contributors). Terrain3D gives the private uniforms.
//
// What it does, for the R15 budget on integrated graphics:
// - The vertex shader makes the height and the normal (4 height reads).
// - The fragment shader reads the colour map and one grain texture, once each.
//   Each read is about 6% of the time of a frame at 1080p on the software
//   renderer (`cost_check.rs`, 2026-12-28).
// - The alpha of the colour map is the edge value of the cave mouths
//   (bf-worldgen, caves/mouths.rs): under one half, the pixel is cut. The
//   opening then has one smooth outline on all rings. The vertex shader
//   reads no hole bit: a hole vertex took whole triangles of 8 m away.
// - Lambert light and no specular. The ground is dry dust and rock.
// No texture blend, no control map in the fragment.
// - Near the eye the mesh is finer than the height map, and the vertex shader
//   moves it down by the shape of the ground of this rock (`ground_relief.rs`).

shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, diffuse_lambert, specular_disabled, skip_vertex_transform;

#define MAX_REGIONS 1024 // Must be the same as Terrain3DMaterial.max_regions.

// Private uniforms. Terrain3D sets them.
group_uniforms private;
uniform vec3 _target_pos = vec3(0.f);
uniform float _mesh_size = 48.f;
uniform float _subdiv = 1.f;
uniform uint _background_mode = 1u; // NONE = 0, FLAT = 1, NOISE = 2
uniform uint _mouse_layer = 0x80000000u;
uniform float _vertex_spacing = 1.0;
uniform float _vertex_density = 1.0;
uniform float _region_size = 1024.0;
uniform float _region_texel_size = 0.0009765625;
uniform int _region_map_size = 32;
uniform int _region_map[1024];
uniform vec2 _region_locations[MAX_REGIONS];
uniform float _texture_uv_scale_array[32];
uniform highp sampler2DArray _height_maps : repeat_disable;
uniform highp sampler2DArray _control_maps : repeat_disable;
uniform highp sampler2DArray _texture_array_albedo : source_color, filter_linear_mipmap, repeat_enable;
group_uniforms;

// Public uniforms. BfTerrain sets them.
group_uniforms broken_friends;
// How much of the grain texture shows (0 = none, 1 = all of it).
uniform float grain_strength : hint_range(0.0, 1.0) = 1.0;
// How far the shadow test moves out from a triangle that is not parallel to
// its smooth normal, in metres at a right angle between them.
uniform float face_shadow_lift_m = 0.8;
// The big shadows of the hills (`sun_map.rs`): 0 in the shadow, 1 in the sun.
// It is as wide as the zone, `sun_map_m` metres.
uniform sampler2D sun_map : hint_default_white, filter_linear_mipmap, repeat_disable;
uniform float sun_map_m = 2048.0;
// The colours of the zone, as wide as the zone, with the patches of the dust in
// them (`BfTerrain::zone_colours`). Alpha is the edge value of the mouths. The
// regions of Terrain3D have it too, but one map needs no search for the region.
uniform sampler2D zone_map : source_color, filter_linear_mipmap, repeat_disable;
// Half a texel of that map: a sample is at the middle of its texel.
uniform float zone_half = 0.000244;
// The honeycomb of a salt flat (`salt_cells.rs`): how much of it shows on the
// white, flat ground (0: none, under 0: cracks in frost), the tile and its
// side in metres.
uniform float salt_cells = 0.0;
uniform sampler2D salt_map : filter_linear_mipmap_anisotropic, repeat_enable;
uniform float salt_map_m = 16.0;
// The ripples on the sand of the dunes (`dunes.rs`): the way of the wind
// (zero: no dunes), the tile and its side in metres.
uniform vec2 ripple_wind = vec2(0.0);
uniform sampler2D ripple_map : filter_linear_mipmap_anisotropic, repeat_enable;
uniform float ripple_map_m = 8.0;
// The lava flows (`lava.rs`): the map of their heat, as wide as the zone,
// `lava_world_m` metres (0: no lava). The tile has the cracks of the crust.
uniform float lava_world_m = 0.0;
uniform sampler2D lava_heat : hint_default_black, filter_linear_mipmap, repeat_disable;
uniform sampler2D lava_map : filter_linear_mipmap_anisotropic, repeat_enable;
uniform float lava_map_m = 12.0;
uniform vec3 lava_colour = vec3(1.0, 0.17, 0.015);
uniform float lava_light : hint_range(0.0, 8.0) = 2.2;
// The layers in the steep walls of a world with slot canyons (`slots.rs`):
// the height of the tile in metres (0: none).
uniform float wall_map_m = 0.0;
uniform sampler2D wall_map : hint_default_white, filter_linear_mipmap, repeat_enable;
// The layers of the rock by height (`strata.rs`): the map goes from
// `strata_low` up over `strata_m` metres (0: none).
uniform float strata_m = 0.0;
uniform float strata_low = 0.0;
uniform vec2 strata_lean = vec2(0.0);
uniform sampler2D strata_map : source_color, filter_linear_mipmap, repeat_disable;
// One over the mean of the ground tile.
uniform float grain_gain = 1.2;
// The mean of the tile (linear), how strong the tile is, and its pixels for
// each metre.
uniform float grain_flat = 0.72;
// How much of the light on the ground follows the flat faces of the mesh (1) and
// not the smooth normal (0).
uniform float face_part : hint_range(0.0, 1.0) = 0.7;
// How strong the small grit is that shows near the eye.
uniform float grit_part : hint_range(0.0, 1.0) = 0.8;
uniform float grain_more = 1.5;
uniform float grain_px = 32.0;
// The shape of the ground between the samples (`ground_relief.rs`): the side of
// the tile in metres (0: none), the tile for the pixels (grain, two slopes,
// light), the one for the vertices (how high it is), its deepest place, its
// steepest slope, and the map of how much of it shows, as wide as the zone.
uniform float relief_m = 0.0;
uniform sampler2D relief_map : filter_linear_mipmap, repeat_enable;
uniform sampler2D relief_low : filter_linear_mipmap, repeat_enable;
uniform sampler2D relief_mask : hint_default_black, filter_linear, repeat_disable;
// Its second value is the light in the hollows of a cliff: 0 and 1 are these.
uniform float hollow_low = 0.58;
uniform float hollow_high = 1.3;
uniform float relief_deep_m = 0.36;
uniform float sky_side = 1.0;
// How much less light the sky gives to a side that looks away from it, in a land
// world (`BfAtmosphere`). Zero in a plain world.
global uniform float bf_sky_shape;
// The square of how dark the darkest rock is, over `bf_sky_shape`.
const float DARKEST = 0.0075;
uniform float relief_slope = 2.0;
// Far away the joints of the tile are thinner than a pixel. There the same tile
// is this much larger: the big joints of a mountain. 1: none.
uniform float far_tile = 5.7;
// How strong that is.
uniform float far_part : hint_range(0.0, 1.5) = 1.1;
group_uniforms;

varying vec3 v_vertex;
// The height in the beds of the rock: they lean, and the lean changes.
varying float v_bed;
// How much of the relief shows (on the ground, on a wall), and how far the
// ground went back for it, in the world.
varying vec2 v_relief;
varying vec3 v_back;
// The light in a hollow of a cliff.
varying float v_hollow;

// The place of `pos` in `_region_map`. A place outside the map reads
// item 0: `bounds` then makes the value count for nothing. Without the
// clamp, a place outside (or a NaN from a vertex with no region) reads memory
// outside the array. A real GPU gives a safe value there, but the Mesa
// software renderer (lavapipe) of the cloud screenshots crashes.
int region_map_index(ivec2 pos) {
	ivec2 p = clamp(pos, ivec2(0), ivec2(_region_map_size - 1));
	return p.y * _region_map_size + p.x;
}

// World XZ to (x, y) in the region and the region layer (-1: no region).
ivec3 get_index_coord(const vec2 uv) {
	vec2 r_uv = round(uv);
	ivec2 pos = ivec2(floor(r_uv * _region_texel_size)) + (_region_map_size / 2);
	int bounds = int(uint(pos.x | pos.y) < uint(_region_map_size));
	int map_val = _region_map[region_map_index(pos)];
	int raw_index = map_val - 1;
	int is_region = bounds * int(raw_index >= 0) * int(raw_index < MAX_REGIONS);
	int is_dummy = bounds * int(map_val < 0);
	int layer_index = is_region * raw_index + is_dummy * (map_val - 1) - (1 - is_region - is_dummy);
	return ivec3(ivec2(mod(r_uv, _region_size)), layer_index);
}

bool is_none_bg(const vec2 uv) {
	// Inside a region, its neighbours are in the same one: one search.
	ivec3 at = get_index_coord(uv);
	if (min(at.x, at.y) >= 2 && max(at.x, at.y) < int(_region_size) - 2) {
		return at.z == -1;
	}
	ivec4 regions = ivec4(
		get_index_coord(uv - vec2(0.5, 0.0)).z,
		get_index_coord(uv - vec2(0.0, 0.5)).z,
		get_index_coord(uv + vec2(1.0, 0.0)).z,
		get_index_coord(uv + vec2(0.0, 1.0)).z);
	return any(equal(regions, ivec4(-1)));
}

// The height `off` texels from a place that is at `at` in its region. Nearly
// always both are in the same region, and one search does for both.
float height_beside(ivec3 at, vec2 pos, ivec2 off) {
	ivec2 to = at.xy + off;
	if (uint(to.x | to.y) >= uint(_region_size) || max(to.x, to.y) >= int(_region_size)) {
		return texelFetch(_height_maps, get_index_coord(pos + vec2(off)), 0).r;
	}
	return texelFetch(_height_maps, ivec3(to, at.z), 0).r;
}

// The height, and the slope along x and z per texel, from three points round the
// corner that are one cell of the mesh away. A slope over 1 m to one side only
// gave the dark side of a hill saw teeth, where the cells are 2 m and more.
vec3 height_and_slope(vec2 pos, int cell) {
	ivec3 at = get_index_coord(pos);
	float a = height_beside(at, pos, ivec2(cell, 0));
	float b = height_beside(at, pos, ivec2(0, cell));
	float c = height_beside(at, pos, ivec2(-cell));
	float mid = (a + b + c) / 3.0;
	return vec3(texelFetch(_height_maps, at, 0).r, vec2(a - mid, b - mid) / float(cell));
}

// The height between four points of the map, and the same 1 m to +X and to +Z.
// The three share points: 8 reads and mostly one search, not 12 of each.
vec3 heights_between(vec2 pos) {
	vec2 corner = floor(pos);
	vec2 f = fract(pos);
	ivec3 at = get_index_coord(corner);
	float h00 = texelFetch(_height_maps, at, 0).r;
	float h10 = height_beside(at, corner, ivec2(1, 0));
	float h01 = height_beside(at, corner, ivec2(0, 1));
	float h11 = height_beside(at, corner, ivec2(1, 1));
	float h20 = height_beside(at, corner, ivec2(2, 0));
	float h21 = height_beside(at, corner, ivec2(2, 1));
	float h02 = height_beside(at, corner, ivec2(0, 2));
	float h12 = height_beside(at, corner, ivec2(1, 2));
	vec4 row = mix(vec4(h00, h10, h01, h02), vec4(h10, h20, h11, h12), f.x);
	float next = mix(h11, h21, f.x);
	return vec3(mix(row.x, row.z, f.y), mix(row.y, next, f.y), mix(row.z, row.w, f.y));
}

void vertex() {
	v_vertex = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;

	// Geomorph across the clipmap LODs (the same as Terrain3D).
	float scale = MODEL_MATRIX[0][0];
	float inv_scale = 1.0 / scale;
	float max_xz = max(abs(v_vertex.x - _target_pos.x), abs(v_vertex.z - _target_pos.z));
	float vertex_lerp = smoothstep(0.0, 1.0, (max_xz * inv_scale - _mesh_size - 4.0) / (_mesh_size - 4.0));
	vec2 vertex_fract = fract(VERTEX.xz * 0.5) * 2.0;
	vec2 shift = (scale < _vertex_spacing / _subdiv + 1e-6) ?
		mix(vertex_fract, vec2(vertex_fract.x, -vertex_fract.y),
			round(fract(round(mod(v_vertex.z * inv_scale, 4.0)) *
			round(mod(v_vertex.x * inv_scale, 4.0)) * 0.25))) :
		vertex_fract * round((fract(v_vertex.xz * 0.25 * inv_scale) - 0.5) * 4.0);
	vec2 start_pos = v_vertex.xz * _vertex_density;
	vec2 end_pos = (v_vertex.xz - shift * scale) * _vertex_density;
	v_vertex.xz -= shift * scale * vertex_lerp;

	UV = v_vertex.xz * _vertex_density;
	UV2 = v_vertex.xz / sun_map_m + 0.5 + zone_half;

	vec3 w_normal = vec3(0.0, 1.0, 0.0);
	if (!(CAMERA_VISIBLE_LAYERS == _mouse_layer) &&
			_background_mode == 0u && is_none_bg(UV)) {
		v_vertex.x = 0. / 0.;
	} else {
		float h, u, v;
		if (scale < _vertex_spacing) {
			vec3 near_by = heights_between(UV);
			h = near_by.x;
			u = near_by.y;
			v = near_by.z;
		} else {
			int cell = clamp(int(round(scale * _vertex_density)), 1, 16);
			vec3 here = height_and_slope(start_pos, cell);
			if (vertex_lerp > 0.0) {
				here = mix(here, height_and_slope(end_pos, cell * 2), vertex_lerp);
			}
			h = here.x;
			u = h + here.y;
			v = h + here.z;
		}
		v_vertex.y = h;
		w_normal = normalize(vec3(h - u, _vertex_spacing, h - v));
	}

	v_relief = vec2(0.0);
	v_back = vec3(0.0);
	v_hollow = 1.0;
	if (relief_m > 0.0) {
		// On a steep slope the tile lies on the wall.
		vec2 mask = textureLod(relief_mask, UV2, 0.0).rg;
		float part = scale > 2.0 ? 1.0 : mask.r;
		v_hollow = mix(hollow_low, hollow_high, mask.g);
		float on_top = smoothstep(0.6, 0.68, w_normal.y);
		// Between two sides of the rock it fades out.
		float side = smoothstep(0.0, 0.25, abs(abs(w_normal.x) - abs(w_normal.z)) / max(length(w_normal.xz), 0.01));
		v_relief = vec2(part * on_top, part * side * (1.0 - on_top));
		vec2 to_eye = v_vertex.xz - CAMERA_POSITION_WORLD.xz;
		float near = 1.0 - smoothstep(24.0 * 24.0, 44.0 * 44.0, dot(to_eye, to_eye));
		if (near > 0.0 && scale <= 2.0) {
			float deep = near * relief_deep_m;
			if (v_relief.x > 0.0) {
				v_back.y = deep * v_relief.x * (1.0 - textureLod(relief_low, v_vertex.xz / relief_m, 2.4).r);
			}
			if (v_relief.y > 0.0) {
				vec2 on = abs(w_normal.x) > abs(w_normal.z) ? v_vertex.zy : v_vertex.xy;
				v_back += w_normal * (0.8 * deep * v_relief.y * (1.0 - textureLod(relief_low, on / relief_m, 2.6).r));
			}
			v_vertex -= v_back;
		}
	}

	v_bed = 0.0;
	if (wall_map_m > 0.0 || strata_m > 0.0) {
		vec3 p = v_vertex;
		v_bed = p.y + 1.5 * sin(p.x * 0.071 + 1.3 * sin(p.z * 0.043)) + 0.8 * sin(p.z * 0.19 + p.x * 0.05);
	}
	VERTEX = (VIEW_MATRIX * vec4(v_vertex, 1.0)).xyz;
	NORMAL = mat3(VIEW_MATRIX) * w_normal;
}

void fragment() {
	vec2 map_x = dFdx(UV2) / (2.0 * zone_half);
	vec2 map_y = dFdy(UV2) / (2.0 * zone_half);
	float map_level = 0.5 * log2(max(max(dot(map_x, map_x), dot(map_y, map_y)), 1.0));
	vec4 colour = textureLod(zone_map, UV2, round(map_level));
	if (colour.a < 0.5) {
		discard;
	}
	// Godot moves the shadow test along the smooth normal, and more on a
	// slope [unverified: the docs give only the first part]. A steep triangle with a nearly flat smooth normal got too
	// little, so it lay in its own shadow: a dark shard. It gets the rest
	// here, along its own face. On even ground the two normals agree.
	vec3 n = normalize(NORMAL);
	vec3 face = normalize(cross(dFdx(VERTEX), dFdy(VERTEX)));
	face = dot(face, n) < 0.0 ? -face : face;
	// In the near half of the shadow map (to 10 m) a pixel is small, and a
	// large lift shows as lit triangles in a shadow: it has a cap.
	// Where the face and the smooth normal disagree most, at the edge of a wall, the
	// cap is higher: the shadow of each second triangle on itself was a dark tooth.
	float agree = dot(n, face);
	float lift_m = min(face_shadow_lift_m * length(cross(face, n)),
		mix(mix(0.5, 0.04, smoothstep(0.76, 0.92, agree)), 1.0, smoothstep(6.0, 9.5, -VERTEX.z)));
	// The simple ground that throws the shadows has no relief.
	LIGHT_VERTEX = VERTEX + face * lift_m + mat3(VIEW_MATRIX) * v_back;
	// The sand of a dune takes up to 0.35 from the alpha.
	float sand = clamp((1.0 - colour.a) * 2.83, 0.0, 1.0);
	// Rock has flat faces with edges between them. The smooth normal alone
	// makes each step and each ridge look like soft clay.
	// Soil on level ground stays soft.
	float steep_part = 1.0 - smoothstep(0.72, 0.92, dot(n, VIEW_MATRIX[1].xyz));
	// Where a wall runs across the grid of the mesh, its edge has one triangle up and
	// one down: with their own light they were the teeth of a saw.
	float plane = smoothstep(0.84, 0.98, agree);
	n = normalize(mix(n, face, face_part * steep_part * plane * (1.0 - sand)));
	NORMAL = n;
	if (ripple_wind != vec2(0.0)) {
		vec2 across = vec2(-ripple_wind.y, ripple_wind.x);
		vec2 at = vec2(dot(v_vertex.xz, ripple_wind), dot(v_vertex.xz, across));
		vec3 r = texture(ripple_map, at / ripple_map_m).rgb * 2.0 - 1.0;
		colour.rgb *= 1.0 + r.r * sand;
		vec2 lean = (ripple_wind * r.g + across * r.b) * sand;
		NORMAL = normalize(n - VIEW_MATRIX[0].xyz * lean.x - VIEW_MATRIX[2].xyz * lean.y);
	}
	// The colour map and the ground tile lie on the plan. On a wall both are
	// drawn out, so a wall has its layers by height, and there the tile lies on
	// the wall. It is noise, so the line between the two does not show.
	float wall = 1.0 - smoothstep(0.52, 0.76, dot(n, VIEW_MATRIX[1].xyz));
	vec3 wide_x = dFdx(v_vertex);
	vec3 wide_y = dFdy(v_vertex);
	float drawn_up = step(dot(n, VIEW_MATRIX[1].xyz), 0.62);
	wide_x.y *= drawn_up;
	wide_y.y *= drawn_up;
	float bed_at = v_bed - dot(strata_lean, v_vertex.xz) - strata_low;
	float bed_wide = fwidth(bed_at);
	// The tile is one flat tone far away: no read there. A whole level is half
	// the work of a mix of two, and in noise its edge does not show.
	float level = 0.5 * log2(max(max(dot(wide_x, wide_x), dot(wide_y, wide_y)), 1e-8) * grain_px * grain_px);
	float grain = grain_flat;
	float near = 1.0 - smoothstep(3.4, 4.4, level);
	// A shape that is one pixel wide is no shape: the large one starts there.
	float far = 0.0;
	// (Level ground far away is seen from the side: no joint shows there.)
	if (relief_m > 0.0 && far_tile > 1.0) {
		far = smoothstep(1.9, 2.4, level);
		near = 1.0 - far;
		far *= (1.0 - smoothstep(4.9, 5.9, level)) * steep_part;
		far = far < 0.1 ? 0.0 : far;
	}
	if (near + far > 0.0) {
		// The smooth normal picks the side that the tile lies on, so it goes on from
		// one triangle to the next. Where that draws it out in streaks (a steep
		// triangle with a flat smooth normal), the face picks it.
		vec3 out_to = abs((INV_VIEW_MATRIX * vec4(n, 0.0)).xyz);
		vec3 flat_to = abs((INV_VIEW_MATRIX * vec4(face, 0.0)).xyz);
		float held = out_to.y > 0.62 ? flat_to.y : (out_to.x > out_to.z ? flat_to.x : flat_to.z);
		out_to = held < 0.36 ? flat_to : out_to;
		bool flat_on = out_to.y > 0.62;
		bool to_x = !flat_on && out_to.x > out_to.z;
		vec2 on = flat_on ? v_vertex.xz : (to_x ? v_vertex.zy : v_vertex.xy);
		if (relief_m > 0.0) {
			// The grain and the shape of the ground are in one tile: one read, and
			// two where the small tile goes over into the large one.
			vec4 shape = vec4(grain_flat, 0.5, 0.5, 1.0);
			if (near > 0.0) {
				shape = mix(shape, textureLod(relief_map, on / relief_m, max(level + 1.0, 0.0)), near);
			}
			if (far > 0.0) {
				vec4 big = textureLod(relief_map, on.yx / (relief_m * far_tile), max(round(level + 1.0 - log2(far_tile)), 0.0));
				big.gb = big.bg;
				shape += (big - vec4(grain_flat, 0.5, 0.5, 1.0)) * vec4(0.5, 1.0, 1.0, 1.0) * far * far_part;
			}
			grain = shape.r;
			float part = v_relief.x + v_relief.y;
			vec2 lean = (shape.gb * 2.0 - 1.0) * relief_slope * part;
			vec3 along = to_x ? VIEW_MATRIX[2].xyz : VIEW_MATRIX[0].xyz;
			vec3 up = flat_on ? VIEW_MATRIX[2].xyz : VIEW_MATRIX[1].xyz;
			NORMAL = normalize(NORMAL - along * lean.x - up * lean.y);
			colour.rgb *= mix(1.0, shape.a, part);
			// The light of the sky is one flat colour, so in the shade no shape shows.
			// One side of the sky gets a little more.
			colour.rgb *= clamp(1.0 + sky_side * dot(lean, flat_on ? vec2(-0.55, -0.56) : vec2(-0.55, -0.62)), 0.5, 1.45);
		} else {
			float own = textureLod(_texture_array_albedo, vec3(on * _texture_uv_scale_array[0], 0.0), max(round(level), 0.0)).r;
			grain = mix(grain, own, near);
		}
		// The eye of the bear is 0.5 m over the ground, where one pixel of the
		// tile is as large as a thumb. The same tile, small and turned, gives
		// the grit between them.
		// (The tile with the relief is twice as fine as the plain one.)
		float fine = relief_m > 0.0 ? level + 0.9 : level;
		if (fine < 0.6) {
			float grit = textureLod(_texture_array_albedo, vec3(on.yx * _texture_uv_scale_array[0] * 5.3, 0.0), max(round(level + 2.4), 0.0)).r;
			grain *= mix(1.0, grit / grain_flat, grit_part * (1.0 - smoothstep(-0.6, 0.6, fine)));
			if (level < -1.6) {
				grit = textureLod(_texture_array_albedo, vec3(on * _texture_uv_scale_array[0] * 23.0, 0.0), max(round(level + 4.5), 0.0)).r;
				grain *= mix(1.0, grit / grain_flat, grit_part * (1.0 - smoothstep(-2.8, -1.6, level)));
			}
		}
	}
	// A wall has less of it.
	grain = mix(1.0 + (grain * grain_gain - 1.0) * grain_more, grain * grain_gain, wall);
	// Loose sand has no stones and no pits. (Only in a world with dunes: at a mouth
	// the alpha is the edge, which reads as sand too, and all mouths got a smooth
	// ring.)
	if (ripple_wind != vec2(0.0)) {
		grain = mix(grain, 1.0, 0.75 * sand);
	}
	if (wall > 0.0 && strata_m > 0.0) {
		float px = bed_wide / strata_m * 2048.0;
		vec3 bed = textureLod(strata_map, vec2(0.5, bed_at / strata_m), log2(max(px, 1.0))).rgb;
		colour.rgb = mix(colour.rgb, bed, 0.8 * wall);
	}
	colour.rgb *= mix(1.0, v_hollow, wall);
	if (wall_map_m > 0.0) {
		// The colour map has one colour for each metre of the plan, and a wall
		// goes up 4 m in that.
		float steep = 1.0 - smoothstep(0.42, 0.72, dot(n, VIEW_MATRIX[1].xyz));
		float at = v_bed / wall_map_m;
		float wide = fwidth(at) * 512.0;
		if (steep > 0.0) {
			vec3 bed = textureLod(wall_map, vec2(0.5, at), log2(max(wide, 1.0))).rgb * 2.0;
			colour.rgb *= mix(vec3(1.0), bed, steep);
			grain = mix(grain, 1.0, steep * 0.6);
		}
	}
	if (lava_world_m > 0.0) {
		float heat = texture(lava_heat, v_vertex.xz / lava_world_m + 0.5).r;
		vec2 at = v_vertex.xz / lava_map_m;
		vec2 at_dx = dFdx(at);
		vec2 at_dy = dFdy(at);
		if (heat > 0.004) {
			// Under 0.1 is a crust with no light.
			float on = smoothstep(0.0, 0.1, heat);
			heat = clamp((heat - 0.1) / 0.9, 0.0, 1.0);
			vec4 crust = textureGrad(lava_map, at, at_dx, at_dy);
			vec2 lean = (crust.gb * 2.0 - 1.0) * on;
			NORMAL = normalize(NORMAL - VIEW_MATRIX[0].xyz * lean.x - VIEW_MATRIX[2].xyz * lean.y);
			colour.rgb *= mix(1.0, 0.5 + crust.a, on);
			// Where it is hot the cracks are wide and yellow, and where it is
			// cool only the middle of the big ones is still dull red.
			float open = smoothstep(1.0 - 0.95 * heat, 1.15 - 0.6 * heat, crust.r);
			float slow = 0.85 + 0.15 * sin(TIME * 0.6 + v_vertex.x * 0.35 + v_vertex.z * 0.23);
			vec3 hot = lava_colour * (0.35 + heat * slow) + vec3(0.0, 0.28, 0.03) * open * heat * heat;
			// A melt with no crust, in the pit of the cone.
			open = max(open, smoothstep(0.88, 1.0, heat));
			EMISSION = hot * open * lava_light + lava_colour * 0.05 * heat * heat;
		}
	}
	if (salt_cells != 0.0) {
		vec3 up = VIEW_MATRIX[1].xyz;
		float white = min(colour.r, min(colour.g, colour.b));
		float part = salt_cells * (1.0 - sand) * smoothstep(0.5, 0.78, white) * smoothstep(0.88, 0.96, dot(n, up));
		vec3 cell = texture(salt_map, v_vertex.xz / salt_map_m).rgb * 2.0 - 1.0;
		colour.rgb *= 1.0 + cell.r * part;
		NORMAL = normalize(NORMAL - (VIEW_MATRIX[0].xyz * cell.g + VIEW_MATRIX[2].xyz * cell.b) * part);
	}
	ALBEDO = colour.rgb * mix(1.0, grain, grain_strength);
	// No rock is darker than wet basalt: a wet wall in a gully at a lake was
	// dark four times over, a black sheet with no shape.
	float pale = dot(ALBEDO, vec3(0.3, 0.59, 0.11));
	ALBEDO *= sqrt(1.0 + bf_sky_shape * DARKEST / max(pale * pale, 1e-5));
	// Most of the light in the shade comes from above: with one flat colour, a
	// cliff in the shade had no shape.
	AO = 1.0 - bf_sky_shape * (0.5 - 0.5 * dot((INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).xyz, vec3(0.34, 0.90, 0.27)));
}

// The same as `diffuse_lambert`, but the sun does not reach the ground
// behind a hill. The shadow map of the renderer ends at 100 m.
void light() {
	float shine = ATTENUATION;
	if (LIGHT_IS_DIRECTIONAL) {
		shine = min(shine, textureLod(sun_map, v_vertex.xz / sun_map_m + 0.5, 0.0).r);
	}
	DIFFUSE_LIGHT += clamp(dot(NORMAL, LIGHT), 0.0, 1.0) * shine * LIGHT_COLOR / PI;
}
