shader_type spatial;
// The rope and its spike (rope_look.rs, worn_rope.rs).
// UV: around the rope (0 to 1), and along it in metres.
// COLOR: r how much the place swings, g the number of the loop / 8,
// b 1 for metal.
render_mode cull_back;

uniform vec3 rope_colour : source_color = vec3(0.62, 0.47, 0.27);
uniform vec3 spike_colour : source_color = vec3(0.42, 0.40, 0.40);
// How far the slack part of a worn loop swings now, in metres.
uniform vec3 swing = vec3(0.0);
// How many loops the bear wears. A part of a loop is a thinner rope.
uniform float loops = 8.0;
// Half the thickness of the rope.
uniform float radius = 0.0055;
// Turns of the strands in one metre.
uniform float twist = 34.0;
// The rope is never thinner than this part of its distance to the camera.
// 0: it has only its true thickness.
uniform float least_width = 0.0;
uniform vec3 bear_at = vec3(0.0);
// The colour of a rope that is far away, light against brown ground and rock.
uniform vec3 far_colour : source_color = vec3(0.98, 0.86, 0.60);

// How much of the bear shows: it goes when the camera is very near.
instance uniform float shown : hint_range(0.0, 1.0) = 1.0;

varying float metal;
varying float wider;

void vertex() {
	float loop = COLOR.g * 8.0;
	float there = clamp(loops - loop, 0.0, 1.0);
	metal = COLOR.b;
	VERTEX += swing * COLOR.r;
	if (metal < 0.5) {
		VERTEX -= NORMAL * radius * (1.0 - there);
	}
	wider = 1.0;
	if (least_width > 0.0 && metal < 0.5) {
		vec3 place = (MODEL_MATRIX * vec4(VERTEX, 1.0)).xyz;
		float far = distance(place, MAIN_CAM_INV_VIEW_MATRIX[3].xyz);
		wider = clamp(0.5 * least_width * far / radius, 1.0, 12.0);
		VERTEX += NORMAL * radius * (wider - 1.0);
		// A rope that lies on rock comes a little to the camera, thus the
		// rock does not hide it. Not at the bear, which holds it.
		vec3 to_camera = (MAIN_CAM_INV_VIEW_MATRIX[3].xyz - place) / max(far, 0.01);
		float free = smoothstep(0.3, 1.2, distance(place, bear_at));
		VERTEX += to_camera * min(0.04 * far, 0.3) * free;
	}
	if (there <= 0.0) {
		VERTEX = vec3(0.0);
	}
}

void fragment() {
	if (shown < 1.0 && !IN_SHADOW_PASS
			&& fract(52.98 * fract(dot(FRAGCOORD.xy, vec2(0.0671, 0.0058)))) > shown) {
		discard;
	}
	// Three strands that turn around each other.
	// A wider rope has longer strands, thus they show at each distance.
	float step_up = log2(max(wider, 1.0));
	float fine = twist * exp2(-floor(step_up));
	float around = TAU * UV.x * 3.0;
	float wave = mix(sin(around + TAU * UV.y * fine),
			sin(around + TAU * UV.y * fine * 0.5), smoothstep(0.3, 0.7, fract(step_up)));
	// Strands that are smaller than a pixel would show as dots.
	wave = mix(wave, 0.0, clamp(3.0 * fwidth(UV.y * fine) - 0.6, 0.0, 1.0));
	float groove = smoothstep(-1.0, 0.2, wave);
	float distant = clamp((wider - 1.0) * 0.7, 0.0, 1.0);
	vec3 rope = mix(rope_colour, far_colour, distant) * mix(0.45, 1.08, groove);
	// A dark edge, which shows the rope against snow and sky.
	float facing = abs(dot(normalize(NORMAL), normalize(VIEW)));
	rope *= mix(1.0, mix(0.22, 1.0, smoothstep(0.35, 0.62, facing)), distant);
	ALBEDO = mix(rope, spike_colour, metal);
	// A little light of its own, for dark caves.
	EMISSION = rope * 0.32 * distant * (1.0 - metal);
	ROUGHNESS = mix(0.95, 0.42, metal);
	METALLIC = 0.7 * metal;
	SPECULAR = mix(0.2, 0.5, metal);
}
