// The water of Broken Friends: lakes, ponds (S-160) and rivers (S-162,
// plan/demo-2.md, "Water look").
//
// Rust (water_mesh.rs) bakes the look into the vertices:
//   COLOR.rgb  the deep colour of the body (linear)
//   COLOR.a    the clarity / clarity_scale (the depth in metres that hides
//              about 63% of the ground)
//   UV.x       the water depth at the vertex: level minus ground (negative
//              on dry ground at the shore)
//   UV.y       foam, 0 to 1 (rapids and falls of the rivers), plus 10
//              for a body that glows (bioluminescent, Look::Glow); a part
//              of the glow has steps of 2
//   UV2        the flow vector in m/s of a river; for a lake or a pond
//              (0, 1000 + the distance to the shore in metres, negative
//              on dry ground)
//
// Rivers use the flow-map method of Portal 2 (Vlachos 2010): two ripple
// layers move with the flow. Each layer jumps back after one cycle, and
// their phases are half a cycle apart. A layer has no weight when it
// jumps, so the jump does not show. Still water keeps its slow drift.
//
// The water pass of 2026-12-20 (Mikey: the water reads 4 or 5 of 10):
// - Depth colour: shallow water is lighter (lit silt and sand), deep
//   water darker, so a lake shows its shape. No extra texture read.
// - The shore edge is broken by the ripple noise (the blue channel of
//   the ripple texture is its height), so it does not follow the quads.
// - A band of wash foam laps at the shore of lakes and ponds.
// - Rivers: the first ripple layer is stretched along the flow, so fast
//   water shows streaks; fast, shallow water foams (rocks, banks).
// - Still water has slow calm and rough patches (`slick`), made in the
//   vertex shader with no texture read.
// - The pool under a fall foams: the foam comes in UV.y from the mesh.
//
// Cost (S-180): the render mode of the blended water is `blend_mix`. The
// opaque deep quads use the same code with OPAQUE_WATER (no blending).
// FAKE_GLINT (unshaded water) replaces the lights of Godot with a
// Lambert term of the sun, the flat ambient light and a sun glint.
//
// The shader reads no screen texture and no depth texture: the depth in
// the vertices gives the colour and the opacity. There are no
// reflections and no refraction. The fog of the environment applies.
shader_type spatial;
/*DEFINES*/
render_mode /*BLEND_MODES*/cull_back, diffuse_lambert, specular_schlick_ggx/*EXTRA_MODES*/;

uniform sampler2D ripples : filter_linear_mipmap, repeat_enable;
// 0, 1 or 2 ripple layers (the first cut of the GPU budget is 1).
uniform int ripple_layers = 2;
// The size of one tile of the ripple texture, in metres.
uniform float ripple_scale_m = 5.0;
// How fast the ripples move, in tiles each second.
uniform float ripple_speed = 0.03;
// How much the ripples bend the normal.
uniform float ripple_strength = 0.21;
// The water fades out above this depth at the shore, in metres (0: no fade).
uniform float shore_fade_m = 0.5;
// The opacity that the edge of the view adds (Fresnel).
uniform float fresnel_alpha = 0.45;
// The least opacity of thin, clear water.
uniform float min_alpha = 0.1;
uniform float roughness = 0.12;
uniform float specular = 0.5;
// The clarity in COLOR.a is clarity / clarity_scale.
uniform float clarity_scale = 8.0;
// The water has no reflections. At a flat view it gets this pale colour
// of the smog sky instead, so it reads as water.
uniform vec3 sky_colour : source_color = vec3(0.82, 0.74, 0.60);
uniform float sky_reflect = 0.6;
// The most of the sky mirrored at a flat view.
uniform float reflect_max = 0.3;
// The strength of the sharp sun glint.
uniform float glint = 0.5;
// The most that the sharp glint adds, before `glint` and the sun light.
uniform float glint_cap = 0.6;
// A thin light line where the water meets the ground (`lip_m` wide).
uniform float lip_strength = 0.55;
uniform float lip_m = 0.5;

