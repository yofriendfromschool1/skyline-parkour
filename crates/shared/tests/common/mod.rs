//! A flat test lab around the real controller and real collision geometry.
#![allow(dead_code)]

use shared::glam::{Vec2, Vec3};
use shared::movement::*;
use shared::world::*;
use shared::{BoxWorld, SIM_DT};

pub struct Lab {
    pub world: BoxWorld,
    pub features: Features,
    pub p: PlayerSim,
    pub input: MoveInput,
    pub tune: Tuning,
    pub log: Vec<MoveEvent>,
    pub t: f32,
    /// Tap Up whenever there is something to vault, as a player would.
    pub vaults: bool,
    pub tapped: bool,
}

pub fn slab(min: [f32; 3], max: [f32; 3]) -> Solid {
    Solid::from_min_max(min.into(), max.into(), Surface::Concrete, Role::Building)
}

/// Floor whose top is y=0, running toward -Z (the direction yaw 0 faces).
pub fn runway(len: f32) -> Solid {
    slab([-30.0, -2.0, -len], [30.0, 0.0, 10.0])
}

impl Lab {
    pub fn new(solids: &[Solid], start: Vec3) -> Self {
        Self::with(solids, Features::default(), start)
    }
    pub fn with(solids: &[Solid], features: Features, start: Vec3) -> Self {
        for s in solids {
            assert!(s.is_valid());
        }
        let mut lab = Self {
            world: BoxWorld::new(solids),
            features,
            p: PlayerSim::new(start, 0.0),
            input: MoveInput::default(),
            tune: Tuning::default(),
            log: vec![],
            t: 0.0,
            vaults: false,
            tapped: false,
        };
        lab.run(0.1);
        lab
    }
    pub fn tick(&mut self) {
        let mut input = self.input;
        self.tapped = self.vaults && !input.jump && !self.tapped && self.p.vault_ahead(&self.world, &self.tune);
        input.jump |= self.tapped;
        self.p.step(&input, &self.world, &self.features, &self.tune, SIM_DT);
        self.t += SIM_DT;
        self.log.append(&mut self.p.events);
        assert!(self.p.pos.is_finite() && self.p.vel.is_finite(), "NaN in {:?}", self.p.state);
        // The invariant behind every test: the body never ends a tick inside a wall,
        // unless it is on its way through one.
        assert!(
            self.p.state == MoveState::Phase ||
            self.world.depenetrate(self.p.capsule(), self.p.pos).length() < 0.03,
            "clipped by {} in {:?} at {}",
            self.world.depenetrate(self.p.capsule(), self.p.pos).length(),
            self.p.state,
            self.p.pos
        );
    }
    pub fn run(&mut self, secs: f32) {
        for _ in 0..(secs / SIM_DT).round() as usize {
            self.tick();
        }
    }
    pub fn until(&mut self, max: f32, mut f: impl FnMut(&PlayerSim) -> bool) -> f32 {
        let start = self.t;
        while !f(&self.p) {
            self.tick();
            assert!(self.t - start < max, "timed out in {:?} at {} vel {}", self.p.state, self.p.pos, self.p.vel);
        }
        self.t - start
    }
    pub fn forward(&mut self) -> &mut Self {
        self.input.wish = Vec2::Y;
        self
    }
    pub fn tap_jump(&mut self) {
        self.input.jump = false;
        self.tick();
        self.input.jump = true;
        self.tick();
        self.input.jump = false;
    }
    /// Press the wall-exit jump with the view turned `away` radians off the wall.
    pub fn kick(&mut self, yaw: f32) {
        self.input.yaw = yaw;
        self.tap_jump();
    }
    pub fn tricks(&self) -> Vec<Trick> {
        self.log.iter().filter_map(|e| if let MoveEvent::Trick(t) = e { Some(*t) } else { None }).collect()
    }
    pub fn did(&self, t: Trick) -> bool {
        self.log.contains(&MoveEvent::Trick(t))
    }
    pub fn full_speed(solids: &[Solid]) -> Self {
        let mut lab = Self::new(solids, Vec3::new(0.0, 0.05, 5.0));
        lab.forward().run(1.6);
        lab
    }
}

pub fn wall_lab() -> Lab {
    let wall = slab([-20.0, 0.0, -14.0], [20.0, 40.0, -10.0]);
    let mut l = Lab::new(&[runway(200.0), wall], Vec3::new(0.0, 0.05, 0.0));
    l.forward();
    l.input.jump = false;
    l.until(3.0, |p| p.pos.z < -8.6);
    l.input.jump = true;
    l
}

pub fn wallrun_lab(right: bool) -> Lab {
    let s: f32 = if right { 1.0 } else { -1.0 };
    let (a, b) = (s * 1.6, s * 5.0);
    let wall = slab([a.min(b), -40.0, -90.0], [a.max(b), 30.0, -6.0]);
    let floor = slab([-10.0, -2.0, -6.0], [10.0, 0.0, 14.0]);
    let pit = slab([-50.0, -42.0, -120.0], [50.0, -40.0, 20.0]);
    let mut l = Lab::new(&[wall, floor, pit], Vec3::new(0.0, 0.05, 12.0));
    l.forward().until(3.0, |p| p.pos.z < -4.4);
    l.input.yaw = -s * 0.22;
    l.input.jump = true;
    l
}

/// Floating at `pos` with nothing below. Everything is lifted well clear of the
/// depth at which the game gives a fall up as lost.
pub fn midair(solids: &[Solid], pos: Vec3, vel: Vec3) -> Lab {
    const LIFT: f32 = 200.0;
    let all: Vec<Solid> = solids.iter().map(|s| Solid { center: s.center + Vec3::Y * LIFT, ..*s }).collect();
    let pos = pos + Vec3::Y * LIFT;
    let mut l = Lab::new(&all, pos);
    l.p = PlayerSim::new(pos, 0.0);
    l.p.vel = vel;
    l.log.clear();
    l
}

/// Lean toward a side with jump held until something happens or time is up.
pub fn reach_for(l: &mut Lab, side: f32, base: f32, secs: f32) -> bool {
    l.input.wish = Vec2::Y;
    l.input.yaw = base - side * 0.2;
    l.input.jump = false;
    l.tick();
    l.input.jump = true;
    for _ in 0..(secs / SIM_DT) as usize {
        l.tick();
        if l.p.state.is_wallrun() {
            l.input.yaw = base;
            l.input.jump = false;
            return true;
        }
    }
    false
}
