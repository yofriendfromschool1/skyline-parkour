//! Back gear that changes how the whole body moves: the phase sword, the street deck
//! and the uncapper.

use super::*;

/// On the board: for good, or only until the next move after a landing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deck {
    Ride,
    Auto,
}

/// The back key held this long switches prop phasing.
const HOLD: f32 = 0.4;

impl PlayerSim {
    /// The most any piece of gear pushes anyone to.
    pub(super) fn top_speed(&self, tune: &Tuning) -> f32 {
        if self.uncapped { f32::MAX } else { tune.speed_limit }
    }

    /// Last thing in a tick: what cannot go on together is ended, and nobody is
    /// faster than the rules allow.
    pub(super) fn settle_gear(&mut self, tune: &Tuning) {
        // A pad, a spring or a blow can end these without asking them.
        if !matches!(self.state, MoveState::Tether | MoveState::AxeHang) {
            self.rope = None;
        }
        if self.state != MoveState::Swing && self.hook.take().is_some() {
            self.wait_left(0.7);
            self.events.push(MoveEvent::HookReleased);
        }
        if self.state != MoveState::Zipline {
            self.zip = None;
        }
        if !matches!(self.state, MoveState::MagHang | MoveState::WallSlide) {
            self.grip = None;
        }
        if self.deck.is_some() && !(self.state == MoveState::Skate || (!self.grounded && self.state.is_air())) {
            self.deck = None;
            self.events.push(MoveEvent::Deck(false));
        }
        if !self.uncapped {
            self.vel = self.vel.clamp_length_max(tune.speed_cap);
        }
    }

    // --- phase sword ---------------------------------------------------------------

    pub(super) fn step_sword(&mut self, _input: &MoveInput, press: bool, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        if press {
            self.back_hold = (!self.swing_sword(world, tune)).then_some(0.0);
        }
        if !self.back_was {
            // Let go without having done anything with it.
            if self.back_hold.take().is_some() {
                self.events.push(MoveEvent::Denied(Denied::Sword));
            }
            return;
        }
        if let Some(t) = self.back_hold {
            self.back_hold = Some(t + dt);
            if t + dt >= HOLD {
                self.back_hold = None;
                self.auto_phase = !self.auto_phase;
                self.events.push(MoveEvent::AutoPhase(self.auto_phase));
            }
        }
    }

    /// A parry just above the ground, or a cut through whatever is ahead.
    fn swing_sword(&mut self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        if self.path.is_some() || self.state == MoveState::Dead {
            return true;
        }
        let falling = -self.vel.y;
        if !self.grounded && falling > 5.0 {
            let soon = (falling * tune.parry_window).max(2.0);
            if world.cast_ray(self.pos + Vec3::Y * 0.2, Vec3::NEG_Y, soon + 0.2).is_some() {
                self.mark(T::Parry);
                return true;
            }
        }
        // Timed velocity-based Wall Parry: deflect high-speed wall impact into speed + lift!
        if !self.grounded && self.speed() >= 12.0 {
            let fwd = flat(self.vel).normalize_or(look_flat(self.yaw));
            if world.cast_ray(self.pos + Vec3::Y * 0.9, fwd, 2.4).is_some() {
                self.mark(T::WallParry);
                return true;
            }
        }
        if self.back_cd > 0.0 {
            return false;
        }
        let speed = self.speed();
        let way = if speed > 3.0 { flat(self.vel) / speed } else { look_flat(self.yaw) };
        if !self.cut_through(world, way, 1.2 + speed * 0.12, tune.phase_depth, tune) {
            return false;
        }
        self.wait_back(tune.phase_cd);
        self.counts.back = self.counts.back.wrapping_add(1);
        self.trick(Trick::PhaseThrough);
        true
    }

