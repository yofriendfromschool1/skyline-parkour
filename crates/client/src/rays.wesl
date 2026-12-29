// Light by hardware ray queries.
//
// The city is still drawn into the G-buffer the ordinary way. From there on rays do
// the work: some to the sun for every pixel, one along the mirror direction where a
// surface is smooth, and a few that wander off and bring back what the streets, walls
// and windows around throw onto a surface.
//
// Ray traced light takes one bounce and guesses the rest. Path traced light guesses
// nothing: what arrives at a place is remembered in the world itself, in a table of
// small cells that every ray that ends there reads and adds to. Light goes on from cell
// to cell, picture by picture, and so bounces as often as it likes.
//
// Few rays are noisy rays. What they bring is averaged over time along the motion
// vectors, and then smoothed along surfaces, more where the last pictures disagreed and
// not at all where they did not.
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
import bevy_pbr::render::utils::{rand_f, rand_vec2f};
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
    // Light in the streets where nothing is known; w: 1 where light is path traced.
    ambient: vec4<f32>,
    haze: vec4<f32>,
    // x: rays a pixel for bounced light, y: frames to average, z: 1 to start afresh,
    // w: how rough a surface may be and still mirror
    quality: vec4<f32>,
    // x: rays a pixel to the sun, y: how many strips of neon follow
    more: vec4<f32>,
    // How far to shift the two maps of the clouds; then the share of the newer one, the
    // height they are shifted at, their gain, and whether there are any.
    clouds: vec4<f32>,
    clouds_more: vec4<f32>,
    // From a place in the world to the picture of their shadows.
    shade_x: vec4<f32>,
    shade_y: vec4<f32>,
    // Middle and breadth, half the length along the way they run, light.
    neon_at: array<vec4<f32>, 64>,
    neon_along: array<vec4<f32>, 64>,
    neon: array<vec4<f32>, 64>,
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
@group(1) @binding(9) var blue: texture_2d_array<f32>;
// The table of light in the world: whose cell it is, what came in this picture (red,
// green, blue, how many), the mean of all before, and when it was last asked for.
@group(1) @binding(10) var<storage, read_write> cell_key: array<atomic<u32>>;
@group(1) @binding(11) var<storage, read_write> cell_sum: array<atomic<u32>>;
@group(1) @binding(12) var<storage, read_write> cell_mean: array<vec4<f32>>;
@group(1) @binding(13) var<storage, read_write> cell_seen: array<atomic<u32>>;
@group(1) @binding(14) var clouds_older: texture_2d<f32>;
@group(1) @binding(15) var clouds_newer: texture_2d<f32>;
@group(1) @binding(16) var clouds_shade: texture_2d<f32>;

// What each pass reads and writes; see `rays.rs`.
@group(2) @binding(0) var in_a: texture_2d<f32>;
@group(2) @binding(1) var in_b: texture_2d<f32>;
@group(2) @binding(2) var in_c: texture_2d<f32>;
@group(2) @binding(3) var in_d: texture_2d<f32>;
@group(2) @binding(4) var in_e: texture_2d<f32>;
@group(2) @binding(5) var out_a: texture_storage_2d<rgba16float, write>;
@group(2) @binding(6) var out_b: texture_storage_2d<rgba16float, write>;

// --- the picture so far -------------------------------------------------------------

// Clear coat, which nothing here has, as `viewmodel::HAND` leaves it in the G-buffer.
const HAND = 48.0;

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
    // Hands and gear floating before the eyes, not where the runner's arms are.
    hand: bool,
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
    let coat = u32(round(props.a * 255.0));
    s.hand = abs(props.a * 255.0 - HAND) < 1.5;
    if (coat & 15u) > 7u {
        // Lacquer over paint: what one sees mirrored is on the lacquer.
        s.roughness = f32(coat >> 4u) / 30.0 + 0.02;
        s.metallic *= 0.35;
    }
    let flags = mesh_material_flags_from_deferred_flags(unpack_flags(g.a));
    s.unlit = (flags.y & STANDARD_MATERIAL_FLAGS_UNLIT_BIT) != 0u;
    return s;
}

// Rays from floating hands start past the body, or it would throw shadows on them that
// make no sense. Everything else sees all of the runner, however near.
fn beyond(s: Surface) -> f32 {
    return select(0.0, 1.3, s.hand);
}

fn frame() -> u32 {
    return u32(rays.sky.w);
}

fn traced_all_the_way() -> bool {
    return rays.ambient.w > 0.5;
}

fn seed(pixel: vec2<i32>, salt: u32) -> u32 {
    let p = vec2<u32>(pixel);
    return (p.x * 1973u + p.y * 9277u + frame() * 26699u + salt * 7919u) | 1u;
}

