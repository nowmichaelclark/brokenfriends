// The water in the caves (cave water pass, 2026-12-20): pools, streams,
// falls and their splashes (`bf-worldgen` `cave_water.rs`).
//
// The mesh bakes the look into the vertices:
//   COLOR.rgb  the deep colour (linear)
//   COLOR.a    surface: the clarity / 8; fall or splash: half its width / 8
//   UV.x       surface: the depth (level minus floor, negative on dry
//              floor); fall: 0 at the top to 1 at the foot; splash: radius
//   UV.y       the foam (0 to 0.99), + 10 for water that glows, + 20 × the
//              sky step (0 to 9), + 1000 for a fall, + 2000 for a splash,
//              + 3000 for the spray skirt at the foot of a fall
//   UV2        surface: the flow (m/s) of a stream, or (0, 1000 + the
//              distance to the shore) for a pool; fall: (across, down) in
//              metres; splash: the place on the disc (-1 to 1)
//
// A cave has no sun: the water gets the dim light of the cave rock
// (`cave_ambient`, `cave_light`, more near the camera), a soft sheen of
// the cave at a flat view and a small glint of a light at the camera, so
// the ripples shine. The haze is the same as the rock's (`cave.gdshader`).
shader_type spatial;
render_mode blend_mix, depth_draw_never, cull_disabled, unshaded, fog_disabled, shadows_disabled;

uniform sampler2D ripples : filter_linear_mipmap, repeat_enable;
uniform float ripple_scale_m = 4.0;
uniform float ripple_speed = 0.03;
uniform float ripple_strength = 0.24;
uniform float shore_fade_m = 0.1;
uniform float min_alpha = 0.18;
uniform float tint_alpha = 0.6;
uniform float clarity_scale = 8.0;
uniform float fresnel_alpha = 0.4;
// The colour of shallow water and of deep water: the deep colour times these.
uniform float shallow_lift = 1.1;
uniform float deep_dark = 0.5;
uniform float depth_tint_m = 2.0;
uniform vec3 foam_colour : source_color = vec3(0.80, 0.80, 0.76);
uniform float foam_strength = 0.85;
uniform float glow_strength = 0.5;
// How much of the cave the water mirrors at a flat view.
uniform float sheen = 0.35;
// The glint of a light at the camera (a lamp the eye carries): its
// strength and how far it reaches.
uniform float glint = 1.3;
uniform float glint_m = 22.0;
// The water is a little brighter than the rock, so it reads as water.
uniform float water_light = 0.5;
// The speed of the streaks of a fall, in metres each second.
uniform float fall_speed = 5.0;
// The cave light: copied from the cave material each frame.
uniform vec3 cave_ambient = vec3(0.3);
uniform float cave_light = 1.0;
uniform float near_light_m = 14.0;
uniform float near_light_gain = 1.2;
uniform vec3 sky_light = vec3(1.0, 0.9, 0.75);
uniform float sky_light_strength = 1.2;
uniform vec3 cave_fog_colour = vec3(0.016, 0.013, 0.011);
uniform float haze_start_m = 18.0;
uniform float haze_end_m = 130.0;
uniform float haze_on = 1.0;
uniform float camera_in_cave = 1.0;
uniform vec3 smog_fog_colour = vec3(0.74, 0.60, 0.42);
uniform float smog_fog_density = 0.006;

varying vec3 world_pos;
varying float cam_dist;
varying float mode; // 0 surface, 1 fall, 2 splash, 3 spray
varying vec3 world_nrm;
varying float foam;
varying float glow;
varying float sky;

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	cam_dist = distance(CAMERA_POSITION_WORLD, world_pos);
	float y = UV.y;
	mode = y >= 2500.0 ? 3.0 : (y >= 1500.0 ? 2.0 : (y >= 500.0 ? 1.0 : 0.0));
	world_nrm = (MODEL_MATRIX * vec4(NORMAL, 0.0)).xyz;
	y -= mode * 1000.0;
	float step_ = floor(y / 20.0);
	sky = step_ / 9.0;
	y -= step_ * 20.0;
	glow = y >= 5.0 ? 1.0 : 0.0;
	foam = y - glow * 10.0;
}

