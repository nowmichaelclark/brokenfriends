// The water in the caves (cave water pass, 2026-12-20): pools, streams,
// falls and their splashes (`bf-worldgen` `cave_water.rs`).
//
// The mesh bakes the look into the vertices:
//   COLOR.rgb  the colour (linear); on a surface it has the depth in it
//   COLOR.a    surface: the opacity at its depth; fall or splash: half
//              its width / 8
//   UV.x       surface: the distance to the rock (positive in the water);
//              fall: 0 at the top to 1 at the foot; splash: radius
//   UV.y       the foam (0 to 0.99), + 10 for water that glows, + 20 × the
//              sky step (0 to 9), + 1000 for a fall, + 2000 for a splash,
//              + 3000 for the spray skirt at the foot of a fall
//   UV2        surface: the flow (m/s) of a stream, or (0, 1000) for a
//              pool; fall: (across, down) in metres; splash: the place on
//              the disc (-1 to 1)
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
uniform float fresnel_alpha = 0.4;
// The colour of a fall: the colour of the water times this.
uniform float shallow_lift = 1.1;
// The water fades in over this distance from the rock, and a thin bright
// line of water lies along the shore.
uniform float shore_fade_m = 0.14;
uniform float shore_line = 0.5;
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
	// The slow bends keep the tiles from standing in straight rows on a
	// large lake.
	vec2 q = (p + 0.9 * vec2(sin(p.y * 0.33), sin(p.x * 0.27 + 1.0))) / ripple_scale_m;
	vec3 a;
	if (speed > 0.01) {
		// A stream: the ripples move with the flow for a short time and
		// start again, in two turns that fade over each other. A move that
		// grows with TIME would pull the pattern into threads at each bend.
		vec2 move = flow * 1.5 / ripple_scale_m;
		float p1 = fract(TIME / 1.5);
		float p2 = fract(TIME / 1.5 + 0.5);
		vec3 a1 = texture(ripples, q - move * p1).xyz;
		vec3 a2 = texture(ripples, q - move * p2 + vec2(0.43, 0.19)).xyz;
		a = mix(a1, a2, abs(p1 * 2.0 - 1.0));
	} else {
		a = texture(ripples, q + vec2(t, t * 0.6)).xyz;
	}
	// Turned by 36 degrees, so the tiles of the two do not line up.
	vec2 qb = vec2(q.x * 0.809 - q.y * 0.588, q.x * 0.588 + q.y * 0.809);
	vec3 b = texture(ripples, qb * 2.3 + vec2(-t * 0.8, t * 1.1) + vec2(0.37, 0.61)).xyz;
	float strength = ripple_strength * (1.0 + speed * 0.3);
	vec3 n = vec3(0.0, 1.0, 0.0);
	vec2 bn = b.xy * 2.0 - 1.0;
	bn = vec2(bn.x * 0.809 + bn.y * 0.588, bn.y * 0.809 - bn.x * 0.588);
	n.xz += (a.xy * 2.0 - 1.0) * strength + bn * strength * 0.6;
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
		// show: it has no underside. The side of the sheet counts and not the
		// height: a stream that comes down a tunnel is over the camera too.
		// `VERTEX` is relative to the eye, so it stays exact when the camera
		// goes through the surface. The world place does not: it made stripes.
		vec3 side = cross(dFdx(VERTEX), dFdy(VERTEX));
		float side_up = (INV_VIEW_MATRIX * vec4(side, 0.0)).y;
		if (dot(side, -VERTEX) * side_up < 0.0) {
			discard;
		}
		float shore_dist = UV.x;
		vec2 flow = UV2.y > 500.0 ? vec2(0.0) : UV2;
		float pattern;
		vec3 n = ripple_normal(world_pos.xz, flow, pattern);
		float speed = length(flow);
		// The water laps at the shore: its edge moves a little with the
		// ripples and with a slow swell.
		float swell = sin(TIME * 0.9 + (world_pos.x + world_pos.z) * 0.35) * 0.015;
		float lap = shore_dist + (pattern - 0.5) * 0.07 + swell;
		float froth = clamp((pattern - 0.5) * 3.0 + foam * 2.0 - 1.0, 0.0, 1.0) * foam_strength * step(0.01, foam);
		froth = max(froth, smoothstep(0.62, 0.75, pattern) * clamp((speed - 0.8) / 2.0, 0.0, 1.0) * 0.5);
		vec3 base = mix(COLOR.rgb, foam_colour, froth);
		float facing = clamp(dot(n, to_eye), 0.0, 1.0);
		float fresnel = pow(1.0 - facing, 5.0);
		// Still water far from the shore is calm; near it, broken.
		vec3 body_n = normalize(mix(vec3(0.0, 1.0, 0.0), n, 0.3));
		colour = base * lit * (0.7 + 0.3 * body_n.y) * (0.75 + 0.5 * pattern);
		// The sheen: the water mirrors the dim cave, more at a flat view.
		emission += lit * sheen * (0.04 + 0.5 * fresnel) * (0.5 + pattern) * (1.0 - froth);
		// Near a mouth it mirrors the sky, as the water outside does.
		emission += smog_fog_colour * (0.01 + 0.12 * fresnel) * smoothstep(0.4, 0.95, sky) * (1.0 - froth);
		// The glint of the lamp at the eye: the ripples that face it shine.
		float spec = pow(clamp(dot(reflect(-to_eye, n), to_eye), 0.0, 1.0), 60.0);
		emission += vec3(1.0, 0.95, 0.85) * glint * spec * (1.0 - smoothstep(glint_m * 0.3, glint_m, cam_dist)) * cave_light;
		// The bright line of the shore: thin, broken, gone in the deep.
		// Water that ends in open air has an opacity under the lowest one of
		// `water_colour`: it fades with no shore.
		float full = clamp(COLOR.a / 0.22, 0.0, 1.0);
		float line = full * smoothstep(0.0, 0.05, lap) * (1.0 - smoothstep(0.06, 0.3, lap));
		// A whole line round each rock was a drawing. It shows in parts, which
		// move slowly along the shore.
		line *= smoothstep(0.42, 0.68, texture(ripples, world_pos.xz * 0.19 + vec2(TIME * 0.011, TIME * 0.008)).z);
		emission += lit * shore_line * line * (0.4 + pattern) * (0.3 + 0.7 * COLOR.a);
		alpha = clamp(max(COLOR.a, froth) + fresnel * fresnel_alpha + line * 0.12, 0.0, 1.0);
		alpha *= smoothstep(0.0, shore_fade_m, lap) * full;
		if (glow > 0.5) {
			// The light is in the water: stronger where it is deep, in slow
			// clouds, with small sparks. The shore stays dark.
			float cloud = texture(ripples, world_pos.xz * 0.043 + vec2(TIME * 0.006, -TIME * 0.004)).z;
			float body = COLOR.a * COLOR.a * smoothstep(-0.1, 1.6, shore_dist);
			float pulse = 0.85 + 0.15 * sin(TIME * 0.7 + world_pos.x * 0.21 + world_pos.z * 0.17);
			// The clouds have dark water between them, so a large lake is no
			// flat plate of light.
			float patches = smoothstep(0.32, 0.72, cloud);
			vec3 light = COLOR.rgb * (0.12 + body * (0.12 + 0.75 * patches));
			light += (COLOR.rgb + 0.25) * smoothstep(0.64, 0.8, pattern) * patches * body * 0.6 * (1.0 - smoothstep(12.0, 40.0, cam_dist));
			emission += light * glow_strength * pulse * (1.0 + froth);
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
		float top_fade = smoothstep(0.0, 0.45, down + (streak - 0.5) * 0.5);
		alpha = clamp(0.45 + streak * 0.5, 0.0, 0.95) * edge_fade * top_fade;
		// Under the foot (`FOOT_UNDER_M`) it breaks up, where no floor hides it.
		float under = down - down / max(UV.x, 0.01);
		alpha *= 1.0 - smoothstep(0.3, 1.4, under + (streak - 0.4) * step(0.01, under));
		if (glow > 0.5) {
			emission += COLOR.rgb * glow_strength * (0.7 + streak);
		}
	} else if (mode > 2.5) {
		// The spray at the foot: it rises, churns and thins out upward.
		float v = UV.x;
		float p1 = texture(ripples, vec2(UV2.x * 2.0, UV2.y * 0.25 + TIME * 0.7)).z;
		float p2 = texture(ripples, vec2(UV2.x * 3.5 + 0.4, UV2.y * 0.4 + TIME * 1.1)).z;
		float churn = clamp(p1 * 0.7 + p2 * 0.6 - 0.25, 0.0, 1.0);
		colour = mix(COLOR.rgb * shallow_lift, foam_colour, 0.8) * lit;
		// It is thin at the very foot too, so that a floor that is not flat
		// does not cut it with a hard line.
		alpha = churn * pow(clamp(1.0 - v, 0.0, 1.0), 1.2) * smoothstep(0.0, 0.3, v) * 0.85;
		// It is a thin shell: it fades where it turns its edge to the camera,
		// or its outline shows as two straight wings.
		alpha *= smoothstep(0.1, 0.75, abs(dot(normalize(NORMAL), VIEW)));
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
