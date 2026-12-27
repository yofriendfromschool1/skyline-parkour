// AMD FidelityFX Super Resolution 1.0 (FSR 1): EASU makes a small picture large along
// its edges, RCAS sharpens what comes out.
//
// The algorithm and its constants are AMD's, from ffx_fsr1.h, written out here in WGSL:
//
// Copyright (c) 2021 Advanced Micro Devices, Inc. All rights reserved.
// Permission is hereby granted, free of charge, to any person obtaining a copy of this
// software and associated documentation files (the "Software"), to deal in the Software
// without restriction, including without limitation the rights to use, copy, modify,
// merge, publish, distribute, sublicense, and/or sell copies of the Software, and to
// permit persons to whom the Software is furnished to do so, subject to the following
// conditions: The above copyright notice and this permission notice shall be included in
// all copies or substantial portions of the Software. THE SOFTWARE IS PROVIDED "AS IS",
// WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
// WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.
// IN NO EVENT SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR
// OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
// OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

struct Setup {
    // Size of the small picture, and of the large one.
    from_size: vec2<f32>,
    to_size: vec2<f32>,
    // RCAS: 1 as sharp as it gets, halved with every stop. y: frame, for the dither.
    sharp: vec2<f32>,
    spare: vec2<f32>,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var edge_sampler: sampler;
@group(0) @binding(2) var<uniform> setup: Setup;

// Both work on what the eye makes of light, not on light itself.
fn to_eye(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(max(c, vec3<f32>(0.0)), vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}
fn to_light(c: vec3<f32>) -> vec3<f32> {
    return select(pow((max(c, vec3<f32>(0.0)) + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

struct Edge {
    dir: vec2<f32>,
    len: f32,
}

// Direction and length of an edge, from the plus shape around one of the four texels.
fn feel(e: ptr<function, Edge>, w: f32, a: f32, b: f32, c: f32, d: f32, f: f32) {
    let dc = d - c;
    let cb = c - b;
    let dir_x = d - b;
    var len_x = clamp(abs(dir_x) / max(max(abs(dc), abs(cb)), 1e-6), 0.0, 1.0);
    len_x *= len_x;
    let ec = f - c;
    let ca = c - a;
    let dir_y = f - a;
    var len_y = clamp(abs(dir_y) / max(max(abs(ec), abs(ca)), 1e-6), 0.0, 1.0);
    len_y *= len_y;
    (*e).dir += vec2<f32>(dir_x, dir_y) * w;
    (*e).len += (len_x + len_y) * w;
}

struct Taps {
    color: vec3<f32>,
    weight: f32,
}

// One of twelve taps of an approximated Lanczos kernel, turned and stretched along the
// edge.
fn tap(t: ptr<function, Taps>, off: vec2<f32>, dir: vec2<f32>, len: vec2<f32>, lob: f32, clp: f32, c: vec3<f32>) {
    let v = vec2<f32>(dot(off, dir), dot(off, vec2<f32>(-dir.y, dir.x))) * len;
    let d2 = min(dot(v, v), clp);
    var wb = 2.0 / 5.0 * d2 - 1.0;
    var wa = lob * d2 - 1.0;
    wb *= wb;
    wa *= wa;
    wb = 25.0 / 16.0 * wb - (25.0 / 16.0 - 1.0);
    let w = wb * wa;
    (*t).color += c * w;
    (*t).weight += w;
}

@fragment
fn easu(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let ip = floor(position.xy);
    let scale = setup.from_size / setup.to_size;
    var pp = ip * scale + 0.5 * scale - 0.5;
    let fp = floor(pp);
    pp -= fp;
    // Twelve texels in four gathers:
    //      b c
    //    e f g h
    //    i j k l
    //      n o
    let one = 1.0 / setup.from_size;
    let p0 = (fp + vec2<f32>(1.0, -1.0)) * one;
    let p1 = p0 + vec2<f32>(-1.0, 2.0) * one;
    let p2 = p0 + vec2<f32>(1.0, 2.0) * one;
    let p3 = p0 + vec2<f32>(0.0, 4.0) * one;
    let bczz_r = textureGather(0, picture, edge_sampler, p0);
    let bczz_g = textureGather(1, picture, edge_sampler, p0);
    let bczz_b = textureGather(2, picture, edge_sampler, p0);
    let ijfe_r = textureGather(0, picture, edge_sampler, p1);
    let ijfe_g = textureGather(1, picture, edge_sampler, p1);
    let ijfe_b = textureGather(2, picture, edge_sampler, p1);
    let klhg_r = textureGather(0, picture, edge_sampler, p2);
    let klhg_g = textureGather(1, picture, edge_sampler, p2);
    let klhg_b = textureGather(2, picture, edge_sampler, p2);
    let zzon_r = textureGather(0, picture, edge_sampler, p3);
    let zzon_g = textureGather(1, picture, edge_sampler, p3);
    let zzon_b = textureGather(2, picture, edge_sampler, p3);
    let bczz = bczz_b * 0.5 + bczz_r * 0.5 + bczz_g;
    let ijfe = ijfe_b * 0.5 + ijfe_r * 0.5 + ijfe_g;
    let klhg = klhg_b * 0.5 + klhg_r * 0.5 + klhg_g;
    let zzon = zzon_b * 0.5 + zzon_r * 0.5 + zzon_g;
    let b = bczz.x;
    let c = bczz.y;
    let i = ijfe.x;
    let j = ijfe.y;
    let f = ijfe.z;
    let e = ijfe.w;
    let k = klhg.x;
    let l = klhg.y;
    let h = klhg.z;
    let g = klhg.w;
    let o = zzon.z;
    let n = zzon.w;
    var edge = Edge(vec2<f32>(0.0), 0.0);
    feel(&edge, (1.0 - pp.x) * (1.0 - pp.y), b, e, f, g, j);
    feel(&edge, pp.x * (1.0 - pp.y), c, f, g, h, k);
    feel(&edge, (1.0 - pp.x) * pp.y, f, i, j, k, n);
    feel(&edge, pp.x * pp.y, g, j, k, l, o);
    let d2 = dot(edge.dir, edge.dir);
    let none = d2 < 1.0 / 32768.0;
    let dir = select(edge.dir * inverseSqrt(max(d2, 1e-12)), vec2<f32>(1.0, 0.0), none);
    var len = edge.len * 0.5;
    len *= len;
    let stretch = dot(dir, dir) / max(max(abs(dir.x), abs(dir.y)), 1e-6);
    let len2 = vec2<f32>(1.0 + (stretch - 1.0) * len, 1.0 - 0.5 * len);
    let lob = 0.5 + ((1.0 / 4.0 - 0.04) - 0.5) * len;
    let clp = 1.0 / lob;
    let cf = vec3<f32>(ijfe_r.z, ijfe_g.z, ijfe_b.z);
    let cg = vec3<f32>(klhg_r.w, klhg_g.w, klhg_b.w);
    let cj = vec3<f32>(ijfe_r.y, ijfe_g.y, ijfe_b.y);
    let ck = vec3<f32>(klhg_r.x, klhg_g.x, klhg_b.x);
    let low = min(min(cf, cg), min(cj, ck));
    let high = max(max(cf, cg), max(cj, ck));
    var t = Taps(vec3<f32>(0.0), 0.0);
    tap(&t, vec2<f32>(0.0, -1.0) - pp, dir, len2, lob, clp, vec3<f32>(bczz_r.x, bczz_g.x, bczz_b.x));
    tap(&t, vec2<f32>(1.0, -1.0) - pp, dir, len2, lob, clp, vec3<f32>(bczz_r.y, bczz_g.y, bczz_b.y));
    tap(&t, vec2<f32>(-1.0, 1.0) - pp, dir, len2, lob, clp, vec3<f32>(ijfe_r.x, ijfe_g.x, ijfe_b.x));
    tap(&t, vec2<f32>(0.0, 1.0) - pp, dir, len2, lob, clp, cj);
    tap(&t, vec2<f32>(0.0, 0.0) - pp, dir, len2, lob, clp, cf);
    tap(&t, vec2<f32>(-1.0, 0.0) - pp, dir, len2, lob, clp, vec3<f32>(ijfe_r.w, ijfe_g.w, ijfe_b.w));
    tap(&t, vec2<f32>(1.0, 1.0) - pp, dir, len2, lob, clp, ck);
    tap(&t, vec2<f32>(2.0, 1.0) - pp, dir, len2, lob, clp, vec3<f32>(klhg_r.y, klhg_g.y, klhg_b.y));
    tap(&t, vec2<f32>(2.0, 0.0) - pp, dir, len2, lob, clp, vec3<f32>(klhg_r.z, klhg_g.z, klhg_b.z));
    tap(&t, vec2<f32>(1.0, 0.0) - pp, dir, len2, lob, clp, cg);
    tap(&t, vec2<f32>(1.0, 2.0) - pp, dir, len2, lob, clp, vec3<f32>(zzon_r.z, zzon_g.z, zzon_b.z));
    tap(&t, vec2<f32>(0.0, 2.0) - pp, dir, len2, lob, clp, vec3<f32>(zzon_r.w, zzon_g.w, zzon_b.w));
    let pix = min(high, max(low, t.color / t.weight));
    return vec4<f32>(to_light(pix), 1.0);
}

fn texel(p: vec2<i32>) -> vec3<f32> {
    let size = vec2<i32>(setup.to_size);
    return to_eye(textureLoad(picture, clamp(p, vec2<i32>(0), size - 1), 0).rgb);
}

@fragment
fn rcas(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let p = vec2<i32>(position.xy);
    let b = texel(p + vec2<i32>(0, -1));
    let d = texel(p + vec2<i32>(-1, 0));
    let e = texel(p);
    let f = texel(p + vec2<i32>(1, 0));
    let h = texel(p + vec2<i32>(0, 1));
    let low = min(min(b, d), min(f, h));
    let high = max(max(b, d), max(f, h));
    // The furthest it may go without leaving the range of what is there.
    let hit_low = min(low, e) / max(4.0 * high, vec3<f32>(1e-5));
    let hit_high = (1.0 - max(high, e)) / min(4.0 * low - 4.0, vec3<f32>(-1e-5));
    let lobes = max(-hit_low, hit_high);
    let limit = 0.25 - 1.0 / 16.0;
    let lobe = max(-limit, min(max(lobes.r, max(lobes.g, lobes.b)), 0.0)) * setup.sharp.x;
    var c = (lobe * (b + d + h + f) + e) / (4.0 * lobe + 1.0);
    // Smooth skies would show steps in eight bits.
    let q = position.xy + 5.588238 * setup.sharp.y;
    let noise = fract(52.9829189 * fract(dot(q, vec2<f32>(0.06711056, 0.00583715))));
    c += (noise - 0.5) / 255.0;
    return vec4<f32>(to_light(clamp(c, vec3<f32>(0.0), vec3<f32>(1.0))), 1.0);
}
