//! PARKOUR Reborn / Mirror's Edge Catalyst-inspired physics ruleset.
//!
//! Cleanly separated from Legacy (`self.mode == GameMode::Reborn`) so Legacy keeps 100%
//! of its authentic OG PARKOUR Legacy behavior while Reborn delivers weighty flow
//! momentum, directional Shift Dash bursts, curved-arc wallruns + wallrun climb-up +
//! billboard wallruns, Slide Vaults, horizontal Swing Bars, pendulum Grappler Swing +
//! yank, and momentum-carrying Paraglider traversal.

use super::*;
use crate::GameMode;

/// Active horizontal Swing Bar pendulum state.
#[derive(Clone, Copy, Debug)]
pub(super) struct SwingHold {
    pub anchor: Vec3,
    /// Unit horizontal travel direction perpendicular to the bar.
    pub forward: Vec3,
    /// Pendulum angle (rad): negative behind the bar, 0 directly below, positive ahead.
    pub angle: f32,
    pub ang_vel: f32,
    pub entry_speed: f32,
}

/// Pendulum arm length from horizontal bar grip to runner's feet.
const BAR_HANG: f32 = 1.65;
/// Grab reach around a horizontal Swing Bar from the runner's hands.
const BAR_GRAB: f32 = 1.85;
/// Cooldown after releasing a Swing Bar so we don't immediately re-grab the same pole.
const BAR_COOLDOWN: f32 = 0.45;
/// Cooldown of Reborn's snappy directional Shift Dash burst.
pub const SHIFT_DASH_CD: f32 = 1.35;
/// Cooldown and duration of Reborn's Adrenaline Surge recovery burst.
pub const REBORN_SURGE_CD: f32 = 14.0;
pub const REBORN_SURGE_DUR: f32 = 4.0;

/// Active Reborn roof-edge / balcony hang & shimmy state.
#[derive(Clone, Copy, Debug)]
pub(super) struct LedgeHold {
    pub top: f32,
    pub normal: Vec3,
    pub edge_point: Vec3,
}

/// Fixed neutral Reborn baseline perks — ZERO Legacy 14-tier glove scaling.
pub const REBORN_PERKS: Perks = Perks {
    climb: 1.0,
    wallrun: 1.0,
    landing: 0.0,
    boosts: 0,
    runs: 2,
    anchor: false,
    vault_hook: false,
};

/// Result grade of a Reborn Afterboost timing attempt.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AfterboostGrade {
    #[default]
    None,
    Good,
    Miss,
}

/// Source action that opened the top-center Afterboost timing bar.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AfterboostSource {
    #[default]
    Vault,
    Boing,
    PowerslideCancel,
    LedgeLaunch,
    SwingKick,
    SwingBar,
    Sidestep,
    Wumpy,
}

impl AfterboostSource {
    pub fn label(self) -> &'static str {
        match self {
            Self::Vault => "VAULT",
            Self::Boing => "BOING",
            Self::PowerslideCancel => "POWERSLIDE",
            Self::LedgeLaunch => "LEDGE",
            Self::SwingKick => "SWING KICK",
            Self::SwingBar => "SWING BAR",
            Self::Sidestep => "SIDESTEP",
            Self::Wumpy => "WUMPY",
        }
    }
}

/// Live state of the Reborn `1.15x` Afterboost timing window.
#[derive(Clone, Copy, Debug, Default)]
pub struct AfterboostState {
    pub active: bool,
    pub elapsed: f32,
    pub duration: f32,
    pub sweet_start: f32,
    pub sweet_end: f32,
    pub grade: AfterboostGrade,
    pub result_t: f32,
    pub source: AfterboostSource,
}

/// Snapshot passed to the top-center HUD Afterboost timing bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AfterboostHud {
    pub progress: f32,
    pub sweet_start_norm: f32,
    pub sweet_end_norm: f32,
    pub grade: AfterboostGrade,
    pub active: bool,
    pub source_label: &'static str,
}

/// Authentic Reborn `1.15x` Afterboost speed multiplier.
pub const AFTERBOOST_MULT: f32 = 1.15;
/// Maximum horizontal speed reachable via Reborn Afterboost stacking.
pub const AFTERBOOST_CAP: f32 = 42.0;

impl PlayerSim {
    pub fn is_reborn(&self) -> bool {
        self.mode == GameMode::Reborn
    }

    /// Reborn Flow level `[0.0, 1.0]` for subtle FOV / speed sensation.
    pub fn reborn_flow(&self) -> f32 {
        self.reborn_flow.clamp(0.0, 1.0)
    }

    /// Normalized readiness `[0.0, 1.0]` of Reborn's Shift Dash burst.
    pub fn shift_dash_ready(&self) -> f32 {
        (1.0 - self.reborn_dash_cd / SHIFT_DASH_CD).clamp(0.0, 1.0)
    }

    /// Normalized readiness `[0.0, 1.0]` of Reborn's Adrenaline Surge (`X`).
    pub fn reborn_surge_ready(&self) -> f32 {
        (1.0 - self.reborn_surge_cd / REBORN_SURGE_CD).clamp(0.0, 1.0)
    }

    /// Pure Reborn Beta kit handler:
    /// - Gloves: Drifter (3 wallruns + 1.38x duration) | Climber (1.26x wallboost + 1.45x climb)
    /// - Primary (`E`): Yank Grappler (I-III) | Swing Grappler (I-III) | Launch Rail | Spring Hook
    /// - Cable (`R`): Zipline Hook | Cable Glider (uphill/downhill motor + midair canyon glide)
    /// - Utility (`V` / `X`): Binoculars (zoom optic) | Adrenaline Surge
    pub(super) fn step_reborn_gear(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
        dt: f32,
    ) {
        let left_press = input.left && !self.left_was;
        let right_press = input.right && !self.right_was;
        let back_press = input.back && !self.back_was;
        let leg_press = input.leg && !self.leg_was;
        let hip_press = input.hip && !self.hip_was;
        self.left_was = input.left;
        self.right_was = input.right;
        self.back_was = input.back;
        self.leg_was = input.leg;
        self.hip_was = input.hip;

        // LMB -> Midair Dropkick (smashes glass/doors & extends Reborn Tag lunge radius).
        if right_press && !self.grounded && self.dropkick_cd <= 0.0 && self.path.is_none() && self.state != MoveState::Dead {
            let fwd = look_flat(self.yaw);
            let spd = (self.speed() + 4.5).clamp(13.5, 28.0);
            self.vel = fwd * spd + Vec3::Y * self.vel.y.max(2.2);
            self.dropkick_t = 0.34;
            self.dropkick_cd = 0.85;
            self.reborn_flow = (self.reborn_flow + 0.18).min(1.0);
            self.enter(MoveState::Dropkick);
            self.events.push(MoveEvent::DropkickHit(self.pos + fwd * 0.9 + Vec3::Y * 0.9));
            self.trick(Trick::Dropkick);
        }

        self.left_cd = (self.left_cd - dt).max(0.0);
        self.back_cd = (self.back_cd - dt).max(0.0);
        self.reborn_surge_cd = (self.reborn_surge_cd - dt).max(0.0);
        self.reborn_surge_t = (self.reborn_surge_t - dt).max(0.0);
        self.overdrive = 0.0;

        // Cable Glider energy refills smoothly on solid ground.
        let fill = self.glide_refill.min(2.2 * dt);
        self.glide_refill -= fill;
        self.glide_fuel = (self.glide_fuel + fill).min(1.0);
        if self.grounded {
            self.glide_fuel = (self.glide_fuel + 0.35 * dt).min(1.0);
        }

        // Swing Kick: holding E (grappler) while wallrunning OR right beside a wall and jumping
        // redirects velocity along the view with a strong burst of speed!
        let swing_wall_near = self.state.is_wallrun() || (!self.grounded && self.grip_wall(world, 1.1).is_some());
        let swing_kick_ready = self.reborn_loadout.primary == crate::loadout::RebornPrimary::SwingGrappler
            && input.left
            && swing_wall_near;
        if swing_kick_ready && self.ago(T::JumpPress) < tune.buffer {
            let redir = look_flat(self.yaw);
            let spd = (self.speed() + 8.0).clamp(19.5, AFTERBOOST_CAP);
            self.vel = redir * spd + Vec3::Y * 8.2;
            self.wall = None;
            self.run_wall = None;
            self.rope = None;
            self.reborn_flow = (self.reborn_flow + 0.30).min(1.0);
            self.reborn_upward_boost_t = 0.50;
            self.forget(T::JumpPress);
            self.leave_ground();
            self.open_afterboost(AfterboostSource::SwingKick);
            self.trick(Trick::SwingKick);
        } else if left_press && !(swing_kick_ready && self.pitch <= 0.28) {
            // E -> Primary Mobility Gear (Yank I-III, Swing I-III, Launch Rail, Spring Hook).
            self.use_reborn_primary(input, world, features, tune);
        }

        // Windmill whip while swinging with Swing Grappler & turning/pumping!
        if self.reborn_loadout.primary == crate::loadout::RebornPrimary::SwingGrappler
            && self.state == MoveState::Tether
            && input.wish.length() > 0.2
            && self.speed() >= 13.0
        {
            let tangent = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
            self.vel += tangent * (11.5 * dt);
            if self.state_t > 0.30 && self.state_t < 0.30 + dt * 1.5 {
                self.reborn_flow = (self.reborn_flow + 0.25).min(1.0);
                self.trick(Trick::Windmill);
            }
        }

        // R -> Cable Glider midair canyon glider (requires CableGlider equipped).
        if back_press && self.reborn_loadout.cable == crate::loadout::RebornCable::CableGlider {
            if self.state == MoveState::Glide {
                self.enter(MoveState::Air);
            } else if !self.grounded && self.glide_fuel > 0.08 && self.path.is_none() && self.state != MoveState::Dead {
                self.let_loose();
                self.fall_over();
                let horiz = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
                let spd = self.speed().max(13.0);
                self.vel = horiz * spd + Vec3::Y * self.vel.y.max(-1.4);
                self.reborn_flow = (self.reborn_flow + 0.15).min(1.0);
                self.enter(MoveState::Glide);
                self.trick(Trick::Paraglide);
            }
        }

        // V -> Binoculars (crisp futuristic HUD zoom optic with rangefinder).
        if leg_press && self.reborn_loadout.binoculars {
            self.scoped = !self.scoped;
            self.events.push(MoveEvent::Scope(self.scoped));
        }

        // X -> Reborn Adrenaline Surge (+35 HP, refill Shift Dash & air charges, +50% glide, +45% Flow).
        if hip_press && self.reborn_loadout.surge && self.reborn_surge_cd <= 0.0 && self.state != MoveState::Dead {
            self.reborn_surge_cd = REBORN_SURGE_CD;
            self.reborn_surge_t = REBORN_SURGE_DUR;
            self.reborn_dash_cd = 0.0;
            self.reborn_air_grapples = 0;
            self.reborn_clutch_used = false;
            self.health = (self.health + 35.0).min(100.0);
            self.vigor = 1.0;
            self.glide_fuel = (self.glide_fuel + 0.50).min(1.0);
            self.reborn_flow = (self.reborn_flow + 0.45).min(1.0);
            self.events.push(MoveEvent::RebornSurge);
            self.trick(Trick::RebornSurge);
        }
    }

