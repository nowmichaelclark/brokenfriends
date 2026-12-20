// The waterfalls of Broken Friends (S-165, plan/demo-2.md, "Waterfalls").
//
// Rust (waterfall_mesh.rs) makes two surfaces and bakes the data into
// the vertices (see the comment of that file). One shader code makes two
// materials:
//
//   CURTAIN  The sheet of falling water. Opaque with an alpha scissor
//            (no blending). The sheet itself has no holes: the streaks
//            are light and dark bands of foam that scroll down. Only an
//            edge in the open air (cover 0) and the start on the river
//            get an uneven edge; the terrain cuts the sheet at the banks.
//            A thick fall is a heavy, slow sheet of ropes. A glowing fall lights
//            itself. A back layer (UV2.y + 5000) lies just behind the
//            front: it is darker, slower and solid, and it shows in the
//            narrow gaps between the front streaks, so the water has
//            depth. Light and dark bands across the sheet read as
//            rounded columns of water.
//   EFFECTS  The foam on the pool, the splash and the mist. Blended.
//            Splash and mist are cards that face the camera and move in
//            the vertex shader, so there are no particle nodes. Far
//            cards shrink to nothing, and a mist card near the camera
//            fades out, so the mist never fills the screen.
//
// Cost: each pixel reads one or two noise values. No screen texture, no
// depth texture, no lights (a flat light colour), no shadows.
shader_type spatial;
/*DEFINES*/
#ifdef CURTAIN
render_mode unshaded, cull_disabled, depth_draw_opaque;
#else
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never, skip_vertex_transform;
#endif

uniform sampler2D noise : filter_linear_mipmap, repeat_enable;
// The light on the water: the ambient light and a part of the sun.
uniform vec3 light = vec3(0.8);
// The shape shade of a curtain: a light from above, so a roll over the
// lip is bright and the belly of a bowed sheet is darker (the shader is
// unshaded; 2026-12-20: the bow did not show from far).
uniform float shape_up = 0.3;
uniform float shape_down = 0.55;
uniform vec3 foam_colour : source_color = vec3(0.92, 0.9, 0.85);
uniform float foam_strength = 0.85;
// Mist cards fade out beyond this camera distance, in metres.
uniform float mist_far_m = 250.0;
uniform float mist_alpha = 0.3;
// Splash cards fade out beyond this camera distance, in metres.
uniform float splash_far_m = 160.0;
// 1.0 shows the effect, 0.0 hides it (the cuts of the GPU budget).
uniform float mist_on = 1.0;
uniform float splash_on = 1.0;
// How wide a streak is, in metres, and how long.
uniform vec2 streak_m = vec2(1.6, 7.0);
// The white water at the foot of a fall: the last metres of the sheet.
uniform float foot_foam_m = 4.0;
// A glowing fall: how much brighter than the light it is.
uniform float glow_gain = 1.6;
// The width of the curtains of a wide fall (the gaps between them), in metres.
uniform float break_m = 18.0;
// The width of one rounded column of water across the sheet, in metres.
uniform float column_m = 1.3;
// How dark the back layer is, as a part of the front.
uniform float back_shade = 0.62;

#ifdef CURTAIN
varying vec3 tint;
varying float mask;
varying vec2 st;
varying float speed;
varying float thick;
varying float glow;
varying float fall_len;
varying float back;
varying float wide;

void vertex() {
	tint = COLOR.rgb;
	mask = COLOR.a;
	st = UV;
	float flags = floor(UV2.x / 100.0);
	glow = mod(flags, 2.0);
	wide = flags >= 1.5 ? 1.0 : 0.0;
	speed = UV2.x - flags * 100.0;
	back = UV2.y >= 4000.0 ? 1.0 : 0.0;
	float rest = UV2.y - back * 5000.0;
	thick = rest >= 500.0 ? 1.0 : 0.0;
	fall_len = rest - thick * 1000.0;
}

