//! Climbable industrial steel lattice Trusses & Reborn vertical climb pipes,
//! with timed `Shift` (`DownMovement`) fall-catch to cancel lethal fall damage.

use super::*;
use crate::world::Truss;

/// Timing window (seconds) for pressing `Shift` (`DownMovement`) right before grabbing a truss
/// to catch a high/lethal fall cleanly.
pub const TRUSS_CATCH_WINDOW: f32 = 0.180;
/// Cooldown after kicking or dropping off a truss before re-grabbing.
const TRUSS_COOLDOWN: f32 = 0.35;
/// Horizontal reach from runner capsule center to truss face.
const TRUSS_REACH: f32 = 0.55;

#[derive(Clone, Copy, Debug)]
pub(super) struct TrussHold {
    pub truss: Truss,
    pub step_acc: f32,
}

impl PlayerSim {
    pub fn on_truss(&self) -> Option<Truss> {
        self.truss.map(|h| h.truss)
    }

    /// Approach/grab a climbable Truss or Pipe. High/lethal falls cancel ALL fall damage ONLY
    /// when `Shift` (`DownMovement`) was pressed within `0..=180 ms` before impact/grab;
    /// otherwise real fall damage is dealt.
    pub(super) fn try_truss(&mut self, input: &MoveInput, features: &Features, tune: &Tuning) -> bool {
        if self.truss_cd > 0.0
            || self.path.is_some()
            || matches!(self.state, MoveState::Dead | MoveState::Truss | MoveState::Dropdown)
            || features.trusses.is_empty()
        {
            return false;
        }
        let Some((_, truss)) = features.truss_near(self.pos, self.cap.height, TRUSS_REACH) else {
            return false;
        };
        let truss = *truss;
        let facing_in = look_flat(self.yaw).dot(-truss.normal);
        let moving_in = self.wish.dot(-truss.normal);

        if self.grounded {
            // On the ground, grab when intentionally walking into the truss or pressing Jump near it.
            let want_grab = (moving_in > 0.25 && facing_in > 0.15) || (self.ago(T::JumpPress) < tune.buffer && facing_in > -0.1);
            if !want_grab || self.pos.y >= truss.base.y + truss.height - 0.5 {
                return false;
            }
        } else {
            // While airborne, skip grabbing if actively pushing strongly away from the truss.
            if moving_in < -0.55 && self.ago(T::DownPress) > TRUSS_CATCH_WINDOW {
                return false;
            }
            // Don't grab while ascending sharply away unless facing/pressing toward it.
            if self.vel.y > 4.5 && moving_in <= 0.1 && !input.jump {
                return false;
            }
        }

        let fall = self.falling(tune);
        let jolt = self.softened(fall.max(0.0), tune);
        if !self.grounded && jolt > tune.safe_impact {
            let caught = self.ago(T::DownPress) <= TRUSS_CATCH_WINDOW;
            if caught {
                // Timed Shift fall-catch! Cancel lethal fall damage completely and grip the truss!
                self.let_loose();
                self.fall_over();
                self.attach_truss(truss);
                self.events.push(MoveEvent::TrussCatch);
                self.trick(Trick::TrussCatch);
                return true;
            }
            // Missed Shift fall-catch timing: take real fall damage (lethal if high enough)!
            let dmg = self.fall_damage(jolt, 0.0, tune);
            self.fall_over();
            self.flow.reset();
            self.events.push(MoveEvent::Denied(Denied::Catch));
            self.truss_cd = 0.45;
            self.take_blow(dmg);
            return true;
        }

        self.let_loose();
        self.fall_over();
        self.attach_truss(truss);
        self.trick(Trick::TrussClimb);
        true
    }

    fn attach_truss(&mut self, truss: Truss) {
        self.refill();
        self.reload();
        self.grounded = false;
        self.grounded_time = 0.0;
        self.vel = Vec3::ZERO;
        let side = Vec3::new(-truss.normal.z, 0.0, truss.normal.x);
        let lat = (self.pos - truss.base).dot(side).clamp(-truss.half_width * 0.65, truss.half_width * 0.65);
        let stand_off = self.cap.radius + 0.14;
        let clamped_y = self.pos.y.clamp(truss.base.y, (truss.base.y + truss.height - 0.15).max(truss.base.y));
        self.pos = Vec3::new(truss.base.x, clamped_y, truss.base.z) + truss.normal * stand_off + side * lat;
        self.wall = Some(Wall { normal: truss.normal, offset: truss.base.dot(truss.normal) });
        self.truss = Some(TrussHold { truss, step_acc: 0.0 });
        self.forget(T::JumpPress);
        self.forget(T::DownPress);
        self.enter(MoveState::Truss);
    }

