//! Runner and traffic: what is deadly, what is solid, and what one can ride on.

mod common;
use common::*;
use shared::glam::{Quat, Vec2, Vec3};
use shared::movement::*;
use shared::traffic::*;
use shared::world::Features;
use shared::{BoxWorld, SIM_DT};
use std::sync::OnceLock;

fn traffic() -> &'static Traffic {
    static T: OnceLock<Traffic> = OnceLock::new();
    T.get_or_init(|| Traffic::new(shared::DEFAULT_SEED))
}

struct Street {
    p: PlayerSim,
    world: BoxWorld,
    input: MoveInput,
    clock: f64,
    log: Vec<MoveEvent>,
}

impl Street {
    fn new(at: Vec3, clock: f64) -> Self {
        let mut p = PlayerSim::new(at, 0.0);
        // The last roof it was on.
        p.safe_pos = Vec3::new(0.0, 60.0, 0.0);
        Self { p, world: BoxWorld::new(&[slab([-900.0, -2.0, -900.0], [900.0, 0.0, 900.0]), slab([-9.0, 0.0, -9.0], [9.0, 59.9, 9.0])]), input: MoveInput::default(), clock, log: vec![] }
    }

    fn tick(&mut self) {
        self.clock += SIM_DT as f64;
        self.p.step_among(&self.input, &self.world, &Features::default(), &Tuning::default(), SIM_DT, traffic(), self.clock);
        self.log.append(&mut self.p.events);
        assert!(self.p.pos.is_finite() && self.p.vel.is_finite());
    }

    fn run(&mut self, secs: f32) {
        for _ in 0..(secs / SIM_DT) as usize {
            self.tick();
        }
    }

    fn died(&self) -> bool {
        self.log.contains(&MoveEvent::Died)
    }
}

/// A car of this kind and a moment from which on it does `what` for `secs`.
fn find(models: &[Model], secs: f32, what: impl Fn(&Pose) -> bool) -> (usize, f64) {
    let t = traffic();
    (0..t.cars.len())
        .filter(|k| models.contains(&t.cars[*k].model))
        .find_map(|k| (0..320).map(|n| 40.0 + n as f64 * 0.1).find(|c| (0..=(secs * 10.0) as usize).all(|n| { let p = t.pose(k, c + n as f64 * 0.1); p.pos.abs().max_element() < 700.0 && what(&p) })).map(|c| (k, c)))
        .expect("some car does that")
}

fn ahead(p: &Pose) -> Vec3 {
    p.rot() * Vec3::NEG_Z
}

#[test]
fn a_moving_car_kills_whoever_is_in_its_way() {
    for model in Model::ALL {
        let (k, clock) = find(&[model], 2.0, |p| p.speed > 9.0);
        let p = traffic().pose(k, clock);
        let mut s = Street::new(p.pos + ahead(&p) * 14.0 + Vec3::Y * 0.02, clock);
        s.run(1.6);
        let hit = s.log.iter().find_map(|e| if let MoveEvent::Struck { vel, .. } = e { Some(*vel) } else { None });
        assert!(hit.is_some_and(|v| v.length() > 9.0) && s.died(), "{model:?} went right through: {:?}", s.log);
        // Thrown, not switched off, and a second later back on the last roof.
        assert!(s.p.state == MoveState::Dead || s.p.pos.y > 59.0);
        s.run(1.4);
        assert!(s.log.contains(&MoveEvent::Respawned) && s.p.pos.y > 59.0 && s.p.health == 100.0, "{model:?} {}", s.p.pos);
    }
}

#[test]
fn a_car_that_stands_is_only_solid() {
    let (k, clock) = find(&[Model::Sedan], 2.6, |p| p.speed == 0.0);
    let p = traffic().pose(k, clock);
    let side = p.rot() * Vec3::X;
    // Into its side at a run.
    let mut s = Street::new(p.pos + side * 4.0 + Vec3::Y * 0.02, clock);
    s.input = MoveInput { wish: Vec2::Y, yaw: yaw_of(-side), ..Default::default() };
    s.run(1.2);
    let off = (s.p.pos - p.pos).dot(side);
    assert!(!s.died() && (1.1..1.7).contains(&off), "{off} {:?}", s.p.state);
    // And over it by hand.
    s.input.jump = true;
    s.tick();
    s.input.jump = false;
    s.run(0.9);
    assert!(!s.died() && (s.p.pos - p.pos).dot(side) < 0.9, "{}", (s.p.pos - p.pos).dot(side));
}

#[test]
fn the_side_of_a_moving_car_pushes_and_does_not_kill() {
    let (k, clock) = find(&[Model::Sedan, Model::Taxi, Model::Hatch], 1.4, |p| p.speed > 11.0);
    let p = traffic().pose(k, clock);
    let (side, on) = (p.rot() * Vec3::X, ahead(&p));
    // Just too late to be run over: beside its doors.
    let mut s = Street::new(p.pos + side * 2.2 + on * 4.2 + Vec3::Y * 0.02, clock);
    s.input = MoveInput { wish: Vec2::Y, yaw: yaw_of(-side), ..Default::default() };
    s.run(0.45);
    s.input.wish = Vec2::ZERO;
    s.run(0.5);
    assert!(!s.died(), "{:?}", s.log);
}