    /// Through the solid thing within `reach`, if there is an end to it within `depth`.
    fn cut_through(&mut self, world: &impl CollisionWorld, way: Vec3, reach: f32, depth: f32, tune: &Tuning) -> bool {
        const STEP_IN: f32 = 0.35;
        // A hard landing still being judged is not escaped into a wall.
        if self.pending.is_some() {
            return false;
        }
        let from = self.pos + Vec3::Y * 0.05;
        let Some(hit) = world.cast_capsule(STAND, from, way, reach).filter(|h| h.normal.y.abs() < 0.6 && h.normal.dot(way) < -0.2) else {
            return false;
        };
        // Along the way in, to the first place a body fits again.
        let mut inside = false;
        let mut out = None;
        let steps = ((depth + 1.5) / STEP_IN) as usize;
        for k in 1..=steps {
            let d = hit.dist + k as f32 * STEP_IN;
            let p = from + way * d;
            if world.overlaps(STAND, p) {
                inside = true;
            } else if inside && !world.overlaps(STAND, p + way * 0.25) {
                out = Some(p + way * 0.1);
                break;
            }
        }
        let Some(to) = out else { return false };
        let pace = self.speed().max(tune.phase_pace);
        let exit = way * self.speed().max(6.0) + Vec3::Y * self.vel.y.max(-2.0);
        self.let_loose();
        self.legs_down(world);
        self.events.push(MoveEvent::Through { from: self.pos, to });
        self.path = Some(Path { points: [to; 3], next: 0, speed: [pace; 3], exit, kind: PathKind::Phase });
        self.cap = STAND;
        self.grounded = false;
        self.fall_peak = 0.0;
        self.vel = way * pace;
        self.enter(MoveState::Phase);
        true
    }

    /// Out on the far side: the speed that went in, led by the keys or the view.
    pub(super) fn come_out(&mut self, _input: &MoveInput) {
        let v = flat(self.vel);
        let speed = v.length();
        let want = self.wish.try_normalize().unwrap_or(look_flat(self.yaw));
        let dir = rotate_toward(v / speed.max(0.01), want, 1.05);
        self.vel = dir * speed + Vec3::Y * self.vel.y;
        self.mark(T::Kick);
        self.leave_ground();
    }

    /// With the switch on, fast and headed into a prop: through it, without a key.
    pub(super) fn slip_through(&mut self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let speed = self.speed();
        if !self.auto_phase || speed < tune.prop_speed || self.path.is_some() || self.dive.is_some() {
            return false;
        }
        let through = self.cut_through(world, flat(self.vel) / speed, 0.25 + speed * 0.03, tune.prop_depth, tune);
        if through {
            self.counts.back = self.counts.back.wrapping_add(1);
            self.trick(Trick::PropPhase);
        }
        through
    }

    /// Landing on a parry: the fall and the run add up like the sides of a triangle.
    pub(super) fn parried(&mut self, raw: f32, tune: &Tuning) -> bool {
        if self.ago(T::Parry) > tune.parry_window + 0.1 || raw > tune.deep_fall * std::f32::consts::SQRT_2 {
            return false;
        }
        self.forget(T::Parry);
        let level = flat(self.vel);
        let dir = self.wish.try_normalize().or(level.try_normalize()).unwrap_or(look_flat(self.yaw));
        self.vel = dir * level.length().hypot(raw).min(self.top_speed(tune));
        self.dive = None;
        self.pending = None;
        self.counts.back = self.counts.back.wrapping_add(1);
        self.enter(MoveState::Run);
        self.events.push(MoveEvent::Parry(self.pos));
        self.trick(Trick::Parry);
        true
    }

    // --- street deck ---------------------------------------------------------------

    pub(super) fn toggle_deck(&mut self) {
        if self.path.is_some() || matches!(self.state, MoveState::Dead | MoveState::Stagger) {
            return;
        }
        if self.grounded {
            let on = self.deck.is_none();
            self.deck = on.then_some(Deck::Ride);
            self.enter(if on { MoveState::Skate } else { MoveState::Run });
            self.counts.back = self.counts.back.wrapping_add(1);
            self.events.push(MoveEvent::Deck(on));
        } else if self.deck.is_none() {
            self.deck_armed = !self.deck_armed;
            self.events.push(MoveEvent::DeckArmed(self.deck_armed));
        }
    }

