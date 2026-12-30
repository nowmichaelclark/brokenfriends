// The view under water (S-170): one quad over the whole picture, only while
// the camera is in water (`under_water.rs`).
//
// The quad reads the depth of the scene and draws, from far to near:
// - the light that plays on the bed (caustics), near the surface;
// - the surface from below: a bright round window over the eye (light comes
//   in only within 49 degrees of straight up, "Snell's window") and a dark
//   mirror of the water around it, both broken by the ripples;
// - the water itself: the colour of the body, thicker with the distance.
// A pixel whose ray starts above the surface stays clear, so a camera that
// goes through the surface shows a water line and not a flash.
//
// The water meshes have no under side (`cull_back`), so nothing doubles.
shader_type spatial;
render_mode unshaded, fog_disabled, shadows_disabled, depth_test_disabled, depth_draw_never, cull_disabled, blend_mix;

uniform sampler2D scene_depth : hint_depth_texture, repeat_disable, filter_nearest;
uniform sampler2D ripples : filter_linear_mipmap, repeat_enable;
// The height of the surface at the camera, in metres.
uniform float level = 0.0;
// The colour of the water in its light, linear.
uniform vec3 water_colour = vec3(0.05, 0.2, 0.2);
// The light over the water, linear (the sky, or the dim cave).
uniform vec3 sky_light = vec3(0.8, 0.7, 0.55);
// The water hides 63% of a thing that is this far away, in metres.
uniform float see_m = 6.0;
// The first metres are clear, so the bear stays easy to see.
uniform float clear_m = 1.2;
// How much the light plays on the bed (0 in a cave).
uniform float caustic_strength = 0.35;
// How much light the window lets in (0 to 1).
uniform float window_strength = 0.75;
uniform float near_m = 0.03;
// The direction to the sun, for the shafts of light.
uniform vec3 sun_dir = vec3(0.3, 0.8, 0.3);
uniform float shaft_strength = 0.16;

float ripple_at(vec2 p, float speed) {
	vec2 t = vec2(TIME * speed, -TIME * speed * 0.7);
	float a = textureLod(ripples, p * 0.23 + t, 0.0).z;
	float b = textureLod(ripples, p * 0.31 - t.yx + vec2(0.37, 0.61), 0.0).z;
	return 0.5 * (a + b);
}

void vertex() {
	POSITION = vec4(VERTEX.xy, 1.0, 1.0);
}

void fragment() {
	float raw = texture(scene_depth, SCREEN_UV).r;
	vec4 at = INV_PROJECTION_MATRIX * vec4(SCREEN_UV * 2.0 - 1.0, raw, 1.0);
	vec3 view = at.xyz / at.w;
	float far_away = length(view);
	vec3 dir_view = view / max(far_away, 1e-4);
	vec3 dir = normalize((INV_VIEW_MATRIX * vec4(dir_view, 0.0)).xyz);
	vec3 eye = CAMERA_POSITION_WORLD;
	// Where the ray starts: on the near plane.
	vec3 start = eye + dir * (near_m / max(-dir_view.z, 0.2));
	// The line laps only up from the surface: a lower line would leave a
	// strip of the under side of the water with no colour.
	float lap = 0.004 + 0.026 * smoothstep(0.3, 0.7, ripple_at(start.xz * 3.0, 0.05));
	if (start.y > level + lap) {
		discard;
	}
	float to_surface = dir.y > 1e-3 ? (level - eye.y) / dir.y : 1e5;
	bool sees_surface = to_surface < far_away;
	float way = min(to_surface, far_away);

	vec3 colour = vec3(0.0);
	float cover = 0.0;
	if (sees_surface) {
		vec2 p = eye.xz + dir.xz * to_surface;
		float calm = 1.0 - smoothstep(4.0, 30.0, to_surface);
		float wave = ripple_at(p, 0.035) - 0.5;
		// The ripples bend the edge of the window.
		float up = dir.y + wave * 0.55 * calm;
		float window = smoothstep(0.56, 0.74, up);
		float glitter = smoothstep(0.10, 0.22, wave) * calm;
		vec3 mirror = water_colour * (0.75 + 1.1 * wave * calm + 0.5 * glitter);
		vec3 light = mix(water_colour * 1.6, sky_light, window_strength);
		light += sky_light * 0.35 * glitter;
		colour = mix(mirror, light, window);
		cover = mix(0.96, 0.80, window);
	} else {
		vec3 p = eye + dir * far_away;
		float deep = max(level - p.y, 0.0);
		// Two layers of ripples cross: soft bright lines where both are in
		// the middle of their height. Slow ripples bend the lines into a
		// small net, and wide patches of it are brighter than others.
		vec2 bend = textureLod(ripples, p.xz * 0.31 + TIME * 0.013, 0.0).xy - 0.5;
		vec2 q = p.xz * 0.95 + bend * 0.22;
		float a = textureLod(ripples, q + TIME * 0.034, 0.0).z;
		float b = textureLod(ripples, q.yx * 0.83 - TIME * 0.029 + 0.4, 0.0).z;
		float line = 1.0 - clamp(abs(a - b) * 6.5, 0.0, 1.0);
		float patchy = textureLod(ripples, p.xz * 0.11 - TIME * 0.009, 0.0).z;
		line *= 0.35 + 1.1 * smoothstep(0.35, 0.65, patchy);
		colour = sky_light;
		cover = line * line * caustic_strength * exp(-deep * 0.22)
			* smoothstep(0.0, 0.3, deep) * (1.0 - smoothstep(5.0, 14.0, far_away));
	}
	// The water between the eye and the thing.
	float fog = 1.0 - exp(-max(way - clear_m, 0.0) / max(see_m, 0.1));
	fog = max(fog, 0.10);
	vec3 body = water_colour * mix(0.55, 1.5, smoothstep(-0.7, 0.8, dir.y));
	// Shafts of light: the ripples of the surface, looked up along the sun
	// from two places on the way of the eye.
	float shafts = 0.0;
	for (int i = 0; i < 2; i++) {
		float s = i == 0 ? 2.2 : 4.8;
		vec3 q = eye + dir * s;
		float deep = level - q.y;
		if (s < way && deep > 0.0) {
			vec2 top = q.xz + sun_dir.xz * (deep / max(sun_dir.y, 0.3));
			float v = textureLod(ripples, top * 0.13 + vec2(TIME * 0.008, 0.0), 0.0).z;
			shafts += smoothstep(0.42, 0.80, v) * exp(-deep * 0.16)
				* smoothstep(0.0, 1.2, deep) * smoothstep(s, s * 1.6, way);
		}
	}
	body += (sky_light * 0.35 + water_colour * 2.5) * shafts * shaft_strength;
	float alpha = 1.0 - (1.0 - cover) * (1.0 - fog);
	ALBEDO = (colour * cover * (1.0 - fog) + body * fog) / max(alpha, 1e-3);
	ALPHA = alpha;
}
