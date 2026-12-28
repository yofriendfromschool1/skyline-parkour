// The picture made small and soft, for panes of glass to show: four steps down, each
// from between the pixels of the last, and two back up.

@group(0) @binding(0) var from_: texture_2d<f32>;
@group(0) @binding(1) var smooth_: sampler;

fn tap(uv: vec2<f32>) -> vec3<f32> {
    // Lamps and sun must not flicker through the glass.
    return min(textureSampleLevel(from_, smooth_, uv, 0.0).rgb, vec3<f32>(1.0));
}

@fragment
fn down(@builtin(position) at: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    // One pixel here covers about four by four there, whatever the window's size.
    let step = 0.25 * fwidth(uv);
    var c = tap(uv + step * vec2<f32>(-1.0, -1.0)) + tap(uv + step * vec2<f32>(1.0, -1.0));
    c += tap(uv + step * vec2<f32>(-1.0, 1.0)) + tap(uv + step * vec2<f32>(1.0, 1.0));
    return vec4<f32>(c * 0.25, 1.0);
}

@fragment
fn up(@builtin(position) at: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(from_));
    var c = tap(uv) * 4.0;
    c += (tap(uv + px * vec2<f32>(1.0, 0.0)) + tap(uv - px * vec2<f32>(1.0, 0.0)) + tap(uv + px * vec2<f32>(0.0, 1.0)) + tap(uv - px * vec2<f32>(0.0, 1.0))) * 2.0;
    c += tap(uv + px) + tap(uv - px) + tap(uv + px * vec2<f32>(1.0, -1.0)) + tap(uv + px * vec2<f32>(-1.0, 1.0));
    return vec4<f32>(c / 16.0, 1.0);
}
