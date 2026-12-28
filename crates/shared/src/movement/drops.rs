//! Going down on purpose: dropdowns, downshifts, and what a landing costs.

use super::*;
use std::f32::consts::TAU;

/// Which way a downshift goes. Neither needs gear unless a setting says so.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DownshiftMode {
    /// Straight down with nothing added or lost. Coiling first makes it a downslam:
    /// harder, and nearly on the spot.
    #[default]
    Legacy,
    /// Down and forward: a burst toward the keys or the view, which can be led a
    /// little and multiplies speed off a cable.
    New,
}

impl DownshiftMode {
    pub const ALL: [Self; 2] = [Self::Legacy, Self::New];

    pub fn label(self) -> &'static str {
        match self {
            Self::Legacy => "Legacy",
            Self::New => "New",
        }
    }
}

/// How far a dropdown takes the feet below the edge before letting go: enough for
/// the wall to be at chest height for whatever comes next.
const DROP_IN: f32 = 1.0;

/// A downshift under way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Dive {
    pub mode: DownshiftMode,
    /// Height and vertical speed when it began. Landings are judged by the fall
    /// there would have been without it.
    from: (f32, f32),
    /// Boots take the landing by themselves.
    pub boots: bool,
}

/// What the fall under way will do if nothing is done about it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum FallRisk {
    Safe,
    /// Hurts without a roll.
    Roll,
    /// Kills without a roll.
    RollOrDie,
    /// Too fast even for a roll.
    Deadly,
}

impl FallRisk {
    pub fn label(self) -> &'static str {
        match self {
            Self::Safe => "SAFE",
            Self::Roll => "ROLL",
            Self::RollOrDie => "ROLL OR DIE",
            Self::Deadly => "DEADLY",
        }
    }
}

impl PlayerSim {
    // --- dropdown ----------------------------------------------------------------

    /// How far a dropdown still counts as one: longer with a rail to hold on by.
    fn drop_time(&self, tune: &Tuning) -> f32 {
        match self.loadout.left {
            LeftGear::MagRail => tune.dropdown_time * 1.6,
            // Fingers in the wall: half as fast, and more than twice as long.
            LeftGear::Clamp => tune.dropdown_time * 2.2,
            _ => tune.dropdown_time,
        }
    }

