//! Newer equipment: pulse gauntlet, wingsuit, resetter, spring pack, thrusters
//! and phase boots.

use super::*;
use crate::protocol::MAX_SPRINGS;

/// Uses of the gear in each slot, so that others can see each one happen.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Counts {
    pub left: u8,
    pub back: u8,
    pub leg: u8,
    pub hip: u8,
    pub right: u8,
}

/// The faster the suit flies, the sooner it is spent, and soonest of all going down: this
/// many times the usual.
fn wing_thirst(vel: Vec3) -> f32 {
    1.0 + (vel.length() - 24.0).max(0.0) / 13.0 + (-vel.y - 9.0).max(0.0) / 16.0
}

/// Radius of a deployed spring pad.
pub const SPRING_RADIUS: f32 = 0.95;
/// How far away one can be dropped.
const SPRING_THROW: f32 = 14.0;

impl PlayerSim {
    /// Air punches ready, and how far along the next one is, 0 to 1.
    pub fn pulse_charges(&self, tune: &Tuning) -> (u8, f32) {
        (self.pulse_ready, (self.pulse_t / tune.pulse_cd).clamp(0.0, 1.0))
    }

    /// Which way a punch would throw the body now, while there is one ready.
    pub fn pulse_aim(&self) -> Option<Vec3> {
        (self.loadout.left == LeftGear::Pulse && self.pulse_ready > 0).then(|| self.punch_dir())
    }

    fn punch_dir(&self) -> Vec3 {
        let dir = look_dir(self.yaw, self.pitch);
        // From the ground it cannot go down.
        if self.grounded { Vec3::new(dir.x, dir.y.max(0.10), dir.z).normalize() } else { dir }
    }

    /// Whether the resetter can still be used this airtime.
    pub fn reset_ready(&self) -> bool {
        !self.reset_used
    }

    /// Where the phase boots would go if the key were let go now.
    pub fn blink_target(&self) -> Option<Vec3> {
        self.blink_aim
    }

    /// 0 ready, 1 just used.
    pub fn leg_cooldown(&self) -> f32 {
        (self.leg_cd / self.leg_cd_from).clamp(0.0, 1.0)
    }

    /// Under the canopy or in the suit.
    pub fn flying(&self) -> bool {
        matches!(self.state, MoveState::Glide | MoveState::Wingsuit)
    }

    /// What is left of a glide or flight: the share of a full one, and the seconds that
    /// makes at the speed there is. Nothing without wings on.
    pub fn flight_left(&self, tune: &Tuning) -> Option<(f32, f32)> {
        let full = match self.loadout.back {
            BackGear::Glider => tune.glide_time,
            BackGear::Wingsuit => tune.wing_time / if self.state == MoveState::Wingsuit { wing_thirst(self.vel) } else { 1.0 },
            _ => return None,
        };
        let left = self.glide_fuel.clamp(0.0, 1.0);
        Some((left, left * full))
    }

    /// Whether the thrusters still have their jump.
    pub fn jet_ready(&self) -> bool {
        !self.jet_used
    }

    /// Pulse Thrusters Momentum Capacitor readout: `(stored_speed_ms, fill_0_to_1, uncapped_overdrive)`.
    /// Tracks recent peak TOTAL 3D speed (`vel.length()`), capturing BOTH horizontal AND vertical velocity!
    pub fn thrust_capacitor(&self, tune: &Tuning) -> (f32, f32, bool) {
        let cap = tune.speed_limit.min(tune.speed_cap);
        let stored = self.thrust_cap.max(self.air_best);
        let fill = (stored / cap.max(1.0)).clamp(0.0, 1.0);
        let overdrive = self.uncapped && stored > cap;
        (stored, fill, overdrive)
    }

