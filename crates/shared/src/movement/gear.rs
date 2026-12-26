//! Equipment in motion: mag rail, winch grappler, clamp gauntlet, glider,
//! overdrive belt and shock boots.

use super::*;
use crate::loadout::{Active, BackGear, LeftGear, Outfit};

/// Holding on to a wall with a rail or clamp.
#[derive(Clone, Copy, Debug)]
pub(super) struct Grip {
    wall: Wall,
    /// Wallrun to fall back into on release: side, time used, pace.
    run: Option<(usize, f32, f32)>,
}

/// See [`PlayerSim::senses`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Senses {
    /// A fresh wall to run on, left and right.
    pub sides: [bool; 2],
    /// An edge that can be grabbed or vaulted.
    pub ledge: bool,
    /// Distance to something the winch can hold.
    pub target: Option<f32>,
    /// The rail or clamp would find a wall.
    pub grip: bool,
}

fn right_of(f: Vec3) -> Vec3 {
    Vec3::new(-f.z, 0.0, f.x)
}

impl PlayerSim {
    /// Loadout and live effects, for other players and the viewmodel.
    pub fn outfit(&self, level: u32) -> Outfit {
        Outfit {
            loadout: self.loadout,
            level: level.min(255) as u8,
            active: Active { gliding: self.state == MoveState::Glide, overdrive: self.overdrive > 0.0, zaps: self.zaps % 4 },
        }
    }

    /// 0 ready, 1 just used: for the gear indicators.
    pub fn left_cooldown(&self) -> f32 {
        (self.left_cd / 0.9).clamp(0.0, 1.0)
    }

    /// Charge left in the back gear, 0 to 1.
    pub fn back_charge(&self, tune: &Tuning) -> f32 {
        match self.loadout.back {
            BackGear::Glider => self.glide_fuel,
            BackGear::Overdrive if self.overdrive > 0.0 => self.overdrive / tune.overdrive_time,
            BackGear::Overdrive => 1.0 - self.back_cd / tune.overdrive_cd,
            _ => 1.0,
        }
    }

    pub(super) fn step_gear(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let left_press = input.left && !self.left_was;
        let back_press = input.back && !self.back_was;
        self.left_was = input.left;
        self.back_was = input.back;
        self.left_cd = (self.left_cd - dt).max(0.0);
        self.back_cd = (self.back_cd - dt).max(0.0);
        self.overdrive = (self.overdrive - dt).max(0.0);
        if self.grounded {
            self.glide_fuel = (self.glide_fuel + 0.3 * dt).min(1.0);
        }
        if left_press {
            self.mark(T::LeftPress);
            match self.loadout.left {
                LeftGear::None => {}
                LeftGear::MagRail => self.use_mag(input, world, tune),
                LeftGear::Grappler => self.fire_hook(world, tune),
                LeftGear::Clamp => self.use_clamp(world),
            }
        }
        // Gear then jump, in one motion: the dash version.
        if self.dash_ready && self.ago(T::JumpPress) < tune.buffer && self.ago(T::Mag) < tune.mag_link && matches!(self.state, MoveState::Air | MoveState::Coil) {
            self.mag_dash(tune);
        }
        match self.loadout.back {
            BackGear::Glider if back_press => self.toggle_glider(tune),
            BackGear::Overdrive if back_press => {
                if self.back_cd <= 0.0 {
                    self.overdrive = tune.overdrive_time;
                    self.back_cd = tune.overdrive_cd;
                    self.stamina = 1.0;
                    self.events.push(MoveEvent::Overdrive);
                } else {
                    self.events.push(MoveEvent::GearDenied);
                }
            }
            BackGear::ShockBoots => {
                let chord = input.charge && input.crouch && (self.ago(T::ChargePress) < dt * 1.5 || self.ago(T::CrouchPress) < dt * 1.5);
                if chord || back_press {
                    self.downshift_now(world, tune);
                }
            }
            _ => {}
        }
    }

