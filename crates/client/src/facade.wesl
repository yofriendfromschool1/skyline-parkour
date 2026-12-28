// Glass, rooms and wet roofs.
//
// Extends the standard PBR shader for building facades and roofs. Where the
// texture marks glass, the view ray is followed into a box-shaped room behind the
// pane, so ceilings, walls and furniture shift with parallax; and the pane mirrors
// a sky and a skyline worked out from the reflected direction alone, each pane
// tilted a hair its own way. That holds at any distance: far off, rooms become
// their average colour, but the mirror stays.
//
// Floors go through here too: roofs are laid in one of five ways, chosen for each, and
// all of them, roads and pavements as well, are worn at several scales in world space,
// so that no two places look alike. Roofs hold puddles.

//
// Drawn into the G-buffer (High and Ultra) the made-up skyline is left out: there the
// reflection passes know better.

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

struct Rooms {
    // x: brightness of lit rooms, y: daylight reaching unlit ones,
    // z: mip level at which one window is one texel, w: 1 for roofs, 2 for roads,
    // 3 for pavements
    power: vec4<f32>,
    // Sky overhead and at the horizon, as seen in a mirror.
    sky_top: vec4<f32>,
    sky_low: vec4<f32>,
    // Way to the sun, and how strongly it glints.
    sun: vec4<f32>,
    sun_color: vec4<f32>,
    // Buildings in the mirror; w: how many of their windows are lit.
    city: vec4<f32>,
    // Water on the ground, snow on it, rain falling, wind.
    ground: vec4<f32>,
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

// Bare floors with nothing between them, seen from outside: concrete above and below,
// columns, and far back the other side of the house. Materials stand about, and here and
// there somebody has left a lamp on.
fn bare(p0: vec3<f32>, d: vec3<f32>, id: vec2<f32>, lamp: vec3<f32>, lit: f32) -> vec3<f32> {
    let safe = select(d, vec3<f32>(1e-4), abs(d) < vec3<f32>(1e-4));
    let deep = 15.0;
    let high = select(0.34, ROOM.y, safe.y > 0.0);
    let ty = max((high - p0.y) / safe.y, 0.0);
    let tz = deep / max(safe.z, 1e-3);
    var t = min(ty, tz);
    var c = vec3<f32>(0.40, 0.395, 0.38);
    var hit = p0 + d * t;
    if ty < tz {
        // Boards have left their marks on the ceiling; dust and water lie on the floor.
        let marks = select(0.80 + 0.20 * step(0.06, fract(hit.x * 1.2)), 0.70 + 0.30 * value_noise(hit.xz * 0.9 + id * 3.0), safe.y > 0.0);
        c *= marks * select(0.75, 1.0, safe.y > 0.0);
    } else {
        // Daylight from the far side.
        let open = step(0.42, fract(hit.x / 6.4) * 6.4) * step(0.5, hit.y);
        c = mix(c * 0.6, vec3<f32>(1.6, 1.9, 2.2), open * 0.55);
    }
    // Two rows of round columns.
    for (var k = 0; k < 2; k++) {
        let z = 4.2 + 5.6 * f32(k);
        let s = z / max(safe.z, 1e-3);
        if s < t {
            let q = p0 + d * s;
            let along = (fract((q.x + id.x * 3.2) / 6.4 + 0.5) - 0.5) * 6.4;
            if abs(along) < 0.30 {
                t = s;
                hit = q;
                c = vec3<f32>(0.42, 0.415, 0.40) * (0.55 + 0.45 * sqrt(max(1.0 - along * along / 0.09, 0.0)));
            }
        }
    }
    // Pallets and boards.
    let h1 = hash(id + 3.1);
    if h1 > 0.45 {
        let s = (1.4 + 1.6 * h1) / max(safe.z, 1e-3);
        let q = p0 + d * s;
        if s < t && q.y > ROOM.y - (0.5 + 0.9 * hash(id + 9.0)) && abs(q.x - 1.6) < 0.9 {
            t = s;
            hit = q;
            c = mix(vec3<f32>(0.42, 0.29, 0.16), vec3<f32>(0.62, 0.60, 0.55), step(0.7, h1)) * (0.75 + 0.25 * step(0.1, fract(q.y * 4.0)));
        }
    }
    let day = c * vec3<f32>(0.80, 0.90, 1.0) * (0.10 + 0.90 * exp(-hit.z * 0.34));
    let bulb = vec3<f32>(1.6, 0.9, 2.2);
    let away = hit - bulb;
    let work = c * lamp * lit * 1.9 / (0.5 + dot(away, away) * 0.5);
    return day * rooms.power.y * 1.35 + work * rooms.power.x;
}

// A balcony let into the wall: a parapet or bars in front, and at the back the glass door of
// whoever lives there. `p` on the face of the wall, metres right and down in its bay.
fn balcony(p: vec3<f32>, d: vec3<f32>, id: vec2<f32>, own: f32, lamp: vec3<f32>, lit: f32, size: f32) -> vec3<f32> {
    let lo = vec3<f32>(0.34, 0.30, 0.0);
    let hi = vec3<f32>(2.86, 3.16, 1.55);
    let safe = select(d, vec3<f32>(1e-4), abs(d) < vec3<f32>(1e-4));
    let t3 = (select(lo, hi, safe > vec3<f32>(0.0)) - p) / safe;
    var t = min(t3.x, min(t3.y, t3.z));
    var hit = p + d * t;
    let h = hash(id + own * 53.0);
    let stone = mix(vec3<f32>(0.42, 0.41, 0.39), vec3<f32>(0.34, 0.30, 0.26), step(0.6, own));
    var c = stone;
    var glow = vec3<f32>(0.0);
    if t3.z < t3.x && t3.z < t3.y {
        // The door, a curtain in half of it, and the room behind when somebody is home.
        let q = vec2<f32>(hit.x - lo.x, hit.y - lo.y) / (hi.xy - lo.xy);
        let frame = max(step(abs(q.x - 0.5), 0.014), max(step(q.y, 0.07), step(0.975, abs(q.x - 0.5) * 2.0)));
        let drape = step(abs(q.x - 0.25 - 0.5 * step(0.5, h)), 0.22) * (0.72 + 0.28 * sin(hit.x * 44.0));
        c = mix(vec3<f32>(0.035, 0.040, 0.045), vec3<f32>(0.30, 0.28, 0.25), clamp(drape, 0.0, 1.0));
        c = mix(c, vec3<f32>(0.10), frame);
        glow = lamp * lit * mix(0.55, 0.30, clamp(drape, 0.0, 1.0)) * (1.0 - frame) * (1.15 - 0.6 * q.y);
    } else if t3.y < t3.x && d.y < 0.0 {
        glow = lamp * lit * 1.8 * (1.0 - smoothstep(0.09, 0.13, length(hit.xz - vec2<f32>(1.6, 0.8))));
    }
    // A chair, a box of flowers, or the washing.
    let s1 = 0.75 / max(safe.z, 1e-3);
    let q1 = p + d * s1;
    if s1 < t {
        let chair = step(abs(q1.x - 0.95 - 1.2 * h), 0.24) * step(2.35, q1.y) * step(q1.y, 3.16);
        let shirts = step(0.62, h) * step(abs(q1.y - 1.35), 0.30) * step(abs(fract(q1.x * 1.7) - 0.5), 0.33) * step(0.6, q1.x) * step(q1.x, 2.5);
        if chair + shirts > 0.5 {
            t = s1;
            hit = q1;
            let hue = hash(vec2<f32>(floor(q1.x * 1.7), id.y));
            c = mix(vec3<f32>(0.10, 0.075, 0.055), mix(vec3<f32>(0.36, 0.35, 0.33), vec3<f32>(0.10, 0.16, 0.24), hue), shirts);
            glow = vec3<f32>(0.0);
        }
    }
    // In front: concrete to the hip, or bars.
    let front = p + d * (0.06 / max(safe.z, 1e-3));
    let solid = step(0.5, fract(own * 9.0));
    let bars = max(step(abs(fract(front.x / 0.115) - 0.5), 0.10 + size * 1.5), step(abs(front.y - 2.10), 0.028));
    if front.y > 2.07 && mix(bars, 1.0, solid) > 0.5 {
        hit = vec3<f32>(front.xy, 0.05);
        c = mix(vec3<f32>(0.055, 0.057, 0.060), stone * 0.92, solid);
        glow = vec3<f32>(0.0);
    }
    let sky = (0.16 + 0.84 * exp(-hit.z * 1.15)) * (0.45 + 0.55 * smoothstep(0.2, 1.6, hit.y));
    // The lamp is behind the parapet: from the street its front is dark.
    let within = step(0.055, hit.z);
    return c * vec3<f32>(0.80, 0.90, 1.0) * sky * rooms.power.y * 1.7 + (glow + c * lamp * (lit * 0.22 * within + 0.012)) * rooms.power.x;
}

// --- shops ---------------------------------------------------------------------------

// One thing among many on a shelf: how high it stands in its place, and its colour.
fn ware(q: vec2<f32>, wide: f32, id: f32) -> vec4<f32> {
    let k = floor(q.x / wide);
    let h = hash(vec2<f32>(k + 3.0, id));
    let x = abs(fract(q.x / wide) - 0.5);
    let tall = 0.45 + 0.5 * hash(vec2<f32>(k + 31.0, id + 7.0));
    let on = step(x, 0.40 - 0.10 * h) * step(q.y, tall) * step(0.10, h);
    let c = 0.5 + 0.5 * cos(6.2831 * (vec3<f32>(0.0, 0.33, 0.67) + h * 3.7 + id * 0.61));
    // Quiet colours, now and then a loud one; a label across the middle.
    let quiet = mix(vec3<f32>(dot(c, vec3<f32>(0.33))), c, 0.30 + 0.45 * step(0.8, h));
    let label = step(abs(q.y / tall - 0.45), 0.16) * step(x, 0.30);
    return vec4<f32>(mix(quiet * 0.55 + 0.06, vec3<f32>(0.80, 0.78, 0.72), label * 0.75), on);
}

// Inside a shop: `p` is where the ray enters, metres right and down from the head of the
// glass, `d` its way. `shop` holds the width of the front, what is sold, and the door.
fn inside_shop(p: vec3<f32>, d: vec3<f32>, shop: vec3<f32>, size: f32) -> vec3<f32> {
    let own = shop.y;
    let sort = floor(own * 5.0);
    let id = floor(own * 4096.0);
    let deep = 4.2 + 2.6 * fract(own * 53.0);
    // Wider than its window, and the floor a step above the street.
    let lo = vec3<f32>(-1.1, -0.42, 0.0);
    let hi = vec3<f32>(shop.x + 1.1, 2.58, deep);
    let safe = select(d, vec3<f32>(1e-4), abs(d) < vec3<f32>(1e-4));
    let t3 = (select(lo, hi, safe > vec3<f32>(0.0)) - p) / safe;
    var t = min(t3.x, min(t3.y, t3.z));
    var hit = p + d * t;
    // Lamps: pale in some, warm in most.
    let lamp = mix(vec3<f32>(1.0, 0.80, 0.56), vec3<f32>(0.92, 0.96, 1.0), step(2.5, sort) * step(sort, 3.5));
    let paint = mix(vec3<f32>(0.62, 0.58, 0.52), mix(vec3<f32>(0.30, 0.34, 0.32), vec3<f32>(0.42, 0.30, 0.24), fract(own * 17.0)), step(0.45, fract(own * 29.0)));
    var c = paint;
    var glow = vec3<f32>(0.0);
    var shine = 0.0;
    let near = 1.0 - smoothstep(0.012, 0.05, size);
    if t3.y < t3.x && t3.y < t3.z {
        if d.y > 0.0 {
            // Boards or tiles.
            let board = select(fract(hit.xz * vec2<f32>(0.7, 6.0)), fract(hit.xz * 1.7), sort > 1.5);
            let seam = step(0.03, min(board.x, board.y));
            let tone = hash(floor(select(hit.xz * vec2<f32>(0.7, 6.0), hit.xz * 1.7, sort > 1.5)) + id);
            c = select(vec3<f32>(0.36, 0.23, 0.14), vec3<f32>(0.46, 0.45, 0.43), sort > 1.5) * (0.80 + 0.25 * tone) * mix(1.0, seam * 0.5 + 0.5, near);
            shine = 0.35;
        } else {
            c = vec3<f32>(0.30, 0.30, 0.31);
            // Rows of spots let into the ceiling.
            let q = fract(hit.xz / vec2<f32>(1.25, 1.35)) - 0.5;
            glow = lamp * 5.0 * (1.0 - smoothstep(0.050, 0.075 + size, length(q * vec2<f32>(1.25, 1.35))));
        }
    } else if t3.z < t3.x {
        // The wall at the back: shelves full of things, or pictures, or a bar.
        let q = vec2<f32>(hit.x, hit.y);
        if sort < 3.0 {
            let row = q.y * 2.1;
            let place = vec2<f32>(q.x, (1.0 - fract(row)) * 1.12);
            let w = ware(place, select(0.13, 0.24, sort < 0.5), floor(row) + id);
            let shelf = step(0.92, fract(row));
            let there = step(0.15, q.y) * step(q.y, 2.35);
            c = mix(c, mix(paint * 0.35, w.rgb, w.a * near + (1.0 - near) * 0.5), there);
            c = mix(c, vec3<f32>(0.42, 0.32, 0.22), shelf * there);
            // A strip of light under each shelf.
            glow = lamp * 0.45 * there * smoothstep(0.30, 0.0, fract(row)) * step(fract(own * 71.0), 0.6);
        } else {
            let k = floor(q.x / 1.5);
            let o = vec2<f32>((fract(q.x / 1.5) - 0.5) * 1.5, q.y - 1.05);
            let frame = step(abs(o.x), 0.46) * step(abs(o.y), 0.34);
            // Two or three quiet fields of colour, in a mount.
            let one = hash(vec2<f32>(k, id));
            let hue = 0.5 + 0.5 * cos(vec3<f32>(0.0, 1.6, 3.4) + one * 9.0);
            let line_ = o.y + 0.10 * sin(o.x * (4.0 + 6.0 * one) + one * 30.0) - 0.10 + 0.2 * one;
            let art = mix(mix(vec3<f32>(0.62, 0.58, 0.50), hue * 0.35 + 0.08, step(0.0, line_)), hue.zxy * 0.30, step(length(o - vec2<f32>(0.18 - 0.3 * one, -0.08)), 0.09));
            let mount = mix(vec3<f32>(0.70, 0.68, 0.64), art, step(abs(o.x), 0.36) * step(abs(o.y), 0.24));
            c = mix(c, mix(vec3<f32>(0.05), mount, step(abs(o.x), 0.43) * step(abs(o.y), 0.31)), frame);
        }
    }
    // In the middle: gondolas of goods, rails of clothes, or tables and chairs.
    let z1 = 1.9 + 0.7 * fract(own * 37.0);
    if d.z > 0.0 && z1 < deep - 0.8 {
        let s = z1 / d.z;
        let q = p + d * s;
        if s < t {
            var on = 0.0;
            var m = vec3<f32>(0.0);
            let k = floor((q.x + 0.4) / 2.1);
            let x = (fract((q.x + 0.4) / 2.1) - 0.5) * 2.1;
            if sort < 0.5 {
                // Clothes on a rail.
                let rail = step(abs(q.y - 1.16), 0.014) * step(abs(x), 0.72) + step(abs(abs(x) - 0.70), 0.014) * step(1.16, q.y);
                let one = ware(vec2<f32>(x + 0.7, 0.0), 0.085, k + id);
                let cloth = step(1.18, q.y) * step(q.y, 1.95 + 0.22 * hash(vec2<f32>(floor((x + 0.7) / 0.085), id))) * step(abs(x), 0.62);
                on = max(rail, cloth);
                m = mix(vec3<f32>(0.5), one.rgb * (0.7 + 0.5 * abs(fract(x / 0.085) - 0.5)), cloth);
            } else if sort < 2.0 || sort > 3.5 {
                // Shelves to the hip.
                let row = (q.y - 1.15) * 2.9;
                let w = ware(vec2<f32>(x + 1.0, (1.0 - fract(row)) * 1.1), 0.115, floor(row) + k * 7.0 + id);
                let box_ = step(abs(x), 0.80) * step(1.15, q.y);
                on = box_;
                m = mix(vec3<f32>(0.09, 0.09, 0.10), w.rgb, w.a) * step(0.0, row);
                m = mix(m, vec3<f32>(0.55, 0.54, 0.52), step(0.93, fract(row)));
            } else {
                // Round tables, and lamps hanging low over them.
                let top = step(abs(q.y - 1.82), 0.018) * step(abs(x), 0.40) + step(abs(x), 0.022) * step(1.82, q.y) + step(abs(x), 0.22) * step(2.54, q.y);
                let chair = step(abs(abs(x) - 0.66), 0.16) * step(abs(q.y - 1.62), 0.26) * step(0.35, fract((q.y - 1.36) * 9.0)) + step(abs(abs(x) - 0.66), 0.17) * step(abs(q.y - 2.10), 0.025) + step(abs(abs(abs(x) - 0.66) - 0.15), 0.012) * step(1.88, q.y);
                let shade = step(abs(x), 0.10 + (q.y - 0.52) * 0.50) * step(0.52, q.y) * step(q.y, 0.72);
                let cord = step(abs(x), 0.007) * step(q.y, 0.52);
                on = min(top + chair + shade + cord, 1.0);
                m = mix(vec3<f32>(0.20, 0.13, 0.08), vec3<f32>(0.05), min(shade + cord, 1.0));
                glow = mix(glow, lamp * 2.2 * step(0.695, q.y) * shade, on);
            }
            if on > 0.5 {
                t = s;
                hit = q;
                c = m;
                if sort < 2.0 || sort > 3.5 {
                    glow = vec3<f32>(0.0);
                }
            }
        }
    }
    // Right behind the glass: what is to be seen first.
    let z0 = 0.42;
    if d.z > 0.0 {
        let s = z0 / d.z;
        let q = p + d * s;
        let bay = shop.x / floor(shop.z / 16.0);
        let k = floor(q.x / bay);
        let x = (fract(q.x / bay) - 0.5) * bay;
        let h = hash(vec2<f32>(k + 11.0, id));
        let door = floor(shop.z) - floor(shop.z / 16.0) * 16.0;
        if s < t && k != door && h > 0.22 {
            var on = 0.0;
            var m = vec3<f32>(0.0);
            // On a low plinth.
            let plinth = step(2.02, q.y) * step(abs(x), 0.40);
            if sort < 0.5 {
                // Somebody of wood, dressed.
                let head = step(length((vec2<f32>(x, q.y) - vec2<f32>(0.0, 0.42)) * vec2<f32>(1.25, 1.0)), 0.115);
                let half = mix(0.075, 0.23, smoothstep(0.52, 0.66, q.y)) - 0.075 * smoothstep(0.72, 1.05, q.y) + 0.07 * smoothstep(1.05, 1.30, q.y);
                let body = step(0.54, q.y) * step(q.y, 1.45) * step(abs(x), half);
                let legs = step(1.45, q.y) * step(q.y, 2.02) * step(abs(abs(x) - 0.085), 0.062);
                on = max(max(head, body), legs);
                let dress_ = ware(vec2<f32>(0.05, 0.0), 0.1, k + id).rgb;
                m = mix(vec3<f32>(0.72, 0.62, 0.50), mix(dress_, dress_.zxy * 0.5, step(1.12, q.y)), body + legs * 0.8);
                m *= 0.65 + 0.35 * sqrt(max(1.0 - x * x / 0.07, 0.0));
            } else if sort < 3.0 {
                // Things built up in steps.
                let step_ = floor((q.y - 1.38) / 0.215);
                let w = ware(vec2<f32>(x + 0.5, (1.0 - fract((q.y - 1.38) / 0.215)) * 1.15), 0.12, step_ + k * 5.0 + id);
                on = w.a * step(1.38, q.y) * step(q.y, 2.02) * step(abs(x), 0.12 + 0.13 * (step_ + 1.0));
                m = w.rgb;
            } else {
                // A plant, or a board with today's dishes.
                let o = vec2<f32>(x, q.y) - vec2<f32>(0.0, 1.30);
                // Blades that fan out from the pot.
                let fan = atan2(o.x, 0.55 - o.y) * 6.0 + h * 9.0;
                let blade = abs(fract(fan) - 0.5) * 2.0;
                let far = length(vec2<f32>(o.x, 0.55 - o.y));
                let tall = 0.62 + 0.38 * hash(vec2<f32>(floor(fan), k + id));
                let leaf = step(far, 0.92 * tall) * step(blade, 0.92 - 0.55 * far) * step(q.y, 1.76);
                let pot = step(1.72, q.y) * step(q.y, 2.06) * step(abs(x), 0.15);
                on = step(0.5, max(leaf, pot));
                m = mix(vec3<f32>(0.060, 0.135, 0.050) * (0.55 + 0.75 * hash(vec2<f32>(floor(fan), 5.0)) + 0.35 * (1.0 - blade)), vec3<f32>(0.42, 0.40, 0.37), pot);
            }
            on = max(on, plinth);
            m = mix(m, vec3<f32>(0.50, 0.48, 0.45), plinth);
            if on > 0.5 {
                t = s;
                hit = q;
                c = m;
                glow = vec3<f32>(0.0);
            }
        }
    }
    // Light from the spots, gathered on the display and along the shelves; daylight as far
    // as it reaches; and the corners keep some dark.
    let pool = 0.62 + 0.38 * cos((hit.x / 1.25 + 0.0) * 6.2831) * smoothstep(2.6, 0.4, hit.y);
    let down = 0.55 + 0.45 * smoothstep(2.6, -0.3, hit.y);
    let show = 1.0 + 0.75 * exp(-abs(hit.z - 0.45) * 2.6);
    let corner = 0.45 + 0.55 * smoothstep(0.0, 0.9, min(min(hit.x - lo.x, hi.x - hit.x), deep - hit.z + 0.5));
    let low = 0.70 + 0.30 * smoothstep(0.0, 0.35, hi.y - hit.y);
    let artificial = c * lamp * (0.30 + 0.75 * pool * down) * show * corner * low * (1.0 + shine * 0.5);
    let daylight = c * vec3<f32>(0.78, 0.89, 1.0) * exp(-hit.z * 0.55) * low;
    return (artificial + glow) * max(rooms.power.x, 0.62) + daylight * rooms.power.y;
}

// What a mirror facing along `r` shows: sky, sun, and two rows of buildings.
fn mirrored(r: vec3<f32>, fine: f32) -> vec3<f32> {
    let up = max(r.y, 0.0);
    var c = mix(rooms.sky_low.rgb, rooms.sky_top.rgb, pow(up, 0.42));
    let s = max(dot(r, rooms.sun.xyz), 0.0);
    c += rooms.sun_color.rgb * rooms.sun.w * (pow(s, 900.0) * 16.0 + pow(s, 24.0) * 0.30);
    let turn = atan2(r.x, r.z) / 6.2831853 + 0.5;
    for (var k = 0; k < 2; k++) {
        let row = f32(k);
        let across = turn * mix(64.0, 30.0, row);
        let id = floor(across);
        let h = hash(vec2<f32>(id + 5.0, row * 37.0 + 2.0));
        let top = mix(0.045 + 0.10 * h, 0.02 + 0.34 * h * h, row);
        if r.y < top {
            let shade = 0.62 + 0.55 * hash(vec2<f32>(id, row + 71.0));
            // Farther rows fade into the sky at the horizon.
            var wall = mix(rooms.sky_low.rgb * 0.55, rooms.city.rgb * shade, mix(0.45, 0.85, row));
            // Their storeys and lit windows, while there are pixels to show them.
            let q = vec2<f32>(across * mix(11.0, 17.0, row), r.y * mix(150.0, 105.0, row));
            let storey = step(0.34, fract(q.y));
            let lamp = step(1.0 - rooms.city.w, hash(floor(q) + row * 13.0)) * storey * step(0.22, fract(q.x));
            wall *= 1.0 + (storey - 0.6) * 0.30 * fine;
            wall += vec3<f32>(1.0, 0.74, 0.42) * lamp * rooms.city.w * mix(0.35, 1.0, fine) * (0.4 + 0.9 * hash(floor(q) + 91.0));
            c = wall;
        }
    }
    return c;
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

// --- floors -------------------------------------------------------------------------

struct Floor {
    color: vec3<f32>,
    rough: f32,
    // How the surface leans, east and south.
    lean: vec2<f32>,
}

// 1 on lines `every` metres apart and `wide` metres wide; never thinner than a pixel,
// but paler instead.
fn line(v: f32, every: f32, wide: f32, pixel: f32) -> f32 {
    let d = abs(fract(v / every + 0.5) - 0.5) * every;
    let w = max(wide, pixel);
    return (1.0 - smoothstep(w * 0.5, w * 0.5 + pixel * 0.75 + 0.001, d)) * min(wide / w, 1.0) * (1.0 - smoothstep(every * 0.25, every * 0.6, pixel));
}

// How far it is, in the units of `q`, to the line where the noise is a half. By its slope, or
// a line would run out into a lake wherever the noise lies flat.
fn to_line(q: vec2<f32>) -> f32 {
    // Noise and its slope in one go.
    let i = vec2<i32>(floor(q));
    let f = fract(q);
    let u = f * f * (3.0 - 2.0 * f);
    let v = 6.0 * f * (1.0 - f);
    let a = corner(i);
    let b = corner(i + vec2<i32>(1, 0)) - a;
    let c = corner(i + vec2<i32>(0, 1)) - a;
    let d = corner(i + vec2<i32>(1, 1)) - a - b - c;
    let g = v * (vec2<f32>(b, c) + d * u.yx);
    return abs(a + b * u.x + c * u.y + d * u.x * u.y - 0.5) / max(length(g), 0.28);
}

// Thin wandering cracks.
fn cracks(w: vec2<f32>, pixel: f32) -> f32 {
    // Millimetres wide: from a little way off there is nothing to be seen of them.
    let near = 1.0 - smoothstep(0.03, 0.10, pixel);
    if near <= 0.0 {
        return 0.0;
    }
    let some = smoothstep(0.55, 0.75, value_noise(w * 0.11 + 3.0)) * near;
    if some <= 0.0 {
        return 0.0;
    }
    let bent = w + (vec2<f32>(value_noise(w * 1.9), value_noise(w * 1.9 + 31.0)) - 0.5) * 0.5 + (vec2<f32>(value_noise(w * 7.3), value_noise(w * 7.3 + 5.0)) - 0.5) * 0.09;
    let d = to_line(bent * 0.33 + 7.0) / 0.33;
    return (1.0 - smoothstep(0.0022, 0.0050 + pixel * 0.7, d)) * some;
}

fn tilt(id: vec2<f32>) -> vec2<f32> {
    return vec2<f32>(hash(id + 5.0), hash(id + 91.0)) - 0.5;
}

// Joints that somebody laid by eye: about `every` metres apart but never the same, so that
// no grid comes of it. How far off the nearest is, and the number of the bay.
fn joints(v: f32, every: f32, salt: f32) -> vec2<f32> {
    let q = v / every;
    let i = floor(q);
    var near = 1e3;
    var bay = i;
    for (var k = 0; k < 3; k++) {
        let n = i + f32(k) - 0.0;
        let at = n + 0.32 * (hash(vec2<f32>(n, salt)) - 0.5);
        near = min(near, abs(q - at) * every);
        if q >= at {
            bay = n;
        }
    }
    return vec2<f32>(near, bay);
}

// 1 on a line `wide` across at this distance from it; never thinner than a pixel, but paler.
fn stroke(d: f32, wide: f32, pixel: f32) -> f32 {
    let w = max(wide, pixel);
    return (1.0 - smoothstep(w * 0.5, w * 0.5 + pixel * 0.75 + 0.002, d)) * min(wide / w, 1.0);
}

// Cracks that somebody has gone after with a can of tar: wide, black, shiny, and lumpy.
fn tarred(w: vec2<f32>, pixel: f32) -> f32 {
    let near = 1.0 - smoothstep(0.12, 0.30, pixel);
    if near <= 0.0 {
        return 0.0;
    }
    let some = smoothstep(0.44, 0.56, value_noise(w * 0.075 + 3.0)) * near;
    if some <= 0.0 {
        return 0.0;
    }
    let bent = w + (vec2<f32>(value_noise(w * 0.9), value_noise(w * 0.9 + 31.0)) - 0.5) * 1.1;
    let a = to_line(bent * 0.21 + 7.0) / 0.21;
    let b = to_line(bent.yx * 0.17 + 23.0) / 0.17 + 10.0 * step(value_noise(w * 0.06 + 71.0), 0.5);
    let wide = 0.028 + 0.026 * value_noise(w * 2.7);
    return (1.0 - smoothstep(wide, wide + 0.008 + pixel * 0.7, min(a, b))) * some;
}

// How a roof is laid at `w`, by kind: 1 gravel in tar, 2 rolls of bitumen, 3 poured
// concrete, 4 a membrane that was white once, 5 mastic asphalt. `own` is a number of the
// roof's own, 0 to 1; `grain` its own material close up, around 1 on average, and `shine`
// how rough that is.
fn laid(kind: f32, own: f32, w: vec2<f32>, pixel: f32, grain: vec3<f32>, shine: f32) -> Floor {
    var f: Floor;
    f.lean = vec2<f32>(0.0);
    // Whatever is smaller than a hand is only worked out where a pixel is.
    let near = 1.0 - smoothstep(0.10, 0.24, pixel);
    let turned = select(w, w.yx, fract(own * 7.0) > 0.5);
    // Silt that rain has carried together, and what it leaves around the gullies.
    let silt = smoothstep(0.52, 0.80, value_noise(w * 0.16 + own * 31.0) * 0.6 + value_noise(w * 0.61 + 9.0) * 0.4);
    // Gullies: one for so many metres of roof, a grate as wide as two hands.
    let cell = floor(w / 13.0);
    let gully = (cell + 0.5 + 0.55 * (vec2<f32>(hash(cell + own * 90.0), hash(cell + own * 90.0 + 47.0)) - 0.5)) * 13.0 - w;
    let off_ = length(gully);
    if kind < 1.5 {
        f.color = mix(vec3<f32>(0.150, 0.143, 0.133), vec3<f32>(0.215, 0.198, 0.172), own) * grain;
        f.rough = shine;
        // Where wind and feet have swept the stones away, tar shows, cracked by the sun.
        let bare = smoothstep(0.60, 0.72, value_noise(w * 0.31 + own * 50.0) * 0.72 + value_noise(w * 1.7) * 0.28);
        f.color = mix(f.color, vec3<f32>(0.030, 0.029, 0.031) * (0.7 + 0.6 * grain), bare * 0.86);
        f.rough = mix(f.rough, 0.50, bare);
        // Paths where people go to the machines.
        let path = 1.0 - smoothstep(0.42, 0.62, abs(turned.x - (own - 0.5) * 9.0 + 0.7 * sin(turned.y * 0.21)) + 0.12 * value_noise(w * 3.0));
        f.color *= 1.0 - 0.22 * path;
    } else if kind < 2.5 {
        let roll = joints(turned.x, 1.02, own * 60.0);
        let along = joints(turned.y + hash(vec2<f32>(roll.y, own * 60.0)) * 9.0, 8.4, roll.y);
        let tone = hash(vec2<f32>(roll.y, along.y + own * 70.0));
        let grit = dot(grain, vec3<f32>(0.33));
        f.color = mix(vec3<f32>(0.074, 0.074, 0.077), vec3<f32>(0.098, 0.090, 0.082), own) * (0.72 + 0.22 * tone + 0.30 * grit);
        let tar = max(stroke(roll.x, 0.045, pixel), stroke(along.x, 0.060, pixel)) * (0.55 + 0.45 * value_noise(w * 2.3));
        // Squares of newer felt where it has leaked.
        let spot = floor(w / 5.3);
        let at = abs(w / 5.3 - spot - 0.5 - 0.3 * (vec2<f32>(hash(spot + 3.0), hash(spot + 19.0)) - 0.5)) * 5.3;
        let size = vec2<f32>(0.35 + 0.7 * hash(spot + 41.0), 0.35 + 0.9 * hash(spot + 57.0));
        let patch_ = step(0.72, hash(spot + own * 40.0)) * step(at.x, size.x) * step(at.y, size.y);
        let rim_ = patch_ * smoothstep(0.10, 0.02, min(size.x - at.x, size.y - at.y));
        f.color = mix(f.color, vec3<f32>(0.046, 0.046, 0.050) * (0.7 + 0.5 * grit), patch_ * 0.8);
        f.color = mix(f.color, vec3<f32>(0.017, 0.017, 0.019), max(tar * 0.8, rim_ * 0.8));
        f.rough = mix(0.88, 0.44, max(tar, rim_));
        // Blisters where the sun has lifted it.
        if near > 0.0 {
            let high = value_noise(w * 1.3 + own * 17.0);
            f.color *= 1.0 + 0.10 * smoothstep(0.76, 0.84, high) * near;
            if high > 0.60 {
                f.lean = (vec2<f32>(value_noise(w * 1.3 + vec2<f32>(0.1, 0.0) + own * 17.0), value_noise(w * 1.3 + vec2<f32>(0.0, 0.1) + own * 17.0)) - high) * -1.4 * smoothstep(0.60, 0.80, high) * near;
            }
        }
    } else if kind < 3.5 {
        // Bays as they were poured, each off_ another mix. The joints do not run through.
        let row = joints(turned.x, 6.7, own * 40.0);
        let bay = joints(turned.y + 3.1 * hash(vec2<f32>(row.y, own * 9.0)), 7.9, row.y + own * 13.0);
        let mix_ = hash(vec2<f32>(row.y * 3.0 + own * 40.0, bay.y));
        f.color = mix(vec3<f32>(0.215, 0.210, 0.200), vec3<f32>(0.290, 0.278, 0.255), own) * (0.88 + 0.20 * mix_) * grain;
        f.rough = shine;
        let edge = min(row.x, bay.x);
        // Sealed once; gone in places, and there it is green.
        let joint = stroke(edge, 0.016, pixel);
        if near > 0.0 {
            let sealed = mix(0.5, value_noise(w * 1.4 + 50.0), near);
            f.color *= 1.0 - joint * mix(0.42, 0.72, sealed);
            if edge < 0.10 {
                f.color *= 1.0 - 0.22 * near * smoothstep(0.10, 0.0, edge) * smoothstep(0.55, 0.75, value_noise(w * 4.3));
            }
            let crack = cracks(w + own * 90.0, pixel);
            f.color *= 1.0 - 0.62 * crack;
            let green = smoothstep(0.55, 0.78, value_noise(w * 0.23 + own * 70.0)) * near;
            if green > 0.0 {
                let moss = clamp(green * (smoothstep(0.16, 0.01, edge) * smoothstep(0.42, 0.62, value_noise(w * 5.1)) + 0.7 * crack + 0.35 * smoothstep(0.66, 0.80, value_noise(w * 2.2 + 13.0))), 0.0, 1.0);
                f.color = mix(f.color, vec3<f32>(0.070, 0.088, 0.040) * (0.6 + 0.8 * grain.g), moss * 0.72);
                f.rough = mix(f.rough, 0.97, moss);
            }
        } else {
            f.color *= 1.0 - joint * 0.57;
        }
        // Oil under machines that are long gone: a dark heart, a wide stain.
        let place = floor(w / 9.0);
        let to = w - (place + 0.5 + 0.6 * (vec2<f32>(hash(place + own * 60.0), hash(place + own * 60.0 + 13.0)) - 0.5)) * 9.0;
        let from_heart = length(to);
        if from_heart < 1.2 && hash(place + 7.0 + own * 20.0) >= 0.62 {
            let oil = 1.0 - smoothstep(0.12, 0.95, from_heart + 0.5 * value_noise(w * 1.9) - 0.25);
            f.color *= 1.0 - 0.62 * oil * oil - 0.18 * oil;
            f.rough = mix(f.rough, 0.46, oil * oil);
        }
    } else if kind < 4.5 {
        let sheet_ = joints(turned.x, 2.05, own * 80.0);
        let across = joints(turned.y + hash(vec2<f32>(sheet_.y, 3.0)) * 12.0, 11.0, sheet_.y);
        let fine = 0.72 + 0.28 * dot(grain, vec3<f32>(0.33));
        f.color = mix(vec3<f32>(0.300, 0.302, 0.300), vec3<f32>(0.245, 0.250, 0.258), own) * (0.94 + 0.08 * hash(vec2<f32>(sheet_.y, own * 80.0))) * fine;
        let weld = max(stroke(sheet_.x, 0.05, pixel), stroke(across.x, 0.05, pixel));
        // Dust gathers along the welds and runs with the rain.
        let dust = (1.0 - smoothstep(0.0, 0.34, sheet_.x)) * value_noise(vec2<f32>(turned.x * 2.0, turned.y * 0.6));
        let runs = smoothstep(0.40, 0.90, value_noise(vec2<f32>(turned.x * 1.3, turned.y * 0.16) + own * 20.0));
        f.color *= (1.0 - 0.14 * weld) * (1.0 - 0.40 * dust) * (1.0 - 0.30 * runs);
        f.rough = 0.58 + 0.24 * runs + 0.1 * dust;
    } else {
        // Laid hot, driven on, mended.
        f.color = mix(vec3<f32>(0.104, 0.103, 0.102), vec3<f32>(0.138, 0.131, 0.122), own) * (0.55 + 0.45 * grain);
        f.rough = 0.80 + 0.12 * shine;
        let tar = tarred(w + own * 140.0, pixel);
        f.color = mix(f.color, vec3<f32>(0.017, 0.017, 0.018), tar * 0.90);
        f.rough = mix(f.rough, 0.34, tar);
        // Tracks of whatever was wheeled about here, in wide bends.
        let bend = turned.x + 1.6 * sin(turned.y * 0.17 + own * 20.0) + (own - 0.5) * 8.0;
        let track = (1.0 - smoothstep(0.05, 0.13, abs(abs(bend) - 0.72))) * smoothstep(0.35, 0.7, value_noise(w * 0.4 + 4.0)) * (0.55 + 0.45 * step(0.35, fract(turned.y * 7.0)));
        f.color *= 1.0 - 0.34 * track;
        // Paint for a landing or a store, long since walked off: grit is left of it.
        let line_ = stroke(abs(turned.x - 5.2 + own * 3.0), 0.11, pixel) * step(0.45, fract(own * 13.0));
        var left = 0.5;
        if line_ > 0.0 && near > 0.0 {
            left = mix(0.5, smoothstep(0.42, 0.66, value_noise(w * 3.4) * 0.6 + value_noise(w * 13.0) * 0.4), near);
        }
        f.color = mix(f.color, mix(vec3<f32>(0.40, 0.385, 0.35), vec3<f32>(0.42, 0.27, 0.045), step(0.7, fract(own * 29.0))) * (0.6 + 0.4 * grain), line_ * left * 0.62);
        let crack = cracks(w.yx + own * 60.0, pixel);
        f.color *= 1.0 - 0.5 * crack;
    }
    f.color *= mix(vec3<f32>(1.0), vec3<f32>(0.62, 0.58, 0.52), silt * 0.45);
    // Whatever drains there leaves a dark ring, and the grate itself is iron.
    if off_ < 3.5 {
        let round_ = 1.0 - smoothstep(0.2, 2.3 + 1.2 * value_noise(w * 1.1), off_);
        f.color *= 1.0 - 0.46 * round_ * (0.6 + 0.4 * value_noise(w * 4.0));
        let iron = 1.0 - smoothstep(0.155, 0.165 + pixel, off_);
        let slot = step(0.45, fract(gully.x * 26.0)) * step(off_, 0.135);
        f.color = mix(f.color, mix(vec3<f32>(0.085, 0.080, 0.078), vec3<f32>(0.004), slot), iron * (1.0 - smoothstep(0.02, 0.10, pixel)));
        f.rough = mix(f.rough, 0.55, iron);
    }
    return f;
}

// --- walls of houses one can go into --------------------------------------------------

struct Wall {
    // Times the colour of the house.
    tone: vec3<f32>,
    rough: f32,
    metal: f32,
    // How far it leans along the wall and up.
    lean: vec2<f32>,
    // 1 where it is a sheet of dark glass.
    glass: f32,
}

// A groove `wide` metres across every `every` metres: how deep one is in it, and which way
// its side leans.
fn groove(v: f32, every: f32, wide: f32, pixel: f32) -> vec2<f32> {
    let d = (fract(v / every + 0.5) - 0.5) * every;
    let w = max(wide, pixel * 0.7);
    let deep = (1.0 - smoothstep(w * 0.35, w * 0.75, abs(d))) * min(wide / w, 1.0);
    return vec2<f32>(deep, -sign(d) * deep * (1.0 - deep) * 3.0);
}

// `q`: metres along the wall and up. Kinds as in `house.rs`: concrete, brick, metal, glass,
// concrete as it was cast.
fn clad(kind: f32, own: f32, q: vec2<f32>, pixel: f32) -> Wall {
    var o: Wall;
    o.metal = 0.0;
    o.glass = 0.0;
    let near = 1.0 - smoothstep(0.01, 0.06, pixel);
    let broad = value_noise(q * 0.23 + own * 90.0);
    var grain = 0.5;
    if near > 0.0 {
        grain = mix(0.5, value_noise(q * 31.0), near);
    }
    if kind < 0.5 || kind > 3.5 {
        // Slabs with open joints, or boards left standing in the cast.
        let raw = kind > 3.5;
        let size = select(vec2<f32>(3.2, 1.30), vec2<f32>(2.4, 1.2), raw);
        let id = floor(q / size + 0.5);
        let one = corner(vec2<i32>(id) + vec2<i32>(i32(own * 31.0) * 7, 0));
        let a = groove(q.x, size.x, 0.022, pixel);
        let b = groove(q.y, size.y, 0.022, pixel);
        let joint = max(a.x, b.x);
        let hole = (fract(q / vec2<f32>(size.x * 0.5, size.y) + 0.25) - 0.5) * vec2<f32>(size.x * 0.5, size.y);
        let tie = (1.0 - smoothstep(0.018, 0.026 + pixel, length(hole))) * (1.0 - smoothstep(0.01, 0.05, pixel));
        let boards = select(0.0, value_noise(vec2<f32>(q.x * 1.3, floor(q.y * 9.0) * 3.7)) - 0.5, raw);
        o.tone = vec3<f32>((0.86 + 0.14 * one + 0.20 * (broad - 0.5) + 0.12 * (grain - 0.5) + 0.22 * boards) * (1.0 - 0.72 * joint) * (1.0 - 0.7 * tie));
        // Pits where air was trapped.
        o.rough = 0.80 + 0.12 * grain;
        o.lean = vec2<f32>(a.y, b.y) * 0.5;
        if near > 0.0 {
            let pit = step(0.93, hash(floor(q * 24.0) + own * 7.0)) * (1.0 - smoothstep(0.004, 0.02, pixel)) * (1.0 - smoothstep(0.004, 0.009, length(fract(q * 24.0) - 0.5) / 24.0));
            o.tone *= 1.0 - 0.45 * pit;
            o.lean += (vec2<f32>(value_noise(q * 14.0), value_noise(q * 14.0 + 9.0)) - 0.5) * 0.10 * near;
        }
    } else if kind < 1.5 {
        // Bricks in stretcher bond, each fired a little differently.
        let row = floor(q.y / 0.075);
        let x = q.x / 0.225 + 0.5 * (row - 2.0 * floor(row * 0.5));
        let id = vec2<i32>(i32(floor(x)), i32(row));
        let fired = corner(id + vec2<i32>(i32(own * 31.0) * 5, 3));
        let in_ = vec2<f32>(fract(x), fract(q.y / 0.075));
        let edge = min(min(in_.x, 1.0 - in_.x) * 0.225, min(in_.y, 1.0 - in_.y) * 0.075);
        let fine = 1.0 - smoothstep(0.012, 0.045, pixel);
        let mortar = (1.0 - smoothstep(0.0035, 0.0065 + pixel * 0.6, edge)) * fine;
        let tone = 0.72 + 0.50 * fired * fine + 0.25 * (1.0 - fine) + 0.22 * (broad - 0.5);
        let burnt = select(1.0, 0.58, fired > 0.94) * fine + (1.0 - fine);
        o.tone = mix(vec3<f32>(tone * burnt) * mix(vec3<f32>(1.0), vec3<f32>(1.06, 0.95, 0.88), fired), vec3<f32>(1.15, 1.75, 2.0), mortar * 0.62);
        o.rough = 0.88;
        let side = vec2<f32>(sign(in_.x - 0.5) * step(min(in_.x, 1.0 - in_.x) * 0.225, 0.012), sign(in_.y - 0.5) * step(min(in_.y, 1.0 - in_.y) * 0.075, 0.012));
        o.lean = side * 0.42 * fine;
        if near > 0.0 {
            o.lean += (vec2<f32>(value_noise(q * 60.0), value_noise(q * 60.0 + 5.0)) - 0.5) * 0.25 * near;
        }
    } else if kind < 2.5 {
        // Folded sheets, each hung a little out of true.
        let size = vec2<f32>(1.6, 0.65);
        let id = floor(q / size + 0.5);
        let one = corner(vec2<i32>(id) + vec2<i32>(i32(own * 31.0) * 3, 11));
        let a = groove(q.x, size.x, 0.014, pixel);
        let b = groove(q.y, size.y, 0.014, pixel);
        o.tone = vec3<f32>((0.90 + 0.14 * one + 0.10 * (broad - 0.5)) * (1.0 - 0.80 * max(a.x, b.x)));
        // Coated, and dull enough that it mirrors nothing in particular.
        o.metal = 0.20;
        o.rough = 0.67 + 0.05 * grain + 0.05 * one;
        o.lean = vec2<f32>(a.y, b.y) * 0.6 + (vec2<f32>(corner(vec2<i32>(id) + 5), corner(vec2<i32>(id) + 77)) - 0.5) * 0.020;
    } else {
        // Glass with the wall behind it.
        let size = vec2<f32>(1.6, 1.10);
        let id = floor(q / size + 0.5);
        let a = groove(q.x, size.x, 0.050, pixel);
        let b = groove(q.y, size.y, 0.036, pixel);
        let bar = max(a.x, b.x);
        let one = corner(vec2<i32>(id) + vec2<i32>(i32(own * 31.0), 2));
        o.tone = mix(vec3<f32>(0.85 + 0.35 * one), vec3<f32>(3.2, 2.6, 2.4), smoothstep(0.3, 0.7, bar));
        o.metal = 0.8 * smoothstep(0.3, 0.7, bar);
        o.rough = mix(0.06, 0.36, bar);
        o.glass = 1.0 - smoothstep(0.2, 0.6, bar);
        o.lean = (vec2<f32>(corner(vec2<i32>(id) + 5), corner(vec2<i32>(id) + 77)) - 0.5) * 0.014 + vec2<f32>(a.y, b.y) * 0.4;
    }
    return o;
}

// Years of weather, from patches as wide as a house to blots as wide as a hand.
fn weather(w: vec2<f32>, pixel: f32) -> f32 {
    let near = 1.0 - smoothstep(0.08, 0.5, pixel);
    var tone = 1.0 + (value_noise(w * 0.037) - 0.5) * 0.34 + (value_noise(w * 0.17 + 13.0) - 0.5) * 0.26;
    // The finer ones only where a pixel is.
    if near > 0.0 {
        tone += (value_noise(w * 0.83 + 5.0) - 0.5) * 0.16 * min(near * 2.0, 1.0) + (value_noise(w * 4.7) - 0.5) * 0.10 * near;
    }
    return tone;
}

@fragment
fn fragment(in: VertexOutput, @builtin(front_facing) is_front: bool) -> FragmentOutput {
    var pbr = pbr_input_from_standard_material(in, is_front);
    pbr.material.base_color = alpha_discard(pbr.material.flags, pbr.material.alpha_cutoff, pbr.material.base_color);

    let facing = clamp(dot(pbr.N, pbr.V), 0.0, 1.0);

    // Metres a pixel covers, and where feet and wheels have kept snow away.
    let size = max(length(dpdx(in.world_position.xyz)), length(dpdy(in.world_position.xyz)));
    var trodden = 0.0;
    if rooms.power.w > 3.5 {
        // The sea. Waves as they run over deep water, each as fast as its length allows, with
        // crests sharper than their troughs. Whatever is finer than a pixel leaves the picture
        // and makes the surface duller instead, so that nothing glitters by accident.
        let w = in.world_position.xz;
        let t = globals.time;
        let wind = 0.55 + 0.9 * rooms.ground.w;
        // Gusts darken whole stretches of it.
        let gust = 0.55 + 0.9 * value_noise(w * 0.0046 + vec2<f32>(t * 0.021, -t * 0.013)) * (0.6 + 0.8 * value_noise(w * 0.031 - t * 0.05));
        // Behind the quay the swell is gone.
        let open_ = smoothstep(-925.0, -1500.0, w.x) + smoothstep(1500.0, 1900.0, abs(w.y));
        let reach = mix(0.35, 1.0, clamp(open_, 0.0, 1.0));
        var lean = vec2<f32>(0.0);
        var high = 0.0;
        var lost = 0.0;
        var dir = vec2<f32>(0.86, 0.51);
        var long = 74.0;
        for (var k = 0; k < 14; k++) {
            let number = 6.2831853 / long;
            // Steeper ones on top of long ones.
            let steep = 0.030 * gust * wind * mix(reach, 1.0, smoothstep(30.0, 6.0, long));
            let seen = 1.0 - smoothstep(0.18, 0.50, size / long);
            let bend = value_noise(w / long * 0.21 + f32(k) * 11.0) * 6.0;
            let p = dot(w, dir) * number - t * sqrt(9.81 * number) + bend;
            let crest = pow(0.5 + 0.5 * sin(p), 1.8);
            lean += dir * cos(p) * (0.35 + crest) * steep * 1.7 * seen;
            high += crest * steep * seen * long;
            lost += steep * steep * (1.0 - seen);
            let turn = 1.9 + 0.7 * f32(k % 3);
            dir = vec2<f32>(dir.x * cos(turn) - dir.y * sin(turn), dir.x * sin(turn) + dir.y * cos(turn));
            // Most of them run with the wind.
            dir = normalize(dir + vec2<f32>(0.62, 0.36));
            long *= 0.66;
        }
        let near = 1.0 - smoothstep(0.01, 0.10, size);
        lean += (vec2<f32>(value_noise(w * 6.1 + t * 0.9), value_noise(w * 6.1 + 41.0 - t * 0.8)) - 0.5) * 0.075 * near * gust;
        let rain = drops(w, t) * 0.35 * rooms.ground.z * (1.0 - smoothstep(0.012, 0.07, size));
        pbr.N = normalize(vec3<f32>(-lean.x + rain.x, 1.0, -lean.y + rain.y));
        let up = clamp(dot(pbr.N, pbr.V), 0.0, 1.0);
        let shallow = 0.5 + 0.5 * value_noise(w * 0.013);
        // Green where light comes through the crest of a wave.
        let through = clamp(high * 0.35, 0.0, 1.0);
        var deep = mix(vec3<f32>(0.006, 0.021, 0.029), vec3<f32>(0.014, 0.050, 0.052), shallow * up);
        deep += vec3<f32>(0.010, 0.050, 0.044) * through * near;
        // White caps in a wind, and a line of foam along the quay.
        let lace = value_noise(w * 1.7 + t * 0.35) * 0.55 + value_noise(w * 5.3 - t * 0.5) * 0.45;
        let caps = smoothstep(0.62, 0.80, lace) * smoothstep(1.25, 2.1, high * gust * wind) * (1.0 - smoothstep(0.5, 3.0, size));
        let quay = (1.0 - smoothstep(0.0, 2.2 + 1.3 * lace, -(w.x + 925.0))) * step(w.x, -924.0) * step(abs(w.y), 1300.0) * smoothstep(0.35, 0.62, lace);
        let foam = clamp(caps + quay * 0.7, 0.0, 1.0);
        pbr.material.base_color = vec4<f32>(mix(deep, vec3<f32>(0.62, 0.66, 0.67), foam * 0.8), 1.0);
        pbr.material.perceptual_roughness = mix(clamp(0.05 + sqrt(lost) * 1.9, 0.05, 0.26), 0.8, foam);
        pbr.material.metallic = 0.0;
        pbr.material.reflectance = vec3<f32>(0.55);
        pbr.diffuse_occlusion = vec3<f32>(1.0);
@if(!PREPASS_PIPELINE) {
        let r = reflect(-pbr.V, pbr.N);
        let f = 0.03 + 0.97 * pow(1.0 - up, 5.0);
        // After dark only the open sky, and less of it: the lit houses that panes have opposite
        // them would turn all of the sea grey, out to the horizon.
        let day = smoothstep(0.03, 0.30, rooms.power.y);
        let way = vec3<f32>(r.x, abs(r.y), r.z);
        let open_sky = mix(rooms.sky_low.rgb, rooms.sky_top.rgb, pow(way.y, 0.42)) + rooms.sun_color.rgb * rooms.sun.w * pow(max(dot(way, rooms.sun.xyz), 0.0), 220.0) * 3.0;
        pbr.material.emissive += vec4<f32>(mix(open_sky * 0.30, mirrored(way, 0.0) * 0.8, day) * f, 0.0);
        pbr.specular_occlusion *= mix(0.62, 1.0, day);
}
    } else if rooms.power.w < -4.5 {
        // Outer wall of a house with rooms in it.
        let p = in.world_position.xyz;
        let n = normalize(in.world_normal);
        let along = select(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, 0.0, 1.0), abs(n.x) > 0.5);
        let side = dot(p, along);
@if(VERTEX_COLORS) {
        let code = u32(round(in.color.a * 255.0));
        let own = f32(code & 31u) / 31.0;
        let o = clad(f32(code >> 5u), own, vec2<f32>(side, p.y), size);
        let matte_ = 1.0 - o.glass;
        var runs = 0.0;
        if size < 1.5 && matte_ > 0.0 {
            runs = value_noise(vec2<f32>(side * 3.1, p.y * 0.12)) * value_noise(vec2<f32>(side * 0.83 + 9.0, p.y * 0.31));
        }
        var foot = 0.0;
        if p.y < 5.0 {
            foot = (1.0 - smoothstep(0.2, 5.0, p.y)) * (0.45 + 0.55 * value_noise(vec2<f32>(side * 0.7, p.y * 1.1)));
        }
        let washed = (1.0 - 0.26 * matte_ * smoothstep(0.30, 0.70, runs) * (1.0 - smoothstep(0.3, 1.5, size))) * (1.0 - 0.34 * matte_ * foot);
        pbr.material.base_color = vec4<f32>(in.color.rgb * o.tone * washed, 1.0);
        pbr.material.perceptual_roughness = o.rough;
        pbr.material.metallic = o.metal;
        pbr.material.reflectance = vec3<f32>(mix(0.42, 0.95, o.glass));
        pbr.diffuse_occlusion = vec3<f32>(1.0);
        pbr.N = normalize(n + along * o.lean.x + vec3<f32>(0.0, o.lean.y, 0.0));
        // In the picture made in one go nothing else mirrors the street.
@if(!PREPASS_PIPELINE) {
        let r = reflect(-pbr.V, pbr.N);
        let f = o.glass * (0.14 + 0.86 * pow(1.0 - clamp(dot(pbr.N, pbr.V), 0.0, 1.0), 4.0));
        pbr.material.emissive += vec4<f32>(mirrored(r, 1.0 - smoothstep(0.05, 0.5, size)) * f, 0.0);
        pbr.material.reflectance = mix(pbr.material.reflectance, vec3<f32>(0.3), o.glass);
}
}
    } else if rooms.power.w < -3.5 {
        // One of its panes from far away, and a room made up behind each bay.
        let n = normalize(in.world_normal);
        let tangent = normalize(in.world_tangent.xyz);
        let down = cross(n, tangent) * in.world_tangent.w;
        let ray = -pbr.V;
@if(VERTEX_COLORS) {
        let id = vec2<f32>(floor(in.uv.x / ROOM.x), round(in.color.a * 255.0));
        let near = 1.0 - smoothstep(0.35, 1.0, size);
        // Lamps are on at any hour; by day one hardly sees it.
        let power = max(rooms.power.x, 0.55);
        var seen = in.color.rgb * 0.34 * power + vec3<f32>(0.42, 0.45, 0.48) * 0.40 * rooms.power.y;
        if near > 0.0 {
            // Real storeys are half as high again as the made-up ones.
            let d = normalize(vec3<f32>(dot(ray, tangent), dot(ray, down) * 0.70, max(-dot(ray, n), 0.02)));
            let p = vec3<f32>(fract(in.uv.x / ROOM.x) * ROOM.x, clamp(in.uv.y * 0.70, 0.02, ROOM.y - 0.02), 0.0);
            seen = mix(seen, room(p, d, id, in.color.rgb, 0.85) / max(rooms.power.x, 0.001) * min(rooms.power.x, power) + in.color.rgb * 0.12 * (power - min(rooms.power.x, power)), near);
        }
        let pane = normalize(n + (tangent * (hash(id + 23.0) - 0.5) + down * (hash(id + 57.0) - 0.5)) * 0.014);
        let mirror = 0.11 + 0.89 * pow(1.0 - clamp(dot(pane, pbr.V), 0.0, 1.0), 4.6);
        pbr.material.base_color = vec4<f32>(0.016, 0.022, 0.026, 1.0);
        pbr.material.metallic = 0.0;
        pbr.material.perceptual_roughness = 0.05;
        pbr.diffuse_occlusion = vec3<f32>(1.0);
        pbr.N = pane;
@if(PREPASS_PIPELINE) {
        pbr.material.emissive = vec4<f32>(seen * (1.0 - mirror), pbr.material.emissive.a);
        pbr.material.reflectance = vec3<f32>(0.85);
} @else {
        pbr.material.emissive = vec4<f32>(seen * (1.0 - mirror) + mirrored(reflect(ray, pane), 1.0 - smoothstep(0.05, 0.5, size)) * mirror, pbr.material.emissive.a);
        pbr.material.reflectance = vec3<f32>(0.25);
}
}
    } else if rooms.power.w < -2.5 {
        // A shop: the pane, and through it the shop.
        let n = normalize(in.world_normal);
        let tangent = normalize(in.world_tangent.xyz);
        let down = cross(n, tangent) * in.world_tangent.w;
        let ray = -pbr.V;
@if(VERTEX_COLORS) {
        // Whole numbers come out of the triangle a hair off.
        let shop = vec3<f32>(in.color.rg, round(in.color.b));
        let bays = floor(shop.z / 16.0);
        let bay = shop.x / bays;
        let d = normalize(vec3<f32>(dot(ray, tangent), dot(ray, down), max(-dot(ray, n), 0.02)));
        let p = vec3<f32>(in.uv, 0.0);
        let near = 1.0 - smoothstep(0.05, 0.16, size);
        var seen = vec3<f32>(0.46, 0.36, 0.25) * (0.75 + 0.5 * hash(vec2<f32>(floor(shop.y * 999.0), 3.0))) * max(rooms.power.x, 0.62) + vec3<f32>(0.10, 0.11, 0.12) * rooms.power.y;
        if near > 0.0 {
            seen = mix(seen, inside_shop(p, d, shop, size), near);
        }
        // Frame and bars keep light off what is close behind them; from further off they
        // are only drawn.
        let in_bay = (fract(in.uv.x / bay) - 0.5) * bay;
        let to_bar = min(bay * 0.5 - abs(in_bay), min(in.uv.y + 0.02, 2.55 - in.uv.y));
        seen *= 0.62 + 0.38 * smoothstep(0.0, 0.16, to_bar);
        let far_off = smoothstep(0.030, 0.065, size);
        let bar = far_off * (1.0 - smoothstep(0.03, 0.03 + size, bay * 0.5 - abs(in_bay)));
        let foot = far_off * smoothstep(2.12, 2.16, in.uv.y);
        let solid = max(bar, foot) * 0.85;
        // Years on the street: a film where nobody wipes, runs from the head, hands at the
        // door, a sticker here and there.
        let w = vec2<f32>(in.uv.x + shop.y * 90.0, in.uv.y);
        let fine = 1.0 - smoothstep(0.01, 0.06, size);
        let edge = 1.0 - smoothstep(0.0, 0.24, to_bar + 0.07 * value_noise(w * 6.0));
        let runs = smoothstep(0.52, 0.80, value_noise(vec2<f32>(w.x * 6.5, w.y * 0.45))) * (1.0 - smoothstep(0.2, 1.7, in.uv.y));
        let splash = smoothstep(1.55, 2.5, in.uv.y) * (0.4 + 0.6 * value_noise(w * 4.0));
        let film = clamp(0.035 + 0.50 * edge * value_noise(w * 3.0) + 0.22 * runs * fine + 0.30 * splash, 0.0, 0.62);
        let note = hash(vec2<f32>(floor(in.uv.x / bay), shop.y * 77.0));
        let at = vec2<f32>(in_bay, in.uv.y - 1.15 - 0.4 * note);
        let paper = step(0.91, note) * step(abs(at.x), 0.15) * step(abs(at.y), 0.21) * near;
        let print = 0.5 + 0.5 * cos(vec3<f32>(0.0, 2.1, 4.2) + note * 40.0);
        let poster = mix(vec3<f32>(0.62, 0.60, 0.55), mix(vec3<f32>(dot(print, vec3<f32>(0.33))), print, 0.45) * 0.42, step(abs(at.x), 0.12) * step(-0.17, at.y) * step(at.y, 0.03));

        let id = floor(in.uv.x / bay) + shop.y * 50.0;
        let pane = normalize(n + tangent * (hash(vec2<f32>(id, 1.0)) - 0.5) * 0.014 + down * (hash(vec2<f32>(id, 2.0)) - 0.5) * 0.014);
        let facing_ = clamp(dot(pane, pbr.V), 0.0, 1.0);
        let mirror = 0.055 + 0.945 * pow(1.0 - facing_, 4.6);
        let cover = max(solid, paper);
        let through = seen * (1.0 - mirror) * (1.0 - film * 0.62) * (1.0 - cover);
        pbr.material.base_color = vec4<f32>(mix(mix(vec3<f32>(0.012, 0.016, 0.018), vec3<f32>(0.30, 0.29, 0.27), film * 0.42), select(vec3<f32>(0.05), poster, paper > solid), cover), 1.0);
        pbr.material.metallic = 0.0;
        pbr.material.perceptual_roughness = mix(0.045 + 0.34 * film, 0.6, cover);
        pbr.diffuse_occlusion = vec3<f32>(1.0);
@if(PREPASS_PIPELINE) {
        pbr.material.emissive = vec4<f32>(through, 1.0);
        pbr.material.reflectance = mix(vec3<f32>(0.75), vec3<f32>(0.35), cover);
        pbr.N = pane;
} @else {
        let r = reflect(ray, pane);
        pbr.material.emissive = vec4<f32>(through + mirrored(r, 1.0 - smoothstep(0.02, 0.2, size)) * mirror * (1.0 - film) * (1.0 - cover), 1.0);
        pbr.material.reflectance = vec3<f32>(0.25);
}
}
    } else if rooms.power.w > 0.5 {
        // Rain that has not dried: shallow pools where the roof dips, a damp rim
        // round them. World space, so no two roofs repeat.
        let w = in.world_position.xz;
        let pixel = max(length(dpdx(w)), length(dpdy(w)));
        if in.world_normal.y > 0.9 {
            var own = 0.0;
@if(VERTEX_COLORS) {
            let code = u32(round(in.color.a * 255.0));
            own = f32(code & 31u) / 31.0;
            let kind = f32(code >> 5u);
            if rooms.power.w < 1.5 {
                // Its picture twice, at another size and turned, one or the other by turns:
                // so nobody ever sees it repeat.
                let turn_ = mat2x2<f32>(0.527, 0.341, -0.341, 0.527);
                let mean = select(vec3<f32>(0.375, 0.366, 0.350), vec3<f32>(0.165, 0.155, 0.143), rooms.sky_top.w > 0.5);
                var grain = pbr.material.base_color.rgb / mean;
                let ux = dpdx(in.uv);
                let uy = dpdy(in.uv);
                // Out where its grain is a blur both are the same.
                let both_ = 1.0 - smoothstep(0.22, 0.40, pixel);
                if both_ > 0.0 {
                    let part = smoothstep(0.38, 0.62, value_noise(w * 0.47 + own * 80.0)) * both_;
                    if part > 0.0 {
                        grain = mix(grain, textureSampleGrad(glow_texture, glow_sampler, turn_ * in.uv + own * 3.7, turn_ * ux, turn_ * uy).rgb / mean, part);
                    }
                }
                let f = laid(kind, own, w, pixel, clamp(grain, vec3<f32>(0.0), vec3<f32>(2.4)), pbr.material.perceptual_roughness);
                pbr.material.base_color = vec4<f32>(f.color, 1.0);
                pbr.material.perceptual_roughness = f.rough;
                pbr.material.metallic = 0.0;
                pbr.N = normalize(pbr.N + vec3<f32>(f.lean.x, 0.0, f.lean.y));
            }
}
            var worn = weather(w + own * 700.0, pixel);
            if rooms.power.w > 1.5 && rooms.power.w < 2.5 {
                // Tyres polish two tracks in each lane, and oil drips between them.
                let street = abs(w - round(w / 100.0) * 100.0);
                let runs_x = street.y < street.x;
                let o = select(street.x, street.y, runs_x);
                let lane = abs(fract(o / 3.15) - 0.5) * 3.15;
                // Where streets cross, wheels go every way and polish nothing in particular.
                let far_off = (1.0 - smoothstep(0.3, 1.2, pixel)) * smoothstep(5.5, 9.5, max(street.x, street.y));
                let track = (1.0 - smoothstep(0.10, 0.42, abs(lane - 0.78))) * far_off;
                let oil = (1.0 - smoothstep(0.05, 0.40, lane)) * smoothstep(0.35, 0.75, value_noise(select(vec2<f32>(w.y * 0.35, 4.0), vec2<f32>(w.x * 0.35, 9.0), runs_x))) * far_off;
                worn *= (1.0 + 0.16 * track) * (1.0 - 0.30 * oil);
                pbr.material.perceptual_roughness -= 0.12 * track + 0.18 * oil;
                trodden = 0.35 + 0.65 * track;
            } else if rooms.power.w > 2.5 {
                trodden = 0.45 * value_noise(w * 0.7);
                // Joints every few slabs, stains, and gum trodden flat.
                let joint = max(line(w.x, 5.4, 0.022, pixel), line(w.y, 5.4, 0.022, pixel));
                let spot = floor(w * 2.3);
                let at = (fract(w * 2.3) - 0.5 - tilt(spot) * 0.6) / 2.3;
                let gum = step(0.86, hash(spot + 7.0)) * (1.0 - smoothstep(0.018, 0.026 + pixel, length(at))) * (1.0 - smoothstep(0.01, 0.04, pixel));
                worn *= (1.0 - 0.55 * joint) * (1.0 - 0.45 * gum) * (1.0 - 0.35 * cracks(w, pixel));
            }
            pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb * worn, pbr.material.base_color.a);
        }
        let broad = value_noise(w * 0.19) * 0.62 + value_noise(w * 0.47 + 19.0) * 0.27 + value_noise(w * 1.7) * 0.11;
        let level = smoothstep(0.75, 1.0, in.world_normal.y);
        // From high above, blotches would only be noise.
        let far = 1.0 - 0.75 * smoothstep(60.0, 260.0, distance(in.world_position.xyz, view.world_position.xyz));
        // Roads and pavements drain; the odd damp patch is left on them.
        let dry = select(0.0, 0.075, rooms.power.w > 1.5);
        let damp = smoothstep(0.50, 0.70, broad - dry) * level * far;
        let pool = smoothstep(0.665, 0.700, broad - dry) * level * far;
        let rough = mix(pbr.material.perceptual_roughness, 0.42, damp * 0.55);
        // Water has an edge: half wet is not half as smooth.
        pbr.material.perceptual_roughness = mix(rough, 0.06, smoothstep(0.55, 0.95, pool));
        pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb * mix(1.0, 0.80, damp) * mix(1.0, 0.70, pool), pbr.material.base_color.a);
        let up = normalize(in.world_normal);
        pbr.N = normalize(mix(pbr.N, up, pool));
        if pool > 0.0 {
            // A breath of wind on the water.
            let ripple = vec2<f32>(value_noise(w * 9.0) - 0.5, value_noise(w * 9.0 + 41.0) - 0.5) * 0.012;
            let wave = normalize(up + vec3<f32>(ripple.x, 0.0, ripple.y));
@if(PREPASS_PIPELINE) {
            pbr.N = normalize(mix(pbr.N, wave, pool));
            pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.04, pool);
            // Standing water on dark roofing, seen from running height.
            pbr.material.reflectance = mix(pbr.material.reflectance, vec3<f32>(0.85), pool);
            pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb * (1.0 - 0.45 * pool), pbr.material.base_color.a);
            pbr.material.metallic *= 1.0 - pool;
} @else {
            let r = reflect(-pbr.V, wave);
            // Stronger than real water, or it only reads as a stain at running height.
            let f = 0.10 + 0.90 * pow(1.0 - clamp(dot(up, pbr.V), 0.0, 1.0), 2.6);
            pbr.material.emissive += vec4<f32>(mirrored(r, 1.0) * f * pool * 0.9, 0.0);
}
        }
    } else {
        let cells = in.uv * CELLS;
        // Window cells per pixel decides how much of a room can be made out.
        let grain = max(length(dpdx(cells)), length(dpdy(cells)));
        let near = 1.0 - smoothstep(0.12, 0.34, grain);
        let clear = textureSample(orm_texture, orm_sampler, in.uv).a;
        // Up close a pixel is glass or it is not; far off it is some of both.
        let glass = mix(smoothstep(0.15, 0.85, clear), step(0.5, clear), near);
        // Rain has washed the walls unevenly, in streaks below the ledges, and the street
        // has blackened their feet.
        let p = in.world_position.xyz;
        let side = select(p.x, p.z, abs(in.world_normal.x) > 0.5);
        let fine = 1.0 - smoothstep(0.15, 0.8, grain);
        let broad = value_noise(vec2<f32>(side * 0.045, p.y * 0.038) + floor(p.xz / 60.0) * 3.1);
        var runs = 0.0;
        if fine > 0.0 {
            runs = value_noise(vec2<f32>(side * 3.3, p.y * 0.11)) * value_noise(vec2<f32>(side * 0.87 + 9.0, p.y * 0.29));
        }
        var foot = 0.0;
        if p.y < 7.0 {
            foot = (1.0 - smoothstep(0.3, 7.0, p.y)) * (0.5 + 0.5 * value_noise(vec2<f32>(side * 0.6, p.y * 0.9)));
        }
        let washed = (1.0 + (broad - 0.5) * 0.30) * (1.0 - 0.30 * smoothstep(0.30, 0.70, runs) * fine) * (1.0 - 0.30 * foot);
        pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb * washed, pbr.material.base_color.a);
        // Whole columns of bays are balconies, in houses people live in. They reach past the
        // glass that the picture knows of; the wall between them does not look into any room.
        var wide = glass;
        var recessed = false;
