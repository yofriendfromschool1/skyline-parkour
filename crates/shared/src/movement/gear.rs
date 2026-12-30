//! Equipment in motion: mag rail, winch grappler, clamp gauntlet, glider,
//! overdrive belt and shock boots.

use super::*;
use crate::loadout::{Active, Outfit};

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
    /// A wall beside the left or right arm: whether that arm still has its run.
    pub sides: [Option<bool>; 2],
    /// An edge that can be grabbed or vaulted.
    pub ledge: bool,
    /// Distance to something the winch can hold.
    pub target: Option<f32>,
    /// The rail or clamp would find a wall.
    pub grip: bool,
    /// An anchor spot a rope would reach.
    pub anchor: Option<Vec3>,
    /// World-space grapple target point for the 3D-projected Reborn target-lock reticle.
    pub lock_point: Option<Vec3>,
    /// A cable the arm key would take hold of.
    pub line: bool,
    /// The door at hand, and whether it stands open.
    pub door: Option<(usize, bool)>,
}

/// Aimed from this to this far below level (three to forty degrees), the yank turns a fall
/// into speed. Anything flatter leaves it a fall, and anything steeper leads into the
/// ground.
const HOOK_TURNS: std::ops::RangeInclusive<f32> = -0.64..=-0.05;
/// The winch takes the edge of a roof when it was aimed this little below it.
const HOOK_LIP: f32 = 1.1;

/// How far round the body is, `since` seconds after a discharge threw it off a
/// wall: one full turn, fast at first, over in under half a second.
pub fn mag_spin(since: f32) -> f32 {
    let k = (since / 0.45).clamp(0.0, 1.0);
    if k < 1.0 { (1.0 - (1.0 - k).powi(3)) * std::f32::consts::TAU } else { 0.0 }
}

fn right_of(f: Vec3) -> Vec3 {
    Vec3::new(-f.z, 0.0, f.x)
}

impl PlayerSim {
    /// The body's own turn off a wall right now, away from it. The view stays put.
    pub fn spin(&self) -> f32 {
        mag_spin(self.ago(T::Mag)) * if self.mag_from.2 > 0.0 { 1.0 } else { -1.0 }
    }

    /// Share of the stim's gauge that is gone, while it is in.
    pub fn stim_used(&self, tune: &Tuning) -> Option<f32> {
        (self.overdrive > 0.0).then(|| 1.0 - self.overdrive / tune.overdrive_time)
    }

    /// Loadout and live effects, for other players and the viewmodel.
    pub fn outfit(&self, level: u32) -> Outfit {
        Outfit {
            loadout: self.loadout,
            level: level.min(255) as u8,
            active: Active {
                gliding: self.flying() || self.deck.is_some(),
                overdrive: self.overdrive > 0.0,
                scoped: self.scoped,
                phasing: self.auto_phase,
                uncapped: self.uncapped,
                speeding: self.vault_style == VaultMode::Speed,
                left: self.counts.left % 4,
                back: self.counts.back % 4,
                leg: self.counts.leg % 4,
                hip: self.counts.hip % 4,
                right: self.counts.right % 4,
            },
        }
    }

    /// 0 ready, 1 just used: for the gear indicators.
    pub fn left_cooldown(&self) -> f32 {
        (self.left_cd / self.left_cd_from).clamp(0.0, 1.0)
    }

    /// Everything that has a number of midair uses gets them back: on the ground, on
    /// a pad or a cable, or by a reset.
    pub(super) fn reload(&mut self) {
        self.grapple_air_ammo = HOOK_AIR;
        self.axe_ammo = AXE_AIR;
        self.pierce_ready = true;
        self.upshift_ready = true;
    }

    pub(super) fn wait_left(&mut self, secs: f32) {
        (self.left_cd, self.left_cd_from) = (secs, secs);
    }
    pub(super) fn wait_back(&mut self, secs: f32) {
        (self.back_cd, self.back_cd_from) = (secs, secs);
    }

    /// Charge left in the back gear, 0 to 1.
    pub fn back_charge(&self, tune: &Tuning) -> f32 {
        match self.loadout.back {
            BackGear::Glider | BackGear::Wingsuit => self.glide_fuel,
            BackGear::Resetter if self.reset_used => 0.0,
            BackGear::Overdrive if self.overdrive > 0.0 => self.overdrive / tune.overdrive_time,
            BackGear::Overdrive | BackGear::Sword => 1.0 - self.back_cd / self.back_cd_from,
            _ => 1.0,
        }
    }

