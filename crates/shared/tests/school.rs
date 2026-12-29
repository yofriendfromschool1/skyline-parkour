//! Every lesson of the school can be learnt: each is played here by a script, on the decks
//! in the city, with nothing but what somebody could press.

use shared::bot::{Bot, Leg, Waypoint};
use shared::city::City;
use shared::glam::{Vec2, Vec3};
use shared::lessons::{Learned, Lesson, Pupil};
use shared::movement::*;
use shared::tricks::Trick;
use shared::{BoxWorld, DEFAULT_SEED, SIM_DT};
use std::f32::consts::{FRAC_PI_2, PI};
use std::sync::OnceLock;

fn city() -> &'static (City, BoxWorld) {
    static C: OnceLock<(City, BoxWorld)> = OnceLock::new();
    C.get_or_init(|| {
        let c = City::generate(DEFAULT_SEED);
        let w = c.world();
        (c, w)
    })
}

fn lesson(title: &str) -> &'static Lesson {
    city().0.stages.iter().flat_map(|s| &s.lessons).find(|l| l.title == title).unwrap_or_else(|| panic!("no lesson called {title}"))
}

/// Somebody at a lesson. East is ahead.
struct Class {
    p: PlayerSim,
    i: MoveInput,
    l: &'static Lesson,
    pupil: Pupil,
    learned: Vec<Learned>,
    log: Vec<MoveEvent>,
    t: f32,
}

const EAST: f32 = -FRAC_PI_2;

impl Class {
    fn new(title: &str) -> Self {
        let l = lesson(title);
        let mut p = PlayerSim::new(l.start + Vec3::Y * 0.05, l.yaw);
        p.loadout = l.kit;
        p.loadout.repair_for_tests();
        let mut c = Self { p, i: MoveInput { yaw: l.yaw, ..Default::default() }, l, pupil: Pupil::default(), learned: vec![], log: vec![], t: 0.0 };
        assert!((l.yaw - EAST).abs() < 0.01);
        c.run(0.15);
        assert!(c.p.grounded, "{title}: nothing to stand on at {}", l.start);
        c
    }

    fn tick(&mut self) {
        let was = self.p.pos;
        self.p.step(&self.i, &city().1, &city().0.features, &Tuning::default(), SIM_DT);
        self.t += SIM_DT;
        let events = std::mem::take(&mut self.p.events);
        self.learned.extend(self.pupil.update(self.l, was, self.p.pos, &events));
        self.log.extend(events);
    }

    fn run(&mut self, secs: f32) {
        for _ in 0..(secs / SIM_DT).round() as usize {
            self.tick();
        }
    }

    fn until(&mut self, max: f32, f: impl Fn(&PlayerSim) -> bool) -> bool {
        let end = self.t + max;
        while self.t < end {
            if f(&self.p) {
                return true;
            }
            self.tick();
        }
        false
    }

    fn jump(&mut self) {
        self.i.jump = false;
        self.tick();
        self.i.jump = true;
        self.tick();
        self.i.jump = false;
    }

    fn east(&self) -> f32 {
        self.p.pos.x - self.l.start.x
    }

    /// Walk the rest with the runner.
    fn finish(&mut self) {
        let mut bot = Bot::new(vec![Waypoint::new(self.p.pos, Leg::Run), Waypoint::new(self.l.ring, Leg::Land), Waypoint::new(self.l.ring, Leg::Run)], self.p.pos);
        for _ in 0..(8.0 / SIM_DT) as usize {
            if self.learned.last() == Some(&Learned::Lesson) || bot.done() {
                break;
            }
            self.i = bot.think(&self.p, &city().1, SIM_DT);
            self.tick();
        }
    }

    fn passed(&self) {
        let tricks: Vec<_> = self.log.iter().filter(|e| matches!(e, MoveEvent::Trick(_) | MoveEvent::Rolled(_) | MoveEvent::Died)).collect();
        assert!(self.learned.last() == Some(&Learned::Lesson), "{}: {:?} at {:.1} (ring {:.1}), {tricks:?}", self.l.title, self.learned, self.p.pos, self.l.ring);
    }
}

trait Repair {
    fn repair_for_tests(&mut self);
}
impl Repair for shared::loadout::Loadout {
    /// Whatever a lesson hands out is worn as it is, at any level.
    fn repair_for_tests(&mut self) {}
}

