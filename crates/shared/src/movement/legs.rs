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
/// Running at a door this fast is enough to go through it, whatever it is.
pub const RUSH: f32 = 5.0;
/// High-speed threshold required to shatter enterable-interior breakable glass panes (`>= 10.5 m/s`).
pub const GLASS_SHATTER_SPEED: f32 = 10.5;
/// How far off a door can be reached for.
const REACH: f32 = 2.8;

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

    /// The door a hand would reach now: the nearest shut or open one that has a handle and is
    /// not behind the back. Its number, and whether it stands open.
    pub fn door_at_hand(&self, world: &impl CollisionWorld, features: &Features) -> Option<(usize, bool)> {
        if self.state == MoveState::Dead || self.path.is_some() {
            return None;
        }
        let facing = look_flat(self.yaw);
        features
            .doors_by(self.pos)
            .filter(|(_, d)| !matches!(d.kind, DoorKind::Pane | DoorKind::Blast))
            .filter_map(|(i, d)| {
                let off = d.off(self.pos)?;
                let to = flat(d.pos - self.pos);
                let seen = off.abs() < 1.05 || to.dot(facing) > -0.35 * to.length();
                (off.abs() < REACH && seen).then_some((off.abs(), i))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, i)| (i, world.door_open(i)))
    }

    /// The key for doors: open what is shut, shut what is open. Never on somebody who stands
    /// in it.
    /// Whether something is where the body is, such as a door just shut on it.
    pub fn stands_in(&self, world: &impl CollisionWorld) -> bool {
        world.overlaps(self.cap, self.pos)
    }

    pub(super) fn use_door(&mut self, world: &impl CollisionWorld, features: &Features) {
        if let Some((lever_idx, lever)) = features.lever_near(self.pos, 2.8) {
            let door_idx = lever.door;
            if door_idx < features.doors.len() && !world.door_open(door_idx) {
                world.set_door(door_idx, true);
                self.events.push(MoveEvent::LeverPulled { lever: lever_idx, door: door_idx });
                self.events.push(MoveEvent::Door { index: door_idx, act: DoorAct::Open });
                return;
            }
        }
        let Some((index, open)) = self.door_at_hand(world, features) else { return };
        world.set_door(index, !open);
        if open && world.overlaps(self.cap, self.pos) {
            world.set_door(index, true);
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        self.events.push(MoveEvent::Door { index, act: if open { DoorAct::Shut } else { DoorAct::Open } });
    }

    /// Swept pre-collision breakable-glass and rush-door detection.
    /// Runs BEFORE solid wall resolution using the runner's incoming pre-impact speed
    /// (`>= 10.5 m/s` for glass panes) and a forward lookahead sweep (`speed * dt + 0.55 m`)
    /// so hitting glass while sprinting, dashing, vaulting, wallkicking, or swinging ALWAYS
    /// shatters it cleanly on the first impact tick with ~95% horizontal momentum preserved.
    pub(super) fn rush_doors(&mut self, world: &impl CollisionWorld, features: &Features, dt: f32) {
        if self.state == MoveState::Dead {
            return;
        }
        let v = flat(self.vel);
        let h_speed = v.length();
        // Use horizontal speed or total pre-impact speed (catches dives/swings/wallkicks).
        let incoming = h_speed.max(self.vel.length());
        if incoming < RUSH {
            return;
        }
        let fwd_dir = if h_speed > 0.25 { v / h_speed } else { look_flat(self.yaw) };
        let lookahead = self.cap.radius + incoming * dt + 0.55;
        // Also allow Dropkick / Smash on closed non-blast doors.
        let near: Vec<(usize, Door)> = features.doors_by(self.pos).map(|(i, d)| (i, *d)).filter(|(i, d)| !world.door_open(*i) && d.kind != DoorKind::Blast).collect();
        for (index, d) in near {
            let is_pane = d.kind == DoorKind::Pane;
            let dropkicking = self.is_reborn() && self.state == MoveState::Dropkick;
            let need = if is_pane && !dropkicking { GLASS_SHATTER_SPEED } else if dropkicking { 0.0 } else { RUSH };
            if incoming < need {
                continue;
            }
            let to = self.pos - d.pos;
            let ahead = to.dot(d.normal);
            let toward = -v.dot(d.normal) * ahead.signum();
            let tangent = Vec3::new(-d.normal.z, 0.0, d.normal.x);
            let side = (to - d.normal * ahead).dot(tangent);
            let tall = if is_pane {
                self.pos.y + self.cap.height >= d.pos.y - 0.15 && self.pos.y <= d.pos.y + d.height + 0.25
            } else {
                -self.cap.height < to.y && to.y < d.height
            };
            if !tall {
                continue;
            }
            let width_ok = side.abs() <= d.half_width + self.cap.radius * (if is_pane { 0.85 } else { 0.6 });
            let hit = if is_pane {
                // Swept segment intersection against the glass plane along `fwd_dir * lookahead`.
                let approach = -fwd_dir.dot(d.normal) * ahead.signum();
                let dist_hit = ahead.abs() <= lookahead && approach > 0.22 && width_ok;
                let cross_hit = {
                    let next_pos = self.pos + fwd_dir * lookahead;
                    let next_ahead = (next_pos - d.pos).dot(d.normal);
                    let crossed = ahead * next_ahead <= 0.0;
                    let frac = if (ahead - next_ahead).abs() > 1e-4 { (ahead / (ahead - next_ahead)).clamp(0.0, 1.0) } else { 0.0 };
                    let p_hit = self.pos.lerp(next_pos, frac);
                    let s_hit = (p_hit - d.pos).dot(tangent);
                    crossed && s_hit.abs() <= d.half_width + self.cap.radius * 0.85
                };
                dist_hit || cross_hit
            } else {
                width_ok && toward >= need * 0.5 && ahead.abs() <= self.cap.radius + 0.08 + toward * dt * 2.5
            };
            if !hit {
                continue;
            }
            world.set_door(index, true);
            let act = if matches!(d.kind, DoorKind::Red | DoorKind::Pane) { DoorAct::Smash } else { DoorAct::Open };
            if is_pane {
                // Shattering glass disables its collider immediately and preserves ~95% horizontal momentum.
                self.vel.x *= 0.95;
                self.vel.z *= 0.95;
            }
            self.events.push(MoveEvent::Door { index, act });
            if dropkicking && act == DoorAct::Smash {
                self.events.push(MoveEvent::DropkickHit(d.pos + Vec3::Y));
            }
            if act == DoorAct::Smash {
                self.trick(Trick::DoorSmash);
            }
        }
    }
}