// The sun for the glint of unshaded water (FAKE_GLINT): the direction
// toward the sun and its colour with the strength.
uniform vec3 sun_dir = vec3(0.0, 1.0, 0.0);
uniform vec3 sun_light = vec3(1.0);
// The flat ambient light, for the diffuse light of unshaded water.
uniform vec3 ambient_light = vec3(0.5);

// The time of one cycle of the river ripples, in seconds. A long cycle
// stretches the ripples more.
uniform float flow_cycle_s = 1.5;
// Flow faster than this (m/s) uses the flow-map ripples fully.
uniform float flow_full_mps = 0.3;
// Fast water bends the normal more: the ripple strength for each m/s.
uniform float flow_ripple_gain = 0.25;
// The colour of the foam on rapids, and how much the foam shows.
uniform vec3 foam_colour : source_color = vec3(0.86, 0.84, 0.78);
uniform float foam_strength = 0.85;
// A glowing body (bioluminescent) adds its deep colour as light: this
// much, and more on the ripple crests and the foam.
uniform float glow_strength = 0.9;
// The water pass (2026-12-20).
// The colour of shallow water: the deep colour times this.
uniform float shallow_lift = 1.15;
// The colour of deep water: the deep colour times this.
uniform float deep_dark = 0.72;
// The colour goes from shallow to deep over this depth plus 2 clarities,
// in metres.
uniform float depth_tint_m = 3.0;
// The noise moves the shore edge up and down by this much, in metres.
uniform float shore_noise_m = 0.3;
// The band of wash foam at the shore is this wide across the ground, in
// metres (0: no wash), and how much it shows.
uniform float shore_wash_m = 1.6;
uniform float shore_wash_strength = 0.6;
// How fast the wash laps, in radians each second.
uniform float wash_speed = 0.8;
// Fast water foams where it is shallow: how much (0: never).
uniform float rock_foam = 0.6;
// Fast rivers show white streaks along the flow: how much.
uniform float streak_strength = 0.4;
// The ripples of a river are this many times longer along the flow.
uniform float flow_stretch = 2.5;
// Still water has calm and rough patches: how much they change the
// ripples (0: none).
uniform float slick_strength = 0.3;
// A lake or a pond fades out over this distance from its edge, across the
// ground, in metres (`MeshParams::edge_fade_m`).
uniform float edge_fade_m = 2.0;
// Clear water at least this opaque where it is 1 m deep or more, so it
// keeps its colour over the ground.
uniform float tint_alpha = 0.62;
// The opaque quads start at this many clarities (`opaque_clarities`).
uniform float opaque_from_m = 2.0;

varying vec3 world_pos;
varying float depth;
varying vec4 look;
varying vec2 flow;
varying float foam;
varying float glow;
varying float slick;
// The distance to the shore across the ground, in metres (lakes and
// ponds); 1000 for a river, which has no wash.
varying float shore_dist;
// The distance from the camera, in metres.
varying float cam_dist;

void vertex() {
	world_pos = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	depth = UV.x;
	// Steps of 2 (`GLOW_STEP`): a glowing river fades into a plain lake.
	glow = floor(UV.y * 0.5 + 0.001) * 0.2;
	foam = UV.y - glow * 10.0;
	if (UV2.y > 500.0) {
		flow = vec2(0.0);
		shore_dist = UV2.y - 1000.0;
	} else {
		flow = UV2;
		shore_dist = 1000.0;
	}
	look = COLOR;
	cam_dist = distance(CAMERA_POSITION_WORLD, world_pos);
	// Calm and rough patches of about 40 m that drift slowly.
	vec2 q = world_pos.xz;
	slick = 0.5 + 0.5 * sin(q.x * 0.031 + TIME * 0.05 + 2.0 * sin(q.y * 0.023))
		* sin(q.y * 0.027 - TIME * 0.04 + 2.0 * sin(q.x * 0.019));
}

