//! Trace the bot along a link or a course, for debugging geometry and tuning.
//! `cargo run -p shared --example drive -- link <from> <to>` or `-- course <n>`
use shared::bot::Bot;
use shared::city::City;
use shared::glam::Vec3;
use shared::movement::{MoveInput, MoveState, PlayerSim, Tuning, yaw_of};
use shared::{DEFAULT_SEED, SIM_DT};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let num = |i: usize| args.get(i).and_then(|a| a.parse::<usize>().ok()).unwrap_or(0);
    let city = City::generate(std::env::var("SEED").ok().and_then(|v| v.parse().ok()).unwrap_or(DEFAULT_SEED));
    let world = city.world();
    let path = if args[0] == "course" {
        city.courses[num(1)].path.clone()
    } else {
        city.links.iter().find(|l| l.from == num(1) && l.to == num(2)).expect("no such link").path.clone()
    };
    for w in &path {
        println!("wp {:?} {:.2}", w.leg, w.pos);
    }
    let nudge = std::env::var("NUDGE").ok().and_then(|v| v.parse::<f32>().ok()).unwrap_or(0.0);
    let mut p = PlayerSim::new(path[0].pos + Vec3::new(nudge, 0.05, 0.0), yaw_of(path[1].pos - path[0].pos));
    let mut bot = Bot::new(path, p.pos);
    let (mut last, mut t, tune) = (MoveState::Dead, 0.0, Tuning::default());
    let every = std::env::var("EVERY").ok().and_then(|v| v.parse::<u32>().ok()).unwrap_or(24);
    let from: usize = std::env::var("LEG").ok().and_then(|v| v.parse().ok()).unwrap_or(0);
    let mut k = 0;
    for _ in 0..12 {
        p.step(&MoveInput { yaw: p.yaw, ..Default::default() }, &world, &city.features, &tune, SIM_DT);
    }
    while !bot.done() && bot.leg_t < 27.0 {
        let i = bot.think(&p, &world, SIM_DT);
        p.step(&i, &world, &city.features, &tune, SIM_DT);
        t += SIM_DT;
        k += 1;
        if bot.next >= from && (p.state != last || k % every == 0 || !p.events.is_empty()) {
            println!(
                "{t:6.2} leg{:<2} {:<10} pos {:.2} vel {:.2} st {:.2} yaw {:.2} j{} c{} {:?}",
                bot.next, p.state.label(), p.pos, p.vel, p.stamina, i.yaw, i.jump as u8, i.crouch as u8, p.events
            );
            last = p.state;
        }
        p.events.clear();
    }
    println!("{}", if bot.done() { "DONE" } else { "FAILED" });
}
