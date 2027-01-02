// The waterfalls of Broken Friends (S-165; made new 2026-12-21).
//
// Rust (bf-worldgen, waterfall_mesh.rs) lets the water of each fall run
// and bakes the result into the vertices (see the comment of that file).
// One shader code makes two materials:
//
//   SHEET    The water from the river above the lip to the foam on the
//            pool. The pattern lives in (metres across, travel time), and
//            it moves with time only. So each clump of water starts at the
//            lip, gets longer as it gets faster, and piles up as foam at
//            the foot. Where the jet breaks up, the noise opens
//            it into strands and then into drops.
//   EFFECTS  The splash and the mist: cards that face the camera and
//            move in the vertex shader. Far cards shrink to nothing, and a
//            card near the camera fades out.
//
// The light is the same formula as the unshaded river (water.gdshader), so
// the river and the fall have one colour where they meet.
//
// Cost: 5 noise reads for each pixel of the sheet, 1 for a card. No
// screen texture, no depth texture, no shadows. All of it is blended.
shader_type spatial;
/*DEFINES*/
#ifdef SHEET
render_mode unshaded, cull_disabled, blend_mix, depth_draw_always;
#else
render_mode unshaded, cull_disabled, blend_mix, depth_draw_never, skip_vertex_transform;
#endif

uniform sampler2D noise : filter_linear_mipmap, repeat_enable;
// The light, as in water.gdshader.
uniform vec3 sun_dir = vec3(0.0, 1.0, 0.0);
uniform vec3 sun_light = vec3(1.0);
uniform vec3 ambient_light = vec3(0.5);
uniform vec3 foam_colour : source_color = vec3(0.92, 0.9, 0.85);
uniform float foam_strength = 0.9;
// How wide a strand is, in metres, and how many patterns pass a place each
// second.
uniform float strand_m = 2.6;
uniform float strand_rate = 0.42;
// How much light comes through the sheet from behind.
uniform float through_light = 0.45;
// The sheet comes toward the camera by this part of its distance (at most
// 3 m), so the coarse far ground does not cut it.
uniform float far_lift = 0.008;
// A glowing fall: how much brighter than the light it is.
uniform float glow_gain = 1.25;
uniform float mist_far_m = 250.0;
uniform float mist_alpha = 0.7;
// How far a mist card rises, in parts of its size, and the size of the
// pattern of the mist, in metres.
uniform float mist_rise = 0.35;
uniform float mist_cloud_m = 9.0;
uniform float splash_far_m = 160.0;
// 1.0 shows the effect, 0.0 hides it (the cuts of the GPU budget).
uniform float mist_on = 1.0;
uniform float splash_on = 1.0;

#ifdef SHEET
varying vec3 tint;
varying float edge;
varying vec4 state;
varying vec3 nrm;
varying float along;
varying float speed;

