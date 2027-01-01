//! The visible teddy bear: meshes from `bear_shape`, the fur material,
//! the wet value of each part, and the pose of the parts (`anim`).

use crate::anim::limb::{near_turn, turn_on};
use crate::anim::{AnimInput, AnimParams, BearAnim, Ground, Pose, Rig, LIMBS};
use crate::anim_swim::SwimAnimParams;
use crate::bear_looks::{self, FurLayers};
use crate::bear_shape::{self, PartId, Recipe, Seam, Skin};
use crate::lost_limb::PartLook;
use crate::ragdoll::RagdollPart;
use crate::rope_pose::{input_on_rope, RopeMove, RopePose};
use crate::tumble::{self, BodyDef};
use crate::verlet::{Thread, ThreadParams, LIMB_JOINT};
use godot::classes::base_material_3d::{Flags, ShadingMode};
use godot::classes::image::Format;
use godot::classes::mesh::{ArrayType, PrimitiveType};
use godot::classes::{
    ArrayMesh, DirectionalLight3D, INode3D, Image, ImageTexture, ImmediateMesh, Material, Mesh,
    MeshInstance3D, Node3D, Shader, ShaderMaterial, StandardMaterial3D,
};
use godot::prelude::*;

/// How fast the elbows turn down when the bear takes a wall: whole ways in a second.
const ELBOW_RATE: f32 = 7.0;
/// A sole goes this far into the ground at most, in metres.
const SOLE_PRESS_M: f32 = 0.025;
/// The middle of the bear over its feet, in meters.
const MIDDLE_M: f32 = 0.2;

/// The fur shader. The vertex colour tells the look of each place:
/// red is fur, green is the pale felt, blue is the dark thread, alpha
/// is the gloss. Object space triplanar mapping keeps the fur texture
/// on the part while the part moves.
const FUR_SHADER: &str = r#"
shader_type spatial;

// The sky visibility at the bear (S-166): 1 in the open, less in a cave.
global uniform float bf_cave_sky;
// The light of a cave with no sky (AO).
uniform float cave_dark : hint_range(0.0, 1.0) = 0.35;

uniform vec3 fur_colour : source_color = vec3(0.6, 0.285, 0.065);
uniform vec3 pale_colour : source_color = vec3(0.74, 0.66, 0.52);
uniform vec3 dark_colour : source_color = vec3(0.022, 0.018, 0.016);
uniform vec3 worn_colour : source_color = vec3(0.65, 0.385, 0.137);
uniform sampler2D fur_texture : hint_default_white, filter_linear_mipmap, repeat_enable;
uniform float tiles_per_metre = 26.0;
uniform float fibre_contrast = 0.75;
uniform float worn = 0.25;
// The edge of the fur, where the fibres point away from the camera: paler
// (more than 0) or darker (less than 0).
uniform float sheen = -0.45;
// A little light of its own where the sun does not come, so the bear shows
// on dark ground. In the sun it has none: there it is darker than the pale
// ground and the sky.
uniform float own_light = 0.3;
uniform float own_back = 0.3;
uniform float own_shape = 0.75;
uniform float underside = 0.65;
uniform float light_wrap = 0.2;
uniform float wet_dark = 0.6;
uniform vec3 own_colour = vec3(1.0, 0.78, 0.54);
// How deep the light sees the fibres, in metres.
uniform float relief_m = 0.0006;
// The seam down the middle of the belly and the back: how dark it is.
uniform float seam_line = 0.0;
// The seams that the bear tore: the hole on the body, the end of the limb,
// and the stitches after it is sewn on again. 0 costs nothing.
uniform int wounds = 0;
// The middle of the hole and its radius. A limb has the radius 0: there, all
// behind the ring is open.
uniform vec4 wound_at[4];
uniform vec4 wound_out[4];
// x: how far the seam is open (1 is a hole). y: 1 with the big stitches.
uniform vec2 wound_state[4];
uniform vec3 cotton_colour : source_color = vec3(0.93, 0.89, 0.80);
uniform vec3 stitch_colour : source_color = vec3(0.20, 0.09, 0.06);
// The shadow looks this far toward the sun, in metres. The cells of the
// shadow map are large for a small bear, so its own shadow is only dark
// marks where two parts meet. The folds of the mesh give the soft shade.
uniform vec3 sun_dir = vec3(0.0, 1.0, 0.0);
uniform float shadow_out_m = 0.3;
uniform float fuzz = 0.0015;
uniform float wet : hint_range(0.0, 1.0) = 0.0;
// A soft place of the part (the hump) that the animation moves.
uniform vec3 wobble_centre = vec3(0.0);
uniform float wobble_radius = 0.0;
uniform vec3 wobble_offset = vec3(0.0);
// How much of the bear shows: the follow camera fades a bear that is too
// close to it. A lost limb has its own value.
instance uniform float shown : hint_range(0.0, 1.0) = 1.0;

// A limb that bends: the angle between its two ends (0 is a stiff limb),
// its length, the direction at rest and the side of the knee.
uniform float bend_angle = 0.0;
uniform float bend_length = 1.0;
uniform vec3 bend_along = vec3(0.0, -1.0, 0.0);
uniform vec3 bend_side = vec3(0.0, 0.0, 1.0);
// 1 keeps the end of the limb straight (a foot at an ankle).
uniform float bend_ankle = 0.0;
// The turn of a foot around its end (a quaternion), so that the sole lies
// on the ground, and the place of that end.
uniform vec4 end_turn = vec4(0.0, 0.0, 0.0, 1.0);
uniform vec3 end_at = vec3(0.0);

#ifdef LONG_FUR
// Layers of the mesh, one over the other. UV2.x is the place of a layer,
// 0 the cloth and 1 the ends. UV2.y is how long the fur is there.
uniform float pile_m = 0.006;
uniform float strands_per_metre = 900.0;
uniform float pile_droop = 0.8;
varying float layer;
varying float hair_long;
#endif

varying vec3 obj_pos;
varying vec3 obj_normal;
// From fragment() to light().
varying float own;
varying float shine;

float hash(vec3 p) {
    return fract(sin(dot(p, vec3(12.9898, 78.233, 37.719))) * 43758.5453);
}

vec3 turned(vec4 q, vec3 v) {
    return v + 2.0 * cross(q.xyz, cross(q.xyz, v) + q.w * v);
}

void vertex() {
    obj_pos = VERTEX;
    obj_normal = NORMAL;
    // A little noise on the fur makes the outline fuzzy. Wet fur is flat.
    float fur = COLOR.r * (1.0 - wet);
    VERTEX += NORMAL * fuzz * fur * hash(floor(VERTEX * 400.0));
    if (wobble_radius > 0.0) {
        float near = 1.0 - smoothstep(0.0, wobble_radius, distance(obj_pos, wobble_centre));
        VERTEX += wobble_offset * near;
    }
#ifdef LONG_FUR
    layer = UV2.x;
    hair_long = UV2.y * fur;
    if (layer > 0.0) {
        // The fur stands off the cloth and hangs a little.
        float l = pile_m * layer * hair_long;
        VERTEX += NORMAL * l + vec3(0.0, -pile_droop, 0.0) * l * layer;
    }
#endif
    float along_limb = dot(VERTEX, bend_along) / bend_length;
    if (bend_angle != 0.0) {
        // The limb is an arc. Its two ends stay on the line `bend_along`.
        float t = dot(VERTEX, bend_along) / bend_length;
        float inside = clamp(t, 0.0, 0.86);
        float k = bend_angle / 0.86;
        float r = bend_length / k;
        float h = k * (inside - 0.43);
        float x = r * (sin(h) + sin(bend_angle * 0.5));
        float y = r * (cos(h) - cos(bend_angle * 0.5));
        vec3 third = cross(bend_along, bend_side);
        h *= 1.0 - bend_ankle * smoothstep(0.55, 0.86, t);
        vec3 dir = bend_along * cos(h) - bend_side * sin(h);
        vec3 out_dir = bend_side * cos(h) + bend_along * sin(h);
        float side = dot(VERTEX, bend_side);
        float rest = (t - inside) * bend_length;
        VERTEX = bend_along * x + bend_side * y + dir * rest
            + out_dir * side + third * dot(VERTEX, third);
        NORMAL = dir * dot(NORMAL, bend_along) + out_dir * dot(NORMAL, bend_side)
            + third * dot(NORMAL, third);
    }
    if (end_turn.w < 0.9999) {
        float e = smoothstep(0.62, 0.92, along_limb);
        vec4 q = normalize(mix(vec4(0.0, 0.0, 0.0, 1.0), end_turn, e));
        VERTEX = end_at + turned(q, VERTEX - end_at);
        NORMAL = turned(q, NORMAL);
    }
}

#ifdef LONG_FUR
vec3 hash3(vec3 p) {
    return vec3(hash(p), hash(p + 17.3), hash(p + 41.9));
}

// The strand at a place: x is its height (0 to 1), y its own brightness.
vec2 strand(vec3 p) {
    // Turned, so the rows of the grid do not show.
    p = mat3(vec3(0.36, 0.48, -0.80), vec3(-0.80, 0.60, 0.0), vec3(0.48, 0.64, 0.60)) * p;
    vec3 cell = floor(p);
    vec3 f = fract(p) - 0.5;
    vec3 h = hash3(cell);
    float d = length(f - (h - 0.5) * 0.4) / 0.62;
    float tall = 0.35 + 0.65 * h.x;
    return vec2(tall * (1.0 - d * d), h.y);
}
#endif

vec4 triplanar(vec3 p, vec3 w) {
    return texture(fur_texture, p.zy) * w.x
        + texture(fur_texture, p.xz) * w.y
        + texture(fur_texture, p.xy) * w.z;
}

// An ordered dither of 4 x 4 pixels, 0 to 1.
float dither(vec2 pixel) {
    int y = int(pixel.y) & 3;
    int a = (int(pixel.x) & 3) ^ y;
    int v = ((a & 1) << 3) | ((y & 1) << 2) | (a & 2) | ((y & 2) >> 1);
    return (float(v) + 0.5) / 16.0;
}

// How much a thin line covers a pixel. `d` is the distance to its middle.
float line(float d, float half_width, float pixel) {
    return 1.0 - smoothstep(half_width - pixel, half_width + pixel, abs(d));
}

// One seam. Gives the cotton (x), the stitches (y) and the dark cloth (z).
vec3 wound(vec3 p, vec4 at, vec3 out_dir, vec2 state) {
    vec3 rel = p - at.xyz;
    float along = dot(rel, out_dir);
    float m = at.w > 0.0 ? length(rel) - at.w : along;
    float pixel = max(fwidth(m), 0.0003);
    if (abs(m) > 0.02 + pixel && m > 0.0) {
        return vec3(0.0);
    }
    vec3 u = normalize(cross(out_dir, abs(out_dir.y) < 0.8 ? vec3(0.0, 1.0, 0.0) : vec3(1.0, 0.0, 0.0)));
    float a = atan(dot(rel, u), dot(rel, cross(out_dir, u))) / 6.2832 + 0.5;
    float r = max(length(rel - out_dir * along), 0.01);
    float rag = 0.0035 * sin(a * 31.4) + 0.0020 * sin(a * 69.1 + 1.0);
    if (state.y > 0.5) {
        // Big crossed stitches, sewn by a bear.
        float t = (fract(a * 7.0) - 0.5) * 6.2832 * r / 7.0;
        float reach = 1.0 - smoothstep(0.0095, 0.0105 + pixel, abs(m));
        float cross_a = line((t - m * 0.8) * 0.78, 0.0015, pixel);
        float cross_b = line((t + m * 0.8) * 0.78, 0.0015, pixel);
        return vec3(0.0, max(cross_a, cross_b) * reach, line(m, 0.0010, pixel) * 0.6);
    }
    float t = (fract(a * 11.0) - 0.5) * 6.2832 * r / 11.0;
    if (state.x >= 1.0) {
        // Open: cotton, a dark edge, and the ends of the old thread.
        float e = m - rag;
        float ends = line(t + e * 0.4 * sin(a * 40.0), 0.0010, pixel)
            * step(0.0, e) * (1.0 - smoothstep(0.007, 0.010, e));
        return vec3(1.0 - smoothstep(-pixel, pixel, e), ends,
            1.0 - smoothstep(0.0, 0.0045, abs(e)));
    }
    // It strains: a gap that the thread still holds.
    float gap = state.x * 0.0085 * (0.65 + 0.35 * sin(a * 18.8 + 2.0));
    float hold = line(t, 0.0011, pixel) * (1.0 - smoothstep(gap + 0.003, gap + 0.0045, abs(m)));
    return vec3(1.0 - smoothstep(gap - pixel, gap + pixel, abs(m)), hold,
        (1.0 - smoothstep(0.0, 0.004, abs(abs(m) - gap))) * 0.8);
}