@if(VERTEX_COLORS) {
        let sign = u32(round(in.color.a * 255.0));
        if ((sign >> 5u) & 1u) == 1u && hash(vec2<f32>(floor(cells.x) + f32(sign & 31u) / 31.0 * 53.0, 3.0)) < 0.34 {
            recessed = true;
            let q = fract(cells) * ROOM.xy;
            if near > 0.0 && q.x > 0.33 && q.x < 2.87 && q.y > 0.29 && q.y < 3.17 {
                wide = 1.0;
            }
        }
}
        if wide > 0.01 {
            let n = normalize(in.world_normal);
            let tangent = normalize(in.world_tangent.xyz);
            let down = cross(n, tangent) * in.world_tangent.w;
            let ray = -pbr.V;
            let id = floor(cells);
            // The smallest useful mip holds one average colour per window.
            let lamp_raw = textureSampleLevel(glow_texture, glow_sampler, (id + 0.5) / CELLS, rooms.power.z).rgb;
            let level = max(lamp_raw.r, max(lamp_raw.g, lamp_raw.b));
            var lit = smoothstep(0.02, 0.10, level);
            var lamp = lamp_raw / max(level, 0.001);
            // Every house has habits: people live in it or work in it, one kind of lamp was
            // bought for all of it, some floors are to let and on some the cleaners are in.
            var own = 0.5;
            var homes = 0.0;
@if(VERTEX_COLORS) {
            let code = u32(round(in.color.a * 255.0));
            own = f32(code & 31u) / 31.0;
            homes = f32((code >> 5u) & 1u);
            let sort = f32(code >> 6u);
            let storey = hash(vec2<f32>(id.y + own * 311.0, 5.0 + own * 17.0));
            let here = hash(id * 1.7 + own * 77.0);
            let office = (1.0 - homes) * step(0.80, storey);
            lit = max(lit * step(here, 0.42 + 0.50 * fract(own * 5.0)) * step(0.24, storey + homes), office * step(0.08, here));
            let warm = mix(vec3<f32>(1.0, 0.64, 0.33), vec3<f32>(1.0, 0.80, 0.58), here);
            let cool = mix(vec3<f32>(1.0, 0.93, 0.82), vec3<f32>(0.78, 0.90, 1.0), step(0.35, own));
            lamp = mix(select(cool, warm, homes > 0.5 || sort < 1.0), lamp, 0.16);
            // Now and then a screen, a tank of fish, a bar.
            lamp = mix(lamp, select(vec3<f32>(0.30, 0.72, 0.70), vec3<f32>(1.0, 0.46, 0.14), here > 0.985), step(0.965, here) * (1.0 - office));
}
            let mood = 0.65 + 0.7 * hash(id + 7.7);
            // A room from far away: its light, its walls, some blinds.
            let hue = max(mix(vec3<f32>(dot(lamp, vec3<f32>(0.33))), lamp, 1.7), vec3<f32>(0.0));
            var seen = hue * lit * 0.40 * mood * rooms.power.x + vec3<f32>(0.42, 0.45, 0.48) * mood * 0.5 * rooms.power.y;
            if near > 0.0 && !recessed && rooms.power.w > -0.5 {
                let d = normalize(vec3<f32>(dot(ray, tangent), dot(ray, down), max(-dot(ray, n), 0.02)));
                let p = vec3<f32>(fract(cells) * ROOM.xy, 0.0);
                var inside = room(p, d, id, lamp, lit);
                // Blinds, some half way down.
                let drop = (hash(id + 71.9) - 0.62) * 2.2 * ROOM.y;
                if p.y < drop {
                    let slat = 0.55 + 0.45 * step(0.35, fract(p.y * 14.0));
                    inside = vec3<f32>(0.62, 0.59, 0.53) * slat * (lamp * lit * 0.55 * rooms.power.x + 0.55 * rooms.power.y);
                }
                seen = mix(seen, inside, near);
            }
            // No pane hangs quite true: each mirrors its own bit of the city.
            let loose = 0.030 * (1.0 - smoothstep(0.45, 1.3, grain));
            let pane = normalize(n + (tangent * (hash(id + 23.0) - 0.5) + down * (hash(id + 57.0) - 0.5)) * loose);
            let open = rooms.power.w < -0.5;
            if recessed {
                let q = fract(cells) * ROOM.xy;
                let inside_ = step(0.34, q.x) * step(q.x, 2.86) * step(0.30, q.y) * step(q.y, 3.16);
                var deep = vec3<f32>(0.10, 0.10, 0.105) * rooms.power.y + lamp * lit * 0.24 * rooms.power.x;
                if near > 0.0 {
                    let d = normalize(vec3<f32>(dot(ray, tangent), dot(ray, down), max(-dot(ray, n), 0.02)));
                    deep = mix(deep, balcony(vec3<f32>(q, 0.0), d, id, own, lamp, lit, size), near);
                }
                let k = mix(glass, inside_, near);
                pbr.material.emissive = vec4<f32>(mix(pbr.material.emissive.rgb, deep, k), pbr.material.emissive.a);
                pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb * (1.0 - k), pbr.material.base_color.a);
                pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 1.0, k);
                pbr.material.reflectance = mix(vec3<f32>(0.35), vec3<f32>(0.0), k);
                pbr.material.metallic *= 1.0 - k;
            } else if open {
                // No pane at all.
                seen = vec3<f32>(0.13, 0.14, 0.15) * rooms.power.y + lamp * lit * 0.30 * rooms.power.x;
                if near > 0.0 {
                    let d = normalize(vec3<f32>(dot(ray, tangent), dot(ray, down), max(-dot(ray, n), 0.02)));
                    seen = mix(seen, bare(vec3<f32>(fract(cells) * ROOM.xy, 0.0), d, id, lamp, lit), near);
                }
                pbr.material.emissive = vec4<f32>(mix(pbr.material.emissive.rgb, seen, glass), pbr.material.emissive.a);
                pbr.material.base_color = vec4<f32>(pbr.material.base_color.rgb * (1.0 - glass), pbr.material.base_color.a);
                pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 1.0, glass);
                pbr.material.reflectance = mix(vec3<f32>(0.35), vec3<f32>(0.0), glass);
            } else {
            let mirror = 0.20 + 0.80 * pow(1.0 - clamp(dot(pane, pbr.V), 0.0, 1.0), 4.0);
@if(PREPASS_PIPELINE) {
            // The pane itself is a dark mirror; what is behind it glows through.
            let through = seen * (1.0 - mirror) * 0.95;
            pbr.material.emissive = vec4<f32>(mix(pbr.material.emissive.rgb, through, glass), pbr.material.emissive.a);
            pbr.material.base_color = vec4<f32>(mix(pbr.material.base_color.rgb, vec3<f32>(0.020, 0.030, 0.036), glass), pbr.material.base_color.a);
            pbr.material.metallic *= 1.0 - glass;
            pbr.material.perceptual_roughness = mix(pbr.material.perceptual_roughness, 0.05, glass);
            pbr.material.reflectance = mix(pbr.material.reflectance, vec3<f32>(1.0), glass);
            pbr.N = normalize(mix(pbr.N, pane, glass));
} @else {
            let r = reflect(ray, pane);
            let shown = seen * (1.0 - mirror) * 0.95 + mirrored(r, 1.0 - smoothstep(0.05, 0.4, grain)) * mirror;
            pbr.material.emissive = vec4<f32>(mix(pbr.material.emissive.rgb, shown, glass), pbr.material.emissive.a);
            // The mirror above stands in for most of the sky's reflection.
            pbr.material.reflectance = mix(pbr.material.reflectance, vec3<f32>(0.30), glass);
}
            }
        }
    }

    if rooms.ground.x + rooms.ground.y > 0.001 && rooms.power.w < 3.5 {
        let dry = Soaked(pbr.material.base_color.rgb, pbr.material.perceptual_roughness, pbr.material.metallic, pbr.material.reflectance.g, pbr.N);
        let s = soaked(dry, in.world_position.xyz, normalize(in.world_normal), rooms.ground, globals.time, size, trodden);
        pbr.material.base_color = vec4<f32>(s.color, pbr.material.base_color.a);
        pbr.material.perceptual_roughness = s.rough;
        pbr.material.metallic = s.metal;
        pbr.material.reflectance = max(pbr.material.reflectance, vec3<f32>(s.shine));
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