    pub(super) fn reborn_wallrun_limit(&self) -> u8 {
        match self.reborn_loadout.glove {
            crate::loadout::RebornGlove::Drifter => 3,
            crate::loadout::RebornGlove::Climber => 2,
        }
    }

    pub(super) fn reborn_wallrun_scale(&self) -> f32 {
        match self.reborn_loadout.glove {
            crate::loadout::RebornGlove::Drifter => 1.38,
            crate::loadout::RebornGlove::Climber => 1.05,
        }
    }

    pub(super) fn reborn_wallboost_scale(&self) -> f32 {
        match self.reborn_loadout.glove {
            crate::loadout::RebornGlove::Drifter => 1.0,
            crate::loadout::RebornGlove::Climber => 1.26,
        }
    }

    pub(super) fn reborn_climb_scale(&self) -> f32 {
        match self.reborn_loadout.glove {
            crate::loadout::RebornGlove::Drifter => 1.0,
            crate::loadout::RebornGlove::Climber => 1.45,
        }
    }

    /// Remaining air charges for the equipped Reborn primary mobility gear.
    pub fn reborn_air_charges_left(&self) -> (u8, u8) {
        let max = self.reborn_loadout.max_air_charges();
        let left = match self.reborn_loadout.primary {
            crate::loadout::RebornPrimary::SpringHook => u8::from(!self.reborn_clutch_used),
            _ => max.saturating_sub(self.reborn_air_grapples),
        };
        (left, max)
    }

    fn use_reborn_primary(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
    ) {
        match self.reborn_loadout.primary {
            crate::loadout::RebornPrimary::YankGrappler => self.use_reborn_yank(input, world, features),
            crate::loadout::RebornPrimary::SwingGrappler => self.use_reborn_grappler(world, features, tune),
            crate::loadout::RebornPrimary::LaunchRail => self.use_reborn_launch_rail(world),
            crate::loadout::RebornPrimary::SpringHook => self.use_reborn_spring_clutch(),
        }
    }

    /// Forgiving target finder for Reborn Yank Grappler (I–III):
    /// anchors within aim cone, direct + 8-ray cone hit, and automatic roof-lip snap (`+1.8 m`).
    pub(super) fn aim_reborn_yank(&self, world: &impl CollisionWorld, features: &Features) -> Option<Vec3> {
        let tier = self.reborn_loadout.yank_tier.clamp(1, 3);
        let range = crate::loadout::RebornPrimary::YankGrappler.tier_range_m(tier);
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let aim = look_dir(self.yaw, self.pitch);

        if let Some(anchor) = features
            .anchors
            .iter()
            .copied()
            .filter(|a| {
                let to = *a - eye;
                let d = to.length();
                d > 2.5 && d <= range && to.normalize_or_zero().dot(aim) > 0.42
            })
            .min_by(|a, b| {
                let da = (*a - eye).normalize_or_zero().dot(aim);
                let db = (*b - eye).normalize_or_zero().dot(aim);
                db.total_cmp(&da)
            })
        {
            return Some(anchor);
        }

        let side = aim.cross(Vec3::Y).normalize_or(Vec3::X);
        let up = side.cross(aim).normalize_or(Vec3::Y);
        let cast = |d: Vec3| world.cast_ray(eye, d, range).filter(|h| h.dist >= 2.5);
        let hit = cast(aim).or_else(|| {
            (0..8)
                .filter_map(|k| {
                    let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    let d = (aim + (side * c + up * s) * 0.14).normalize_or(aim);
                    cast(d).map(|h| (h, d.dot(aim)))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1))
                .map(|(h, _)| h)
        })?;

        // Ledge-lip snap: if aiming at the upper face of a wall, snap cleanly onto the roof lip!
        if hit.normal.y.abs() < 0.4 {
            let n = flat(hit.normal).normalize_or(-aim);
            let inward = hit.point - n * 0.35;
            if let Some(top) = world.cast_ray(inward + Vec3::Y * 2.45, Vec3::NEG_Y, 2.5)
                && top.normal.y > 0.7
                && (top.point.y - hit.point.y) <= 2.45
                && (top.point.y - hit.point.y) >= -0.05
            {
                return Some(Vec3::new(hit.point.x, top.point.y, hit.point.z));
            }
        }
        Some(hit.point)
    }

    /// Target finder for Reborn Swing Grappler (I–III):
    /// overhead anchors, upper building/overhang faces, plus upward canyon auto-snap fan.
    pub(super) fn aim_reborn_swing(&self, world: &impl CollisionWorld, features: &Features) -> Option<Vec3> {
        let tier = self.reborn_loadout.swing_tier.clamp(1, 3);
        let range = crate::loadout::RebornPrimary::SwingGrappler.tier_range_m(tier);
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let aim = look_dir(self.yaw, self.pitch);

        // 1. Prefer overhead anchor points inside the cone.
        if let Some(spot) = features
            .anchors
            .iter()
            .copied()
            .filter(|a| {
                let to = *a - eye;
                let d = to.length();
                d > 3.5 && d <= range && a.y > self.pos.y + 1.0 && to.normalize_or_zero().dot(aim) > 0.35
            })
            .min_by(|a, b| {
                let da = (*a - eye).normalize_or_zero().dot(aim);
                let db = (*b - eye).normalize_or_zero().dot(aim);
                db.total_cmp(&da)
            })
        {
            return Some(spot);
        }

        // 2. Direct ray onto any upper building facade, overhang, skybridge, or billboard.
        if let Some(hit) = world.cast_ray(eye, aim, range)
            && hit.dist >= 3.0
            && hit.point.y > self.pos.y + 1.0
        {
            return Some(hit.point);
        }

        // 3. Upward canyon auto-snap: aiming slightly low across a glass canyon grabs the upper facade!
        let mut best: Option<(f32, Vec3)> = None;
        for dp in [0.16f32, 0.28, 0.40, 0.48] {
            let p = (self.pitch + dp).clamp(-0.6, 1.35);
            for dy in [0.0f32, -0.16, 0.16, -0.30, 0.30] {
                let d = look_dir(self.yaw + dy, p);
                if let Some(hit) = world.cast_ray(eye, d, range)
                    && hit.dist >= 4.0
                    && hit.point.y > self.pos.y + 1.5
                {
                    let score = d.dot(aim) - hit.dist / (range * 4.0);
                    if best.is_none_or(|(b, _)| score > b) {
                        best = Some((score, hit.point));
                    }
                }
            }
        }
        best.map(|(_, pt)| pt)
    }

