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

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x * 7.13);
}

fn value_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2<f32>(1.0, 0.0)), u.x), mix(hash(i + vec2<f32>(0.0, 1.0)), hash(i + vec2<f32>(1.0, 1.0)), u.x), u.y);
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);
    if air.x + air.y > 0.001 {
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
