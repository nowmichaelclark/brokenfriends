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

// How much of the bear shows: it goes when the camera is very near.
instance uniform float shown : hint_range(0.0, 1.0) = 1.0;

varying float metal;

void vertex() {
	float loop = COLOR.g * 8.0;
	float there = clamp(loops - loop, 0.0, 1.0);
	metal = COLOR.b;
	VERTEX += swing * COLOR.r;
	if (metal < 0.5) {
		VERTEX -= NORMAL * radius * (1.0 - there);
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
	float wave = sin(TAU * (UV.x * 3.0 + UV.y * twist));
	float groove = smoothstep(-1.0, 0.2, wave);
	vec3 rope = rope_colour * mix(0.45, 1.08, groove);
	ALBEDO = mix(rope, spike_colour, metal);
	ROUGHNESS = mix(0.95, 0.42, metal);
	METALLIC = 0.7 * metal;
	SPECULAR = mix(0.2, 0.5, metal);
}
