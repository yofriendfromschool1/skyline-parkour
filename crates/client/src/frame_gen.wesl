// Native GPU 2x Motion-Vector Frame Generation shader.
//
// Two entry points sharing one fullscreen triangle vertex shader:
//   - `capture_prepass`: captures MainCamera's MotionVectorPrepass + DepthPrepass into
//     persistent FG history textures (Rg16Float motion, R32Float depth, Depth32Float depth)
//     so both interpolation and odd-frame Frame Warp have clean, format-agnostic inputs.
//   - `present`:
//       mode == 0 -> present cached real rendered frame R_k (odd frames where 3D/RT/PT is skipped!)
//       mode == 1 -> true bidirectional motion-vector + depth-aware optical-flow midpoint I_{k-0.5}
//       mode == 2 -> side-by-side QA split (left: real rendered R_k, right: interpolated I_{k-0.5})

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct FgUniform {
    // x: mode (0=present real, 1=interpolate t=0.5, 2=QA split), y: blend t (0.5),
    // z: 1/width, w: 1/height
    params: vec4<f32>,
    // x: 1/motion_width, y: 1/motion_height, z: 0, w: 0
    prepass_inv: vec4<f32>,
}

// --- Pass 1: capture MainCamera prepass (depth + motion vectors) --------------------

@group(0) @binding(0) var src_depth: texture_depth_2d;
@group(0) @binding(1) var src_motion: texture_2d<f32>;

struct CaptureOut {
    @location(0) motion: vec2<f32>,
    @location(1) depth_f: f32,
    @builtin(frag_depth) depth: f32,
}

@fragment
fn capture_prepass(in: FullscreenVertexOutput) -> CaptureOut {
    let dim_d = vec2<i32>(textureDimensions(src_depth));
    let dim_m = vec2<i32>(textureDimensions(src_motion));
    let pd = clamp(vec2<i32>(in.uv * vec2<f32>(dim_d)), vec2<i32>(0), dim_d - 1);
    let pm = clamp(vec2<i32>(in.uv * vec2<f32>(dim_m)), vec2<i32>(0), dim_m - 1);
    let d = textureLoad(src_depth, pd, 0);
    let mv = textureLoad(src_motion, pm, 0).xy;
    var out: CaptureOut;
    out.motion = mv;
    out.depth_f = d;
    out.depth = d;
    return out;
}

// --- Pass 2: bidirectional optical-flow interpolation & presentation ----------------

@group(0) @binding(0) var<uniform> fg: FgUniform;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var prev_color: texture_2d<f32>;
@group(0) @binding(3) var curr_color: texture_2d<f32>;
@group(0) @binding(4) var prev_depth: texture_2d<f32>;
@group(0) @binding(5) var curr_depth: texture_2d<f32>;
@group(0) @binding(6) var motion_tex: texture_2d<f32>;

fn luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.299, 0.587, 0.114));
}

fn in_bounds(uv: vec2<f32>) -> bool {
    return all(uv >= vec2<f32>(0.001)) && all(uv <= vec2<f32>(0.999));
}

fn sample_depth(tex: texture_2d<f32>, uv: vec2<f32>) -> f32 {
    let dim = vec2<i32>(textureDimensions(tex));
    let p = clamp(vec2<i32>(uv * vec2<f32>(dim)), vec2<i32>(0), dim - 1);
    return textureLoad(tex, p, 0).r;
}

fn sample_motion(uv: vec2<f32>) -> vec2<f32> {
    let dim = vec2<i32>(textureDimensions(motion_tex));
    let p = clamp(vec2<i32>(uv * vec2<f32>(dim)), vec2<i32>(0), dim - 1);
    return textureLoad(motion_tex, p, 0).xy;
}