void fragment() {
#ifdef LONG_FUR
    // The layers of long fur make no shadow: it would sparkle on the fur.
    if (IN_SHADOW_PASS && layer > 0.0) {
        discard;
    }
#endif
    // The shadow stays, so the player sees where the bear is.
    if (shown < 1.0 && !IN_SHADOW_PASS && dither(FRAGCOORD.xy) > shown) {
        discard;
    }
    float fur = COLOR.r;
#ifdef LONG_FUR
    vec2 hair = vec2(0.0);
    float far_fur = 0.0;
    if (fur > 0.5) {
        // Far away a hair is thinner than a pixel and sparkles. So the hairs
        // get coarser with the distance (about 2 pixels), and the light and
        // dark between them goes.
        float pixels = length(fwidth(obj_pos)) * strands_per_metre;
        float coarse = exp2(max(0.0, ceil(log2(max(pixels, 0.01) * 1.6))));
        far_fur = smoothstep(0.5, 1.6, pixels);
        hair = strand(obj_pos * strands_per_metre / coarse);
        // Tufts: mohair lies in locks, not hair by hair.
        float lock = strand(obj_pos * strands_per_metre / coarse * 0.21 + 3.0).x;
        float height = max(hair.x, 0.0) * (0.62 + 0.55 * max(lock, 0.0));
        // Far away the fur that faces the camera is one closed surface. Only
        // the outline stays rough.
        height = mix(height, 1.0, far_fur * smoothstep(0.30, 0.60, dot(NORMAL, VIEW)));
        if (layer > 0.0 && (hair_long < 0.06 || height < layer * 0.92)) {
            discard;
        }
    }
#endif
    vec3 w = pow(abs(normalize(obj_normal)), vec3(4.0));
    w /= (w.x + w.y + w.z);
    vec4 t = triplanar(obj_pos * tiles_per_metre, w);
    // The worn places come from a larger, second sample, so they do
    // not repeat as often as the fibres.
    float worn_mask = triplanar(obj_pos * tiles_per_metre * 0.23 + 0.37, w).b;
    vec3 base = mix(fur_colour, pale_colour, COLOR.g);
    base = mix(base, dark_colour, COLOR.b);

    // Wet fur clumps in locks: the tufts show more than the fibres.
    float contrast = fibre_contrast * (1.0 - 0.3 * wet);
    float fibres = mix(1.0, (0.5 + 0.9 * t.r) * (0.8 + 0.4 * t.g) * (0.7 + 0.3 * t.a), contrast);
    vec3 colour = base * mix(1.0, fibres, fur);
    // Worn places show the paler backing cloth.
    colour = mix(colour, worn_colour * (0.85 + 0.3 * t.r), worn_mask * worn * fur);
    // The felt has a faint texture too.
    colour *= mix(1.0, 0.9 + 0.2 * t.g, COLOR.g * (1.0 - fur));
#ifdef LONG_FUR
    // Dark between the roots, light at the ends.
    float shade = mix(0.50, 1.22, layer) * (0.85 + 0.3 * hair.y);
    colour *= mix(1.0, mix(shade, 0.93 + 0.10 * layer, far_fur), fur);
#endif
    // Wet cloth is darker.
    colour *= mix(1.0, wet_dark, wet);

    if (wounds > 0) {
        vec3 torn = vec3(0.0);
        for (int i = 0; i < wounds; i++) {
            torn = max(torn, wound(obj_pos, wound_at[i], wound_out[i].xyz, wound_state[i]));
        }
        colour *= 1.0 - 0.6 * torn.z;
        colour = mix(colour, cotton_colour * (0.80 + 0.35 * t.g), torn.x);
        colour = mix(colour, stitch_colour, torn.y);
        fur *= 1.0 - torn.x;
    }

    // The edges are softly darker in the sun, so the bear is round and shows
    // on pale ground. No line of light: it would show where two parts meet.
    vec3 normal = normalize(NORMAL);
    float edge = 1.0 - clamp(dot(normal, VIEW), 0.0, 1.0);
    // Far from the camera the edge is a few pixels wide, so it takes a
    // larger part of the shape there.
    float far_edge = smoothstep(1.0, 4.0, -VERTEX.z);
    vec3 up = (VIEW_MATRIX * vec4(0.0, 1.0, 0.0, 0.0)).xyz;
    float below = 0.5 - 0.5 * dot(normal, up);
    float at_edge = 1.0 + sheen * mix(edge * edge, smoothstep(0.15, 0.75, edge), far_edge) * fur * (1.0 - wet);
    at_edge *= 1.0 - underside * below * below;
    colour *= at_edge;

    float height = mix(t.r, 2.0 * t.g + 0.8 * t.r, wet) * relief_m * fur;
    if (seam_line > 0.0) {
        // The cloth goes down into the seam. Far away the line goes.
        float side = abs(obj_pos.x);
        float wide = 0.0012;
        float seam = (1.0 - smoothstep(0.0, wide, side)) * clamp(wide / max(fwidth(obj_pos.x), 1e-5), 0.0, 1.0);
        colour *= 1.0 - seam_line * seam;
        height -= 0.0012 * seam_line * (1.0 - smoothstep(0.0, 3.0 * wide, side));
    }
    // The light sees the fibres: their slope makes the cloth lighter or
    // darker. NORMAL stays smooth, because the shadow uses it too, and a
    // rough one gives grain at the edge of each shadow.
    vec3 to_sun = (VIEW_MATRIX * vec4(sun_dir, 0.0)).xyz;
    vec3 dx = dFdx(VERTEX);
    vec3 dy = dFdy(VERTEX);
    vec3 rx = cross(dy, normal);
    vec3 ry = cross(normal, dx);
    float det = dot(dx, rx);
    vec3 slope = sign(det) * (dFdx(height) * rx + dFdy(height) * ry);
    vec3 rough = normalize(abs(det) * normal - slope);
    colour *= clamp(1.0 + 0.9 * (dot(rough, to_sun) - dot(normal, to_sun)), 0.6, 1.4);
    LIGHT_VERTEX = VERTEX + normal * 0.008 + to_sun * shadow_out_m;

    ALBEDO = colour;
    // From above, so the shape of the bear still shows.
    own = own_light * (1.0 - own_shape * below) * (1.0 - 0.3 * wet) / at_edge;
    AO = mix(cave_dark, 1.0, clamp(bf_cave_sky, 0.0, 1.0));
    AO_LIGHT_AFFECT = 1.0;
    ROUGHNESS = mix(mix(0.95, 0.2, COLOR.a), 0.62 - 0.4 * COLOR.a, wet);
    SPECULAR = mix(mix(0.12, 0.7, COLOR.a), 0.3 + 0.4 * COLOR.a, wet);
    shine = 0.16 * SPECULAR * SPECULAR;
}

void light() {
    // The soft light of a cloth: it goes a little around the edge.
    float across = (dot(NORMAL, LIGHT) + light_wrap) / ((1.0 + light_wrap) * (1.0 + light_wrap));
    DIFFUSE_LIGHT += max(across, 0.0) * ATTENUATION * LIGHT_COLOR / PI;
    if (LIGHT_IS_DIRECTIONAL) {
        // Also a part of it on the side away from the sun: the ground that
        // the camera sees there is dark too.
        float lit = clamp(across * (1.0 + light_wrap), 0.0, 1.0);
        DIFFUSE_LIGHT += own_colour * own * mix(1.0, own_back * (1.0 - lit), ATTENUATION);
    }
    // The shine of the buttons and of wet fur (GGX).
    float a = ROUGHNESS * ROUGHNESS;
    float half_way = clamp(dot(NORMAL, normalize(LIGHT + VIEW)), 0.0, 1.0);
    float d = half_way * half_way * (a * a - 1.0) + 1.0;
    float facing = clamp(dot(NORMAL, LIGHT), 0.0, 1.0);
    SPECULAR_LIGHT += shine * a * a / (4.0 * PI * d * d) * facing * ATTENUATION * LIGHT_COLOR
        * SPECULAR_AMOUNT;
}
"#;

/// The size of the fur texture in pixels.
const FUR_TEXTURE_SIZE: usize = 128;

/// The visible teddy bear. Rust makes each part from SDF shapes when
/// the node is ready. No model file is used.
///
/// Each part is a `MeshInstance3D` with the name of the part. Its
/// origin is the joint, so a turn of the node turns the part around
/// the joint. The head and the ears are children of the body.
#[derive(GodotClass)]
#[class(base = Node3D, init)]
pub struct BfBearModel {
    /// The colour of the mohair fur. It is a much deeper honey than you see:
    /// the tone curve and the grading of the picture bleach it, most of all
    /// in the sun of a bright world. With 0.36 and 0.19 the bear was cream.
    #[export]
    #[init(val = Color::from_rgb(0.6, 0.285, 0.065))]
    fur_colour: Color,

    /// The colour of the felt pads on the paws and the feet.
    #[export]
    #[init(val = Color::from_rgb(0.74, 0.66, 0.52))]
    pad_colour: Color,

    /// The colour of the thread of the nose and the mouth.
    #[export]
    #[init(val = Color::from_rgb(0.022, 0.018, 0.016))]
    thread_colour: Color,

    /// The colour of the backing cloth where the fur is worn away.
    #[export]
    #[init(val = Color::from_rgb(0.65, 0.385, 0.137))]
    worn_colour: Color,

    /// How much of the fur is worn away (0 to 1).
    #[export]
    #[init(val = 0.25)]
    worn_amount: f32,

    /// The thread that sews a limb on again.
    #[export]
    #[init(val = Color::from_rgb(0.20, 0.09, 0.06))]
    stitch_colour: Color,

    /// The contrast between light and dark fibres (0 to 1).
    #[export]
    #[init(val = 0.75)]
    fibre_contrast: f32,

    /// How many times the fur texture repeats in one metre.
    #[export]
    #[init(val = 26.0)]
    fur_tiles_per_metre: f32,

    /// How much paler (more than 0) or darker (less than 0) the fur is at
    /// the edges of the bear. Darker shows better on pale ground.
    #[export]
    #[init(val = -0.45)]
    sheen: f32,

    /// A little light of the bear itself where the sun does not come, so it
    /// shows on dark ground (0: none).
    #[export]
    #[init(val = 0.3)]
    own_light: f32,

    /// The colour of `own_light`: warm, so the fur stays honey in the shade.
    #[export]
    #[init(val = Color::from_rgb(1.0, 0.78, 0.54))]
    own_colour: Color,

    /// The part of `own_light` on the side of the bear away from the sun.
    #[export]
    #[init(val = 0.3)]
    own_back: f32,

    /// How much less `own_light` the bear has on its underside. 0 is the
    /// same light on all sides, and then the bear looks flat in the shade.
    #[export]
    #[init(val = 0.75)]
    own_shape: f32,

    /// How much darker the underside of the bear is in the sun.
    #[export]
    #[init(val = 0.65)]
    underside: f32,

    /// How far the sun goes around the bear. 0 gives a hard dark side, and 1
    /// lights nearly all of it, so the bear looks flat from far away.
    #[export]
    #[init(val = 0.2)]
    light_wrap: f32,

