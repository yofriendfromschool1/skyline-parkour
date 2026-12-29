// Native GPU 2x Motion-Vector Frame Generation shader (V9 Razor-Sharp Edition).
//
// Two entry points sharing one fullscreen triangle vertex shader:
//   - `capture_prepass`: captures MainCamera's full-resolution MotionVectorPrepass + DepthPrepass
//     into persistent ping-pong FG history textures (Rg16Float motion, R32Float depth, Depth32Float depth).
//   - `present`:
//       mode == 0 -> present latest real rendered frame R_k
//       mode == 1 -> razor-sharp analytically reprojected & flow-decomposed midpoint I_{k-0.5} + CAS
//       mode == 2 -> side-by-side QA split (left: real rendered R_k, right: generated I_{k-0.5})
//       mode == 3 -> blit cached real rendered frame R_{k-1} while R_k is captured

import bevy_core_pipeline::fullscreen_vertex_shader::FullscreenVertexOutput;

struct FgUniform {
    // x: mode (0=real, 1=generated t=0.5, 2=QA split, 3=prev real), y: blend t (0.5),
    // z: 1/width, w: 1/height
    params: vec4<f32>,
    // x: 1/motion_width, y: 1/motion_height, z: 0, w: 0
    prepass_inv: vec4<f32>,
    // Analytical rigid camera reprojection matrices (NDC with reversed-Z depth).
    mid_to_prev: mat4x4<f32>,
    mid_to_curr: mat4x4<f32>,
    curr_to_prev: mat4x4<f32>,
    // x: camera rotation angle between R_{k-1} and R_k (radians), y: CAS strength, z/w: unused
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

// --- Pass 2: razor-sharp analytical reprojection + dynamic decomposition + CAS -------

@group(0) @binding(0) var<uniform> fg: FgUniform;
@group(0) @binding(1) var linear_sampler: sampler;
@group(0) @binding(2) var prev_color: texture_2d<f32>;
@group(0) @binding(3) var curr_color: texture_2d<f32>;
@group(0) @binding(4) var prev_depth: texture_2d<f32>;
@group(0) @binding(5) var curr_depth: texture_2d<f32>;
@group(0) @binding(6) var prev_motion: texture_2d<f32>;
@group(0) @binding(7) var curr_motion: texture_2d<f32>;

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

fn sample_motion(tex: texture_2d<f32>, uv: vec2<f32>) -> vec2<f32> {
    let dim = vec2<i32>(textureDimensions(tex));
    let p = clamp(vec2<i32>(uv * vec2<f32>(dim)), vec2<i32>(0), dim - 1);
    return textureLoad(tex, p, 0).xy;
}

// Project UV + reversed-Z depth through a clip-space reprojection matrix.
// Returns (uv.x, uv.y, depth); returns (-10, -10, -1) if behind camera.
fn project_uv(mat: mat4x4<f32>, uv: vec2<f32>, depth: f32) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let clip = mat * ndc;
    if clip.w <= 1e-5 {
        return vec3<f32>(-10.0, -10.0, -1.0);
    }
    let p = clip.xyz / clip.w;
    return vec3<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5, p.z);
}

// 5-tap sharpening Catmull-Rom bicubic approximation (prevents bilinear reprojection blur).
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

// Center-preserving 3x3 foreground depth probe ONLY across silhouette depth edges.
fn edge_aware_depth(tex: texture_2d<f32>, uv: vec2<f32>) -> f32 {
    let dc = sample_depth(tex, uv);
    let step = fg.prepass_inv.xy;
    let d_l = sample_depth(tex, uv + vec2<f32>(-step.x, 0.0));
    let d_r = sample_depth(tex, uv + vec2<f32>(step.x, 0.0));
    let d_u = sample_depth(tex, uv + vec2<f32>(0.0, -step.y));
    let d_d = sample_depth(tex, uv + vec2<f32>(0.0, step.y));
    let mx = max(max(d_l, d_r), max(d_u, d_d));
    let mn = min(min(d_l, d_r), min(d_u, d_d));
    let span = (mx - mn) / max(mx, 1e-5);
    return select(dc, mx, span > 0.12 && mx > dc);
}

// Clamped Contrast-Adaptive Sharpening (CAS) applied ONLY to generated frames so they
// match native rendered frames in razor-sharp micro-contrast without ringing.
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
    let w_cas = -sqrt(amp) * mix(0.125, 0.20, strength);
    let out_c = (center + (n + s + w + e) * w_cas) / (vec3<f32>(1.0) + 4.0 * w_cas);
    return clamp(out_c, mn, mx);
}