// Foreground-aware 5-tap cross motion dilation (Bevy uses reversed-Z: larger depth = closer).
fn dilated_motion(uv: vec2<f32>) -> vec2<f32> {
    let step = fg.prepass_inv.xy * 1.5;
    let offsets = array<vec2<f32>, 5>(
        vec2<f32>(0.0, 0.0),
        vec2<f32>(step.x, 0.0),
        vec2<f32>(-step.x, 0.0),
        vec2<f32>(0.0, step.y),
        vec2<f32>(0.0, -step.y),
    );
    var best_d = -1.0;
    var best_mv = vec2<f32>(0.0);
    for (var i = 0; i < 5; i++) {
        let q = clamp(uv + offsets[i], vec2<f32>(0.0), vec2<f32>(1.0));
        let d = sample_depth(curr_depth, q);
        if d > best_d {
            best_d = d;
            best_mv = sample_motion(q);
        }
    }
    // Clamp extreme outlier vectors (e.g. geometry popping near near-plane) cleanly.
    let len = length(best_mv);
    if len > 0.28 {
        best_mv *= 0.28 / len;
    }
    return best_mv;
}

fn interpolate_mid(uv: vec2<f32>, t: f32) -> vec3<f32> {
    let mv = dilated_motion(uv);
    let uv_prev = uv - mv * t;
    let uv_curr = uv + mv * (1.0 - t);

    let ok_prev = in_bounds(uv_prev);
    let ok_curr = in_bounds(uv_curr);

    let c_prev_uv = clamp(uv_prev, vec2<f32>(0.0005), vec2<f32>(0.9995));
    let c_curr_uv = clamp(uv_curr, vec2<f32>(0.0005), vec2<f32>(0.9995));

    let c_prev = textureSampleLevel(prev_color, linear_sampler, c_prev_uv, 0.0).rgb;
    let c_curr = textureSampleLevel(curr_color, linear_sampler, c_curr_uv, 0.0).rgb;

    if !ok_prev && ok_curr {
        return c_curr;
    }
    if ok_prev && !ok_curr {
        return c_prev;
    }

    let d_prev = sample_depth(prev_depth, c_prev_uv);
    let d_curr = sample_depth(curr_depth, c_curr_uv);
    let mv_curr = sample_motion(c_curr_uv);

    let d_max = max(max(d_prev, d_curr), 1e-5);
    let d_rel = abs(d_prev - d_curr) / d_max;
    let mv_err = length(mv_curr - mv);
    let c_diff = abs(luma(c_prev) - luma(c_curr));

    // Disocclusion detection: if depth diverges sharply or motion vectors disagree across
    // a luminance edge, select the unoccluded background (smaller reversed-Z depth) so
    // moving cars, railings, and runner silhouettes never smear or ghost.
    var w_curr = t;
    if d_rel > 0.20 || (mv_err > 0.018 && c_diff > 0.14) {
        if d_prev > d_curr {
            // Previous frame was covered by a closer foreground object -> curr reveals true background.
            w_curr = 0.94;
        } else if d_curr > d_prev {
            // Current frame is covered by a closer foreground object -> prev holds true background.
            w_curr = 0.06;
        } else {
            w_curr = select(0.5, 0.85, mv_err > 0.035);
        }
    }
    return mix(c_prev, c_curr, w_curr);
}

@fragment
fn present(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let mode = fg.params.x;
    if mode < 0.5 {
        return textureSampleLevel(curr_color, linear_sampler, in.uv, 0.0);
    }
    if mode > 2.5 {
        // Even frame after bootstrap: blit cached R_{k-1} cleanly while R_k is captured.
        return textureSampleLevel(prev_color, linear_sampler, in.uv, 0.0);
    }
    if mode > 1.5 {
        // Side-by-side QA check: left = real rendered R_k, right = GPU-interpolated I_{k-0.5}.
        if abs(in.uv.x - 0.5) < fg.params.z * 1.5 {
            return vec4<f32>(0.05, 0.88, 1.0, 1.0);
        }
        if in.uv.x < 0.5 {
            return textureSampleLevel(curr_color, linear_sampler, in.uv, 0.0);
        }
        return vec4<f32>(interpolate_mid(in.uv, fg.params.y), 1.0);
    }
    return vec4<f32>(interpolate_mid(in.uv, fg.params.y), 1.0);
}
