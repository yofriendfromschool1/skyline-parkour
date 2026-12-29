//! What running speed is good for: off an edge it becomes more of itself, in the open air
//! it fades, and a slide lives on legs that have to rest.

use super::*;

impl PlayerSim {
    /// Full classic edge multiplier curve (used by Charged Long Jump and Reborn mode).
    pub(super) fn off_edge_full(&self, speed: f32, tune: &Tuning) -> f32 {
        let more = speed * tune.edge_jump;
        if self.uncapped {
            return more;
        }
        if more <= tune.edge_cap {
            more
        } else {
            let base = speed.max(tune.edge_cap);
            let extra = (more - base).max(0.0);
            base + extra / (1.0 + extra / 12.0)
        }
    }

    /// Pace off the edge of a roof from a run at `speed`:
    /// Authentic *PARKOUR Legacy* speed-dependent Edge Jump curve:
    /// - At plain run speed (~10.7 m/s): modest ~1.26x bump (~13.5 m/s, NOT a rocket launch!).
    /// - At high dash/slide speed (>= 18–25+ m/s): scales smoothly up to `tune.edge_jump` (~1.75x),
    ///   capped cleanly at the Legacy knee (`edge_cap`) unless Uncapper is active.
    pub(super) fn off_edge(&self, speed: f32, tune: &Tuning) -> f32 {
        if self.is_reborn() {
            return self.off_edge_full(speed, tune);
        }
        let t = ((speed - 11.0) / 9.0).clamp(0.0, 1.0);
        let smooth = t * t * (3.0 - 2.0 * t);
        let mult = 1.26 + (tune.edge_jump - 1.26) * smooth;
        let more = speed * mult;
        if self.uncapped {
            return more;
        }
        if more <= tune.edge_cap {
            more
        } else {
            let base = speed.max(tune.edge_cap);
            let extra = (more - base).max(0.0);
            base + extra / (1.0 + extra / 12.0)
        }
    }

    /// Whether a roof ends within reach of the next step: a storey deep, not a kerb.
    fn at_edge(&self, world: &impl CollisionWorld, heading: Vec3, speed: f32, tune: &Tuning) -> bool {
        let reach = tune.edge_near + speed * tune.edge_time;
        (0..=4).any(|k| world.cast_ray(self.pos + heading * (reach * k as f32 / 4.0) + Vec3::Y * 0.5, Vec3::NEG_Y, 3.0).is_none())
    }

    /// Up right at the edge of a roof: the push goes into the way ahead. In Speed mode it
    /// is flatter, follows the view, and lands in a slide.
    pub(super) fn edge_jump(&mut self, world: &impl CollisionWorld, heading: Vec3, tune: &Tuning) -> bool {
        let speed = self.speed();
        let low = matches!(self.state, MoveState::Crouch | MoveState::Roll | MoveState::Stagger);
        if low || speed < 5.5 || !self.at_edge(world, heading, speed, tune) {
            return false;
        }
        let ramp = self.vel.y.max(0.0) * 0.6;
        let to = self.off_edge(speed, tune);
        let flat_out = self.vault_control == VaultControl::Toggle && self.vault_mode == VaultMode::Speed;
        self.sliding_vault = self.state == MoveState::Slide;
        if flat_out {
            self.speedy(speed, Trick::EdgeJump);
            self.vault_style = VaultMode::Speed;
            self.redirecting = tune.vault_turn_time;
            let t_vy = ((speed - 11.0) / 4.0).clamp(0.0, 1.0);
            let smooth_vy = t_vy * t_vy * (3.0 - 2.0 * t_vy);
            let speed_vy = if self.is_reborn() { tune.edge_vy } else { tune.edge_vy + (1.0 - smooth_vy) * 2.2 };
            self.vel = heading * to + Vec3::Y * (speed_vy + ramp);
        } else {
            self.trick(Trick::EdgeJump);
            self.vel = heading * to + Vec3::Y * (tune.jump_vy + ramp);
        }
        self.leave_ground();
        if flat_out {
            self.mark(T::VaultStart);
            self.mark(T::Vault);
        }
        true
    }

    /// Something upright took the pace: for a moment it is not forgotten.
    pub(super) fn bumped(&mut self, before: Vec3, tune: &Tuning) {
        let before = flat(before);
        let was = before.length();
        if was > 5.0 && was - self.speed() > 0.7 && (self.ago(T::Bump) > tune.bump_grace || was > self.bump.length()) {
            self.bump = before;
            self.mark(T::Bump);
        }
    }

    /// The way the body is going, or was until a wall stopped it just now.
    pub(super) fn way_in(&self, tune: &Tuning) -> Vec3 {
        let v = flat(self.vel);
        if self.ago(T::Bump) < tune.bump_grace && self.bump.length() > v.length() { self.bump } else { v }
    }

    /// Speed above a run fades in open air, the longer nothing has pushed the more. Not
    /// with the limit off, nor in a dive, nor while a vault still turns it.
    pub(super) fn air_drag(&mut self, tune: &Tuning, dt: f32) {
        let pushed = [T::Kick, T::Mag, T::MagDash, T::Hook, T::Vault, T::Pulse, T::GlideKick, T::Pad, T::Jump].iter().any(|t| self.ago(*t) < dt * 1.5);
        self.adrift = if pushed { 0.0 } else { self.adrift + dt };
        if self.uncapped || self.dive.is_some() || self.diving || self.redirecting > 0.0 {
            return;
        }
        let (speed, run) = (self.speed(), tune.run_speed * self.stim(tune));
        if speed <= run {
            return;
        }
        let grown = ((self.adrift - tune.air_calm) / (2.0 * tune.air_calm)).clamp(0.0, 1.0);
        let to = run + (speed - run) * (-tune.air_drag * grown * dt).exp();
        (self.vel.x, self.vel.z) = (self.vel.x * to / speed, self.vel.z * to / speed);
    }

    /// How long these legs slide, in seconds: longer in better gloves, and with magnets
    /// or claws to hold on by.
    pub fn slide_length(&self, tune: &Tuning) -> f32 {
        tune.slide_time * self.perks.wallrun
    }

    /// Legs left to slide on, 1 to 0.
    pub fn slide_left(&self) -> f32 {
        self.slide_fuel
    }

    /// Slides use the legs up, anything else rests them.
    pub(super) fn rest(&mut self, tune: &Tuning, dt: f32) {
        let step = if self.state == MoveState::Slide { -dt / self.slide_length(tune) } else { dt / tune.slide_rest };
        self.slide_fuel = (self.slide_fuel + step).clamp(0.0, 1.0);
        // Arms tire on the wall, and rest once they are off it.
        if self.state == MoveState::Dropdown && self.path.is_none() {
            self.drop_fuel = (self.drop_fuel - dt / self.drop_length(tune)).max(0.0);
        } else if self.ago(T::Dropdown) > 0.25 {
            self.drop_fuel = (self.drop_fuel + dt / tune.drop_rest).min(1.0);
        }
        if !self.state.is_air() {
            self.adrift = 0.0;
        }
    }
}