vec3 ripple_normal(vec2 p, vec2 flow, out float pattern) {
	float t = TIME * ripple_speed;
	float speed = length(flow);
	vec2 move = flow * TIME / ripple_scale_m;
	vec3 a = texture(ripples, p / ripple_scale_m + vec2(t, t * 0.6) - move).xyz;
	vec3 b = texture(ripples, p / ripple_scale_m * 2.3 + vec2(-t * 0.8, t * 1.1) - move * 1.7 + vec2(0.37, 0.61)).xyz;
	float strength = ripple_strength * (1.0 + speed * 0.3);
	vec3 n = vec3(0.0, 1.0, 0.0);
	n.xz += (a.xy * 2.0 - 1.0) * strength + (b.xy * 2.0 - 1.0) * strength * 0.6;
	pattern = mix(a.z, b.z, 0.35);
	return normalize(n);
}

// The light of the cave at a place: the dim light of the rock, more near
// the camera, and daylight where the sky shows.
vec3 cave_lit(float dist) {
	float q = dist / max(near_light_m, 0.1);
	float near = 1.0 + near_light_gain / (1.0 + q * q);
	float inside = 1.0 - smoothstep(0.35, 0.85, sky);
	float shaft = smoothstep(0.03, 0.3, sky);
	return cave_ambient * cave_light * near * water_light * inside + sky_light * sky_light_strength * shaft;
}