    /// Nearest edge with a real drop beyond it: outward normal, a point on the
    /// face, and how far the body has to move to clear it.
    fn find_drop(&self, world: &impl CollisionWorld, tune: &Tuning) -> Option<(Vec3, Vec3, f32)> {
        let v = flat(self.vel);
        let speed = v.length();
        let look = look_flat(self.yaw);
        let reach = tune.dropdown_reach;
        let mut best: Option<(f32, Vec3, Vec3, f32)> = None;
        for k in 0..16 {
            let a = k as f32 * TAU / 16.0;
            let d = Vec3::new(a.sin(), 0.0, a.cos());
            // From out over the edge, look back at the side of the floor.
            let far = reach + 0.7;
            let Some(h) = world.cast_ray(self.pos + d * far - Vec3::Y * 0.1, -d, far) else { continue };
            let n = flat(h.normal).normalize_or_zero();
            if h.dist <= 0.0 || h.normal.y.abs() > 0.3 || n.dot(d) < 0.7 {
                continue;
            }
            let inside = (h.point - self.pos).dot(n);
            if !(-self.cap.radius..=reach).contains(&inside) {
                continue;
            }
            // At speed only an edge being approached counts, or every slide along
            // a narrow beam would end beside it.
            if speed > 3.0 && v.dot(n) < speed * 0.2 {
                continue;
            }
            // Clear of kerbs, which stand a little proud of the wall.
            let shift = inside + self.cap.radius + 0.12;
            let out = self.pos + n * shift;
            if world.overlaps(STAND, out - Vec3::Y * 0.4) || world.cast_capsule(STAND, out, Vec3::NEG_Y, tune.dropdown_min).is_some() {
                continue;
            }
            // Where the player pushes or looks decides between two edges.
            let score = inside - self.wish.dot(n) * 0.6 - look.dot(n).abs() * 0.1;
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, n, h.point, shift));
            }
        }
        best.map(|b| (b.1, b.2, b.3))
    }

    /// `DownMovement` near a roof edge: over it and down the wall below, from a
    /// standstill or at a run.
    pub(super) fn try_dropdown(&mut self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        if self.ago(T::DownPress) > 0.15 || matches!(self.state, MoveState::Stagger) || self.pos.y < 1.5 {
            return false;
        }
        let Some((n, face, shift)) = self.find_drop(world, tune) else {
            return false;
        };
        let v = flat(self.vel);
        let speed = v.length();
        let tangent = v - n * v.dot(n);
        let kept = speed * tune.dropdown_keep;
        // Along the edge the run simply continues, minus a quarter. Straight at
        // it, the body hangs back by the wall and the speed waits for whatever
        // comes next: a wall jump, a wallrun or the landing.
        let (along, carry) = if speed > 2.0 && tangent.length() > speed * 0.34 { (tangent.normalize() * kept, 0.0) } else { (Vec3::ZERO, if speed > 2.0 { kept } else { 0.0 }) };
        let pace = speed.max(10.0);
        let Some(points) = [1.0, 0.0].into_iter().find_map(|k| {
            let across = n * shift + along * k * (shift / pace);
            let len = across.length();
            // Over the kerb if there is one.
            [0.02, 0.2, 0.4, 0.6, 0.85, 1.15].into_iter().find_map(|lift| {
                let up = self.pos + Vec3::Y * lift;
                let clear = world.cast_capsule(LOW, self.pos + Vec3::Y * GAP, Vec3::Y, lift).is_none()
                    && world.cast_capsule(LOW, up, across / len, len).is_none()
                    && world.cast_capsule(STAND, up + across, Vec3::NEG_Y, lift + DROP_IN).is_none();
                clear.then_some([up, up + across, self.pos + across - Vec3::Y * DROP_IN])
            })
        }) else {
            return false;
        };
        let rail = self.loadout.left == LeftGear::MagRail;
        let fall = match self.loadout.left {
            LeftGear::MagRail => tune.dropdown_vy * 2.0,
            LeftGear::Clamp => tune.dropdown_vy * 0.5,
            _ => tune.dropdown_vy,
        };
        self.path = Some(Path { points, next: 0, speed: [pace, pace, if rail { 15.0 } else { 11.0 }], exit: along - Vec3::Y * fall, kind: PathKind::Drop });
        self.refill();
        self.cap = LOW;
        self.grounded = false;
        self.vel = along;
        self.carry = carry;
        self.cushion = if rail { tune.dropdown_cushion * 4.0 / 3.0 } else { tune.dropdown_cushion };
        self.wall = Some(Wall { normal: n, offset: face.dot(n) });
        self.fall_peak = 0.0;
        for t in [T::JumpPress, T::DownPress, T::Ground] {
            self.forget(t);
        }
        self.mark(T::Dropdown);
        self.enter(MoveState::Dropdown);
        self.trick(Trick::Dropdown);
        true
    }

    /// In the controlled part of a dropdown: the wall to stay close to.
    pub(super) fn hugging(&self, world: &impl CollisionWorld, tune: &Tuning) -> Option<Wall> {
        let wall = self.wall.filter(|_| self.state == MoveState::Dropdown && self.state_t < self.drop_time(tune))?;
        world.cast_ray(self.pos + Vec3::Y * 0.9, -wall.normal, self.cap.radius + 0.7).map(|_| wall)
    }

    /// Whether the drop is still a dropdown and not just a fall.
    pub(super) fn dropping(&self, tune: &Tuning) -> bool {
        self.state == MoveState::Dropdown && self.state_t < self.drop_time(tune)
    }

    // --- downshift ---------------------------------------------------------------

    /// `Charge` then `Crouch`, just now.
    pub(super) fn dive_pressed(&self) -> bool {
        self.ago(T::CrouchPress) < 0.012 && self.primed()
    }

    /// Slam down, straight or forward as the mode has it. `off_cable` when it comes
    /// from a zipline.
    pub(super) fn try_dive(&mut self, world: &impl CollisionWorld, tune: &Tuning, off_cable: bool) -> bool {
        let boots = self.loadout.leg == LegGear::Impact;
        let mode = self.downshift_mode;
        if self.grounded || self.dive.is_some() {
            return false;
        }
        if self.downshift_boots && !boots {
            self.events.push(MoveEvent::Denied(Denied::Downshift));
            return false;
        }
        // Coiling into it makes it heavier. The coil is over the moment the key is
        // let go, so a fresh press right after still counts.
        let slam = mode == DownshiftMode::Legacy && self.ago(T::Coiled) < COIL_LINGER;
        if self.cap == COILED && !self.uncoil(world) {
            return false;
        }
        self.dive = Some(Dive { mode, from: (self.pos.y, self.vel.y), boots });
        // A cyber leg turns all of the speed with the keys.
        let level = match self.wish.try_normalize() {
            Some(dir) if self.loadout.hip == HipGear::CyberLeg => dir * self.speed(),
            _ => flat(self.vel),
        };
        self.vel = match mode {
            DownshiftMode::Legacy if slam => level * tune.downslam_keep + Vec3::Y * self.vel.y.min(-tune.downslam),
            DownshiftMode::Legacy => level + Vec3::Y * self.vel.y.min(-tune.downshift),
            DownshiftMode::New => {
                let level = level * if off_cable { tune.cable_dive } else { 1.0 };
                let dir = self.wish.try_normalize().unwrap_or(look_flat(self.yaw));
                level + dir * self.gain(level.length(), tune.downshift_burst) + Vec3::Y * self.vel.y.min(-tune.downshift_new)
            }
        };
        self.coil_spent = true;
        if self.primed() {
            self.spend_charge(tune);
        }
        // Only the forward one brings speed worth feeding into a dash.
        if mode == DownshiftMode::New {
            self.mark(T::Charged);
            self.mark(T::Dive);
        }
        self.forget(T::CrouchPress);
        self.enter(MoveState::Downshift);
        self.trick(if slam { Trick::Downslam } else { Trick::Downshift });
        true
    }

    // --- landing -----------------------------------------------------------------

    /// Landing speed after what a dropdown and boots take off it.
    pub(super) fn softened(&self, impact: f32, tune: &Tuning) -> f32 {
        (impact * impact - 2.0 * tune.gravity_down * (self.cushion + self.perks.landing)).max(0.0).sqrt()
    }

    /// The speed a landing at height `y` is judged by: a downshift is not punished
    /// for being one, only for the height it started from.
    pub(super) fn judged(&self, y: f32, impact: f32, tune: &Tuning) -> f32 {
        let natural = self.dive.map_or(impact, |d| {
            let (from, vy) = d.from;
            let top = if vy > 0.0 { from + vy * vy / (2.0 * tune.gravity_up) } else { from };
            let start = vy.min(0.0);
            (start * start + 2.0 * tune.gravity_down * (top - y).max(0.0)).sqrt()
        });
        self.softened(natural, tune)
    }

    /// Where the current fall ends: the risk and the height still to go.
    pub fn fall_risk(&self, world: &impl CollisionWorld, tune: &Tuning) -> Option<(FallRisk, f32)> {
        if self.grounded || self.state == MoveState::Dead {
            return None;
        }
        let Some(h) = world.cast_ray(self.pos + Vec3::Y * 0.1, Vec3::NEG_Y, 260.0) else {
            return Some((FallRisk::Deadly, 260.0));
        };
        let drop = (h.dist - 0.1).max(0.0);
        let rise = self.vel.y.max(0.0).powi(2) / (2.0 * tune.gravity_up);
        let down = self.vel.y.min(0.0);
        let free = (down * down + 2.0 * tune.gravity_down * (drop + rise)).sqrt();
        let impact = self.judged(self.pos.y - drop, free, tune);
        let owed = if self.hook_debt { self.softened(self.fall_peak, tune) } else { 0.0 };
        Some((self.risk_of(impact.max(owed), tune), drop))
    }
}