#[test]
fn run() {
    let mut c = Class::new("Run");
    c.i.wish = Vec2::Y;
    c.run(3.0);
    c.passed();
}

#[test]
fn edge_jump() {
    let mut c = Class::new("Edge jump");
    c.i.wish = Vec2::Y;
    // The edge is 11 metres on.
    assert!(c.until(3.0, |p| p.pos.x > c_edge("Edge jump", 11.0) - 0.45));
    c.jump();
    c.run(1.6);
    c.passed();
    // From three metres back it falls short.
    let mut c = Class::new("Edge jump");
    c.i.wish = Vec2::Y;
    c.until(3.0, |p| p.pos.x > c_edge("Edge jump", 11.0) - 3.2);
    c.jump();
    c.run(2.0);
    assert!(c.learned.is_empty() && c.p.pos.y < c.l.start.y - 2.0, "too easy: {}", c.p.pos);
}

fn c_edge(title: &str, on: f32) -> f32 {
    lesson(title).start.x + on
}

#[test]
fn both_vaults() {
    for (title, mode) in [("Monkey vault", VaultMode::Monkey), ("Speed vault", VaultMode::Speed)] {
        let mut c = Class::new(title);
        while c.p.vault_mode != mode {
            c.i.swap = true;
            c.tick();
            c.i.swap = false;
            c.tick();
        }
        c.i.wish = Vec2::Y;
        let rail = if title == "Monkey vault" { 9.0 } else { 4.5 };
        assert!(c.until(3.0, |p| p.pos.x > c_edge(title, rail) - 1.1));
        c.jump();
        c.run(1.6);
        c.passed();
    }
}

#[test]
fn timed_roll() {
    let mut c = Class::new("Timed roll");
    c.i.wish = Vec2::Y;
    assert!(c.until(4.0, |p| !p.grounded));
    let floor = c.l.ring.y;
    // Six hundredths before the ground.
    assert!(c.until(3.0, |p| p.pos.y - floor < -p.vel.y * 0.06));
    c.i.down = true;
    c.run(0.05);
    c.i.down = false;
    c.run(2.5);
    c.passed();
    // Without it the fall hurts, and nothing is learnt.
    let mut c = Class::new("Timed roll");
    c.i.wish = Vec2::Y;
    c.run(5.0);
    assert!(c.learned.is_empty() && c.p.health < 100.0);
}

#[test]
fn slide() {
    let mut c = Class::new("Slide");
    c.i.wish = Vec2::Y;
    assert!(c.until(3.0, |p| p.pos.x > c_edge("Slide", 5.0)));
    c.i.down = true;
    c.until(2.0, |p| p.pos.x > c_edge("Slide", 13.0));
    c.i.down = false;
    c.run(1.5);
    c.passed();
}

#[test]
fn wall_climb_boost() {
    let mut c = Class::new("Wall climb boost");
    // The shaft is what the runner knows how to do.
    let l = c.l;
    let mut bot = Bot::new(vec![Waypoint::new(l.start, Leg::Run), Waypoint::new(l.start + Vec3::X * 4.9, Leg::Run), Waypoint::new(Vec3::new(l.start.x + 12.5, l.ring.y, l.start.z), Leg::Chimney), Waypoint::new(l.ring, Leg::Run)], l.start);
    while !bot.done() && c.t < 12.0 {
        c.i = bot.think(&c.p, &city().1, SIM_DT);
        c.tick();
    }
    c.passed();
}

#[test]
fn static_long_jump() {
    let mut c = Class::new("Static long jump");
    // Back against the wall, a hop, and off it.
    c.i.wish = -Vec2::Y;
    c.run(0.35);
    c.i.wish = Vec2::ZERO;
    c.run(0.1);
    c.jump();
    c.run(0.12);
    c.i.wish = Vec2::Y;
    c.i.charge = true;
    c.jump();
    c.i.charge = false;
    c.finish();
    c.passed();
}

