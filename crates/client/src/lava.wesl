// Clean-room procedural molten magma shader for Floor Is Lava.
// Layered convection plates of dark basalt crust split by glowing incandescent orange-yellow veins.

import bevy_pbr::render::forward_io::VertexOutput;

struct LavaParams {
    // x: elapsed time (s), y: pulse intensity, z: rise factor, w: reserved
    params: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> lava: LavaParams;

fn hash21(p: vec2<f32>) -> f32 {
    var q = fract(p * vec2<f32>(123.34, 456.21));
    q += dot(q, q + 45.32);
    return fract(q.x * q.y);
}

fn noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = fract(p);
    let u = f * f * (3.0 - 2.0 * f);
    let a = hash21(i);
    let b = hash21(i + vec2<f32>(1.0, 0.0));
    let c = hash21(i + vec2<f32>(0.0, 1.0));
    let d = hash21(i + vec2<f32>(1.0, 1.0));
    return mix(mix(a, b, u.x), mix(c, d, u.x), u.y);
}

fn fbm(p_in: vec2<f32>) -> f32 {
    var p = p_in;
    var v = 0.0;
    var a = 0.5;
    for (var i = 0; i < 4; i++) {
        v += a * noise(p);
        p = mat2x2<f32>(1.6, 1.2, -1.2, 1.6) * p;
        a *= 0.5;
    }
    return v;
}

@fragment
fn fragment(in: VertexOutput) -> @location(0) vec4<f32> {
    let t = lava.params.x;
    let wp = in.world_position.xz * 0.045;

    // Domain-warped convection drift.
    let warp = vec2<f32>(
        fbm(wp + vec2<f32>(t * 0.08, -t * 0.05)),
        fbm(wp + vec2<f32>(-t * 0.06, t * 0.09) + vec2<f32>(5.2, 1.3)),
    );
    let crust_n = fbm(wp * 1.45 + warp * 1.8 + vec2<f32>(t * 0.03, t * 0.02));
    let crack_n = abs(fbm(wp * 2.8 - warp * 2.1 + vec2<f32>(0.0, -t * 0.045)) - 0.5);

    // Sharp glowing fissure veins between dark cooled basalt plates.
    let vein = smoothstep(0.14, 0.012, crack_n);
    let hot_pool = smoothstep(0.50, 0.80, crust_n);
    let pulse = 0.90 + 0.14 * sin(t * 2.4 + crust_n * 6.0);
    let glow = clamp(vein * 1.15 + hot_pool * 0.85, 0.0, 1.4) * pulse;

    let basalt = vec3<f32>(0.065, 0.018, 0.012);
    let deep_red = vec3<f32>(0.85, 0.10, 0.015);
    let magma_orange = vec3<f32>(3.1, 0.78, 0.06);
    let white_hot = vec3<f32>(5.2, 2.35, 0.42);

    var col = mix(basalt, deep_red, smoothstep(0.10, 0.48, glow));
    col = mix(col, magma_orange, smoothstep(0.42, 0.92, glow));
    col = mix(col, white_hot, smoothstep(0.95, 1.32, glow));

    // Subtle distance edge blend so the vast bowl horizon stays hot and readable.
    let dist = length(in.world_position.xz);
    let rim = smoothstep(260.0, 345.0, dist);
    col = mix(col, magma_orange * 0.55, rim * 0.35);

    return vec4<f32>(col, 1.0);
}