    /// The part of its brightness that wet fur keeps.
    #[export]
    #[init(val = 0.6)]
    wet_dark: f32,

    /// How deep the light sees the fibres, in metres (0: a flat cloth).
    #[export]
    #[init(val = 0.0006)]
    fibre_relief_m: f32,

    /// How dark the seam on the belly and the back is (0 to 1).
    #[export]
    #[init(val = 0.35)]
    seam_line: f32,

    /// Things nearer than this toward the sun make no shadow on the bear, in
    /// metres. So the bear makes none on itself: too small a value gives dark
    /// marks at the chin and the shoulders. A rock or a wall still does.
    #[export]
    #[init(val = 0.3)]
    shadow_out_m: f32,

    /// How far the fur moves the outline out, in metres. This makes it fuzzy.
    #[export]
    #[init(val = 0.0015)]
    fuzz_m: f32,

    /// The size of the mesh cells on the fur, in metres. Smaller is
    /// smoother and has more triangles. A change needs a restart.
    #[export]
    #[init(val = 0.0115)]
    mesh_cell_m: f32,

    /// The most that a limb bends, in degrees. A limb that becomes shorter
    /// bends at the knee or the elbow first, and shrinks for the rest. 0 is
    /// a stiff limb that only shrinks.
    #[export]
    #[init(val = 50.0)]
    limb_bend_deg: f32,

    /// The layers of long fur (0: off, up to 16). Each layer draws the bear
    /// one more time. A change needs a restart.
    #[export]
    #[init(val = 0)]
    long_fur_layers: i32,

    /// Turns the animation on. Without it, the parts keep their last pose.
    #[export]
    #[init(val = true)]
    animate: bool,

    /// The length of one full stride (two steps) of a slow bear, in metres.
    #[export]
    #[init(val = 0.13)]
    stride_base_m: f32,

    /// The stride gets this much longer for each m/s of speed, in metres.
    #[export]
    #[init(val = 0.165)]
    stride_per_speed: f32,

    /// How far the body moves while one foot stands, in metres. Less is more of a run.
    #[export]
    #[init(val = 0.11)]
    stance_length_m: f32,

    /// The height of a step in metres.
    #[export]
    #[init(val = 0.03)]
    step_height_m: f32,

    /// The time of a step of a bear that stands, in seconds.
    #[export]
    #[init(val = 0.14)]
    idle_step_time: f32,

    /// A bear that stands moves a foot that is this far from its hip, in metres.
    #[export]
    #[init(val = 0.025)]
    idle_step_distance_m: f32,

    /// The distance from the middle of the sole to the toes, in metres.
    #[export]
    #[init(val = 0.035)]
    foot_half_length_m: f32,

    /// How far the body moves up and down with the steps, in metres.
    #[export]
    #[init(val = 0.008)]
    bob_height_m: f32,

    /// How far the body rolls toward the foot that stands, in degrees.
    #[export]
    #[init(val = 4.0)]
    waddle_degrees: f32,

    /// How far the hips turn with the legs, in degrees.
    #[export]
    #[init(val = 3.0)]
    twist_degrees: f32,

    /// The forward lean for each m/s of speed, in degrees.
    #[export]
    #[init(val = 2.0)]
    speed_lean_degrees: f32,

    /// The tilt for each m/s² of acceleration, in degrees.
    #[export]
    #[init(val = 0.35)]
    accel_tilt_degrees: f32,

    /// The forward lean of a bear that stands, in degrees.
    #[export]
    #[init(val = 1.7)]
    idle_slump_degrees: f32,

    /// How far a bear that stands sways, in degrees.
    #[export]
    #[init(val = 0.7)]
    idle_sway_degrees: f32,

    /// The part of the slope that the body leans with (0 to 1).
    #[export]
    #[init(val = 0.4)]
    slope_lean: f32,

    /// The frequency of the body tilt spring in Hz. Higher is stiffer.
    #[export]
    #[init(val = 2.2)]
    tilt_frequency: f32,

    /// The damping of the body tilt spring. Below 1, the body swings.
    #[export]
    #[init(val = 0.45)]
    tilt_damping: f32,

    /// How much the body squashes for each m/s of landing speed.
    #[export]
    #[init(val = 0.9)]
    land_squash: f32,

    /// How much the body stretches at the start of a jump.
    #[export]
    #[init(val = 1.5)]
    jump_stretch: f32,

    /// The frequency of the squash spring in Hz.
    #[export]
    #[init(val = 3.5)]
    squash_frequency: f32,

    /// The damping of the squash spring. Below 1, the body bounces.
    #[export]
    #[init(val = 0.35)]
    squash_damping: f32,

    /// How deep a foot sinks into loose sand, in metres.
    #[export]
    #[init(val = 0.015)]
    sink_depth_m: f32,

    /// The part of the body movement that a foot with no grip slides (0 to 1).
    #[export]
    #[init(val = 0.6)]
    slip_amount: f32,

    /// With this ground grip or more, a foot does not slip (0 to 1).
    #[export]
    #[init(val = 0.7)]
    slip_firm_grip: f32,

    /// How far the arms swing at the walk speed, in degrees.
    #[export]
    #[init(val = 26.0)]
    arm_swing_degrees: f32,

    /// The frequency of the paw springs in Hz. Lower is floppier.
    #[export]
    #[init(val = 3.5)]
    arm_frequency: f32,

    /// The damping of the paw springs.
    #[export]
    #[init(val = 0.5)]
    arm_damping: f32,

    /// How far a paw stays behind for each m/s² of acceleration, in metres.
    #[export]
    #[init(val = 0.0015)]
    arm_inertia: f32,

    /// The part of the body tilt that the head removes, to stay level (0 to 1).
    #[export]
    #[init(val = 0.6)]
    head_level: f32,

    /// How far the head turns into a turn, in radians for each rad/s.
    #[export]
    #[init(val = 0.04)]
    head_turn: f32,

    /// The frequency of the head spring in Hz.
    #[export]
    #[init(val = 3.0)]
    head_frequency: f32,

    /// The damping of the head spring.
    #[export]
    #[init(val = 0.5)]
    head_damping: f32,

    /// How far an ear bends for each m/s² of acceleration, in degrees.
    #[export]
    #[init(val = 0.7)]
    ear_flop_degrees: f32,

    /// The frequency of the ear springs in Hz.
    #[export]
    #[init(val = 5.5)]
    ear_frequency: f32,

    /// The damping of the ear springs. Lower is more wobble.
    #[export]
    #[init(val = 0.25)]
    ear_damping: f32,

    /// How far the hump moves for each m/s² of acceleration, in millimetres.
    #[export]
    #[init(val = 0.4)]
    hump_wobble_mm: f32,

    /// The frequency of the hump spring in Hz.
    #[export]
    #[init(val = 4.5)]
    hump_frequency: f32,

    /// The damping of the hump spring.
    #[export]
    #[init(val = 0.3)]
    hump_damping: f32,

    /// How high the body goes in a hop on one leg, in metres.
    #[export]
    #[init(val = 0.035)]
    hop_height_m: f32,

    /// The part of a hop in which the foot stands (0.2 to 0.8).
    #[export]
    #[init(val = 0.45)]
    hop_duty: f32,

    /// How far the body leans over the leg in a hop, in degrees.
    #[export]
    #[init(val = 6.0)]
    hop_lean_degrees: f32,

    /// How far the arms go out for balance in a hop, in degrees.
    #[export]
    #[init(val = 34.0)]
    hop_arms_out_degrees: f32,

    /// How far a bear without legs tips forward onto its belly, in degrees.
    #[export]
    #[init(val = 77.0)]
    lie_angle_degrees: f32,

    /// The height of the hips above the ground when the bear lies, in metres.
    #[export]
    #[init(val = 0.065)]
    lie_height_m: f32,

    /// The part of the belly tilt that the head removes, to look ahead (0 to 1).
    #[export]
    #[init(val = 0.75)]
    lie_head: f32,

    /// In a crawl, a paw lands at this part of the arm length from the shoulder.
    #[export]
    #[init(val = 0.9)]
    crawl_reach: f32,

    /// How far the body rolls along its length in a crawl or a drag, in degrees.
    #[export]
    #[init(val = 9.0)]
    drag_roll_degrees: f32,

    /// How far the body turns from side to side in a wriggle, in degrees.
    #[export]
    #[init(val = 14.0)]
    wriggle_yaw_degrees: f32,

    /// How far the body rolls along its length in a wriggle, in degrees.
    #[export]
    #[init(val = 11.0)]
    wriggle_roll_degrees: f32,

    /// On a wall, a hand reaches up this part of the arm length (0 to 1).
    #[export]
    #[init(val = 0.42)]
    hand_reach: f32,

    /// On a wall, a hand or a foot steps when it is this far from its place, in metres.
    #[export]
    #[init(val = 0.055)]
    hold_step_m: f32,

    /// The time of a step of a hand on a wall, in seconds.
    #[export]
    #[init(val = 0.16)]
    hand_step_time: f32,

    /// The time of a step of a foot on a wall, in seconds.
    #[export]
    #[init(val = 0.14)]
    foot_step_time: f32,

    /// The distance between the rays of the fan that finds a hold, in metres.
    #[export]
    #[init(val = 0.035)]
    fan_spread_m: f32,

    /// How far a hand or a foot comes off the wall in a step, in metres.
    #[export]
    #[init(val = 0.03)]
    hold_lift_m: f32,

    /// The part of the hand movement that the body follows on a wall (0 to 1).
    #[export]
    #[init(val = 0.4)]
    hang_follow: f32,

    /// How far the body hangs below the hands, and more while a hand steps, in metres.
    #[export]
    #[init(val = 0.01)]
    hang_sag_m: f32,

    /// The roll of the body on a wall for each metre between the hand heights, in radians.
    #[export]
    #[init(val = 3.0)]
    hang_roll: f32,

    /// Strokes each second of a bear that treads water.
    #[export]
    #[init(val = 0.8)]
    swim_tread_rate: f32,

    /// Strokes each second of the dog paddle.
    #[export]
    #[init(val = 1.9)]
    swim_paddle_rate: f32,

    /// Strokes each second of the dog paddle with jog.
    #[export]
    #[init(val = 2.8)]
    swim_jog_rate: f32,

    /// Frog strokes each second under water.
    #[export]
    #[init(val = 1.05)]
    swim_frog_rate: f32,

    /// How far the body tips forward when it treads water, in degrees.
    #[export]
    #[init(val = 25.0)]
    swim_tread_pitch_degrees: f32,

    /// How far the body tips forward in the dog paddle, in degrees.
    #[export]
    #[init(val = 64.0)]
    swim_paddle_pitch_degrees: f32,

    /// How far an arm reaches ahead in the dog paddle, in degrees from straight down.
    #[export]
    #[init(val = 72.0)]
    swim_arm_reach_degrees: f32,

    /// How far an arm goes back in the dog paddle, in degrees from straight down.
    #[export]
    #[init(val = 35.0)]
    swim_arm_back_degrees: f32,

    /// How far a leg swings to each side of its middle in the dog paddle, in degrees.
    #[export]
    #[init(val = 32.0)]
    swim_leg_kick_degrees: f32,

    /// How far the body rolls with each arm stroke, in degrees.
    #[export]
    #[init(val = 7.0)]
    swim_roll_degrees: f32,

    /// The part of the body tilt that the head removes in the water, to look ahead (0 to 1).
    #[export]
    #[init(val = 0.85)]
    swim_head_level: f32,

    /// The body at the surface is this much higher than its collision shape, in metres, so that the eyes are out of the water.
    #[export]
    #[init(val = 0.035)]
    swim_surface_lift_m: f32,

    /// How far a torn limb droops toward the ground, in degrees (at a seam that is almost gone).
    #[export]
    #[init(val = 40.0)]
    droop_degrees: f32,

    /// The length of the thread of a dangling limb, in metres.
    #[export]
    #[init(val = 0.035)]
    thread_length_m: f32,