    fn use_reborn_yank(&mut self, _input: &MoveInput, world: &impl CollisionWorld, features: &Features) {
        if self.left_cd > 0.0 || self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        let max_charges = self.reborn_loadout.yank_tier.clamp(1, 3);
        let coyote = self.grounded || self.ago(T::Ground) < 0.14;
        let can_charge = coyote || self.reborn_air_grapples < max_charges || (max_charges >= 3 && self.reborn_coyote_grapple_ok);
        if !can_charge {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        let aim = look_dir(self.yaw, self.pitch);
        let Some(point) = self.aim_reborn_yank(world, features) else {
            self.events.push(MoveEvent::GearDenied);
            return;
        };
        if !coyote {
            if self.reborn_air_grapples >= max_charges {
                self.reborn_coyote_grapple_ok = false;
            } else {
                self.reborn_air_grapples = self.reborn_air_grapples.saturating_add(1);
            }
        }
        self.reborn_on_grapple_aim(aim);
        self.let_loose();
        self.fall_over();
        let pull_spd = (self.speed() + 7.5 + max_charges as f32 * 1.6).clamp(18.0, 31.0);
        // Downward yank near floor triggers **Wave Dash** burst immediately!
        if aim.y < -0.25 && self.pos.y - point.y < 8.5 {
            let fwd = look_flat(self.yaw);
            self.vel = fwd * (pull_spd + 4.5).min(AFTERBOOST_CAP) + Vec3::Y * 4.2;
            self.grounded = false;
            self.grounded_time = 0.0;
            self.left_cd = 0.20;
            self.left_cd_from = 0.20;
            self.reborn_flow = (self.reborn_flow + 0.22).min(1.0);
            self.events.push(MoveEvent::HookFired(point));
            self.trick(Trick::WaveDash);
            self.enter(MoveState::Air);
            return;
        }
        // Standard Yank: active cable pull in `MoveState::Swing` (so `cable()` renders the 3D hook + cable!).
        self.mag_from.0 = self.speed();
        self.hook = Some(Hook { anchor: point });
        self.grounded = false;
        self.grounded_time = 0.0;
        self.left_cd = 0.20;
        self.left_cd_from = 0.20;
        self.reborn_flow = (self.reborn_flow + 0.20).min(1.0);
        self.mark(T::Hook);
        self.events.push(MoveEvent::HookFired(point));
        self.trick(Trick::RebornGrapple);
        self.enter(MoveState::Swing);
    }

    /// Active Reborn Yank Grappler cable pull: snappy high-energy line pull that preserves
    /// momentum and cleanly pops up/over ledges or into Wumpy / Gumpy / God Gumpy on release!
    pub(super) fn step_reborn_yank(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        _features: &Features,
        tune: &Tuning,
        dt: f32,
    ) {
        let Some(hook) = self.hook else {
            self.enter(MoveState::Air);
            return;
        };
        let tier = self.reborn_loadout.yank_tier.clamp(1, 3);
        let to = hook.anchor - (self.pos + Vec3::Y * 1.2);
        let dist = to.length().max(0.01);
        let line = to / dist;
        let pull_spd = (self.mag_from.0 + 7.5 + tier as f32 * 1.6).clamp(18.0, 31.0);
        let want_vel = line * pull_spd + Vec3::Y * (if line.y > -0.1 { 2.2 } else { 0.0 });
        self.vel = self.vel.lerp(want_vel, (18.0 * dt).min(1.0));
        self.fall_peak = 0.0;

        let before = self.pos;
        self.slide_move(world, dt);
        let blocked = self.state_t > 0.08 && self.pos.distance(before) < self.vel.length().max(8.0) * dt * 0.28;
        let jump_release = self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.03;
        let arrived = dist < 2.8 || blocked || self.state_t > 0.42;

        if jump_release || arrived {
            let _ = input;
            self.hook = None;
            let fwd_flat = flat(line).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
            let keep = self.speed().max(self.mag_from.0 + 4.0).clamp(15.0, AFTERBOOST_CAP);
            let boost_up = if hook.anchor.y >= self.pos.y - 0.5 || line.y > -0.1 {
                self.vel.y.clamp(7.2, 13.5)
            } else {
                self.vel.y.max(4.5)
            };
            self.vel = fwd_flat * keep + Vec3::Y * boost_up;
            self.reborn_upward_boost_t = 0.50;
            self.reborn_grapple_up_seen = true;
            self.reborn_wumpy_chain = self.reborn_wumpy_chain.max(1);
            self.reborn_flow = (self.reborn_flow + 0.16).min(1.0);
            if jump_release {
                self.forget(T::JumpPress);
                self.open_afterboost(AfterboostSource::Wumpy);
            }
            self.events.push(MoveEvent::HookReleased);
            self.enter(MoveState::Air);
        }
    }

    fn use_reborn_launch_rail(&mut self, world: &impl CollisionWorld) {
        if self.left_cd > 0.0 || self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        // 1. Clicking E while wallrunning rockets straight to 100% speed AND resets the wallrun!
        if self.state.is_wallrun() {
            let fwd = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
            let top = (self.speed().max(20.5) + 3.5).clamp(20.5, 26.5);
            self.vel = fwd * top + Vec3::Y * 1.4;
            self.state_t = 0.0;
            self.run_held = 0.0;
            self.run_entry = top;
            self.left_wallrun_used = false;
            self.right_wallrun_used = false;
            self.reborn_flow = 1.0;
            self.left_cd = 0.55;
            self.left_cd_from = 0.55;
            self.events.push(MoveEvent::Spark(self.pos + Vec3::Y));
            self.trick(Trick::MagLaunch);
            return;
        }
        // 2. Tapping E directly at a wall grants an instant extra wallboost (**Mag Boing / Mumpy / Mag Trimp**)!
        let facing = look_flat(self.yaw);
        if let Some(hit) = self.wall_ahead(world, facing, 2.2) {
            let n = flat(hit.normal).normalize_or(-facing);
            let boost = self.reborn_wallboost_scale();
            let spd = (self.speed() + 4.5).clamp(14.5, 26.0);
            self.vel = n * 6.5 + facing * (spd * 0.65) + Vec3::Y * (10.2 * boost);
            self.mumpy_window_t = 0.55;
            self.reborn_upward_boost_t = 0.55;
            self.reborn_wumpy_chain = self.reborn_wumpy_chain.max(1);
            self.fall_peak = 0.0;
            self.left_cd = 0.55;
            self.left_cd_from = 0.55;
            self.reborn_flow = (self.reborn_flow + 0.24).min(1.0);
            self.events.push(MoveEvent::Spark(hit.point));
            self.open_afterboost(AfterboostSource::Boing);
            if self.reborn_cse_t > 0.0 {
                self.trick(Trick::MagTrimp);
            } else {
                self.trick(Trick::MagBoing);
            }
            self.enter(MoveState::Air);
        } else {
            self.events.push(MoveEvent::GearDenied);
        }
    }

    fn use_reborn_spring_clutch(&mut self) {
        if self.grounded || self.reborn_clutch_used || self.path.is_some() || self.state == MoveState::Dead {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        // Midair fall-catch clutch utility: arrests deadly falls cleanly & pops upward!
        self.reborn_clutch_used = true;
        self.fall_peak = 0.0;
        self.pending = None;
        self.hook_debt = false;
        self.dive = None;
        self.diving = false;
        let horiz = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
        self.vel = horiz * self.speed().max(11.0) + Vec3::Y * 6.5;
        self.reborn_flow = (self.reborn_flow + 0.18).min(1.0);
        self.events.push(MoveEvent::SpringHook);
        self.trick(Trick::SpringClutch);
        self.enter(MoveState::Air);
    }

    fn use_reborn_grappler(&mut self, world: &impl CollisionWorld, features: &Features, tune: &Tuning) {
        if self.left_cd > 0.0 || self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        if self.state == MoveState::Tether {
            self.reborn_swing_release(false, tune);
            return;
        }
        let max_charges = self.reborn_loadout.swing_tier.clamp(1, 3);
        let coyote = self.grounded || self.ago(T::Ground) < 0.14;
        if !coyote && self.reborn_air_grapples >= max_charges {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        let aim = look_dir(self.yaw, self.pitch);
        let Some(spot) = self.aim_reborn_swing(world, features) else {
            self.events.push(MoveEvent::GearDenied);
            return;
        };
        if !coyote {
            self.reborn_air_grapples = self.reborn_air_grapples.saturating_add(1);
        }
        let range = crate::loadout::RebornPrimary::SwingGrappler.tier_range_m(max_charges);
        let body = self.pos + super::ropes::CHEST;
        let len = (spot - body).length().clamp(4.0, range);
        self.reborn_on_grapple_aim(aim);
        self.let_loose();
        self.fall_over();
        // Give a crisp tangential entry impulse if starting nearly stationary.
        let line = (spot - body).normalize_or(Vec3::Y);
        let around = self.vel - line * self.vel.dot(line);
        let look = look_flat(self.yaw);
        let way = if around.length() > 1.5 {
            around.normalize()
        } else {
            (look - line * look.dot(line)).normalize_or(look)
        };
        self.vel = way * self.vel.length().clamp(11.0, AFTERBOOST_CAP);
        if self.grounded {
            self.pos.y += 0.04;
            self.leave_ground();
        }
        self.rope = Some(Rope::anchor(spot, len));
        self.left_cd = 0.28;
        self.left_cd_from = 0.28;
        self.reborn_flow = (self.reborn_flow + 0.22).min(1.0);
        self.events.push(MoveEvent::Roped(spot));
        self.enter(MoveState::Tether);
        self.trick(Trick::RebornGrapple);
    }

    /// True pendulum physics for Reborn Swing Grappler (I–III):
    /// converts drop into tangential swing speed, smooth WASD pump/steer, Windmill whip,
    /// and massive upswing release launch + Swing Gumpy arming!
    pub(super) fn step_reborn_swing(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        tune: &Tuning,
        dt: f32,
    ) {
        let Some(mut rope) = self.rope else {
            self.enter(MoveState::Air);
            return;
        };
        self.fall_peak = 0.0;
        self.legs_down(world);
        if self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.08 {
            self.reborn_swing_release(true, tune);
            return;
        }
        let body = self.pos + super::ropes::CHEST;
        let line = (rope.anchor - body).normalize_or(Vec3::Y);
        // Stronger pendulum gravity accelerates smoothly through the bottom of the arc!
        let mut v = self.vel - Vec3::Y * (tune.gravity_down * 1.15 * dt);
        let push = self.wish - line * self.wish.dot(line);
        v += push * (14.0 * dt);
        if input.wish.y > 0.1 {
            let fwd = look_flat(self.yaw);
            v += (fwd - line * fwd.dot(line)).normalize_or(fwd) * (9.0 * dt);
        }
        if input.down {
            rope.length = (rope.length + 5.0 * dt).min(crate::loadout::RebornPrimary::SwingGrappler.tier_range_m(self.reborn_loadout.swing_tier));
            rope.goal = rope.length;
        } else {
            // Gently reel up only if near ground to avoid scraping rooftops.
            let clearance = world.cast_ray(body, Vec3::NEG_Y, 3.0).map_or(99.0, |h| h.dist);
            if clearance < 1.8 {
                rope.length = (rope.length - 4.5 * dt).max(4.0);
            }
        }
        let next = body + v * dt;
        let out = next - rope.anchor;
        let mut to = next;
        if out.length() > rope.length {
            let n = out.normalize_or(Vec3::NEG_Y);
            to = rope.anchor + n * rope.length;
            // Remove outward radial velocity cleanly — keeps 100% of tangential speed!
            v -= n * v.dot(n).max(0.0);
        }
        v = v.clamp_length_max(AFTERBOOST_CAP);
        let step = (to - body) / dt.max(1e-4);
        self.vel = step;
        self.slide_move(world, dt);
        if (self.vel - step).length() < 1e-3 {
            self.vel = v;
        }
        self.rope = Some(rope);
        if self.vel.y <= 0.5
            && let Some((d, n)) = self.probe_ground(world, 0.04)
        {
            self.pos.y -= d - GAP;
            self.rope = None;
            self.grounded = true;
            self.ground_normal = n;
            self.vel.y = 0.0;
            self.enter(MoveState::Run);
        }
    }

    fn reborn_swing_release(&mut self, jumped: bool, _tune: &Tuning) {
        self.rope = None;
        self.forget(T::JumpPress);
        let fwd = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
        let spd = self.speed();
        let upswing = self.vel.y >= -1.0 && spd >= 14.0;
        let bonus_h = if upswing { 6.5 } else if jumped { 4.2 } else { 2.5 };
        let up_v = if upswing {
            self.vel.y.max(0.0) + 7.2
        } else if jumped {
            self.vel.y.max(0.0) + 5.0
        } else {
            self.vel.y.max(2.0)
        };
        let launch_spd = (spd + bonus_h).clamp(14.0, AFTERBOOST_CAP);
        self.vel = fwd * launch_spd + Vec3::Y * up_v.clamp(2.0, 16.5);
        self.left_cd = 0.28;
        self.left_cd_from = 0.28;
        self.reborn_flow = (self.reborn_flow + 0.24).min(1.0);
        // Arm Swing Gumpy chain & Afterboost timing window!
        self.reborn_upward_boost_t = 0.55;
        self.reborn_grapple_up_seen = true;
        self.reborn_wumpy_chain = self.reborn_wumpy_chain.max(1);
        self.open_afterboost(AfterboostSource::SwingBar);
        if jumped && upswing {
            self.trick(Trick::Gumpy);
        } else if launch_spd >= 16.0 {
            self.trick(Trick::TetherLaunch);
        }
        self.mark(T::Kick);
        self.leave_ground();
        self.events.push(MoveEvent::HookReleased);
        self.enter(MoveState::Air);
    }

    /// Grab a roof edge/balcony cleanly into Reborn Ledge Hang (hang, shimmy A/D, drop Ctrl/Shift, climb-up Space/W).
    pub(super) fn try_reborn_ledge_hang(&mut self, world: &impl CollisionWorld) -> bool {
        if !self.is_reborn()
            || self.grounded
            || self.path.is_some()
            || self.state == MoveState::LedgeHang
            || self.vel.y > 2.5
            || self.ago(T::Kick) < 0.20
        {
            return false;
        }
        let facing = look_flat(self.yaw);
        let Some(l) = self.probe_ledge(world, facing, 0.55, 2.35) else {
            return false;
        };
        let delta_y = l.top - self.pos.y;
        if !(1.15..=2.35).contains(&delta_y) {
            return false;
        }
        let stand_off = self.cap.radius + 0.10;
        let edge_pt = Vec3::new(self.pos.x, l.top, self.pos.z) - l.normal * (l.gap + self.cap.radius);
        self.let_loose();
        self.fall_over();
        self.grounded = false;
        self.grounded_time = 0.0;
        self.vel = Vec3::ZERO;
        self.pos = Vec3::new(edge_pt.x, l.top - 1.72, edge_pt.z) + l.normal * stand_off;
        self.ledge_hang = Some(LedgeHold { top: l.top, normal: l.normal, edge_point: edge_pt });
        self.wall = Some(Wall { normal: l.normal, offset: edge_pt.dot(l.normal) });
        self.forget(T::JumpPress);
        self.enter(MoveState::LedgeHang);
        self.trick(Trick::LedgeHang);
        true
    }

    /// Hang, shimmy left/right (`A`/`D`), drop (`Ctrl`/`Shift`), or fast climb-up (`Space`/`W`) into stride!
    pub(super) fn step_ledge_hang(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut h) = self.ledge_hang else {
            self.enter(MoveState::Air);
            return;
        };
        self.fall_peak = 0.0;
        let drop = (input.crouch || input.down) && self.state_t > 0.12;
        if drop {
            self.ledge_hang = None;
            self.wall = None;
            self.vel = h.normal * 1.4 - Vec3::Y * 1.5;
            self.mark(T::Kick);
            self.enter(MoveState::Air);
            return;
        }
        // Spring Hook: holding Space while ledge-hanging charges a spring-loaded upward launch!
        if self.reborn_loadout.primary == crate::loadout::RebornPrimary::SpringHook && input.jump {
            self.reborn_spring_hold += dt;
            if self.reborn_spring_hold >= 0.14 {
                self.reborn_spring_hold = 0.0;
                let fwd = -h.normal;
                self.pos = Vec3::new(h.edge_point.x, h.top + 0.15, h.edge_point.z) - h.normal * 0.55;
                self.vel = fwd * (9.5 + self.reborn_flow * 3.0) + Vec3::Y * 13.8;
                self.ledge_hang = None;
                self.wall = None;
                self.grounded = false;
                self.grounded_time = 0.0;
                self.forget(T::JumpPress);
                self.enter(MoveState::Air);
                self.events.push(MoveEvent::SpringHook);
                self.trick(Trick::SpringHookLaunch);
                self.open_afterboost(AfterboostSource::LedgeLaunch);
                return;
            }
            self.vel = Vec3::ZERO;
            return;
        }
        self.reborn_spring_hold = 0.0;
        let climb_up = (self.ago(T::JumpPress) < tune.buffer || input.wish.y > 0.4) && self.state_t > 0.08;
        if climb_up {
            let over = Vec3::new(h.edge_point.x, h.top + 0.06, h.edge_point.z) - h.normal * 0.85;
            let spot = if !world.overlaps(STAND, over) {
                over
            } else {
                Vec3::new(h.edge_point.x, h.top + 0.06, h.edge_point.z) - h.normal * 0.45
            };
            self.pos = spot;
            let fwd = -h.normal;
            self.vel = fwd * (7.2 + self.reborn_flow * 2.5);
            self.ledge_hang = None;
            self.wall = None;
            self.grounded = true;
            self.ground_normal = Vec3::Y;
            self.reborn_flow = (self.reborn_flow + 0.16).min(1.0);
            self.forget(T::JumpPress);
            self.enter(MoveState::Run);
            self.trick(Trick::FlowStride);
            self.open_afterboost(AfterboostSource::LedgeLaunch);
            return;
        }
        // Shimmy smoothly left/right along the ledge edge!
        if input.wish.x.abs() > 0.1 {
            let side = Vec3::new(h.normal.z, 0.0, -h.normal.x);
            let step = side * (input.wish.x * 2.6 * dt);
            let next_edge = h.edge_point + step;
            let next_pos = Vec3::new(next_edge.x, h.top - 1.72, next_edge.z) + h.normal * (self.cap.radius + 0.10);
            let has_floor = world.cast_ray(next_edge - h.normal * 0.35 + Vec3::Y * 0.5, Vec3::NEG_Y, 0.9).is_some();
            if has_floor && !world.overlaps(self.cap, next_pos) {
                h.edge_point = next_edge;
                self.pos = next_pos;
                self.ledge_hang = Some(h);
            }
        }
        self.vel = Vec3::ZERO;
    }

    /// Snappy directional Shift Dash burst (Shift / Charge key) usable on ground or midair.
    pub(super) fn try_reborn_dash(&mut self, wish: Vec3, tune: &Tuning) -> bool {
        if !self.is_reborn() || self.reborn_dash_cd > 0.0 || self.path.is_some() || self.state == MoveState::Dead {
            return false;
        }
        let dir = wish.try_normalize().unwrap_or_else(|| look_flat(self.yaw));
        let cur = self.speed();
        let target = (cur + 6.8).clamp(13.8, 22.5 + self.reborn_flow * 4.0);
        let boost_vy = if self.grounded { 0.0 } else { self.vel.y.max(1.8) };
        self.vel = dir * target + Vec3::Y * boost_vy;
        self.reborn_dash_cd = SHIFT_DASH_CD;
        self.reborn_flow = (self.reborn_flow + 0.25).min(1.0);
        self.mark(T::Kick);
        self.trick(Trick::ShiftDash);
        let _ = tune;
        true
    }

    /// Smooth weighty Flow acceleration while chaining movement in Reborn mode.
    pub(super) fn tick_reborn_flow(&mut self, wish: Vec3, dt: f32) {
        self.reborn_dash_cd = (self.reborn_dash_cd - dt).max(0.0);
        self.bar_cd = (self.bar_cd - dt).max(0.0);
        if !self.is_reborn() {
            return;
        }
        let spd = self.speed();
        if spd > 7.5 && (wish.length_squared() > 0.01 || !self.grounded) {
            // Smooth ramp into high-speed Flow as movement continues unbroken.
            let rate = if self.flow.chain >= 2 { 0.32 } else { 0.14 };
            self.reborn_flow = (self.reborn_flow + rate * dt).min(1.0);
        } else if spd < 3.5 && self.grounded {
            self.reborn_flow = (self.reborn_flow - 0.85 * dt).max(0.0);
        }
        // Apply Flow top-speed bonus smoothly on ground sprints.
        if self.grounded && self.state == MoveState::Run && wish.length_squared() > 0.1 {
            let flow_cap = 10.6 + self.reborn_flow * 4.4;
            if spd > 8.0 && spd < flow_cap {
                let gain = 4.2 * self.reborn_flow * dt;
                let dir = flat(self.vel).normalize_or(wish.normalize_or_zero());
                self.vel = dir * (spd + gain).min(flow_cap) + Vec3::Y * self.vel.y;
            }
        }
    }

    /// Grab any nearby horizontal Swing Bar while airborne.
    pub(super) fn try_swing_bar(&mut self, features: &Features) -> bool {
        if self.grounded || self.bar_cd > 0.0 || self.path.is_some() || self.state == MoveState::SwingBar || features.bars.is_empty() {
            return false;
        }
        let hands = self.anchor() + Vec3::Y * (self.eye_height() + 0.18);
        let Some((_, bar, grip)) = features.bar_near(hands, BAR_GRAB) else {
            return false;
        };
        // Forward direction is perpendicular to the horizontal bar axis, aligned with velocity/view.
        let perp = Vec3::new(-bar.axis.z, 0.0, bar.axis.x).normalize_or(Vec3::NEG_Z);
        let heading = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
        let forward = if heading.dot(perp) >= 0.0 { perp } else { -perp };
        let entry_speed = flat(self.vel).dot(forward).abs().max(self.speed()).max(9.0);

        // Compute initial pendulum angle from relative position to bar.
        let rel = self.pos - grip;
        let angle = rel.dot(forward).atan2((-rel.y).max(0.3)).clamp(-1.05, 0.35);
        let ang_vel = (entry_speed / BAR_HANG).clamp(4.4, 8.6);

        self.let_loose();
        self.fall_over();
        self.bar = Some(SwingHold { anchor: grip, forward, angle, ang_vel, entry_speed });
        self.reborn_flow = (self.reborn_flow + 0.20).min(1.0);
        self.enter(MoveState::SwingBar);
        self.trick(Trick::SwingBar);
        true
    }

    /// Pendulum swing on a horizontal Swing Bar; builds forward momentum automatically
    /// and launches cleanly across tower canyons on Space (Jump) or past forward apex.
    pub(super) fn step_swing_bar(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut h) = self.bar else {
            self.enter(MoveState::Air);
            return;
        };
        // Pump angular velocity through the bottom of the arc so swings always feel crisp & powerful.
        let gravity_acc = -9.8 / BAR_HANG * h.angle.sin();
        let pump = if h.angle < 0.75 { 6.2 } else { 1.5 };
        h.ang_vel = (h.ang_vel + (gravity_acc + pump) * dt).clamp(3.8, 9.8);
        h.angle += h.ang_vel * dt;

        // Place runner along the pendulum circle below the bar.
        let desired = h.anchor + h.forward * (BAR_HANG * h.angle.sin()) - Vec3::Y * (BAR_HANG * h.angle.cos());
        let step_v = (desired - self.pos) / dt.max(1e-4);
        self.vel = step_v;
        self.pos = desired;
        let fix = world.depenetrate(self.cap, self.pos);
        if fix != Vec3::ZERO {
            self.pos += fix.clamp_length_max(0.35);
        }
        self.bar = Some(h);

        let want_launch = self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.08;
        let auto_release = h.angle >= 1.12 || self.state_t > 0.85;
        let drop_off = input.crouch && self.state_t > 0.12;

        if drop_off {
            self.bar = None;
            self.bar_cd = BAR_COOLDOWN;
            self.vel = h.forward * (h.entry_speed * 0.5) - Vec3::Y * 2.0;
            self.enter(MoveState::Air);
            return;
        }

        if want_launch || auto_release {
            self.bar = None;
            self.bar_cd = BAR_COOLDOWN;
            self.forget(T::JumpPress);
            // Launch speed scales cleanly with swing momentum to clear huge skyscraper canyons!
            let fwd_spd = (h.entry_speed * 1.15 + 5.2 + self.reborn_flow * 2.5).clamp(14.5, 24.5);
            let up_vy = (8.8 + h.angle.clamp(0.0, 1.1) * 2.4).clamp(8.8, 11.4);
            self.vel = h.forward * fwd_spd + Vec3::Y * up_vy;
            self.reborn_flow = (self.reborn_flow + 0.25).min(1.0);
            self.mark(T::Jump);
            self.mark(T::Kick);
            self.enter(MoveState::Air);
            self.events.push(MoveEvent::Jump);
            self.trick(Trick::SwingLaunch);
            self.open_afterboost(AfterboostSource::SwingBar);
        }
    }

    /// Reborn curved-arc wallrun enhancement: smooth upward-then-downward parabolic arc,
    /// Wallrun Climb-Up onto roof crests, and extra grip/boost on Wallrun Billboards.
    pub(super) fn reborn_wallrun_boost(&mut self, world: &impl CollisionWorld, features: &Features, dt: f32) {
        if !self.is_reborn() {
            return;
        }
        if let Some(w) = self.run_wall {
            // Drifter Glove extends wallrun grip duration and holds a flatter parabolic arc.
            let drifter = self.reborn_loadout.glove == crate::loadout::RebornGlove::Drifter;
            let arc_time = if drifter { 0.78 } else { 0.55 };
            let arc_lift = if self.state_t < arc_time { if drifter { 13.0 } else { 11.5 } } else if drifter { 6.5 } else { 4.2 };
            self.vel.y = (self.vel.y + arc_lift * dt).min(if drifter { 5.2 } else { 4.8 });
            // Extra grip & flow on dedicated Wallrun Billboards!
            if features.billboard_near(self.pos + Vec3::Y * 0.9, w.normal) {
                self.vel.y = self.vel.y.max(0.8);
                if self.state_t < dt * 2.5 {
                    self.reborn_flow = (self.reborn_flow + 0.22).min(1.0);
                    self.trick(Trick::BillboardRun);
                }
            }
            // Capy upward momentum conversion + Zigzag (rapid W-S alternation trades horizontal for vertical height).
            if self.capy_active {
                self.vel.y = self.vel.y.clamp(4.5, 12.5);
                if self.zigzag_flips >= 2 {
                    let horiz = flat(self.vel);
                    let scaled = horiz * (1.0 - 0.85 * dt).max(0.75);
                    self.vel.x = scaled.x;
                    self.vel.z = scaled.z;
                    self.vel.y = (self.vel.y + 5.2 * dt).min(12.5);
                }
            }
            // Wallrun Climb-Up: if a roof ledge sits within reach above the wall, smoothly
            // stride/mantle up onto it preserving forward flow momentum!
            let along = flat(self.vel).normalize_or(look_flat(self.yaw));
            let into = (-w.normal * 0.65 + along * 0.75).normalize_or(along);
            if self.state_t > 0.16
                && let Some(ledge) = self.probe_ledge(world, into, 1.1, 2.2)
                && (0.35..2.05).contains(&(ledge.top - self.pos.y))
            {
                let keep = self.speed().max(10.5);
                if self.pull_up(world, ledge, keep) {
                    if let Some(p) = &mut self.path {
                        p.speed = [9.5, 9.0, 9.0];
                        p.exit = along * keep;
                    }
                    self.wall = None;
                    self.run_wall = None;
                    self.reborn_flow = (self.reborn_flow + 0.18).min(1.0);
                    self.trick(Trick::FlowStride);
                }
            }
        }
    }

    /// Reborn Slide Vault: sliding into a low rail/AC unit springs smoothly over it with flow!
    pub(super) fn try_reborn_slide_vault(&mut self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        if !self.is_reborn() || self.state != MoveState::Slide || self.ago(T::JumpPress) >= self.vault_buffer(tune) {
            return false;
        }
        let dir = flat(self.vel).normalize_or(look_flat(self.yaw));
        let keep = self.speed().max(11.0);
        let reach = 0.55 + keep * 0.16;
        let ok = self.try_vault(dir, world, tune)
            || self
                .probe_ledge(world, dir, reach, 1.45)
                .filter(|l| l.top - self.pos.y > 0.35)
                .is_some_and(|l| self.vault(world, l, tune));
        if ok {
            let was_ps = self.powerslide;
            let ps_peak = self.powerslide_peak;
            self.powerslide = false;
            self.powerslide_t = 0.0;
            if let Some(p) = &mut self.path {
                if was_ps {
                    // Powerslide Vault Redirect: keep full 1.5x burst redirected along view!
                    let redir = look_flat(self.yaw);
                    p.exit = redir * ps_peak.max(keep + 2.0);
                    self.trick(Trick::PowerslideCancel);
                } else {
                    p.exit = dir * (keep + 1.8);
                }
            }
            self.reborn_flow = (self.reborn_flow + 0.20).min(1.0);
            self.trick(Trick::SlideVault);
            return true;
        }
        false
    }

    /// Reborn Paraglider & Grappler Swing tuning adjustments.
    pub(super) fn reborn_glide_lift(&mut self, dt: f32) {
        if !self.is_reborn() || self.state != MoveState::Glide {
            return;
        }
        // Carry high horizontal entry momentum smoothly with low futuristic sink rate.
        let horiz = flat(self.vel);
        let spd = horiz.length();
        let target = spd.max(13.5 + self.reborn_flow * 2.5);
        let dir = horiz.try_normalize().unwrap_or_else(|| look_flat(self.yaw));
        let vy = self.vel.y.max(-1.45);
        self.vel = dir * (spd + (target - spd) * (4.0 * dt).min(1.0)) + Vec3::Y * vy;
        if self.state_t < dt * 2.0 {
            self.trick(Trick::Paraglide);
        }
    }

    // --- V11b 1:1 PARKOUR Reborn Movement Tech Suite -------------------------------------------

    /// Open the top-center Afterboost sweet-spot timing bar (`1.15x` speed boost).
    pub fn open_afterboost(&mut self, source: AfterboostSource) {
        self.afterboost = AfterboostState {
            active: true,
            elapsed: 0.0,
            duration: 0.54,
            sweet_start: 0.16,
            sweet_end: 0.36,
            grade: AfterboostGrade::None,
            result_t: 0.0,
            source,
        };
    }

    /// Snapshot for rendering the top-center Afterboost timing bar in `hud.rs`.
    pub fn afterboost_hud(&self) -> Option<AfterboostHud> {
        if !self.is_reborn() {
            return None;
        }
        let ab = &self.afterboost;
        if !ab.active && ab.result_t <= 0.0 {
            return None;
        }
        let dur = ab.duration.max(0.01);
        Some(AfterboostHud {
            progress: (ab.elapsed / dur).clamp(0.0, 1.0),
            sweet_start_norm: (ab.sweet_start / dur).clamp(0.0, 1.0),
            sweet_end_norm: (ab.sweet_end / dur).clamp(0.0, 1.0),
            grade: ab.grade,
            active: ab.active,
            source_label: ab.source.label(),
        })
    }

    /// Attempt to trigger Afterboost inside the active window.
    /// Returns `true` if the press was consumed by the Afterboost bar (Good OR Miss).
    pub(super) fn try_afterboost(&mut self) -> bool {
        if !self.afterboost.active || self.afterboost.elapsed < 0.04 {
            return false;
        }
        let ab = &mut self.afterboost;
        let good = ab.elapsed >= ab.sweet_start && ab.elapsed <= ab.sweet_end;
        ab.active = false;
        if good {
            ab.grade = AfterboostGrade::Good;
            ab.result_t = 0.50;
            let horiz = flat(self.vel);
            let spd = horiz.length().max(11.5);
            let next_spd = (spd * AFTERBOOST_MULT).min(AFTERBOOST_CAP);
            let dir = horiz.try_normalize().unwrap_or_else(|| look_flat(self.yaw));
            self.vel = dir * next_spd + Vec3::Y * self.vel.y;
            self.reborn_flow = (self.reborn_flow + 0.22).min(1.0);
            self.events.push(MoveEvent::Afterboost { good: true, speed: next_spd });
            self.trick(Trick::Afterboost);
        } else {
            ab.grade = AfterboostGrade::Miss;
            ab.result_t = 0.40;
            self.events.push(MoveEvent::Afterboost { good: false, speed: self.speed() });
        }
        self.forget(T::JumpPress);
        true
    }

    /// Start a Reborn Powerslide (`RMB + Shift` -> `1.5x` speed burst with steep flat-ground decay).
    pub(super) fn start_powerslide(&mut self, tune: &Tuning) {
        let base_spd = self.speed().max(tune.run_speed);
        let peak = (base_spd * 1.50).clamp(15.5, 29.0);
        let dir = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
        self.vel = dir * peak + Vec3::Y * self.vel.y;
        self.powerslide = true;
        self.powerslide_t = 0.0;
        self.powerslide_peak = peak;
        self.slide_cd = 0.65;
        self.cap = LOW;
        self.reborn_flow = (self.reborn_flow + 0.24).min(1.0);
        self.enter(MoveState::Slide);
        self.trick(Trick::Powerslide);
    }

    /// Sliding off a ledge during Powerslide locks full peak speed & opens the Afterboost window!
    pub(super) fn reborn_powerslide_ledge_cancel(&mut self) {
        let dir = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
        let keep = self.powerslide_peak.max(self.speed());
        self.vel = dir * keep + Vec3::Y * self.vel.y.max(0.0);
        self.powerslide = false;
        self.powerslide_t = 0.0;
        self.powerslide_coyote = 0.22;
        self.reborn_cse_t = 0.45;
        self.open_afterboost(AfterboostSource::PowerslideCancel);
        self.trick(Trick::PowerslideCancel);
    }

    /// Called once per tick in Reborn to advance tech timers, Zigzag alternation, Dropkick & pools.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn tick_reborn_tech(
        &mut self,
        input: &MoveInput,
        _wish: Vec3,
        _jump_press: bool,
        _down_press: bool,
        _world: &impl CollisionWorld,
        features: &Features,
        dt: f32,
    ) {
        if !self.is_reborn() {
            return;
        }
        self.rmb_was = input.rmb;

        // Advance Afterboost timing window.
        if self.afterboost.active {
            self.afterboost.elapsed += dt;
            if self.afterboost.elapsed >= self.afterboost.duration {
                self.afterboost.active = false;
                self.afterboost.grade = AfterboostGrade::Miss;
                self.afterboost.result_t = 0.25;
            }
        } else if self.afterboost.result_t > 0.0 {
            self.afterboost.result_t = (self.afterboost.result_t - dt).max(0.0);
        }

        // Advance tech timers.
        self.powerslide_coyote = (self.powerslide_coyote - dt).max(0.0);
        self.reborn_cse_t = (self.reborn_cse_t - dt).max(0.0);
        self.coil_trimp_t = (self.coil_trimp_t - dt).max(0.0);
        if self.coil_trimp_t <= 0.0 && self.grounded {
            self.coil_trimp_stack = 0;
        }
        self.reborn_upward_boost_t = (self.reborn_upward_boost_t - dt).max(0.0);
        self.mumpy_window_t = (self.mumpy_window_t - dt).max(0.0);
        self.boing_t = (self.boing_t - dt).max(0.0);
        self.last_wr_end_t = (self.last_wr_end_t + dt).min(100.0);
        self.wr_jump_t = (self.wr_jump_t - dt).max(0.0);
        self.dropkick_cd = (self.dropkick_cd - dt).max(0.0);
        if self.dropkick_t > 0.0 {
            self.dropkick_t = (self.dropkick_t - dt).max(0.0);
            if self.dropkick_t <= 0.0 && self.state == MoveState::Dropkick {
                self.enter(MoveState::Air);
            }
        }
        self.zigzag_t = (self.zigzag_t - dt).max(0.0);
        if self.zigzag_t <= 0.0 {
            self.zigzag_flips = 0;
        }

        // Track Powerslide duration & CSE exit window.
        if self.powerslide {
            if self.state == MoveState::Slide && self.grounded {
                self.powerslide_t += dt;
            } else if self.grounded {
                self.powerslide = false;
                self.powerslide_t = 0.0;
                self.reborn_cse_t = 0.45;
            }
        }

        // Track W-S alternation during Capy wallrun for Zigzag!
        if self.capy_active && self.state.is_wallrun() {
            let sign = if input.wish.y > 0.3 { 1i8 } else if input.wish.y < -0.3 { -1i8 } else { 0i8 };
            if sign != 0 && sign != self.zigzag_last_y {
                if self.zigzag_last_y != 0 {
                    self.zigzag_flips = self.zigzag_flips.saturating_add(1);
                    self.zigzag_t = 0.45;
                    if self.zigzag_flips == 2 {
                        self.trick(Trick::Zigzag);
                    }
                }
                self.zigzag_last_y = sign;
            }
        }

        // Reset per-airtime chains on solid ground.
        if self.grounded {
            self.spare_runs = [self.reborn_wallrun_limit().saturating_sub(1); 2];
            self.reborn_wumpy_chain = 0;
            self.reborn_grapple_down_seen = false;
            self.reborn_grapple_up_seen = false;
            self.reborn_air_wallruns = 0;
            self.reborn_air_grapples = 0;
            self.reborn_coyote_grapple_ok = true;
            self.reborn_clutch_used = false;
            self.capy_active = false;
            self.zigzag_last_y = 0;
            self.wr_jump_t = 0.0;
            self.wr_coiled = false;
            self.dropkick_t = 0.0;
            if self.last_wr_end_t > 0.5 {
                self.last_wr_normal = None;
            }
        }

        // Midair water-pool detection (catches deep dives directly into rooftop swimming pools).
        if !self.grounded && self.vel.y < -3.0 && features.pool_at(self.pos).is_some() {
            self.reborn_pool_splash();
        }
    }