    /// Landing with the board at the ready, or already on it.
    pub(super) fn ride_on(&mut self, raw: f32, tune: &Tuning) -> bool {
        let armed = std::mem::take(&mut self.deck_armed);
        if raw > tune.deep_fall || !(armed || (self.deck.is_some() && raw <= tune.hard_fall)) {
            return false;
        }
        if armed {
            // Down the ramp of the landing: the fall rolls out forward.
            let level = flat(self.vel);
            let dir = level.try_normalize().or(self.wish.try_normalize()).unwrap_or(look_flat(self.yaw));
            self.vel = dir * level.length().hypot(raw * 0.85).min(self.top_speed(tune));
            self.deck = Some(Deck::Auto);
            self.counts.back = self.counts.back.wrapping_add(1);
            self.events.push(MoveEvent::Deck(true));
            self.trick(Trick::DeckLanding);
        }
        self.dive = None;
        self.set_low(false);
        self.enter(MoveState::Skate);
        true
    }

    fn set_low(&mut self, low: bool) {
        self.cap = if low { LOW } else { STAND };
    }

    pub(super) fn step_skate(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        self.mark(T::Ground);
        self.refill();
        self.reload();
        self.wall = None;
        let auto = self.deck == Some(Deck::Auto);
        let speed = self.speed();
        // Off it again: any move of one's own is enough when it was only a landing.
        if self.deck.is_none() || input.crouch || (input.down && self.ago(T::DownPress) < 0.2) || (auto && speed < 6.0) {
            self.deck = None;
            self.events.push(MoveEvent::Deck(false));
            self.enter(MoveState::Run);
            return;
        }
        let ahead = if speed > 0.5 { flat(self.vel) / speed } else { look_flat(self.yaw) };
        if self.ago(T::JumpPress) < tune.buffer {
            if auto {
                // The board stays behind and an ordinary jump goes on, with its speed.
                self.deck = None;
                self.events.push(MoveEvent::Deck(false));
                self.vel.y = tune.jump_vy;
                self.events.push(MoveEvent::Jump);
                self.leave_ground();
                return;
            }
            self.vel.y = tune.deck_ollie;
            self.trick(Trick::Ollie);
            self.leave_ground();
            return;
        }
        // Small things are hopped over without being asked.
        if speed > 3.0
            && let Some(l) = self.probe_ledge(world, ahead, 0.35 + speed * 0.17, 1.25)
            && l.top - self.pos.y > STEP
        {
            let height = l.top - self.pos.y + 0.5;
            self.vel = ahead * speed + Vec3::Y * (2.0 * tune.gravity_up * height).sqrt();
            self.trick(Trick::Ollie);
            self.leave_ground();
            return;
        }
        let mut v = flat(self.vel) + flat(self.ground_normal) * 20.0 * dt;
        let mut speed = v.length();
        if self.wish.length() > 0.1 {
            let want = self.wish.normalize();
            let along = want.dot(ahead);
            if along < -0.5 {
                // A foot down.
                speed = (speed - 22.0 * dt).max(0.0);
            } else {
                if speed < tune.deck_speed {
                    speed = (speed + tune.deck_accel * along.max(0.2) * dt).min(tune.deck_speed);
                }
                v = rotate_toward(if speed > 0.5 && v.length() > 0.01 { v.normalize() } else { want }, want, tune.deck_steer * dt);
            }
        }
        speed = (speed - if speed > tune.deck_speed { 1.2 } else { 0.4 } * dt).max(0.0);
        let v = v.normalize_or(ahead) * speed;
        let n = self.ground_normal;
        self.vel = v - Vec3::Y * (v.dot(n) / n.y.max(0.3));
        self.ground_move(world, tune, dt);
        if self.grounded {
            self.step_dist += speed * dt;
        }
    }

    // --- uncapper ------------------------------------------------------------------

    /// Off comes the limit, or on it goes again; either way the combo starts over.
    pub(super) fn toggle_cap(&mut self) {
        self.uncapped = !self.uncapped;
        self.flow.reset();
        self.counts.back = self.counts.back.wrapping_add(1);
        self.events.push(MoveEvent::Uncapped(self.uncapped));
    }
}