// Numbers that differ as much as possible from those of the neighbours and of the last
// pictures: the same few rays look half as noisy.
fn evenly(pixel: vec2<i32>, salt: u32) -> vec2<f32> {
    let size = vec2<i32>(textureDimensions(blue));
    let layers = i32(textureNumLayers(blue));
    let shift = vec2<i32>(i32(salt) * 37, i32(salt) * 71);
    let v = textureLoad(blue, (pixel + shift) % size, i32(frame()) % layers, 0).rg;
    return fract(v + f32(frame() / u32(layers)) * vec2<f32>(0.754877666, 0.569840291));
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

fn cosine(n: vec3<f32>, r: vec2<f32>) -> vec3<f32> {
    let a = r.x * PI_2;
    let z = 1.0 - 2.0 * r.y;
    let s = sqrt(max(1.0 - z * z, 0.0));
    return normalize(n * 1.0001 + vec3<f32>(cos(a) * s, sin(a) * s, z));
}

// --- what a ray meets ---------------------------------------------------------------

// The same clouds that are laid behind the city; see `clouds.wesl`.
fn clouds_on(map: texture_2d<f32>, d: vec3<f32>, moved: vec2<f32>) -> vec4<f32> {
    let p = d * (rays.clouds_more.y / max(d.y, 0.02)) + vec3<f32>(moved.x, 0.0, moved.y);
    let q = p.xz / (abs(p.x) + abs(p.y) + abs(p.z));
    return textureSampleLevel(map, smooth_sampler, vec2<f32>(q.x + q.y, q.x - q.y) * 0.5 + 0.5, 0.0);
}

fn clouds(d: vec3<f32>) -> vec4<f32> {
    if rays.clouds_more.w == 0.0 || d.y < 0.01 {
        return vec4<f32>(0.0, 0.0, 0.0, 1.0);
    }
    return mix(clouds_on(clouds_older, d, rays.clouds.xy), clouds_on(clouds_newer, d, rays.clouds.zw), rays.clouds_more.x);
}

// What clouds leave of the sunlight at a place.
fn under_clouds(p: vec3<f32>) -> f32 {
    let at = vec2<f32>(dot(p, rays.shade_x.xyz) + rays.shade_x.w, dot(p, rays.shade_y.xyz) + rays.shade_y.w);
    return textureSampleLevel(clouds_shade, smooth_sampler, fract(at), 0.0).r;
}

fn sky(d: vec3<f32>, seen: bool) -> vec3<f32> {
    // Cubemaps are left-handed.
    let k = d * vec3<f32>(1.0, 1.0, -1.0);
    if seen {
        // The disc itself is left to the sun ray.
        let c = clouds(d);
        let open = min(textureSampleLevel(sky_seen, smooth_sampler, k, 0.0).rgb, vec3<f32>(2.5)) * rays.sky.x;
        return (open * c.a + c.rgb * rays.clouds_more.z) * rays.sun_light.w;
    }
    return textureSampleLevel(sky_light, smooth_sampler, k, 0.0).rgb * rays.sky.y * rays.sun_light.w;
}

fn sunlit(p: vec3<f32>, n: vec3<f32>, from_t: f32, r: vec2<f32>) -> f32 {
    if dot(n, rays.sun.xyz) <= 0.0 {
        return 0.0;
    }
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
    // One of the strips of neon that `neon_on` knows, or a panel on a ceiling.
    tube: bool,
    panel: bool,
}

// What marks their material; see `rays::TUBE`.
const TUBE = 0.123;
const PANEL = 0.131;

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
    // Colours of single things travel where rays have no use for tangents.
    m.base = material.base_color * v[0].tangent.rgb;
    if material.base_color_texture_id != TEXTURE_MAP_NONE {
        m.base *= paint(material.base_color_texture_id, uv, spread).rgb;
    }
    m.emissive = material.emissive;
    if material.emissive_texture_id != TEXTURE_MAP_NONE {
        m.emissive *= paint(material.emissive_texture_id, uv, spread).rgb;
    }
    m.roughness = material.perceptual_roughness;
    m.metallic = material.metallic;
    m.panel = abs(material.reflectance - PANEL) < 0.0005;
    m.tube = m.panel || abs(material.reflectance - TUBE) < 0.0005;
    if material.metallic_roughness_texture_id != TEXTURE_MAP_NONE {
        let t = paint(material.metallic_roughness_texture_id, uv, spread);
        m.roughness *= t.g;
        m.metallic *= t.b;
    }
    return m;
}

fn matte_of(m: Met) -> vec3<f32> {
    return m.base * (1.0 - m.metallic * 0.6);
}

// What a met surface gives off by itself and by the sun on it.
fn plain(m: Met, own: vec3<f32>, rng: ptr<function, u32>) -> vec3<f32> {
    let facing = max(dot(m.normal, rays.sun.xyz), 0.0);
    var c = own;
    if facing > 0.0 {
        c += matte_of(m) / PI * rays.sun_light.rgb * under_clouds(m.position) * facing * sunlit(m.position + m.normal * 0.01, m.normal, 0.0, rand_vec2f(rng));
    }
    return c;
}

// Light of the neon around, with variance-reduced stratified throws and firefly clamping
// so streetlamps, headlights, and interior cove lights never strobe while walking slowly.
fn neon_on(p: vec3<f32>, n: vec3<f32>, throws: u32, rng: ptr<function, u32>) -> vec3<f32> {
    let count = u32(rays.more.y);
    if count == 0u {
        return vec3<f32>(0.0);
    }
    var total = 0.0;
    var chosen = 0.0;
    var light = vec3<f32>(0.0);
    var target_point = vec3<f32>(0.0);
    let n_throws = max(throws, 2u);
    for (var k = 0u; k < n_throws; k++) {
        let r = rand_vec2f(rng);
        let stratum = (f32(k) + r.x) / f32(n_throws);
        let i = min(u32(stratum * f32(count)), count - 1u);
        let along = rays.neon_along[i].xyz;
        let q = rays.neon_at[i].xyz + along * (r.y * 2.0 - 1.0);
        let to = q - p;
        let d2 = max(dot(to, to), 0.16);
        let c = rays.neon[i].rgb * rays.neon_at[i].w * length(along) * 2.0 * max(dot(n, to) / sqrt(d2), 0.0) / d2;
        let w = bright(c);
        total += w;
        if w > 0.0 && rand_f(rng) * total < w {
            chosen = w;
            light = c;
            target_point = q;
        }
    }
    if chosen <= 0.0 {
        return vec3<f32>(0.0);
    }
    let to = target_point - p;
    let far = length(to);
    let hit = trace_ray(p + n * 0.01, to / far, 0.0, max(far - 0.25, 0.01), RAY_FLAG_TERMINATE_ON_FIRST_HIT);
    if hit.kind != RAY_QUERY_INTERSECTION_NONE {
        return vec3<f32>(0.0);
    }
    return tame(light * (total / f32(n_throws) / chosen) * f32(count) / PI, 6.0);
}

// Neon met by chance has been counted already whenever nearby emitters are sampled directly.
fn unlit_by_chance(m: Met) -> vec3<f32> {
    return select(m.emissive, vec3<f32>(0.0), m.tube && rays.more.y > 0.0);
}

// --- light remembered in the world --------------------------------------------------

const CELLS = 1048576u;
const NOWHERE = 0xFFFFFFFFu;
// Fixed point, so that many rays can add to a cell at once.
const FINE = 512.0;