    pub(super) fn step_kit(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        self.leg_cd = (self.leg_cd - dt).max(0.0);
        // Going down on purpose lets go of the speed there was.
        let down_drop = input.down && self.ago(T::DownPress) < dt * 1.5;
        let dropped = self.grounded || down_drop;
        self.air_best = if dropped { self.speed() } else { self.air_best.max(self.speed()) };
        if self.loadout.leg == LegGear::Thrusters {
            let total = self.vel.length();
            if down_drop {
                self.thrust_cap = self.speed();
                self.thrust_hold_t = 0.0;
            } else if !self.grounded {
                self.thrust_cap = self.thrust_cap.max(total);
                self.thrust_hold_t = 0.35;
            } else if self.thrust_hold_t > 0.0 {
                self.thrust_hold_t = (self.thrust_hold_t - dt).max(0.0);
            } else {
                // Gentle decay on ground (~1.5 s) back toward current speed.
                self.thrust_cap += (total - self.thrust_cap) * (dt * 2.2).min(1.0);
            }
        } else {
            self.thrust_cap = 0.0;
            self.thrust_hold_t = 0.0;
        }
        self.step_pulse(tune, dt);
        let leg_press = input.leg && !self.leg_was;
        let leg_release = !input.leg && self.leg_was;
        self.leg_was = input.leg;
        match self.loadout.leg {
            // The boots have a key of their own for it, whatever the rules.
            LegGear::Impact if leg_press && (self.state.is_air() || self.flying()) && self.ago(T::Jump) > 0.05 => {
                self.try_dive(world, tune, self.ago(T::Zip) < 0.6);
            }
            LegGear::Thrusters if self.thrusters_key => {
                if leg_press {
                    self.jet_jump(world, tune);
                }
            }
            LegGear::Thrusters if input.crouch && self.ago(T::JumpPress) < dt * 1.5 => self.jet_jump(world, tune),
            LegGear::Phase => {
                let able = self.leg_cd <= 0.0 && self.path.is_none() && self.state != MoveState::Dead;
                if leg_press && !able {
                    self.events.push(MoveEvent::GearDenied);
                }
                let aim = (able && (input.leg || leg_release)).then(|| self.aim_blink(world, tune)).flatten();
                self.blink_aim = aim.filter(|_| input.leg);
                if leg_release && let Some(to) = aim {
                    self.blink(to, tune);
                }
            }
            LegGear::Scope if leg_press => {
                self.scoped = !self.scoped;
                self.events.push(MoveEvent::Scope(self.scoped));
            }
            LegGear::Radio if leg_press => {
                self.radio = (self.radio + 1) % (STATIONS + 1);
                self.events.push(MoveEvent::Radio(self.radio));
            }
            _ => {}
        }
        if self.loadout.leg != LegGear::Phase {
            self.blink_aim = None;
        }
    }

    // --- pulse gauntlet --------------------------------------------------------------

    /// Charges come back one at a time, and only one of them before landing.
    fn step_pulse(&mut self, tune: &Tuning, dt: f32) {
        if self.grounded {
            self.pulse_air = 0;
        }
        if self.pulse_ready >= tune.pulse_charges {
            self.pulse_t = 0.0;
            return;
        }
        // In midair one comes back, and only once both are gone.
        if !self.grounded && (self.pulse_air >= 1 || self.pulse_ready > 0) {
            return;
        }
        self.pulse_t += dt;
        if self.pulse_t >= tune.pulse_cd {
            self.pulse_t = 0.0;
            self.pulse_ready += 1;
            self.pulse_air += !self.grounded as u8;
        }
    }

