// The giant crystals (BfGiants): flat faces of one mineral.
//
// The vertex colour is the colour of the mineral (sRGB). UV is the place on
// the face: x across from its middle line, y along from the head, in metres.
// UV2 is half of the width of the face and its length. So the shader knows
// how far the next edge is, with no texture and no more triangles.
//
// `clear_part`: 1 clear, 0 a stone, -1 a metal. Two texture reads.
shader_type spatial;
render_mode blend_mix, depth_draw_opaque, cull_back, diffuse_lambert, specular_disabled;

// 0.5 is middle.
// The sky gives less light to a side that looks away from it (`BfAtmosphere`).
global uniform float bf_sky_shape;
uniform sampler2D detail : filter_linear_mipmap, repeat_enable;
uniform float clear_part = 0.5;
// How strong the lines of growth across the face are (quartz), and the
// fibres along it (gypsum).
uniform float bands = 0.0;
uniform float fibres = 0.0;
// Salt grows faster at the edges of a cube: square steps go down to the
// middle of each face.
uniform float rings = 0.0;
// Water ran down a vein of quartz and left rust in its cracks.
uniform float stain = 0.0;
// The width of the light line at an edge, in metres.
uniform float edge_m = 0.11;
// In a cave (1): no sun, and the little light that the cave has.
uniform float cave = 0.0;
uniform float cave_glow = 0.16;
// The big shadows of the hills on the ground, as in `terrain_light.gdshader`.
uniform sampler2D sun_map : hint_default_white, filter_linear, repeat_disable;
uniform float sun_map_m = 2048.0;

varying float sun;
varying vec3 world_pos;
varying vec3 world_nrm;
varying vec3 own;

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	world_nrm = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
	vec3 c = COLOR.rgb;
	own = mix(pow((c + 0.055) / 1.055, vec3(2.4)), c / 12.92, lessThan(c, vec3(0.04045)));
	// A giant stands high over the ground: the hills shade its foot more.
	float ground_sun = textureLod(sun_map, world_pos.xz / sun_map_m + 0.5, 0.0).r;
	float away = smoothstep(70.0, 100.0, distance(world_pos, CAMERA_POSITION_WORLD));
	sun = mix(1.0, ground_sun, away * 0.6) * (1.0 - cave);
}