    pub(super) fn step_gear(&mut self, input: &MoveInput, world: &impl CollisionWorld, features: &Features, tune: &Tuning, dt: f32) {
        if self.is_reborn() {
            self.step_reborn_gear(input, world, features, tune, dt);
            return;
        }
        let left_press = input.left && !self.left_was;
        let right_press = input.right && !self.right_was;
        self.right_was = input.right;
        let back_press = input.back && !self.back_was;
        self.left_was = input.left;
        self.back_was = input.back;
        self.left_cd = (self.left_cd - dt).max(0.0);
        self.back_cd = (self.back_cd - dt).max(0.0);
        // What a vault gave back flows in, for the eye to see.
        let fill = self.glide_refill.min(2.2 * dt);
        self.glide_refill -= fill;
        self.glide_fuel = (self.glide_fuel + fill).min(1.0);
        if self.grounded {
            self.glide_fuel = (self.glide_fuel + 0.3 * dt).min(1.0);
            self.reset_used = false;
            self.jet_used = false;
        }
        self.step_kit(input, world, tune, dt);
        self.step_hip(input, world, tune, dt);
        // The hook on the right arm has a key of its own and leaves the other arm's alone.
        if right_press && self.perks.anchor {
            self.right_arm(world, features, tune);
        }
        // What is close at hand comes first: a rope to let go of, a pole to set, an
        // anchor spot, a cable. Only then the tool on the arm.
        if left_press && !self.interact(world, features, tune) {
            self.mark(T::LeftPress);
            match self.loadout.left {
                LeftGear::None | LeftGear::Tether => {}
                LeftGear::IceAxe => self.throw_axe(world, tune),
                LeftGear::Redirector => self.pierce(tune),
                LeftGear::MagRail => self.use_mag(input, world, tune),
                LeftGear::Grappler => self.fire_hook(input.down, world, features, tune),
                LeftGear::Pulse => self.pulse(world, tune),
                // On a wallrun it switches how the hold works; elsewhere it holds.
                LeftGear::Clamp if self.state.is_wallrun() => {
                    self.powergrip = !self.powergrip;
                    self.events.push(MoveEvent::Powergrip(self.powergrip));
                }
                LeftGear::Clamp => self.use_clamp(world),
            }
        }
        // Gear then jump, in one motion: the dash version.
        if self.dash_ready && self.ago(T::JumpPress) < tune.buffer && self.ago(T::Mag) < tune.mag_link && self.state.is_air() && !self.slj_waits(world) {
            self.mag_dash(tune, false);
        }
        if self.loadout.back != BackGear::Overdrive {
            self.overdrive = 0.0;
        }
        match self.loadout.back {
            BackGear::Glider if back_press => self.toggle_glider(tune),
            BackGear::Overdrive => self.step_stim(back_press, tune, dt),
            BackGear::Wingsuit if back_press => self.toggle_wingsuit(world, tune),
            BackGear::Resetter if back_press => self.reset_charges(tune),
            BackGear::Springs if back_press => self.drop_spring(world),
            BackGear::ZipPack if back_press => self.set_pole(world, tune),
            BackGear::Sword => self.step_sword(input, back_press, world, tune, dt),
            BackGear::Deck if back_press => self.toggle_deck(),
            BackGear::Uncapper if back_press => self.toggle_cap(),
            BackGear::RocketLauncher if back_press => self.fire_rocket(world, tune),
            _ => {}
        }
    }

