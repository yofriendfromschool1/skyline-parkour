// A pane of smoked glass: the city behind it, blurred and darkened, a sheen from above,
// and one bright pixel along its edge.

import bevy_render::view::View;
import bevy_ui_render::ui_vertex_output::UiVertexOutput;

struct Look {
    // Its own colour, and how much of what is behind comes through.
    tint: vec4<f32>,
    // Rim above, rim below, sheen, and how far it has appeared.
    edge: vec4<f32>,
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
    // Distance to the rounded edge, in pixels.
    let half = in.size * 0.5;
    let p = (in.uv - 0.5) * in.size;
    let right = p.x > 0.0;
    let low = p.y > 0.0;
    let r = in.border_radius_x;
    let round = select(select(r.x, r.y, right), select(r.w, r.z, right), low);
    let q = abs(p) - half + round;
    let d = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - round;
    let inside = clamp(0.5 - d, 0.0, 1.0);

    let c = textureSampleLevel(behind, smooth_, in.position.xy / view.viewport.zw, 0.0).rgb;
    let l = dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
    // White walls are held back more than the rest: letters must stand out before both.
    let through = max(mix(vec3<f32>(l), c, 1.35), vec3<f32>(0.0)) / (1.0 + 1.6 * l);
    var pane = look.tint.rgb + through * look.tint.a;
    let t = p.y / in.size.y + 0.5;
    pane += vec3<f32>(0.75, 0.88, 1.0) * look.edge.z * (1.0 - smoothstep(0.0, 1.0, p.y / 220.0 + half.y / 220.0));
    // The rim: one pixel, brightest above, where the light comes from.
    let rim = clamp(1.0 - abs(d + 0.75), 0.0, 1.0);
    let lit = mix(look.edge.x, look.edge.y, smoothstep(0.0, 1.0, t));
    pane = mix(pane, vec3<f32>(0.80, 0.90, 1.0), rim * lit);
    pane += grain(in.position.xy) * (pane * 0.05 + 0.0006);
    return vec4<f32>(max(pane, vec3<f32>(0.0)), inside * look.edge.w);
}
