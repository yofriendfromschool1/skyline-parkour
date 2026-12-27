// Light by hardware ray queries.
//
// The city is still drawn into the G-buffer the ordinary way. From there on rays do
// the work: one to the sun for every pixel, one along the mirror direction where a
// surface is smooth, and a few that wander off and bring back what the streets, walls
// and windows around throw onto a surface. The last are few and therefore noisy, so
// they are gathered at half size, averaged over time along the motion vectors, and
// smoothed along surfaces but never across an edge.
//
// Everything is in the units the camera sees: exposure is applied to light sources,
// never to emissive surfaces, which is how the rest of the renderer has it.

import bevy_solari::scene::bindings::{
    trace_ray, resolve_material, load_vertices, transform_positions,
    geometry_ids, material_ids, materials, transforms, textures, samplers,
    Material, TEXTURE_MAP_NONE, RAY_T_MAX,
};
import bevy_pbr::deferred::types::{unpack_unorm4x8_, unpack_24bit_normal, unpack_flags, mesh_material_flags_from_deferred_flags};
import bevy_pbr::render::pbr_types::STANDARD_MATERIAL_FLAGS_UNLIT_BIT;
import bevy_pbr::render::rgb9e5::rgb9e5_to_vec3_;
import bevy_pbr::prepass::bindings::PreviousViewUniforms;
import bevy_pbr::render::utils::{rand_f, rand_vec2f, sample_cosine_hemisphere};
import bevy_render::utils::octahedral_decode;
import bevy_render::maths::{PI, PI_2, affine3_to_square, orthonormalize};
import bevy_render::view::View;

enable wgpu_ray_query;
enable wgpu_binding_array;

struct Rays {
    // Way to the sun; w: cosine of its half width.
    sun: vec4<f32>,
    // Its light on a surface facing it; w: exposure.
    sun_light: vec4<f32>,
    // x: gain of the sky as seen, y: of the sky as light, z: haze density, w: frame.
    sky: vec4<f32>,
    // Light in the streets where nothing is known; w: bounces.
    ambient: vec4<f32>,
    haze: vec4<f32>,
    // x: rays a pixel for bounced light, y: frames to average, z: 1 to start afresh,
    // w: how rough a surface may be and still mirror
    quality: vec4<f32>,
    // Brief flashes of gear: place and reach, then colour.
    flash_at: array<vec4<f32>, 4>,
    flash: array<vec4<f32>, 4>,
}

@group(1) @binding(0) var gbuffer: texture_2d<u32>;
@group(1) @binding(1) var depth: texture_depth_2d;
@group(1) @binding(2) var motion: texture_2d<f32>;
@group(1) @binding(3) var<uniform> view: View;
@group(1) @binding(4) var<uniform> previous: PreviousViewUniforms;
@group(1) @binding(5) var<uniform> rays: Rays;
@group(1) @binding(6) var sky_seen: texture_cube<f32>;
@group(1) @binding(7) var sky_light: texture_cube<f32>;
@group(1) @binding(8) var smooth_sampler: sampler;

// What each pass reads and writes; see `rays.rs`.
@group(2) @binding(0) var in_a: texture_2d<f32>;
@group(2) @binding(1) var in_b: texture_2d<f32>;
@group(2) @binding(2) var in_c: texture_2d<f32>;
@group(2) @binding(3) var in_d: texture_2d<f32>;
@group(2) @binding(4) var out_a: texture_storage_2d<rgba16float, write>;
@group(2) @binding(5) var out_b: texture_storage_2d<rgba16float, write>;

// --- the picture so far -------------------------------------------------------------

struct Surface {
    position: vec3<f32>,
    // Metres from the eye. Zero is sky.
    far: f32,
    normal: vec3<f32>,
    // Towards the eye.
    eye: vec3<f32>,
    base: vec3<f32>,
    roughness: f32,
    metallic: f32,
    reflectance: f32,
    occlusion: f32,
    emissive: vec3<f32>,
    unlit: bool,
}

