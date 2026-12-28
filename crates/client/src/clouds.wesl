// Clouds as volumes.
//
// Their density is a field in the air between two heights: billows of tileable noise, cut
// back by a slower one that says where there are clouds at all, and frayed at the edges by
// a finer one. The field itself never changes; the wind carries it along whole.
//
// Marching through it for every pixel of every picture would be a waste for something so
// far away. A map of the whole sky is marched instead, some rows a picture, and laid
// behind the city. The same field throws the shadows that wander over the streets.

import bevy_render::view::View;

struct Sky {
    // Way to the sun or moon; w: how much of the sky is covered.
    sun: vec4<f32>,
    // Its light on clouds; w: how much light a metre of cloud stops.
    sun_light: vec4<f32>,
    // Light from above and from below; w: lower and upper end of the clouds, metres.
    above: vec4<f32>,
    below: vec4<f32>,
    // The air towards the horizon; w: metres until it has hidden most of a cloud.
    haze: vec4<f32>,
    // Where in the field the camera was for the map in the making, and is now.
    eye: vec4<f32>,
    // How far it has moved since the two finished maps were made.
    moved: vec4<f32>,
    // x: first row to march, y: texels across, z: steps, w: share of the newer map
    work: vec4<f32>,
    // Across the light and up it, for shadows; w: metres to the edge of their picture,
    // and how dark they are.
    right: vec4<f32>,
    up: vec4<f32>,
    // xy: middle of that picture in the field; z: gain of the clouds
    middle: vec4<f32>,
}

@group(0) @binding(0) var<uniform> sky: Sky;
@group(0) @binding(1) var billows: texture_3d<f32>;
@group(0) @binding(2) var wisps: texture_3d<f32>;
@group(0) @binding(3) var around: sampler;
@group(0) @binding(4) var out_map: texture_storage_2d<rgba16float, write>;
@group(0) @binding(5) var out_shade: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(6) var out_noise: texture_storage_3d<rgba8unorm, write>;
@group(0) @binding(7) var<uniform> view: View;
@group(0) @binding(8) var older: texture_2d<f32>;
@group(0) @binding(9) var newer: texture_2d<f32>;
@group(0) @binding(10) var smooth_sampler: sampler;

const EARTH = 6360000.0;

// --- noise that repeats without a seam ----------------------------------------------

fn scramble(p: vec3<i32>) -> vec3<f32> {
    var v = vec3<u32>(p + 4096) * 1664525u + 1013904223u;
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    v ^= v >> vec3<u32>(16u);
    v.x += v.y * v.z;
    v.y += v.z * v.x;
    v.z += v.x * v.y;
    return vec3<f32>(v & vec3<u32>(0xffffu)) / 65535.0;
}

fn wrapped(p: vec3<i32>, n: i32) -> vec3<i32> {
    return ((p % n) + n) % n;
}

// Round cells: 1 in their middles, 0 between them.
fn cells(at: vec3<f32>, n: i32) -> f32 {
    let p = at * f32(n);
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    var near = 1.0;
    for (var k = 0; k < 27; k++) {
        let o = vec3<i32>(k % 3, (k / 3) % 3, k / 9) - 1;
        let d = vec3<f32>(o) + scramble(wrapped(i + o, n)) - f;
        near = min(near, dot(d, d));
    }
    return 1.0 - sqrt(near);
}

fn slope(c: vec3<i32>, n: i32, d: vec3<f32>) -> f32 {
    return dot(normalize(scramble(wrapped(c, n) + 57) - 0.5), d);
}

fn waves(at: vec3<f32>, n: i32) -> f32 {
    let p = at * f32(n);
    let i = vec3<i32>(floor(p));
    let f = fract(p);
    let u = f * f * f * (f * (f * 6.0 - 15.0) + 10.0);
    let o = vec2<i32>(0, 1);
    let x00 = mix(slope(i, n, f), slope(i + o.yxx, n, f - vec3<f32>(1.0, 0.0, 0.0)), u.x);
    let x10 = mix(slope(i + o.xyx, n, f - vec3<f32>(0.0, 1.0, 0.0)), slope(i + o.yyx, n, f - vec3<f32>(1.0, 1.0, 0.0)), u.x);
    let x01 = mix(slope(i + o.xxy, n, f - vec3<f32>(0.0, 0.0, 1.0)), slope(i + o.yxy, n, f - vec3<f32>(1.0, 0.0, 1.0)), u.x);
    let x11 = mix(slope(i + o.xyy, n, f - vec3<f32>(0.0, 1.0, 1.0)), slope(i + o.yyy, n, f - 1.0), u.x);
    return mix(mix(x00, x10, u.y), mix(x01, x11, u.y), u.z);
}