    /// The part of its speed that a dangling limb keeps in each step (0 to 1).
    #[export]
    #[init(val = 0.97)]
    thread_keep: f32,

    /// The time from the pose of the ragdoll back to the animation when the bear gets up, in seconds.
    #[export]
    #[init(val = 0.35)]
    get_up_time: f32,

    parts: Vec<(PartId, Gd<MeshInstance3D>, Gd<ShaderMaterial>)>,
    /// The bodies of the ragdoll, from the meshes (`tumble.rs`).
    bodies: Vec<BodyDef>,
    /// The look of each limb, in the order of `LIMBS`.
    limb_looks: [LimbLook; 4],
    /// The limbs that the bear sewed on again. Their stitches stay.
    sewn: [bool; 4],
    /// The stuffing that looks out: 4 places on the body, 4 ends of a limb.
    /// Rust makes one when a seam gives.
    tufts: [Option<Gd<MeshInstance3D>>; 8],
    tuft_look: Option<(Gd<Mesh>, Gd<Material>)>,
    /// The thread of each dangling limb.
    threads: [Option<Thread>; 4],
    /// The lines of the threads. Rust makes it when a limb dangles.
    thread_mesh: Option<Gd<ImmediateMesh>>,
    /// The move from the ragdoll back to the animation.
    blend: Option<Blend>,
    /// The fixed points that the animation needs.
    rig: Option<Rig>,
    anim: BearAnim,
    /// The materials of the limbs hold a bend.
    bent: bool,
    /// How much the elbows point down and out, as on a wall (0 to 1).
    elbows: f32,
    /// The sun, for `shadow_out_m`.
    sun: Option<Gd<DirectionalLight3D>>,
    /// The last hump offset that the body material got.
    hump: Vector3,
    /// The smoothed time of one animation step, in microseconds.
    anim_us: f32,
    seams: Vec<(PartId, Option<Seam>)>,
    skins: Vec<(PartId, Skin)>,
    /// The pose on the rope, over the pose of `anim`.
    rope: RopePose,
    rope_move: Option<RopeMove>,
    /// The pose of a throw and a yank, over both.
    throw: crate::throw_pose::ThrowPose,
    throw_view: Option<crate::rope_throw::ThrowView>,
    /// The pose of a bear that puts a limb back on, over all others.
    sew: crate::sew_pose::SewPose,
    sew_view: Option<crate::sew_pose::SewView>,
    sew_thread: Option<Gd<ImmediateMesh>>,
    /// The paws at the knot of the rope, over all others: if they work there, and
    /// the arms that the bear has.
    knot: crate::knot_pose::KnotPose,
    at_knot: (bool, [bool; 2]),
    /// The way that the spike in the paw points, in the world.
    spike_way: Option<Vector3>,
    /// The wet value of each part, in the order of `PartId::ALL`.
    wet: Vec<f32>,
    triangles: usize,
    refresh_left: f64,
    base: Base<Node3D>,
}

#[godot_api]
impl INode3D for BfBearModel {
    fn ready(&mut self) {
        self.build();
    }

    fn process(&mut self, delta: f64) {
        // Read the values again twice each second, so a change in the
        // Remote Inspector shows soon.
        self.refresh_left -= delta;
        if self.refresh_left <= 0.0 {
            self.refresh_left = 0.5;
            self.apply_look();
        }
    }
}

#[godot_api]
impl BfBearModel {
    /// Sets the wet value (0 dry, 1 wet) of one part, for example "LeftArm".
    #[func]
    pub fn set_part_wet(&mut self, part: GString, wet: f32) {
        let Some(id) = PartId::from_name(&part.to_string()) else {
            godot_warn!("BfBearModel: no part with the name {part}");
            return;
        };
        if let Some(i) = PartId::ALL.iter().position(|&p| p == id) {
            self.wet[i] = wet.clamp(0.0, 1.0);
        }
        self.apply_look();
    }

    /// Reads the exported values again now (a test that compares looks).
    #[func]
    pub fn refresh_look(&mut self) {
        self.apply_look();
    }

    /// Sets how much of the bear shows (0 to 1).
    pub fn set_shown(&mut self, shown: f32) {
        for (_, node, _) in &mut self.parts {
            node.set_instance_shader_parameter("shown", &shown.to_variant());
        }
        for tuft in self.tufts.iter_mut().flatten() {
            tuft.set_layer_mask(u32::from(shown > 0.5));
        }
        // The threads are thin lines with a plain material.
        if let Some(mut node) = self
            .base()
            .get_node_or_null("Threads")
            .and_then(|n| n.try_cast::<Node3D>().ok())
        {
            node.set_visible(shown > 0.5);
        }
    }

    /// Gives the wet value of one part.
    #[func]
    pub fn part_wet(&self, part: GString) -> f32 {
        PartId::from_name(&part.to_string())
            .and_then(|id| PartId::ALL.iter().position(|&p| p == id))
            .and_then(|i| self.wet.get(i).copied())
            .unwrap_or(0.0)
    }

    /// Gives the time of one animation step, in microseconds (smoothed).
    #[func]
    pub fn anim_microseconds(&self) -> f32 {
        self.anim_us
    }

    /// Gives the number of triangles of all parts.
    #[func]
    pub fn triangle_count(&self) -> i64 {
        self.triangles as i64
    }
}

impl BfBearModel {
    /// Gives the node of a part.
    pub fn part(&self, id: PartId) -> Option<Gd<MeshInstance3D>> {
        self.parts
            .iter()
            .find(|(p, _, _)| *p == id)
            .map(|(_, node, _)| node.clone())
    }

    /// Gives the seam ring of a part, in the space of the part.
    #[allow(dead_code)] // S-114 uses the seams for tearing.
    pub fn seam(&self, id: PartId) -> Option<Seam> {
        self.seams.iter().find(|(p, _)| *p == id).and_then(|s| s.1)
    }

    /// The surface of a part, in the space of its node. A rope or a strap
    /// uses it to lie on the bear. The rope is not in the game yet.
    #[allow(dead_code)]
    pub fn skin(&self, id: PartId) -> Option<&Skin> {
        self.skins.iter().find(|s| s.0 == id).map(|s| &s.1)
    }

    /// Tells the pose what the bear does on its rope. `None`: it is off it.
    pub fn set_rope(&mut self, rope: Option<RopeMove>) {
        self.rope_move = rope;
    }

    /// Tells the pose what the bear does with its spike.
    pub fn set_throw(&mut self, throw: Option<crate::rope_throw::ThrowView>) {
        self.throw_view = throw;
    }

    /// Tells the pose what the bear does to put a limb back on.
    pub fn set_sew(&mut self, sew: Option<crate::sew_pose::SewView>) {
        self.sew_view = sew;
    }

    /// Tells the pose if the bear ties its rope on or unties it now.
    pub fn set_knot(&mut self, busy: bool, arms: [bool; 2]) {
        self.at_knot = (busy, arms);
    }

    /// Where the loose limb is that the bear puts on, in the world.
    pub fn loose_limb(&self) -> Option<Transform3D> {
        let loose = self.sew.loose()?;
        Some(self.base().get_global_transform() * to_transform(&loose))
    }

    /// The way that the spike in the paw points, in the world.
    pub fn spike_way(&self) -> Option<Vector3> {
        self.spike_way
    }

    /// The end of an arm in this frame, in the world.
    pub fn paw(&self, arm: usize) -> Option<Vector3> {
        let paw = to_vector(self.rig?.limb_tip[arm]);
        let mut part = self.part(LIMBS[arm])?;
        Some(part.get_global_transform_interpolated() * paw)
    }

    /// The places of the paws on the rope in this frame, in the world, from
    /// the highest one down, and how much the pose shows (0 to 1).
    pub fn paws_on_rope(&self) -> (Vec<Vector3>, f32) {
        let mut paws = Vec::new();
        if let (true, None) = (self.throw.weight() > 0.0, self.rope_move) {
            paws.extend(self.paw(self.throw.arm()));
            return (paws, self.throw.weight());
        }
        if let (Some(rig), Some(m)) = (self.rig, self.rope_move) {
            for arm in self.rope.paws_from_top(m.arms) {
                if let Some(mut part) = self.part(LIMBS[arm]) {
                    let paw = to_vector(rig.limb_tip[arm]);
                    paws.push(part.get_global_transform_interpolated() * paw);
                }
            }
        }
        (paws, self.rope.weight())
    }

    /// Poses the parts for one physics step. The bear calls this.
    pub fn animate(&mut self, input: &AnimInput, ground: &mut dyn Ground) {
        let Some(rig) = self.rig else {
            return;
        };
        if !self.animate {
            return;
        }
        let start = std::time::Instant::now();
        let params = self.anim_params();
        // The feet turn in the shader, together with the bend of the limbs.
        self.anim.flow.flat_feet = f32::from(self.limb_bend_deg > 0.0);
        let input = &input_on_rope(*input, self.rope_move.is_some());
        let mut pose = self.anim.update(&rig, &params, input, ground);
        let turn = glam::Quat::from_mat3a(&input.model.matrix3).normalize();
        let air = input.view.state == crate::flow::MoveState::Air;
        for (arm, hold) in self.rope.holds().into_iter().enumerate() {
            let free = hold.map_or(1.0, |(from, to)| {
                let (from, to) = (
                    input.model.transform_point3(from),
                    input.model.transform_point3(to),
                );
                let long = to.distance(from).max(0.01);
                // A paw is round: its middle stays a little away from the rock.
                let past = (to - from) * (1.0 + 0.02 / long);
                // Also where the bear is in a moment: the arm needs some time.
                [glam::Vec3::ZERO, input.view.velocity * 0.06]
                    .into_iter()
                    .filter_map(|soon| {
                        ground
                            .cast(from + soon, from + soon + past)
                            .map(|hit| (soon, hit))
                    })
                    .map(|(soon, hit)| (hit.point.distance(from + soon) - 0.02) / long)
                    .fold(1.0, f32::min)
            });
            self.rope.keep_out(arm, free, input.dt);
        }
        self.rope
            .step(self.rope_move, air, turn, &mut pose, &rig, input.dt);
        self.throw
            .step(self.throw_view, &input.model, &mut pose, &rig, input.dt);
        self.sew
            .step(self.sew_view, &input.model, &mut pose, &rig, input.dt);
        let (ties, arms) = self.at_knot;
        self.knot.step(ties, arms, &mut pose, &rig, input.dt);
        self.spike_way = self
            .throw
            .stake_in_paw()
            .map(|(_, way)| to_vector(input.model.transform_vector3(way)));
        let climbs = matches!(input.mode, crate::anim::AnimMode::Climb { .. });
        let to = f32::from(climbs);
        self.elbows += (to - self.elbows).clamp(-ELBOW_RATE * input.dt, ELBOW_RATE * input.dt);
        self.apply_pose(&pose);
        let here = self.base().get_global_position();
        let sink =
            glam::Vec3::new(here.x, here.y, here.z) - glam::Vec3::from(input.model.translation);
        if self.blend.is_some() {
            let middle = input.model.transform_point3(glam::Vec3::Y * MIDDLE_M);
            self.lift_limbs(&rig, 0..4, middle, 0.03, sink, ground);
        } else if self.rope_move.is_none() {
            // An arm that swings or reaches beside a wall stays out of it, and the
            // legs of a climber stay out of the ground and of a second wall.
            let middle = input.model.transform_point3(glam::Vec3::Y * MIDDLE_M);
            let climbs = matches!(
                input.mode,
                crate::anim::AnimMode::Climb { .. } | crate::anim::AnimMode::Mantle
            );
            let limbs = if climbs { 0..4 } else { 0..2 };
            self.lift_limbs(&rig, limbs, middle, 0.012, sink, ground);
            if !climbs {
                // The soles press into the ground a little. In a crease, the leg
                // on the other side would go far into it.
                self.lift_limbs(&rig, 2..4, middle, -SOLE_PRESS_M, sink, ground);
            }
        }
        let us = start.elapsed().as_secs_f32() * 1e6;
        self.anim_us += (us - self.anim_us) * 0.05;
    }