    /// Ground-only Reborn tech: Sidestep (`RMB + A/D + Jump`) and Powerslide cancel jump.
    pub(super) fn try_reborn_ground_tech(
        &mut self,
        input: &MoveInput,
        jump_press: bool,
        world: &impl CollisionWorld,
        _tune: &Tuning,
    ) -> bool {
        if !jump_press {
            return false;
        }
        // Afterboost check right after landing from a vault/ledge launch!
        if self.afterboost.active && self.afterboost.elapsed >= 0.08 && self.try_afterboost() {
            return true;
        }
        // Sidestep: timed RMB + A/D + Jump lateral speed burst!
        if (input.rmb || input.charge) && input.wish.x.abs() > 0.5 && self.state != MoveState::Dead {
            let f = look_flat(self.yaw);
            let right = Vec3::new(-f.z, 0.0, f.x);
            let dir = right * input.wish.x.signum();
            let spd = (self.speed() + 4.8).clamp(14.5, 18.5);
            self.powerslide = false;
            self.set_stance(world, false);
            self.vel = dir * spd + Vec3::Y * 4.6;
            self.leave_ground();
            self.reborn_flow = (self.reborn_flow + 0.20).min(1.0);
            self.open_afterboost(AfterboostSource::Sidestep);
            self.trick(Trick::Sidestep);
            return true;
        }
        // Jumping out of a ground Powerslide cancels it into air momentum with Afterboost!
        if self.powerslide && self.set_stance(world, false) {
            let dir = look_flat(self.yaw);
            let spd = self.powerslide_peak.max(self.speed());
            self.powerslide = false;
            self.powerslide_t = 0.0;
            self.reborn_cse_t = 0.45;
            self.vel = dir * spd + Vec3::Y * 7.8;
            self.leave_ground();
            self.open_afterboost(AfterboostSource::PowerslideCancel);
            self.trick(Trick::PowerslideCancel);
            return true;
        }
        false
    }