fn mix_bits(v: u32) -> u32 {
    let s = v * 747796405u + 2891336453u;
    let w = ((s >> ((s >> 28u) + 4u)) ^ s) * 277803737u;
    return (w >> 22u) ^ w;
}

fn cell_size(p: vec3<f32>) -> f32 {
    let far = distance(p, view.world_position);
    return 0.4 * exp2(clamp(floor(log2(max(far, 1.0) / 9.0)), 0.0, 7.0));
}

struct Cell {
    slot: u32,
    check: u32,
}

// Asked for a little to one side each time, so that the borders of cells do not show.
fn cell_at(p: vec3<f32>, n: vec3<f32>, rng: ptr<function, u32>) -> Cell {
    let r = vec3<f32>(rand_vec2f(rng), rand_f(rng)) - 0.5;
    let size = cell_size(p + (view.world_position - p) * r.x * 0.25);
    let q = p + (r - n * dot(r, n)) * size;
    let at = vec3<i32>(floor(q / size + n * 0.05));
    let a = abs(n);
    var side = select(select(4u, 2u, a.y > a.z), 0u, a.x > a.y && a.x > a.z);
    let along = select(select(n.z, n.y, side == 2u), n.x, side == 0u);
    side += select(0u, 1u, along < 0.0);
    var h = mix_bits(bitcast<u32>(at.x));
    h = mix_bits(h ^ bitcast<u32>(at.y));
    h = mix_bits(h ^ bitcast<u32>(at.z));
    h = mix_bits(h ^ (side + 8u * u32(size * 16.0)));
    return Cell(h % CELLS, max(mix_bits(h ^ 0x9E3779B9u), 1u));
}

fn find(c: Cell) -> u32 {
    for (var k = 0u; k < 8u; k++) {
        let i = (c.slot + k) % CELLS;
        let key = atomicLoad(&cell_key[i]);
        if key == c.check {
            return i;
        }
        if key == 0u {
            return NOWHERE;
        }
    }
    return NOWHERE;
}

// Mean light arriving there from all round, and from how many rays that is known.
fn recall(p: vec3<f32>, n: vec3<f32>, rng: ptr<function, u32>) -> vec4<f32> {
    let i = find(cell_at(p, n, rng));
    if i == NOWHERE {
        return vec4<f32>(0.0);
    }
    atomicStore(&cell_seen[i], frame());
    return cell_mean[i];
}

fn learn(p: vec3<f32>, n: vec3<f32>, light: vec3<f32>, rng: ptr<function, u32>) {
    let c = cell_at(p, n, rng);
    for (var k = 0u; k < 8u; k++) {
        let i = (c.slot + k) % CELLS;
        var key = atomicLoad(&cell_key[i]);
        if key == 0u {
            let claim = atomicCompareExchangeWeak(&cell_key[i], 0u, c.check);
            key = select(claim.old_value, c.check, claim.exchanged);
        }
        if key == c.check {
            let v = vec3<u32>(tame(light, 30.0) * FINE + rand_f(rng));
            atomicAdd(&cell_sum[i * 4u], v.r);
            atomicAdd(&cell_sum[i * 4u + 1u], v.g);
            atomicAdd(&cell_sum[i * 4u + 2u], v.b);
            atomicAdd(&cell_sum[i * 4u + 3u], 1u);
            atomicStore(&cell_seen[i], frame());
            return;
        }
    }
}

// Once a picture: what came in joins the mean, and cells nobody asks for are free again.
@compute @workgroup_size(256, 1, 1)
fn remember(@builtin(global_invocation_id) id: vec3<u32>) {
    let i = id.x;
    if i >= CELLS || atomicLoad(&cell_key[i]) == 0u {
        return;
    }
    let sum = vec3<f32>(f32(atomicExchange(&cell_sum[i * 4u], 0u)), f32(atomicExchange(&cell_sum[i * 4u + 1u], 0u)), f32(atomicExchange(&cell_sum[i * 4u + 2u], 0u))) / FINE;
    let n = f32(atomicExchange(&cell_sum[i * 4u + 3u], 0u));
    let idle = (frame() + 4096u - atomicLoad(&cell_seen[i])) % 4096u;
    if rays.quality.z > 0.5 || idle > 240u {
        cell_mean[i] = vec4<f32>(0.0);
        atomicStore(&cell_key[i], 0u);
        return;
    }
    if n > 0.0 {
        let old = cell_mean[i];
        // Long enough to be calm, short enough to follow a moving shadow.
        let was = min(old.w, 700.0);
        cell_mean[i] = vec4<f32>((old.rgb * was + sum) / (was + n), was + n);
    }
}

// --- what comes back along a ray ----------------------------------------------------

// Light arriving at a place from all round, for the one bounce of ray traced light.
// Where the last picture shows it, what was worked out there is known already.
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
    let g = textureLoad(guide, vec2<i32>(uv * vec2<f32>(textureDimensions(guide))), 0);
    let far = distance(p, view.world_position);
    if abs(g.w - far) > 0.03 * far || dot(g.xyz, n) < 0.7 {
        return guess;
    }
    return textureSampleLevel(history, smooth_sampler, uv, 0.0).rgb;
}