    /// How far the body tips forward in the water now, in radians.
    pub fn swim_pitch(&self) -> f32 {
        self.anim.swim_pitch()
    }

    /// The mix of a tumble and the animation can point a limb into the rock.
    /// Such a limb lies on the rock instead. `middle` is in the open.
    /// The end of the limb stays `clear` over the rock.
    fn lift_limbs(
        &mut self,
        rig: &Rig,
        limbs: std::ops::Range<usize>,
        middle: glam::Vec3,
        clear: f32,
        sink: glam::Vec3,
        ground: &mut dyn Ground,
    ) {
        // The drawn bear is a little lower, in the cups of the drawn ground. For
        // the rock of the collision, it counts where it is without that.
        for i in limbs {
            let id = LIMBS[i];
            if matches!(self.limb_looks[i], LimbLook::Dangling | LimbLook::Gone) {
                continue;
            }
            let Some(mut node) = self.part(id) else {
                continue;
            };
            let mut limb = to_affine(&node.get_global_transform());
            limb.translation -= glam::Vec3A::from(sink);
            let tip = limb.transform_point3(rig.limb_tip[i]);
            let joint = glam::Vec3::from(limb.translation);
            let Some(hit) = ground.cast(middle, tip + (tip - joint).normalize_or_zero() * clear)
            else {
                continue;
            };
            let deep = clear - (tip - hit.point).dot(hit.normal);
            if deep > 0.0 {
                let mut up = point_limb(limb, rig.limb_tip[i], tip + hit.normal * deep);
                up.translation += glam::Vec3A::from(sink);
                node.set_global_transform(to_transform(&up));
            }
        }
    }

    /// Gives the pose to the nodes of the parts. While the bear gets up,
    /// the pose is a mix of the ragdoll pose and the animation.
    fn apply_pose(&mut self, pose: &Pose) {
        let blend = self.blend;
        let crawls = self.limb_looks[2..].iter().all(|l| *l == LimbLook::Gone);
        // The limbs of the ragdoll are straight: the bend comes back slowly.
        let bend = self.limb_bend_deg.clamp(0.0, 110.0).to_radians()
            * (1.0 - blend.map_or(0.0, |b| b.weight()));
        // One more pass makes the limbs straight when the bend is turned off.
        let bends = self.limb_bend_deg > 0.0 || self.bent;
        self.bent = self.limb_bend_deg > 0.0;
        let stands = 1.0 - blend.map_or(0.0, |b| b.weight());
        let mut turns = blend.map_or([None; 8], |b| b.to);
        let mut mix = |i: usize, to: glam::Affine3A| -> Transform3D {
            match blend.and_then(|b| b.from[i].map(|from| (from, b.weight()))) {
                Some((from, k)) => to_transform(&mix_affine(&from, &to, k, &mut turns[i])),
                None => to_transform(&to),
            }
        };
        for (n, (id, node, material)) in self.parts.iter_mut().enumerate() {
            let i = PartId::ALL.iter().position(|p| p == id).unwrap_or(n);
            match *id {
                PartId::Body => {
                    node.set_transform(mix(i, pose.body));
                    let hump = to_vector(pose.hump);
                    if hump.distance_to(self.hump) > 1e-5 {
                        self.hump = hump;
                        material.set_shader_parameter("wobble_offset", &hump.to_variant());
                    }
                }
                PartId::Head => {
                    let at = to_glam(node.get_position());
                    let t = mix(i, glam::Affine3A::from_rotation_translation(pose.head, at));
                    node.set_basis(t.basis);
                }
                PartId::LeftEar => node.set_basis(to_basis(pose.ears[0])),
                PartId::RightEar => node.set_basis(to_basis(pose.ears[1])),
                limb => {
                    if let Some(l) = LIMBS.iter().position(|&x| x == limb) {
                        let mut to = pose.limbs[l];
                        if let (true, Some(rig)) = (bends, self.rig) {
                            let end = glam::Quat::IDENTITY.slerp(pose.ends[l], stands);
                            to = bend_limb(material, &rig, l, (to, end), bend, crawls, self.elbows);
                        }
                        node.set_transform(mix(i, to));
                    }
                }
            }
        }
        if let Some(blend) = &mut self.blend {
            blend.to = turns;
        }
    }

    /// Starts the animation again from the rest pose (after a tumble).
    pub fn reset_anim(&mut self) {
        self.anim.reset();
    }

    /// Sets the look of each limb: on the body (with its looseness),
    /// on a thread, or gone.
    pub fn set_limb_looks(&mut self, looks: [LimbLook; 4]) {
        self.limb_looks = looks;
        for (i, look) in looks.iter().enumerate() {
            if *look != LimbLook::Dangling {
                self.threads[i] = None;
            }
            if let Some(mut node) = self.part(LIMBS[i]) {
                node.set_visible(*look != LimbLook::Gone);
            }
        }
        self.show_wounds();
    }

    /// The bear sewed a limb on: the big stitches stay until it tears again
    /// or the bear is new.
    pub fn set_sewn(&mut self, limb: usize, sewn: bool) {
        if let Some(s) = self.sewn.get_mut(limb) {
            if *s != sewn {
                *s = sewn;
                self.show_wounds();
            }
        }
    }

    /// The place of the seam of a limb on the body and the way out of it, in
    /// the space of the body.
    fn socket(&self, limb: usize) -> Option<(Vector3, Vector3)> {
        let joint = to_vector(self.rig?.limb_joint[limb]);
        let side = if limb.is_multiple_of(2) { 1.0 } else { -1.0 };
        let out = if limb < 2 {
            Vector3::new(side, 0.15, 0.0)
        } else {
            Vector3::new(side * 0.35, -1.0, 0.15)
        };
        Some((joint, out.normalized()))
    }

    /// Gives the materials and the tufts the state of each seam.
    fn show_wounds(&mut self) {
        let mut on_body: Vec<(Vector4, Vector4, Vector2)> = Vec::new();
        for (i, &id) in LIMBS.iter().enumerate() {
            let look = self.limb_looks[i];
            let open = matches!(look, LimbLook::Gone | LimbLook::Dangling);
            if open {
                self.sewn[i] = false;
            }
            let Some((joint, out)) = self.socket(i) else {
                return;
            };
            let radius = if i < 2 { SOCKET_ARM_M } else { SOCKET_LEG_M };
            if open {
                let at = Vector4::new(joint.x, joint.y, joint.z, radius);
                on_body.push((
                    at,
                    Vector4::new(out.x, out.y, out.z, 0.0),
                    Vector2::new(1.0, 0.0),
                ));
            }
            let strain = match look {
                LimbLook::On { loose } => loose.clamp(0.0, 0.99),
                _ => 1.0,
            };
            let mut on_limb = Vec::new();
            if let (Some(rig), true) = (self.rig, strain > 0.01 || self.sewn[i]) {
                let along = to_vector(rig.limb_tip[i]).normalized_or_zero();
                let ring = match (open, i < 2) {
                    (true, _) => LIMB_END_M,
                    (false, true) => RING_ARM_M,
                    (false, false) => RING_LEG_M,
                };
                let at = along * ring;
                on_limb.push((
                    Vector4::new(at.x, at.y, at.z, 0.0),
                    Vector4::new(along.x, along.y, along.z, 0.0),
                    Vector2::new(strain, f32::from(strain < 0.01)),
                ));
            }
            if let Some((_, _, material)) = self.parts.iter_mut().find(|p| p.0 == id) {
                give_wounds(material, &on_limb);
            }
            self.show_tuft(i, open);
        }
        if let Some((_, _, material)) = self.parts.iter_mut().find(|p| p.0 == PartId::Body) {
            give_wounds(material, &on_body);
        }
    }

    /// The place and size of the tuft on the body (0 to 3) or at the end of a
    /// limb (4 to 7), in the space of the part.
    fn tuft_place(&self, k: usize) -> Option<Transform3D> {
        let (joint, out) = self.socket(k % 4)?;
        let (at, way, size) = if k < 4 {
            let size = if k < 2 { 0.034 } else { 0.040 };
            let deep = if k < 2 { TUFT_ARM_M } else { TUFT_LEG_M };
            (joint + out * deep, out, size)
        } else {
            let along = to_vector(self.rig?.limb_tip[k % 4]).normalized_or_zero();
            let size = if k < 6 { 0.030 } else { 0.036 };
            (along * -0.018, -along, size)
        };
        let turn = Quaternion::from_rotation_arc(Vector3::UP, way);
        let basis = Basis::from_quaternion(turn) * Basis::from_scale(Vector3::ONE * size);
        Some(Transform3D::new(basis, at))
    }

    fn show_tuft(&mut self, limb: usize, open: bool) {
        for k in [limb, limb + 4] {
            if let (None, true) = (&self.tufts[k], open) {
                let id = if k < 4 { PartId::Body } else { LIMBS[limb] };
                let (Some(look), Some(mut parent)) = (self.tuft_look(k), self.part(id)) else {
                    continue;
                };
                let mut node = MeshInstance3D::new_alloc();
                node.set_name("Tuft");
                node.set_mesh(&look.mesh);
                node.set_material_override(&look.material);
                node.set_transform(look.local);
                parent.add_child(&node);
                self.tufts[k] = Some(node);
            }
            if let Some(node) = &mut self.tufts[k] {
                node.set_visible(open);
            }
        }
    }

    /// The look of a tuft, also for the ragdoll and a lost limb.
    fn tuft_look(&mut self, k: usize) -> Option<PartLook> {
        let local = self.tuft_place(k)?;
        let (mesh, material) = self
            .tuft_look
            .get_or_insert_with(|| {
                let mut shader = Shader::new_gd();
                shader.set_code(crate::bear_puffs::COTTON_SHADER);
                let mut material = ShaderMaterial::new_gd();
                material.set_shader(&shader);
                (tuft_mesh().upcast(), material.upcast())
            })
            .clone();
        Some(PartLook {
            mesh,
            material,
            local,
        })
    }

    /// The tuft of a limb that comes off in a tumble, for the ragdoll.
    pub fn body_tuft(&mut self, limb: usize) -> Option<PartLook> {
        self.tuft_look(limb)
    }

    /// The seam of a limb now, in the world: its place and the way out.
    pub fn seam_place(&self, limb: usize) -> Option<(Vector3, Vector3)> {
        let (joint, out) = self.socket(limb)?;
        let body = self.part(PartId::Body)?.get_global_transform();
        Some((
            body * (joint + out * 0.03),
            (body.basis * out).normalized_or_zero(),
        ))
    }

    /// The work after the pose: torn limbs droop, dangling limbs hang on
    /// their threads, and the move back from the ragdoll goes on.
    /// `floor_y` is the height of the ground below the bear.
    pub fn after_pose(&mut self, dt: f32, floor_y: f32) {
        if let Some(blend) = &mut self.blend {
            blend.left -= dt;
            if blend.left <= 0.0 {
                self.blend = None;
            }
        }
        let (Some(rig), Some(body)) = (self.rig, self.part(PartId::Body)) else {
            return;
        };
        let body_global = body.get_global_transform();
        let params = self.thread_params();
        let mut any_thread = false;
        for (i, &id) in LIMBS.iter().enumerate() {
            let Some(mut node) = self.part(id) else {
                continue;
            };
            let tip = to_vector(rig.limb_tip[i]);
            match self.limb_looks[i] {
                LimbLook::On { loose } if loose > 0.01 && self.animate => {
                    // A torn limb droops toward the ground.
                    let local = node.get_transform();
                    let dir = (local.basis * tip).normalized_or_zero();
                    let down = (body_global.basis.inverse() * Vector3::DOWN).normalized_or_zero();
                    let axis = dir.cross(down);
                    if axis.length() > 1e-3 {
                        let angle =
                            (self.droop_degrees.to_radians() * loose).min(dir.angle_to(down));
                        let turn = Basis::from_quaternion(Quaternion::from_axis_angle(
                            axis.normalized(),
                            angle,
                        ));
                        node.set_basis(turn * local.basis);
                    }
                }
                LimbLook::Dangling => {
                    any_thread = true;
                    self.straighten(i);
                    let socket = to_glam(body_global * to_vector(rig.limb_joint[i]));
                    let thread = self.threads[i].get_or_insert_with(|| {
                        let global = node.get_global_transform();
                        let dir = to_glam(global.basis * tip);
                        Thread::new(socket, dir, rig.limb_tip[i].length(), &params)
                    });
                    thread.step(dt, socket, floor_y, &params);
                    // The round belly pushes the limb out to its side.
                    if let Some((_, skin)) = self.skins.iter().find(|s| s.0 == PartId::Body) {
                        let back = body_global.affine_inverse();
                        let room = THREAD_ROOM_M;
                        thread.keep_out(|p| {
                            let p = to_glam(back * to_vector(p));
                            if skin.distance(p) >= room {
                                return glam::Vec3::ZERO;
                            }
                            let by = skin.nearest(p, room).at - p;
                            to_glam(body_global.basis * to_vector(by))
                        });
                    }
                    let (at, dir) = thread.limb();
                    let turn =
                        glam::Quat::from_rotation_arc(rig.limb_tip[i].normalize_or_zero(), dir);
                    let global = Transform3D::new(to_basis(turn), to_vector(at));
                    node.set_transform(body_global.affine_inverse() * global);
                }
                _ => {}
            }
        }
        self.draw_threads(any_thread);
        self.draw_sew_thread();
    }

