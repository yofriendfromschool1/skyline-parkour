//! Over waist-high things: two ways of doing it, and what each is good for.
//!
//! *Monkey* spends the obstacle on height, *Speed* on pace and direction. Neither
//! happens by itself: without a press of Up an obstacle is just in the way.

use super::*;

/// What going over an obstacle is for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VaultMode {
    /// Both hands: a tap hops over, holding Up throws you high off the top.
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
            Self::Auto => "By press",
        }
    }
}

/// A vault under way.
#[derive(Clone, Copy, Debug)]
pub(super) struct Vaulting {
    /// Speed coming in.
    entry: f32,
    heading: Vec3,
    /// What it will be, once that is known. Monkey waits for the top of the
    /// obstacle, choosing by press until the press has told.
    chosen: Option<VaultMode>,
    /// How long Up has been held for it, and whether it was let go since.
    held: f32,
    let_go: bool,
    /// Room above for a hop. Under a pipe it stays a skip.
    room: bool,
}

/// Longest a vault shows in the body, seconds.
pub const VAULT_POSE: f32 = 0.48;
/// Up held this long is a hold, not a tap.
const HOLD: f32 = 0.13;
/// A press this soon after a speed vault began is what asked for it, not a jump
/// out of it.
const TRIGGER: f32 = 0.12;
/// Pace from which choosing by press turns a tap into a speed vault.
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
        let room = world.cast_capsule(LOW, up, Vec3::Y, 0.75).is_none();
        let mut path = Path { points: [up, over, over], next: 0, speed: [entry.max(9.0), pace, pace], exit: heading * pace, kind: PathKind::Vault(Vaulting { entry, heading, chosen: None, held: 0.0, let_go: false, room }) };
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
        self.mark(T::VaultStart);
        self.vault_style = if self.vault_control == VaultControl::Toggle { self.vault_mode } else { VaultMode::Monkey };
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
        self.vault_style = mode;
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
                (entry + self.burst(entry, tune) + self.gain(entry, extra)).max(7.0)
            }
        };
        path.exit = heading * speed;
        path.speed[1] = speed;
        path.speed[2] = speed;
        self.vel = path.exit;
    }

    /// What a speed vault adds: the whole kick at any pace legs and dashes reach, less
    /// only beyond that.
    fn burst(&self, entry: f32, tune: &Tuning) -> f32 {
        if self.uncapped { tune.speed_vault } else { tune.speed_vault / (1.0 + (entry - 25.0).max(0.0) / 12.0) }
    }

    /// The part of a vault the player still has a say in. True when it ended in a
    /// hop off the top.
    pub(super) fn steer_vault(&mut self, path: &mut Path, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) -> bool {
        let PathKind::Vault(v) = &mut path.kind else { return false };
        if v.chosen == Some(VaultMode::Speed) {
            if self.state_t < TRIGGER {
                self.forget(T::JumpPress);
            }
            return false;
        }
        v.let_go |= !input.jump;
        if !v.let_go {
            v.held += dt;
        }
        if v.chosen.is_some() || path.next == 0 {
            return false;
        }
        let v = *v;
        let high = v.held >= HOLD;
        if self.vault_control == VaultControl::Auto && !high {
            // Over the top, but not told yet: wait for the press to say.
            if !v.let_go && path.next < path.points.len() {
                return false;
            }
            if v.let_go && v.entry >= FAST {
                self.choose(path, VaultMode::Speed, tune);
                return false;
            }
        }
        if !v.room {
            self.choose(path, VaultMode::Monkey, tune);
            return false;
        }
        // Hands on the top, legs through between them, and up.
        self.path = None;
        self.set_stance(world, false);
        let on = (v.entry + self.gain(v.entry, tune.monkey_bump)).max(5.0);
        self.vel = v.heading * on + Vec3::Y * if high { tune.monkey_vy } else { tune.monkey_tap };
        self.climb_ready = true;
        self.leave_ground();
        self.mark(T::Kick);
        self.mark(T::Vault);
        if high {
            self.trick(Trick::MonkeyHop);
        } else {
            // Still down: there is time left to make it a high one.
            self.hop_open = if v.let_go { None } else { Some(v.held) };
            if v.let_go {
                self.trick(Trick::Vault);
            }
        }
        true
    }

    /// Off the obstacle with Up still down: once it has been held long enough the
    /// hop becomes a high one, so neither has to wait for the other.
    pub(super) fn finish_hop(&mut self, input: &MoveInput, tune: &Tuning, dt: f32) {
        let Some(held) = self.hop_open else { return };
        if self.grounded || self.path.is_some() || !self.state.is_air() || !input.jump {
            self.hop_open = None;
            self.trick(Trick::Vault);
        } else if held + dt >= HOLD {
            self.hop_open = None;
            self.vel.y += tune.monkey_vy - tune.monkey_tap;
            self.trick(Trick::MonkeyHop);
        } else {
            self.hop_open = Some(held + dt);
        }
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

    /// How a vault under way, or just over, is done, and since when: the body is still
    /// at it for a moment after its hands have left.
    pub fn vault_pose(&self) -> Option<(VaultMode, f32)> {
        let t = self.ago(T::VaultStart);
        let on = self.state == MoveState::Vault || (matches!(self.state, MoveState::Air | MoveState::Run) && self.ago(T::Jump) + 0.05 >= self.ago(T::Vault) && t < VAULT_POSE);
        on.then_some((self.vault_style, t))
    }

    /// How early Up may be pressed for a vault.
    pub(super) fn vault_buffer(&self, tune: &Tuning) -> f32 {
        if self.perks.vault_hook { tune.hook_buffer } else { tune.vault_buffer }
    }

    /// Something ahead that can be vaulted from here, on this heading, by a press this
    /// long ago.
    fn vaultable(&self, dir: Vec3, ago: f32, world: &impl CollisionWorld, tune: &Tuning) -> Option<Ledge> {
        let (reach, height) = if self.perks.vault_hook { (tune.hook_reach, tune.hook_height) } else { (0.0, 0.0) };
        // From as far off as the buffer covers: the body rises on the way in, so
        // the press is answered at once.
        let early = (self.vault_buffer(tune) - ago).clamp(0.0, tune.vault_buffer);
        let l = self.probe_ledge(world, dir, 0.25 + self.speed() * early + reach, 1.4 + height)?;
        (l.top - self.pos.y > if self.grounded { STEP } else { 0.08 }).then_some(l)
    }

    /// Whether Up pressed now would go over something. For prompts and the runner.
    pub fn vault_ahead(&self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let dir = if self.speed() > 1.0 { flat(self.vel).normalize() } else { look_flat(self.yaw) };
        self.path.is_none() && dir.dot(look_flat(self.yaw)) > 0.3 && self.vaultable(dir, 0.0, world, tune).is_some()
    }

    /// An edge within reach of the hands, which Up held would pull up on.
    pub fn edge_ahead(&self, world: &impl CollisionWorld) -> bool {
        self.path.is_none() && self.probe_ledge(world, look_flat(self.yaw), 0.4 + self.speed() * 0.05, 2.3).is_some_and(|l| l.top - self.pos.y > 0.3)
    }

    /// Up was pressed and there is something to go over. Never without the press.
    pub(super) fn try_vault(&mut self, way: Vec3, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        if self.ago(T::JumpPress) >= self.vault_buffer(tune) || way.length() < 0.3 {
            return false;
        }
        let speed = self.speed();
        let dir = if speed > 1.0 { flat(self.vel) / speed } else { way.normalize() };
        if dir.dot(way) < 0.3 {
            return false;
        }
        self.vaultable(dir, self.ago(T::JumpPress), world, tune).is_some_and(|l| self.vault(world, l, tune))
    }

    /// Still holding the jump that led here: a foot goes on it, not a hand.
    pub(super) fn try_spring(&mut self, wish: Vec3, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let monkey = self.vault_control == VaultControl::Auto || self.vault_mode == VaultMode::Monkey;
        let speed = self.speed();
        if !monkey || !input.jump || self.grounded || self.dive.is_some() || self.ago(T::JumpPress) < 0.22 || speed < 3.6 || wish.length() < 0.3 {
            return false;
        }
        let dir = flat(self.vel) / speed;
        if dir.dot(wish) < 0.4 {
            return false;
        }
        let Some(l) = self.probe_ledge(world, dir, 0.12 + speed * 0.045, 1.4) else { return false };
        l.top - self.pos.y > 0.08 && self.spring_off(world, l, tune)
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