// Light leaving what a ray met, back along the ray. Glass there mirrors in its turn:
// path traced, whatever stands in that direction too, otherwise only the sky.
fn shade(m: Met, d: vec3<f32>, width: f32, rng: ptr<function, u32>, history: texture_2d<f32>, guide: texture_2d<f32>) -> vec3<f32> {
    let whole = traced_all_the_way();
    var c = plain(m, m.emissive, rng);
    if whole {
        let known = recall(m.position, m.normal, rng);
        c += matte_of(m) * select(rays.ambient.rgb * 0.5, known.rgb, known.w > 3.0);
    } else {
        c += matte_of(m) * (around(m.position, m.normal, history, guide) + neon_on(m.position, m.normal, 2u, rng) * 0.65);
    }
    let gloss = 1.0 - smoothstep(0.12, 0.40, m.roughness);
    if gloss > 0.0 {
        let r = reflect(d, m.normal);
        let f = (0.10 + 0.90 * pow(1.0 - clamp(-dot(d, m.normal), 0.0, 1.0), 5.0)) * gloss;
        var there = mix(rays.ambient.rgb * 0.45, sky(r, true), smoothstep(0.05, 0.35, r.y));
        if whole {
            let hit = trace_ray(m.position + m.normal * 0.02, r, 0.0, RAY_T_MAX, RAY_FLAG_NONE);
            if hit.kind == RAY_QUERY_INTERSECTION_NONE {
                there = sky(r, true);
            } else {
                let o = meet(hit, r, width + hit.t * 0.004);
                let known = recall(o.position, o.normal, rng);
                there = plain(o, o.emissive, rng) + matte_of(o) * select(rays.ambient.rgb * 0.5, known.rgb, known.w > 3.0);
            }
        }
        c = mix(c, there, f);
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
    if constants::STRIDE == 0u {
        // For ray reconstruction every pixel has light of its own.
        return pixel;
    }
    let k = frame() % 4u;
    let last = vec2<i32>(textureDimensions(depth)) - 1;
    return min(pixel * 2 + vec2<i32>(i32(k & 1u), i32(k >> 1u) ^ i32(k & 1u)), last);
}

// One bounce, and what is known or guessed where it ends.
fn one_bounce(s: Surface, r: vec2<f32>, rng: ptr<function, u32>, reach: ptr<function, f32>) -> vec3<f32> {
    let p = s.position + s.normal * (0.012 + s.far * 0.0008);
    let d = cosine(s.normal, r);
    let hit = trace_ray(p, d, beyond(s), RAY_T_MAX, RAY_FLAG_NONE);
    // In rooms, the lamps on their ceilings.
    var lamps = vec3<f32>(0.0);
    if rays.more.y > 0.0 {
        lamps = neon_on(p, s.normal, 6u, rng);
    }
    if hit.kind == RAY_QUERY_INTERSECTION_NONE {
        *reach += 60.0;
        return sky(d, false) + lamps;
    }
    *reach += min(hit.t, 60.0);
    // A wide cone: bounced light needs no detail.
    let m = meet(hit, d, hit.t * 0.25);
    return plain(m, unlit_by_chance(m), rng) + matte_of(m) * around(m.position, m.normal, in_a, in_b) + lamps;
}

// As many as there are: from where the first ray ends the table knows the rest, or a
// second ray finds out and tells the table.
fn every_bounce(s: Surface, r: vec2<f32>, rng: ptr<function, u32>, reach: ptr<function, f32>) -> vec3<f32> {
    let p = s.position + s.normal * (0.012 + s.far * 0.0008);
    let d = cosine(s.normal, r);
    let hit = trace_ray(p, d, beyond(s), RAY_T_MAX, RAY_FLAG_NONE);
    var got: vec3<f32>;
    if hit.kind == RAY_QUERY_INTERSECTION_NONE {
        *reach += 60.0;
        got = sky(d, false);
    } else {
        *reach += min(hit.t, 60.0);
        let m = meet(hit, d, hit.t * 0.25);
        let known = recall(m.position, m.normal, rng);
        // In a corner the cells are too coarse to say how dark it is.
        let close = hit.t < cell_size(m.position) * 1.5;
        let unknown = known.w < 8.0;
        var arriving = known.rgb;
        if unknown || close || rand_f(rng) < 0.22 {
            let q = m.position + m.normal * 0.01;
            let e = cosine(m.normal, rand_vec2f(rng));
            let next = trace_ray(q, e, 0.0, RAY_T_MAX, RAY_FLAG_NONE);
            var further: vec3<f32>;
            if next.kind == RAY_QUERY_INTERSECTION_NONE {
                further = sky(e, false);
            } else {
                let o = meet(next, e, next.t * 0.4);
                let there = recall(o.position, o.normal, rng);
                further = plain(o, unlit_by_chance(o), rng) + matte_of(o) * select(rays.ambient.rgb * 0.35, there.rgb, there.w > 3.0);
            }
            further += neon_on(m.position, m.normal, 4u, rng);
            learn(m.position, m.normal, further, rng);
            if unknown || close {
                arriving = further;
            }
        }
        got = plain(m, unlit_by_chance(m), rng) + matte_of(m) * arriving;
    }
    got += neon_on(p, s.normal, 8u, rng);
    if rand_f(rng) < 0.25 && !s.hand {
        learn(s.position, s.normal, got, rng);
    }
    return got;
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
    // Light that has come together over many pictures needs only one more ray to stay so.
    // Whatever is new, or has just come into view, gets all of them.
    let size = vec2<f32>(textureDimensions(out_a));
    let before = (vec2<f32>(texel) + 0.5) / size - textureLoad(motion, full(texel), 0).xy;
    let settled = rays.quality.z < 0.5 && all(before > vec2<f32>(0.0)) && all(before < vec2<f32>(1.0)) && textureLoad(in_a, vec2<i32>(before * vec2<f32>(textureDimensions(in_a))), 0).a > 20.0;
    let count = select(u32(rays.quality.x), 1u, constants::STRIDE == 0u || settled);
    var sum = vec3<f32>(0.0);
    var reach = 0.0;
    for (var k = 0u; k < count; k++) {
        let r = evenly(texel, 1u + k);
        if traced_all_the_way() {
            sum += tame(every_bounce(s, r, &rng, &reach), 6.0);
        } else {
            sum += tame(one_bounce(s, r, &rng, &reach), 4.0);
        }
    }
    let n = f32(count);
    textureStore(out_a, texel, vec4<f32>(sum / n, reach / n));
    textureStore(out_b, texel, vec4<f32>(s.normal, s.far));
}

// in_a: new light, in_b: guide now, in_c: gathered last time, in_d: guide last time,
// in_e: brightness and its square last time.
// out_a: gathered light and over how many frames, out_b: brightness, its square, and how
// much the light there varies.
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
        textureStore(out_b, texel, vec4<f32>(0.0));
        return;
    }
    let fresh = textureLoad(in_a, texel, 0).rgb;
    let pixel = full(texel);
    let uv = (vec2<f32>(pixel) + 0.5) / view.viewport.zw - textureLoad(motion, pixel, 0).xy;
    var old = vec3<f32>(0.0);
    var moments = vec2<f32>(0.0);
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
            moments += textureLoad(in_e, q, 0).xy * w;
            total += w;
        }
        if total > 0.02 {
            old /= total;
            age /= total;
            moments /= total;
        } else {
            age = 0.0;
        }
    }
    // What the neighbours bring now: how much it varies, and the range that what is
    // remembered may keep to.
    var mean = vec3<f32>(0.0);
    var square = vec3<f32>(0.0);
    var count = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let q = clamp(texel + vec2<i32>(x, y), vec2<i32>(0), size - 1);
            let g = textureLoad(in_b, q, 0);
            if g.w == 0.0 || dot(g.xyz, guide.xyz) < 0.8 || abs(g.w - guide.w) > 0.10 * guide.w + 0.1 {
                continue;
            }
            let c = textureLoad(in_a, q, 0).rgb;
            mean += c;
            square += c * c;
            count += 1.0;
        }
    }
    mean /= max(count, 1.0);
    let wide = sqrt(max(square / max(count, 1.0) - mean * mean, vec3<f32>(0.0)));
    if count > 5.0 {
        old = clamp(old, mean - wide * 2.0 - 0.01, mean + wide * 2.0 + 0.01);
    }
    let n = min(age + 1.0, rays.quality.y);
    let light = mix(old, fresh, 1.0 / n);
    let l = bright(fresh);
    moments = mix(moments, vec2<f32>(l, l * l), max(1.0 / n, 0.05));
    let spread = bright(wide);
    var varies = max(moments.y - moments.x * moments.x, 0.0) / max(n, 1.0);
    if n < 6.0 {
        // Too young to know from its own past.
        varies = max(varies, spread * spread / n);
    }
    textureStore(out_a, texel, vec4<f32>(light, n));
    textureStore(out_b, texel, vec4<f32>(moments, varies, 0.0));
}