void vertex() {
	tint = COLOR.rgb;
	edge = COLOR.a;
	state = CUSTOM0;
	nrm = NORMAL;
	along = UV2.y;
	speed = UV2.x;
	vec3 to_eye = CAMERA_POSITION_WORLD - (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	float d = length(to_eye);
	VERTEX += to_eye / max(d, 0.01) * min(d * far_lift, 3.0);
}

void fragment() {
	float white = state.x;
	float broken = state.y;
	float lying = state.z;
	float glow = mod(state.w + 0.5, 2.0) >= 1.0 ? 1.0 : 0.0;
	float thick = state.w >= 1.5 ? 1.0 : 0.0;
	// The pattern of the falling water: across the sheet and in time.
	float rate = strand_rate * mix(1.0, 0.25, thick);
	float t = (UV.y - TIME) * rate;
	vec4 big = texture(noise, vec2(UV.x / (strand_m * 3.7) + 0.31, t * 0.43), -1.0);
	float x = UV.x + (big.g - 0.5) * 0.9;
	// The far sheet keeps its strands: with the even mix of the small maps it
	// was a plain white strip.
	vec4 a = texture(noise, vec2(x / strand_m, t), -1.5);
	vec4 b = texture(noise, vec2(x / (strand_m * 0.43) + 0.37, t * 1.63 + 0.2));
	// The pattern of the foam on the pool: it drifts down the river.
	vec4 pool = texture(noise, vec2(UV.x + big.r * 0.7, along - TIME * 0.55) / 2.7);
	float soft = a.r * 0.5 + b.g * 0.3 + big.r * 0.2;
	float threads = max(a.b, b.b * 0.8);
	// Clumps: the water comes in surges, so white and clear water lie side
	// by side, and the sheet has light and dark parts at all distances.
	float clump = smoothstep(0.34, 0.66, big.r * 0.75 + a.r * 0.25);
	white *= mix(0.42 + 0.56 * clump, 1.0, lying);
	// White water: first thin threads, then clumps, then nearly all.
	float fall_white = smoothstep(0.66 - 0.62 * white, 1.02 - 0.62 * white, soft + threads * (0.10 + 0.22 * white));
	float n_pool = pool.r * 0.65 + pool.b * 0.35;
	float pool_white = smoothstep(0.78 - 0.8 * white, 1.12 - 0.8 * white, n_pool + 0.12);
	float froth = mix(fall_white, pool_white, lying);
	// The sheet opens into strands, then into drops.
	float open = broken * 0.75;
	float full = smoothstep(open - 0.16, open + 0.10, soft * 0.75 + a.a * 0.25 + 0.04 + threads * 0.12);
	full = mix(1.0, full, smoothstep(0.0, 0.12, broken));
	// Water that slides down a wall is slow, but it is a veil too.
	float fray = max(smoothstep(3.0, 13.0, speed), 0.75 * smoothstep(0.35, 0.9, state.x)) * (1.0 - lying) * (1.0 - thick);
	// Falling water is a veil: the rock shows between its strands, and more so
	// near the sides.
	// The strands are long and about half a metre wide, so a fall of 3 m has some
	// too: with the broad pattern alone it was a strip of white paper.
	vec4 fine = texture(noise, vec2(x / (strand_m * 0.45) + 0.13, t * 0.3), -2.0);
	float strand = smoothstep(0.34, 0.62, fine.r * 0.6 + soft * 0.4);
	float veil = 1.0 - 0.85 * fray * (1.0 - strand) * (1.0 - 0.35 * edge);
	float body = mix(mix(0.88, 0.99, thick), 0.98, froth) * full * veil * (1.0 - lying);
	float alpha = max(body, froth * foam_strength * mix(full * veil, 1.0, lying));
	// The sides are uneven, never a cut line.
	float side = edge - 0.55 * (1.0 - edge) * (0.3 + soft);
	// Fast water frays: its sides come loose in tongues.
	side -= fray * (1.0 - 0.6 * edge) * 0.9 * smoothstep(0.42, 0.66, big.b * 0.6 + a.g * 0.4);
	alpha *= smoothstep(0.05, 0.5, side);
	if (alpha < 0.04) {
		discard;
	}
	// The colour: the river's, lighter where the water is thin.
	vec3 water = tint * mix(1.15, 1.45, smoothstep(2.0, 9.0, speed)) + vec3(0.015);
	water *= 0.82 + 0.36 * soft;
	float relief = smoothstep(0.28, 0.7, soft);
	vec3 foam = foam_colour * mix(0.36 + 0.42 * relief + 0.30 * clump, 0.80 + 0.24 * n_pool, lying);
	// Thick water makes no white foam: only lighter folds.
	water *= 1.0 + thick * (0.7 * relief - 0.25);
	foam = mix(foam, tint * (1.1 + 0.9 * relief) + vec3(0.05), 0.72 * thick);
	foam *= mix(1.0, 0.55 + 0.5 * strand, fray);
	vec3 col = mix(water, foam, froth);
	// The light. White water spreads it, so it is soft on foam.
	vec3 n = normalize(nrm);
	float face = dot(n, sun_dir);
	// White water passes light on, so it is bright on its dark side too.
	float direct = mix(0.35 * (0.5 + 0.5 * face) + 0.65 * max(face, 0.0), 0.66 + 0.34 * face, froth);
	float back = max(-face, 0.0) * through_light * (1.0 - 0.5 * froth);
	float sky = 0.72 + 0.28 * n.y;
	vec3 light = ambient_light * sky + sun_light * (direct + back);
	if (glow > 0.5) {
		col = mix(tint * 1.2, mix(foam_colour * 0.9, tint * 1.8, 0.62) * (0.72 + 0.28 * relief), froth);
		light = max(light, vec3(1.0)) * glow_gain;
	}
	ALBEDO = col * light * 0.75;
	ALPHA = clamp(alpha, 0.0, 1.0);
}
#else
varying vec2 corner;
varying float kind;
varying float seed;
varying vec3 tint;
varying float fade;
varying float glow_fx;
varying float phase;
// Where the cloud of mist has this part of its pattern, in metres.
varying vec2 cloud_at;
// How far a dust devil turned, in metres.
varying float spin;

void vertex() {
	vec3 centre = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
	corner = sign(UV);
	glow_fx = UV2.x >= 5.0 ? 1.0 : 0.0;
	kind = UV2.x - glow_fx * 10.0;
	seed = UV2.y;
	tint = COLOR.rgb;
	float size = abs(UV.x);
	float dist = distance(centre, CAMERA_POSITION_WORLD);
	vec3 world = centre;
	vec2 s = vec2(size);
	spin = 0.0;
	if (kind > 3.5) {
		// A column: a dust devil (from 4) or a geyser (from 4.5). `size` is its
		// height, and `up` the place of the card in it.
		bool geyser = kind > 4.475;
		float up = (kind - (geyser ? 4.5 : 4.0)) / 0.45;
		float turns = TIME / (geyser ? 47.0 : 53.0) + seed;
		float now = fract(turns);
		if (geyser) {
			// It blows for 9 s: up fast, and slowly down again.
			float blow = smoothstep(0.0, 0.03, now) * (1.0 - smoothstep(0.08, 0.19, now));
			float rise = fract(up + TIME * 0.55);
			world.y += size * blow * (1.0 - (1.0 - rise) * (1.0 - rise));
			world.xz += size * 0.05 * rise * vec2(sin(up * 71.0), cos(up * 53.0));
			fade = blow * smoothstep(0.0, 0.08, rise) * (1.0 - rise * rise) * 1.6;
			s = size * vec2(0.05 + 0.20 * rise, 0.14 + 0.06 * rise);
		} else {
			// It stands for half a minute, walks, and comes back at another place.
			float life = smoothstep(0.0, 0.08, now) * (1.0 - smoothstep(0.5, 0.62, now));
			float where = floor(turns) * 2.4 + seed * 40.0;
			vec2 walk = 11.0 * vec2(cos(where), sin(where)) + 12.0 * (now - 0.3) * vec2(sin(where * 1.7), cos(where * 1.7));
			float h = size * up;
			walk += 0.05 * h * vec2(sin(TIME * 0.9 - h * 0.22), cos(TIME * 0.7 - h * 0.19));
			walk += 0.35 * vec2(cos(TIME * 5.0 - h), sin(TIME * 5.0 - h));
			world.xz += walk;
			world.y += h;
			// A skirt of sand at the foot, a thin neck, and a wide top.
			float wide = up < 0.01 ? 0.13 : 0.04 + 0.12 * up * up;
			fade = life * (0.95 - 0.55 * up);
			s = size * vec2(wide, up < 0.01 ? 0.05 : 0.075);
			spin = TIME * 9.0 + h;
		}
		fade *= mist_on * smoothstep(mist_far_m, mist_far_m * 0.7, dist) * smoothstep(1.0, 5.0, dist);
	} else if (kind > 2.5) {
		// Splash: a burst of spray that jumps from the landing, spreads and
		// falls back.
		float rate = 1.0 + 0.7 * fract(seed * 13.7);
		phase = fract(TIME * rate + seed * 7.0);
		float turn = seed * 62.83 + floor(TIME * rate + seed * 7.0) * 2.4;
		world += vec3(cos(turn), 0.0, sin(turn)) * size * (0.3 + 0.9 * phase);
		world.y += size * (2.6 * phase - 2.9 * phase * phase);
		fade = smoothstep(0.0, 0.12, phase) * (1.0 - phase) * splash_on
			* smoothstep(splash_far_m, splash_far_m * 0.6, dist)
			* smoothstep(size * 0.3, size * 1.2, dist);
		s = size * vec2(0.55 + 0.75 * phase, 0.75 + 0.45 * phase);
	} else {
		// Mist: a soft card that rises a little and spreads to the sides. It
		// stays low, so the cards of a fall lie over each other.
		phase = fract(TIME * 0.09 + seed);
		world += vec3(sin(seed * 40.0 + TIME * 0.3) * size * 0.25, phase * size * mist_rise, cos(seed * 40.0 + TIME * 0.3) * size * 0.25);
		// The cloud of a high fall shows over the whole valley.
		float far_m = max(mist_far_m, size * size * 12.0);
		fade = sin(phase * 3.14159) * mist_alpha * mist_on
			* smoothstep(far_m, far_m * 0.6, dist)
			* smoothstep(size * 1.0, size * 3.0, dist);
		s = size * vec2(1.3 + 0.7 * phase, 0.75 + 0.45 * phase);
	}
	vec3 view = (VIEW_MATRIX * vec4(world, 1.0)).xyz;
	view.xy += corner * (fade > 0.002 ? s : vec2(0.0));
	// A little toward the camera, so the ground does not cut the card.
	view *= 1.0 - min(min(size, 6.0) * 0.3, dist * 0.3) / max(dist, 0.1);
	VERTEX = view;
	// The pattern belongs to the place and not to the card. So two cards that
	// lie over each other show one cloud.
	vec3 at = (INV_VIEW_MATRIX * vec4(view, 1.0)).xyz;
	cloud_at = vec2(at.x * 0.8 + at.z * 0.6 + spin, at.y - TIME * (kind > 4.475 ? 5.0 : 0.7));
}

void fragment() {
	float alpha;
	if (kind > 2.5 && kind < 3.5) {
		vec4 n = texture(noise, corner * 0.42 + vec2(seed * 5.0, seed * 3.0 + phase * 0.15));
		// The noise bends the outline: a card is never a round dot.
		float r = length(corner) + (n.g - 0.5) * 1.1;
		float round_off = (1.0 - smoothstep(0.15, 0.85, r)) * (1.0 - smoothstep(0.7, 1.0, length(corner)));
		// The burst breaks into drops as it spreads.
		float cut = 0.35 + 0.35 * phase;
		alpha = smoothstep(cut, cut + 0.22, n.r * 0.55 + n.a * 0.45 + round_off * 0.25) * round_off * 0.9 * fade;
	} else if (kind > 3.5) {
		// A column: small puffs, and thick in the middle.
		vec4 n = texture(noise, cloud_at * 0.22);
		float body = max(1.0 - dot(corner, corner), 0.0);
		alpha = clamp(body * 1.7 - (kind > 4.475 ? 1.5 : 0.9) * (1.0 - n.r * 0.5 - n.g * 0.5), 0.0, 1.0) * fade;
	} else {
		// Two sizes of puffs. Thin at the outline: the noise eats it first.
		vec4 big = texture(noise, cloud_at / mist_cloud_m * 0.45);
		vec4 small = texture(noise, cloud_at / mist_cloud_m + big.rg * 0.25);
		float body = max(1.0 - dot(corner, corner), 0.0);
		float puff = big.g * 0.45 + small.r * 0.55;
		float thin = 1.0 - 0.6 * smoothstep(-0.4, 0.9, corner.y);
		alpha = body * body * smoothstep(0.5 - 0.5 * body, 1.3 - 0.5 * body, puff) * 1.15 * thin * fade;
	}
	if (alpha < 0.01) {
		discard;
	}
	vec3 light = ambient_light + sun_light * (0.5 + 0.3 * sun_dir.y);
	bool drops = kind > 2.5 && kind < 3.5;
	vec3 col = mix(foam_colour, tint, drops ? 0.15 : 0.2) * light * (drops ? 0.75 : 0.95);
	if (kind > 3.5 && kind < 4.475) {
		col = tint * light;
	}
	if (glow_fx > 0.5) {
		col = mix(foam_colour, tint, 0.6) * max(light, vec3(1.0)) * glow_gain * 0.75;
	}
	ALBEDO = col;
	ALPHA = clamp(alpha, 0.0, 1.0);
}
#endif