#[test]
fn wallrun_dash() {
    let mut c = Class::new("Wallrun dash");
    // Over to the right, along the wall, and off again at once (>= 13.5 m/s entry via Long Jump).
    c.i.wish = Vec2::Y;
    c.i.yaw = EAST - 0.32;
    assert!(c.until(2.0, |p| p.pos.x > c_edge("Wallrun dash", 8.6)));
    c.i.charge = true;
    c.i.jump = true;
    assert!(c.until(1.2, |p| p.state.is_wallrun()), "{:?} at {:.1}", c.p.state, c.p.pos);
    c.i.charge = false;
    c.i.jump = false;
    c.i.yaw = EAST;
    c.run(0.05);
    println!("on the wall {:.1} m on, {:.1} m/s", c.east(), c.p.speed());
    c.i.yaw = EAST + 0.12;
    c.jump();
    println!("off it at {:.1} m/s, {:.1} up", c.p.speed(), c.p.vel.y);
    let floor = c.l.start.y;
    c.until(3.0, |p| p.grounded || p.pos.y < floor - 0.1);
    println!("back at that height {:.1} m on", c.east());
    c.finish();
    c.passed();
}

#[test]
fn double_wallrun() {
    let mut c = Class::new("Double wallrun");
    c.i.wish = Vec2::Y;
    c.i.yaw = EAST + 0.55;
    c.run(0.42);
    c.i.jump = true;
    assert!(c.until(1.6, |p| p.state.is_wallrun()), "{:?} at {:.1}", c.p.state, c.p.pos);
    c.i.jump = false;
    c.i.yaw = EAST;
    c.run(0.35);
    c.i.yaw = EAST + PI;
    c.i.quickturn = true;
    c.tick();
    c.i.quickturn = false;
    c.run(0.3);
    assert!(c.learned.contains(&Learned::Technique), "{:?}", c.log);
    c.run(1.0);
    c.finish();
    c.passed();
}

#[test]
fn dropdown_dash() {
    let mut c = Class::new("Dropdown dash");
    // Up to the right edge, looking along it, and over the side.
    c.i.wish = Vec2::X;
    c.i.walk = true;
    c.until(1.0, |p| p.pos.z > lesson("Dropdown dash").start.z + 0.35);
    c.i.wish = Vec2::ZERO;
    c.i.walk = false;
    c.run(0.2);
    c.i.down = true;
    c.run(0.05);
    c.i.down = false;
    c.run(0.2);
    assert_eq!(c.p.state, MoveState::Dropdown, "at {}", c.p.pos);
    c.i.wish = Vec2::Y;
    c.i.charge = true;
    c.jump();
    c.i.charge = false;
    c.run(0.06);
    // The wall is on the left now.
    c.i.yaw = EAST + 0.25;
    c.i.jump = true;
    assert!(c.until(1.0, |p| p.state.is_wallrun()), "{:?} {:?}", c.p.state, c.log);
    c.i.jump = false;
    c.i.yaw = EAST;
    c.run(0.06);
    c.jump();
    c.finish();
    c.passed();
}

#[test]
fn downshift() {
    let mut c = Class::new("Downshift");
    c.i.wish = Vec2::Y;
    assert!(c.until(4.0, |p| !p.grounded));
    c.run(0.25);
    c.i.charge = true;
    c.tick();
    c.i.crouch = true;
    c.run(0.05);
    (c.i.charge, c.i.crouch) = (false, false);
    c.run(0.1);
    let floor = c.l.ring.y;
    c.until(2.0, |p| p.pos.y - floor < -p.vel.y * 0.06);
    c.i.down = true;
    c.run(0.05);
    c.i.down = false;
    c.finish();
    c.passed();
}

#[test]
fn mag_rail() {
    let mut c = Class::new("Mag Rail");
    c.i.wish = Vec2::Y;
    c.i.yaw = EAST + 0.24;
    assert!(c.until(3.0, |p| p.pos.x > c_edge("Mag Rail", 11.2)));
    c.jump();
    c.run(0.35);
    c.i.yaw = EAST - 0.1;
    c.i.left = true;
    c.run(0.05);
    c.i.left = false;
    c.run(0.06);
    c.jump();
    c.finish();
    c.passed();
}

/// Aim at a point with the eyes where they are.
fn aim(c: &mut Class, at: Vec3) {
    let eye = c.p.anchor() + Vec3::Y * c.p.eye_height();
    let d = (at - eye).normalize();
    (c.i.yaw, c.i.pitch) = (yaw_of(d.with_y(0.0)), d.y.asin());
}

