// Native GPU 2x Frame Generation shader (V10 Artifact-Free Forward Reprojection Edition).
//
// Even frame k (rendered):
//   - `capture_prepass` captures full-resolution DepthPrepass + MotionVectorPrepass into
//     ping-pong history buffers.
//   - `present` with mode == 0 outputs sharp real frame R_k IMMEDIATELY (zero extra lag,
//     matching Frame Warp's depth & pose 1:1!).
//
// Odd frame k+1 (3D/RT/PT skipped!):
//   - `present` with mode == 1 reprojects SINGLE sharp R_k forward to live odd pose P_{k+1}
//     using two-iteration depth-aware rigid reprojection, strict viewmodel masking
//     (1st-person hands NEVER warp/ghost across the sky!), tightly validated dynamic-object
//     extrapolation, and clean R_{k-1} disocclusion fill (ZERO 50/50 blending!).
//
// QA split (`--fg-split`, mode == 2):
//   - Renders true R_k every frame: LEFT = real ground-truth R_k, RIGHT = R_{k-1} reprojected
//     into P_k with the exact same odd-frame shader!

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct FgUniform {
    // x: mode (0=real curr, 1=reprojected odd, 2=QA split), y: extra step scale (0.5),
    // z: 1/width, w: 1/height
    params: vec4<f32>,
    // x: 1/prepass_width, y: 1/prepass_height, z: vm_depth_threshold (0.048), w: 0
    prepass_inv: vec4<f32>,
    // Analytical rigid camera reprojection matrices (NDC reversed-Z depth).
    odd_to_prev: mat4x4<f32>,
    odd_to_curr: mat4x4<f32>,
    curr_to_prev: mat4x4<f32>,
    // x: camera rotation angle (rad), y: CAS strength, z/w: unused
    camera_info: vec4<f32>,
}

// --- Pass 1: capture full-resolution MainCamera prepass (depth + motion vectors) -----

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

// --- Pass 2: artifact-free depth-aware forward reprojection + viewmodel lock ---------

@group(0) @binding(0) var<uniform> fg: FgUniform;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var prev_color: texture_2d<f32>;
@group(0) @binding(3) var curr_color: texture_2d<f32>;
@group(0) @binding(4) var prev_depth: texture_2d<f32>;
@group(0) @binding(5) var curr_depth: texture_2d<f32>;
@group(0) @binding(6) var prev_motion: texture_2d<f32>;
@group(0) @binding(7) var curr_motion: texture_2d<f32>;

fn in_bounds(uv: vec2<f32>) -> bool {
    return all(uv >= vec2<f32>(0.001)) && all(uv <= vec2<f32>(0.999));
}

fn sample_depth(tex: texture_2d<f32>, uv: vec2<f32>) -> f32 {
    let dim = vec2<i32>(textureDimensions(tex));
    let p = clamp(vec2<i32>(uv * vec2<f32>(dim)), vec2<i32>(0), dim - 1);
    return textureLoad(tex, p, 0).r;
}

fn sample_motion(tex: texture_2d<f32>, uv: vec2<f32>) -> vec2<f32> {
    let dim = vec2<i32>(textureDimensions(tex));
    let p = clamp(vec2<i32>(uv * vec2<f32>(dim)), vec2<i32>(0), dim - 1);
    return textureLoad(tex, p, 0).xy;
}

// Reversed-Z projection: near=0.04 -> d > 0.048 corresponds to < 0.83 m (1st-person hands/arms).
fn is_viewmodel(d: f32) -> bool {
    return d > fg.prepass_inv.z;
}

fn background_depth(tex: texture_2d<f32>, uv: vec2<f32>) -> f32 {
    let dc = sample_depth(tex, uv);
    if !is_viewmodel(dc) {
        return dc;
    }
    // Probe expanding ring to find clean world depth behind the 1st-person viewmodel silhouette.
    let step = fg.prepass_inv.xy * 6.0;
    var best = 0.0005;
    for (var i = 0; i < 4; i = i + 1) {
        let off = select(
            select(vec2<f32>(0.0, -step.y), vec2<f32>(0.0, step.y), i == 3),
            select(vec2<f32>(-step.x, 0.0), vec2<f32>(step.x, 0.0), i == 1),
            i < 2,
        );
        let d = sample_depth(tex, clamp(uv + off, vec2<f32>(0.001), vec2<f32>(0.999)));
        if !is_viewmodel(d) && d > best {
            best = d;
        }
    }
    return best;
}

// Project UV + reversed-Z depth through clip-space reprojection matrix.
fn project_uv(mat: mat4x4<f32>, uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let clip = mat * ndc;
    if clip.w <= 1e-5 {
        return vec3<f32>(-10.0, -10.0, -1.0);
    }
    let p = clip.xyz / clip.w;
    return vec3<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5, p.z);
}

