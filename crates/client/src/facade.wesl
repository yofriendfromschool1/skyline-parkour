// Rooms behind the windows.
//
// Extends the standard PBR shader for building facades. Where the texture marks
// glass, the view ray is followed into a box-shaped room behind the pane, so
// ceilings, walls and furniture shift with parallax. Far away, where a window is
// only a few pixels, the plain texture takes over.

import bevy_pbr::render::{
    forward_io::{VertexOutput, FragmentOutput},
    pbr_fragment::pbr_input_from_standard_material,
    pbr_functions::{alpha_discard, apply_pbr_lighting, main_pass_post_lighting_processing},
};

struct Rooms {
    // x: brightness of lit rooms, y: daylight reaching unlit ones,
    // z: mip level at which one window is one texel, w: unused
    power: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(100) var glow_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(101) var glow_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(102) var orm_texture: texture_2d<f32>;
@group(constants::MATERIAL_BIND_GROUP) @binding(103) var orm_sampler: sampler;
@group(constants::MATERIAL_BIND_GROUP) @binding(104) var<uniform> rooms: Rooms;

const CELLS: f32 = 8.0;
// Room size in metres: a window bay, a storey, and depth.
const ROOM: vec3<f32> = vec3<f32>(3.2, 3.5, 4.4);

fn hash(p: vec2<f32>) -> f32 {
    let q = fract(p * vec2<f32>(0.1031, 0.1030));
    let r = q + dot(q, q.yx + 33.33);
    return fract((r.x + r.y) * r.x * 7.13);
}

// Light seen through the pane along `d`, entering the room at `p`.
fn room(p: vec3<f32>, d: vec3<f32>, id: vec2<f32>, lamp: vec3<f32>, lit: f32) -> vec3<f32> {
    let safe = select(d, vec3<f32>(1e-4), abs(d) < vec3<f32>(1e-4));
    let far = select(vec3<f32>(0.0), ROOM, safe > vec3<f32>(0.0));
    let t3 = (far - p) / safe;
    var t = min(t3.x, min(t3.y, t3.z));
    var hit = p + d * t;
    let h1 = hash(id + 3.1);
    let h2 = hash(id + 17.7);
    let h3 = hash(id + 41.3);

    // Walls in a few quiet colours; floor darker, ceiling lighter.
    let warm = mix(vec3<f32>(0.62, 0.56, 0.48), vec3<f32>(0.50, 0.55, 0.60), step(0.5, h1));
    var c = mix(warm, vec3<f32>(0.44, 0.34, 0.27), step(0.82, h2));
    var glow = vec3<f32>(0.0);
    if t3.y < t3.x && t3.y < t3.z {
        if d.y > 0.0 {
            c = vec3<f32>(0.24, 0.17, 0.12) * (0.85 + 0.3 * step(0.5, fract(hit.x * 2.2)));
        } else {
            c = vec3<f32>(0.70);
            // Ceiling light: a strip in offices, a disc in homes.
            let strip = step(abs(hit.x - 1.6), 1.0) * step(abs(fract(hit.z * 0.55) - 0.5), 0.09);
            let disc = 1.0 - smoothstep(0.24, 0.30, length(hit.xz - vec2<f32>(1.6, 1.9)));
            glow = lamp * lit * 3.4 * select(disc, strip, h1 > 0.45);
        }
    } else if t3.z < t3.x {
        // Back wall: door, shelves or a picture.
        let q = hit.xy;
        if h2 < 0.33 {
            c *= 1.0 - 0.45 * step(abs(q.x - 0.8), 0.42) * step(1.3, q.y);
        } else if h2 < 0.66 {
            let shelf = step(abs(q.x - 1.9), 0.85) * step(abs(q.y - 1.8), 1.0);
            let books = 0.35 + 0.65 * hash(floor(vec2<f32>(q.x * 13.0, q.y * 2.6)) + id);
            c = mix(c, vec3<f32>(books * 0.55, books * 0.32, books * 0.24) , shelf * step(0.16, fract(q.y * 2.6)));
        } else {
            let frame = step(abs(q.x - 1.6), 0.62) * step(abs(q.y - 1.5), 0.42);
            c = mix(c, vec3<f32>(0.15 + 0.5 * h3, 0.25, 0.55 - 0.4 * h3), frame * 0.8);
        }
    }

    // Something standing in the room: a desk or a sofa, sometimes a plant.
    let z0 = 1.1 + 1.4 * h3;
    if d.z > 0.0 && z0 > p.z {
        let s = (z0 - p.z) / d.z;
        let q = p + d * s;
        if s < t {
            let x0 = 0.5 + 1.5 * h1;
            let low = step(abs(q.x - x0 - 0.35), 0.75) * step(2.55 - 0.35 * h2, q.y);
            let screen = step(0.55, h1) * step(abs(q.x - x0 - 0.3), 0.27) * step(abs(q.y - 2.32 + 0.35 * h2), 0.17);
            let plant = step(0.6, h2) * (1.0 - smoothstep(0.22, 0.30, length((q.xy - vec2<f32>(2.8 - 2.3 * h1, 2.35)) * vec2<f32>(1.0, 0.62))));
            if low + screen + plant > 0.5 {
                t = s;
                hit = q;
                c = mix(vec3<f32>(0.20, 0.15, 0.12), vec3<f32>(0.10, 0.12, 0.17), step(0.5, h3));
                c = mix(c, vec3<f32>(0.08, 0.20, 0.07), step(0.5, plant) * (1.0 - low));
                glow = vec3<f32>(0.25, 0.55, 1.0) * screen * step(0.3, lit) * 0.9;
            }
        }
    }

    // Lamp light falls off from the ceiling; daylight from the window.
    let from_lamp = 1.0 / (0.55 + 0.30 * dot(hit - vec3<f32>(1.6, 0.2, 1.9), hit - vec3<f32>(1.6, 0.2, 1.9)));
    let corner = 0.55 + 0.45 * smoothstep(0.0, 0.7, min(min(hit.x, ROOM.x - hit.x), ROOM.z - hit.z + 0.35));
    let artificial = c * lamp * lit * (0.30 + 0.85 * from_lamp) * corner;
    let daylight = c * vec3<f32>(0.75, 0.88, 1.0) * exp(-hit.z * 0.62) * corner;
    return (artificial + glow) * rooms.power.x + daylight * rooms.power.y;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);