    /// Nearest wall within arm's reach, and whether it is right (+1) or left (-1).
    fn grip_wall(&self, world: &impl CollisionWorld, reach: f32) -> Option<(Wall, f32)> {
        let f = look_flat(self.yaw);
        let r = right_of(f);
        let hit = [f, r, -r, (f + r).normalize(), (f - r).normalize(), (r - f).normalize(), (-r - f).normalize(), -f]
            .into_iter()
            .filter_map(|d| self.wall_ahead(world, d, reach))
            .min_by(|a, b| a.dist.total_cmp(&b.dist))?;
        let wall = Wall::new(&hit);
        Some((wall, r.dot(-wall.normal)))
    }

    // --- mag rail ----------------------------------------------------------------

    fn use_mag(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning) {
        if self.left_cd > 0.0 || self.path.is_some() || self.state == MoveState::Dead || self.grounded {
            return;
        }
        let Some((wall, side)) = self.grip_wall(world, 1.25) else {
            self.events.push(MoveEvent::GearDenied);
            return;
        };
        self.mark(T::MagTry);
        // On a left-hand wall the rail can simply hold.
        if self.state == MoveState::WallrunL || (input.crouch && side < -0.35) {
            let run = (self.state == MoveState::WallrunL).then_some((0, self.state_t, self.speed()));
            self.start_grip(wall, run);
            self.trick(Trick::RailHang);
            return;
        }
        // Too much fall for the coils, unless charged on time.
        let fall = -self.vel.y;
        if fall > tune.lethal_impact && self.ago(T::ChargePress) > 0.30 {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        let facing = look_flat(self.yaw);
        let n = wall.normal;
        let away = facing.dot(n);
        let out = if away > 0.12 {
            facing + n * 0.3
        } else if away > -0.75 {
            // Looking along the wall: angle off it.
            (facing - n * away).normalize_or(n) + n * 0.75
        } else {
            n
        }
        .normalize();
        let speed = self.speed();
        let (mut flat_speed, mut vy) = ((speed * 0.6 + 4.6).max(8.8), tune.mag_vy);
        let trick = if self.ago(T::Wcb) < 0.8 {
            vy += 4.0;
            Trick::MagBoost
        } else if self.ago(T::Slj) < 0.8 {
            flat_speed += 5.0;
            vy += 0.8;
            Trick::MagJump
        } else {
            Trick::MagBounce
        };
        self.mag_from = (speed, wall, side);
        self.vel = out * flat_speed + Vec3::Y * vy;
        self.off_wall();
        self.left_cd = tune.mag_cd;
        self.dash_ready = true;
        self.mark(T::Mag);
        self.zaps = self.zaps.wrapping_add(1);
        self.events.push(MoveEvent::Spark(self.pos + Vec3::Y - n * self.cap.radius));
        self.trick(trick);
    }

    /// What is in reach right now, for the crosshair.
    pub fn senses(&self, world: &impl CollisionWorld, tune: &Tuning) -> Senses {
        let f = look_flat(self.yaw);
        let r = right_of(f);
        let mut s = Senses::default();
        if !self.grounded {
            for (i, d) in [-r, r].into_iter().enumerate() {
                s.sides[i] = self.wall_ahead(world, d, 0.9).is_some_and(|h| !self.spent_side[i].is_some_and(|w| w.same_as(&Wall::new(&h))));
            }
        }
        s.ledge = self.probe_ledge(world, f, 1.1, 2.3).is_some_and(|l| l.top - self.pos.y > 0.4);
        match self.loadout.left {
            LeftGear::Grappler => {
                let eye = self.anchor() + Vec3::Y * self.eye_height();
                s.target = world.cast_ray(eye, look_dir(self.yaw, self.pitch), tune.hook_range).map(|h| h.dist).filter(|d| *d > 3.0);
            }
            LeftGear::MagRail => s.grip = !self.grounded && self.left_cd <= 0.0 && self.grip_wall(world, 1.25).is_some(),
            LeftGear::Clamp => s.grip = !self.grounded && self.grip_wall(world, 0.95).is_some(),
            LeftGear::None => {}
        }
        s
    }

    fn off_wall(&mut self) {
        self.wall = None;
        self.grip = None;
        self.spent_climb = None;
        self.forget(T::Climb);
        self.forget(T::Wallrun);
        self.mark(T::Kick);
        let jump = self.ago(T::JumpPress);
        self.leave_ground();
        // A jump pressed together with the gear is the dash, keep it.
        self.clock[T::JumpPress as usize] = jump;
    }

    fn mag_dash(&mut self, tune: &Tuning) {
        let (before, wall, side) = self.mag_from;
        let facing = look_flat(self.yaw);
        let away = facing.dot(wall.normal);
        let dir = (facing + wall.normal * (0.22 - away).max(0.0)).normalize_or(wall.normal);
        let speed = before.max(8.5);
        self.vel = dir * (speed + soft_gain(speed, tune.mag_dash)) + Vec3::Y * 3.4;
        // The burst uses up the wallrun on that side.
        if side.abs() > 0.3 {
            self.begin_run((side > 0.0) as usize, wall);
        }
        self.dash_ready = false;
        self.forget(T::JumpPress);
        self.mark(T::MagDash);
        self.zaps = self.zaps.wrapping_add(1);
        self.left_cd = tune.mag_cd;
        self.events.push(MoveEvent::Spark(self.pos + Vec3::Y - wall.normal * self.cap.radius));
        self.trick(Trick::MagDash);
    }

    // --- holding on -----------------------------------------------------------------

    fn use_clamp(&mut self, world: &impl CollisionWorld) {
        if self.grounded || self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        match self.grip_wall(world, 0.95) {
            Some((wall, _)) => {
                self.start_grip(wall, None);
                self.trick(Trick::Clamp);
                self.events.push(MoveEvent::Spark(self.pos + Vec3::Y * 1.3 - wall.normal * self.cap.radius));
            }
            None => self.events.push(MoveEvent::GearDenied),
        }
    }

    fn start_grip(&mut self, wall: Wall, run: Option<(usize, f32, f32)>) {
        self.grip = Some(Grip { wall, run });
        self.wall = Some(wall);
        self.fall_peak = 0.0;
        self.hook = None;
        self.enter(MoveState::MagHang);
    }

    pub(super) fn step_grip(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(grip) = self.grip else {
            self.enter(MoveState::Air);
            return;
        };
        let rail = self.loadout.left == LeftGear::MagRail;
        let wall = grip.wall;
        self.fall_peak = 0.0;
        if self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.04 {
            if rail {
                let side = right_of(look_flat(self.yaw)).dot(-wall.normal);
                self.mag_from = (grip.run.map_or(9.0, |r| r.2).max(9.0), wall, side);
                self.off_wall();
                self.mag_dash(tune);
                return;
            }
            // From a clamp the usual choices are open: climb on, or boost away.
            self.grip = None;
            self.spent_climb = None;
            self.last_climb = Some(wall);
            self.mark(T::Climb);
            if look_flat(self.yaw).dot(wall.normal) < -0.7 {
                self.wall = Some(wall);
                self.spent_climb = Some(wall);
                self.vel = Vec3::Y * tune.climb_vy;
                self.leave_ground();
                self.enter(MoveState::WallClimb);
                self.trick(Trick::WallClimb);
            } else {
                self.wall_exit_jump(tune);
            }
            return;
        }
        if !input.left {
            self.grip = None;
            if let Some((side, used, pace)) = grip.run
                && input.wish.y > 0.0
            {
                // Pick the wallrun up where it was left.
                let f = look_flat(self.yaw);
                let along = (f - wall.normal * f.dot(wall.normal)).normalize_or(f);
                self.vel = along * pace.max(tune.wallrun_min) + Vec3::Y * 2.2;
                self.run_side = side;
                self.spent_side[side] = Some(wall);
                self.enter(if side == 1 { MoveState::WallrunR } else { MoveState::WallrunL });
                self.state_t = used;
            } else {
                self.wall = None;
                self.enter(MoveState::Air);
            }
            return;
        }
        let down = match (rail, input.crouch) {
            (true, false) => 0.0,
            (true, true) => 8.0,
            (false, false) => 1.4,
            (false, true) => 5.0,
        };
        let k = 1.0 - (-16.0 * dt).exp();
        self.vel = self.vel.lerp(Vec3::NEG_Y * down, k) - wall.normal * 1.2;
        self.slide_move(world, dt);
        self.vel -= wall.normal * self.vel.dot(wall.normal);
        let hold = self.state_t;
        self.enter(if down > 0.0 { MoveState::WallSlide } else { MoveState::MagHang });
        self.state_t = hold;
        if let Some((d, n)) = self.probe_ground(world, 0.04) {
            self.pos.y -= d - GAP;
            self.grounded = true;
            self.ground_normal = n;
            self.vel = Vec3::ZERO;
            self.grip = None;
            self.wall = None;
            self.enter(MoveState::Run);
        } else if world.cast_ray(self.pos + Vec3::Y * 1.0, -wall.normal, self.cap.radius + 0.8).is_none() {
            self.grip = None;
            self.wall = None;
            self.enter(MoveState::Air);
        }
    }

    // --- winch grappler -----------------------------------------------------------

    fn fire_hook(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.left_cd > 0.0 || self.hook.is_some() || self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let dir = look_dir(self.yaw, self.pitch);
        match world.cast_ray(eye, dir, tune.hook_range) {
            Some(h) if h.dist > 3.0 => {
                self.hook = Some(Hook { anchor: h.point, len: h.dist });
                self.zip = None;
                self.wall = None;
                self.spent_climb = None;
                self.spent_side = [None; 2];
                self.grounded = false;
                self.pos.y += 0.03;
                self.vel.y = self.vel.y.max(3.0);
                // Extends a climb: a third boost's worth of strength.
                self.stamina = (self.stamina + 0.3).min(1.0);
                self.mag_from.0 = self.speed();
                self.mark(T::Hook);
                self.enter(MoveState::Swing);
                self.events.push(MoveEvent::HookFired(h.point));
                self.trick(Trick::Grapple);
            }
            _ => {
                self.left_cd = 0.3;
                self.events.push(MoveEvent::HookMissed);
            }
        }
    }

    pub(super) fn step_swing(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut hook) = self.hook else {
            self.enter(MoveState::Air);
            return;
        };
        self.fall_peak = 0.0;
        self.mark(T::Hook);
        let body = self.pos + Vec3::Y * 1.2;
        let to = hook.anchor - body;
        let dist = to.length().max(0.01);
        let radial = to / dist;
        let jump = self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.03;
        if jump && self.state_t < 0.38 {
            // Right at the pull: all of it goes forward.
            let ahead = flat(radial).normalize_or(look_flat(self.yaw));
            let speed = self.speed().max(self.mag_from.0).max(8.0);
            self.vel = ahead * (speed + soft_gain(speed, tune.hook_dash)) + Vec3::Y * (radial.y * 7.0).clamp(2.6, 6.5);
            self.unhook(Trick::GrappleDash);
            return;
        }
        if jump && radial.y > 0.55 {
            // Late, with the anchor overhead: straight up.
            self.vel = flat(self.vel) * 0.7 + Vec3::Y * (self.vel.y.max(0.0) * 0.4 + tune.hook_high);
            self.unhook(Trick::GrappleHigh);
            return;
        }
        self.vel.y -= tune.gravity_up * 0.55 * dt;
        self.vel += wish * 9.0 * dt;
        // The winch pulls toward the anchor up to its line speed.
        let toward = self.vel.dot(radial);
        self.vel += radial * (tune.hook_speed - toward).clamp(0.0, tune.hook_pull * dt);
        hook.len = hook.len.min(dist);
        if dist > hook.len + 0.05 {
            let out = -self.vel.dot(radial);
            if out > 0.0 {
                self.vel += radial * out;
            }
        }
        self.slide_move(world, dt);
        self.hook = Some(hook);
        if (!input.left && self.state_t > 0.12) || jump || dist < 2.6 {
            self.hook = None;
            self.left_cd = 0.7;
            self.vel = self.vel * 1.02 + Vec3::Y * 2.5;
            self.events.push(MoveEvent::HookReleased);
            self.leave_ground();
        }
    }

