// A soft shaft of light under a sinkhole or a drop hole (the second cave
// pass). It adds light: strong in the middle of the cone, nothing at its
// edges, and it fades on the way down. UV.y is 0 at the hole.
// Seen from inside (a bear that stands in the light under a hole), the
// cone would fill the view with haze, so then it is faint (the light pass).
shader_type spatial;
render_mode blend_add, unshaded, cull_disabled, depth_draw_never, fog_disabled, shadows_disabled;

uniform vec3 colour : source_color = vec3(1.0, 0.86, 0.62);
uniform float strength = 0.18;
// The strength that is left when the camera is in the cone.
uniform float inside_part = 0.12;
// The shaft fades out near the camera, between these distances (m),
// so it does not stand as a wide pale wall beside the bear.
uniform float near_fade_start_m = 30.0;
uniform float near_fade_end_m = 90.0;
// The half height of this cone, in metres (BfCaves gives it).
instance uniform float half_height = 50.0;

varying float outside;

void vertex() {
	vec3 cam = (inverse(MODEL_MATRIX) * vec4(CAMERA_POSITION_WORLD, 1.0)).xyz;
	// The radius of the cone at this vertex is about the radius at the
	// height of the camera (the cone is narrow for its height).
	float r = length(VERTEX.xz);
	float side = smoothstep(r * 0.7, r * 1.15, length(cam.xz));
	float over = 1.0 - step(abs(cam.y), half_height);
	outside = max(side, over);
}

void fragment() {
	float facing = abs(dot(normalize(NORMAL), normalize(VIEW)));
	float soft = pow(facing, 5.0);
	float v = clamp(UV.y, 0.0, 1.0);
	float fade = (1.0 - 0.8 * v) * smoothstep(0.0, 0.08, v);
	// Near the camera the shaft fades out too.
	float near = smoothstep(near_fade_start_m, near_fade_end_m, length(VERTEX));
	ALBEDO = colour * strength * soft * fade * near * mix(inside_part, 1.0, outside);
}