// Sharp Catmull-Rom 5-tap sampler preventing bilinear blur on reprojected frames.
fn sample_catmull_rom(tex: texture_2d<f32>, uv: vec2<f32>) -> vec3<f32> {
    let tex_size = vec2<f32>(textureDimensions(tex));
    let inv_size = 1.0 / max(tex_size, vec2<f32>(1.0));
    let sample_pos = uv * tex_size;
    let tex_pos1 = floor(sample_pos - 0.5) + 0.5;
    let f = sample_pos - tex_pos1;

    let w0 = f * (-0.5 + f * (1.0 - 0.5 * f));
    let w1 = 1.0 + f * f * (-2.5 + 1.5 * f);
    let w2 = f * (0.5 + f * (2.0 - 1.5 * f));
    let w3 = f * f * (-0.5 + 0.5 * f);

    let w12 = w1 + w2;
    let off12 = w2 / max(w12, vec2<f32>(1e-5));

    let tc0 = (tex_pos1 - 1.0) * inv_size;
    let tc3 = (tex_pos1 + 2.0) * inv_size;
    let tc12 = (tex_pos1 + off12) * inv_size;

    let s0 = textureSampleLevel(tex, linear_sampler, vec2<f32>(tc12.x, tc0.y), 0.0).rgb * (w12.x * w0.y);
    let s1 = textureSampleLevel(tex, linear_sampler, vec2<f32>(tc0.x, tc12.y), 0.0).rgb * (w0.x * w12.y);
    let s2 = textureSampleLevel(tex, linear_sampler, vec2<f32>(tc12.x, tc12.y), 0.0).rgb * (w12.x * w12.y);
    let s3 = textureSampleLevel(tex, linear_sampler, vec2<f32>(tc3.x, tc12.y), 0.0).rgb * (w3.x * w12.y);
    let s4 = textureSampleLevel(tex, linear_sampler, vec2<f32>(tc12.x, tc3.y), 0.0).rgb * (w12.x * w3.y);

    let denom = max(w12.x * w0.y + w0.x * w12.y + w12.x * w12.y + w3.x * w12.y + w12.x * w3.y, 1e-5);
    return max((s0 + s1 + s2 + s3 + s4) / denom, vec3<f32>(0.0));
}

// Clamped Contrast-Adaptive Sharpening applied lightly ONLY to reprojected frames.
fn cas_sharpen(tex: texture_2d<f32>, uv: vec2<f32>, center: vec3<f32>, strength: f32) -> vec3<f32> {
    if strength <= 0.001 {
        return center;
    }
    let step = fg.params.zw;
    let n = textureSampleLevel(tex, linear_sampler, clamp(uv + vec2<f32>(0.0, -step.y), vec2<f32>(0.0005), vec2<f32>(0.9995)), 0.0).rgb;
    let s = textureSampleLevel(tex, linear_sampler, clamp(uv + vec2<f32>(0.0, step.y), vec2<f32>(0.0005), vec2<f32>(0.9995)), 0.0).rgb;
    let w = textureSampleLevel(tex, linear_sampler, clamp(uv + vec2<f32>(-step.x, 0.0), vec2<f32>(0.0005), vec2<f32>(0.9995)), 0.0).rgb;
    let e = textureSampleLevel(tex, linear_sampler, clamp(uv + vec2<f32>(step.x, 0.0), vec2<f32>(0.0005), vec2<f32>(0.9995)), 0.0).rgb;

    let mn = min(min(min(n, s), min(w, e)), center);
    let mx = max(max(max(n, s), max(w, e)), center);
    let amp = clamp(min(mn, 1.0 - mx) / max(mx, vec3<f32>(1e-4)), vec3<f32>(0.0), vec3<f32>(1.0));
    let w_cas = -sqrt(amp) * mix(0.10, 0.17, strength);
    let out_c = (center + (n + s + w + e) * w_cas) / (vec3<f32>(1.0) + 4.0 * w_cas);
    return clamp(out_c, mn, mx);
}

