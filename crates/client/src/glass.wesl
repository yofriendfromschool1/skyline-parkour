// A pane of smoked glass: the city behind it, blurred and darkened, a sheen from above,
// and one bright pixel along its edge.

import bevy_render::view::View;
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Look {
    // Its own colour, and how much of what is behind comes through.
    tint: vec4<f32>,
    // Rim above, rim below, sheen, and how far it has appeared.
    edge: vec4<f32>,
    // xyz: sci-fi accent colour (crimson/cyan), w: 0 = Legacy rounded, 1 = Reborn chamfered obsidian-glass.
    accent: vec4<f32>,
}

@group(0) @binding(0) var<uniform> view: View;
@group(1) @binding(0) var<uniform> look: Look;
@group(1) @binding(1) var behind: texture_2d<f32>;
@group(1) @binding(2) var smooth_: sampler;

fn grain(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715)))) - 0.5;
}

@fragment
fn fragment(in: UiVertexOutput) -> @location(0) vec4<f32> {
    let half = in.size * 0.5;
    let p = (in.uv - 0.5) * in.size;
    let sci = look.accent.w > 0.5;

    var d: f32;
    if sci {
        // Sleek chamfered sci-fi silhouette: angled 45° cuts on top-right & bottom-left corners.
        let ch = min(14.0, min(half.x, half.y) * 0.42);
        let box_d = max(abs(p.x) - half.x, abs(p.y) - half.y);
        let cut_tr = (p.x - p.y - (half.x + half.y - ch)) * 0.70710678;
        let cut_bl = (-p.x + p.y - (half.x + half.y - ch)) * 0.70710678;
        d = max(box_d, max(cut_tr, cut_bl));
    } else {
        // Legacy rounded smoked-glass SDF.
        let right = p.x > 0.0;
        let low = p.y > 0.0;
        let r = in.border_radius_x;
        let round = select(select(r.x, r.y, right), select(r.w, r.z, right), low);
        let q = abs(p) - half + round;
        d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - round;
    }
    let inside = clamp(0.5 - d, 0.0, 1.0);

    let c = textureSampleLevel(behind, smooth_, in.position.xy / view.viewport.zw, 0.0).rgb;
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    // White walls are held back more than the rest: letters must stand out before both.
    let through = max(mix(vec3<f32>(l), c, 1.35), vec3<f32>(0.0)) / (1.0 + 1.6 * l);
    var pane = look.tint.rgb + through * look.tint.a;
    let t = p.y / in.size.y + 0.5;
    if sci {
        // Subtle cool translucent sheen + ultra-fine horizontal scanline texture.
        let scan = 0.5 + 0.5 * sin(in.position.y * 1.5707963);
        pane += vec3<f32>(0.05, 0.72, 1.0) * (look.edge.z * 1.4 * (1.0 - smoothstep(0.0, 1.0, t)) + 0.0018 * scan);
        // Razor-sharp cyan perimeter hairline.
        let rim = clamp(1.0 - abs(d + 0.75), 0.0, 1.0);
        let lit = mix(look.edge.x, look.edge.y, smoothstep(0.0, 1.0, t));
        pane = mix(pane, vec3<f32>(0.18, 0.90, 1.0), rim * lit);
        // Crisp 2px top accent bar + Runner's Vision crimson corner brackets (top-left & bottom-right).
        let top_bar = step(p.y, -half.y + 2.0) * step(p.x, -half.x + in.size.x * 0.28);
        let arm = min(18.0, min(half.x, half.y) * 0.55);
        let tl = (step(p.x, -half.x + 2.0) * step(p.y, -half.y + arm)) + (step(p.y, -half.y + 2.0) * step(p.x, -half.x + arm));
        let br = (step(half.x - 2.0, p.x) * step(half.y - arm, p.y)) + (step(half.y - 2.0, p.y) * step(half.x - arm, p.x));
        let mark = clamp(max(top_bar * 0.55, max(tl, br)), 0.0, 1.0);
        pane = mix(pane, look.accent.rgb, mark * 0.95);
    } else {
        pane += vec3<f32>(0.75, 0.88, 1.0) * look.edge.z * (1.0 - smoothstep(0.0, 1.0, p.y / 220.0 + half.y / 220.0));
        // The rim: one pixel, brightest above, where the light comes from.
        let rim = clamp(1.0 - abs(d + 0.75), 0.0, 1.0);
        let lit = mix(look.edge.x, look.edge.y, smoothstep(0.0, 1.0, t));
        pane = mix(pane, vec3<f32>(0.80, 0.90, 1.0), rim * lit);
    }
    pane += grain(in.position.xy) * (pane * 0.05 + 0.0006);
    return vec4<f32>(max(pane, vec3<f32>(0.0)), inside * look.edge.w);
}
