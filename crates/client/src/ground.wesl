
// --- weather on the ground, appended to every shader for things outdoors ------------

struct Soaked {
    color: vec3<f32>,
    rough: f32,
    metal: f32,
    shine: f32,
    normal: vec3<f32>,
}

// Rings where drops have just fallen: how the water leans.
fn drops(w: vec2<f32>, t: f32) -> vec2<f32> {
    var lean = vec2<f32>(0.0);
    for (var k = 0; k < 3; k++) {
        let layer = f32(k);
        let p = w * (2.6 + 1.9 * layer) + layer * 17.3;
        let id = floor(p);
        let begin = hash(id + layer * 7.1);
        let age = fract(t * (0.85 + 0.6 * hash(id + 3.7)) + begin);
        let q = fract(p) - 0.5 - (vec2<f32>(hash(id + 11.0), hash(id + 29.0)) - 0.5) * 0.45;
        let r = max(length(q), 0.001);
        let ring = r - age * 0.42;
        lean += q / r * sin(ring * 62.0) * exp(-ring * ring * 700.0) * (1.0 - age) * (1.0 - age);
    }
    return lean;
}

// `air`: water on the ground, snow on it, rain falling, wind. `n` is the way the surface
// faces, `s` what it would be on a dry day. `pixel` in metres; `trodden` keeps snow away.
fn soaked(s: Soaked, p: vec3<f32>, n: vec3<f32>, air: vec4<f32>, t: f32, pixel: f32, trodden: f32) -> Soaked {
    var o = s;
    let w = p.xz;
    let flat_ = smoothstep(0.70, 0.97, n.y);
    if air.x > 0.001 {
        // Whatever can soak gets darker, and everything shines. Walls catch less of it, in
        // streaks that run down.
        let side = select(p.x, p.z, abs(n.x) > 0.5);
        let streak = 0.35 + 0.65 * smoothstep(0.35, 0.65, value_noise(vec2<f32>(side * 2.3, p.y * 0.21 + t * 0.10)));
        let wet = air.x * mix(0.62 * streak, 1.0, flat_);
        let soaks = smoothstep(0.25, 0.75, s.rough) * (1.0 - s.metal);
        o.color = s.color * mix(1.0, 0.58, wet * soaks);
        // Water stands in every dip now, not only in the usual ones.
        let dip = value_noise(w * 0.33 + 5.0) * 0.6 + value_noise(w * 1.15 + 41.0) * 0.4;
        // Miles away there is no puddle to be seen, only wet ground, and that is dull.
        let close = 1.0 - smoothstep(0.35, 2.2, pixel);
        let film = flat_ * smoothstep(0.62 - 0.34 * air.x, 0.78 - 0.30 * air.x, dip) * close;
        o.rough = mix(mix(s.rough, max(s.rough * 0.42, 0.16), wet * close), 0.045, film);
        o.shine = max(s.shine * (0.4 + 0.6 * close), 0.62 * film + 0.40 * wet * close);
        o.metal = s.metal * (1.0 - 0.5 * film);
        let near = 1.0 - smoothstep(0.012, 0.07, pixel);
        var lean = vec2<f32>(value_noise(w * 5.0 + t * 0.6), value_noise(w * 5.0 + 37.0 - t * 0.5)) * 0.03 - 0.015;
        lean += drops(w, t) * 0.55 * air.z * near;
        let water = normalize(vec3<f32>(lean.x, 1.0, lean.y));
        o.normal = normalize(mix(s.normal, water, flat_ * mix(0.35 * wet, 1.0, film)));
    }
    if air.y > 0.001 {
        // It stays where it is level, and drifts: thick in the lee, thin where wind and feet
        // have been. A little frost catches everywhere else.
        let drift = value_noise(w * 0.21 + 3.0) * 0.55 + value_noise(w * 0.93) * 0.30 + value_noise(w * 6.1) * 0.15;
        let level = smoothstep(0.52, 0.80, n.y + (drift - 0.5) * 0.30);
        let thick = smoothstep(0.86 - 0.90 * air.y, 1.02 - 0.72 * air.y, drift + 0.10) * level * (1.0 - 0.72 * trodden);
        let frost = air.y * 0.20 * smoothstep(-0.2, 0.7, n.y + drift - 0.3);
        let k = max(thick, frost);
        let blue = mix(vec3<f32>(0.80, 0.85, 0.93), vec3<f32>(0.90, 0.92, 0.95), drift);
        o.color = mix(o.color, blue, k);
        // Packed where it was walked on, and glittering here and there.
        let near = 1.0 - smoothstep(0.004, 0.03, pixel);
        let glint = step(0.985, hash(floor(w * 90.0))) * near;
        o.rough = mix(o.rough, 0.82 - 0.5 * glint, k);
        o.metal *= 1.0 - k;
        o.shine = mix(o.shine, 0.35, k);
        let e = 0.11;
        let bump = vec2<f32>(value_noise((w + vec2<f32>(e, 0.0)) * 2.1) - value_noise(w * 2.1), value_noise((w + vec2<f32>(0.0, e)) * 2.1) - value_noise(w * 2.1)) * 1.1;
        let up = normalize(n + vec3<f32>(-bump.x, 0.0, -bump.y) * (1.0 - smoothstep(0.05, 0.4, pixel)));
        o.normal = normalize(mix(o.normal, up, thick));
    }
    return o;
}
