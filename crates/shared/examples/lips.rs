//! How reliably the edges of real roofs are vaulted at dash speed: every building, from
//! several heights, angles, speeds and press times. `cargo run --release --example lips`
use shared::city::City;
use shared::glam::{Vec2, Vec3};
use shared::movement::*;
use shared::{BoxWorld, CollisionWorld, SIM_DT};
use std::collections::BTreeMap;

fn main() {
    let detail: Option<String> = std::env::args().nth(1);
    let c = City::generate(shared::DEFAULT_SEED);
    let w = BoxWorld::new(&c.solids);
    let tune = Tuning::default();
    let n = std::thread::available_parallelism().map_or(8, |n| n.get());
    // Every so many buildings are enough to tell.
    let every = std::env::var("EVERY").ok().and_then(|v| v.parse().ok()).unwrap_or(16);
    let ids: Vec<usize> = (0..c.buildings.len()).step_by(every).collect();
    let rows: Vec<(String, bool, String)> = std::thread::scope(|s| {
        let hs: Vec<_> = ids.chunks(ids.len().div_ceil(n)).map(|part| { let (c, w, tune) = (&c, &w, &tune); s.spawn(move || part.iter().flat_map(|i| building(c, w, tune, *i)).collect::<Vec<_>>()) }).collect();
        hs.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    let mut by: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut why: BTreeMap<String, (usize, String)> = BTreeMap::new();
    for (key, ok, note) in rows {
        for k in key.split(' ') {
            let e = by.entry(k.into()).or_default();
            e.0 += ok as usize;
            e.1 += 1;
        }
        if !ok {
            let kind = note.split('|').next().unwrap().to_string();
            let e = why.entry(kind).or_default();
            e.0 += 1;
            if e.1.len() < 1500 && detail.as_deref().is_some_and(|d| key.contains(d) || note.contains(d)) { e.1 += &format!("\n      {key} {note}"); }
        }
    }
    for (k, (ok, all)) in by { println!("{k:12} {ok:6}/{all:6} {:5.1}%", ok as f32 / all as f32 * 100.0); }
    for (k, (n, eg)) in why { println!("  {n:6} {k}{eg}"); }
}

fn building(c: &City, w: &BoxWorld, tune: &Tuning, i: usize) -> Vec<(String, bool, String)> {
    let b = &c.buildings[i];
    let mut out = vec![];
    for side in 0..4 {
        let n = [Vec3::X, Vec3::Z, Vec3::NEG_X, Vec3::NEG_Z][side];
        let (lo, hi) = if side % 2 == 0 { (b.min.y, b.max.y) } else { (b.min.x, b.max.x) };
        for f in [0.3, 0.62] {
            let u = lo + (hi - lo) * f;
            let face = match side { 0 => Vec3::new(b.max.x, b.roof, u), 1 => Vec3::new(u, b.roof, b.max.y), 2 => Vec3::new(b.min.x, b.roof, u), _ => Vec3::new(u, b.roof, b.min.y) };
            // The edge itself, coping and all.
            let Some(h) = w.cast_ray(face - n * 0.12 + Vec3::Y * 2.0, Vec3::NEG_Y, 2.5) else { continue };
            let lip = face.y + 2.0 - h.dist;
            // Somewhere to land beyond it.
            let far = face - n * 1.0;
            if h.dist <= 0.0 || w.cast_capsule(LOW, Vec3::new(far.x, lip + 0.06, far.z), -n, 4.0).is_some() { continue }
            for (angle, name) in [(0.0f32, "a0"), (0.6, "a35"), (1.05, "a60"), (-0.6, "a35"), (-1.05, "a60")] {
                for speed in [10.7f32, 22.0, 28.0, 35.0] {
                    for dh in [-0.9f32, -0.6, -0.4, 0.0, 0.35] {
                        for press in [0.17f32, 0.10, 0.04, -0.03, -0.08] {
                            for mode in [VaultMode::Speed, VaultMode::Monkey] {
                                let across = Vec3::new(-n.z, 0.0, n.x);
                                let dir = -n * angle.cos() + across * angle.sin();
                                let t = 0.26;
                                let vy = 4.0;
                                let y = lip + dh - (vy * 0.2 - 10.0 * 0.2 * 0.2) + 11.5 * (t - 0.2) * (t - 0.2);
                                let start = face + n * (STAND.radius + 0.02) - dir * speed * t;
                                let start = Vec3::new(start.x, y, start.z);
                                let key = format!("{mode:?} {name} v{speed} h{dh} p{press} kerb{:.1} all", lip - b.roof);
                                let trace = std::env::var("TRACE").is_ok_and(|q| format!("b{i} {key}").contains(&q));
                                // Nothing in the way of the flight.
                                let up = Vec3::new(start.x, lip + 0.5, start.z);
                                // Already standing on the roof, a late press is an ordinary jump.
                                if press < 0.0 && (dh > -0.4 || mode == VaultMode::Monkey && dh > -0.5) { continue }
                                if w.overlaps(STAND, start) || w.cast_capsule(STAND, up, dir, speed * t - 0.4).is_some() || w.cast_capsule(STAND, start, dir, speed * t - 0.4).is_some() { continue }
                                let mut p = PlayerSim::new(start, yaw_of(dir));
                                p.vault_mode = mode;
                                p.vel = dir * speed + Vec3::Y * vy;
                                let mut input = MoveInput { yaw: yaw_of(dir), wish: Vec2::Y, ..Default::default() };
                                let mut after = 0.0f32;
                                let (mut top_vy, mut slid, mut vaulted, mut time, mut out_speed) = (0f32, false, false, 0.0f32, 0.0f32);
                                let mut log = vec![];
                                while time < 1.6 {
                                    let to = t - time;
                                    input.jump = (press - 0.09..press).contains(&to);
                                    input.down = mode == VaultMode::Speed && vaulted;
                                    p.step(&input, w, &c.features, tune, SIM_DT);
                                    time += SIM_DT;
                                    if trace { println!("b{i} {side} {angle:.1} f{f} {time:.3} {:?} jump {} pos {:.2} lip {:+.2} out {:.2} vel {:.1} {:?}", p.state, input.jump, p.pos, p.pos.y - lip, (p.pos - face).dot(n), p.vel, p.events); }
                                    for e in p.events.drain(..) { if let MoveEvent::Trick(k) = e { log.push(k); } }
                                    if !vaulted && (p.state == MoveState::Vault || log.contains(&Trick::LedgeVault)) { vaulted = true; }
                                    if vaulted && p.state != MoveState::Vault && out_speed == 0.0 { out_speed = p.speed(); top_vy = p.vel.y; }
                                    slid |= p.state == MoveState::Slide;
                                    let over = vaulted && p.state != MoveState::Vault;
                                    after += if over { SIM_DT } else { 0.0 };
                                    if over && (mode == VaultMode::Monkey && after > 0.25 || slid || p.grounded && time > t + 0.4) || !vaulted && p.grounded && time > t + 0.1 { break }
                                }
                                let on = p.pos.y > b.roof - 0.1 && (p.pos - face).dot(n) < 0.4;
                                let kept = out_speed > speed * 0.97;
                                let flat = top_vy < 0.6;
                                let run = log.contains(&Trick::Wallrun) && dh < -1.2 && angle.abs() > 1.0;
                                // A cable took over: nothing to learn from that.
                                if log.contains(&Trick::Zipline) { continue }
                                let sprung = log.contains(&Trick::Springboard);
                                let ok = run || sprung || on && vaulted && kept && (mode == VaultMode::Monkey || (flat && (slid || c.features.mat_at(p.pos).is_some())));
                                let what = if !vaulted { format!("no vault, on roof {on}") } else if !on { "vault, off the roof".into() } else if !kept { "speed lost".into() } else if !flat { "thrown up".into() } else { "no slide".into() };
                                out.push((key, ok, format!("{what}| b{i} side {side} f{f} a{angle:.1} lip {lip:.2} at {:.1} out {out_speed:.1} {:?} {log:?}", p.pos, p.state)));
                            }
                        }
                    }
                }
            }
        }
    }
    out
}