fn world_at(uv: vec2<f32>, z: f32) -> vec3<f32> {
    let p = view.world_from_clip * vec4<f32>(uv * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0), z, 1.0);
    return p.xyz / p.w;
}

// Unit vector from the eye through a point of the picture.
fn look_through(uv: vec2<f32>) -> vec3<f32> {
    return normalize(world_at(uv, 0.5) - view.world_position);
}

fn surface(pixel: vec2<i32>) -> Surface {
    var s: Surface;
    let z = textureLoad(depth, pixel, 0);
    if z <= 0.0 {
        return s;
    }
    let g = textureLoad(gbuffer, pixel, 0);
    let uv = (vec2<f32>(pixel) + 0.5) / view.viewport.zw;
    s.position = world_at(uv, z);
    let to_eye = view.world_position - s.position;
    s.far = length(to_eye);
    s.eye = to_eye / s.far;
    s.normal = octahedral_decode(unpack_24bit_normal(g.a));
    let base = unpack_unorm4x8_(g.r);
    s.base = pow(base.rgb, vec3<f32>(2.2));
    s.roughness = base.a;
    s.emissive = rgb9e5_to_vec3_(g.g);
    let props = unpack_unorm4x8_(g.b);
    s.reflectance = props.r;
    s.metallic = props.g;
    s.occlusion = props.b;
    let flags = mesh_material_flags_from_deferred_flags(unpack_flags(g.a));
    s.unlit = (flags.y & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u;
    return s;
}

// Hands and gear right before the eyes are not where the runner's arms are. Rays from
// them start past the body, or it would throw shadows on them that make no sense.
fn beyond(s: Surface) -> f32 {
    return select(0.0, 1.3, s.far < 0.95);
}

fn seed(pixel: vec2<i32>, salt: u32) -> u32 {
    let p = vec2<u32>(pixel);
    return (p.x * 1973u + p.y * 9277u + u32(rays.sky.w) * 26699u + salt * 7919u) | 1u;
}

fn bright(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// A single lucky ray must not outshine everything around it.
fn tame(c: vec3<f32>, limit: f32) -> vec3<f32> {
    let safe = select(vec3<f32>(0.0), c, c == c);
    let l = bright(safe);
    return safe * min(1.0, limit / max(l, 1e-4));
}

// --- what a ray meets ---------------------------------------------------------------

fn sky(d: vec3<f32>, seen: bool) -> vec3<f32> {
    // Cubemaps are left-handed.
    let k = d * vec3<f32>(1.0, 1.0, -1.0);
    if seen {
        // The disc itself is left to the sun ray.
        return min(textureSampleLevel(sky_seen, smooth_sampler, k, 0.0).rgb, vec3<f32>(2.5)) * rays.sky.x * rays.sun_light.w;
    }
    return textureSampleLevel(sky_light, smooth_sampler, k, 0.0).rgb * rays.sky.y * rays.sun_light.w;
}

fn sunlit(p: vec3<f32>, n: vec3<f32>, from_t: f32, rng: ptr<function, u32>) -> f32 {
    if dot(n, rays.sun.xyz) <= 0.0 {
        return 0.0;
    }
    let r = rand_vec2f(rng);
    let c = 1.0 - r.x * (1.0 - rays.sun.w);
    let s = sqrt(max(1.0 - c * c, 0.0));
    let d = orthonormalize(rays.sun.xyz) * vec3<f32>(cos(r.y * PI_2) * s, sin(r.y * PI_2) * s, c);
    let hit = trace_ray(p, d, from_t, RAY_T_MAX, RAY_FLAG_TERMINATE_ON_FIRST_HIT);
    return f32(hit.kind == RAY_QUERY_INTERSECTION_NONE);
}

fn paint(id: u32, uv: vec2<f32>, spread: f32) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(textures[id]));
    return textureSampleLevel(textures[id], samplers[id], uv, log2(max(spread * max(size.x, size.y), 1.0)));
}

