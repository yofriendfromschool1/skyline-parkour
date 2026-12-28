//! Run a course many times from slightly different starts and list where the
//! runner gets stuck. `cargo run -p shared --example jitter -- <course>`
use shared::bot::Bot;
use shared::city::City;
use shared::glam::Vec3;
use shared::movement::{MoveInput, PlayerSim, Tuning, yaw_of};
use shared::{DEFAULT_SEED, SIM_DT};
use std::collections::BTreeMap;

fn main() {
    let city = City::generate(DEFAULT_SEED);
    let world = city.world();
    let one: Option<usize> = std::env::args().nth(1).and_then(|a| a.parse().ok());
    let starts = if one.is_some() { 64 } else { 24 };
    let jobs: Vec<(usize, usize)> = (0..city.courses.len()).filter(|c| one.is_none_or(|o| o == *c)).flat_map(|c| (0..starts).map(move |k| (c, k))).collect();
    let next = std::sync::atomic::AtomicUsize::new(0);
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut all: Vec<(usize, usize, f32, Vec3)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..threads)
            .map(|_| {
                s.spawn(|| {
                    let mut out = vec![];
                    while let Some(&(c, k)) = jobs.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let course = &city.courses[c];
                        let path = &course.path;
                        let nudge = Vec3::new((k % 8) as f32 * 0.013, 0.05, (k / 8) as f32 * 0.017);
                        let mut p = PlayerSim::new(path[0].pos + nudge, yaw_of(path[1].pos - path[0].pos));
                        course.kit.wear(&mut p.loadout);
                        let mut bot = Bot::new(path.clone(), p.pos);
                        let (mut t, tune) = (0.0, Tuning::default());
                        for _ in 0..12 {
                            p.step(&MoveInput { yaw: p.yaw, ..Default::default() }, &world, &city.features, &tune, SIM_DT);
                        }
                        while !bot.done() && bot.leg_t < 27.0 {
                            let i = bot.think(&p, &world, SIM_DT);
                            p.step(&i, &world, &city.features, &tune, SIM_DT);
                            p.events.clear();
                            t += SIM_DT;
                        }
                        out.push((c, if bot.done() { usize::MAX } else { bot.next }, t, p.pos));
                    }
                    out
                })
            })
            .collect();
        hands.into_iter().flat_map(|h| h.join().unwrap()).collect()
    });
    all.sort_by_key(|e| e.0);
    for (c, course) in city.courses.iter().enumerate() {
        let ends: Vec<_> = all.iter().filter(|e| e.0 == c).collect();
        if ends.is_empty() {
            continue;
        }
        let path = &course.path;
        let good: Vec<f32> = ends.iter().filter(|e| e.1 == usize::MAX).map(|e| e.2).collect();
        let long: f32 = course.gates.windows(2).map(|w| w[0].distance(w[1])).sum();
        println!("{c:>2} {:<26} {:<12} {}/{} finished, {:.1}..{:.1} s, {} rings, {long:.0} m", course.name, course.level.name(), good.len(), ends.len(), good.iter().fold(f32::MAX, |a, b| a.min(*b)), good.iter().fold(0f32, |a, b| a.max(*b)), course.gates.len());
        let mut stuck: BTreeMap<usize, (u32, Vec3)> = BTreeMap::new();
        for e in ends.iter().filter(|e| e.1 != usize::MAX) {
            stuck.entry(e.1).or_insert((0, e.3)).0 += 1;
        }
        for (leg, (n, at)) in stuck {
            println!("     {n}x leg {leg} {:?} -> {:?}, last at {at:.1}", path[leg - 1], path[leg]);
        }
    }
}