    /// Air-only Reborn tech: Dropkick, Wallrun Dive, Wumpy/Gumpy/Mumpy, Boing, and Afterboost.
    pub(super) fn try_reborn_air_tech(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
    ) -> bool {
        let jump_press = self.ago(T::JumpPress) < tune.buffer;
        let crouch_press = self.ago(T::CrouchPress) < tune.buffer;

        // 1. Diving out of a Wallrun (`Wallrun -> Jump -> [optional Coil] -> Dive`)!
        if crouch_press && self.wr_jump_t > 0.0 && !self.diving {
            let fwd = look_flat(self.yaw);
            let bonus = if self.wr_coiled { 4.6 } else { 3.2 };
            let spd = (self.speed() + bonus).min(AFTERBOOST_CAP);
            self.vel = fwd * spd + Vec3::Y * self.vel.y.max(-2.5);
            self.wr_jump_t = 0.0;
            self.diving = true;
            self.dived_from = Some((self.pos.y, self.vel.y));
            self.mark(T::Dived);
            self.enter(MoveState::Dive);
            self.events.push(MoveEvent::Dive);
            self.trick(Trick::WallrunDive);
            return true;
        }

        // 3. Wumpy / Gumpy / God Gumpy / Mumpy (upward-velocity Long Jump momentum stacking)!
        //    If the runner just Boinged and is right beside a side wall, let `try_wallrun` catch
        //    the wall for **Capy** instead of consuming Space into Wumpy!
        let facing = look_flat(self.yaw);
        let right = Vec3::new(-facing.z, 0.0, facing.x);
        let beside_wall_for_capy = self.boing_t > 0.0
            && (self.wall_ahead(world, right, 0.75).is_some() || self.wall_ahead(world, -right, 0.75).is_some());
        if jump_press && self.vel.y > 0.8 && input.wish.y > 0.2 && !beside_wall_for_capy {
            if self.mumpy_window_t > 0.0 {
                let fwd = look_flat(self.yaw);
                let spd = (self.speed() + 6.2).clamp(17.5, AFTERBOOST_CAP);
                self.vel = fwd * spd + Vec3::Y * (self.vel.y + 4.4).min(16.5);
                self.mumpy_window_t = 0.0;
                self.forget(T::JumpPress);
                self.open_afterboost(AfterboostSource::Wumpy);
                self.trick(Trick::Mumpy);
                return true;
            }
            if self.reborn_wumpy_chain >= 1 && self.reborn_grapple_up_seen {
                let is_god = self.reborn_grapple_down_seen;
                let fwd = look_flat(self.yaw);
                let add_h = if is_god { 6.8 } else { 5.0 };
                let add_v = if is_god { 4.6 } else { 3.6 };
                let spd = (self.speed() + add_h).clamp(if is_god { 19.0 } else { 17.0 }, AFTERBOOST_CAP);
                self.vel = fwd * spd + Vec3::Y * (self.vel.y + add_v).min(if is_god { 17.5 } else { 16.0 });
                self.reborn_grapple_up_seen = false;
                if is_god {
                    self.reborn_grapple_down_seen = false;
                    self.trick(Trick::GodGumpy);
                } else {
                    self.trick(Trick::Gumpy);
                }
                self.forget(T::JumpPress);
                self.open_afterboost(AfterboostSource::Wumpy);
                return true;
            }
            if self.reborn_upward_boost_t > 0.0 {
                let fwd = look_flat(self.yaw);
                let spd = (self.speed() + 5.5).clamp(16.5, AFTERBOOST_CAP);
                self.vel = fwd * spd + Vec3::Y * (self.vel.y + 4.0).min(15.5);
                self.reborn_upward_boost_t = 0.0;
                self.reborn_wumpy_chain = self.reborn_wumpy_chain.saturating_add(1);
                self.forget(T::JumpPress);
                self.open_afterboost(AfterboostSource::Wumpy);
                self.trick(Trick::Wumpy);
                return true;
            }
        }

        // 4. Afterboost timing bar (`Space` inside sweet spot awards instant `1.15x` boost)!
        if jump_press && !beside_wall_for_capy && self.afterboost.active && self.afterboost.elapsed >= 0.06 && self.try_afterboost() {
            return true;
        }

        // 5. Boing (Wallbounce): tap Space near a wall while facing/approaching it.
        if jump_press && self.ago(T::Jump) > 0.06 && self.boing_t <= 0.0 && self.state != MoveState::WallClimb && !self.state.is_wallrun() {
            let facing = look_flat(self.yaw);
            if let Some(hit) = self.wall_ahead(world, facing, 0.75) {
                let n = flat(hit.normal).normalize_or(-facing);
                if n.dot(facing) < -0.25 {
                    let spd = self.speed().max(11.5);
                    let boost = self.reborn_wallboost_scale();
                    self.vel = n * 6.5 + facing * (spd * 0.65) + Vec3::Y * (8.4 * boost);
                    self.boing_t = 0.55;
                    self.reborn_upward_boost_t = 0.45;
                    self.reborn_wumpy_chain = self.reborn_wumpy_chain.max(1);
                    self.fall_peak = 0.0;
                    self.forget(T::JumpPress);
                    self.mark(T::Kick);
                    self.reborn_flow = (self.reborn_flow + 0.16).min(1.0);
                    self.open_afterboost(AfterboostSource::Boing);
                    self.trick(Trick::Boing);
                    let _ = features;
                    return true;
                }
            }
        }
        false
    }