struct Met {
    position: vec3<f32>,
    normal: vec3<f32>,
    base: vec3<f32>,
    emissive: vec3<f32>,
    roughness: f32,
    metallic: f32,
}

// `width` is how wide the ray has become by the time it gets there: textures are read
// as coarse as that, or far walls would glitter.
fn meet(hit: RayIntersection, d: vec3<f32>, width: f32) -> Met {
    let id = hit.instance_custom_data;
    let material = materials[material_ids[id]];
    let v = load_vertices(geometry_ids[id], hit.primitive_index);
    let transform = affine3_to_square(transforms[id]);
    let w = transform_positions(transform, v);
    let b = vec3<f32>(1.0 - hit.barycentrics.x - hit.barycentrics.y, hit.barycentrics);
    var m: Met;
    m.position = w[0] * b.x + w[1] * b.y + w[2] * b.z;
    let turn = mat3x3<f32>(transform[0].xyz, transform[1].xyz, transform[2].xyz);
    m.normal = normalize(turn * (v[0].normal * b.x + v[1].normal * b.y + v[2].normal * b.z));
    if dot(m.normal, d) > 0.0 {
        m.normal = -m.normal;
    }
    let uv = v[0].uv * b.x + v[1].uv * b.y + v[2].uv * b.z;
    // Texture lengths to a metre here.
    let across = length(cross(w[1] - w[0], w[2] - w[0]));
    let e = v[1].uv - v[0].uv;
    let f = v[2].uv - v[0].uv;
    let scale = sqrt(abs(e.x * f.y - e.y * f.x) / max(across, 1e-8));
    let spread = scale * width / max(abs(dot(m.normal, d)), 0.15);
    m.base = material.base_color;
    if material.base_color_texture_id != TEXTURE_MAP_NONE {
        m.base *= paint(material.base_color_texture_id, uv, spread).rgb;
    }
    m.emissive = material.emissive;
    if material.emissive_texture_id != TEXTURE_MAP_NONE {
        m.emissive *= paint(material.emissive_texture_id, uv, spread).rgb;
    }
    m.roughness = material.perceptual_roughness;
    m.metallic = material.metallic;
    if material.metallic_roughness_texture_id != TEXTURE_MAP_NONE {
        let t = paint(material.metallic_roughness_texture_id, uv, spread);
        m.roughness *= t.g;
        m.metallic *= t.b;
    }
    return m;
}

// Light arriving at a place from all round. Where the last picture shows it, what was
// worked out there is known already, all its own bounces included.
fn around(p: vec3<f32>, n: vec3<f32>, history: texture_2d<f32>, guide: texture_2d<f32>) -> vec3<f32> {
    let guess = rays.ambient.rgb * (0.75 + 0.45 * n.y);
    if rays.quality.z > 0.5 {
        return guess;
    }
    let c = previous.unjittered_clip_from_world * vec4<f32>(p, 1.0);
    if c.w <= 0.0 {
        return guess;
    }
    let uv = c.xy / c.w * vec2<f32>(0.5, -0.5) + 0.5;
    if any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        return guess;
    }
    let at = vec2<i32>(uv * vec2<f32>(textureDimensions(guide)));
    let g = textureLoad(guide, at, 0);
    let far = distance(p, view.world_position);
    if abs(g.w - far) > 0.03 * far || dot(g.xyz, n) < 0.7 {
        return guess;
    }
    return textureLoad(history, at, 0).rgb;
}

// Light leaving what a ray met, back along the ray.
fn shade(m: Met, d: vec3<f32>, rng: ptr<function, u32>, history: texture_2d<f32>, guide: texture_2d<f32>) -> vec3<f32> {
    let p = m.position + m.normal * 0.01;
    let colour = m.base * (1.0 - m.metallic * 0.6);
    let facing = max(dot(m.normal, rays.sun.xyz), 0.0);
    var c = m.emissive + colour * around(m.position, m.normal, history, guide);
    if facing > 0.0 {
        c += colour / PI * rays.sun_light.rgb * facing * sunlit(p, m.normal, 0.0, rng);
    }
    // Glass seen in glass: the sky again, or the houses across.
    let gloss = 1.0 - smoothstep(0.12, 0.40, m.roughness);
    if gloss > 0.0 {
        let r = reflect(d, m.normal);
        let f = 0.10 + 0.90 * pow(1.0 - clamp(-dot(d, m.normal), 0.0, 1.0), 5.0);
        let there = mix(rays.ambient.rgb * 0.45, sky(r, true), smoothstep(0.05, 0.35, r.y));
        c = mix(c, there, f * gloss);
    }
    return c;
}