// One stretched ripple layer of a river: the ripple height (z) and the
// slope in world axes (xy). `turn` is the direction, in steps of 22.5
// degrees. It is a fixed step, not the flow itself: the pattern turns
// about the middle of the zone, so far out a small change of the flow
// would pull it into zigzag lines (2026-12-23).
vec3 stream_layer(vec2 p, vec2 px, vec2 py, float turn, float moved, vec2 drift) {
	float a = turn * PI / 8.0;
	vec2 along = vec2(cos(a), sin(a));
	vec2 across = vec2(-along.y, along.x);
	float thin = 1.0 / max(flow_stretch, 1.0);
	vec2 size = vec2(thin, 1.0) / ripple_scale_m;
	vec2 uv = (vec2(dot(p, along), dot(p, across)) - vec2(moved, 0.0)) * size + drift;
	vec3 r = textureGrad(ripples, uv, vec2(dot(px, along), dot(px, across)) * size,
			vec2(dot(py, along), dot(py, across)) * size).xyz;
	vec2 g = r.xy * 2.0 - 1.0;
	// The x of the texture runs along the flow: turn the normal back.
	return vec3(along * g.x * thin + across * g.y, r.z);
}

// Gives the normal of the ripples. `pattern` gets the ripple height
// (the blue channel, 0 to 1) for the foam and the shore noise.
vec3 ripple_normal(vec2 p, float churn, out float pattern) {
	vec3 n = vec3(0.0, 1.0, 0.0);
	pattern = 0.5;
	float t = TIME * ripple_speed;
	float speed = length(flow);
	float river = clamp(speed / flow_full_mps, 0.0, 1.0);
	float phase = TIME / flow_cycle_s;
	float t0 = fract(phase);
	float t1 = fract(phase + 0.5);
	// A triangle weight: 0 when the layer jumps back, 1 in the middle.
	float w0 = mix(1.0, 1.0 - abs(1.0 - 2.0 * t0), river);
	float w1 = mix(0.6, 1.0 - abs(1.0 - 2.0 * t1), river);
	if (ripple_layers < 2) {
		w0 = 1.0;
	}
	vec2 move1 = flow * (t1 * flow_cycle_s) / ripple_scale_m;
	float calm = mix(1.0 - slick_strength + 2.0 * slick_strength * slick, 1.0, river);
	// Far ripples are weaker: at a flat view they turn into dark smudges.
	float far = smoothstep(15.0, 120.0, cam_dist);
	float strength = ripple_strength * (1.0 + speed * flow_ripple_gain) * calm * (1.0 + churn * 1.2) * mix(1.0, 0.45, far);
	vec2 px = dFdx(p);
	vec2 py = dFdy(p);
	if (ripple_layers > 0) {
		// Still water has one plain layer. A river has the layers of the two
		// nearest directions, stretched along the flow, so it shows streaks.
		// Each one changes its direction only while its weight is 0.
		vec2 drift = vec2(t, t * 0.6);
		vec3 a = vec3(0.0);
		if (river < 1.0) {
			// A large lake showed the tile of the ripples as a grid. Far away the
			// same tile lies turned and five times as large.
			float wide = smoothstep(25.0, 80.0, cam_dist);
			vec3 still = vec3(0.5);
			if (wide < 1.0) {
				still = textureGrad(ripples, p / ripple_scale_m + drift, px / ripple_scale_m, py / ripple_scale_m).xyz;
			}
			if (wide > 0.0) {
				mat2 turned = mat2(vec2(0.161, 0.118), vec2(-0.118, 0.161)) / ripple_scale_m;
				vec3 large = textureGrad(ripples, turned * p + 0.3 * drift, turned * px, turned * py).xyz;
				still = mix(still, large, wide);
			}
			a += vec3(still.xy * 2.0 - 1.0, still.z) * (1.0 - river);
		}
		if (river > 0.0) {
			float turn = atan(flow.y, flow.x) * 8.0 / PI;
			float even = 2.0 * round(turn * 0.5);
			float odd = 2.0 * floor(turn * 0.5) + 1.0;
			float w = abs(turn - even);
			float moved = speed * t0 * flow_cycle_s;
			a += river * mix(stream_layer(p, px, py, even, moved, drift), stream_layer(p, px, py, odd, moved, drift), w);
		}
		n.xz += a.xy * strength * w0;
		pattern = a.z;
	}
	// The small second layer is one grey mean far away: it is not read there.
	float small = 1.0 - smoothstep(90.0, 140.0, cam_dist);
	if (ripple_layers > 1 && small > 0.0) {
		w1 *= small;
		vec2 size = vec2(2.3 / ripple_scale_m);
		vec3 b = textureGrad(ripples, (p / ripple_scale_m - move1) * 2.3 + vec2(-t * 0.8, t * 1.1) + vec2(0.37, 0.61),
				px * size, py * size).xyz;
		n.xz += (b.xy * 2.0 - 1.0) * strength * w1;
		pattern = mix(pattern, b.z, 0.35 * w1 / (w0 + w1));
	}
	return normalize(n);
}

