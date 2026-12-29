//! Among the traffic: cars are as solid as walls, roofs of cars as good as any other, and
//! the front of one that is moving is the end of the run.

use super::*;
use crate::traffic::{Pose, Traffic, turn_between};
use crate::world::{BoxWorld, Solid};

/// The city, and the few cars near enough to matter.
struct Among<'a, W> {
    city: &'a W,
    cars: BoxWorld,
}

impl<W: CollisionWorld> CollisionWorld for Among<'_, W> {
    fn cast_ray(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        let near = self.city.cast_ray(origin, dir, max);
        self.cars.cast_ray(origin, dir, near.map_or(max, |h| h.dist)).or(near)
    }
    fn cast_capsule(&self, cap: Capsule, feet: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        let near = self.city.cast_capsule(cap, feet, dir, max);
        self.cars.cast_capsule(cap, feet, dir, near.map_or(max, |h| h.dist)).or(near)
    }
    fn overlaps(&self, cap: Capsule, feet: Vec3) -> bool {
        self.city.overlaps(cap, feet) || self.cars.overlaps(cap, feet)
    }
    fn depenetrate(&self, cap: Capsule, feet: Vec3) -> Vec3 {
        let out = self.cars.depenetrate(cap, feet);
        out + self.city.depenetrate(cap, feet + out)
    }
}

/// Nobody up here has to look out for cars. A bus is three metres high.
const ABOVE: f32 = 7.0;
/// How far round the runner cars are looked for.
const REACH: f32 = 12.0;

impl PlayerSim {
    /// [`PlayerSim::step`] with the traffic as it is at `clock`, the end of this tick.
    #[allow(clippy::too_many_arguments)]
    pub fn step_among(&mut self, input: &MoveInput, world: &impl CollisionWorld, features: &Features, tune: &Tuning, dt: f32, traffic: &Traffic, clock: f64) {
        // The harbour takes whoever falls into it.
        if self.pos.y < crate::city::WATER - 0.5 && self.state != MoveState::Dead {
            self.events.push(MoveEvent::Splash);
            self.die();
            return;
        }
        let low = self.pos.y < ABOVE && self.state != MoveState::Dead && !matches!(self.path, Some(Path { kind: PathKind::Phase, .. }));
        let near: Vec<(usize, Pose)> = if low { traffic.near(self.pos, REACH, clock).collect() } else { Vec::new() };
        if near.is_empty() {
            self.riding = None;
            self.step(input, world, features, tune, dt);
            return;
        }
        // Whoever stands on a car goes where it goes.
        if let Some(k) = self.riding {
            let (was, is) = (traffic.pose(k, clock - dt as f64), traffic.pose(k, clock));
            let step = is.pos - was.pos;
            if step.length() < 2.0 {
                let turn = turn_between(was.yaw, is.yaw);
                self.pos = is.pos + glam::Quat::from_rotation_y(turn) * (self.pos - was.pos);
                self.turned += turn;
                let v = glam::Quat::from_rotation_y(turn) * self.vel;
                self.vel = v;
            } else {
                self.riding = None;
            }
        }
        for (k, p) in &near {
            if self.riding != Some(*k)
                && let Some(v) = traffic.hit(*k, p, self.pos, self.cap.radius, self.cap.height)
            {
                self.run_over(v);
                return;
            }
        }
        let cars = BoxWorld::new(&near.iter().flat_map(|(k, p)| traffic.solids(*k, p)).collect::<Vec<_>>());
        let among = Among { city: world, cars };
        let (was, before) = (self.riding, self.vel);
        self.step(input, &among, features, tune, dt);
        // What the feet are on now.
        let under = (self.grounded && self.path.is_none())
            .then(|| near.iter().find(|(k, p)| BoxWorld::new(&traffic.solids(*k, p).collect::<Vec<_>>()).cast_ray(self.pos + Vec3::Y * 0.2, Vec3::NEG_Y, 0.5).is_some()))
            .flatten();
        self.riding = under.map(|u| u.0);
        if self.riding.is_some() {
            self.grounded_time = 0.0;
        }
        match (was, under) {
            // On to it: from here on speed is told from the car.
            (None, Some((_, p))) => {
                let v = p.vel();
                (self.vel.x, self.vel.z) = (self.vel.x - v.x, self.vel.z - v.z);
            }
            // Off it, with its speed on top of one's own. That goes for the ground too: legs
            // that touch it at the pace of a car have to run.
            (Some(k), None) => {
                let v = traffic.pose(k, clock).vel();
                (self.vel.x, self.vel.z) = (self.vel.x + v.x, self.vel.z + v.z);
                let _ = before;
            }
            _ => {}
        }
    }