fn hazy(c: vec3<f32>, far: f32) -> vec3<f32> {
    let k = far * rays.sky.z;
    return mix(rays.haze.rgb, c, exp(-k * k));
}

// --- bounced light, at half size ----------------------------------------------------

// Every frame looks at another one of the four pixels a texel stands for.
fn full(pixel: vec2<i32>) -> vec2<i32> {
    let k = u32(rays.sky.w) % 4u;
    let last = vec2<i32>(textureDimensions(depth)) - 1;
    return min(pixel * 2 + vec2<i32>(i32(k & 1u), i32(k >> 1u) ^ i32(k & 1u)), last);
}

// in_a: gathered light last time, in_b: guide last time.
// out_a: light and how far it came, out_b: guide.
@compute @workgroup_size(8, 8, 1)
fn scatter(@builtin(global_invocation_id) id: vec3<u32>) {
    let texel = vec2<i32>(id.xy);
    if any(texel >= vec2<i32>(textureDimensions(out_a))) {
        return;
    }
    let s = surface(full(texel));
    if s.far == 0.0 || s.unlit {
        textureStore(out_a, texel, vec4<f32>(0.0));
        textureStore(out_b, texel, vec4<f32>(0.0));
        return;
    }
    var rng = seed(texel, 1u);
    let count = u32(rays.quality.x);
    let bounces = u32(rays.ambient.w);
    var sum = vec3<f32>(0.0);
    var reach = 0.0;
    for (var k = 0u; k < count; k++) {
        var p = s.position + s.normal * (0.012 + s.far * 0.0008);
        var n = s.normal;
        var through = vec3<f32>(1.0);
        var got = vec3<f32>(0.0);
        for (var b = 0u; b < bounces; b++) {
            let d = sample_cosine_hemisphere(n, &rng);
            let hit = trace_ray(p, d, select(0.0, beyond(s), b == 0u), RAY_T_MAX, RAY_FLAG_NONE);
            if hit.kind == RAY_QUERY_INTERSECTION_NONE {
                got += through * sky(d, false);
                reach += select(0.0, 60.0, b == 0u);
                break;
            }
            // A wide cone: bounced light needs no detail.
            let m = meet(hit, d, hit.t * 0.25);
            reach += select(0.0, min(hit.t, 60.0), b == 0u);
            if b + 1u == bounces {
                got += through * shade(m, d, &rng, in_a, in_b);
                break;
            }
            // Go on from here: its own light now, the rest by the next ray.
            let colour = m.base * (1.0 - m.metallic * 0.6);
            let facing = max(dot(m.normal, rays.sun.xyz), 0.0);
            let q = m.position + m.normal * 0.01;
            got += through * m.emissive;
            if facing > 0.0 {
                got += through * colour / PI * rays.sun_light.rgb * facing * sunlit(q, m.normal, 0.0, &rng);
            }
            through *= colour;
            p = q;
            n = m.normal;
        }
        sum += tame(got, 5.0);
    }
    let n = f32(count);
    textureStore(out_a, texel, vec4<f32>(sum / n, reach / n));
    textureStore(out_b, texel, vec4<f32>(s.normal, s.far));
}