    let cells = in.uv * CELLS;
    // Window cells per pixel decides between room and flat texture.
    let grain = max(length(dpdx(cells)), length(dpdy(cells)));
    let near = 1.0 - smoothstep(0.09, 0.26, grain);
    let glass = textureSample(orm_texture, orm_sampler, in.uv).a;
    if near > 0.0 && glass > 0.5 {
        let n = normalize(in.world_normal);
        let tangent = normalize(in.world_tangent.xyz);
        let down = cross(n, tangent) * in.world_tangent.w;
        let ray = -pbr.V;
        let d = normalize(vec3<f32>(dot(ray, tangent), dot(ray, down), max(-dot(ray, n), 0.02)));
        let id = floor(cells);
        let p = vec3<f32>(fract(cells) * ROOM.xy, 0.0);
        // The smallest useful mip holds one average colour per window.
        let lamp_raw = textureSampleLevel(glow_texture, glow_sampler, (id + 0.5) / CELLS, rooms.power.z).rgb;
        let level = max(lamp_raw.r, max(lamp_raw.g, lamp_raw.b));
        let lit = smoothstep(0.02, 0.10, level);
        let lamp = lamp_raw / max(level, 0.001);
        var seen = room(p, d, id, lamp, lit);
        // Blinds, some half way down.
        let drop = (hash(id + 71.9) - 0.62) * 2.2 * ROOM.y;
        if p.y < drop {
            let slat = 0.55 + 0.45 * step(0.35, fract(p.y * 14.0));
            seen = vec3<f32>(0.62, 0.59, 0.53) * slat * (lamp * lit * 0.55 * rooms.power.x + 0.55 * rooms.power.y);
        }
        // What is not mirrored by the pane gets through.
        let facing = clamp(dot(pbr.N, pbr.V), 0.0, 1.0);
        let through = 0.88 * (1.0 - pow(1.0 - facing, 5.0));
        let flat_glow = pbr.material.emissive.rgb;
        pbr.material.emissive = vec4<f32>(mix(flat_glow, seen * through, near), pbr.material.emissive.a);
    }

    var out: FragmentOutput;
    out.color = apply_pbr_lighting(pbr);
    out.color = main_pass_post_lighting_processing(pbr, out.color);
    return out;
}
