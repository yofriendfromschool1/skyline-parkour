//! Run a course many times from slightly different starts and list where the
//! runner gets stuck. `cargo run -p shared --example jitter -- <course>`
use shared::bot::Bot;
use shared::city::City;
use shared::glam::Vec3;
use shared::movement::{MoveInput, PlayerSim, Tuning, yaw_of};
use shared::{DEFAULT_SEED, SIM_DT};
use std::collections::BTreeMap;

fn main() {
    let course: usize = std::env::args().nth(1).and_then(|a| a.parse().ok()).unwrap_or(0);
    let city = City::generate(DEFAULT_SEED);
    let world = city.world();
    let path = &city.courses[course].path;
    let ends: Vec<(usize, f32, Vec3)> = std::thread::scope(|s| {
        let jobs: Vec<_> = (0..64)
            .map(|k| {
                let (city, world) = (&city, &world);
                s.spawn(move || {
                    let nudge = Vec3::new((k % 8) as f32 * 0.013, 0.05, (k / 8) as f32 * 0.017);
                    let mut p = PlayerSim::new(path[0].pos + nudge, yaw_of(path[1].pos - path[0].pos));
                    let mut bot = Bot::new(path.clone(), p.pos);
                    let (mut t, tune) = (0.0, Tuning::default());
                    for _ in 0..12 {
                        p.step(&MoveInput { yaw: p.yaw, ..Default::default() }, world, &city.features, &tune, SIM_DT);
                    }
                    while !bot.done() && bot.leg_t < 27.0 {
                        let i = bot.think(&p, world, SIM_DT);
                        p.step(&i, world, &city.features, &tune, SIM_DT);
                        p.events.clear();
                        t += SIM_DT;
                    }
                    (if bot.done() { usize::MAX } else { bot.next }, t, p.pos)
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().unwrap()).collect()
    });
    let good: Vec<f32> = ends.iter().filter(|e| e.0 == usize::MAX).map(|e| e.1).collect();
    println!("{}/64 finished, {:.1}..{:.1} s", good.len(), good.iter().fold(f32::MAX, |a, b| a.min(*b)), good.iter().fold(0f32, |a, b| a.max(*b)));
    let mut stuck: BTreeMap<usize, (u32, Vec3)> = BTreeMap::new();
    for e in ends.iter().filter(|e| e.0 != usize::MAX) {
        stuck.entry(e.0).or_insert((0, e.2)).0 += 1;
    }
    for (leg, (n, at)) in stuck {
        println!("  {n}x leg {leg} {:?} -> {:?}, last at {at:.1}", path[leg - 1], path[leg]);
    }
}