// in_a: new light, in_b: guide now, in_c: gathered last time, in_d: guide last time.
// out_a: gathered light and over how many frames.
@compute @workgroup_size(8, 8, 1)
fn gather(@builtin(global_invocation_id) id: vec3<u32>) {
    let texel = vec2<i32>(id.xy);
    let size = vec2<i32>(textureDimensions(out_a));
    if any(texel >= size) {
        return;
    }
    let guide = textureLoad(in_b, texel, 0);
    if guide.w == 0.0 {
        textureStore(out_a, texel, vec4<f32>(0.0));
        return;
    }
    let fresh = textureLoad(in_a, texel, 0).rgb;
    let pixel = full(texel);
    let uv = (vec2<f32>(pixel) + 0.5) / view.viewport.zw - textureLoad(motion, pixel, 0).xy;
    var old = vec3<f32>(0.0);
    var age = 0.0;
    if rays.quality.z < 0.5 && all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)) {
        // The four texels round where this place was, those that showed the same thing.
        let at = uv * vec2<f32>(size) - 0.5;
        let base = vec2<i32>(floor(at));
        let f = at - floor(at);
        var total = 0.0;
        for (var k = 0; k < 4; k++) {
            let o = vec2<i32>(k & 1, k >> 1);
            let q = clamp(base + o, vec2<i32>(0), size - 1);
            let g = textureLoad(in_d, q, 0);
            let same = f32(g.w > 0.0 && abs(g.w - guide.w) < 0.06 * guide.w + 0.10 && dot(g.xyz, guide.xyz) > 0.85);
            let w = select(1.0 - f.x, f.x, o.x == 1) * select(1.0 - f.y, f.y, o.y == 1) * same;
            let h = textureLoad(in_c, q, 0);
            old += h.rgb * w;
            age += h.a * w;
            total += w;
        }
        if total > 0.02 {
            old /= total;
            age /= total;
        } else {
            age = 0.0;
        }
    }
    let n = min(age + 1.0, rays.quality.y);
    textureStore(out_a, texel, vec4<f32>(mix(old, fresh, 1.0 / n), n));
}

// in_a: light, in_b: guide. out_a: light, smoothed along surfaces.
@compute @workgroup_size(8, 8, 1)
fn settle(@builtin(global_invocation_id) id: vec3<u32>) {
    let texel = vec2<i32>(id.xy);
    let size = vec2<i32>(textureDimensions(out_a));
    if any(texel >= size) {
        return;
    }
    let guide = textureLoad(in_b, texel, 0);
    let mid = textureLoad(in_a, texel, 0);
    if guide.w == 0.0 {
        textureStore(out_a, texel, mid);
        return;
    }
    let texel_size = 1.0 / vec2<f32>(size);
    let p = view.world_position + look_through((vec2<f32>(texel) + 0.5) * texel_size) * guide.w;
    let stride = i32(constants::STRIDE);
    // Whatever has been averaged for long needs little more.
    let doubt = 1.0 / sqrt(max(mid.a, 1.0));
    let level = bright(mid.rgb);
    var sum = mid.rgb;
    var total = 1.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            if x == 0 && y == 0 {
                continue;
            }
            let q = texel + vec2<i32>(x, y) * stride;
            if any(q < vec2<i32>(0)) || any(q >= size) {
                continue;
            }
            let g = textureLoad(in_b, q, 0);
            if g.w == 0.0 {
                continue;
            }
            let there = view.world_position + look_through((vec2<f32>(q) + 0.5) * texel_size) * g.w;
            let off = abs(dot(there - p, guide.xyz));
            let c = textureLoad(in_a, q, 0).rgb;
            let kernel = select(0.6, 0.36, x != 0 && y != 0);
            let w = kernel
                * pow(max(dot(g.xyz, guide.xyz), 0.0), 48.0)
                * exp(-off / (0.03 + guide.w * 0.004))
                * exp(-abs(bright(c) - level) / (level * (0.25 + 3.0 * doubt) + 0.004));
            sum += c * w;
            total += w;
        }
    }
    textureStore(out_a, texel, vec4<f32>(sum / total, mid.a));
}

// --- mirrors and the sun, at full size ----------------------------------------------

fn dielectric(s: Surface) -> f32 {
    return 0.16 * s.reflectance * s.reflectance;
}

