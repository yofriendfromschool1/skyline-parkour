// Turning the finished picture to where the mouse is now.
//
// `latch` runs once, when the picture is done, and asks how far the hand has come since the
// picture was begun. `warp` draws every pixel anew from where it was in the old view; hands
// and body, which turn with the eyes, stay. What was not in the old view, beyond its edge
// or behind a hand, comes from the picture before (`remember`), or from what is around it.

struct Turn {
    // The view the picture was made with, taken apart: back out of it, its pitch, its roll.
    back: mat4x4<f32>,
    tilt: mat4x4<f32>,
    bank: mat4x4<f32>,
    // From this view into that of the picture before.
    past: mat4x4<f32>,
    // Radians for a count of the mouse, and how far up and down there is room.
    rate: vec4<f32>,
    // Counts that went into the view.
    seen: vec4<i32>,
    // Half the view's width and height at one metre, nearest distance, and whether there
    // is a picture before.
    lens: vec4<f32>,
    // What the camera goes round, as it sees it; w: 1 where it does.
    pivot: vec4<f32>,
    // Pairs of ends of what belongs to the runner: radius, and 1 for what stays where it
    // is, 2 for what turns with the eyes but does not nod with them.
    own: array<vec4<f32>, 8>,
    // The floor and the wall the runner touches, which are neither: which way they face,
    // and how far along that they are.
    touch: array<vec4<f32>, 2>,
}

struct Latched {
    // Rows of the turn from the new view into the old one, and of its nod alone.
    turn: array<vec4<f32>, 3>,
    nod: array<vec4<f32>, 3>,
    // How far, in radians; z: 1 if at all.
    by: vec4<f32>,
    counts: vec4<i32>,
}

@group(0) @binding(0) var<uniform> how: Turn;
@group(0) @binding(1) var picture: texture_2d<f32>;

@group(1) @binding(0) var<storage, read> hand: array<i32, 4>;
@group(1) @binding(1) var<storage, read_write> to_latch: Latched;

fn about_y(a: f32) -> mat3x3<f32> {
    let s = sin(a);
    let c = cos(a);
    return mat3x3<f32>(vec3<f32>(c, 0.0, -s), vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(s, 0.0, c));
}
fn about_x(a: f32) -> mat3x3<f32> {
    let s = sin(a);
    let c = cos(a);
    return mat3x3<f32>(vec3<f32>(1.0, 0.0, 0.0), vec3<f32>(0.0, c, s), vec3<f32>(0.0, -s, c));
}
fn upper(m: mat4x4<f32>) -> mat3x3<f32> {
    return mat3x3<f32>(m[0].xyz, m[1].xyz, m[2].xyz);
}

@compute @workgroup_size(1)
fn latch() {
    // Looking at the picture makes the card finish it first: only then is the hand asked.
    let done = textureLoad(picture, vec2<i32>(0), 0).x;
    let now = vec2<i32>(hand[0], hand[1]) + select(0, 1, done < -1e30);
    let moved = vec2<f32>(now - how.seen.xy);
    // After a hitch not half the way round: there would be nothing to show.
    let yaw = clamp(-moved.x * how.rate.x, -0.70, 0.70);
    let pitch = clamp(-moved.y * how.rate.y, how.rate.z, how.rate.w);
    let nod = upper(how.back) * upper(how.tilt) * about_x(pitch) * upper(how.bank);
    let turn = upper(how.back) * about_y(yaw) * upper(how.tilt) * about_x(pitch) * upper(how.bank);
    let a = transpose(turn);
    let b = transpose(nod);
    for (var k = 0; k < 3; k++) {
        to_latch.turn[k] = vec4<f32>(a[k], 0.0);
        to_latch.nod[k] = vec4<f32>(b[k], 0.0);
    }
    to_latch.by = vec4<f32>(yaw, pitch, select(0.0, 1.0, abs(yaw) + abs(pitch) > 1e-6), 0.0);
    to_latch.counts = vec4<i32>(now, how.seen.xy);
}

