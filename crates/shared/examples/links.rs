//! Drive every advertised crossing and count what works, by kind.
//! `cargo run --release -p shared --example links -- [seed] [kind]`
use shared::bot::Bot;
use shared::city::City;
use shared::glam::Vec3;
use shared::movement::{MoveEvent, MoveInput, PlayerSim, Tuning, yaw_of};
use shared::{DEFAULT_SEED, SIM_DT};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicUsize, Ordering};

fn main() {
    let seed = std::env::args().nth(1).and_then(|s| s.parse().ok()).unwrap_or(DEFAULT_SEED);
    let only = std::env::args().nth(2);
    let city = City::generate(seed);
    let world = city.world();
    let next = AtomicUsize::new(0);
    let run = |i: usize| -> Option<String> {
        let path = &city.links[i].path;
        let mut p = PlayerSim::new(path[0].pos + Vec3::Y * 0.05, yaw_of(path[1].pos - path[0].pos));
        let mut bot = Bot::new(path.clone(), path[0].pos);
        for _ in 0..12 {
            p.step(&MoveInput { yaw: p.yaw, ..Default::default() }, &world, &city.features, &Tuning::default(), SIM_DT);
        }
        let mut left = 120.0;
        while !bot.done() {
            // Whoever climbs the same ledge over and over does not arrive either.
            left -= SIM_DT;
            let input = bot.think(&p, &world, SIM_DT);
            p.step(&input, &world, &city.features, &Tuning::default(), SIM_DT);
            let died = p.events.contains(&MoveEvent::Died);
            p.events.clear();
            if died || left < 0.0 || bot.leg_t > 26.0 || (bot.leg_t > 9.0 && path[bot.next].leg != shared::bot::Leg::Land) {
                let from = path[bot.next.saturating_sub(1)].pos;
                let w = path[bot.next];
                let gap = Vec3::new(w.pos.x - from.x, 0.0, w.pos.z - from.z).length();
                return Some(format!("{} {:?} {gap:.1} m over, {:+.1} m; at {:.1}", if died { "died" } else { "stuck" }, w.leg, w.pos.y - from.y, p.pos));
            }
        }
        None
    };
    let results: Vec<(usize, Option<String>)> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..std::thread::available_parallelism().map_or(4, |n| n.get().saturating_sub(2).max(1)))
            .map(|_| {
                s.spawn(|| {
                    let mut out = vec![];
                    loop {
                        let i = next.fetch_add(1, Ordering::Relaxed);
                        if i >= city.links.len() {
                            break out;
                        }
                        if only.as_ref().is_none_or(|k| format!("{:?}", city.links[i].kind) == *k) {
                            out.push((i, run(i)));
                        }
                    }
                })
            })
            .collect();
        jobs.into_iter().flat_map(|j| j.join().unwrap()).collect()
    });
    let mut kinds: BTreeMap<String, (usize, Vec<String>)> = BTreeMap::new();
    for (i, r) in &results {
        let l = &city.links[*i];
        let k = kinds.entry(format!("{:?}", l.kind)).or_default();
        k.0 += 1;
        if let Some(e) = r {
            k.1.push(format!("{}->{}: {e}", l.from, l.to));
        }
    }
    for (k, (n, bad)) in kinds {
        println!("{k}: {}/{n}", n - bad.len());
        for b in bad.iter().take(if only.is_some() { 40 } else { 5 }) {
            println!("   {b}");
        }
    }
}
