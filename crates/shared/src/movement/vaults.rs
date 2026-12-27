//! Over waist-high things: two ways of doing it, and what each is good for.
//!
//! *Monkey* spends the obstacle on height, *Speed* on pace and direction.

use super::*;

/// What going over an obstacle is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VaultMode {
    /// A tap skips over; holding Up kicks off the top, high.
    #[default]
    Monkey,
    /// Flat and fast, then briefly wherever the view points.
    Speed,
}

/// How the mode is picked.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VaultControl {
    /// By a key of its own.
    #[default]
    Toggle,
    /// By how Up is pressed: held is Monkey, a tap at speed is Speed.
    Auto,
}

impl VaultMode {
    pub const ALL: [Self; 2] = [Self::Monkey, Self::Speed];

    pub fn label(self) -> &'static str {
        match self {
            Self::Monkey => "Monkey",
            Self::Speed => "Speed",
        }
    }
}

impl VaultControl {
    pub const ALL: [Self; 2] = [Self::Toggle, Self::Auto];

    pub fn label(self) -> &'static str {
        match self {
            Self::Toggle => "Toggle",
            Self::Auto => "Auto",
        }
    }
}

/// A vault under way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Vaulting {
    /// Speed coming in.
    entry: f32,
    heading: Vec3,
    /// What it will be, once that is known. Monkey and auto wait until the top of
    /// the obstacle to see whether Up is still held.
    chosen: Option<VaultMode>,
}

/// Up held this long is a hold, not a tap.
const HOLD: f32 = 0.10;
/// A press this soon after a speed vault began is what asked for it, not a jump
/// out of it.
const TRIGGER: f32 = 0.12;
/// Pace from which auto turns a tap into a speed vault.
const FAST: f32 = 9.0;

impl PlayerSim {
    /// Where the way over a ledge leads: up to its top, and across. In a rush the
    /// body already rises on its way to the face.
    pub(super) fn way_over(&self, world: &impl CollisionWorld, l: &Ledge, heading: Vec3, rush: bool) -> Option<[Vec3; 2]> {
        let into = heading.dot(-l.normal).max(0.5);
        // Hold the body just off the face so rising along it is a clean motion.
        let base = self.pos + Vec3::Y * 0.02 + l.normal * (0.05 - l.gap).max(0.0);
        [if rush { (l.gap - 0.05).max(0.0) } else { 0.0 }, 0.0].into_iter().find_map(|early| {
            let up = Vec3::new(base.x, l.top + 0.05, base.z) + heading * (early / into);
            let across = (l.gap - early + self.cap.radius * 2.0 + l.thin.unwrap_or(0.15)) / into;
            // The world is static, so checking both legs once is enough: after this
            // the motion cannot be interrupted halfway up a wall.
            let rise = up - base;
            let clear = world.cast_capsule(LOW, base, rise.normalize_or(Vec3::Y), rise.length().max(0.01)).is_none() && world.cast_capsule(LOW, up, heading, across).is_none();
            clear.then_some([up, up + heading * across])
        })
    }

    /// Go over something waist high, in whichever style applies.
    pub(super) fn vault(&mut self, world: &impl CollisionWorld, l: Ledge, tune: &Tuning) -> bool {
        if self.cap == COILED {
            self.uncoil(world);
        }
        // Sprung hands: the fall into it comes out forward, and the drop after it is
        // forgiven.
        let fall = (-self.vel.y).max(0.0);
        let sprung = self.perks.vault_hook && fall > 3.0;
        let entry = if sprung { (self.speed() + fall * tune.hook_convert).min(self.top_speed(tune)) } else { self.speed() };
        // Along the player's own heading, so vaults never yank the aim.
        let heading = flat(self.vel).try_normalize().filter(|h| h.dot(-l.normal) > 0.5).unwrap_or(-l.normal);
        let Some([up, over]) = self.way_over(world, &l, heading, true) else {
            return false;
        };
        let pace = entry.max(7.0);
        let mut path = Path { points: [up, over, over], next: 0, speed: [entry.max(9.0), pace, pace], exit: heading * pace, kind: PathKind::Vault(Vaulting { entry, heading, chosen: None }) };
        if self.perks.vault_hook {
            self.cushion = self.cushion.max(tune.hook_cushion);
        }
        if sprung {
            self.counts.right = self.counts.right.wrapping_add(1);
            self.trick(Trick::SpringVault);
        }
        self.sliding_vault = self.state == MoveState::Slide;
        self.grounded = false;
        self.dive = None;
        self.cap = LOW;
        self.vel = heading * pace;
        self.fall_peak = 0.0;
        self.enter(MoveState::Vault);
        if self.vault_control == VaultControl::Toggle && self.vault_mode == VaultMode::Speed {
            self.choose(&mut path, VaultMode::Speed, tune);
        }
        self.path = Some(path);
        true
    }