fn cells_of_cells(at: vec3<f32>, n: i32) -> f32 {
    return cells(at, n) * 0.625 + cells(at, n * 2) * 0.25 + cells(at, n * 4) * 0.125;
}

@compute @workgroup_size(4, 4, 4)
fn make_billows(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = (vec3<f32>(id) + 0.5) / vec3<f32>(textureDimensions(out_noise));
    var wave = 0.0;
    var a = 0.5;
    for (var n = 4; n <= 32; n *= 2) {
        wave += waves(at, n) * a;
        a *= 0.5;
    }
    wave = clamp(wave * 1.1 + 0.5, 0.0, 1.0);
    let round = cells_of_cells(at, 4);
    // Waves, swollen by the round cells they run through.
    let swollen = clamp((wave - (1.0 - round) * 0.55) / (1.0 - (1.0 - round) * 0.55) + round * 0.28, 0.0, 1.0);
    textureStore(out_noise, id, vec4<f32>(swollen, cells_of_cells(at, 8), cells_of_cells(at, 14), wave));
}

@compute @workgroup_size(4, 4, 4)
fn make_wisps(@builtin(global_invocation_id) id: vec3<u32>) {
    let at = (vec3<f32>(id) + 0.5) / vec3<f32>(textureDimensions(out_noise));
    textureStore(out_noise, id, vec4<f32>(cells_of_cells(at, 2), cells_of_cells(at, 3), cells_of_cells(at, 5), 1.0));
}

// --- the field ----------------------------------------------------------------------

fn stretch(v: f32, low: f32) -> f32 {
    return clamp((v - low) / max(1.0 - low, 0.001), 0.0, 1.0);
}

// How thick the cloud is at a place in the field: metres east and south, and height.
fn thick(p: vec3<f32>, fine: bool) -> f32 {
    let h = (p.y - sky.above.w) / (sky.below.w - sky.above.w);
    if h <= 0.0 || h >= 1.0 {
        return 0.0;
    }
    let broad = textureSampleLevel(billows, around, vec3<f32>(p.x / 21000.0, 0.31, p.z / 21000.0), 0.0).a;
    let local = textureSampleLevel(billows, around, vec3<f32>(p.z / 9100.0, 0.77, p.x / 9100.0), 0.0).r;
    let there = clamp((broad * 0.55 + local * 0.45 - (1.0 - sky.sun.w)) / 0.26, 0.0, 1.0);
    if there <= 0.0 {
        return 0.0;
    }
    let n = textureSampleLevel(billows, around, p / 5600.0, 0.0);
    let body = n.r * 0.60 + n.g * 0.27 + n.b * 0.13;
    // Flat below, and the taller the more of it there is.
    let shape = smoothstep(0.0, 0.10, h) * (1.0 - smoothstep(0.18 + 0.45 * there, 0.45 + 0.55 * there, h));
    var d = stretch(body * shape, 0.98 - there * 0.72);
    if d <= 0.0 || !fine {
        return d;
    }
    let w = textureSampleLevel(wisps, around, p / 900.0, 0.0);
    let v = textureSampleLevel(wisps, around, p / 270.0 + 0.37, 0.0);
    let frayed = w.r * 0.42 + w.g * 0.26 + v.r * 0.20 + v.b * 0.12;
    // Torn at the foot, round at the top.
    d = stretch(d, mix(frayed, 1.0 - frayed, clamp(h * 6.0, 0.0, 1.0)) * 0.55);
    // Thin at the foot, dense where the sun reaches.
    return clamp(d * mix(1.1, 2.6, h), 0.0, 1.0);
}

fn forward(c: f32, g: f32) -> f32 {
    return (1.0 - g * g) / pow(1.0 + g * g - 2.0 * g * c, 1.5);
}

// Way from the eye to the sphere at a height, metres.
fn up_to(dy: f32, height: f32) -> f32 {
    let b = EARTH * dy;
    let c = 2.0 * EARTH * height;
    return c / (b + sqrt(b * b + c));
}

// Half a sky on a square.
fn way_of(uv: vec2<f32>) -> vec3<f32> {
    let e = uv * 2.0 - 1.0;
    let p = vec2<f32>(e.x + e.y, e.x - e.y) * 0.5;
    return normalize(vec3<f32>(p.x, 1.0 - abs(p.x) - abs(p.y), p.y));
}

fn place_of(d: vec3<f32>) -> vec2<f32> {
    let p = d.xz / (abs(d.x) + abs(d.y) + abs(d.z));
    return vec2<f32>(p.x + p.y, p.x - p.y) * 0.5 + 0.5;
}

