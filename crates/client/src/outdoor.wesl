// Whatever stands outdoors and has no shader of its own: the plain material, with rain and
// snow on it. The part that all of them share is appended from `ground.wesl`.

import bevy_pbr::render::{
    mesh_view_bindings::view,
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::alpha_discard,
};
@if(PREPASS_PIPELINE)
import bevy_pbr::{
    prepass::io::{VertexOutput, FragmentOutput},
    deferred::functions::deferred_output,
};
@else
import bevy_pbr::render::{
    mesh_view_bindings::globals,
    forward_io::{VertexOutput, FragmentOutput},
    pbr_functions::{apply_pbr_lighting, main_pass_post_lighting_processing},
};

@if(PREPASS_PIPELINE)
import bevy_render::globals::Globals;
@if(PREPASS_PIPELINE)
@group(0) @binding(1) var<uniform> globals: Globals;

// Water on the ground, snow on it, rain falling, wind.
@group(constants::MATERIAL_BIND_GROUP) @binding(100) var<uniform> air: vec4<f32>;
// Indoors: how strong lamplight is, how much of what was worked out about the sky counts.
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var<uniform> room: vec4<f32>;

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x * 7.13);
}

// A number for every place on a grid. In whole numbers: with `hash` the card rounds a corner
// a little differently for the cells on both sides of it, and a line that wanders over the
// border breaks off and goes on a hand further.
fn corner(p: vec2<i32>) -> f32 {
    var v = bitcast<vec2<u32>>(p) * 1664525u + 1013904223u;
    v.x += v.y * 1664525u;
    v.y += v.x * 1664525u;
    v ^= v >> vec2<u32>(16u);
    v.x += v.y * 1664525u;
    return f32((v.x ^ (v.x >> 16u)) & 0xffffffu) / 16777215.0;
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = vec2<i32>(floor(p));
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(corner(i), corner(i + vec2<i32>(1, 0)), u.x), mix(corner(i + vec2<i32>(0, 1)), corner(i + vec2<i32>(1, 1)), u.x), u.y);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    var under_roof = false;
@if(VERTEX_UVS_B) {
    // In a room. What each spot sees of the sky and of the lamps was worked out beforehand;
    // no rain falls here. Where rays do the light they find all this out themselves.
    under_roof = true;
    let sky = clamp(in.uv_b.x, 0.0, 1.0);
    let lamps = in.uv_b.y;
    let base = pbr.material.base_color.rgb * (1.0 - 0.75 * pbr.material.metallic);
    pbr.diffuse_occlusion *= mix(1.0, sky, room.y);
    pbr.material.reflectance *= mix(1.0, 0.36 + 0.64 * sqrt(sky), room.y);
    pbr.material.emissive += vec4<f32>(base * vec3<f32>(1.0, 0.90, 0.78) * lamps * room.x, 0.0);
}
    if !under_roof && air.x + air.y > 0.001 {
        let p = in.world_position.xyz;
        let pixel = max(length(dpdx(p)), length(dpdy(p)));
        let dry = Soaked(pbr.material.base_color.rgb, pbr.material.perceptual_roughness, pbr.material.metallic, pbr.material.reflectance.g, pbr.N);
        let s = soaked(dry, p, normalize(in.world_normal), air, globals.time, pixel, 0.0);
        pbr.material.base_color = vec4<f32>(s.color, pbr.material.base_color.a);
        pbr.material.perceptual_roughness = s.rough;
        pbr.material.metallic = s.metal;
        pbr.material.reflectance = vec3<f32>(s.shine);
        pbr.N = s.normal;
    }

@if(PREPASS_PIPELINE)
    return deferred_output(in, pbr);
@if(!PREPASS_PIPELINE) {
    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
}