void fragment() {
	float clarity = max(look.a * clarity_scale, 0.05);
	float d = max(depth, 0.0);
	float opacity = 1.0 - exp(-d / clarity);
	float speed = length(flow);
	float pattern;
	vec3 world_normal = ripple_normal(world_pos.xz, clamp(foam, 0.0, 1.0), pattern);
	// The shore edge, moved up and down by the noise, so it does not
	// follow the straight edges of the quads.
	float edge = depth + (pattern - 0.5) * shore_noise_m;
	// Fast, shallow water breaks white (rocks, the banks of a rapid), and
	// fast water shows streaks along the flow.
	float fast = clamp((speed - 0.6) / 1.8, 0.0, 1.0);
	float rocks = fast * (1.0 - smoothstep(0.08, 0.5, d)) * rock_foam * smoothstep(0.42, 0.68, pattern);
	float all_foam = max(foam, rocks);
	// Foam: white patches that move with the ripples. Little foam shows
	// only on the ripple crests; foam 1 covers nearly all.
	// Even full foam keeps holes from the noise: the foam of a cascade
	// filled whole quads, so a red river read as red and white blocks
	// (seed 7 river #49, playtest 2026-12-20).
	if (all_foam > 0.01) {
		// The same noise, turned and larger: from a height the foam showed the
		// tile of the ripples as rows of dashes.
		vec2 wide = mat2(vec2(0.31, 0.17), vec2(-0.17, 0.31)) * world_pos.xz / ripple_scale_m - vec2(TIME * 0.011);
		float broad = textureGrad(ripples, wide, dFdx(wide), dFdy(wide)).z;
		pattern = mix(pattern, broad, 0.55);
	}
	float froth = clamp((pattern - 0.5) * 4.0 + all_foam * 1.5 - 0.6, 0.0, 1.0) * foam_strength * step(0.01, all_foam);
	froth = max(froth, smoothstep(0.6, 0.72, pattern) * clamp((speed - 1.0) / 2.0, 0.0, 1.0) * streak_strength);
	// The wash at the shore: a band of foam that laps in and out, as wide
	// across the ground as `shore_wash_m` (from the distance to the shore
	// in the mesh).
	float across_m = shore_dist + (pattern - 0.5) * 1.2;
	float lap = shore_wash_m * (0.55 + 0.45 * sin(TIME * wash_speed + slick * 6.283 + pattern * 2.0));
	// Lines of foam run in toward the shore inside the band.
	float lines = 0.5 + 0.5 * sin(across_m * 4.0 - TIME * 1.4 + pattern * 4.0);
	// Only lakes and ponds get the wash: along a river it drew two
	// straight white lines (2026-12-20). A river's banks foam where the
	// water is fast (`rock_foam`).
	float wash = shore_wash_m > 0.0 && shore_dist < 900.0
		? (1.0 - smoothstep(lap * 0.35, lap, across_m)) * step(0.0, edge)
			* mix(1.0, lines, 0.55) * smoothstep(0.28, 0.52, pattern)
			* (1.0 - smoothstep(0.8, 1.6, edge))
		: 0.0;
	wash *= smoothstep(0.02, 0.12, depth);
	// Dark water (tar) has a dim wash.
	wash *= shore_wash_strength * clamp(dot(look.rgb, vec3(0.3, 0.6, 0.1)) * 6.0 + 0.25, 0.0, 1.0);
	froth = max(froth, wash);
	// The lip: a thin, steady light line at the edge of the water, so the
	// shore shows even where the water has the colour of the ground
	// (muddy lakes, playtest 2026-12-20). Lakes measure it across the
	// ground, rivers by the depth.
	float lip_at = shore_dist < 900.0 ? shore_dist : edge * 4.0;
	float lip = lip_strength * (1.0 - smoothstep(lip_m * 0.3, lip_m, lip_at + (pattern - 0.5) * 0.3))
		* smoothstep(0.0, 0.03, depth) * (1.0 - smoothstep(0.6, 1.6, speed));
	froth = max(froth, lip);
	// The colour: lighter where it is shallow, darker where it is deep.
	float murk = smoothstep(0.0, depth_tint_m + 2.0 * clarity, d);
	vec3 water_colour = look.rgb * mix(shallow_lift, deep_dark, murk);
	vec3 base = mix(water_colour, foam_colour, froth);
	NORMAL = normalize((VIEW_MATRIX * vec4(world_normal, 0.0)).xyz);
	float facing = clamp(dot(NORMAL, VIEW), 0.0, 1.0);
	float fresnel = pow(1.0 - facing, 5.0);
	// The noise moves the edge only inward: where the mesh ends (a river
	// vertex on dry ground has depth 0), the water is always gone, so the
	// straight edge of the mesh never shows.
	float at_mesh_edge = smoothstep(0.0, 0.08, depth);
	float shore = shore_fade_m > 0.0 ? smoothstep(0.0, shore_fade_m, edge) * at_mesh_edge : step(0.0, depth);
	// A lake or a pond also fades out across the ground near its edge,
	// where it meets a river (the water is deep there, so the depth fade
	// does not hide the straight edge of the mesh).
	if (shore_dist < 900.0) {
		shore *= smoothstep(-0.2, edge_fade_m, shore_dist + (pattern - 0.5) * 1.0);
	}
#ifdef FAKE_GLINT
	// Unshaded water has no lights: a Lambert term of the sun and the
	// flat ambient light replace them. There are no shadows.
	// The shaded water also reflects the flat ambient light, more at a
	// flat view.
	float reflectance = min(0.04 + 0.96 * pow(1.0 - facing, 5.0), reflect_max) * (1.0 - froth);
	// The light in the water comes from below the surface, so the ripples
	// change it only a little (full ripple normals gave dark blotches on
	// bright water, 2026-12-20). The ripples show in the reflection.
	vec3 body_normal = normalize(mix(vec3(0.0, 1.0, 0.0), world_normal, 0.25));
	ALBEDO = base * (ambient_light + sun_light * max(dot(body_normal, sun_dir), 0.0)) * (0.75 * (1.0 - reflectance));
#else
	ALBEDO = base;
#endif
#ifndef OPAQUE_WATER
	// The blended water reaches full opacity where the opaque quads start
	// (`opaque_clarities`), so there is no seam between the two.
	// It takes a part of what is still clear: a sum was full too soon, a hard
	// line along one depth (S-212).
	float solid = opaque_from_m > 0.0 ? smoothstep(0.3, 1.0, d / (opaque_from_m * clarity)) : 0.0;
	// Clear water still tints the ground under it with its colour.
	// It starts in thin water too: a tint that only grew at 1 m showed
	// strong colours (rust) as patches over a shallow bed (playtest).
	// Very clear water shows the ground under it well.
	float tint = tint_alpha * mix(1.0, 0.5, smoothstep(3.0, 7.0, clarity)) * smoothstep(0.0, 0.35, d);
	// The wash and the lip stay where the shore fades the water out.
	float cover = clamp(max(max(opacity, froth), max(min_alpha, tint)) + fresnel * fresnel_alpha, 0.0, 1.0);
	ALPHA = max(mix(cover, 1.0, solid) * shore, max(wash, lip * 0.85));
#endif
#ifdef FAKE_GLINT
	// Unshaded water mirrors the sky below, with a cap (`reflect_max`).
	EMISSION = vec3(0.0);
#else
	// Calm patches mirror a little more of the sky.
	EMISSION = sky_colour * fresnel * sky_reflect * (1.15 - 0.3 * slick);
#endif
#ifdef FAKE_GLINT
	// Unshaded water has no light, so the sun glint is made here.
	vec3 to_eye = normalize(CAMERA_POSITION_WORLD - world_pos);
	vec3 mirror = reflect(-to_eye, world_normal);
	float lobe = max(2.0 / (roughness * roughness + 0.0001) - 2.0, 1.0);
	// The reflection of the smog sky: brighter toward the horizon, so the
	// ripples show as light and dark (the main sign of water at a flat
	// view). `sky_reflect` mixes the sky colour into the flat ambient.
	float up = clamp(mirror.y, 0.0, 1.0);
	vec3 sky = sky_colour * mix(1.2, 0.8, smoothstep(0.0, 0.6, up));
	// The ripples break the mirror into light and dark streaks: the shine
	// that tells water from mud at a glance (playtest 2026-12-20).
	float sheen = mix(0.7, 1.3, smoothstep(0.25, 0.75, pattern));
	// The mirrored sky is lit like the water (0.75), so a strong colour
	// such as rust is not washed to white at a flat view.
	EMISSION += mix(ambient_light, sky, sky_reflect) * 0.75 * reflectance * sheen;
	// A broad, soft sheen around the sun: the smog spreads its light.
	EMISSION += sun_light * specular * 0.12 * pow(max(dot(mirror, sun_dir), 0.0), 12.0) * (1.0 - froth);
	// The sharp glint fades out near the camera and is capped: the full
	// ripples there made white hot spots (playtest, 2026-12-20).
	float near_fade = smoothstep(4.0, 25.0, cam_dist);
	float sharp = min(pow(max(dot(mirror, sun_dir), 0.0), min(lobe, 200.0)), glint_cap);
	EMISSION += sun_light * specular * glint * near_fade * sharp;
#endif
	if (glow > 0.01) {
		// Bioluminescent water: it lights itself, a little more where the
		// water moves and breaks. The fog still covers it far away.
		float pulse = 0.85 + 0.15 * sin(TIME * 1.3 + world_pos.x * 0.21 + world_pos.z * 0.17);
		EMISSION += look.rgb * glow_strength * (0.6 + 0.8 * pattern + froth) * pulse * glow;
	}
#ifdef FAKE_GLINT
	// Unshaded water shows only its ALBEDO: Godot drops EMISSION there.
	// So the reflection, the glint and the glow above never showed on the
	// default (unshaded) water, and the lakes had no shine (playtest
	// 2026-12-20). They go into the colour here.
	ALBEDO += EMISSION;
	EMISSION = vec3(0.0);
#endif
	ROUGHNESS = roughness;
	SPECULAR = specular;
	METALLIC = 0.0;
}