// in_a: light and how much it varies (on the first round, frames), in_b: guide, in_c: on
// the first round, how much it varies. out_a: light smoothed along surfaces, and how much
// that still varies.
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
    let first = stride == 1;
    var doubt = 0.0;
    var weight = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            let q = clamp(texel + vec2<i32>(x, y), vec2<i32>(0), size - 1);
            let k = select(select(0.25, 0.125, x != 0 || y != 0), 0.0625, x != 0 && y != 0);
            doubt += select(textureLoad(in_a, q, 0).a, textureLoad(in_c, q, 0).z, first) * k;
            weight += k;
        }
    }
    doubt = sqrt(max(doubt / weight, 0.0));
    let level = bright(mid.rgb);
    let own = select(mid.a, textureLoad(in_c, texel, 0).z, first);
    var sum = mid.rgb;
    var varies = own;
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
            let v = textureLoad(in_a, q, 0);
            let kernel = select(0.67, 0.45, x != 0 && y != 0);
            let w = kernel
                * pow(max(dot(g.xyz, guide.xyz), 0.0), 64.0)
                * exp(-off / (0.02 + guide.w * 0.003))
                * exp(-abs(bright(v.rgb) - level) / (4.0 * doubt + level * 0.02 + 0.002));
            sum += v.rgb * w;
            varies += select(v.a, textureLoad(in_c, q, 0).z, first) * w * w;
            total += w;
        }
    }
    textureStore(out_a, texel, vec4<f32>(sum / total, varies / (total * total)));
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
    // Where the last pictures were sure, all lit or all dark, one ray tells whether that
    // still holds. More of them go to the soft edges.
    let before = vec2<i32>(((vec2<f32>(id.xy) + 0.5) / vec2<f32>(textureDimensions(out_a)) - textureLoad(motion, pixel, 0).xy) * vec2<f32>(textureDimensions(in_c)));
    let sure = textureLoad(in_c, before, 0);
    let known = rays.quality.z < 0.5 && all(before >= vec2<i32>(0)) && all(before < vec2<i32>(textureDimensions(in_c))) && sure.z > 5.0 && sure.y <= 0.0;
    // And of those, every other pixel in turn takes the last answer for this one: whatever
    // moves in is met by its neighbours, and makes them all unsure again.
    let believed = known && ((id.x ^ id.y ^ frame()) & 1u) == 0u;
    let tries = select(select(u32(rays.more.x), 1u, known), 0u, believed);
    var sun = select(0.0, 1.0, believed && sure.x > 0.5);
    for (var k = 0u; k < tries; k++) {
        sun += sunlit(p, s.normal, beyond(s), evenly(pixel, 11u + k));
    }
    sun /= f32(max(tries, 1u));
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
    // Trace full-resolution rays on all glass, puddles, wet streets, and glossy metal
    // (a <= 0.12, i.e. roughness <= 0.35); checkerboard only on rougher matte surfaces.
    if rays.more.z > 0.5 && a > 0.12 {
        let faint = bright(paint_of(s).gloss) < 0.08;
        if select((id.x ^ id.y ^ frame()) & 1u, u32(((id.x + 2u * id.y + frame()) & 3u) == 0u), faint) == 0u {
            textureStore(out_a, pixel, vec4<f32>(0.0, 0.0, 0.0, -2.0));
            return;
        }
    }
    var n = s.normal;
    if a > 0.008 {
        let r = evenly(pixel, 23u);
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
    // Sharper mip cone for crisp reflections of cars, signage, interiors, and runners.
    let pixel_angle = 2.0 / (view.clip_from_view[1][1] * view.viewport.w);
    let width = (s.far + hit.t) * pixel_angle * 0.42 + hit.t * a * 0.45;
    let m = meet(hit, d, width);
    let c = shade(m, d, width, &rng, in_a, in_b);
    textureStore(out_a, pixel, vec4<f32>(tame(hazy(c, hit.t), 12.0), min(hit.t, 1000.0)));
}