@group(1) @binding(0) var<storage, read> latched: Latched;
@group(1) @binding(1) var smooth_: sampler;
@group(1) @binding(2) var before: texture_2d<f32>;
@if(MANY) @group(1) @binding(3) var deep_: texture_depth_multisampled_2d;
@if(!MANY) @group(1) @binding(3) var deep_: texture_depth_2d;

// Metres ahead of the camera.
fn deep(uv: vec2<f32>) -> f32 {
    let size = vec2<f32>(textureDimensions(deep_));
    let at = clamp(vec2<i32>(uv * size), vec2<i32>(0), vec2<i32>(size) - 1);
    return how.lens.z / max(textureLoad(deep_, at, 0), 1e-6);
}
fn ray(uv: vec2<f32>) -> vec3<f32> {
    return vec3<f32>((uv.x * 2.0 - 1.0) * how.lens.x, (1.0 - uv.y * 2.0) * how.lens.y, -1.0);
}
fn onto(p: vec3<f32>) -> vec2<f32> {
    let q = p.xy / (max(-p.z, 1e-4) * how.lens.xy);
    return vec2<f32>(q.x * 0.5 + 0.5, 0.5 - q.y * 0.5);
}

// Whose is it: 0 the city's, 1 and 2 the runner's own. To take from, the soft edge of a hand
// is hand; to keep, only what really is.
fn whose(uv: vec2<f32>) -> i32 {
    return whose_within(uv, 1.75);
}
fn whose_within(uv: vec2<f32>, soft: f32) -> i32 {
    // The nearest of a few.
    let px = soft / vec2<f32>(textureDimensions(picture));
    var z = deep(uv);
    var at = uv;
    for (var k = 0; k < 4; k++) {
        let o = uv + px * vec2<f32>(f32(k & 1) * 2.0 - 1.0, f32(k >> 1) * 2.0 - 1.0);
        let d = deep(o);
        if d < z {
            z = d;
            at = o;
        }
    }
    if z > 9.0 {
        return 0;
    }
    let p = ray(at) * z;
    if dot(p, how.touch[0].xyz) < how.touch[0].w || dot(p, how.touch[1].xyz) < how.touch[1].w {
        return 0;
    }
    for (var k = 0; k < 8; k += 2) {
        let a = how.own[k];
        let b = how.own[k + 1];
        if b.w > 0.5 {
            let along = b.xyz - a.xyz;
            let t = clamp(dot(p - a.xyz, along) / max(dot(along, along), 1e-6), 0.0, 1.0);
            if distance(p, a.xyz + along * t) < a.w {
                return i32(b.w + 0.5);
            }
        }
    }
    return 0;
}

// As sharp as it was, between pixels as well: Catmull and Rom's curve in five looks.
fn sharp(uv: vec2<f32>) -> vec3<f32> {
    let size = vec2<f32>(textureDimensions(picture));
    let at = uv * size;
    let mid = floor(at - 0.5) + 0.5;
    let f = at - mid;
    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);
    let w12 = w1 + w2;
    let p0 = (mid - 1.0) / size;
    let p12 = (mid + w2 / w12) / size;
    let p3 = (mid + 2.0) / size;
    var c = textureSampleLevel(picture, smooth_, p12, 0.0).rgb * (w12.x * w12.y);
    c += textureSampleLevel(picture, smooth_, vec2<f32>(p12.x, p0.y), 0.0).rgb * (w12.x * w0.y);
    c += textureSampleLevel(picture, smooth_, vec2<f32>(p0.x, p12.y), 0.0).rgb * (w0.x * w12.y);
    c += textureSampleLevel(picture, smooth_, vec2<f32>(p3.x, p12.y), 0.0).rgb * (w3.x * w12.y);
    c += textureSampleLevel(picture, smooth_, vec2<f32>(p12.x, p3.y), 0.0).rgb * (w12.x * w3.y);
    let all = w12.x * w12.y + w12.x * w0.y + w0.x * w12.y + w3.x * w12.y + w12.x * w3.y;
    // Never brighter or darker than what is around: no lines along strong edges.
    let o = vec2<i32>(mid - 0.5);
    let top = vec2<i32>(size) - 1;
    let q0 = textureLoad(picture, clamp(o, vec2<i32>(0), top), 0).rgb;
    let q1 = textureLoad(picture, clamp(o + vec2<i32>(1, 0), vec2<i32>(0), top), 0).rgb;
    let q2 = textureLoad(picture, clamp(o + vec2<i32>(0, 1), vec2<i32>(0), top), 0).rgb;
    let q3 = textureLoad(picture, clamp(o + vec2<i32>(1, 1), vec2<i32>(0), top), 0).rgb;
    return clamp(c / all, min(min(q0, q1), min(q2, q3)), max(max(q0, q1), max(q2, q3)));
}