    /// The tip velocity of a dangling limb, in m/s.
    pub fn thread_velocity(&self, limb: usize, dt: f32) -> Option<Vector3> {
        let thread = self.threads.get(limb)?.as_ref()?;
        Some(to_vector(thread.tip_velocity(dt)))
    }

    fn thread_params(&self) -> ThreadParams {
        ThreadParams {
            length: self.thread_length_m.clamp(0.005, 0.2),
            keep: self.thread_keep.clamp(0.5, 1.0),
            ..ThreadParams::default()
        }
    }

    /// Draws each thread as a line from the socket to the limb.
    fn draw_threads(&mut self, any: bool) {
        if !any && self.thread_mesh.is_none() {
            return;
        }
        let mut mesh = match self.thread_mesh.clone() {
            Some(mesh) => mesh,
            None => {
                let mesh = ImmediateMesh::new_gd();
                let mut node = MeshInstance3D::new_alloc();
                node.set_name("Threads");
                node.set_as_top_level(true);
                node.set_mesh(&mesh);
                let mut material = StandardMaterial3D::new_gd();
                material.set_shading_mode(ShadingMode::UNSHADED);
                material.set_flag(Flags::DISABLE_FOG, false);
                let c = self.thread_colour;
                material.set_albedo(Color::from_rgb(c.r * 2.0, c.g * 2.0, c.b * 2.0));
                node.set_material_override(&material.upcast::<Material>());
                self.base_mut().add_child(&node);
                node.set_global_transform(Transform3D::IDENTITY);
                self.thread_mesh = Some(mesh.clone());
                mesh
            }
        };
        mesh.clear_surfaces();
        for thread in self.threads.iter().flatten() {
            mesh.surface_begin(godot::classes::mesh::PrimitiveType::LINE_STRIP);
            for p in &thread.points[..=LIMB_JOINT] {
                mesh.surface_add_vertex(to_vector(*p));
            }
            mesh.surface_end();
        }
    }

    /// Draws the thread that the bear sews with: two thin bands across each
    /// other, so it has a width from each side.
    fn draw_sew_thread(&mut self) {
        const HALF_M: f32 = 0.0011;
        let thread = self.sew.thread();
        if thread.is_none() && self.sew_thread.is_none() {
            return;
        }
        let mut mesh = match self.sew_thread.clone() {
            Some(mesh) => mesh,
            None => {
                let mesh = ImmediateMesh::new_gd();
                let mut node = MeshInstance3D::new_alloc();
                node.set_name("SewThread");
                node.set_mesh(&mesh);
                let mut material = StandardMaterial3D::new_gd();
                material.set_cull_mode(godot::classes::base_material_3d::CullMode::DISABLED);
                material.set_shading_mode(ShadingMode::UNSHADED);
                material.set_albedo(self.stitch_colour);
                node.set_material_override(&material.upcast::<Material>());
                self.base_mut().add_child(&node);
                self.sew_thread = Some(mesh.clone());
                mesh
            }
        };
        mesh.clear_surfaces();
        let Some([from, to]) = thread else {
            return;
        };
        let along = (to - from).normalize_or(glam::Vec3::Y);
        let side = along.any_orthonormal_vector();
        for side in [side * HALF_M, along.cross(side) * HALF_M] {
            mesh.surface_begin(godot::classes::mesh::PrimitiveType::TRIANGLE_STRIP);
            for p in [from - side, from + side, to - side, to + side] {
                mesh.surface_add_vertex(to_vector(p));
            }
            mesh.surface_end();
        }
    }

    /// Starts the move from the ragdoll back to the animation. The
    /// transforms are of the meshes in the world. Call it after the bear
    /// and this model are at their new place.
    pub fn blend_from_world(&mut self, world: &[(PartId, Transform3D)]) {
        let find = |id: PartId| world.iter().find(|w| w.0 == id).map(|w| w.1);
        let Some(body) = find(PartId::Body) else {
            self.blend = None;
            return;
        };
        let model = self.base().get_global_transform();
        let mut from = [None; 8];
        for (i, id) in PartId::ALL.iter().enumerate() {
            let local = match *id {
                PartId::Body => Some(model.affine_inverse() * body),
                PartId::LeftEar | PartId::RightEar => None,
                other => find(other).map(|t| body.affine_inverse() * t),
            };
            from[i] = local.map(|t| to_affine(&t));
        }
        let time = self.get_up_time.max(0.01);
        self.blend = Some(Blend {
            from,
            to: [None; 8],
            left: time,
            total: time,
        });
        self.threads = [None; 4];
    }

    /// The parts for a ragdoll: the body, the head (with the ears) and
    /// each limb that is on the body. `looseness` is of each seam.
    pub fn ragdoll_parts(&self, looseness: [f32; 4]) -> Vec<RagdollPart> {
        let mut out = Vec::new();
        let body_global = self.part(PartId::Body).map(|b| b.get_global_transform());
        for def in &self.bodies {
            let limb = LIMBS.iter().position(|&l| l == def.id);
            if let Some(i) = limb {
                if self.limb_looks[i] == LimbLook::Gone {
                    continue;
                }
                self.straighten(i);
            }
            let Some(look) = self.part_look(def.id) else {
                continue;
            };
            let Some(node) = self.part(def.id) else {
                continue;
            };
            let mut looks = vec![look];
            if def.id == PartId::Head {
                for ear in [PartId::LeftEar, PartId::RightEar] {
                    if let (Some(mut l), Some(e)) = (self.part_look(ear), self.part(ear)) {
                        l.local = e.get_transform();
                        looks.push(l);
                    }
                }
            }
            for (k, tuft) in self.tufts.iter().enumerate() {
                let here = if k < 4 { PartId::Body } else { LIMBS[k - 4] } == def.id;
                if let Some(tuft) = tuft.as_ref().filter(|t| here && t.is_visible()) {
                    if let (Some(mesh), Some(material)) =
                        (tuft.get_mesh(), tuft.get_material_override())
                    {
                        looks.push(PartLook {
                            mesh,
                            material,
                            local: tuft.get_transform(),
                        });
                    }
                }
            }
            let dangling_socket = match (limb, self.rig, body_global) {
                (Some(i), Some(rig), Some(b)) if self.limb_looks[i] == LimbLook::Dangling => {
                    Some(b * to_vector(rig.limb_joint[i]))
                }
                _ => None,
            };
            out.push(RagdollPart {
                id: def.id,
                def: *def,
                global: node.get_global_transform(),
                looks,
                looseness: limb.map_or(0.0, |i| looseness[i]),
                dangling_socket,
            });
        }
        out
    }

    /// Makes a limb straight: it is on a thread, in the ragdoll or lost.
    fn straighten(&self, limb: usize) {
        let part = self.parts.iter().find(|p| p.0 == LIMBS[limb]);
        if let (true, Some((_, _, material))) = (self.bent, part) {
            let mut material = material.clone();
            material.set_shader_parameter("bend_angle", &0.0_f32.to_variant());
            let none = Vector4::new(0.0, 0.0, 0.0, 1.0);
            material.set_shader_parameter("end_turn", &none.to_variant());
        }
    }

    /// The body and the look of one limb, and its transform in the
    /// world, for a lost limb.
    pub fn limb_part(&mut self, limb: usize) -> Option<(BodyDef, Vec<PartLook>, Transform3D)> {
        let id = *LIMBS.get(limb)?;
        self.straighten(limb);
        let def = *self.bodies.iter().find(|b| b.id == id)?;
        let mut look = self.part_look(id)?;
        let global = self.part(id)?.get_global_transform();
        let basis = global.basis.orthonormalized();
        look.local = Transform3D::new(basis.inverse() * global.basis, Vector3::ZERO);
        let mut looks = vec![look];
        if let Some(mut tuft) = self.tuft_look(limb + 4) {
            tuft.local = looks[0].local * tuft.local;
            looks.push(tuft);
        }
        Some((def, looks, Transform3D::new(basis, global.origin)))
    }

    fn part_look(&self, id: PartId) -> Option<PartLook> {
        let (_, node, material) = self.parts.iter().find(|p| p.0 == id)?;
        Some(PartLook {
            mesh: node.get_mesh()?,
            material: material.clone().upcast::<Material>(),
            local: Transform3D::IDENTITY,
        })
    }

    /// Gives the tuning values of the animation from the exported fields.
    fn anim_params(&self) -> AnimParams {
        AnimParams {
            stride_base: self.stride_base_m.max(0.02),
            stride_per_speed: self.stride_per_speed.max(0.0),
            stance_length: self.stance_length_m.max(0.01),
            step_height: self.step_height_m.max(0.0),
            idle_step_time: self.idle_step_time.max(0.02),
            idle_step_distance: self.idle_step_distance_m.max(0.005),
            foot_half_length: self.foot_half_length_m.max(0.0),
            bob_height: self.bob_height_m,
            waddle: self.waddle_degrees.to_radians(),
            twist: self.twist_degrees.to_radians(),
            speed_lean: self.speed_lean_degrees.to_radians(),
            accel_tilt: self.accel_tilt_degrees.to_radians(),
            idle_slump: self.idle_slump_degrees.to_radians(),
            idle_sway: self.idle_sway_degrees.to_radians(),
            slope_lean: self.slope_lean.clamp(0.0, 1.0),
            tilt_frequency: self.tilt_frequency,
            tilt_damping: self.tilt_damping,
            land_squash: self.land_squash.max(0.0),
            jump_stretch: self.jump_stretch.max(0.0),
            squash_frequency: self.squash_frequency,
            squash_damping: self.squash_damping,
            sink_depth: self.sink_depth_m.max(0.0),
            slip_amount: self.slip_amount.clamp(0.0, 1.0),
            firm_grip: self.slip_firm_grip.clamp(0.01, 1.0),
            arm_swing: self.arm_swing_degrees.to_radians(),
            arm_frequency: self.arm_frequency,
            arm_damping: self.arm_damping,
            arm_inertia: self.arm_inertia.max(0.0),
            head_level: self.head_level.clamp(0.0, 1.0),
            head_turn: self.head_turn,
            head_frequency: self.head_frequency,
            head_damping: self.head_damping,
            ear_flop: self.ear_flop_degrees.to_radians(),
            ear_frequency: self.ear_frequency,
            ear_damping: self.ear_damping,
            hump_wobble: self.hump_wobble_mm * 0.001,
            hump_frequency: self.hump_frequency,
            hump_damping: self.hump_damping,
            hop_height: self.hop_height_m.max(0.0),
            hop_duty: self.hop_duty.clamp(0.2, 0.8),
            hop_lean: self.hop_lean_degrees.to_radians(),
            hop_arms_out: self.hop_arms_out_degrees.to_radians(),
            lie_angle: self.lie_angle_degrees.to_radians(),
            lie_height: self.lie_height_m.max(0.0),
            lie_head: self.lie_head.clamp(0.0, 1.0),
            crawl_reach: self.crawl_reach.clamp(0.3, 1.2),
            drag_roll: self.drag_roll_degrees.to_radians(),
            wriggle_yaw: self.wriggle_yaw_degrees.to_radians(),
            wriggle_roll: self.wriggle_roll_degrees.to_radians(),
            hand_reach: self.hand_reach.clamp(0.0, 1.0),
            hold_step: self.hold_step_m.max(0.01),
            hand_step_time: self.hand_step_time.max(0.02),
            foot_step_time: self.foot_step_time.max(0.02),
            fan_spread: self.fan_spread_m.max(0.005),
            hold_lift: self.hold_lift_m.max(0.0),
            hang_follow: self.hang_follow.clamp(0.0, 1.0),
            hang_sag: self.hang_sag_m.max(0.0),
            hang_roll: self.hang_roll,
            swim: SwimAnimParams {
                tread_rate: self.swim_tread_rate.max(0.0),
                paddle_rate: self.swim_paddle_rate.max(0.0),
                jog_rate: self.swim_jog_rate.max(0.0),
                frog_rate: self.swim_frog_rate.max(0.0),
                tread_pitch: self.swim_tread_pitch_degrees.to_radians(),
                paddle_pitch: self.swim_paddle_pitch_degrees.to_radians(),
                arm_reach: self.swim_arm_reach_degrees.to_radians(),
                arm_back: self.swim_arm_back_degrees.to_radians(),
                leg_kick: self.swim_leg_kick_degrees.to_radians(),
                roll: self.swim_roll_degrees.to_radians(),
                head_level: self.swim_head_level.clamp(0.0, 1.0),
                surface_lift: self.swim_surface_lift_m,
            },
        }
    }