    pub(super) fn reborn_on_wall_boost(&mut self) {
        self.reborn_upward_boost_t = 0.45;
        self.reborn_wumpy_chain = self.reborn_wumpy_chain.max(1);
    }

    pub(super) fn reborn_on_grapple_aim(&mut self, aim: Vec3) {
        if aim.y < -0.25 {
            self.reborn_grapple_down_seen = true;
        } else if aim.y > 0.20 || self.vel.y > 0.8 {
            self.reborn_grapple_up_seen = true;
            self.reborn_wumpy_chain = self.reborn_wumpy_chain.max(1);
        }
    }

    pub(super) fn reborn_on_wallrun_start(&mut self, normal: Vec3) {
        self.reborn_air_wallruns = self.reborn_air_wallruns.saturating_add(1);
        // Capy: Boing -> Wallrun converts horizontal speed into strong upward velocity!
        if self.boing_t > 0.0 {
            self.boing_t = 0.0;
            self.capy_active = true;
            self.zigzag_last_y = 0;
            self.zigzag_flips = 0;
            let spd = self.speed();
            self.vel.y = self.vel.y.clamp(4.5 + spd * 0.28, 11.5);
            self.trick(Trick::Capy);
        }
        // Cornercut: two rapid wallruns around a 90° building corner!
        if let Some(prev_n) = self.last_wr_normal
            && self.last_wr_end_t <= 0.50
            && prev_n.dot(normal).abs() < 0.35
        {
            let along = flat(self.vel).normalize_or(look_flat(self.yaw));
            self.vel = along * (self.speed() + 3.0).min(AFTERBOOST_CAP) + Vec3::Y * self.vel.y.max(0.5);
            self.trick(Trick::Cornercut);
        }
    }