    /// Settle what a vault is: its way out, its name.
    fn choose(&mut self, path: &mut Path, mode: VaultMode, tune: &Tuning) {
        let PathKind::Vault(v) = &mut path.kind else { return };
        v.chosen = Some(mode);
        let (entry, heading) = (v.entry, v.heading);
        // The press that asked for this must not turn into a jump out of it.
        self.forget(T::JumpPress);
        let speed = match mode {
            VaultMode::Monkey => {
                self.trick(Trick::Vault);
                (entry + self.gain(entry, tune.monkey_bump)).max(5.5)
            }
            VaultMode::Speed => {
                // Straight out of a dash it is worth more, and has its own name.
                let (trick, extra) = if self.ago(T::Mag).min(self.ago(T::MagDash)) < 1.8 {
                    (Trick::MagVaultDash, 3.2)
                } else if self.ago(T::Hook) < 2.8 {
                    (Trick::GrappleVaultDash, 3.0)
                } else if self.ago(T::Dropdown) < 7.0 && self.ago(T::Kick) < 3.5 {
                    self.forget(T::Dropdown);
                    (Trick::DropdownDash, 2.6)
                } else if self.ago(T::CoilDash) < 3.0 {
                    (Trick::CoilVaultDash, 2.4)
                } else {
                    (Trick::SpeedVault, 0.0)
                };
                self.trick(trick);
                self.mark(T::SpeedVault);
                self.vault_slide = true;
                // Out of a slide it kicks harder, and there is longer to land back in one.
                let (extra, window) = if self.sliding_vault { (extra + 1.6, 2.2) } else { (extra, 1.2) };
                self.vault_slide_for = window;
                (entry + self.gain(entry, tune.speed_vault + extra)).max(7.0)
            }
        };
        path.exit = heading * speed;
        path.speed[1] = speed;
        path.speed[2] = speed;
        self.vel = path.exit;
    }

    /// The part of a vault the player still has a say in. True when it ended in a
    /// hop off the top.
    pub(super) fn steer_vault(&mut self, path: &mut Path, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let PathKind::Vault(v) = path.kind else { return false };
        if v.chosen == Some(VaultMode::Speed) {
            if self.state_t < TRIGGER {
                self.forget(T::JumpPress);
            }
            return false;
        }
        let done = path.next >= path.points.len();
        if v.chosen.is_some() || path.next == 0 {
            return false;
        }
        if input.jump {
            if self.ago(T::JumpPress) < HOLD && !done {
                return false;
            }
            // Hands on the top, feet through, and up.
            self.path = None;
            self.set_stance(world, false);
            self.vel = v.heading * v.entry.max(4.0) + Vec3::Y * tune.monkey_vy;
            self.climb_ready = true;
            self.leave_ground();
            self.mark(T::Kick);
            self.trick(Trick::MonkeyHop);
            return true;
        }
        let auto = self.vault_control == VaultControl::Auto && v.entry >= FAST;
        self.choose(path, if auto { VaultMode::Speed } else { VaultMode::Monkey }, tune);
        false
    }

    /// For a moment after a speed vault, momentum follows the view: all of it, only
    /// the direction changes.
    pub(super) fn redirect(&mut self, tune: &Tuning, dt: f32) {
        self.redirecting = (self.redirecting - dt).max(0.0);
        let speed = self.speed();
        if self.redirecting <= 0.0 || speed < 1.0 || self.path.is_some() || !(self.grounded || self.state.is_air()) {
            return;
        }
        let v = rotate_toward(flat(self.vel) / speed, look_flat(self.yaw), tune.vault_turn * dt) * speed;
        (self.vel.x, self.vel.z) = (v.x, v.z);
    }

    /// Vault by running or jumping into something, no key needed.
    pub(super) fn auto_vault(&mut self, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning, input: &MoveInput) -> bool {
        let speed = self.speed();
        if speed < 3.6 || wish.length() < 0.3 {
            return false;
        }
        let dir = flat(self.vel) / speed;
        if dir.dot(wish) < 0.4 {
            return false;
        }
        let (reach, height) = if self.perks.vault_hook { (tune.hook_reach, tune.hook_height) } else { (0.0, 0.0) };
        let Some(l) = self.probe_ledge(world, dir, 0.12 + speed * 0.045 + reach, 1.4 + height) else {
            return false;
        };
        if l.top - self.pos.y <= if self.grounded { STEP } else { 0.08 } {
            return false;
        }
        // Still holding the jump that led here: a foot goes on it, not a hand.
        let monkey = self.vault_control == VaultControl::Auto || self.vault_mode == VaultMode::Monkey;
        if monkey && input.jump && !self.grounded && self.dive.is_none() && self.ago(T::JumpPress) >= 0.22 {
            return self.spring_off(world, l, tune);
        }
        self.vault(world, l, tune)
    }

    /// Kick off the top of something low: a high arc, or a flat fast one if charge
    /// was tapped on the way.
    fn spring_off(&mut self, world: &impl CollisionWorld, l: Ledge, tune: &Tuning) -> bool {
        if self.cap == COILED {
            self.uncoil(world);
        }
        let speed = self.speed();
        let heading = flat(self.vel).try_normalize().filter(|h| h.dot(-l.normal) > 0.5).unwrap_or(-l.normal);
        let Some([up, over]) = self.way_over(world, &l, heading, true) else {
            return false;
        };
        // One foot on the edge is enough, wherever the far side is.
        let on = up + (over - up).clamp_length_max(l.gap + self.cap.radius * 2.0);
        let dash = self.primed();
        if dash {
            self.spend_charge(tune);
        }
        let out = if dash { speed + self.gain(speed, 5.5) } else { speed * 0.95 };
        let pace = speed.max(4.0);
        self.path = Some(Path {
            points: [up, on, on],
            next: 0,
            speed: [pace.max(9.0), pace, pace],
            exit: heading * out + Vec3::Y * tune.spring_vy * if dash { 0.55 } else { 1.0 },
            kind: PathKind::Spring,
        });
        self.cap = LOW;
        self.vel = heading * speed;
        self.fall_peak = 0.0;
        self.enter(MoveState::Vault);
        self.trick(if dash { Trick::SpringboardDash } else { Trick::Springboard });
        true
    }
}