@compute @workgroup_size(8, 8, 1)
fn march(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<u32>(id.x, id.y + u32(sky.work.x));
    let size = u32(sky.work.y);
    if any(pixel >= vec2<u32>(size)) {
        return;
    }
    let d = way_of((vec2<f32>(pixel) + 0.5) / f32(size));
    let near = up_to(d.y, sky.above.w);
    let far = min(up_to(d.y, sky.below.w), near + 9000.0);
    // Nothing is left of clouds right above the horizon.
    let clear = smoothstep(0.012, 0.075, d.y);
    var light = vec3<f32>(0.0);
    var through = 1.0;
    var depth = 0.0;
    var weight = 0.0;
    if clear > 0.0 {
        let c = dot(d, sky.sun.xyz);
        let steps = i32(sky.work.z);
        let step = (far - near) / f32(steps);
        for (var k = 0; k < steps; k++) {
            let t = near + (f32(k) + 0.5) * step;
            let up = t * d.y + t * t * (1.0 - d.y * d.y) / (2.0 * EARTH);
            let p = vec3<f32>(sky.eye.x + d.x * t, up, sky.eye.y + d.z * t);
            let v = thick(p, true);
            if v <= 0.0 {
                continue;
            }
            // How much cloud lies between here and the sun.
            var before = 0.0;
            var s = 0.0;
            var long = 36.0;
            for (var j = 0; j < 6; j++) {
                before += thick(p + sky.sun.xyz * (s + long * 0.5), j < 2) * long;
                s += long;
                long *= 1.75;
            }
            let shade = before * sky.sun_light.w;
            // Light that bounced around inside goes further and in all directions.
            var lit = 0.0;
            var a = 1.0;
            for (var j = 0; j < 3; j++) {
                let phase = mix(forward(c, -0.18 * a), forward(c, 0.78 * a), 0.55);
                lit += a * exp(-shade * a) * phase;
                a *= 0.5;
            }
            let h = clamp((up - sky.above.w) / (sky.below.w - sky.above.w), 0.0, 1.0);
            let open = mix(1.0, 0.62, v) * mix(0.55, 1.0, h);
            let glow = sky.sun_light.rgb * lit + mix(sky.below.rgb, sky.above.rgb, smoothstep(0.0, 0.75, h)) * open;
            let left = exp(-v * sky.sun_light.w * step);
            let part = through * (1.0 - left);
            light += glow * part;
            depth += t * part;
            weight += part;
            through *= left;
            if through < 0.008 {
                through = 0.0;
                break;
            }
        }
    }
    if weight > 0.0 {
        let hidden = 1.0 - exp(-pow(depth / weight / sky.haze.w, 1.4));
        light = mix(light, sky.haze.rgb * (1.0 - through), hidden);
    }
    textureStore(out_map, pixel, vec4<f32>(light * clear, mix(1.0, through, clear)));
}

// Light left of the sun under the clouds, on a square across its way.
@compute @workgroup_size(8, 8, 1)
fn shade(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = vec2<f32>(textureDimensions(out_shade));
    let q = ((vec2<f32>(id.xy) + 0.5) / size - 0.5) * vec2<f32>(-2.0, 2.0);
    let p = vec3<f32>(sky.middle.x, 0.0, sky.middle.y) + (sky.right.xyz * q.x + sky.up.xyz * q.y) * sky.right.w;
    let dy = max(sky.sun.y, 0.05);
    let near = (sky.above.w - p.y) / dy;
    let step = (sky.below.w - sky.above.w) / dy / 28.0;
    var sum = 0.0;
    for (var k = 0; k < 28; k++) {
        sum += thick(p + sky.sun.xyz * (near + (f32(k) + 0.5) * step), false) * step;
    }
    let left = exp(-sum * sky.sun_light.w * 0.35);
    // Its edge is even, so that it can lie next to itself.
    let edge = smoothstep(1.0, 0.86, max(abs(q.x), abs(q.y)));
    textureStore(out_shade, id.xy, vec4<f32>(1.0 - (1.0 - left) * sky.up.w * edge, 0.0, 0.0, 1.0));
}

// --- behind the city ----------------------------------------------------------------

// A map from the time when the camera, or the wind, was somewhere else.
fn seen(map: texture_2d<f32>, d: vec3<f32>, moved: vec2<f32>) -> vec4<f32> {
    let high = mix(sky.above.w, sky.below.w, 0.25);
    let p = d * (high / max(d.y, 0.02)) + vec3<f32>(moved.x, 0.0, moved.y);
    return textureSampleLevel(map, smooth_sampler, place_of(normalize(p)), 0.0);
}

@fragment
fn lay(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = (at.xy - view.viewport.xy) / view.viewport.zw;
    let q = view.world_from_clip * vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), 0.5, 1.0);
    let d = normalize(q.xyz / q.w - view.world_position);
    if d.y < 0.01 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    let c = mix(seen(older, d, sky.moved.xy), seen(newer, d, sky.moved.zw), sky.work.w);
    return vec4<f32>(c.rgb * sky.middle.z * view.exposure, c.a);
}