    /// [`PlayerSim::step`] with Reborn articulated Monorail trains at world time `clock`.
    /// Front/side hits by a moving train are lethal; landing cleanly on top rides its roof.
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_trams(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
        dt: f32,
        trams: &[crate::city::MagTram],
        clock: f64,
    ) {
        if self.pos.y < crate::city::WATER - 0.5 && self.state != MoveState::Dead {
            self.events.push(MoveEvent::Splash);
            self.die();
            return;
        }
        let active = self.state != MoveState::Dead && !matches!(self.path, Some(Path { kind: PathKind::Phase, .. }));
        let near: Vec<usize> = if active {
            trams
                .iter()
                .enumerate()
                .filter(|(_, t)| t.pos_at(clock).distance(self.pos) < 36.0)
                .map(|(i, _)| i)
                .collect()
        } else {
            Vec::new()
        };
        if near.is_empty() {
            self.riding = None;
            self.step(input, world, features, tune, dt);
            return;
        }
        if let Some(k) = self.riding {
            if let Some(tram) = trams.get(k) {
                let delta = tram.pos_at(clock) - tram.pos_at(clock - dt as f64);
                if delta.length() < 3.5 {
                    self.pos += delta;
                } else {
                    self.riding = None;
                }
            } else {
                self.riding = None;
            }
        }
        for &k in &near {
            if self.riding != Some(k)
                && let Some(v) = trams[k].hit_at(clock, self.pos, self.cap.radius, self.cap.height)
            {
                self.run_over(v);
                return;
            }
        }
        let tram_solids: Vec<Solid> = near.iter().flat_map(|&k| trams[k].solids_at(clock)).collect();
        let cars = BoxWorld::new(&tram_solids);
        let among = Among { city: world, cars };
        let was = self.riding;
        self.step(input, &among, features, tune, dt);
        let under = (self.grounded && self.path.is_none())
            .then(|| {
                near.iter().copied().find(|&k| {
                    BoxWorld::new(&trams[k].solids_at(clock))
                        .cast_ray(self.pos + Vec3::Y * 0.2, Vec3::NEG_Y, 0.55)
                        .is_some()
                })
            })
            .flatten();
        self.riding = under;
        if self.riding.is_some() {
            self.grounded_time = 0.0;
        }
        match (was, under) {
            (None, Some(_)) => {
                // Smooth rooftop mag-landing: lock footing cleanly onto the moving train roof
                // without blasting the runner backward off the rear car at -45 m/s.
                (self.vel.x, self.vel.z) = (self.vel.x * 0.25, self.vel.z * 0.25);
            }
            (Some(k), None) => {
                if let Some(tram) = trams.get(k) {
                    let v = tram.state_at(clock).2;
                    (self.vel.x, self.vel.z) = (self.vel.x + v.x, self.vel.z + v.z);
                }
            }
            _ => {}
        }
    }

    /// Whether the feet are on a car, and which.
    pub fn riding(&self) -> Option<usize> {
        self.riding
    }

    /// Run over by something this fast. There is no getting up from that.
    fn run_over(&mut self, v: Vec3) {
        let at = self.pos + Vec3::Y * 0.9;
        self.events.push(MoveEvent::Struck { at, vel: v });
        self.die();
        // Off the bonnet and through the air, until it starts over.
        self.vel = v * 0.75 + Vec3::Y * (3.0 + v.length() * 0.22);
        self.cap = LOW;
    }

    /// The fall of somebody who can do nothing about it any more.
    pub(super) fn tumble(&mut self, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        if self.vel.length() < 0.1 {
            return;
        }
        self.vel.y = (self.vel.y - tune.gravity_down * dt).max(-tune.terminal);
        self.slide_move(world, dt);
        if self.probe_ground(world, 0.05).is_some() {
            let keep = (-4.0 * dt).exp();
            self.vel = Vec3::new(self.vel.x * keep, self.vel.y.min(0.0), self.vel.z * keep);
        }
    }
}