// in_a: gathered light, in_b: guide.
// out_a: what the surface mirrors and how far off it is, out_b: x sunlight, y flashes.
@compute @workgroup_size(8, 8, 1)
fn mirror(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<i32>(id.xy);
    if any(pixel >= vec2<i32>(textureDimensions(out_a))) {
        return;
    }
    let s = surface(pixel);
    if s.far == 0.0 || s.unlit {
        textureStore(out_a, pixel, vec4<f32>(0.0));
        textureStore(out_b, pixel, vec4<f32>(0.0));
        return;
    }
    var rng = seed(pixel, 5u);
    let p = s.position + s.normal * (0.010 + s.far * 0.0006);
    let sun = sunlit(p, s.normal, beyond(s), &rng);
    var flashes = 0.0;
    for (var k = 0; k < 4; k++) {
        let l = rays.flash_at[k];
        if l.w > 0.0 {
            let to = l.xyz - p;
            let far = length(to);
            if far < l.w && dot(to, s.normal) > 0.0 {
                let hit = trace_ray(p, to / far, 0.0, far - 0.25, RAY_FLAG_TERMINATE_ON_FIRST_HIT);
                flashes += f32(1 << u32(k)) * f32(hit.kind == RAY_QUERY_INTERSECTION_NONE);
            }
        }
    }
    textureStore(out_b, pixel, vec4<f32>(sun, flashes, 0.0, 0.0));

    if s.roughness > rays.quality.w {
        textureStore(out_a, pixel, vec4<f32>(0.0, 0.0, 0.0, -1.0));
        return;
    }
    // A little off the true mirror direction, the more so the rougher.
    let a = s.roughness * s.roughness;
    var n = s.normal;
    if a > 0.004 {
        let r = rand_vec2f(&rng);
        let c = sqrt((1.0 - r.x) / (1.0 + (a * a - 1.0) * r.x));
        let t = sqrt(max(1.0 - c * c, 0.0));
        n = orthonormalize(s.normal) * vec3<f32>(cos(r.y * PI_2) * t, sin(r.y * PI_2) * t, c);
    }
    var d = reflect(-s.eye, n);
    let below = dot(d, s.normal);
    if below < 0.02 {
        d = normalize(d + s.normal * (0.02 - below));
    }
    let hit = trace_ray(p, d, beyond(s), RAY_T_MAX, RAY_FLAG_NONE);
    if hit.kind == RAY_QUERY_INTERSECTION_NONE {
        textureStore(out_a, pixel, vec4<f32>(sky(d, true), 1000.0));
        return;
    }
    // One pixel wide at the surface, and wider from there on.
    let pixel_angle = 2.0 / (view.clip_from_view[1][1] * view.viewport.w);
    let m = meet(hit, d, (s.far + hit.t) * pixel_angle + hit.t * a * 0.6);
    let c = shade(m, d, &rng, in_a, in_b);
    textureStore(out_a, pixel, vec4<f32>(tame(hazy(c, hit.t), 24.0), min(hit.t, 1000.0)));
}

// One ray a pixel says yes or no; the soft edge of a shadow is what many of them say
// on average, over the neighbours and the last few pictures.
fn steady_sun(pixel: vec2<i32>, size: vec2<i32>, s: Surface) -> f32 {
    var low = 1.0;
    var high = 0.0;
    var sum = 0.0;
    var total = 0.0;
    for (var j = 0; j < 25; j++) {
        let o = vec2<i32>(j % 5 - 2, j / 5 - 2);
        let q = clamp(pixel + o, vec2<i32>(0), size - 1);
        let v = textureLoad(in_d, q, 0).x;
        low = min(low, v);
        high = max(high, v);
        let w = 1.0 / (1.0 + f32(dot(o, o)));
        sum += v * w;
        total += w;
    }
    let here = textureLoad(in_d, pixel, 0).x;
    if low == high {
        return here;
    }
    let mean = sum / total;
    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(size) - textureLoad(motion, pixel, 0).xy;
    if rays.quality.z > 0.5 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        return mean;
    }
    let g = textureLoad(in_c, vec2<i32>(uv * vec2<f32>(textureDimensions(in_c))), 0);
    if abs(g.w - s.far) > 0.05 * s.far + 0.1 {
        return mean;
    }
    let was = textureLoad(in_b, vec2<i32>(uv * vec2<f32>(size)), 0).a;
    // Hard edges stay where they are now, soft ones may remember.
    return mix(mean, clamp(was - select(0.0, 2.0, was >= 2.0), max(mean - 0.35, 0.0), min(mean + 0.35, 1.0)), 0.90);
}