    /// Nearest wall within arm's reach, and whether it is right (+1) or left (-1).
    pub(super) fn grip_wall(&self, world: &impl CollisionWorld, reach: f32) -> Option<(Wall, f32)> {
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
        // On a left-hand wall the rail can simply hold. Down pressed just now is the timing
        // of a bounce instead.
        if self.state == MoveState::WallrunL || (input.down && side < -0.35 && self.ago(T::DownPress) > 0.35) {
            let run = (self.state == MoveState::WallrunL).then_some((0, self.state_t, self.speed()));
            self.start_grip(wall, run);
            self.trick(Trick::RailHang);
            return;
        }
        // A hard fall has to be timed with Down. Past the limit the coils give up,
        // unless a wallrun follows at once.
        let fall = self.honest_fall(-self.vel.y, tune);
        if fall > tune.mag_limit || (fall > tune.hard_fall && self.ago(T::DownPress) > 0.35) {
            if fall > tune.mag_limit {
                self.mark(T::MagBlocked);
            }
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        let facing = look_flat(self.yaw);
        let n = wall.normal;
        let away = facing.dot(n);
        let speed = self.speed();
        // Level and along the wall: hard out from it. The further up the view, the
        // more of it goes there. Whatever ran along the wall keeps running.
        let up = (self.pitch / 50f32.to_radians()).clamp(0.0, 1.0);
        let push = tune.mag_out + (tune.mag_out_up - tune.mag_out) * up;
        // Looking away from it a little further, but never across the street: near enough
        // to turn round and have the wall again.
        let level = if away > 0.5 {
            facing * (push + speed * 0.15)
        } else if away > -0.75 {
            (facing - n * away).normalize_or_zero() * speed.max(8.0) + n * push
        } else {
            n * push
        };
        let mut vy = tune.mag_vy + (tune.mag_vy_up - tune.mag_vy) * up;
        let trick = if self.ago(T::Wcb) < 0.8 {
            vy += 4.2;
            Trick::MagBoost
        } else if self.ago(T::Slj) < 0.8 {
            vy += 4.8 + self.vel.y.max(0.0) * 0.35;
            Trick::MagJump
        } else {
            Trick::MagBounce
        };
        self.mag_from = (speed, wall, side);
        self.vel = level + Vec3::Y * vy;
        self.off_wall();
        self.wait_left(tune.mag_cd);
        self.dash_ready = true;
        self.mark(T::Mag);
        self.counts.left = self.counts.left.wrapping_add(1);
        self.events.push(MoveEvent::Spark(self.pos + Vec3::Y - n * self.cap.radius));
        self.trick(trick);
    }

    /// What is in reach right now, for the crosshair.
    pub fn senses(&self, world: &impl CollisionWorld, features: &Features, tune: &Tuning) -> Senses {
        let f = look_flat(self.yaw);
        let r = right_of(f);
        let mut s = Senses::default();
        if !self.grounded {
            for (i, d) in [-r, r].into_iter().enumerate() {
                s.sides[i] = self.wall_ahead(world, d, 0.9).map(|_| !self.arm_used(i));
            }
        }
        s.ledge = self.probe_ledge(world, f, 1.1, 2.3).is_some_and(|l| l.top - self.pos.y > 0.4);
        if self.is_reborn() {
            let (left_charges, _) = self.reborn_air_charges_left();
            let eye = self.anchor() + Vec3::Y * self.eye_height();
            let has_charge = self.grounded || self.ago(T::Ground) < 0.14 || left_charges > 0;
            match self.reborn_loadout.primary {
                crate::loadout::RebornPrimary::YankGrappler if has_charge && self.hook.is_none() => {
                    if let Some(pt) = self.aim_reborn_yank(world, features) {
                        s.target = Some(pt.distance(eye));
                        s.lock_point = Some(pt);
                    }
                }
                crate::loadout::RebornPrimary::SwingGrappler if has_charge && self.rope.is_none() => {
                    if let Some(pt) = self.aim_reborn_swing(world, features) {
                        s.target = Some(pt.distance(eye));
                        s.anchor = Some(pt);
                        s.lock_point = Some(pt);
                    }
                }
                crate::loadout::RebornPrimary::LaunchRail => {
                    s.grip = self.state.is_wallrun() || self.wall_ahead(world, f, 2.2).is_some();
                }
                _ => {}
            }
            s.line = !self.grounded && (self.state.is_air() || self.flying()) && self.ago(T::Zip) >= 0.7 && self.line_near(features, ZIP_GRAB).is_some();
            s.door = self.door_at_hand(world, features);
            return s;
        }
        match self.loadout.left {
            LeftGear::Grappler if self.grounded || self.grapple_air_ammo > 0 => {
                s.target = self.aim_hook(world, features, tune).map(|p| p.distance(self.anchor() + Vec3::Y * self.eye_height()));
            }
            LeftGear::MagRail => s.grip = !self.grounded && self.left_cd <= 0.0 && self.grip_wall(world, 1.25).is_some(),
            LeftGear::Clamp => s.grip = !self.grounded && self.grip_wall(world, 0.95).is_some(),
            LeftGear::Pulse => s.grip = self.pulse_ready > 0,
            LeftGear::IceAxe if self.grounded || self.axe_ammo > 0 => s.target = self.aim_axe(world, tune).map(|h| h.dist),
            LeftGear::Redirector => s.grip = !self.grounded && self.pierce_ready,
            _ => {}
        }
        s.line = !self.grounded && (self.state.is_air() || self.flying()) && self.ago(T::Zip) >= 0.7 && self.line_near(features, ZIP_GRAB).is_some();
        s.door = self.door_at_hand(world, features);
        s.anchor = if self.rope.is_none() { self.anchor_in_reach(world, features, tune) } else { None };
        s
    }

    fn off_wall(&mut self) {
        self.wall = None;
        self.grip = None;
        self.dive = None;
        self.climb_ready = true;
        self.forget(T::Climb);
        self.forget(T::Wallrun);
        self.mark(T::Kick);
        let jump = self.ago(T::JumpPress);
        self.leave_ground();
        // A jump pressed together with the gear is the dash, keep it.
        self.clock[T::JumpPress as usize] = jump;
    }

    /// A burst along or away from the wall. It takes the wallrun of the arm on the
    /// wall, so that arm must still have it, unless the run it was hanging from
    /// has `paid` already.
    fn mag_dash(&mut self, tune: &Tuning, paid: bool) {
        let (before, wall, side) = self.mag_from;
        self.dash_ready = false;
        let arm = (side > 0.0) as usize;
        if !paid && self.arm_used(arm) {
            self.events.push(MoveEvent::Denied(Denied::Arm(arm as u8)));
            return;
        }
        self.use_arm(arm);
        let facing = look_flat(self.yaw);
        let away = facing.dot(wall.normal);
        let speed = self.kicked(tune, before.max(8.5), tune.mag_dash);
        // Along the wall, and only a step out from it: less still if the bounce has gone
        // some way already. Whoever really looks away from it goes there, and the pace is
        // the same either way.
        let gap = (self.pos.dot(wall.normal) - wall.offset - self.cap.radius).max(0.0);
        let near = tune.mag_dash_out * (1.0 - gap / 2.0).clamp(0.08, 1.0);
        let turned = ((away - 0.45) / 0.45).clamp(0.0, 1.0);
        let out = near + (away.max(0.0) * speed - near).max(0.0) * turned * turned * (3.0 - 2.0 * turned);
        let along = (facing - wall.normal * away).normalize_or_zero();
        self.vel = along * (speed * speed - out * out).max(0.0).sqrt() + wall.normal * if along == Vec3::ZERO { speed } else { out } + Vec3::Y * 3.4;
        // Record the wall & arm spent so Quickturn -> 2nd Wallrun Dash chains cleanly 100% of the time!
        self.run_wall = Some(wall);
        self.run_side = arm;
        self.run_entry = speed;
        self.mark(T::LastRun);
        self.forget(T::JumpPress);
        self.mark(T::MagDash);
        self.counts.left = self.counts.left.wrapping_add(1);
        self.wait_left(tune.mag_cd);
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
                let paid = grip.run.is_some_and(|r| r.0 == (side > 0.0) as usize);
                self.off_wall();
                self.mag_dash(tune, paid);
                return;
            }
            // From a clamp the usual choices are open: climb on, or boost away. The
            // grip was no quick grab, so a boost from it is good but never crisp.
            let onward = look_flat(self.yaw).dot(wall.normal) < -0.7;
            if onward && !self.climb_ready {
                // Holding on does not make the arms any fresher.
                self.forget(T::JumpPress);
                return;
            }
            self.grip = None;
            if onward {
                self.start_climb(wall, tune);
                self.trick(Trick::WallClimb);
            } else {
                self.boost(wall, (tune.wcb_crisp + tune.wcb_fail) * 0.5, tune);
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
                self.run_wall = Some(wall);
                self.run_gap = 0.0;
                self.enter(if side == 1 { MoveState::WallrunR } else { MoveState::WallrunL });
                self.state_t = used;
            } else {
                self.wall = None;
                self.enter(MoveState::Air);
            }
            return;
        }
        let down = match (rail, input.down) {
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

    /// What the cable would hold on to: whatever is straight ahead, or else the
    /// nearest thing to it, walls, props and cables alike. Speed stretches the reach.
    pub fn aim_hook(&self, world: &impl CollisionWorld, features: &Features, tune: &Tuning) -> Option<Vec3> {
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let ahead = look_dir(self.yaw, self.pitch);
        let range = (tune.hook_range + tune.hook_range_speed * self.speed()).min(tune.hook_range_max);
        // What is right in front of the nose needs no winch, unless there is a fall to stop.
        let least = if self.softened(self.falling(tune).max(0.0), tune) > tune.safe_impact { 0.8 } else { 3.0 };
        let cast = |d: Vec3| world.cast_ray(eye, d, range).filter(|h| h.dist > least).map(|h| h.point);
        if let Some(h) = world.cast_ray(eye, ahead, range).filter(|h| h.dist > least) {
            // Just under the top of a wall, the edge itself: from there one gets onto it.
            let n = flat(h.normal);
            let above = h.point - n * 0.15 + Vec3::Y * HOOK_LIP;
            let lip = || world.cast_ray(above, Vec3::NEG_Y, HOOK_LIP).filter(|t| t.dist > 0.0 && t.normal.y > 0.7).map(|t| Vec3::new(h.point.x, above.y - t.dist - 0.05, h.point.z));
            let edge = if n.length() > 0.9 { lip() } else { None };
            return Some(edge.filter(|p| p.distance(eye) < range && world.cast_ray(eye, (*p - eye).normalize(), p.distance(eye) - 0.3).is_none()).unwrap_or(h.point));
        }
        // A cable close to the line of sight.
        let mut best: Option<(f32, Vec3)> = None;
        for z in &features.zips {
            for k in 0..=24 {
                let p = z.a.lerp(z.b, k as f32 / 24.0);
                let to = p - eye;
                let angle = to.angle_between(ahead);
                if (3.0..range).contains(&to.length()) && angle < tune.hook_snap && best.is_none_or(|b| angle < b.0) && world.cast_ray(eye, to.normalize(), to.length() - 0.2).is_none() {
                    best = Some((angle, p));
                }
            }
        }
        if let Some((_, p)) = best {
            return Some(p);
        }
        // Then rings of rays, the tightest first.
        let side = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
        let over = side.cross(ahead);
        (1..=3).find_map(|ring| {
            let r = tune.hook_snap * ring as f32 / 3.0;
            (0..8).filter_map(|k| {
                let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                cast((ahead + (side * c + over * s) * r).normalize())
            })
            .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)))
        })
    }

    fn fire_hook(&mut self, down: bool, world: &impl CollisionWorld, features: &Features, tune: &Tuning) {
        if self.hook.is_some() {
            // One tap fires, another lets go. Nothing has to be held.
            if self.state_t > 0.08 {
                self.drop_hook(false, down, tune);
            }
            return;
        }
        if self.left_cd > 0.0 || self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        if !self.grounded && self.grapple_air_ammo == 0 {
            self.events.push(MoveEvent::Denied(Denied::Grapple));
            return;
        }
        let Some(anchor) = self.aim_hook(world, features, tune) else {
            self.wait_left(0.3);
            self.events.push(MoveEvent::HookMissed);
            return;
        };
        // A fall that would hurt is only turned by this, not taken: see `step_yank`.
        self.hook_debt = self.softened(self.falling(tune).max(0.0), tune) > tune.safe_impact;
        self.shed_dive(tune);
        self.save_open = None;
        if self.hook_debt {
            self.fall_peak = self.fall_peak.max(-self.vel.y);
            let eye = self.anchor() + Vec3::Y * self.eye_height();
            let to = (anchor - eye).normalize_or_zero();
            // Where the view points counts as well: the cable may have found an edge a
            // little above it.
            self.hook_turns = HOOK_TURNS.contains(&to.y) || HOOK_TURNS.contains(&self.pitch.sin());
            // The wall it leads to, for the feet.
            self.hook_wall = world.cast_ray(eye, to, anchor.distance(eye) + 0.5).filter(|h| h.normal.y.abs() < 0.3 && h.dist > 0.0).map(|h| Wall::new(&h));
            self.mark(T::HookFall);
        }
        if !self.grounded {
            self.grapple_air_ammo -= 1;
        }
        // A slide keeps its kick for afterwards, and gets its legs back.
        self.slide_cd = 0.0;
        if self.state == MoveState::Slide {
            self.slide_fuel = 1.0;
        }
        self.let_loose();
        self.deck = None;
        self.hook = Some(Hook { anchor });
        self.hook_hold_t = 0.0;
        self.hook_on_zip = features.zips.iter().any(|z| {
            let ab = z.b - z.a;
            let t = ((anchor - z.a).dot(ab) / ab.length_squared().max(1e-4)).clamp(0.0, 1.0);
            (z.a + ab * t).distance(anchor) < 0.75
        });
        let eye_h = self.anchor() + Vec3::Y * self.eye_height();
        let to_a = anchor - eye_h;
        self.hook_on_prop = !self.hook_on_zip && world.cast_ray(eye_h, to_a.normalize_or_zero(), to_a.length() + 0.6).is_some_and(|h| {
            // Only treat small freestanding rooftop props (top <= 3.2 m above the surface it sits on)
            // as Prop Dash anchors — NEVER tall walls or building facades!
            if h.normal.y.abs() >= 0.95 || h.point.distance(anchor) >= 1.5 {
                return false;
            }
            let inward = h.point - flat(h.normal).normalize_or_zero() * 0.35;
            let roof_open = world.cast_ray(inward + Vec3::Y * 3.5, Vec3::NEG_Y, 3.6);
            roof_open.is_some_and(|top| top.normal.y > 0.8 && top.point.y - h.point.y <= 3.2 && top.point.y - h.point.y >= -0.2)
        });
        self.counts.left = self.counts.left.wrapping_add(1);
        self.climb_ready = true;
        self.grounded = false;
        self.pos.y += 0.03;
        // What a dash out of this starts from.
        self.mag_from.0 = self.speed();
        self.mark(T::Hook);
        self.enter(MoveState::Swing);
        self.events.push(MoveEvent::HookFired(anchor));
        self.trick(Trick::Grapple);
    }

    /// The winch pulls in a straight line, hard and at once. No rope, no arc: the
    /// cable is taut the whole time and lets go by itself.
    pub(super) fn step_yank(&mut self, input: &MoveInput, world: &impl CollisionWorld, features: &Features, tune: &Tuning, dt: f32) {
        let Some(hook) = self.hook else {
            self.enter(MoveState::Air);
            return;
        };
        let owing = self.hook_debt;
        if !owing {
            self.fall_peak = 0.0;
        }
        self.mark(T::Hook);
        if self.cap == COILED {
            self.uncoil(world);
        }
        let crawl = input.crouch;
        self.crouch_spent |= crawl;
        let to = hook.anchor - (self.pos + Vec3::Y * 1.2);
        let dist = to.length().max(0.01);
        let line = to / dist;
        // Up right at the yank is the dash, or under something the high jump. Later it
        // only lets go, with nothing on top.
        let jump = self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.02;
        if owing && self.catch_save(world, tune, dt) {
            return;
        }
        let timed = jump && !owing && self.state_t < tune.hook_window;
        if timed && line.y > 0.8 {
            self.vel = flat(self.vel) * 0.7 + Vec3::Y * (self.vel.y.max(0.0) * 0.25 + tune.hook_high);
            self.unhook(Trick::GrappleHigh);
            return;
        }
        if timed {
            let ahead = flat(line).normalize_or(look_flat(self.yaw));
            let bonus = if self.hook_on_prop { 5.0 } else { 0.0 };
            let trick = if self.hook_on_prop { Trick::PropDash } else { Trick::GrappleDash };
            self.vel = ahead * self.kicked(tune, self.mag_from.0.max(8.5) + bonus, tune.hook_dash) + Vec3::Y * (line.y * 7.0).clamp(2.6, 6.5);
            self.grapple_bhops = 3;
            self.unhook(trick);
            return;
        }
        // Winch Grappler 1.999995: holding `E` at high velocity (>= 13.5 m/s) swings & redirects
        // momentum tangentially; tapping `E` (or lower speed) keeps the classic straight-line pull!
        if input.left {
            self.hook_hold_t += dt;
        } else {
            self.hook_hold_t = 0.0;
        }
        let swing_mode = !owing && !crawl && !self.hook_on_zip && input.left && self.mag_from.0 >= 16.0 && line.y < 0.72 && self.hook_hold_t >= 0.06;
        let saving = owing && self.hook_turns;
        if swing_mode {
            let speed = self.vel.length().max(self.mag_from.0).min(self.top_speed(tune));
            let radial = self.vel.dot(line);
            let mut tangent = self.vel - line * radial;
            if tangent.length_squared() < 1.0 {
                tangent = look_flat(self.yaw) - line * look_flat(self.yaw).dot(line);
            }
            let dir = (tangent.normalize_or(look_flat(self.yaw)) + self.wish * 0.45 * dt * 4.0).normalize_or(look_flat(self.yaw));
            self.vel = dir * speed + Vec3::Y * (-tune.gravity_down * 0.25 * dt);
        } else {
            let pace = tune.hook_speed.max(self.mag_from.0.min(tune.speed_limit) * 0.9);
            // Out of a deadly fall there is no time to lose: harder, and at once.
            let (pace, grab) = if saving { (pace.max(tune.save_speed), tune.save_pull) } else { (pace, tune.hook_pull) };
            let pull = line * if crawl && !saving { tune.hook_crawl } else { pace };
            let fall = self.vel.y - tune.gravity_down * dt;
            self.vel += (pull - self.vel) * (1.0 - (-grab * dt).exp());
            if owing && !self.hook_turns {
                // Badly aimed, it only drags the body along: nothing turns the fall.
                self.vel.y = fall.max(-tune.terminal);
                self.fall_peak = self.fall_peak.max(-self.vel.y);
            }
        }
        let before = self.pos;
        self.slide_move(world, dt);
        let blocked = self.state_t > 0.1 && self.pos.distance(before) < self.vel.length().max(if crawl { 3.0 } else { 8.0 }) * dt * 0.3;
        // Creeping up to the anchor, it stays on the wall until the key is let go.
        let time = if crawl { tune.hook_crawl_time } else { tune.hook_time };
        if self.try_zip(world, features, tune, if self.hook_on_zip { ZIP_GRAB } else { ZIP_REACH }) {
            self.hook = None;
            self.hook_on_zip = false;
            self.hook_on_prop = false;
            self.wait_left(0.7);
            self.events.push(MoveEvent::HookReleased);
            return;
        }
        // Up pressed too soon for the wall that ends a deadly fall does not let go before,
        // and while the feet can still find that wall the cable holds.
        let holds = saving && self.hook_wall.is_some() && self.save_open.map_or(self.state_t < 0.6, |t| t < tune.save_late);
        if (jump && !owing) || ((dist < 2.6 || blocked) && !crawl && !holds) || self.state_t > time {
            self.drop_hook(jump, input.down, tune);
        }
    }

    /// Out of a deadly fall by the winch: it has turned the fall and brought the body within
    /// reach of the wall it was aimed at, and right then, from a little before to a little
    /// after, Up puts the feet on that wall. In time the fall is over; early, late or never,
    /// it is not.
    fn catch_save(&mut self, world: &impl CollisionWorld, tune: &Tuning, dt: f32) -> bool {
        let Some(wall) = self.hook_wall.filter(|_| self.hook_turns) else { return false };
        let gap = self.pos.dot(wall.normal) - wall.offset - self.cap.radius;
        if let Some(t) = &mut self.save_open {
            *t += dt;
        } else if gap < tune.save_reach && -self.vel.y < self.fall_peak * 0.5 {
            self.save_open = Some(0.0);
        }
        let Some(open) = self.save_open.filter(|t| *t <= tune.save_late) else { return false };
        // Pressed before the moment came, but not long before.
        if self.ago(T::JumpPress) > open + tune.save_early {
            return false;
        }
        // Still a wall there, and room to run along it: the way one looks, or else the way
        // one is going, or whichever there is.
        let chest = self.pos + Vec3::Y * 1.0;
        if !world.cast_ray(chest, -wall.normal, self.cap.radius + tune.save_reach + 0.6).is_some_and(|h| h.dist > 0.0 && h.normal.dot(wall.normal) > 0.8) {
            return false;
        }
        let level = |v: Vec3| (flat(v) - wall.normal * v.dot(wall.normal)).try_normalize();
        let side = Vec3::new(-wall.normal.z, 0.0, wall.normal.x);
        let facing = look_flat(self.yaw);
        let slant = (facing - wall.normal * facing.dot(wall.normal)).length() > 0.12;
        let ways = [level(facing).filter(|_| slant), level(self.vel).filter(|_| self.speed() > 2.0), Some(side), Some(-side)];
        let free = |d: &Vec3| world.cast_capsule(self.cap, self.pos + Vec3::Y * 0.1 + wall.normal * 0.05, *d, 1.2).is_none();
        let Some(ahead) = ways.into_iter().flatten().find(free) else { return false };
        if !self.unfold(world) {
            return false;
        }
        let right = Vec3::new(-ahead.z, 0.0, ahead.x);
        let arm = (right.dot(-wall.normal) > 0.0) as usize;
        self.hook = None;
        self.wait_left(0.7);
        self.fall_over();
        self.events.push(MoveEvent::HookReleased);
        self.begin_run(arm, wall, ahead, self.speed().max(tune.wallrun_min), gap.max(0.0), tune);
        self.trick(Trick::GrappleCancel);
        true
    }

    /// While the winch is taking somebody out of a deadly fall: how near the moment for Up
    /// is, up to 1, and whether it is here. For the crosshair ring.
    pub fn save_cue(&self, tune: &Tuning) -> Option<(f32, bool)> {
        if !self.hook_debt || !self.hook_turns || self.hook.is_none() {
            return None;
        }
        let wall = self.hook_wall?;
        match self.save_open {
            Some(t) => (t <= tune.save_late).then_some((1.0, true)),
            None => {
                let gap = self.pos.dot(wall.normal) - wall.offset - self.cap.radius - tune.save_reach;
                let toward = -self.vel.dot(wall.normal);
                let left = gap / toward.max(4.0);
                Some(((1.0 - left / 0.5).clamp(0.0, 1.0), left <= tune.save_early))
            }
        }
    }

    /// The winch lets go, with the pace it has given and a little lift.
    fn drop_hook(&mut self, jump: bool, down: bool, tune: &Tuning) {
        self.hook = None;
        self.wait_left(0.7);
        let most = self.mag_from.0.max(tune.hook_speed);
        let level = flat(self.vel).clamp_length_max(most);
        let (peak, lift) = (self.fall_peak, if jump || self.hook_debt { 0.0 } else { 1.5 });
        self.vel = level + Vec3::Y * (self.vel.y + lift).min(most);
        self.grapple_bhops = 3;
        if self.hook_on_prop {
            self.hook_on_prop = false;
            self.trick(Trick::PropDash);
        }
        self.events.push(MoveEvent::HookReleased);
        self.leave_ground();
        if self.hook_debt {
            self.fall_peak = peak;
        }
        // Down held as it lets go: legs up, and the pace carried through.
        if down && !self.coil_spent {
            self.coil();
            self.trick(Trick::GrappleCoil);
        }
    }

    fn unhook(&mut self, t: Trick) {
        self.hook = None;
        self.wait_left(0.7);
        self.events.push(MoveEvent::HookReleased);
        self.trick(t);
        self.mark(T::Kick);
        self.leave_ground();
    }

    // --- stim -------------------------------------------------------------------------

    /// In with one press, out with the next. The nearer to empty it is pulled, the
    /// sooner it is ready again; left in to the end it kills.
    fn step_stim(&mut self, press: bool, tune: &Tuning, dt: f32) {
        if self.overdrive > 0.0 {
            self.overdrive -= dt;
            if self.overdrive <= 0.0 {
                self.wait_back(tune.overdrive_cd);
                self.events.push(MoveEvent::Overdose);
                self.die();
            } else if press {
                let used = 1.0 - self.overdrive / tune.overdrive_time;
                let perfect = used >= tune.overdrive_perfect;
                let wait = if perfect { tune.overdrive_reset } else { tune.overdrive_cd + (tune.overdrive_cd_min - tune.overdrive_cd) * used };
                self.overdrive = 0.0;
                self.wait_back(wait);
                self.mark(T::StimOut);
                self.events.push(MoveEvent::StimOut(wait));
                if perfect {
                    self.reload();
                    self.trick(Trick::StimReset);
                }
            }
        } else if press {
            if self.back_cd <= 0.0 {
                self.overdrive = tune.overdrive_time;
                self.health = 100.0;
                self.forget(T::Hurt);
                self.events.push(MoveEvent::StimIn);
            } else {
                self.events.push(MoveEvent::GearDenied);
            }
        }
    }

    // --- back and legs ---------------------------------------------------------------

    fn toggle_glider(&mut self, tune: &Tuning) {
        if self.state == MoveState::Glide {
            self.enter(MoveState::Air);
            return;
        }
        if self.grounded || !self.state.is_air() || self.path.is_some() || self.glide_fuel < 0.08 {
            self.events.push(MoveEvent::GearDenied);
            return;
        }
        self.shed_dive(tune);
        let fall = -self.vel.y;
        if fall > tune.deep_fall {
            // The canopy only takes this after the rail or the winch has caught some
            // of it.
            if self.ago(T::MagTry).min(self.ago(T::HookFall)) > 1.2 {
                self.events.push(MoveEvent::GearDenied);
                return;
            }
            self.vel.y = -2.0;
            self.trick(Trick::FallCancel);
        } else {
            self.trick(Trick::Glide);
        }
        self.fall_over();
        self.mark(T::GlideKick);
        self.enter(MoveState::Glide);
    }

    /// What a charge under the glider gave wears off by itself, and on anything but wings
    /// at once.
    pub(super) fn step_thrust(&mut self, dt: f32) {
        if self.state != MoveState::Glide {
            self.glide_thrust *= if self.grounded || !self.state.is_air() { 0.0 } else { (-0.35 * dt).exp() };
        }
    }

    pub(super) fn step_glide(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, features: &Features, tune: &Tuning, dt: f32) {
        self.glide_fuel -= dt / tune.glide_time;
        self.fall_peak = 0.0;
        if self.cap == COILED {
            self.uncoil(world);
        }
        // Charge then Crouch: the canopy folds and the body slams down, at once.
        if self.dive_pressed() && self.try_dive(world, tune, false) {
            return;
        }
        if self.try_zip(world, features, tune, ZIP_REACH) {
            return;
        }
        // Wings fold for a jump: straight into climbing or running a wall.
        if self.glide_fuel <= 0.0 || self.ago(T::JumpPress) < tune.buffer {
            self.glide_fuel = self.glide_fuel.max(0.0);
            self.enter(MoveState::Air);
            return;
        }
        let facing = look_flat(self.yaw);
        let whole = self.speed();
        let heading = if whole > 1.0 { flat(self.vel) / whole } else { facing };
        // Two speeds in one: what the wing flies on, and what a charge has put on top. All
        // that pulling up can turn into height is the first. The second goes forward and
        // nowhere else, so however often Charge comes back, the way down is the same as
        // without it.
        self.glide_thrust = self.glide_thrust.min(whole);
        let mut speed = whole - self.glide_thrust;
        // Charge by itself throws the glider on. It stays primed for a downshift.
        if self.ago(T::Primed) == 0.0 {
            let more = self.kicked(tune, whole.max(8.0), tune.glide_burst) - whole.max(8.0);
            // Ever less the more of it there is.
            self.glide_thrust += more * (1.0 - self.glide_thrust / tune.glide_push).max(0.0);
            self.mark(T::GlideKick);
            self.trick(Trick::GlideBoost);
        }
        let steer = if wish.length() > 0.1 { (facing + wish * 0.4).normalize_or(facing) } else { facing };
        let heading = rotate_toward(heading, steer, 1.7 * dt);
        // Nose down trades height for speed, nose up the reverse.
        let nose = input.pitch.sin();
        let drag = if self.state_t < tune.glide_hold { 0.0 } else { 0.9 + (speed - 18.0).max(0.0) * 0.12 };
        if self.ago(T::GlideKick) < tune.glide_hold && self.glide_thrust > 0.0 {
            // While the push lasts it makes up for what the air takes.
            self.glide_thrust = (self.glide_thrust + drag * dt).min(tune.glide_push);
        } else {
            self.glide_thrust *= (-tune.glide_fade * dt).exp();
        }
        speed += (-nose * 13.0 - drag) * dt;
        speed = speed.max(8.0);
        let sink = -tune.glide_sink + if nose < 0.0 { nose * 16.0 } else { nose * (speed - 9.0).max(0.0) * 0.55 };
        self.vel.y += (sink - self.vel.y).clamp(-20.0 * dt, 44.0 * dt);
        let speed = speed + self.glide_thrust;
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
}