void fragment() {
	float clear = max(clear_part, 0.0);
	float metal = max(-clear_part, 0.0);
	vec2 at = UV;
	float edge = min(UV2.x - abs(at.x), min(at.y, UV2.y - at.y));
	float px = max(fwidth(at.x) + fwidth(at.y), 1e-4);

	// The grain: long along the crystal, or even on a stone.
	vec2 g = mix(at * vec2(0.21, 0.19), at * vec2(0.33, 0.035), clamp(fibres, 0.0, 1.0));
	float fine = texture(detail, g + world_nrm.xz).r - 0.5;
	float wide = texture(detail, g * 0.17 + world_nrm.zx * 3.0).r - 0.5;

	// Lines of growth: steps across the sides, closer together at some places.
	float y = at.y + wide * 1.5;
	float fade = 1.0 - smoothstep(0.25, 0.8, px);
	float line = fract(y * 0.8) * 0.6 + fract(y * 2.9 + 0.3) * 0.4 - 0.5;
	vec3 c = own * (1.0 + 0.22 * bands * line * fade);
	c *= 1.0 + fine * mix(0.75, 0.3, clear) + wide * mix(0.7, 0.45, clear);

	if (stain > 0.0) {
		float run = texture(detail, vec2(at.x * 0.11 + world_nrm.x, at.y * 0.012 + world_nrm.z)).r - 0.5;
		float crack = 1.0 - smoothstep(0.0, 0.05, abs(wide * 1.3 + fine * 0.5 + 0.06));
		float rust = clamp(smoothstep(0.02, 0.3, run + wide * 0.8) * 0.75 + crack * 0.6, 0.0, 1.0) * stain;
		c = mix(c, c * vec3(0.72, 0.42, 0.24), rust);
	}

	// The square steps of a cube of salt: a lit edge and a dark foot, wider
	// toward the middle.
	if (rings > 0.0) {
		float s = sqrt(max(edge, 0.0) + 0.02) * 2.3 + wide * 0.5;
		float k = fract(s);
		float seen = 1.0 - smoothstep(0.15, 0.5, fwidth(s));
		float step_line = smoothstep(0.72, 0.9, k) * (1.0 - smoothstep(0.93, 1.0, k)) - 0.8 * (1.0 - smoothstep(0.0, 0.2, k));
		c *= 1.0 + rings * seen * (0.3 * step_line - 0.05 * min(floor(s), 6.0));
	}

	// Clear: dark in the depth of a face, pale at the edges and where the
	// eye goes along the face.
	float rim = 1.0 - clamp(dot(normalize(NORMAL), normalize(VIEW)), 0.0, 1.0);
	float deep = smoothstep(0.0, 1.0, edge / max(0.55 * UV2.x, 0.05));
	c *= mix(1.0, mix(1.18, 0.72, deep), clear);
	// Veils: clouds inside the crystal move with the eye.
	vec3 v = normalize((INV_VIEW_MATRIX * vec4(VIEW, 0.0)).xyz);
	float veil = texture(detail, (world_pos.xy + world_pos.zz * vec2(0.6, 0.2) - v.xy * 2.5) * 0.045).r;
	c = mix(c, own * 1.35 + 0.03, clear * 0.45 * smoothstep(0.5, 0.75, veil));
	c = mix(c, mix(own, vec3(0.75, 0.82, 0.88), 0.7), (0.55 * clear + 0.5 * metal) * rim * rim * rim);

	// The edge: a thin light line that never gets thinner than a pixel.
	float w = max(edge_m, px * 0.8);
	float lit = (1.0 - smoothstep(0.35 * w, w, edge)) * clamp(1.6 * edge_m / w, 0.25, 1.0);
	vec3 pale = min(mix(c * 1.6, vec3(1.0), 0.16), vec3(1.0));
	c = mix(c, pale, lit * mix(0.4, 0.8, max(clear, metal)));
	// Each flat face has its own tone, also in the shade and in the smog.
	c *= 0.82 + 0.34 * dot(normalize(world_nrm), normalize(vec3(0.62, 0.45, -0.64)));

	ALBEDO = clamp(c, 0.0, 0.92);
	AO = 1.0 - bf_sky_shape * (1.0 - cave) * (0.5 - 0.5 * dot(normalize(world_nrm), vec3(0.34, 0.90, 0.27)));
	if (cave > 0.5) {
		// Each face has its own tone, as the crystals of the cave mesh.
		vec3 nw = normalize(world_nrm);
		float tone = 0.45 + 0.75 * max(dot(nw, normalize(vec3(0.55, 0.62, -0.35))), 0.0) + 0.2 * nw.y;
		float dist = distance(world_pos, CAMERA_POSITION_WORLD);
		EMISSION = c * cave_glow * tone * (1.0 - smoothstep(30.0, 90.0, dist));
	}
	ROUGHNESS = 1.0;
}

void light() {
	float shine = LIGHT_IS_DIRECTIONAL ? min(ATTENUATION, sun) : ATTENUATION;
	float clear = max(clear_part, 0.0);
	float metal = max(-clear_part, 0.0);
	float d = dot(NORMAL, LIGHT);
	// Clear stone takes light round the corner: its back is not black.
	float lambert = mix(clamp(d, 0.0, 1.0), clamp(d * 0.6 + 0.4, 0.0, 1.0), 0.6 * clear);
	float through = 0.10 * clear;
	DIFFUSE_LIGHT += (lambert * mix(shine, max(shine, 0.35), clear) + through) * LIGHT_COLOR / PI;
	// One flat glint for each face that turns to the sun.
	float h = clamp(dot(NORMAL, normalize(LIGHT + VIEW)), 0.0, 1.0);
	float glint = pow(h, 90.0) * 0.9 + pow(h, 14.0) * 0.12;
	SPECULAR_LIGHT += glint * (clear + metal) * step(0.0, d) * shine * LIGHT_COLOR / PI;
}