#[test]
fn winch() {
    let mut c = Class::new("Winch");
    c.i.wish = Vec2::Y;
    c.until(3.0, |p| p.pos.x > c_edge("Winch", 7.0));
    c.i.wish = Vec2::ZERO;
    c.run(0.5);
    let l = c.l;
    aim(&mut c, Vec3::new(l.start.x + 12.0, l.ring.y - 0.4, l.start.z));
    c.i.left = true;
    c.run(0.05);
    c.i.left = false;
    c.i.wish = Vec2::Y;
    c.until(2.0, |p| p.state != MoveState::Swing);
    c.i.pitch = 0.0;
    c.i.jump = true;
    c.run(0.4);
    c.i.jump = false;
    c.finish();
    c.passed();
}

#[test]
fn grapple_dash() {
    let mut c = Class::new("Grapple dash");
    c.i.wish = Vec2::Y;
    assert!(c.until(3.0, |p| p.pos.x > c_edge("Grapple dash", 7.0)));
    c.i.charge = true;
    c.jump();
    c.i.charge = false;
    c.run(0.35);
    let l = c.l;
    aim(&mut c, Vec3::new(l.start.x + 23.5, l.start.y + 5.0, l.start.z));
    c.i.left = true;
    c.run(0.10);
    c.i.left = false;
    c.jump();
    c.i.pitch = 0.0;
    c.finish();
    c.passed();
}

#[test]
fn glider_and_wingsuit() {
    for (title, far) in [("Glider and charge boost", 78.0), ("Wingsuit", 82.0)] {
        let mut c = Class::new(title);
        c.i.wish = Vec2::Y;
        assert!(c.until(4.0, |p| !p.grounded), "{title}");
        c.run(0.3);
        c.i.back = true;
        c.run(0.05);
        c.i.back = false;
        c.i.pitch = -0.08;
        c.run(0.5);
        c.i.charge = true;
        c.run(0.05);
        c.i.charge = false;
        // Hold the nose on the deck.
        let (ring, start) = (c.l.ring, c.l.start);
        while c.t < 12.0 && !c.p.grounded && c.east() < far + 60.0 {
            let to = ring - c.p.pos;
            c.i.pitch = (to.y / to.length()).clamp(-0.6, 0.3) + if title == "Wingsuit" { 0.0 } else { 0.10 };
            c.tick();
        }
        assert!(c.learned.contains(&Learned::Technique), "{title}: {:?}", c.log);
        c.i.pitch = 0.0;
        c.finish();
        c.passed();
        let _ = start;
    }
}

#[test]
fn out_of_a_deadly_fall() {
    let mut c = Class::new("Out of a deadly fall");
    c.i.wish = Vec2::Y;
    c.i.yaw = EAST - 0.16;
    assert!(c.until(4.0, |p| !p.grounded));
    c.i.yaw = EAST - 0.12;
    // Down to where no roll would help any more.
    let top = c.l.start.y;
    c.until(4.0, |p| p.pos.y < top - 33.0);
    c.i.pitch = -0.25;
    c.i.left = true;
    c.run(0.14);
    c.i.left = false;
    (c.i.yaw, c.i.pitch, c.i.jump) = (EAST - 0.1, 0.0, true);
    c.run(0.15);
    c.i.jump = false;
    assert!(c.log.contains(&MoveEvent::Trick(Trick::GrappleCancel)), "{:?} {:.1} {:.1}", c.log, c.p.pos, c.p.vel);
    c.finish();
    c.passed();
}

/// Decks do not hang in walls, and rings stand on something.
#[test]
fn every_lesson_has_solid_ground() {
    let (c, w) = city();
    let mut n = 0;
    for s in &c.stages {
        println!("{}: {}", s.name, s.lessons.iter().map(|l| l.title).collect::<Vec<_>>().join(", "));
        for l in &s.lessons {
            for at in [l.start, l.ring] {
                assert!(!w.overlaps(STAND, at + Vec3::Y * 0.05), "{} is blocked at {at}", l.title);
                assert!(w.cast_ray(at + Vec3::Y * 0.5, Vec3::NEG_Y, 1.0).is_some(), "{} hangs over nothing at {at}", l.title);
            }
            // Keys are named as actions, for whoever has them elsewhere.
            assert!(l.say.contains('{'), "{} names no key", l.title);
            n += 1;
        }
    }
    assert!(c.stages.len() == 3 && n >= 17, "{n}");
    use shared::world::CollisionWorld;
}