void fragment() {
	vec3 to_eye = normalize(CAMERA_POSITION_WORLD - world_pos);
	vec3 lit = cave_lit(cam_dist);
	vec3 colour;
	float alpha;
	vec3 emission = vec3(0.0);
	if (mode < 0.5) {
		// A pool or a stream seen from below (from a lower floor) does not
		// show: it has no underside.
		if (CAMERA_POSITION_WORLD.y < world_pos.y - 0.05) {
			discard;
		}
		float depth = UV.x;
		float d = max(depth, 0.0);
		float clarity = max(COLOR.a * clarity_scale, 0.05);
		bool still = UV2.y > 500.0;
		vec2 flow = still ? vec2(0.0) : UV2;
		float shore_dist = still ? UV2.y - 1000.0 : 1000.0;
		float pattern;
		vec3 n = ripple_normal(world_pos.xz, flow, pattern);
		float speed = length(flow);
		float edge = depth + (pattern - 0.5) * 0.06;
		float froth = clamp((pattern - 0.5) * 3.0 + foam * 2.0 - 1.0, 0.0, 1.0) * foam_strength * step(0.01, foam);
		froth = max(froth, smoothstep(0.62, 0.75, pattern) * clamp((speed - 0.8) / 2.0, 0.0, 1.0) * 0.5);
		float murk = smoothstep(0.0, depth_tint_m + 2.0 * clarity, d);
		vec3 water = COLOR.rgb * mix(shallow_lift, deep_dark, murk);
		vec3 base = mix(water, foam_colour, froth);
		float facing = clamp(dot(n, to_eye), 0.0, 1.0);
		float fresnel = pow(1.0 - facing, 5.0);
		// The sheen: the water mirrors the dim cave, more at a flat view.
		vec3 body_n = normalize(mix(vec3(0.0, 1.0, 0.0), n, 0.3));
		colour = base * lit * (0.8 + 0.2 * body_n.y);
		emission += lit * sheen * (0.05 + 0.6 * fresnel) * (1.0 - froth);
		// The glint of the lamp at the eye: the ripples that face it shine.
		float spec = pow(clamp(dot(reflect(-to_eye, n), to_eye), 0.0, 1.0), 60.0);
		emission += vec3(1.0, 0.95, 0.85) * glint * spec * (1.0 - smoothstep(glint_m * 0.3, glint_m, cam_dist)) * cave_light;
		float opacity = 1.0 - exp(-d / clarity);
		float tint = tint_alpha * smoothstep(0.0, 1.0, d);
		float shore = smoothstep(0.0, shore_fade_m, edge) * smoothstep(0.0, 0.05, depth);
		if (shore_dist < 900.0) {
			shore *= smoothstep(-0.3, 0.6, shore_dist + (pattern - 0.5) * 0.8);
		}
		alpha = clamp(max(max(opacity, froth), max(min_alpha, tint)) + fresnel * fresnel_alpha, 0.0, 1.0) * shore;
		if (glow > 0.5) {
			float pulse = 0.85 + 0.15 * sin(TIME * 1.3 + world_pos.x * 0.21 + world_pos.z * 0.17);
			// Brighter on the ripple crests and the foam, so the glow
			// moves and the water does not read as flat paint.
			emission += COLOR.rgb * glow_strength * (0.25 + 1.6 * pattern * pattern * pattern + froth) * pulse;
		}
	} else if (mode < 1.5) {
		// A fall: streaks that run down, foam at the edges and the foot.
		float across = UV2.x;
		float down = UV2.y;
		float half_w = max(COLOR.a * 8.0, 0.1);
		float s1 = texture(ripples, vec2(across * 0.45, (down - TIME * fall_speed) * 0.08)).z;
		float s2 = texture(ripples, vec2(across * 0.9 + 0.3, (down - TIME * fall_speed * 1.3) * 0.15)).z;
		float streak = clamp(s1 * 0.6 + s2 * 0.6 - 0.1, 0.0, 1.0);
		float side = abs(across) / half_w;
		float white = clamp(streak * 0.8 + side * 0.35 + UV.x * 0.3, 0.0, 1.0);
		vec3 base = mix(COLOR.rgb * shallow_lift, foam_colour, white * 0.75);
		// The sheet is round: the part that faces the eye is lighter, the
		// sides that turn away are darker.
		float face = abs(dot(normalize(world_nrm), to_eye));
		colour = base * lit * (0.55 + 0.6 * face);
		emission += lit * sheen * 0.25 * streak;
		// Ragged edges that break up more near the foot.
		float edge_fade = 1.0 - smoothstep(0.65 - 0.3 * UV.x, 1.0, side + (streak - 0.5) * (0.4 + 0.6 * UV.x));
		float top_fade = smoothstep(0.0, 0.03, UV.x);
		alpha = clamp(0.45 + streak * 0.5, 0.0, 0.95) * edge_fade * top_fade;
		if (glow > 0.5) {
			emission += COLOR.rgb * glow_strength * (0.7 + streak);
		}
	} else if (mode > 2.5) {
		// The spray at the foot: it rises, churns and thins out upward.
		float v = UV.x;
		float p1 = texture(ripples, vec2(UV2.x * 2.0, UV2.y * 0.25 + TIME * 0.7)).z;
		float p2 = texture(ripples, vec2(UV2.x * 3.7 + 0.4, UV2.y * 0.4 + TIME * 1.1)).z;
		float churn = clamp(p1 * 0.7 + p2 * 0.6 - 0.25, 0.0, 1.0);
		colour = mix(COLOR.rgb * shallow_lift, foam_colour, 0.8) * lit;
		alpha = churn * pow(clamp(1.0 - v, 0.0, 1.0), 1.2) * 0.75;
		if (glow > 0.5) {
			emission += COLOR.rgb * glow_strength * churn * 0.6;
		}
	} else {
		// A splash: a ring of churning foam on the water or the floor.
		float r = length(UV2);
		float pattern = texture(ripples, world_pos.xz * 0.35 + vec2(TIME * 0.21, -TIME * 0.17)).z;
		float pattern2 = texture(ripples, world_pos.xz * 0.8 - vec2(TIME * 0.33, TIME * 0.27)).z;
		float churn = clamp(pattern * 0.7 + pattern2 * 0.6 - 0.2 + (1.0 - r) * 0.4, 0.0, 1.0);
		colour = mix(COLOR.rgb * shallow_lift, foam_colour, 0.85) * lit;
		alpha = churn * (1.0 - smoothstep(0.55, 1.0, r + (pattern - 0.5) * 0.3)) * 0.85;
		if (glow > 0.5) {
			emission += COLOR.rgb * glow_strength * churn;
		}
	}
	// The haze, as on the rock.
	float near_sky = smoothstep(0.5, 0.9, sky);
	float h = clamp((cam_dist - haze_start_m) / max(haze_end_m - haze_start_m, 1.0), 0.0, 1.0);
	float cave_fog = h * h * (3.0 - 2.0 * h) * haze_on * camera_in_cave;
	float smog_fog = 1.0 - exp(-cam_dist * smog_fog_density);
	float fog = mix(cave_fog, max(smog_fog, cave_fog), near_sky);
	vec3 fog_colour = mix(cave_fog_colour, smog_fog_colour, near_sky);
	ALBEDO = (colour + emission) * (1.0 - fog) + fog_colour * fog;
	ALPHA = alpha;
}