#[test]
fn a_roof_of_a_car_can_be_landed_on_and_ridden() {
    for model in [Model::Bus, Model::Van, Model::Taxi] {
        let (k, clock) = find(&[model], 3.4, |p| p.speed > 1.0);
        let t = traffic();
        let p = t.pose(k, clock);
        let top = model.girth().1;
        let mut s = Street::new(p.pos + Vec3::Y * (top + 1.2), clock);
        s.p.vel = p.vel();
        s.run(0.6);
        assert!(s.p.riding() == Some(k) && s.p.grounded && !s.died(), "{model:?}: {:?} at {} over {}", s.p.state, s.p.pos, t.pose(k, s.clock).pos);
        // Standing still on it means moving with it, for seconds.
        let local = |s: &Street| {
            let c = t.pose(k, s.clock);
            c.rot().inverse() * (s.p.pos - c.pos)
        };
        let from = local(&s);
        let at = s.p.pos;
        s.run(2.4);
        assert!(s.p.riding() == Some(k) && local(&s).distance(from) < 0.06, "{model:?}: slid from {from} to {}", local(&s));
        assert!(s.p.pos.distance(at) > 4.0 && s.p.speed() < 0.5);
        // Jumped off, its speed comes along.
        let v = t.pose(k, s.clock).vel();
        s.input.jump = true;
        s.tick();
        s.input.jump = false;
        s.tick();
        assert!(s.p.vel.y > 6.0 && (Vec3::new(s.p.vel.x, 0.0, s.p.vel.z) - v).length() < 1.2, "{model:?}: {} off a car at {v}", s.p.vel);
    }
}

#[test]
fn a_ride_round_the_corner_turns_the_rider() {
    // A car that is about to turn: its heading changes by a quarter in the next seconds.
    let t = traffic();
    let (k, clock) = (0..t.cars.len()).flat_map(|k| (0..64).map(move |n| (k, 30.0 + n as f64 * 0.5))).find(|(k, c)| t.pose(*k, *c).speed == 0.0 && t.pose(*k, *c + 0.6).speed > 0.5 && turn_between(t.pose(*k, *c).yaw, t.pose(*k, *c + 5.0).yaw).abs() > 1.4).expect("somebody turns");
    let p = t.pose(k, clock);
    let mut s = Street::new(p.pos + Vec3::Y * (t.cars[k].model.girth().1 + 0.03) + p.rot() * Vec3::Z * 0.2, clock);
    s.run(5.5);
    let c = t.pose(k, s.clock);
    assert!(s.p.riding() == Some(k), "thrown off at {} from {}", s.p.pos, c.pos);
    assert!((s.p.turned.abs() - std::f32::consts::FRAC_PI_2).abs() < 0.05, "{}", s.p.turned);
    let _ = Quat::IDENTITY;
}

#[test]
fn nobody_on_a_roof_ever_hears_of_a_car() {
    let mut s = Street::new(Vec3::new(0.0, 60.0, 0.0), 12.0);
    let mut plain = PlayerSim::new(Vec3::new(0.0, 60.0, 0.0), 0.0);
    s.input.wish = Vec2::new(0.3, 1.0);
    for _ in 0..60 {
        s.tick();
        plain.step(&s.input, &s.world, &Features::default(), &Tuning::default(), SIM_DT);
        assert_eq!((s.p.pos, s.p.vel), (plain.pos, plain.vel));
    }
}

/// Across all lanes of an avenue, starting when it looks clear.
#[test]
fn a_street_can_be_crossed_by_whoever_looks() {
    let t = traffic();
    let (mut looked, mut blind) = (0, 0);
    for n in 0..160 {
        let line = [-300.0, -100.0, 100.0, 200.0, 400.0][n % 5];
        let from = Vec3::new(line - ROAD - 0.6, 0.02, -340.0 + (n % 8) as f32 * 100.0 + (n % 7) as f32 * 8.0);
        for look in [true, false] {
            let mut clock = 20.0 + n as f64 * 3.7;
            if look {
                // Nobody within two seconds of the crossing line.
                let clear = |c: f64| (0..20).all(|k| t.near(from + Vec3::X * ROAD, 9.5, c + k as f64 * 0.1).next().is_none());
                while !clear(clock) {
                    clock += 0.1;
                }
            }
            let mut s = Street::new(from, clock);
            s.input = MoveInput { wish: Vec2::Y, yaw: yaw_of(Vec3::X), ..Default::default() };
            s.run(1.9);
            *(if look { &mut looked } else { &mut blind }) += s.died() as usize;
        }
    }
    println!("of 160 who looked {looked} were run over, of 160 who did not {blind}");
    assert!(looked == 0 && blind > 3, "{looked} {blind}");
}

/// Pillars, masts and legs stand between the lanes or beside them, never in one.
#[test]
fn nothing_solid_stands_in_the_lanes() {
    use shared::city::{BLOCKS, City, PITCH};
    let c = City::generate(shared::DEFAULT_SEED);
    let mut bad = vec![];
    for s in c.solids.iter().filter(|s| s.collides()) {
        let (lo, hi) = s.aabb();
        if lo.y > 3.4 || hi.y < 0.25 {
            continue;
        }
        for k in (0..=BLOCKS).filter(|k| *k != BLOCKS / 2) {
            let line = (k as f32 - BLOCKS as f32 * 0.5) * PITCH;
            for (a, b, along) in [(lo.x, hi.x, (lo.z, hi.z)), (lo.z, hi.z, (lo.x, hi.x))] {
                let edge = BLOCKS as f32 * PITCH * 0.5;
                if along.1 < -edge || along.0 > edge {
                    continue;
                }
                // Both sides of the yellow lines, up to where the kerb begins.
                if [(-5.6, -0.60), (0.60, 5.6)].iter().any(|(p, q)| a < line + q && b > line + p) {
                    bad.push(format!("{:?} {:?} at {:.1}, {:.1} wide", s.role, s.surface, s.center, s.half * 2.0));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{} things in the way\n{}", bad.len(), bad[..bad.len().min(12)].join("\n"));
}