// in_a: mirrored now, in_b: last time, in_c: guide last time, in_d: sun now.
// out_a: mirrored, averaged over time where the surface is rough, and in the last
// channel the sun, plus two where the surface is too rough to mirror.
@compute @workgroup_size(8, 8, 1)
fn steady(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<i32>(id.xy);
    let size = vec2<i32>(textureDimensions(out_a));
    if any(pixel >= size) {
        return;
    }
    let now = textureLoad(in_a, pixel, 0);
    let s = surface(pixel);
    if s.far == 0.0 || s.unlit {
        textureStore(out_a, pixel, vec4<f32>(0.0));
        return;
    }
    let sun = steady_sun(pixel, size, s);
    if now.a <= 0.0 {
        textureStore(out_a, pixel, vec4<f32>(0.0, 0.0, 0.0, sun + 2.0));
        return;
    }
    let a = s.roughness * s.roughness;
    // A mirror image sits behind the surface, as far as the thing is in front.
    let image = s.position - s.eye * now.a * (1.0 - smoothstep(0.0, 0.25, a));
    let c = previous.unjittered_clip_from_world * vec4<f32>(image, 1.0);
    let uv = c.xy / c.w * vec2<f32>(0.5, -0.5) + 0.5;
    var keep = 0.0;
    var old = vec3<f32>(0.0);
    // Never far from what the neighbours show now.
    var low = now.rgb;
    var high = now.rgb;
    var mean = now.rgb;
    for (var j = 0; j < 9; j++) {
        if j == 4 {
            continue;
        }
        let o = vec2<i32>(j % 3 - 1, j / 3 - 1);
        let q = textureLoad(in_a, clamp(pixel + o * select(1, 2, a > 0.02), vec2<i32>(0), size - 1), 0);
        if q.a > 0.0 {
            low = min(low, q.rgb);
            high = max(high, q.rgb);
        }
        mean += select(now.rgb, q.rgb, q.a > 0.0);
    }
    mean /= 9.0;
    if rays.quality.z < 0.5 && c.w > 0.0 && all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)) {
        let g = textureLoad(in_c, vec2<i32>(uv * vec2<f32>(textureDimensions(in_c))), 0);
        if abs(g.w - s.far) < 0.10 * s.far + 0.2 && dot(g.xyz, s.normal) > 0.8 {
            old = clamp(textureSampleLevel(in_b, smooth_sampler, uv, 0.0).rgb, low, high);
            keep = mix(0.55, 0.93, smoothstep(0.002, 0.05, a));
        }
    }
    let fresh = mix(now.rgb, mean, smoothstep(0.01, 0.10, a) * 0.6);
    textureStore(out_a, pixel, vec4<f32>(mix(fresh, old, keep), sun));
}

