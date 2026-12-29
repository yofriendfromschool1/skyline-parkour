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

    /// Pure Reborn 4-item kit handler (`E` Grappler, `R` Aero-Wing, `V` Mag-Grip, `X` Surge).
    /// Replaces ALL Legacy 5-slot gear hooks when `GameMode::Reborn` is active.
    pub(super) fn step_reborn_gear(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
        dt: f32,
    ) {
        let left_press = input.left && !self.left_was;
        let back_press = input.back && !self.back_was;
        let leg_press = input.leg && !self.leg_was;
        let hip_press = input.hip && !self.hip_was;
        self.left_was = input.left;
        self.right_was = input.right;
        self.back_was = input.back;
        self.leg_was = input.leg;
        self.hip_was = input.hip;

        self.left_cd = (self.left_cd - dt).max(0.0);
        self.back_cd = (self.back_cd - dt).max(0.0);
        self.reborn_surge_cd = (self.reborn_surge_cd - dt).max(0.0);
        self.reborn_surge_t = (self.reborn_surge_t - dt).max(0.0);
        self.overdrive = 0.0;

        // Aero-Wing energy refills smoothly on solid ground.
        let fill = self.glide_refill.min(2.2 * dt);
        self.glide_refill -= fill;
        self.glide_fuel = (self.glide_fuel + fill).min(1.0);
        if self.grounded {
            self.glide_fuel = (self.glide_fuel + 0.35 * dt).min(1.0);
        }

        // E -> Reborn Grappler (weighty pendulum swing off overhead anchors OR pull-launch to ledges).
        if left_press && self.reborn_loadout.grappler {
            self.use_reborn_grappler(world, features, tune);
        }

        // R -> Reborn Aero-Wing (momentum glider, 12 s fuel, flare landing, zero camera roll).
        if back_press && self.reborn_loadout.aero_wing {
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

        // V -> Reborn Mag-Grip / Rail Assist toggle (+30% zipline speed & +35% wallrun grip).
        if leg_press && self.reborn_loadout.mag_grip {
            self.reborn_mag_grip_on = !self.reborn_mag_grip_on;
            self.events.push(MoveEvent::RebornMagGrip(self.reborn_mag_grip_on));
            if self.reborn_mag_grip_on {
                self.trick(Trick::RebornMagGrip);
            }
        }

        // X -> Reborn Adrenaline Surge (+35 HP, refill Shift Dash, +50% Aero-Wing, +0.45 Flow).
        if hip_press && self.reborn_loadout.surge && self.reborn_surge_cd <= 0.0 && self.state != MoveState::Dead {
            self.reborn_surge_cd = REBORN_SURGE_CD;
            self.reborn_surge_t = REBORN_SURGE_DUR;
            self.reborn_dash_cd = 0.0;
            self.health = (self.health + 35.0).min(100.0);
            self.vigor = 1.0;
            self.glide_fuel = (self.glide_fuel + 0.50).min(1.0);
            self.reborn_flow = (self.reborn_flow + 0.45).min(1.0);
            self.events.push(MoveEvent::RebornSurge);
            self.trick(Trick::RebornSurge);
        }
    }

    fn use_reborn_grappler(&mut self, world: &impl CollisionWorld, features: &Features, tune: &Tuning) {
        if self.left_cd > 0.0 || self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        if self.state == MoveState::Tether {
            self.rope = None;
            let boost = look_flat(self.yaw) * 4.5 + Vec3::Y * 4.0;
            self.vel += boost;
            self.left_cd = 0.85;
            self.left_cd_from = 0.85;
            self.enter(MoveState::Air);
            return;
        }
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let aim = look_dir(self.yaw, self.pitch);

        // 1. Prefer real physical pendulum swing off overhead anchor points (up to 38 m).
        let anchor = features
            .anchors
            .iter()
            .copied()
            .filter(|a| {
                let to = *a - eye;
                let d = to.length();
                d > 3.5 && d <= 38.0 && a.y > self.pos.y + 1.5 && to.normalize_or_zero().dot(aim) > 0.35
            })
            .min_by(|a, b| {
                let da = (*a - eye).normalize_or_zero().dot(aim);
                let db = (*b - eye).normalize_or_zero().dot(aim);
                db.total_cmp(&da)
            });

        if let Some(spot) = anchor {
            let len = (spot - self.pos).length().clamp(4.0, 32.0);
            self.let_loose();
            self.fall_over();
            self.rope = Some(Rope::anchor(spot, len));
            self.left_cd = 0.6;
            self.left_cd_from = 0.6;
            self.reborn_flow = (self.reborn_flow + 0.22).min(1.0);
            self.events.push(MoveEvent::Roped(spot));
            self.enter(MoveState::Tether);
            self.trick(Trick::RebornGrapple);
            return;
        }

        // 2. Fallback: controlled Reborn grapple pull-launch onto a distant roof ledge/wall (up to 28 m).
        if let Some(hit) = world.cast_ray(eye, aim, 28.0)
            && hit.dist >= 3.0
        {
            self.let_loose();
            self.fall_over();
            let to = (hit.point - self.pos).normalize_or(aim);
            let pull_spd = (self.speed() + 6.5).clamp(14.5, 22.0);
            self.vel = to * pull_spd + Vec3::Y * 5.2;
            self.grounded = false;
            self.grounded_time = 0.0;
            self.left_cd = 1.4;
            self.left_cd_from = 1.4;
            self.reborn_flow = (self.reborn_flow + 0.18).min(1.0);
            self.events.push(MoveEvent::HookFired(hit.point));
            self.enter(MoveState::Air);
            self.trick(Trick::RebornGrapple);
        } else {
            let _ = tune;
            self.events.push(MoveEvent::GearDenied);
        }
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
        }
    }

    /// Reborn curved-arc wallrun enhancement: smooth upward-then-downward parabolic arc,
    /// Wallrun Climb-Up onto roof crests, and extra grip/boost on Wallrun Billboards.
    pub(super) fn reborn_wallrun_boost(&mut self, world: &impl CollisionWorld, features: &Features, dt: f32) {
        if !self.is_reborn() {
            return;
        }
        if let Some(w) = self.run_wall {
            // Mag-Grip extends wallrun grip duration and holds a flatter parabolic arc.
            let mag = self.reborn_loadout.mag_grip && self.reborn_mag_grip_on;
            let arc_time = if mag { 0.78 } else { 0.55 };
            let arc_lift = if self.state_t < arc_time { if mag { 13.0 } else { 11.5 } } else if mag { 6.5 } else { 4.2 };
            self.vel.y = (self.vel.y + arc_lift * dt).min(if mag { 5.2 } else { 4.8 });
            // Extra grip & flow on dedicated Wallrun Billboards!
            if features.billboard_near(self.pos + Vec3::Y * 0.9, w.normal) {
                self.vel.y = self.vel.y.max(0.8);
                if self.state_t < dt * 2.5 {
                    self.reborn_flow = (self.reborn_flow + 0.22).min(1.0);
                    self.trick(Trick::BillboardRun);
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
            if let Some(p) = &mut self.path {
                p.exit = dir * (keep + 1.8);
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

    /// Reborn Grappler Swing: active forward yank boost while swinging on a canyon anchor.
    pub(super) fn reborn_tether_yank(&mut self, input: &MoveInput, dt: f32) {
        if !self.is_reborn() || self.state != MoveState::Tether {
            return;
        }
        if input.wish.y > 0.1 {
            let fwd = look_flat(self.yaw);
            self.vel += fwd * (11.0 * dt);
        }
        if self.state_t < dt * 2.0 {
            self.reborn_flow = (self.reborn_flow + 0.20).min(1.0);
            self.trick(Trick::RebornGrapple);
        }
    }
}