fn apply(rows: array<vec4<f32>, 3>, v: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(dot(rows[0].xyz, v), dot(rows[1].xyz, v), dot(rows[2].xyz, v));
}
fn undo(rows: array<vec4<f32>, 3>, v: vec3<f32>) -> vec3<f32> {
    return rows[0].xyz * v.x + rows[1].xyz * v.y + rows[2].xyz * v.z;
}

// Where in the old view the city stood that is at `uv` in the new one.
fn origin(uv: vec2<f32>) -> vec3<f32> {
    let d = ray(uv);
    var p = apply(latched.turn, d);
    if how.pivot.w > 0.5 {
        // The camera itself moves, round the runner: near things more than far ones.
        let c = how.pivot.xyz;
        for (var k = 0; k < 4; k++) {
            let z = deep(clamp(onto(p), vec2<f32>(0.001), vec2<f32>(0.999)));
            let there = p * (z / max(-p.z, 1e-3));
            let far = max(-(undo(latched.turn, there - c) + c).z, 0.05);
            p = apply(latched.turn, d * far - c) + c;
        }
    }
    return p;
}

fn inside(uv: vec2<f32>) -> bool {
    return all(uv >= vec2<f32>(0.0)) && all(uv <= vec2<f32>(1.0));
}

// For what the old view did not have.
fn fill(uv: vec2<f32>, p: vec3<f32>, from_: vec2<f32>) -> vec3<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(picture));
    let edge = clamp(from_, px, 1.0 - px);
    if how.lens.w > 0.5 && p.z < -0.05 {
        // The picture before may have seen it.
        var z = deep(edge);
        if whose(edge) != 0 {
            z = 25.0;
        }
        let q = (how.past * vec4<f32>(p * (min(z, 2000.0) / -p.z), 1.0)).xyz;
        let at = onto(q);
        if q.z < -0.05 && all(at > px * 3.0) && all(at < 1.0 - px * 3.0) {
            let old = textureSampleLevel(before, smooth_, at, 0.0);
            // Hands are marked below zero, and so is what is next to them.
            if old.a > z * 0.25 {
                return old.rgb;
            }
        }
    }
    var at = from_;
    if !inside(from_) || p.z >= -0.05 {
        // Beyond the edge: what is inside of it, folded over, a little softer further out.
        at = folded_back(p, px);
        if whose(at) == 0 {
            let r = px * (0.6 + 1.6 * min(length((from_ - edge) / vec2<f32>(0.20)), 1.0));
            var sum = sharp(at) * 2.0;
            var all_ = 2.0;
            for (var k = 0; k < 4; k++) {
                let o = at + r * vec2<f32>(f32(k & 1) * 2.0 - 1.0, f32(k >> 1) * 2.0 - 1.0);
                if whose(o) == 0 {
                    sum += textureSampleLevel(picture, smooth_, o, 0.0).rgb;
                    all_ += 1.0;
                }
            }
            return sum / all_;
        }
    }
    return beside(at, uv - from_);
}