// Where a pixel was in the last picture, and whether that showed the same surface. The
// guide of the last picture is half the size, which is enough to tell.
fn was_here(pixel: vec2<i32>, size: vec2<i32>, far: f32, normal: vec3<f32>, guide: texture_2d<f32>) -> vec3<f32> {
    let uv = (vec2<f32>(pixel) + 0.5) / vec2<f32>(size) - textureLoad(motion, pixel, 0).xy;
    if rays.quality.z > 0.5 || any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) {
        return vec3<f32>(uv, 0.0);
    }
    let small = vec2<i32>(textureDimensions(guide));
    let at = vec2<i32>(uv * vec2<f32>(small));
    // Along an edge the one texel right there may show the other side of it.
    var same = 0.0;
    for (var k = 0; k < 5; k++) {
        let o = vec2<i32>(select(0, k * 2 - 3, k == 1 || k == 2), select(0, k * 2 - 7, k > 2));
        let g = textureLoad(guide, clamp(at + o, vec2<i32>(0), small - 1), 0);
        same = max(same, f32(abs(g.w - far) < 0.05 * far + 0.08 && dot(g.xyz, normal) > 0.75));
    }
    return vec3<f32>(uv, same);
}

// in_a: sunlight now, in_b: last time, in_c: guide last time.
// out_a: sunlight averaged over time, how much it varies, over how many frames.
//
// A few rays a pixel only say yes or no. The soft edge of a shadow is what many of them
// say on average, over the last pictures here and over the neighbours in the next pass.
//
// out_b: for every tile of eight by eight whether anything in it is unsure.
var<workgroup> unsure: atomic<u32>;

@compute @workgroup_size(8, 8, 1)
fn shadow(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) tile: vec3<u32>, @builtin(local_invocation_index) k: u32) {
    // The engine leaves in shared memory whatever was there.
    if k == 0u {
        atomicStore(&unsure, 0u);
    }
    workgroupBarrier();
    if remember_sun(vec2<i32>(id.xy)) > 0.0 {
        atomicStore(&unsure, 1u);
    }
    workgroupBarrier();
    if k == 0u {
        textureStore(out_b, vec2<i32>(tile.xy), vec4<f32>(f32(atomicLoad(&unsure)), 0.0, 0.0, 0.0));
    }
}

fn remember_sun(pixel: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(out_a));
    if any(pixel >= size) {
        return 0.0;
    }
    let here = textureLoad(in_a, pixel, 0).x;
    let s = surface(pixel);
    if s.far == 0.0 || s.unlit {
        textureStore(out_a, pixel, vec4<f32>(here, 0.0, 0.0, 0.0));
        return 0.0;
    }
    var mean = 0.0;
    var square = 0.0;
    for (var j = 0; j < 25; j++) {
        let v = textureLoad(in_a, clamp(pixel + vec2<i32>(j % 5 - 2, j / 5 - 2), vec2<i32>(0), size - 1), 0).x;
        mean += v;
        square += v * v;
    }
    mean /= 25.0;
    let wide = sqrt(max(square / 25.0 - mean * mean, 0.0));
    let was = was_here(pixel, size, s.far, s.normal, in_c);
    var old = here;
    var second = here * here;
    var age = 0.0;
    if was.z > 0.0 {
        let h = textureSampleLevel(in_b, smooth_sampler, was.xy, 0.0);
        // A shadow that has moved on leaves nothing behind.
        old = clamp(h.x, mean - wide * 0.9 - 0.02, mean + wide * 0.9 + 0.02);
        second = max(h.w, old * old);
        age = h.z;
    }
    let n = min(age + 1.0, 14.0);
    let v = mix(old, here, 1.0 / n);
    second = mix(second, here * here, 1.0 / n);
    var varies = max(second - v * v, 0.0) / n;
    if n < 5.0 {
        varies = max(varies, wide * wide / n);
    }
    // Where the whole neighbourhood agrees there is nothing to smooth.
    let agreed = wide == 0.0 && abs(v - here) < 0.004;
    let left = select(varies, 0.0, agreed);
    // All the way in the sun or out of it, not nearly.
    textureStore(out_a, pixel, vec4<f32>(select(v, here, agreed), left, n, select(second, here * here, agreed)));
    return left;
}

// in_a: sunlight and how much it varies. out_a: the same, smoothed along the surface.
//
// Most of a picture is in the sun or out of it, and nothing there is unsure. Such tiles are
// left alone; the last round hands on what they had at first. in_b: which tiles are unsure,
// in_c: sunlight before the first round.
var<workgroup> need: u32;

@compute @workgroup_size(8, 8, 1)
fn soften(@builtin(global_invocation_id) id: vec3<u32>, @builtin(workgroup_id) tile: vec3<u32>, @builtin(local_invocation_index) k: u32) {
    let pixel = vec2<i32>(id.xy);
    let size = vec2<i32>(textureDimensions(out_a));
    let stride = i32(constants::STRIDE);
    if k == 0u {
        // Two for tiles that are unsure or next to one, one for those they read from.
        var most = 0u;
        let last = vec2<i32>(textureDimensions(in_b)) - 1;
        for (var j = 0; j < 25; j++) {
            let o = vec2<i32>(j % 5 - 2, j / 5 - 2);
            if textureLoad(in_b, clamp(vec2<i32>(tile.xy) + o, vec2<i32>(0), last), 0).x > 0.0 {
                most = max(most, select(1u, 2u, all(abs(o) <= vec2<i32>(1))));
            }
        }
        need = most;
    }
    let work = workgroupUniformLoad(&need);
    if any(pixel >= size) || (work == 0u && stride < 4) {
        return;
    }
    if work < 2u {
        textureStore(out_a, pixel, textureLoad(in_c, pixel, 0));
        return;
    }
    let mid = textureLoad(in_a, pixel, 0);
    var doubt = mid.y * 2.0;
    for (var k = 0; k < 4; k++) {
        let o = vec2<i32>(select(0, k * 2 - 1, k < 2), select(0, k * 2 - 5, k > 1)) * stride;
        doubt += textureLoad(in_a, clamp(pixel + o, vec2<i32>(0), size - 1), 0).y * 0.5;
    }
    let z = textureLoad(depth, pixel, 0);
    if z <= 0.0 || doubt <= 1e-6 {
        textureStore(out_a, pixel, mid);
        return;
    }
    let texel_size = 1.0 / vec2<f32>(size);
    let p = world_at((vec2<f32>(pixel) + 0.5) * texel_size, z);
    let n = octahedral_decode(unpack_24bit_normal(textureLoad(gbuffer, pixel, 0).a));
    let far = distance(p, view.world_position);
    let allow = 3.0 * sqrt(doubt * 0.25) + 0.01;
    var sum = mid.x;
    var varies = mid.y;
    var total = 1.0;
    for (var j = 0; j < 25; j++) {
        let o = vec2<i32>(j % 5 - 2, j / 5 - 2);
        if j == 12 {
            continue;
        }
        let q = pixel + o * stride;
        if any(q < vec2<i32>(0)) || any(q >= size) {
            continue;
        }
        let there = textureLoad(depth, q, 0);
        if there <= 0.0 {
            continue;
        }
        let v = textureLoad(in_a, q, 0);
        let off = abs(dot(world_at((vec2<f32>(q) + 0.5) * texel_size, there) - p, n));
        let near = exp(-f32(dot(o, o)) * 0.32);
        let w = near * exp(-off / (0.012 + far * 0.0016)) * exp(-abs(v.x - mid.x) / allow);
        sum += v.x * w;
        varies += v.y * w * w;
        total += w;
    }
    textureStore(out_a, pixel, vec4<f32>(sum / total, varies / (total * total), mid.z, mid.w));
}