    fn build(&mut self) {
        let start = std::time::Instant::now();
        for (name, value) in bear_looks::values_from_args() {
            self.base_mut().set(name.as_str(), &value.to_variant());
        }
        let recipe = bear_looks::recipe_from_args().unwrap_or(Recipe {
            cell: self.mesh_cell_m.max(0.004),
            ..Recipe::default()
        });
        let layers = self.long_fur_layers.clamp(0, 16) as u32;
        let defs = bear_shape::define(&recipe);
        let parts = bear_shape::build(&recipe);

        crate::caves::register_cave_sky_global();
        let mut shader = Shader::new_gd();
        shader.set_code(&if layers > 0 {
            FUR_SHADER.replacen(';', ";\n#define LONG_FUR", 1)
        } else {
            FUR_SHADER.to_string()
        });
        let texture = fur_texture();

        self.wet = vec![0.0; PartId::ALL.len()];
        self.triangles = 0;
        for (def, part) in defs.iter().zip(&parts) {
            let mut material = ShaderMaterial::new_gd();
            material.set_shader(&shader);
            if let Some(texture) = &texture {
                material.set_shader_parameter("fur_texture", &texture.to_variant());
            }
            let mut node = MeshInstance3D::new_alloc();
            node.set_name(part.id.name());
            let fur = (layers > 0).then(|| {
                let pile = bear_looks::pile_scale(def, part, bear_looks::LONG_FUR_M);
                bear_looks::fur_layers(&part.mesh, &pile, layers)
            });
            node.set_mesh(&array_mesh(&part.mesh, fur.as_ref()));
            node.set_material_override(&material.clone().upcast::<Material>());
            // The node sits at the joint, relative to the joint of the parent.
            let parent_joint = part
                .id
                .parent()
                .and_then(|p| parts.iter().find(|q| q.id == p))
                .map_or(glam::Vec3::ZERO, |q| q.joint);
            let local = part.joint - parent_joint;
            node.set_position(Vector3::new(local.x, local.y, local.z));
            match part.id.parent().and_then(|p| self.part(p)) {
                Some(mut parent) => parent.add_child(&node),
                None => self.base_mut().add_child(&node),
            }
            self.triangles += fur.map_or(part.mesh.triangles(), |f| f.indices.len() / 3);
            self.parts.push((part.id, node, material));
            self.seams.push((part.id, part.seam));
            self.skins.push((part.id, Skin::new(def)));
        }
        self.rig = Rig::from_points(parts.iter().map(|p| (p.id, p.joint, p.tip)));
        self.bodies = tumble::bodies(&parts);
        if let (Some(rig), Some((_, _, body))) = (
            self.rig,
            self.parts.iter_mut().find(|p| p.0 == PartId::Body),
        ) {
            let centre = to_vector(rig.hump_centre);
            body.set_shader_parameter("wobble_centre", &centre.to_variant());
            body.set_shader_parameter("wobble_radius", &rig.hump_radius.to_variant());
        }
        self.apply_look();
        godot_print!(
            "BfBearModel: {} parts, {} triangles, made in {:.1} ms",
            parts.len(),
            self.triangles,
            start.elapsed().as_secs_f64() * 1000.0
        );
    }

    fn find_sun(&self) -> Option<Gd<DirectionalLight3D>> {
        if !self.base().is_inside_tree() {
            return None;
        }
        let root = self.base().get_tree().get_root();
        root.find_children_ex("*")
            .type_("DirectionalLight3D")
            .recursive(true)
            .owned(false)
            .done()
            .iter_shared()
            .next()
            .and_then(|n| n.try_cast().ok())
    }

    /// Gives the exported values and the wet values to the materials.
    fn apply_look(&mut self) {
        if !self.sun.as_ref().is_some_and(|s| s.is_instance_valid()) {
            self.sun = self.find_sun();
        }
        let sun = self
            .sun
            .as_ref()
            .map_or(Vector3::UP, |s| s.get_global_transform().basis.col_c());
        let colour = |c: Color| Vector3::new(c.r, c.g, c.b).to_variant();
        let values = [
            ("fur_colour", colour(self.fur_colour)),
            ("pale_colour", colour(self.pad_colour)),
            ("dark_colour", colour(self.thread_colour)),
            ("worn_colour", colour(self.worn_colour)),
            ("worn", self.worn_amount.to_variant()),
            ("fibre_contrast", self.fibre_contrast.to_variant()),
            ("tiles_per_metre", self.fur_tiles_per_metre.to_variant()),
            ("sheen", self.sheen.to_variant()),
            ("own_light", self.own_light.to_variant()),
            ("stitch_colour", colour(self.stitch_colour)),
            ("own_colour", colour(self.own_colour)),
            ("own_shape", self.own_shape.to_variant()),
            ("underside", self.underside.to_variant()),
            ("light_wrap", self.light_wrap.to_variant()),
            ("wet_dark", self.wet_dark.to_variant()),
            ("own_back", self.own_back.to_variant()),
            ("relief_m", self.fibre_relief_m.to_variant()),
            ("sun_dir", sun.to_variant()),
            ("shadow_out_m", self.shadow_out_m.to_variant()),
            ("fuzz", self.fuzz_m.to_variant()),
        ];
        for (id, _, material) in &mut self.parts {
            for (name, value) in &values {
                material.set_shader_parameter(*name, value);
            }
            let i = PartId::ALL.iter().position(|p| p == id).unwrap_or(0);
            let wet = self.wet.get(i).copied().unwrap_or(0.0);
            material.set_shader_parameter("wet", &wet.to_variant());
            if *id == PartId::Body {
                material.set_shader_parameter("seam_line", &self.seam_line.to_variant());
            }
        }
    }
}

fn to_vector(v: glam::Vec3) -> Vector3 {
    Vector3::new(v.x, v.y, v.z)
}

fn to_glam(v: Vector3) -> glam::Vec3 {
    glam::Vec3::new(v.x, v.y, v.z)
}

pub fn to_affine(t: &Transform3D) -> glam::Affine3A {
    let b = t.basis;
    glam::Affine3A::from_cols(
        to_glam(b.col_a()).into(),
        to_glam(b.col_b()).into(),
        to_glam(b.col_c()).into(),
        to_glam(t.origin).into(),
    )
}

/// Mixes two transforms: `k` 0 gives `a`, 1 gives `b`. `last` is the turn of
/// `b` in the last step.
fn mix_affine(
    a: &glam::Affine3A,
    b: &glam::Affine3A,
    k: f32,
    last: &mut Option<glam::Quat>,
) -> glam::Affine3A {
    let (sa, ra, ta) = a.to_scale_rotation_translation();
    let (sb, rb, tb) = b.to_scale_rotation_translation();
    let ra = ra.normalize();
    let rb = near_turn(rb.normalize(), last.unwrap_or(ra));
    *last = Some(rb);
    glam::Affine3A::from_scale_rotation_translation(
        sa.lerp(sb, k),
        turn_on(ra, rb, k),
        ta.lerp(tb, k),
    )
}

/// The look of a limb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LimbLook {
    /// On the body. `loose` is 0 for a new seam and near 1 for a torn one.
    On { loose: f32 },
    /// On a thread.
    Dangling,
    /// Not on the bear.
    Gone,
}

impl Default for LimbLook {
    fn default() -> LimbLook {
        LimbLook::On { loose: 0.0 }
    }
}

/// The move from the pose of the ragdoll back to the animation.
#[derive(Clone, Copy, Debug)]
struct Blend {
    /// The ragdoll pose of each part, in the space of its parent, in the
    /// order of `PartId::ALL`.
    from: [Option<glam::Affine3A>; 8],
    /// The turn of each part of the animation in the last step.
    to: [Option<glam::Quat>; 8],
    left: f32,
    total: f32,
}

/// Turns a limb around its joint so that its tip is at `to`. It gets shorter
/// for that, but not much longer.
fn point_limb(limb: glam::Affine3A, tip: glam::Vec3, to: glam::Vec3) -> glam::Affine3A {
    let joint = glam::Vec3::from(limb.translation);
    let (was, goal) = (limb.transform_vector3(tip), to - joint);
    let along = goal.normalize_or(was.normalize_or(-glam::Vec3::Y));
    let turn = glam::Quat::from_rotation_arc(was.normalize_or(along), along);
    let part = (goal.length() / was.length().max(1e-3)).clamp(0.5, 1.1);
    let out = glam::Mat3::from_cols(along * along.x, along * along.y, along * along.z);
    let stretch = glam::Mat3::IDENTITY + out * (part - 1.0);
    glam::Affine3A::from_mat3_translation(
        stretch * glam::Mat3::from_quat(turn) * glam::Mat3::from(limb.matrix3),
        joint,
    )
}