// Reproject a single sharp source frame (src_c / src_d / src_m) into the live odd-frame view.
fn reproject_from(
    src_c: texture_2d<f32>,
    src_d: texture_2d<f32>,
    src_m: texture_2d<f32>,
    fb_c: texture_2d<f32>,
    fb_d: texture_2d<f32>,
    uv: vec2<f32>,
    to_src: mat4x4<f32>,
    to_fb: mat4x4<f32>,
) -> vec3<f32> {
    // 1. Lock 1st-person viewmodel hands/arms cleanly in screen space — ZERO sky ghosting!
    let d_here = sample_depth(src_d, uv);
    if is_viewmodel(d_here) {
        return textureSampleLevel(src_c, linear_sampler, uv, 0.0).rgb;
    }

    // 2. Two-iteration depth-aware rigid camera reprojection from single sharp source frame.
    let rot_seed = project_uv(to_src, uv, 0.0005);
    let d1 = select(d_here, background_depth(src_d, rot_seed.xy), in_bounds(rot_seed.xy));
    let p1 = project_uv(to_src, uv, d1);
    let d2 = select(d1, background_depth(src_d, p1.xy), in_bounds(p1.xy));
    var p_src = project_uv(to_src, uv, d2);

    // 3. Tightly validated dynamic-object motion extrapolation (cars, trains, runners).
    if in_bounds(p_src.xy) {
        let base_uv = clamp(p_src.xy, vec2<f32>(0.0005), vec2<f32>(0.9995));
        let d_src = sample_depth(src_d, base_uv);
        if !is_viewmodel(d_src) {
            let raw_mv = sample_motion(src_m, base_uv);
            let c2p = project_uv(fg.curr_to_prev, base_uv, d_src);
            if in_bounds(c2p.xy) {
                // Bevy MotionVectorPrepass: mv = src_uv - prev_uv.
                let cam_mv = base_uv - c2p.xy;
                let dyn_mv = raw_mv - cam_mv;
                let dyn_len = length(dyn_mv);
                if dyn_len > 0.003 && dyn_len < 0.06 {
                    let prev_uv = clamp(base_uv - raw_mv, vec2<f32>(0.0005), vec2<f32>(0.9995));
                    let prev_mv = sample_motion(prev_motion, prev_uv);
                    // Only extrapolate moving objects whose flow is temporally consistent.
                    if length(raw_mv - prev_mv) < 0.008 {
                        let cand = p_src.xy - dyn_mv * fg.params.y;
                        if in_bounds(cand) && !is_viewmodel(sample_depth(src_d, cand)) {
                            p_src = vec3<f32>(cand.x, cand.y, p_src.z);
                        }
                    }
                }
            }
        }
    }

    // 4. Clean single-frame acceptance OR single-frame disocclusion fallback (NEVER 50/50 blend!).
    if in_bounds(p_src.xy) {
        let c_uv = clamp(p_src.xy, vec2<f32>(0.0005), vec2<f32>(0.9995));
        let d_actual = sample_depth(src_d, c_uv);
        let err = abs(d_actual - p_src.z) / max(max(d_actual, p_src.z), 1e-5);
        if !is_viewmodel(d_actual) && err <= 0.14 {
            let col = sample_catmull_rom(src_c, c_uv);
            return cas_sharpen(src_c, c_uv, col, fg.camera_info.y);
        }
    }

    // Disocclusion fallback: try previous rendered frame rigidly (still a single sharp frame!).
    let p_fb = project_uv(to_fb, uv, d2);
    if in_bounds(p_fb.xy) {
        let f_uv = clamp(p_fb.xy, vec2<f32>(0.0005), vec2<f32>(0.9995));
        let d_fb = sample_depth(fb_d, f_uv);
        if !is_viewmodel(d_fb) {
            let col = sample_catmull_rom(fb_c, f_uv);
            return cas_sharpen(fb_c, f_uv, col, fg.camera_info.y);
        }
    }

    // Edge clamp fallback.
    let fb_uv = clamp(p_src.xy, vec2<f32>(0.001), vec2<f32>(0.999));
    return textureSampleLevel(src_c, linear_sampler, fb_uv, 0.0).rgb;
}

@fragment
fn present(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let mode = fg.params.x;
    if mode < 0.5 {
        // Even frame: when Frame Warp is OFF (`camera_info.z > 0.5`), present R_{k-1} so
        // presentation order is strictly monotonic (R_{k-1} -> I_{k-0.5} -> R_k) with zero
        // backward camera stutter! When Frame Warp is ON, present R_k immediately.
        if fg.camera_info.z > 0.5 {
            return textureSampleLevel(prev_color, linear_sampler, in.uv, 0.0);
        }
        return textureSampleLevel(curr_color, linear_sampler, in.uv, 0.0);
    }
    if mode > 1.5 {
        // QA split (`--fg-split`): LEFT = ground-truth R_k, RIGHT = R_{k-1} reprojected to P_k!
        if abs(in.uv.x - 0.5) < fg.params.z * 1.5 {
            return vec4<f32>(0.05, 0.88, 1.0, 1.0);
        }
        if in.uv.x < 0.5 {
            return textureSampleLevel(curr_color, linear_sampler, in.uv, 0.0);
        }
        let col = reproject_from(prev_color, prev_depth, prev_motion, curr_color, curr_depth, in.uv, fg.odd_to_curr, fg.odd_to_prev);
        return vec4<f32>(col, 1.0);
    }
    // Odd frame: forward-reproject sharp R_k into live pose P_{k+1}.
    let col = reproject_from(curr_color, curr_depth, curr_motion, prev_color, prev_depth, in.uv, fg.odd_to_curr, fg.odd_to_prev);
    return vec4<f32>(col, 1.0);
}