    /// Climb up (`W`/`Space`), down (`S`/`Ctrl`), kick off (`Space` + dir), drop off (`Shift`),
    /// or top-out cleanly onto the roof crest.
    pub(super) fn step_truss(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut hold) = self.truss else {
            self.enter(MoveState::Air);
            return;
        };
        let truss = hold.truss;
        self.fall_peak = 0.0;

        // Fresh Jump press kicks cleanly off the truss along held direction + outward normal.
        if self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.10 {
            let mut dir = self.wish;
            if dir.dot(truss.normal) < -0.1 {
                dir -= truss.normal * dir.dot(truss.normal);
            }
            let kick_vel = truss.normal * 4.2 + dir.clamp_length_max(1.0) * 5.0 + Vec3::Y * 7.8;
            self.truss = None;
            self.wall = None;
            self.truss_cd = TRUSS_COOLDOWN;
            self.vel = kick_vel;
            self.leave_ground();
            self.events.push(MoveEvent::Jump);
            return;
        }

        // Fresh Shift drop-off after settling onto the truss.
        if self.ago(T::DownPress) < dt * 2.0 && self.state_t > 0.20 {
            self.truss = None;
            self.wall = None;
            self.truss_cd = TRUSS_COOLDOWN;
            self.vel = truss.normal * 1.4;
            self.leave_ground();
            return;
        }

        // Vertical ladder climb speed.
        let climb_up = input.wish.y > 0.15 || (input.jump && self.state_t > 0.14);
        let climb_down = input.wish.y < -0.15;
        let fast_slide = input.crouch;
        let vy = if fast_slide {
            -8.5
        } else if climb_up {
            5.8
        } else if climb_down {
            -5.5
        } else {
            0.0
        };

        // Keep horizontal position snugly centered against the truss face.
        let side = Vec3::new(-truss.normal.z, 0.0, truss.normal.x);
        let lat = ((self.pos - truss.base).dot(side) + input.wish.x * 1.4 * dt).clamp(-truss.half_width * 0.65, truss.half_width * 0.65);
        let stand_off = self.cap.radius + 0.14;
        let next_y = (self.pos.y + vy * dt).clamp(truss.base.y, truss.base.y + truss.height + 0.2);
        let desired = Vec3::new(truss.base.x, next_y, truss.base.z) + truss.normal * stand_off + side * lat;
        self.vel = Vec3::Y * vy;
        let delta = desired - self.pos;
        if delta.length_squared() > 1e-8 {
            if let Some(h) = world.cast_capsule(self.cap, self.pos, delta.normalize(), delta.length()) {
                // Allow vertical sliding even if brushing a wall.
                if h.normal.y.abs() > 0.7 && vy < 0.0 {
                    self.pos += delta.normalize() * h.dist + h.normal * GAP;
                    self.truss = None;
                    self.wall = None;
                    self.truss_cd = 0.25;
                    self.grounded = true;
                    self.ground_normal = h.normal;
                    self.vel = Vec3::ZERO;
                    self.enter(MoveState::Idle);
                    return;
                }
                self.pos.y = next_y;
            } else {
                self.pos = desired;
            }
        }

        // Rhythmic rung sound events while climbing.
        if vy.abs() > 0.5 {
            hold.step_acc += vy.abs() * dt;
            if hold.step_acc >= 0.85 {
                hold.step_acc -= 0.85;
                self.events.push(MoveEvent::Step);
            }
        }

        let top = truss.base.y + truss.height;
        // Clean top-out onto the roof crest when climbing up to the top of the truss.
        if vy > 0.0 && self.pos.y >= top - 0.65 {
            let candidates = [
                Vec3::new(truss.base.x, top + 0.06, truss.base.z) - truss.normal * 0.90 + side * lat,
                Vec3::new(truss.base.x, top + 0.06, truss.base.z) - truss.normal * 0.55 + side * lat,
                Vec3::new(truss.base.x, top + 0.06, truss.base.z) + truss.normal * stand_off + side * lat,
            ];
            let spot = candidates.into_iter().find(|p| !world.overlaps(STAND, *p)).unwrap_or(candidates[2]);
            self.pos = spot;
            self.vel = -truss.normal * 4.5;
            self.truss = None;
            self.wall = None;
            self.truss_cd = 0.45;
            self.grounded = true;
            self.ground_normal = Vec3::Y;
            self.refill();
            self.reload();
            self.enter(MoveState::Run);
            self.trick(Trick::Ledge);
            return;
        }

        // Exit cleanly onto the ground when climbing down to the bottom.
        if vy < 0.0 && (self.pos.y <= truss.base.y + 0.05 || self.probe_ground(world, 0.08).is_some()) {
            self.truss = None;
            self.wall = None;
            self.truss_cd = 0.30;
            self.grounded = true;
            self.ground_normal = Vec3::Y;
            self.vel = Vec3::ZERO;
            self.enter(MoveState::Idle);
            return;
        }

        self.truss = Some(hold);
    }
}