// in_a: smoothed light, in_b: guide, in_c: mirrored and the sun, in_d: flashes.
// out_a: the picture.
@compute @workgroup_size(8, 8, 1)
fn compose(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<i32>(id.xy);
    let whole = vec2<i32>(view.viewport.zw);
    if any(pixel >= whole) {
        return;
    }
    let s = surface(pixel);
    if s.far == 0.0 {
        return;
    }
    if s.unlit {
        textureStore(out_a, pixel, vec4<f32>(s.emissive, 1.0));
        return;
    }
    // Bounced light from the half-size texels that lie on the same surface.
    let size = vec2<i32>(textureDimensions(in_a));
    let at = (vec2<f32>(pixel) + 0.5) * 0.5 - 0.5;
    let base = vec2<i32>(floor(at));
    let f = at - floor(at);
    let texel_size = 1.0 / vec2<f32>(size);
    var light = vec3<f32>(0.0);
    var total = 0.0;
    for (var k = 0; k < 9; k++) {
        let o = vec2<i32>(k % 3, k / 3) - vec2<i32>(select(1, 0, f.x > 0.5), select(1, 0, f.y > 0.5));
        let q = clamp(base + o, vec2<i32>(0), size - 1);
        let g = textureLoad(in_b, q, 0);
        if g.w == 0.0 {
            continue;
        }
        let there = view.world_position + look_through((vec2<f32>(q) + 0.5) * texel_size) * g.w;
        let off = abs(dot(there - s.position, s.normal));
        let r = vec2<f32>(q) - at;
        let w = exp(-dot(r, r) * 0.9) * pow(max(dot(g.xyz, s.normal), 0.0), 16.0) * exp(-off / (0.02 + s.far * 0.004)) + 1e-5;
        light += textureLoad(in_a, q, 0).rgb * w;
        total += w;
    }
    light = select(rays.ambient.rgb, light / total, total > 0.0);

    let facing = clamp(dot(s.normal, s.eye), 0.001, 1.0);
    let f0 = mix(vec3<f32>(dielectric(s)), s.base, s.metallic);
    let grazing = pow(1.0 - facing, 5.0);
    let a = s.roughness * s.roughness;
    let gloss = f0 + (max(vec3<f32>(1.0 - s.roughness), f0) - f0) * grazing;
    let matte = s.base * (1.0 - s.metallic) * (1.0 - bright(gloss));
    var c = s.emissive + matte * light * s.occlusion;

    // The sun: a matte part and a glint.
    let direct = textureLoad(in_d, pixel, 0);
    let m = textureLoad(in_c, pixel, 0);
    let lit = max(dot(s.normal, rays.sun.xyz), 0.0) * (m.a - select(0.0, 2.0, m.a >= 2.0));
    if lit > 0.0 {
        let h = normalize(rays.sun.xyz + s.eye);
        let nh = max(dot(s.normal, h), 0.0);
        let vh = max(dot(s.eye, h), 0.0);
        let a2 = max(a * a, 2e-5);
        let q = nh * nh * (a2 - 1.0) + 1.0;
        let spread = a2 / (PI * q * q);
        let nl = max(dot(s.normal, rays.sun.xyz), 0.001);
        let mask = 0.5 / mix(2.0 * nl * facing, nl + facing, max(a, 0.02));
        let shine = (f0 + (1.0 - f0) * pow(1.0 - vh, 5.0)) * spread * mask;
        c += (matte / PI + min(shine, vec3<f32>(30.0))) * rays.sun_light.rgb * lit;
    }
    for (var k = 0; k < 4; k++) {
        let l = rays.flash_at[k];
        if l.w > 0.0 && (u32(direct.y) & (1u << u32(k))) != 0u {
            let to = l.xyz - s.position;
            let d2 = dot(to, to);
            let edge = clamp(1.0 - d2 * d2 / (l.w * l.w * l.w * l.w), 0.0, 1.0);
            c += matte / PI * rays.flash[k].rgb * max(dot(to, s.normal), 0.0) / sqrt(d2) * edge * edge / max(d2, 0.05);
        }
    }

    // What it mirrors. Too rough for a ray of its own, it has the light from around.
    let rough = smoothstep(rays.quality.w - 0.12, rays.quality.w, s.roughness);
    let seen = select(mix(m.rgb, light, rough), light, m.a >= 2.0);
    c += seen * gloss * mix(1.0, s.occlusion, smoothstep(0.1, 0.5, s.roughness));

    textureStore(out_a, pixel, vec4<f32>(hazy(c, s.far), 1.0));
}