void fragment() {
	float scroll = TIME * speed * (1.0 - 0.35 * back);
	// The streaks and columns wander across the sheet (2026-12-20: on a
	// wide fall, ruler-straight stripes read as a corrugated roof).
	float warp = texture(noise, vec2(st.x * 0.04 + 0.33, st.y * 0.015 + 0.27)).r;
	float xw = st.x + (warp - 0.5) * (2.0 + 6.0 * wide);
	float n1 = texture(noise, vec2(xw / streak_m.x, (st.y - scroll) / streak_m.y)).r;
	float n2 = texture(noise, vec2(xw / (streak_m.x * 0.55) + 0.37, (st.y - scroll * 1.35) / (streak_m.y * 0.6))).r;
	float n = n1 * 0.6 + n2 * 0.4;
	// A slow, coarse noise for the uneven edge: no thin spikes.
	float e = texture(noise, vec2(st.x * 0.11 + 0.71, st.y * 0.09 - TIME * 0.05)).r;
	// The cover is 1 on the sheet and 0 at an open edge. On the sheet
	// the noise never takes it below the scissor, so it has no holes.
	float cover = mask * 1.2 + (e - 0.5) * 0.6 - 0.1;
	// The front layer has narrow gaps between its streaks; the back
	// layer behind them is solid.
	cover -= (1.0 - back) * smoothstep(0.24, 0.12, n) * 0.9;
	float rope = 1.0;
	if (wide > 0.5) {
		// A wide fall breaks into several curtains: slow, seeded gaps
		// across the sheet where the rock shows, from a little under the
		// lip to above the foot (2026-12-20: one flat panel looked like a
		// dam gate). The gaps wander slowly down the fall.
		float g = texture(noise, vec2(st.x / break_m + 0.19, st.y * 0.006 + 0.61)).r;
		float g2 = texture(noise, vec2(st.x / (break_m * 0.45) + 0.53, st.y * 0.02 - TIME * 0.01)).r;
		float gap = smoothstep(0.7, 0.76, g) * smoothstep(0.35, 0.6, g2);
		float span = smoothstep(1.0, 4.0, st.y) * (1.0 - smoothstep(fall_len - 6.0, fall_len - 1.0, st.y));
		cover -= gap * span * 1.6;
		// Torn, uneven top edge on the lip.
		cover -= (1.0 - smoothstep(-0.5, 1.5, st.y)) * smoothstep(0.45, 0.75, e) * 0.8;
	}
	if (thick > 0.5) {
		// A heavy, slow sheet of thick ropes that run together. Only a
		// few narrow splits show between them (2026-12-20: two strips
		// with a wide gap did not read as one muddy fall).
		rope = texture(noise, vec2(st.x * 0.22 + 0.13, st.y * 0.01 + 0.5)).r;
		cover = mask * 1.2 + (e - 0.5) * 0.4 - 0.1 - (1.0 - smoothstep(0.18, 0.3, rope)) * 0.9 * (1.0 - back);
	}
	ALPHA = cover;
	ALPHA_SCISSOR_THRESHOLD = 0.5;
	// Bands of foam that scroll down, and white water at the lip and the
	// foot, where the water breaks.
	float froth = smoothstep(0.45, 0.8, n);
	float lip = 1.0 - smoothstep(0.0, 2.0, st.y);
	float foot = smoothstep(fall_len - foot_foam_m, fall_len + 1.0, st.y);
	// Clumps of white water across a wide sheet, slower than the streaks.
	float clump = texture(noise, vec2(xw / 22.0 + 0.61, (st.y - scroll * 0.5) / 30.0)).r;
	float white = clamp(froth * 0.55 + 0.08 + lip * 0.35 + foot * 0.5
		+ wide * (smoothstep(0.45, 0.75, clump) * 0.35 + foot * 0.35), 0.0, 1.0);
	white *= 1.0 - 0.7 * back;
	vec3 water = tint * 1.5 + vec3(0.08);
	vec3 col = mix(water, foam_colour, white);
	// Rounded columns of water: light in the middle of each column, darker
	// between them. The noise moves the columns a little, so they wander.
	float wander = texture(noise, vec2(st.y * 0.03 - TIME * 0.02, st.x * 0.02 + 0.21)).r * 2.0;
	float cm = column_m * (1.0 + 1.5 * wide);
	float columns = 0.5 + 0.5 * cos(6.2832 * (xw / cm + wander));
	col *= mix(0.8 + 0.08 * wide, 1.08, columns);
	col *= mix(1.0, back_shade, back);
	// The shape shade: brighter where the sheet faces up, darker where it
	// faces down (Godot turns the normal toward the eye on a back face).
	float ny = (INV_VIEW_MATRIX * vec4(NORMAL, 0.0)).y;
	col *= 1.0 + (ny > 0.0 ? shape_up : shape_down) * ny;
	// Glassy, smooth water just before the brink of a wide fall: darker,
	// with no froth, so the bright roll over the lip stands out.
	float glass = wide * smoothstep(-6.0, -1.5, st.y) * (1.0 - smoothstep(-0.3, 0.6, st.y));
	col = mix(col, water * 0.8, glass * 0.7);
	// The ropes of a thick fall: darker in the folds between them.
	if (thick > 0.5) {
		col *= mix(0.75, 1.05, smoothstep(0.2, 0.7, rope));
	}
	if (glow > 0.5) {
		// Bioluminescent water: the colour of the water lights the
		// foam, and the sheet is brighter than the light around it.
		// It keeps its streaks and columns (2026-12-20: a flat glow read
		// as lit ice).
		col = mix(tint * 1.7 + vec3(0.04), mix(foam_colour, tint * 2.5, 0.5), white);
		col *= mix(0.7, 1.12, columns) * mix(1.0, back_shade, back);
		ALBEDO = col * max(light, vec3(1.0)) * glow_gain;
	} else {
		ALBEDO = col * light;
	}
}
#else
varying vec2 corner;
varying float kind;
varying float seed;
varying vec3 tint;
varying float fade;
varying float glow_fx;

