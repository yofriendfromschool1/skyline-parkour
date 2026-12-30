//! What falls and blows do to a runner: how hard a landing is, what a roll takes off it
//! and when, and how hurt legs carry on.

use super::*;

/// Less than this share of the legs is not enough to start a slide on.
pub(super) const SLIDE_LEAST: f32 = 0.08;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RollGrade {
    /// Right before the ground: it takes all a roll can.
    Crisp,
    /// Too soon, and worth the less for it.
    Early,
    /// Just after touching down.
    Late,
}

impl RollGrade {
    pub fn label(self) -> &'static str {
        match self {
            Self::Crisp => "CRISP",
            Self::Early => "EARLY",
            Self::Late => "LATE",
        }
    }
}

/// How a roll was timed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollTime {
    /// Seconds before the feet met the ground; below zero after it.
    pub lead: f32,
    pub grade: RollGrade,
    /// What it took off the landing, 0 to 1.
    pub worth: f32,
    /// What still hurt.
    pub damage: f32,
}

impl PlayerSim {
    /// Share of a landing that a roll takes when Down came this long before the ground.
    pub fn roll_worth(tune: &Tuning, lead: f32) -> f32 {
        if lead < 0.0 {
            // Already down: better than nothing.
            return 0.6 * (1.0 + lead / tune.roll_late).clamp(0.0, 1.0);
        }
        let k = ((lead - tune.roll_crisp) / (tune.roll_window - tune.roll_crisp)).clamp(0.0, 1.0);
        1.0 - k * k * (3.0 - 2.0 * k) * 0.35 - k * 0.65
    }

    /// Health a landing at this speed costs, with this much of it rolled off. It grows
    /// with the height of the fall; even the best roll only takes off what kills without
    /// one.
    pub fn fall_damage(&self, impact: f32, worth: f32, tune: &Tuning) -> f32 {
        let (safe, deadly) = (tune.safe_impact * tune.safe_impact, tune.lethal_impact * tune.lethal_impact);
        let whole = ((impact * impact - safe) / (deadly - safe) * 100.0).max(0.0);
        let left = whole * (1.0 - worth) + (whole - 100.0).max(0.0) * worth;
        // The stim takes most of what would not have killed.
        if self.overdrive > 0.0 && left < 100.0 { left * tune.overdrive_hurt } else { left }
    }

    /// The landing speed that kills through the best of rolls.
    fn no_roll(tune: &Tuning) -> f32 {
        (2.0 * tune.lethal_impact.powi(2) - tune.safe_impact.powi(2)).sqrt()
    }

    /// What a landing at this speed would do.
    pub(super) fn risk_of(&self, impact: f32, tune: &Tuning) -> FallRisk {
        match impact {
            v if v <= tune.safe_impact => FallRisk::Safe,
            v if v < tune.lethal_impact => FallRisk::Roll,
            v if v < Self::no_roll(tune) => FallRisk::RollOrDie,
            _ => FallRisk::Deadly,
        }
    }

    pub(super) fn take_blow(&mut self, damage: f32) {
        if damage <= 0.0 {
            return;
        }
        self.health -= damage;
        self.mark(T::Hurt);
        self.events.push(MoveEvent::HardLanding { damage });
        if self.health <= 0.0 {
            self.die();
        }
    }

    /// Out of the fall over the shoulder. In time it costs nothing and loses nothing; too
    /// early, what it does not catch goes into the body and out of the pace.
    pub(super) fn roll_out(&mut self, vel: Vec3, impact: f32, lead: f32, tune: &Tuning, world: &impl CollisionWorld) {
        let hurts = impact > tune.safe_impact;
        let worth = Self::roll_worth(tune, lead);
        let damage = self.fall_damage(impact, worth, tune);
        let grade = if lead < 0.0 { RollGrade::Late } else if lead <= tune.roll_crisp { RollGrade::Crisp } else { RollGrade::Early };
        // Pogo / Bouncing: Skydive -> Perfect Land (crisp roll from high fall) arms a bounce!
        if grade == RollGrade::Crisp && impact >= 18.0 {
            self.pogo_t = 0.45;
            self.pogo_speed = impact;
        }
        let time = RollTime { lead, grade, worth, damage };
        self.last_roll = Some(time);
        self.events.push(MoveEvent::Rolled(time));
        let keep = 1.0 - 0.78 * (1.0 - worth) * if hurts { (0.4 + damage / 100.0).min(1.0) } else { 0.0 };
        self.start_roll(vel * keep, world);
        if damage > 25.0 {
            self.flow.reset();
        }
        self.take_blow(damage);
    }

    /// How fast this is still a fall: the speed down, or what a winch or thrust jump that
    /// redirected it has yet to be paid back.
    pub(super) fn falling(&self, tune: &Tuning) -> f32 {
        let v = self.honest_fall(-self.vel.y, tune);
        if self.hook_debt || self.thrust_fall_debt { self.fall_peak.max(v) } else { v }
    }

    /// On the ground, low, and with something to mend: how a runner gets well quickly.
    pub(super) fn catching_breath(&self) -> bool {
        self.grounded && self.crouch_was && self.health < 100.0 && !matches!(self.state, MoveState::Slide | MoveState::Roll | MoveState::Stagger | MoveState::Dead)
    }

    /// Whether health is coming back right now, and whether at the faster rate.
    pub fn mending(&self, tune: &Tuning) -> Option<bool> {
        let low = self.catching_breath();
        let after = if low { tune.heal_after_low } else { tune.heal_after };
        (self.state != MoveState::Dead && self.health < 100.0 && self.ago(T::Hurt) > after).then_some(low)
    }

    /// While falling fast enough to be hurt: what is left until it kills, 1 to 0.
    pub fn fall_bar(&self, tune: &Tuning) -> Option<f32> {
        if self.grounded || self.path.is_some() || matches!(self.state, MoveState::Dead | MoveState::Glide | MoveState::Tether | MoveState::Zipline | MoveState::AxeHang) {
            return None;
        }
        let v = self.softened(self.falling(tune).max(0.0), tune);
        (v > tune.safe_impact).then(|| 1.0 - ((v - tune.safe_impact) / (tune.lethal_impact - tune.safe_impact)).clamp(0.0, 1.0))
    }

    /// Struck from outside, by a car say: this much gone at once.
    pub fn strike(&mut self, damage: f32) {
        if self.state != MoveState::Dead {
            self.take_blow(damage);
        }
    }

    /// Share of the usual pace that the legs have now.
    pub fn vigor(&self) -> f32 {
        self.vigor
    }
}
