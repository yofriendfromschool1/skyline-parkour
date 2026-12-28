// Rain and snow. A box of drops goes with the camera; each has a place of its own in it,
// comes in again at the other side when it has fallen out, and so belongs to the world and
// not to the view.

import bevy_pbr::render::mesh_view_bindings::view;

struct Falling {
    // How they move, metres a second; w: seconds.
    way: vec4<f32>,
    // Size of the box; w: 1 for snow.
    box_: vec4<f32>,
    // Light on them; w: how much there is of them.
    light: vec4<f32>,
    // Length and breadth of one, how near they come, share that is there at all.
    shape: vec4<f32>,
}

@group(constants::MATERIAL_BIND_GROUP) @binding(0) var<uniform> f: Falling;

struct In {
    // Its place in the box, 0 to 1.
    @location(0) place: vec3<f32>,
    // Which corner, and a number of its own in the third.
    @location(1) corner: vec3<f32>,
}

struct Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) seen: f32,
}

@vertex
fn vertex(in: In) -> Out {
    var out: Out;
    let own = in.corner.z;
    let snow = f.box_.w > 0.5;
    let t = f.way.w;
    var way = f.way.xyz * (0.82 + 0.36 * own);
    var p = in.place * f.box_.xyz + way * t;
    if snow {
        // Every flake swings its own way.
        let a = own * 61.0;
        p += vec3<f32>(sin(t * (0.7 + own) + a), 0.35 * sin(t * 1.7 + a * 1.3), cos(t * (0.9 + 0.8 * own) + a * 2.1)) * (0.35 + 0.5 * own);
        p += vec3<f32>(sin(t * 0.31 + p.y * 0.23), 0.0, cos(t * 0.27 + p.y * 0.19)) * 0.9;
    }
    let cam = view.world_position;
    p = cam + (fract((p - cam) / f.box_.xyz + 0.5) - 0.5) * f.box_.xyz;
    let to = p - cam;
    let far = max(length(to), 0.05);
    let eye = to / far;
    // One pixel wide at least, and paler for what that adds.
    let pixel = far * 2.0 / (view.clip_from_view[1][1] * view.viewport.w);
    let broad = f.shape.y * (0.7 + 0.6 * own);
    let wide = max(broad, pixel * 0.9);
    var along: vec3<f32>;
    var across: vec3<f32>;
    var long_: f32;
    if snow {
        along = normalize(cross(eye, vec3<f32>(0.0, 1.0, 0.001)));
        across = cross(along, eye);
        long_ = wide;
    } else {
        along = normalize(way);
        across = normalize(cross(eye, along));
        long_ = f.shape.x * (0.6 + 0.8 * own);
    }
    let q = p + along * in.corner.x * long_ + across * in.corner.y * wide;
    out.clip = view.clip_from_world * vec4<f32>(q, 1.0);
    out.at = in.corner.xy;
    let edge = 1.0 - smoothstep(0.36, 0.5, max(abs(to.x) / f.box_.x, abs(to.z) / f.box_.z));
    out.seen = edge * smoothstep(f.shape.z, f.shape.z * 1.8 + 0.4, far) * min(broad / wide, 1.0) * step(fract(own * 97.3), f.shape.w);
    return out;
}

@fragment
fn fragment(in: Out) -> @location(0) vec4<f32> {
    var a: f32;
    if f.box_.w > 0.5 {
        a = 1.0 - smoothstep(0.25, 1.0, length(in.at));
    } else {
        a = (1.0 - abs(in.at.y)) * (1.0 - in.at.x * in.at.x);
    }
    a *= in.seen * f.light.w;
    if a < 0.003 {
        discard;
    }
    return vec4<f32>(f.light.rgb, a);
}