    pub(super) fn reborn_on_wallrun_exit(&mut self, normal: Vec3, jumped: bool) {
        self.last_wr_normal = Some(normal);
        self.last_wr_end_t = 0.0;
        self.capy_active = false;
        if jumped {
            self.wr_jump_t = 0.65;
            self.wr_coiled = false;
        }
    }

    pub(super) fn reborn_on_coil(&mut self, is_cse: bool) {
        if self.wr_jump_t > 0.0 {
            self.wr_coiled = true;
        }
        if is_cse {
            // Coil Slide Ending: allows midair Coil even while falling!
            let fwd = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
            self.vel = fwd * (self.speed() + 1.8).min(AFTERBOOST_CAP) + Vec3::Y * self.vel.y.max(3.6);
            self.reborn_cse_t = 0.0;
            self.trick(Trick::CoilSlideEnd);
        }
        // Rhythmic flat-ground Coil Trimp stacking!
        if self.coil_trimp_t > 0.0 || is_cse {
            self.coil_trimp_stack = self.coil_trimp_stack.saturating_add(1).min(5);
            let fwd = flat(self.vel).try_normalize().unwrap_or_else(|| look_flat(self.yaw));
            let bonus = 0.9 * self.coil_trimp_stack as f32;
            self.vel = fwd * (self.speed() + bonus).min(AFTERBOOST_CAP) + Vec3::Y * self.vel.y;
            self.trick(Trick::CoilTrimp);
        }
        self.coil_trimp_t = 0.70;
    }

    pub(super) fn reborn_on_path_end(&mut self, kind: PathKind) {
        if matches!(kind, PathKind::Vault(_) | PathKind::Pull) {
            self.open_afterboost(AfterboostSource::Vault);
        }
    }

    /// Safe landing inside a rooftop architectural swimming pool — cancels all fall damage!
    pub(super) fn reborn_pool_splash(&mut self) {
        let spot = self.pos;
        self.fall_peak = 0.0;
        self.pending = None;
        self.hook_debt = false;
        self.dive = None;
        self.diving = false;
        self.vel.x *= 0.78;
        self.vel.z *= 0.78;
        self.vel.y = 0.0;
        self.grounded = true;
        self.ground_normal = Vec3::Y;
        self.enter(MoveState::Run);
        self.events.push(MoveEvent::PoolSplash(spot));
        self.trick(Trick::PoolDive);
    }
}