// in_a: mirrored now, in_b: last time, in_c: guide last time.
// out_a: mirrored, averaged over time where the surface is rough; negative in the last
// channel where it is too rough to mirror.
@compute @workgroup_size(8, 8, 1)
fn steady(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<i32>(id.xy);
    let size = vec2<i32>(textureDimensions(out_a));
    if any(pixel >= size) {
        return;
    }
    var now = textureLoad(in_a, pixel, 0);
    if now.a < -1.5 {
        // Not its turn: what the four around it saw.
        var some = vec4<f32>(0.0);
        for (var k = 0; k < 4; k++) {
            let o = vec2<i32>(select(0, k * 2 - 1, k < 2), select(0, k * 2 - 5, k > 1));
            let v = textureLoad(in_a, clamp(pixel + o, vec2<i32>(0), size - 1), 0);
            some += vec4<f32>(v.rgb, 1.0) * f32(v.a > 0.0);
            now.a = max(now.a, v.a);
        }
        now = vec4<f32>(some.rgb / max(some.a, 1.0), now.a);
    }
    let s = surface(pixel);
    if s.far == 0.0 || s.unlit || now.a <= 0.0 {
        textureStore(out_a, pixel, vec4<f32>(0.0, 0.0, 0.0, -1.0));
        return;
    }
    let a = s.roughness * s.roughness;
    // Keep smooth glass, puddles, and wet streets razor-sharp instead of smearing spatially.
    let rough = smoothstep(0.015, 0.10, a);
    // A mirror image sits behind the surface, as far as the thing is in front.
    let image = s.position - s.eye * now.a * (1.0 - smoothstep(0.0, 0.25, a));
    let c = previous.unjittered_clip_from_world * vec4<f32>(image, 1.0);
    let uv = c.xy / c.w * vec2<f32>(0.5, -0.5) + 0.5;
    // Never far from what the neighbours show now.
    var mean = now.rgb;
    var square = now.rgb * now.rgb;
    var smoothed = now.rgb;
    var total = 1.0;
    var count = 1.0;
    let step = select(1, 2, a > 0.02);
    for (var j = 0; j < 9; j++) {
        if j == 4 {
            continue;
        }
        let o = vec2<i32>(j % 3 - 1, j / 3 - 1);
        let v = textureLoad(in_a, clamp(pixel + o * step, vec2<i32>(0), size - 1), 0);
        // Whoever had no ray this time has nothing to say.
        if v.a <= 0.0 {
            continue;
        }
        mean += v.rgb;
        square += v.rgb * v.rgb;
        count += 1.0;
        let w = rough * 0.8;
        smoothed += v.rgb * w;
        total += w;
    }
    mean /= count;
    let wide = sqrt(max(square / count - mean * mean, vec3<f32>(0.0)));
    var age = 0.0;
    var old = vec3<f32>(0.0);
    if rays.quality.z < 0.5 && c.w > 0.0 && all(uv > vec2<f32>(0.0)) && all(uv < vec2<f32>(1.0)) {
        let g = textureLoad(in_c, vec2<i32>(uv * vec2<f32>(textureDimensions(in_c))), 0);
        let h = textureSampleLevel(in_b, smooth_sampler, uv, 0.0);
        if h.a > 0.5 && abs(g.w - s.far) < 0.10 * s.far + 0.2 && dot(g.xyz, s.normal) > 0.8 {
            // On rough ones a few rays are a rough guess themselves.
            let room = wide * mix(0.8, 3.2, rough) + 0.002;
            old = clamp(h.rgb, mean - room, mean + room);
            age = max(h.a, 1.0);
        }
    }
    if age < 5.0 && rough > 0.3 {
        // Just come into view, as in every fast turn: few pictures, so more of them from
        // around, as long as it is the same surface.
        for (var j = 0; j < 12; j++) {
            let r = select(9.0, 5.0, j < 6);
            let turn = f32(j) * (PI_2 / 6.0) + select(0.5, 0.0, j < 6);
            let q = pixel + vec2<i32>(vec2<f32>(cos(turn), sin(turn)) * r);
            if any(q < vec2<i32>(0)) || any(q >= size) {
                continue;
            }
            let g = textureLoad(in_d, q / 2, 0);
            let v = textureLoad(in_a, q, 0);
            if v.a > 0.0 && abs(g.w - s.far) < 0.02 * s.far + 0.05 && dot(g.xyz, s.normal) > 0.95 {
                let w = rough * 0.7 * (1.0 - age / 5.0);
                smoothed += v.rgb * w;
                total += w;
            }
        }
    }
    smoothed /= total;
    // Slow-walking camera stability: raise temporal retain gently when screen motion is small
    // so specular highlights and cove lights stay rock-steady instead of shimmering.
    let motion_len = length(uv - (vec2<f32>(pixel) + 0.5) / vec2<f32>(size));
    let slow_walk = 1.0 - smoothstep(0.002, 0.025, motion_len);
    let base_keep = mix(0.18, 0.92, rough);
    let keep = min(age / (age + 1.0), mix(base_keep, max(base_keep, 0.52), slow_walk));
    textureStore(out_a, pixel, vec4<f32>(mix(smoothed, old, keep), min(age + 1.0, 16.0)));
}