fn interpolate_mid(uv: vec2<f32>, t: f32) -> vec3<f32> {
    // 1. Seed pure rotation reprojection into current frame to look up full-res depth.
    let rot_curr = project_uv(fg.mid_to_curr, uv, 0.001);
    let d_seed = select(sample_depth(curr_depth, uv), edge_aware_depth(curr_depth, rot_curr.xy), in_bounds(rot_curr.xy));

    // 2. Exact analytical static camera reprojection for both frames.
    let p_curr = project_uv(fg.mid_to_curr, uv, d_seed);
    let p_prev = project_uv(fg.mid_to_prev, uv, d_seed);

    let ok_curr = in_bounds(p_curr.xy);
    let ok_prev = in_bounds(p_prev.xy);

    let base_c_uv = clamp(p_curr.xy, vec2<f32>(0.0005), vec2<f32>(0.9995));
    let d_curr_raw = sample_depth(curr_depth, base_c_uv);
    // Bevy MotionVectorPrepass stores mv = curr_uv - prev_uv.
    let raw_mv = sample_motion(curr_motion, base_c_uv);

    // 3. Decompose pure rigid camera motion from dynamic object motion (cars, trains, runners).
    let c2p = project_uv(fg.curr_to_prev, base_c_uv, d_curr_raw);
    let cam_mv = select(vec2<f32>(0.0), base_c_uv - c2p.xy, in_bounds(c2p.xy));
    let dyn_mv = raw_mv - cam_mv;
    let is_dyn = length(dyn_mv) > 0.0022;
    let clamped_dyn = select(vec2<f32>(0.0), dyn_mv * min(1.0, 0.16 / max(length(dyn_mv), 1e-5)), is_dyn);

    let uv_prev = p_prev.xy - clamped_dyn * t;
    let uv_curr = p_curr.xy + clamped_dyn * (1.0 - t);

    let final_ok_p = ok_prev && in_bounds(uv_prev);
    let final_ok_c = ok_curr && in_bounds(uv_curr);

    let c_prev_uv = clamp(uv_prev, vec2<f32>(0.0005), vec2<f32>(0.9995));
    let c_curr_uv = clamp(uv_curr, vec2<f32>(0.0005), vec2<f32>(0.9995));

    let c_prev = sample_catmull_rom(prev_color, c_prev_uv);
    let c_curr = sample_catmull_rom(curr_color, c_curr_uv);

    if !final_ok_p && final_ok_c {
        return cas_sharpen(curr_color, c_curr_uv, c_curr, fg.camera_info.y);
    }
    if final_ok_p && !final_ok_c {
        return cas_sharpen(prev_color, c_prev_uv, c_prev, fg.camera_info.y);
    }
    if !final_ok_p && !final_ok_c {
        let fb = sample_catmull_rom(curr_color, uv);
        return cas_sharpen(curr_color, uv, fb, fg.camera_info.y);
    }

    // 4. Strict depth, flow & color consistency rejection:
    //    NEVER 50/50 blend misaligned pixels — snap cleanly to a single sharp source frame!
    let d_prev_actual = sample_depth(prev_depth, c_prev_uv);
    let d_curr_actual = sample_depth(curr_depth, c_curr_uv);
    let err_p = abs(d_prev_actual - p_prev.z) / max(max(d_prev_actual, p_prev.z), 1e-5);
    let err_c = abs(d_curr_actual - p_curr.z) / max(max(d_curr_actual, p_curr.z), 1e-5);

    if err_p > 0.06 && err_c <= 0.06 {
        return cas_sharpen(curr_color, c_curr_uv, c_curr, fg.camera_info.y);
    }
    if err_c > 0.06 && err_p <= 0.06 {
        return cas_sharpen(prev_color, c_prev_uv, c_prev, fg.camera_info.y);
    }

    // Forward/backward flow consistency check on dynamic pixels.
    let mv_prev = sample_motion(prev_motion, c_prev_uv);
    if is_dyn && length(raw_mv - mv_prev) > 0.012 {
        let pick_curr = d_prev_actual >= d_curr_actual;
        return select(
            cas_sharpen(prev_color, c_prev_uv, c_prev, fg.camera_info.y),
            cas_sharpen(curr_color, c_curr_uv, c_curr, fg.camera_info.y),
            pick_curr,
        );
    }

    // Fast camera turn or color divergence guard: single sharp reprojected frame, zero ghosting!
    let l_diff = abs(luma(c_prev) - luma(c_curr));
    let c_diff = length(c_prev - c_curr);
    let fast_turn = fg.camera_info.x > 0.035;
    if fast_turn || l_diff > 0.075 || c_diff > 0.13 {
        return cas_sharpen(curr_color, c_curr_uv, c_curr, fg.camera_info.y);
    }

    // Only tightly agreeing static/smooth pixels blend across the midpoint, then sharpen lightly.
    let blended = mix(c_prev, c_curr, t);
    return cas_sharpen(curr_color, c_curr_uv, blended, fg.camera_info.y * 0.75);
}

@fragment
fn present(in: FullscreenVertexOutput) -> @location(0) vec4<f32> {
    let mode = fg.params.x;
    if mode < 0.5 {
        return textureSampleLevel(curr_color, linear_sampler, in.uv, 0.0);
    }
    if mode > 2.5 {
        // Real frame blit while R_k is captured (no extra sharpening on native rendered frames).
        return textureSampleLevel(prev_color, linear_sampler, in.uv, 0.0);
    }
    if mode > 1.5 {
        // Side-by-side QA split: left = native rendered R_k, right = generated I_{k-0.5} + CAS.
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