    fn unhook(&mut self, t: Trick) {
        self.hook = None;
        self.left_cd = 0.7;
        self.events.push(MoveEvent::HookReleased);
        self.trick(t);
        self.mark(T::Kick);
        self.leave_ground();
    }

    // --- back and legs ---------------------------------------------------------------

    fn toggle_glider(&mut self, tune: &Tuning) {
        if self.state == MoveState::Glide {
            self.enter(MoveState::Air);
            return;
        }
        if self.grounded || !matches!(self.state, MoveState::Air | MoveState::Coil) || self.glide_fuel < 0.08 {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        let fall = -self.vel.y;
        if fall > tune.lethal_impact {
            // The canopy only takes this after the rail has caught some of it.
            if self.ago(T::MagTry) > 1.2 {
                self.events.push(MoveEvent::GearDenied);
                return;
            }
            self.vel.y = -2.0;
            self.flow.reset();
            self.trick(Trick::FallCancel);
        } else {
            self.trick(Trick::Glide);
        }
        self.fall_peak = 0.0;
        self.enter(MoveState::Glide);
    }

    pub(super) fn step_glide(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, features: &Features, tune: &Tuning, dt: f32) {
        self.glide_fuel -= dt / tune.glide_time;
        self.fall_peak = 0.0;
        if self.cap == COILED {
            self.uncoil(world);
        }
        if self.try_zip(features) {
            return;
        }
        // Wings fold for a jump: straight into climbing or running a wall.
        if self.glide_fuel <= 0.0 || self.ago(T::JumpPress) < tune.buffer {
            self.glide_fuel = self.glide_fuel.max(0.0);
            self.enter(MoveState::Air);
            return;
        }
        let facing = look_flat(self.yaw);
        let mut speed = self.speed();
        let heading = if speed > 1.0 { flat(self.vel) / speed } else { facing };
        let steer = if wish.length() > 0.1 { (facing + wish * 0.4).normalize_or(facing) } else { facing };
        let heading = rotate_toward(heading, steer, 1.7 * dt);
        // Nose down trades height for speed, nose up the reverse.
        let nose = input.pitch.sin();
        speed += (-nose * 13.0 - 0.9 - (speed - 18.0).max(0.0) * 0.25) * dt;
        speed = speed.max(8.0);
        let sink = -tune.glide_sink + if nose < 0.0 { nose * 16.0 } else { nose * (speed - 9.0).max(0.0) * 0.55 };
        self.vel.y += (sink - self.vel.y).clamp(-20.0 * dt, 44.0 * dt);
        self.vel = heading * speed + Vec3::Y * self.vel.y;
        let hit = self.slide_move(world, dt);
        if self.vel.y <= 0.5
            && let Some((d, n)) = self.probe_ground(world, 0.04)
        {
            self.pos.y -= d - GAP;
            self.land(n, features, input, tune, world);
        } else if hit.is_some() && self.speed() < speed * 0.5 {
            self.enter(MoveState::Air);
        }
    }

    /// Slam down without giving up a metre per second of forward speed.
    fn downshift_now(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.grounded || self.slam || !matches!(self.state, MoveState::Air | MoveState::Coil) || self.ago(T::Jump) < 0.08 {
            return;
        }
        if self.cap == COILED {
            self.uncoil(world);
        }
        self.vel.y = (self.vel.y - 12.0).min(-tune.downshift);
        self.slam = true;
        self.trick(Trick::Downshift);
    }
}