void vertex() {
	vec3 centre = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	corner = UV;
	glow_fx = UV2.x >= 5.0 ? 1.0 : 0.0;
	kind = UV2.x - glow_fx * 10.0;
	seed = UV2.y;
	tint = COLOR.rgb;
	float size = COLOR.a;
	float dist = distance(centre, CAMERA_POSITION_WORLD);
	vec3 world = centre;
	float s = size;
	fade = 1.0;
	if (kind > 2.5) {
		// Splash: a drop that jumps from the pool and falls back.
		float rate = 0.8 + 0.6 * fract(seed * 13.7);
		float ph = fract(TIME * rate + seed * 7.0);
		float a = seed * 62.83;
		float up = 3.0 + 6.0 * fract(seed * 5.3);
		float out_s = 0.8 + 2.2 * fract(seed * 9.1);
		float t = ph * 1.2;
		world += vec3(cos(a) * out_s * t, up * t - 4.9 * t * t, sin(a) * out_s * t);
		fade = (1.0 - ph) * splash_on * smoothstep(splash_far_m, splash_far_m * 0.6, dist);
		s = size * (1.0 - 0.5 * ph);
	} else if (kind > 1.5) {
		// Mist: a soft card that rises and spreads.
		float ph = fract(TIME * 0.08 + seed);
		world += vec3(sin(seed * 40.0 + TIME * 0.3) * size * 0.25, ph * size * 0.7, cos(seed * 40.0 + TIME * 0.3) * size * 0.25);
		fade = sin(ph * 3.14159) * mist_alpha * mist_on
			* smoothstep(mist_far_m, mist_far_m * 0.6, dist)
			* smoothstep(size * 0.4, size * 1.4, dist);
		s = size * (0.8 + 0.5 * ph);
	}
	vec3 view = (VIEW_MATRIX * vec4(world, 1.0)).xyz;
	if (kind > 1.5) {
		view.xy += corner * (fade > 0.002 ? s : 0.0);
	}
	VERTEX = view;
}

void fragment() {
	float r = length(corner);
	float alpha = 0.0;
	vec3 col = foam_colour * light;
	if (kind < 1.5) {
		// Foam on the pool: dense near the fall, thin and broken far.
		vec2 p = corner * 3.0;
		float n = texture(noise, p + vec2(TIME * 0.03, -TIME * 0.05) + seed).r;
		float n2 = texture(noise, p * 1.9 - vec2(TIME * 0.04, TIME * 0.02)).r;
		float body = clamp((n * 0.6 + n2 * 0.4) * 1.9 - 0.25 - r * 0.9, 0.0, 1.0);
		alpha = body * (1.0 - smoothstep(0.6, 1.0, r)) * foam_strength;
	} else if (kind < 2.5) {
		float soft = 1.0 - smoothstep(0.0, 1.0, r);
		float n = texture(noise, corner * 0.8 + seed * 5.0).r;
		alpha = soft * soft * (0.5 + 0.8 * n) * fade;
		col = mix(foam_colour, tint, 0.4) * light;
	} else {
		alpha = (1.0 - smoothstep(0.0, 1.0, r)) * 0.8 * fade;
	}
	if (glow_fx > 0.5) {
		// A glowing fall: its foam, splash and mist glow too.
		col = mix(foam_colour, tint, 0.6) * max(light, vec3(1.0)) * glow_gain;
	}
	if (alpha < 0.01) {
		discard;
	}
	ALBEDO = col;
	ALPHA = clamp(alpha, 0.0, 1.0);
}
#endif
