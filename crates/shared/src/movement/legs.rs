//! Left leg: the energy can and the cyber leg. And doors, which legs go through.

use super::*;

/// Stations of the pocket radio.
pub const STATIONS: u8 = 4;

/// A thrown can, on its way.
#[derive(Clone, Copy, Debug)]
pub struct Can {
    pub pos: Vec3,
    pub vel: Vec3,
    pub age: f32,
}

/// The left-leg key held this long throws the can instead of opening it.
const HOLD: f32 = 0.18;
/// A door stands open this long.
const OPEN: f32 = 14.0;

impl PlayerSim {
    /// 0 ready, 1 just used.
    pub fn hip_cooldown(&self) -> f32 {
        (self.hip_cd / self.hip_cd_from).clamp(0.0, 1.0)
    }

    fn wait_hip(&mut self, secs: f32) {
        (self.hip_cd, self.hip_cd_from) = (secs, secs);
    }

    pub(super) fn step_hip(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        self.hip_cd = (self.hip_cd - dt).max(0.0);
        let press = input.hip && !self.hip_was;
        self.hip_was = input.hip;
        if let Some(c) = &mut self.can {
            c.age += dt;
            c.vel.y -= tune.gravity_down * 0.6 * dt;
            c.pos += c.vel * dt;
            if c.age > 3.0 {
                self.can = None;
            }
        }
        self.can_hop(world, tune);
        match self.loadout.hip {
            HipGear::None => self.hip_hold = None,
            HipGear::Can => {
                if press {
                    if self.hip_cd > 0.0 {
                        self.events.push(MoveEvent::GearDenied);
                    } else {
                        self.hip_hold = Some(0.0);
                    }
                }
                let Some(t) = self.hip_hold else { return };
                if !input.hip {
                    self.hip_hold = None;
                    self.drink(tune);
                } else if t + dt >= HOLD {
                    self.hip_hold = None;
                    self.throw_can(tune);
                } else {
                    self.hip_hold = Some(t + dt);
                }
            }
            HipGear::CyberLeg if press => self.kick_up(world, tune),
            HipGear::CyberLeg => {}
        }
    }

    // --- energy can ----------------------------------------------------------------

    fn drink(&mut self, tune: &Tuning) {
        self.health = (self.health + tune.can_heal).min(100.0);
        // Back on both feet.
        if self.state == MoveState::Stagger && self.pending.is_none() {
            self.enter(MoveState::Run);
        }
        self.forget(T::Hurt);
        self.wait_hip(tune.can_cd);
        self.counts.hip = self.counts.hip.wrapping_add(1);
        self.events.push(MoveEvent::Drink);
    }

    fn throw_can(&mut self, tune: &Tuning) {
        let at = self.anchor() + Vec3::Y * 0.9;
        let vel = self.vel + look_dir(self.yaw, self.pitch) * tune.can_throw;
        self.can = Some(Can { pos: at, vel, age: 0.0 });
        self.wait_hip(tune.can_cd);
        self.counts.hip = self.counts.hip.wrapping_add(1);
        self.events.push(MoveEvent::CanThrown { at, vel });
    }

    /// Up with the can under the feet: one more jump out of nothing.
    fn can_hop(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        let Some(can) = self.can else { return };
        if self.grounded || self.ago(T::JumpPress) > 0.1 || self.path.is_some() || !(self.state.is_air() || self.flying()) {
            return;
        }
        let feet = self.pos;
        if can.pos.y > feet.y + 0.7 || can.pos.distance(feet) > tune.can_reach {
            return;
        }
        self.can = None;
        self.legs_down(world);
        let level = flat(self.vel);
        self.vel = level + level.normalize_or_zero() * 1.5 + Vec3::Y * tune.can_hop;
        self.fall_peak = 0.0;
        self.dive = None;
        self.mark(T::Kick);
        self.leave_ground();
        self.trick(Trick::CanHop);
    }

    // --- cyber leg -----------------------------------------------------------------

    /// Straight up, with whatever speed there was turned to the keys.
    fn kick_up(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        if self.hip_cd > 0.0 || !(self.grounded || self.upshift_ready) {
            self.events.push(MoveEvent::Denied(Denied::Upshift));
            return;
        }
        // From the ground it is free, but not at once again.
        if self.grounded {
            self.wait_hip(tune.upshift_cd);
        } else {
            self.upshift_ready = false;
        }
        self.legs_down(world);
        self.let_loose();
        self.deck = None;
        let speed = self.speed();
        let level = self.wish.try_normalize().map_or(flat(self.vel), |w| w * speed);
        self.vel = level + Vec3::Y * (2.0 * tune.gravity_up * tune.upshift).sqrt();
        self.fall_peak = 0.0;
        self.pending = None;
        self.leave_ground();
        self.mark(T::Kick);
        self.counts.hip = self.counts.hip.wrapping_add(1);
        self.events.push(MoveEvent::Upshift);
        self.trick(Trick::Upshift);
    }

    /// What the leg makes of a long jump just taken: more speed along the keys, or, with
    /// none held, height out of it.
    pub(super) fn kinetic(&mut self, tune: &Tuning) {
        if self.loadout.hip != HipGear::CyberLeg {
            return;
        }
        let (speed, vy) = (self.speed(), self.vel.y);
        self.vel = match self.wish.try_normalize() {
            Some(w) => w * (speed + self.gain(speed, speed * tune.kinetic)) + Vec3::Y * vy,
            None => flat(self.vel) * 0.3 + Vec3::Y * vy.hypot(speed * 0.75),
        };
    }

    /// Share of its speed a wallrun loses. None at all with the leg.
    pub(super) fn bleed(&self, tune: &Tuning) -> f32 {
        if self.loadout.hip == HipGear::CyberLeg { 0.0 } else { tune.wallrun_bleed }
    }

    // --- doors ---------------------------------------------------------------------

    /// Through a rooftop door: a push opens it, a run takes it off its hinges. Nothing
    /// is lost either way.
    pub(super) fn check_doors(&mut self, features: &Features, dt: f32) {
        self.doors_open.retain_mut(|d| {
            d.1 -= dt;
            d.1 > 0.0
        });
        let speed = self.speed();
        for (index, d) in features.doors.iter().enumerate() {
            let to = self.pos - d.pos;
            if to.x.abs() > 4.0 || to.z.abs() > 4.0 || !(-0.8..d.height).contains(&to.y) {
                continue;
            }
            let ahead = to.dot(d.normal);
            let side = (to - d.normal * ahead).dot(Vec3::new(-d.normal.z, 0.0, d.normal.x));
            if side.abs() > d.half_width || ahead.abs() > 0.7 + speed * dt || self.doors_open.iter().any(|o| o.0 == index) {
                continue;
            }
            self.doors_open.push((index, OPEN));
            let hard = speed > 5.0;
            self.events.push(MoveEvent::Door { index, hard });
            if hard {
                self.trick(Trick::DoorSmash);
            }
        }
    }
}