// Folded at the edge as a mirror standing there would, by angles: on the screen itself what
// is far beyond would be stretched to streaks.
fn folded_back(p: vec3<f32>, px: vec2<f32>) -> vec2<f32> {
    let round = atan2(p.x, -p.z);
    let wide = atan(how.lens.x) * 0.996;
    let steep = p.y / max(length(p.xz), 1e-4);
    // To and fro between both edges, however far.
    let k = abs(fract((round + wide) / (4.0 * wide)) * 2.0 - 1.0);
    let back = (1.0 - 2.0 * k) * wide;
    let q = vec3<f32>(sin(back), steep, -cos(back));
    var uv = onto(q);
    uv.y = 1.0 - abs(1.0 - abs(uv.y));
    return clamp(uv, px, 1.0 - px);
}

// Behind a hand: find where it ends, both ways along the turn, and fold there.
fn beside(from_: vec2<f32>, way: vec2<f32>) -> vec3<f32> {
    let px = 1.0 / vec2<f32>(textureDimensions(picture));
    let long = max(length(way), px.y * 4.0);
    let step = way / max(length(way), 1e-6) * (long * 0.20 + px.y * 2.0);
    var sum = vec3<f32>(0.0);
    var all_ = 0.0;
    for (var side = 0; side < 2; side++) {
        let s = select(-step, step, side == 0);
        for (var k = 1; k <= 14; k++) {
            // Longer steps further out: a whole arm may be in the way.
            let far = f32(k) * (1.0 + 0.12 * f32(k));
            let at = from_ + s * far;
            if !inside(at) {
                break;
            }
            if whose(at) == 0 {
                // Where exactly between this step and the last it ended.
                var hand = f32(k - 1) * (1.0 + 0.12 * f32(k - 1));
                var free = far;
                for (var n = 0; n < 5; n++) {
                    let mid = (hand + free) * 0.5;
                    if whose(from_ + s * mid) == 0 {
                        free = mid;
                    } else {
                        hand = mid;
                    }
                }
                let folded = from_ + s * free * 2.0;
                let good = inside(folded) && whose(folded) == 0;
                let w = 1.0 / (free * free + 0.05);
                sum += textureSampleLevel(picture, smooth_, select(at, folded, good), 0.0).rgb * w;
                all_ += w;
                break;
            }
        }
    }
    if all_ > 0.0 {
        return sum / all_;
    }
    return textureSampleLevel(picture, smooth_, clamp(from_, px, 1.0 - px), 0.0).rgb;
}

@fragment
fn warp(@builtin(position) at: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let here = vec2<i32>(at.xy);
    // A hand at rest changes nothing, not one bit.
    if latched.by.z < 0.5 {
        return textureLoad(picture, here, 0);
    }
    let own = whose_within(uv, 0.7);
    if own == 1 {
        return textureLoad(picture, here, 0);
    }
    if own == 2 {
        let from_ = onto(apply(latched.nod, ray(uv)));
        // Arms before the body are the runner's as well.
        if inside(from_) && whose(from_) != 0 {
            return vec4<f32>(sharp(from_), 1.0);
        }
    }
    let p = origin(uv);
    let from_ = onto(p);
    if p.z < -0.05 && inside(from_) && whose(from_) == 0 {
        return vec4<f32>(sharp(from_), 1.0);
    }
    return vec4<f32>(fill(uv, p, from_), 1.0);
}

// Half as large, for the next picture: colour, and how far off, or that it was a hand.
@fragment
fn remember(@builtin(position) at: vec4<f32>, @location(0) uv: vec2<f32>) -> @location(0) vec4<f32> {
    let far = select(-1.0, deep(uv), whose(uv) == 0);
    return vec4<f32>(textureSampleLevel(picture, smooth_, uv, 0.0).rgb, far);
}
