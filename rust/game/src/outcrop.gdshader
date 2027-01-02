// The bare rock round the mouth of a cave (`bf_worldgen::rocks::lintel`).
//
// The vertex colour is the colour of the hill behind it (sRGB). The rest is as
// the steep ground of the terrain (`terrain_light.gdshader`): the layers by
// height, the tile of the rock with its cracks, and the light. So the rock is a
// part of its hill, and no line shows where the two meet.
//
// Three texture reads: the layers, the tile, the grit near the eye.
shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, diffuse_lambert, specular_disabled;

// The tile of the ground (8 m) and the one with its shape (16 m).
uniform sampler2D ground_tile : source_color, hint_default_white, filter_linear_mipmap, repeat_enable;
uniform float ground_tile_m = 8.0;
uniform float ground_flat = 0.72;
uniform float relief_on = 0.0;
uniform sampler2D relief_map : filter_linear_mipmap, repeat_enable;
uniform float relief_slope = 2.0;
// How much of that shape shows: the rock has blocks and steps of its own.
uniform float shape_part = 0.5;
// The layers of the rock by height (0 m: none).
uniform sampler2D bed_map : source_color, filter_linear_mipmap, repeat_disable;
uniform float bed_map_m = 0.0;
uniform float bed_low = 0.0;
uniform vec2 bed_lean = vec2(0.0);
// How much more light comes from one side of the sky.
uniform float sky_side = 1.0;
// How much less light the sky gives to a side that looks away from it, in a land
// world (`BfAtmosphere`). Zero in a plain world.
global uniform float bf_sky_shape;
// The square of how dark the darkest rock is, over `bf_sky_shape`.
const float DARKEST = 0.0075;
uniform float face_shadow_lift_m = 1.0;

// The big shadows of the hills on the ground, as in `terrain_light.gdshader`.
uniform sampler2D sun_map : hint_default_white, filter_linear, repeat_disable;
uniform float sun_map_m = 2048.0;

varying float sun;
varying vec3 world_pos;
varying vec3 world_nrm;
varying vec3 hill;
// The height in the layers of the rock, as the terrain has it.
varying float bed_at;

vec3 to_linear(vec3 c) {
	return mix(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, lessThan(c, vec3(0.04045)));
}

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	world_nrm = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
	hill = to_linear(COLOR.rgb);
	bed_at = world_pos.y + 1.5 * sin(world_pos.x * 0.071 + 1.3 * sin(world_pos.z * 0.043))
		+ 0.8 * sin(world_pos.z * 0.19 + world_pos.x * 0.05) - dot(bed_lean, world_pos.xz) - bed_low;
	// Near the eye the shadow map of the renderer tells the sun, and where that
	// map ends (100 m) the rock goes by the ground.
	float ground_sun = textureLod(sun_map, world_pos.xz / sun_map_m + 0.5, 0.0).r;
	sun = mix(1.0, ground_sun, smoothstep(70.0, 100.0, distance(world_pos, CAMERA_POSITION_WORLD)));
}

void fragment() {
	vec3 nw = normalize(world_nrm);
	vec3 way = abs(nw);
	float wall = 1.0 - smoothstep(0.52, 0.76, nw.y);
	vec3 rock = hill;
	if (bed_map_m > 0.0 && wall > 0.0) {
		float px = fwidth(bed_at) / bed_map_m * 2048.0;
		vec3 bed = textureLod(bed_map, vec2(0.5, bed_at / bed_map_m), log2(max(px, 1.0))).rgb;
		rock = mix(rock, bed, 0.8 * wall);
	}
	bool flat_on = way.y > 0.62;
	bool to_x = way.x > way.z;
	vec2 on = flat_on ? world_pos.xz : (to_x ? world_pos.zy : world_pos.xy);
	vec3 wide_x = dFdx(world_pos);
	vec3 wide_y = dFdy(world_pos);
	float level = 0.5 * log2(max(max(dot(wide_x, wide_x), dot(wide_y, wide_y)), 1e-8) * 1024.0);
	float grain;
	if (relief_on > 0.0) {
		vec4 shape = textureLod(relief_map, on / (2.0 * ground_tile_m), max(level + 1.0, 0.0));
		grain = shape.r;
		// Where the tile turns to the next side of the rock, its shape fades out.
		float second = flat_on ? max(way.x, way.z) : max(way.y, min(way.x, way.z));
		float part = shape_part * (1.0 - smoothstep(3.4, 4.4, level))
			* smoothstep(0.0, 0.2, max(way.y, max(way.x, way.z)) - second);
		vec2 lean = (shape.gb * 2.0 - 1.0) * relief_slope * part;
		nw = normalize(nw - (flat_on ? vec3(lean.x, 0.0, lean.y)
			: (to_x ? vec3(0.0, lean.y, lean.x) : vec3(lean.x, lean.y, 0.0))));
		rock *= mix(1.0, shape.a, part);
		rock *= clamp(1.0 + sky_side * dot(lean, flat_on ? vec2(-0.55, -0.56) : vec2(-0.55, -0.62)), 0.5, 1.45);
	} else {
		grain = textureLod(ground_tile, on / ground_tile_m, max(level, 0.0)).r;
	}
	float fine = level + 0.9;
	if (fine < 0.6) {
		float grit = textureLod(ground_tile, on.yx * 5.3 / ground_tile_m, max(level + 2.4, 0.0)).r;
		grain *= mix(1.0, grit / ground_flat, 0.8 * (1.0 - smoothstep(-0.6, 0.6, fine)));
	}
	ALBEDO = rock * grain * 1.2;
	// As in `terrain_light.gdshader`.
	float pale = dot(ALBEDO, vec3(0.3, 0.59, 0.11));
	ALBEDO *= sqrt(1.0 + bf_sky_shape * DARKEST / max(pale * pale, 1e-5));
	AO = 1.0 - bf_sky_shape * (0.5 - 0.5 * dot(nw, vec3(0.34, 0.90, 0.27)));

	// The shadow test moves out from a triangle that is not parallel to its
	// smooth normal, as in `terrain_light.gdshader`.
	vec3 n = normalize(NORMAL);
	vec3 face = normalize(cross(dFdx(VERTEX), dFdy(VERTEX)));
	face = dot(face, n) < 0.0 ? -face : face;
	LIGHT_VERTEX = VERTEX + face * face_shadow_lift_m * max(length(cross(face, n)) - 0.2, 0.0);
	NORMAL = normalize((VIEW_MATRIX * vec4(nw, 0.0)).xyz);
}

// The same as `diffuse_lambert`, with the big shadows of the hills.
void light() {
	float shine = LIGHT_IS_DIRECTIONAL ? min(ATTENUATION, sun) : ATTENUATION;
	DIFFUSE_LIGHT += clamp(dot(NORMAL, LIGHT), 0.0, 1.0) * shine * LIGHT_COLOR / PI;
}