// Bounced light from the half-size texels that lie on the same surface.
fn light_on(s: Surface, pixel: vec2<i32>) -> vec3<f32> {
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
    return select(rays.ambient.rgb, light / total, total > 0.0);
}

// What a surface does with light that comes from where it mirrors, and with all other.
struct Paint {
    gloss: vec3<f32>,
    matte: vec3<f32>,
}

fn paint_of(s: Surface) -> Paint {
    let facing = clamp(dot(s.normal, s.eye), 0.001, 1.0);
    let f0 = mix(vec3<f32>(dielectric(s)), s.base, s.metallic);
    var p: Paint;
    p.gloss = f0 + (max(vec3<f32>(1.0 - s.roughness), f0) - f0) * pow(1.0 - facing, 5.0);
    p.matte = s.base * (1.0 - s.metallic) * (1.0 - bright(p.gloss));
    return p;
}

// The picture at one place, from bounced light, what is mirrored there (none where the
// last channel is not above zero), and which share of the sun it sees.
fn put_together(pixel: vec2<i32>, s: Surface, light: vec3<f32>, m: vec4<f32>, sun: f32) -> vec3<f32> {
    let facing = clamp(dot(s.normal, s.eye), 0.001, 1.0);
    let f0 = mix(vec3<f32>(dielectric(s)), s.base, s.metallic);
    let a = s.roughness * s.roughness;
    let paint = paint_of(s);
    let gloss = paint.gloss;
    let matte = paint.matte;
    var c = s.emissive + matte * light * s.occlusion;

    // The sun: a matte part and a glint.
    let lit = max(dot(s.normal, rays.sun.xyz), 0.0) * clamp(sun, 0.0, 1.0);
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
        c += (matte / PI + min(shine, vec3<f32>(30.0))) * rays.sun_light.rgb * under_clouds(s.position) * lit;
    }
    let direct = textureLoad(in_d, pixel, 0);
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
    let seen = select(light, mix(m.rgb, light, rough), m.a > 0.0);
    c += seen * gloss * mix(1.0, s.occlusion, smoothstep(0.1, 0.5, s.roughness));
    return hazy(c, s.far);
}

// in_a: smoothed light, in_b: guide, in_c: mirrored, in_d: flashes, in_e: sunlight.
// out_a: the picture.
@compute @workgroup_size(8, 8, 1)
fn compose(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<i32>(id.xy);
    if any(pixel >= vec2<i32>(view.viewport.zw)) {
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
    let c = put_together(pixel, s, light_on(s, pixel), textureLoad(in_c, pixel, 0), textureLoad(in_e, pixel, 0).x);
    textureStore(out_a, pixel, vec4<f32>(c, 1.0));
}

// --- for ray reconstruction ---------------------------------------------------------

// NVIDIA's network takes the picture as few rays left it, noise and all, and wants to
// know what the noise lies on.

// in_a: bounced light, for every pixel (path traced) or cleaned at half size, in_b: its
// guide, in_c: mirrored, in_d: sun and flashes. out_a: the picture.
@compute @workgroup_size(8, 8, 1)
fn compose_raw(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<i32>(id.xy);
    if any(pixel >= vec2<i32>(view.viewport.zw)) {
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
    var light: vec3<f32>;
    if traced_all_the_way() {
        light = textureLoad(in_a, pixel, 0).rgb;
    } else {
        light = light_on(s, pixel);
    }
    let c = put_together(pixel, s, light, textureLoad(in_c, pixel, 0), textureLoad(in_d, pixel, 0).x);
    textureStore(out_a, pixel, vec4<f32>(c, 1.0));
}

// out_a: what the surface makes of light from all round, out_b: of what it mirrors.
@compute @workgroup_size(8, 8, 1)
fn paints(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<i32>(id.xy);
    if any(pixel >= vec2<i32>(view.viewport.zw)) {
        return;
    }
    let s = surface(pixel);
    if s.far == 0.0 || s.unlit {
        textureStore(out_a, pixel, vec4<f32>(0.0));
        textureStore(out_b, pixel, vec4<f32>(0.5));
        return;
    }
    let p = paint_of(s);
    textureStore(out_a, pixel, vec4<f32>(p.matte, 0.0));
    textureStore(out_b, pixel, vec4<f32>(p.gloss, 0.0));
}

fn screen(m: mat4x4<f32>, p: vec3<f32>) -> vec2<f32> {
    let c = m * vec4<f32>(p, 1.0);
    return c.xy / c.w * vec2<f32>(0.5, -0.5);
}

// in_a: mirrored, and how far off that is. out_a: normal and roughness, out_b: how what
// is mirrored has moved, which is not how the mirror has.
@compute @workgroup_size(8, 8, 1)
fn ways(@builtin(global_invocation_id) id: vec3<u32>) {
    let pixel = vec2<i32>(id.xy);
    if any(pixel >= vec2<i32>(view.viewport.zw)) {
        return;
    }
    let s = surface(pixel);
    var way = textureLoad(motion, pixel, 0).xy;
    if s.far == 0.0 {
        textureStore(out_a, pixel, vec4<f32>(0.0, 0.0, 1.0, 0.0));
        textureStore(out_b, pixel, vec4<f32>(way, 0.0, 0.0));
        return;
    }
    let off = textureLoad(in_a, pixel, 0).a;
    if off > 0.0 && s.roughness < 0.3 && !s.hand {
        // A mirror image sits behind the surface, as far as the thing is in front.
        let image = s.position - s.eye * off;
        way = screen(view.unjittered_clip_from_world, image) - screen(previous.unjittered_clip_from_world, image);
    }
    textureStore(out_a, pixel, vec4<f32>(s.normal, s.roughness));
    textureStore(out_b, pixel, vec4<f32>(way, 0.0, 0.0));
}