    /// A punch into the air: the same push every time, exactly where the view points.
    pub(super) fn pulse(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.pulse_ready == 0 || self.path.is_some() || self.state == MoveState::Dead {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        self.pulse_ready -= 1;
        self.counts.left = self.counts.left.wrapping_add(1);
        let dir = self.punch_dir();
        // Whatever went the other way is stopped first, then the push is added.
        let along = self.vel.dot(dir);
        self.vel += dir * ((along + tune.pulse_push).min(self.top_speed(tune).max(along)).max(tune.pulse_push) - along);
        self.fall_peak = 0.0;
        self.let_loose();
        self.legs_down(world);
        self.leave_ground();
        self.mark(T::Kick);
        self.mark(T::Pulse);
        self.events.push(MoveEvent::Pulse(dir));
        self.trick(Trick::Pulse);
    }

    // --- wingsuit --------------------------------------------------------------------

    pub(super) fn toggle_wingsuit(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.state == MoveState::Wingsuit {
            self.wait_back(tune.wing_redeploy_cd);
            self.enter(MoveState::Air);
            return;
        }
        if self.grounded || !self.state.is_air() || self.path.is_some() || self.back_cd > 0.0 {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        if self.cap == COILED {
            self.uncoil(world);
        }
        self.shed_dive(tune);
        // Deploying while falling fast burns an opening burst of flight stamina scaled
        // with downward speed, plus a minimum deploy cost on every opening.
        let fall = (-self.vel.y).max(0.0);
        let fast_cost = if fall > tune.wing_fast_fall {
            ((fall - tune.wing_fast_fall) / (tune.terminal - tune.wing_fast_fall).max(1.0))
                .clamp(0.0, 1.5)
                .powf(1.25)
                * 0.36
        } else {
            0.0
        };
        let open_cost = tune.wing_open_cost + fast_cost;
        if self.glide_fuel < tune.wing_open_cost + 0.02 || self.glide_fuel < open_cost * 0.45 {
            self.glide_fuel = (self.glide_fuel - tune.wing_open_cost * 0.5).max(0.0);
            self.wait_back(tune.wing_redeploy_cd * 0.5);
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        self.glide_fuel = (self.glide_fuel - open_cost).max(0.0);
        // Straight out of a dash the suit catches it and throws it on.
        let dashed = self.ago(T::Kick) < 1.0 && self.speed() > 17.0;
        if dashed {
            let v = self.vel.length();
            self.vel = self.vel.normalize_or_zero() * (v + 6.0).min(self.top_speed(tune));
        }
        self.trick(if dashed { Trick::WingDash } else { Trick::Wingsuit });
        self.fall_over();
        // Keep the live downward speed as the current fall peak: opening right above
        // concrete never erases downward velocity.
        self.fall_peak = (-self.vel.y).max(0.0);
        self.enter(MoveState::Wingsuit);
    }

    /// Flying: the nose sets the course, height is speed and speed is height.
    pub(super) fn step_wingsuit(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, features: &Features, tune: &Tuning, dt: f32) {
        let mut speed = self.vel.length();
        // It costs all the time, and most in a dive.
        self.glide_fuel -= dt / tune.wing_time * wing_thirst(self.vel);
        // However it goes down, this is how hard the ground would be right now.
        self.fall_peak = (-self.vel.y).max(0.0);
        if self.dive_pressed() && self.try_dive(world, tune, false) {
            return;
        }
        // Skimming an obstacle with the hands gives the suit its lift back.
        if self.try_vault(flat(self.vel).normalize_or(wish), world, tune) {
            self.glide_refill = 1.0;
            self.trick(Trick::WingVault);
            return;
        }
        if self.glide_fuel <= 0.0 || self.ago(T::JumpPress) < tune.buffer {
            self.glide_fuel = self.glide_fuel.max(0.0);
            self.wait_back(tune.wing_redeploy_cd);
            self.enter(MoveState::Air);
            return;
        }
        if self.try_zip(world, features, tune, ZIP_REACH) {
            return;
        }
        // Turn toward the view, tighter when slow. Wing fabric takes ~0.28 s to inflate
        // and build full flare authority, so popping right above concrete in a steep
        // dive cannot zero out downward speed in a frame.
        let heading = self.vel.normalize_or(look_flat(self.yaw));
        let want = (look_dir(self.yaw, self.pitch) + self.strafe * 0.35).normalize();
        let angle = heading.angle_between(want);
        let air = (speed / tune.wing_stall).min(1.0).powi(2);
        let inflate = (self.state_t / 0.28).clamp(0.0, 1.0);
        let pull_up = want.y > heading.y && heading.y < -0.35;
        let auth = if pull_up { 0.14 + 0.86 * inflate * inflate } else { 0.45 + 0.55 * inflate };
        let load = (22.0 / speed.max(12.0)).clamp(0.48, 1.3);
        let turn = (tune.wing_turn * dt * air * load * auth).min(angle);
        let mut dir = if angle > 1e-4 { heading.slerp(want, turn / angle).normalize_or(heading) } else { heading };
        // Too slow to fly: the nose drops, whatever the pilot would like.
        if speed < tune.wing_stall {
            dir = (dir - Vec3::Y * (tune.wing_stall - speed) * 1.3 * dt).normalize_or(Vec3::NEG_Y);
        }
        // Charge fires the suit's jets: a shove the way it flies. It stays primed for a
        // downshift, as under the glider.
        if self.ago(T::Primed) == 0.0 {
            speed = self.kicked(tune, speed.max(tune.wing_stall), tune.wing_burst);
            self.mark(T::GlideKick);
            self.trick(Trick::WingBoost);
        }
        let drag = if self.ago(T::GlideKick) < tune.wing_hold { 0.0 } else { tune.wing_drag * speed * speed };
        let v = speed + (-dir.y * tune.gravity_down - drag) * dt;
        self.vel = dir * v.clamp(0.5, self.top_speed(tune).max(tune.speed_limit + 10.0));
        let before = self.vel;
        let hit = self.slide_move(world, dt);
        if self.vel.y <= 0.5
            && let Some((d, n)) = self.probe_ground(world, 0.05)
        {
            // A landing like any other: what counts is how fast it came down. Flared, the
            // feet just run on; flown into the ground, it is a fall from as high up as that
            // speed takes.
            self.pos.y -= d - GAP;
            self.vel = flat(before);
            self.fall_peak = (-before.y).max(0.0);
            self.land(n, features, input, tune, world);
            if self.speed() > 9.0 && self.state == MoveState::Run {
                self.start_roll(flat(self.vel), world);
            }
        } else if hit.is_some() && self.vel.length() < v * 0.5 {
            self.wait_back(tune.wing_redeploy_cd);
            self.enter(MoveState::Air);
        }
    }

    // --- resetter --------------------------------------------------------------------

    pub(super) fn reset_charges(&mut self, tune: &Tuning) {
        if self.reset_used || self.grounded {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        self.left_wallrun_used = false;
        self.right_wallrun_used = false;
        self.spare_runs = [self.perks.runs - 1; 2];
        self.wcb_charges = self.perks.boosts;
        self.climb_ready = true;
        self.coil_spent = false;
        self.reload();
        (self.pulse_ready, self.pulse_air, self.jet_used) = (tune.pulse_charges, 0, false);
        self.reset_used = true;
        self.counts.back = self.counts.back.wrapping_add(1);
        self.events.push(MoveEvent::Reset);
        self.trick(Trick::Reset);
    }

    // --- spring pack -----------------------------------------------------------------

    /// Drop a pad on the floor being looked at, or underfoot. With all of them out
    /// the oldest one moves.
    pub(super) fn drop_spring(&mut self, world: &impl CollisionWorld) {
        if self.back_cd > 0.0 {
            return;
        }
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let floor = |h: Option<Hit>| h.filter(|h| h.normal.y > 0.9 && h.dist > 0.0).map(|h| h.point);
        let spot = floor(world.cast_ray(eye, look_dir(self.yaw, self.pitch), SPRING_THROW)).or_else(|| floor(world.cast_ray(self.pos + Vec3::Y * 0.3, Vec3::NEG_Y, 6.0)));
        let Some(at) = spot else {
            self.events.push(MoveEvent::GearDenied);
            return;
        };
        if self.springs.len() >= MAX_SPRINGS {
            self.springs.remove(0);
        }
        self.springs.push(at);
        self.wait_back(0.25);
        self.events.push(MoveEvent::SpringSet(at));
    }

    /// Feet on somebody's pad: up, from any height, with nothing hurt.
    pub(super) fn check_springs(&mut self, tune: &Tuning) {
        if self.ago(T::Pad) < 0.3 || self.vel.y > 1.0 || matches!(self.state, MoveState::Dead | MoveState::Zipline) {
            return;
        }
        // At speed the feet pass a pad between two ticks.
        let reach = 0.35 + (-self.vel.y).max(0.0) / 120.0;
        let on = |s: &&Vec3| flat(**s - self.pos).length() < SPRING_RADIUS + 0.25 && (-0.35..reach).contains(&(self.pos.y - s.y));
        let Some(at) = self.springs.iter().chain(&self.other_springs).find(on).copied() else { return };
        self.pos.y = self.pos.y.max(at.y + 0.03);
        let dash = self.primed();
        if dash {
            self.spend_charge(tune);
            let v = self.speed();
            self.vel = look_flat(self.yaw) * self.kicked(tune, v, tune.dash_charged + 2.0) + Vec3::Y * tune.spring_pad * 0.6;
        } else {
            self.vel.y = tune.spring_pad;
        }
        self.path = None;
        self.pending = None;
        self.dive = None;
        self.refill();
        self.reload();
        self.leave_ground();
        self.mark(T::Pad);
        self.trick(if dash { Trick::SpringboardDash } else { Trick::SpringPad });
    }

    // --- thrusters -------------------------------------------------------------------

    /// Pulse Thrusters (`Thrust Capacitor`): converts stored peak H+V velocity into a huge
    /// horizontal forward burst + upward lift while **preserving accumulated fall damage risk**!
    /// Runners must still execute a timed Landing Roll, hit a Safety Mat, or use a proper
    /// fall-cancel move to survive a high drop.
    fn jet_jump(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.jet_used || self.grounded || self.path.is_some() || !(self.state.is_air() || self.flying()) || self.ago(T::Jump) < 0.08 {
            return;
        }
        if self.cap == COILED {
            self.uncoil(world);
        }
        self.shed_dive(tune);
        let prior_fall = self.fall_peak.max(self.honest_fall(-self.vel.y, tune)).max(0.0);
        let dir = self.wish.try_normalize().or(flat(self.vel).try_normalize()).unwrap_or(look_flat(self.yaw));
        let raw_stored = self.thrust_cap.max(self.vel.length()).max(self.air_best);
        let speed = if self.uncapped {
            raw_stored
        } else {
            raw_stored.min(tune.speed_cap.min(tune.speed_limit))
        };
        // Standard mode preserves burst lift (`jet_vy`); Uncapper adds lift scaling!
        let extra_vy = if self.uncapped {
            ((speed - 15.0).max(0.0) * 0.14).min(24.0)
        } else {
            0.0
        };
        self.vel = dir * speed + Vec3::Y * (tune.jet_vy + extra_vy);
        self.thrust_cap = 0.0;
        self.jet_used = true;
        // Preserve fall distance / landing risk — Thrust Jump does NOT grant fall immunity!
        self.save_open = None;
        self.dive = None;
        self.pending = None;
        self.let_loose();
        self.fall_peak = prior_fall;
        self.thrust_fall_debt = prior_fall > tune.safe_impact;
        // The same press is not a dive as well.
        self.crouch_spent = true;
        (self.diving, self.dived_from) = (false, None);
        self.forget(T::JumpPress);
        self.forget(T::CrouchPress);
        self.mark(T::Kick);
        self.enter(MoveState::Air);
        self.counts.leg = self.counts.leg.wrapping_add(1);
        self.events.push(MoveEvent::Jets);
        self.trick(Trick::JetJump);
    }

    // --- phase boots -----------------------------------------------------------------

    /// The furthest place along the view where a body fits, standing if it is a floor.
    fn aim_blink(&self, world: &impl CollisionWorld, tune: &Tuning) -> Option<Vec3> {
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let dir = look_dir(self.yaw, self.pitch);
        // Not on the spot, unless the ground is about to come: then anywhere will do.
        let least = if !self.grounded && self.vel.y < -tune.hard_fall { 0.02 } else { 1.5 };
        let fits = |p: Vec3| !world.overlaps(STAND, p) && p.distance(self.pos) > least;
        let direct = match world.cast_ray(eye, dir, tune.blink_range) {
            Some(h) if h.dist > 0.0 && h.normal.y > WALKABLE => h.point + Vec3::Y * 0.06,
            Some(h) => h.point + h.normal * (STAND.radius + 0.08) - Vec3::Y * EYE_STAND,
            None => eye + dir * tune.blink_range - Vec3::Y * EYE_STAND,
        };
        if fits(direct) {
            return Some(direct);
        }
        // Tight spots: as far as the whole body can go in a straight line.
        let from = self.pos + Vec3::Y * 0.05;
        let far = world.cast_capsule(STAND, from, dir, tune.blink_range).map_or(tune.blink_range, |h| (h.dist - 0.1).max(0.0));
        Some(from + dir * far).filter(|p| fits(*p))
    }

    fn blink(&mut self, to: Vec3, tune: &Tuning) {
        let from = self.anchor();
        self.pos = to;
        self.cap = STAND;
        // Whoever arrives is not falling, and never was.
        self.vel.y = self.vel.y.max(0.0);
        self.fall_over();
        (self.diving, self.dived_from) = (false, None);
        self.let_loose();
        self.leave_ground();
        self.enter(MoveState::Air);
        (self.leg_cd, self.leg_cd_from) = (tune.blink_cd, tune.blink_cd);
        self.counts.leg = self.counts.leg.wrapping_add(1);
        self.events.push(MoveEvent::Blink { from, to });
        self.trick(Trick::Blink);
    }

    /// Keep only what belongs to the gear being worn.
    pub(super) fn stow_kit(&mut self) {
        if self.is_reborn() {
            let rl = self.reborn_loadout;
            let held = match self.state {
                MoveState::Glide => rl.cable == crate::loadout::RebornCable::CableGlider,
                MoveState::Tether => rl.primary == crate::loadout::RebornPrimary::SwingGrappler,
                _ => true,
            };
            if !held {
                (self.hook, self.rope, self.grip) = (None, None, None);
                self.enter(if self.grounded { MoveState::Run } else { MoveState::Air });
            }
            self.springs.clear();
            self.lines.clear();
            self.line_start = None;
            self.auto_phase = false;
            (self.deck, self.deck_armed) = (None, false);
            self.uncapped = false;
            self.scoped &= rl.binoculars;
            self.radio = 0;
            (self.can, self.hip_hold) = (None, None);
            return;
        }
        let l = self.loadout;
        // Whatever was holding the body up goes with the gear it belonged to.
        let held = match self.state {
            MoveState::Glide => l.back == BackGear::Glider,
            MoveState::Wingsuit => l.back == BackGear::Wingsuit,
            MoveState::Swing => l.left == LeftGear::Grappler,
            MoveState::MagHang | MoveState::WallSlide => matches!(l.left, LeftGear::MagRail | LeftGear::Clamp),
            MoveState::AxeHang => l.left == LeftGear::IceAxe,
            MoveState::Tether => l.left == LeftGear::Tether || self.perks.anchor,
            MoveState::Skate => l.back == BackGear::Deck,
            _ => true,
        };
        if !held {
            (self.hook, self.rope, self.grip) = (None, None, None);
            self.enter(if self.grounded { MoveState::Run } else { MoveState::Air });
        }
        if l.back != BackGear::Springs {
            self.springs.clear();
        }
        if l.back != BackGear::ZipPack {
            self.lines.clear();
            self.line_start = None;
        }
        if l.back != BackGear::Sword {
            self.auto_phase = false;
        }
        if l.back != BackGear::Deck {
            (self.deck, self.deck_armed) = (None, false);
        }
        self.uncapped &= l.back == BackGear::Uncapper;
        self.scoped &= l.leg == LegGear::Scope;
        if l.leg != LegGear::Radio {
            self.radio = 0;
        }
        if l.hip != HipGear::Can {
            (self.can, self.hip_hold) = (None, None);
        }
    }
}
