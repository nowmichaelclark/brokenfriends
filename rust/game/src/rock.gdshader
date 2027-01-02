// The rock forms (BfRocks).
//
// The vertex colour is the cover: the colour of the ground map under the
// vertex (sRGB), and in alpha the part of rock (0: all cover). UV.x is the
// place in the layers of the zone and UV.y the shade (0.5: middle).
//
// Where alpha is 0, the light, the colour and the grain are the same as in
// `terrain_light.gdshader`, so no line shows where the rock meets the
// ground. The layers come from a small texture and not from the vertices,
// so a thin layer stays sharp on big triangles.
//
// Four texture reads: the layers, the detail on two sides, the grain.
shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, diffuse_lambert, specular_disabled;

// The colours of the layers, one period from left to right.
// The sky gives less light to a side that looks away from it (`BfAtmosphere`).
global uniform float bf_sky_shape;
// The square of how dark the darkest rock is, over `bf_sky_shape`.
const float DARKEST = 0.0035;
uniform sampler2D layers : source_color, filter_linear_mipmap, repeat_enable;
// The detail of the rock: 0.5 is middle.
uniform sampler2D detail : filter_linear_mipmap, repeat_enable;
// The grain texture of the ground (the same as on the terrain).
uniform sampler2D grain : source_color, filter_linear_mipmap, repeat_enable;
// The grain repeats each 1 / grain_scale metres (the terrain uses 0.25).
uniform float grain_scale = 0.25;
uniform float grain_strength : hint_range(0.0, 1.0) = 1.0;
// The detail repeats each 1 / detail_scale metres.
uniform float detail_scale = 0.17;
uniform float detail_strength : hint_range(0.0, 1.5) = 0.8;
// How much the detail breaks the edge between the rock and the cover.
uniform float edge_break : hint_range(0.0, 4.0) = 2.6;

uniform float face_shadow_lift_m = 1.0;
// The same, where the rock has the colour of the ground.
uniform float cover_shadow_lift_m = 2.0;

// The big shadows of the hills on the ground, as in `terrain_light.gdshader`.
uniform sampler2D sun_map : hint_default_white, filter_linear, repeat_disable;
uniform float sun_map_m = 2048.0;

varying float sun;
varying vec3 world_pos;
varying vec3 world_nrm;
varying vec3 cover;

vec3 to_linear(vec3 c) {
	return mix(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, lessThan(c, vec3(0.04045)));
}

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	world_nrm = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
	cover = to_linear(COLOR.rgb);
	// The cover has the light of the ground. The rock stands over the ground
	// and can be in the sun: near the eye the shadow map of the renderer
	// tells it, and where that map ends (100 m) the rock goes by the ground.
	float ground_sun = textureLod(sun_map, world_pos.xz / sun_map_m + 0.5, 0.0).r;
	float away = smoothstep(70.0, 100.0, distance(world_pos, CAMERA_POSITION_WORLD));
	sun = mix(ground_sun, mix(1.0, ground_sun, away), COLOR.a);
}

void fragment() {
	vec3 w = world_nrm * world_nrm;
	float side = clamp(w.x + w.z, 0.0, 1.0);
	float along = w.x / max(w.x + w.z, 1e-4);
	vec3 p = world_pos * detail_scale;
	float d = mix(texture(detail, p.xy).r, texture(detail, p.zy).r, along);
	float g = texture(grain, world_pos.xz * grain_scale).r;
	float a = COLOR.a;
	a = clamp(a + (d - 0.5) * edge_break * 4.0 * a * (1.0 - a), 0.0, 1.0);
	vec3 rock = texture(layers, vec2(UV.x, 0.5)).rgb * (UV.y * 2.0);
	rock *= 1.0 + (d - 0.5) * 2.0 * detail_strength * mix(0.45, 1.0, side);
	ALBEDO = mix(cover * mix(1.0, g, grain_strength), rock, a);
	// As in `terrain_light.gdshader`.
	float pale = dot(ALBEDO, vec3(0.3, 0.59, 0.11));
	ALBEDO *= sqrt(1.0 + bf_sky_shape * DARKEST / max(pale * pale, 1e-5));
	AO = 1.0 - bf_sky_shape * (0.5 - 0.5 * dot(normalize(world_nrm), vec3(0.34, 0.90, 0.27)));

	// The shadow test moves out from a triangle that is not parallel to its
	// smooth normal, as in terrain_light.gdshader: if not, a steep triangle
	// lies in its own shadow and has stripes.
	vec3 n = normalize(NORMAL);
	vec3 face = normalize(cross(dFdx(VERTEX), dFdy(VERTEX)));
	face = dot(face, n) < 0.0 ? -face : face;
	float lift = face_shadow_lift_m * max(length(cross(face, n)) - 0.2, 0.0);
	// The cover at the foot has the light of the ground, also on a wall that
	// looks away from the sun. There the test moves out from the rock, if
	// not the foot is a dark band with teeth (seeded seed 38, the dome).
	LIGHT_VERTEX = VERTEX + face * mix(cover_shadow_lift_m, lift, smoothstep(0.75, 1.0, COLOR.a));
}

// The same as `diffuse_lambert`, with the big shadows of the hills.
void light() {
	float shine = LIGHT_IS_DIRECTIONAL ? min(ATTENUATION, sun) : ATTENUATION;
	DIFFUSE_LIGHT += clamp(dot(NORMAL, LIGHT), 0.0, 1.0) * shine * LIGHT_COLOR / PI;
}
