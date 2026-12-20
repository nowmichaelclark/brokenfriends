// A soft shaft of light under a sinkhole or a drop hole (the second cave
// pass). It adds light: strong in the middle of the cone, nothing at its
// edges, and it fades on the way down. UV.y is 0 at the hole.
shader_type spatial;
render_mode blend_add, unshaded, cull_disabled, depth_draw_never, fog_disabled, shadows_disabled;

uniform vec3 colour : source_color = vec3(1.0, 0.86, 0.62);
uniform float strength = 0.18;

void fragment() {
	float facing = abs(dot(normalize(NORMAL), normalize(VIEW)));
	float soft = pow(facing, 5.0);
	float v = clamp(UV.y, 0.0, 1.0);
	float fade = (1.0 - 0.8 * v) * smoothstep(0.0, 0.08, v);
	// Near the camera (inside the cone) the shaft fades out, so it does
	// not cover the view of a bear that stands in the light.
	float near = smoothstep(15.0, 45.0, length(VERTEX));
	ALBEDO = colour * strength * soft * fade * near;
}