impl Blend {
    /// The part of the animation in the mix (0 to 1), with an ease.
    fn weight(&self) -> f32 {
        let t = (1.0 - self.left / self.total.max(1e-4)).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

fn to_basis(q: glam::Quat) -> Basis {
    Basis::from_quaternion(Quaternion::new(q.x, q.y, q.z, q.w))
}

fn to_transform(a: &glam::Affine3A) -> Transform3D {
    let m = a.matrix3;
    Transform3D::new(
        Basis::from_cols(
            to_vector(m.x_axis.into()),
            to_vector(m.y_axis.into()),
            to_vector(m.z_axis.into()),
        ),
        to_vector(a.translation.into()),
    )
}

/// Makes the fur texture with mipmaps.
fn fur_texture() -> Option<Gd<ImageTexture>> {
    let bytes = PackedByteArray::from(bear_shape::fur_texture(FUR_TEXTURE_SIZE, 11));
    let size = FUR_TEXTURE_SIZE as i32;
    let mut image = Image::create_from_data(size, size, false, Format::RGBA8, &bytes)?;
    image.generate_mipmaps();
    ImageTexture::create_from_image(&image)
}

/// Knees and elbows. The pose gives a stiff limb that becomes shorter to
/// reach its target. Here the limb bends in an arc instead, up to about
/// `most` radians, and the shrink does the rest. So the end of the limb
/// is at the same place. A limb that is at rest or longer is straight.
fn bend_limb(
    material: &mut Gd<ShaderMaterial>,
    rig: &Rig,
    limb: usize,
    (pose, end): (glam::Affine3A, glam::Quat),
    most: f32,
    crawls: bool,
    elbows: f32,
) -> glam::Affine3A {
    let length = rig.limb_tip[limb].length().max(1e-3);
    let along = rig.limb_tip[limb] / length;
    let stretch = pose.transform_vector3(along).length().max(0.1);
    // The knee goes forward, the elbow goes back and out.
    let out = if rig.limb_joint[limb].x > 0.0 {
        1.0
    } else {
        -1.0
    };
    let pole = if crawls && limb < 2 {
        // The elbow of a bear that lies must not go into the ground.
        glam::Vec3::new(out, 0.0, 0.25)
    } else if limb < 2 {
        // On a wall, it points down and out (Mikey, 2027-01-01). Up and back,
        // the arm seems to come from behind the bear.
        let on_wall = glam::Vec3::new(0.6 * out, -1.0, -0.5);
        let on_wall = pose.matrix3.inverse() * on_wall;
        glam::Vec3::new(0.35 * out, 0.0, -1.0).lerp(on_wall.normalize_or(glam::Vec3::NEG_Z), elbows)
    } else {
        glam::Vec3::new(0.12 * out, 0.0, 1.0)
    };
    let side = (pole - along * pole.dot(along)).normalize_or(glam::Vec3::Z);
    let (angle, chord, lean) = limb_arc(stretch, most, limb >= 2);
    material.set_shader_parameter("bend_angle", &angle.to_variant());
    let ankle = if limb < 2 { 0.0_f32 } else { 1.0 };
    material.set_shader_parameter("bend_ankle", &ankle.to_variant());
    material.set_shader_parameter("bend_length", &length.to_variant());
    material.set_shader_parameter("bend_along", &to_vector(along).to_variant());
    material.set_shader_parameter("bend_side", &to_vector(side).to_variant());
    // The foot turns at its end. Two quaternions are the same turn: the
    // shader needs the one with a positive w.
    let end = if end.w < 0.0 { -end } else { end };
    let end_turn = Vector4::new(end.x, end.y, end.z, end.w);
    material.set_shader_parameter("end_turn", &end_turn.to_variant());
    let end_at = to_vector(along * (length * chord));
    material.set_shader_parameter("end_at", &end_at.to_variant());
    // The arc is shorter than the limb: take that part out of the shrink.
    let scale = 1.0 / chord - 1.0;
    let longer = glam::Mat3::IDENTITY
        + glam::Mat3::from_cols(along * along.x, along * along.y, along * along.z) * scale;
    // The straight end of an arm leans to the side of the arc: turn it
    // back, so the end is on the line to the target.
    let turn = glam::Quat::from_axis_angle(along.cross(side), lean);
    pose * glam::Affine3A::from_mat3(longer) * glam::Affine3A::from_quat(turn)
}

/// The room between the body and the middle of a limb on its thread.
const THREAD_ROOM_M: f32 = 0.024;

/// The radius of the hole on the body, from the joint, in metres.
const SOCKET_ARM_M: f32 = 0.040;
const SOCKET_LEG_M: f32 = 0.052;
/// How far from the joint the stuffing looks out of the hole, in metres.
const TUFT_ARM_M: f32 = 0.024;
const TUFT_LEG_M: f32 = 0.024;
/// Where the ring of the seam shows on a limb, along it from the joint.
const RING_ARM_M: f32 = 0.018;
const RING_LEG_M: f32 = 0.042;
/// The end of a limb that came off is open behind this place.
const LIMB_END_M: f32 = -0.004;

/// Gives a material its seams. An empty list costs nothing in the shader.
fn give_wounds(material: &mut Gd<ShaderMaterial>, wounds: &[(Vector4, Vector4, Vector2)]) {
    material.set_shader_parameter("wounds", &(wounds.len() as i32).to_variant());
    if wounds.is_empty() {
        return;
    }
    let mut list = wounds.to_vec();
    list.resize(4, (Vector4::ZERO, Vector4::ZERO, Vector2::ZERO));
    let at: PackedVector4Array = list.iter().map(|w| w.0).collect();
    let out: PackedVector4Array = list.iter().map(|w| w.1).collect();
    let state: PackedVector2Array = list.iter().map(|w| w.2).collect();
    material.set_shader_parameter("wound_at", &at.to_variant());
    material.set_shader_parameter("wound_out", &out.to_variant());
    material.set_shader_parameter("wound_state", &state.to_variant());
}

/// A tuft of stuffing: a ball of lumps, 1 m in radius, with its middle at
/// the origin and its top along +Y.
fn tuft_mesh() -> Gd<ArrayMesh> {
    use glam::Vec3;
    const ROWS: usize = 7;
    const TURNS: usize = 12;
    // The lumps stand at the points of a spiral on the ball.
    let lumps: Vec<Vec3> = (0..11)
        .map(|i| {
            let y = 1.0 - 2.0 * (i as f32 + 0.5) / 11.0;
            let (sin, cos) = (i as f32 * 2.4).sin_cos();
            let r = (1.0 - y * y).sqrt();
            Vec3::new(cos * r, y, sin * r)
        })
        .collect();
    let out = |way: Vec3| -> f32 {
        let near = lumps.iter().map(|l| l.dot(way)).fold(-1.0, f32::max);
        // 1 on the top of a lump, 0 in the fold between two.
        ((near - 0.80) / 0.20).clamp(0.0, 1.0)
    };
    let place = |way: Vec3| way * (0.72 + 0.28 * out(way).sqrt());
    let mut positions = PackedVector3Array::new();
    let mut normals = PackedVector3Array::new();
    let mut colours = PackedColorArray::new();
    let mut indices = PackedInt32Array::new();
    for row in 0..=ROWS {
        let tilt = row as f32 / ROWS as f32 * std::f32::consts::PI;
        for turn in 0..=TURNS {
            let a = turn as f32 / TURNS as f32 * std::f32::consts::TAU;
            let way = |tilt: f32, a: f32| {
                Vec3::new(tilt.sin() * a.cos(), tilt.cos(), tilt.sin() * a.sin())
            };
            let here = way(tilt, a);
            let e = 0.12;
            let du = place(way(tilt + e, a)) - place(way(tilt - e, a));
            let (side, _) = here.any_orthonormal_pair();
            let dv = if tilt.sin() > 0.1 {
                place(way(tilt, a + e)) - place(way(tilt, a - e))
            } else {
                side
            };
            let n = dv.cross(du).normalize_or(here);
            let n = if n.dot(here) < 0.0 { -n } else { n };
            let n = (n + here * 0.6).normalize();
            let shade = 0.72 + 0.28 * out(here);
            let [r, g, b] = crate::bear_puffs::STUFFING.map(|c| c.powf(2.2) * shade);
            positions.push(to_vector(place(here)));
            normals.push(to_vector(n));
            colours.push(Color::from_rgb(r, g, b));
        }
    }
    let w = TURNS as i32 + 1;
    for row in 0..ROWS as i32 {
        for turn in 0..TURNS as i32 {
            let a = row * w + turn;
            for i in [a, a + w, a + 1, a + 1, a + w, a + w + 1] {
                indices.push(i);
            }
        }
    }
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
    let mut mesh = ArrayMesh::new_gd();
    mesh.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    mesh
}

/// The part of a limb that bends. The end after it is straight. The
/// shader uses the same number.
const ARC_PART: f32 = 0.86;

/// The arc of a limb whose length is `stretch` times its rest length: the
/// angle, the distance between its two ends (1 is straight), and how far
/// the end leans off the line. The angle comes near to `most` softly.
fn limb_arc(stretch: f32, most: f32, ankle: bool) -> (f32, f32, f32) {
    // A chord of an arc is about 1 - angle² / 24 of its length.
    let full = (24.0 * (1.0 - stretch).max(0.0)).sqrt();
    let angle = most * (full / most.max(1e-3)).tanh();
    if angle < 1e-3 {
        return (0.0, 1.0, 0.0);
    }
    let half = 0.5 * angle;
    let (sin, cos) = half.sin_cos();
    let end = 1.0 - ARC_PART;
    let arc = ARC_PART * sin / half;
    if ankle {
        (angle, arc + end, 0.0)
    } else {
        let chord = arc + end * cos;
        (angle, chord.hypot(end * sin), (end * sin / chord).atan())
    }
}

/// Changes a part mesh into a Godot mesh with one surface. `fur` gives it
/// layers of long fur.
fn array_mesh(mesh: &bear_shape::PartMesh, fur: Option<&FurLayers>) -> Gd<ArrayMesh> {
    let v3 = |p: &[f32; 3]| Vector3::new(p[0], p[1], p[2]);
    let colour = |l: &[f32; 4]| Color::from_rgba(l[0], l[1], l[2], l[3]);
    let positions: PackedVector3Array;
    let normals: PackedVector3Array;
    let colours: PackedColorArray;
    let indices: PackedInt32Array;
    let mut arrays = VarArray::new();
    arrays.resize(ArrayType::MAX.ord() as usize, &Variant::nil());
    if let Some(fur) = fur {
        let of = |v: &(u32, f32, f32)| v.0 as usize;
        positions = fur
            .vertices
            .iter()
            .map(|v| v3(&mesh.positions[of(v)]))
            .collect();
        normals = fur
            .vertices
            .iter()
            .map(|v| v3(&mesh.normals[of(v)]))
            .collect();
        colours = fur
            .vertices
            .iter()
            .map(|v| colour(&mesh.looks[of(v)]))
            .collect();
        indices = fur.indices.iter().map(|&i| i as i32).collect();
        let uv2: PackedVector2Array = fur
            .vertices
            .iter()
            .map(|v| Vector2::new(v.1, v.2))
            .collect();
        arrays.set(ArrayType::TEX_UV2.ord() as usize, &uv2.to_variant());
    } else {
        positions = mesh.positions.iter().map(v3).collect();
        normals = mesh.normals.iter().map(v3).collect();
        colours = mesh.looks.iter().map(colour).collect();
        indices = mesh.indices.iter().map(|&i| i as i32).collect();
    }
    arrays.set(ArrayType::VERTEX.ord() as usize, &positions.to_variant());
    arrays.set(ArrayType::NORMAL.ord() as usize, &normals.to_variant());
    arrays.set(ArrayType::COLOR.ord() as usize, &colours.to_variant());
    arrays.set(ArrayType::INDEX.ord() as usize, &indices.to_variant());
    let mut out = ArrayMesh::new_gd();
    out.add_surface_from_arrays(PrimitiveType::TRIANGLES, &arrays);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_limb_in_the_rock_turns_onto_it() {
        let tip = glam::Vec3::new(0.0, -0.2, 0.05);
        let limb = glam::Affine3A::from_rotation_translation(
            glam::Quat::from_rotation_x(0.4),
            glam::Vec3::new(0.1, 0.15, 0.0),
        );
        let to = limb.transform_point3(tip) + glam::Vec3::Y * 0.08;
        let new = point_limb(limb, tip, to);
        assert!(new.transform_point3(tip).distance(to) < 1e-4);
        assert_eq!(new.translation, limb.translation);
    }

    #[test]
    fn a_limb_bends_softly_up_to_the_limit() {
        let most = 50.0_f32.to_radians();
        assert_eq!(limb_arc(1.1, most, true), (0.0, 1.0, 0.0));
        let mut last = 0.0;
        for i in 0..=30 {
            let (angle, chord, _) = limb_arc(1.0 - 0.01 * i as f32, most, i % 2 == 0);
            assert!(angle >= last && angle <= most, "{i}: {angle}");
            assert!(angle - last < 0.5, "{i}: a jump from {last} to {angle}");
            assert!(chord <= 1.0 && chord > 0.9, "{i}: {chord}");
            last = angle;
        }
        assert!(last > 0.95 * most);
    }
}
