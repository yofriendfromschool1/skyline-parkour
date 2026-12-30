//! Things thrown at something and held on to: ropes on anchor spots, axes in walls.
//! And the redirector, which holds on to nothing but the speed there is.

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RopeKind {
    /// Swinging from an anchor spot.
    Anchor,
    /// An axe in a wall.
    Axe,
}

#[derive(Clone, Copy, Debug)]
pub struct Rope {
    pub anchor: Vec3,
    pub length: f32,
    pub kind: RopeKind,
    /// What the length is brought down to, so that the swing clears the ground.
    pub(super) goal: f32,
    /// Out of the wall, for an axe, and how far the body has moved along and down it.
    normal: Vec3,
    shift: Vec2,
}

impl Rope {
    pub(super) fn anchor(anchor: Vec3, length: f32) -> Self {
        Self { anchor, length, kind: RopeKind::Anchor, goal: length, normal: Vec3::Y, shift: Vec2::ZERO }
    }
}

/// Where a rope is tied to the body, above the feet.
pub(super) const CHEST: Vec3 = Vec3::new(0.0, 1.2, 0.0);
/// Feet below an axe that is being hung from.
const HANG: f32 = 1.55;

impl PlayerSim {
    // --- what is close at hand -----------------------------------------------------

    /// The arm key, before the tool on the arm gets it. True when it did something.
    pub(super) fn interact(&mut self, world: &impl CollisionWorld, features: &Features, tune: &Tuning) -> bool {
        if self.path.is_some() || self.state == MoveState::Dead {
            return false;
        }
        if self.rope.is_some() {
            self.let_go(false, tune);
            return true;
        }
        if self.line_start.is_some() {
            self.finish_line(world, tune);
            return true;
        }
        if self.loadout.left == LeftGear::Tether
            && let Some(a) = self.anchor_in_reach(world, features, tune)
        {
            self.tie_on(a, world, tune);
            return true;
        }
        // A cable only for hands that are free: on a wall the key belongs to the wall.
        !self.grounded && (self.state.is_air() || self.flying()) && self.try_zip(world, features, tune, ZIP_GRAB)
    }

    /// The key of the anchor hook: on to a spot, or off the rope.
    pub(super) fn right_arm(&mut self, world: &impl CollisionWorld, features: &Features, tune: &Tuning) {
        if self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        if self.rope.is_some_and(|r| r.kind == RopeKind::Anchor) {
            self.let_go(false, tune);
        } else if let Some(a) = self.anchor_in_reach(world, features, tune) {
            self.tie_on(a, world, tune);
        } else {
            self.events.push(MoveEvent::GearDenied);
        }
    }

    /// How far a rope to an anchor spot reaches: nothing without one, further still with
    /// both a rope and the hook.
    pub fn tether_reach(&self, tune: &Tuning) -> f32 {
        match (self.loadout.left == LeftGear::Tether, self.perks.anchor) {
            (true, true) => tune.tether_both,
            (false, false) => 0.0,
            _ => tune.tether_range,
        }
    }

    /// The anchor spot a rope would catch: anywhere in view, the nearest to its middle
    /// first.
    pub fn anchor_in_reach(&self, world: &impl CollisionWorld, features: &Features, tune: &Tuning) -> Option<Vec3> {
        let reach = self.tether_reach(tune);
        if reach <= 0.0 {
            return None;
        }
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let ahead = look_dir(self.yaw, self.pitch);
        let wide = 1.3;
        let near = |a: &Vec3| {
            let to = *a - eye;
            let (d, off) = (to.length(), to.angle_between(ahead));
            let clear = || world.cast_ray(eye, to / d, d - 0.4).is_none();
            ((2.0..reach).contains(&d) && off < wide && clear()).then_some(d * (1.0 + off))
        };
        features.anchors.iter().filter_map(|a| near(a).map(|s| (s, *a))).min_by(|a, b| a.0.total_cmp(&b.0)).map(|a| a.1)
    }

    // --- swinging ------------------------------------------------------------------

    fn tie_on(&mut self, anchor: Vec3, world: &impl CollisionWorld, tune: &Tuning) {
        let fall = self.falling(tune);
        if fall > tune.hard_fall && self.ago(T::DownPress) > CATCH {
            self.events.push(MoveEvent::Denied(Denied::Catch));
            return;
        }
        self.let_loose();
        self.deck = None;
        self.legs_down(world);
        if self.grounded {
            self.pos.y += 0.03;
            self.leave_ground();
        }
        self.shed_dive(tune);
        let to = anchor - (self.pos + CHEST);
        let line = to.normalize_or(Vec3::Y);
        // Whatever the body was doing, falling included, becomes the swing.
        let speed = self.vel.length().min(self.top_speed(tune));
        let around = self.vel - line * self.vel.dot(line);
        let look = look_flat(self.yaw);
        let way = if around.length() > 1.0 { around.normalize() } else { (look - line * look.dot(line)).normalize_or(Vec3::X) };
        self.vel = way * speed.max(6.0);
        self.fall_peak = 0.0;
        self.climb_ready = true;
        let length = to.length().max(3.0);
        // As long as the street allows: feet pass well above it at the bottom.
        let below = world.cast_ray(anchor - Vec3::Y * 0.5, Vec3::NEG_Y, 90.0).map_or(90.0, |h| h.dist + 0.5);
        let goal = length.min((below - CHEST.y - tune.tether_clear).max(4.0));
        self.rope = Some(Rope { anchor, length, goal, kind: RopeKind::Anchor, normal: Vec3::ZERO, shift: Vec2::ZERO });
        if self.loadout.left == LeftGear::Tether {
            self.counts.left = self.counts.left.wrapping_add(1);
        } else {
            self.counts.right = self.counts.right.wrapping_add(1);
        }
        self.enter(MoveState::Tether);
        self.events.push(MoveEvent::Roped(anchor));
        self.trick(if fall > tune.deep_fall { Trick::TetherCancel } else { Trick::Tether });
    }

    /// A pendulum: gravity and the legs push, the rope only ever pulls.
    pub(super) fn step_tether(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut rope) = self.rope else {
            self.enter(MoveState::Air);
            return;
        };
        self.fall_peak = 0.0;
        self.legs_down(world);
        if self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.1 {
            self.let_go(true, tune);
            return;
        }
        let body = self.pos + CHEST;
        let line = (rope.anchor - body).normalize_or(Vec3::Y);
        let mut v = self.vel - Vec3::Y * tune.gravity_down * dt;
        let push = self.wish - line * self.wish.dot(line);
        v += push * tune.tether_pump * dt;
        if input.down {
            // Paying out rope makes a wider arc.
            (rope.length, rope.goal) = (rope.length + 4.0 * dt, rope.length + 4.0 * dt);
        } else {
            rope.length = (rope.length - tune.tether_reel * dt).max(rope.goal.min(rope.length));
        }
        let next = body + v * dt;
        let out = next - rope.anchor;
        let taut = out.length() > rope.length;
        let mut to = next;
        if taut {
            let n = out.normalize_or(Vec3::NEG_Y);
            to = rope.anchor + n * rope.length;
            v -= n * v.dot(n).max(0.0);
        }
        v = v.clamp_length_max(self.top_speed(tune));
        let step = (to - body) / dt;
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

    /// Off the rope or the axe, with a push if it was a jump.
    pub(super) fn let_go(&mut self, jump: bool, tune: &Tuning) {
        let Some(rope) = self.rope.take() else { return };
        self.forget(T::JumpPress);
        self.wait_left(0.25);
        if rope.kind == RopeKind::Anchor {
            self.vel *= tune.tether_launch;
            self.vel.y += if jump { 3.5 } else { 0.0 };
            if self.vel.length() > 12.0 {
                self.trick(Trick::TetherLaunch);
            }
        }
        self.mark(T::Kick);
        self.leave_ground();
        self.events.push(MoveEvent::HookReleased);
    }

    // --- ice axe -------------------------------------------------------------------

    /// The upright wall an axe would stick in: dead ahead, or the nearest to that.
    pub(super) fn aim_axe(&self, world: &impl CollisionWorld, tune: &Tuning) -> Option<Hit> {
        let eye = self.anchor() + Vec3::Y * self.eye_height();
        let ahead = look_dir(self.yaw, self.pitch);
        let side = ahead.cross(Vec3::Y).normalize_or(Vec3::X);
        let over = side.cross(ahead);
        let cast = |d: Vec3| world.cast_ray(eye, d, tune.axe_range).filter(|h| h.dist > 0.0 && h.normal.y.abs() < 0.35);
        cast(ahead).or_else(|| {
            (0..8).filter_map(|k| {
                let (s, c) = (k as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                cast((ahead + (side * c + over * s) * tune.hook_snap).normalize())
            })
            .min_by(|a, b| a.dist.total_cmp(&b.dist))
        })
    }

    pub(super) fn throw_axe(&mut self, world: &impl CollisionWorld, tune: &Tuning) {
        if self.left_cd > 0.0 || self.path.is_some() || self.state == MoveState::Dead {
            return;
        }
        if !self.grounded && self.axe_ammo == 0 {
            self.events.push(MoveEvent::Denied(Denied::Axe));
            return;
        }
        let Some(hit) = self.aim_axe(world, tune).filter(|_| self.honest_fall(-self.vel.y, tune) < tune.mag_limit) else {
            self.wait_left(0.2);
            self.events.push(MoveEvent::HookMissed);
            return;
        };
        if self.grounded {
            self.pos.y += 0.03;
            self.leave_ground();
        } else {
            self.axe_ammo -= 1;
        }
        self.let_loose();
        self.deck = None;
        self.legs_down(world);
        let normal = flat(hit.normal).normalize_or(Vec3::X);
        self.rope = Some(Rope { anchor: hit.point, length: hit.dist, goal: hit.dist, kind: RopeKind::Axe, normal, shift: Vec2::ZERO });
        self.fall_peak = 0.0;
        self.climb_ready = true;
        self.counts.left = self.counts.left.wrapping_add(1);
        self.enter(MoveState::AxeHang);
        self.events.push(MoveEvent::AxeStuck(hit.point));
        self.trick(Trick::Axe);
    }

    /// Reeled in to the wall and held there, free to work along it a little.
    pub(super) fn step_axe(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(mut rope) = self.rope else {
            self.enter(MoveState::Air);
            return;
        };
        self.fall_peak = 0.0;
        self.legs_down(world);
        if self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.05 {
            // Off it: up, and wherever the keys say.
            let level = match self.wish.try_normalize() {
                Some(w) => (w - rope.normal * w.dot(rope.normal).min(0.0)) * tune.axe_leap + rope.normal * 1.6,
                None => rope.normal * 1.2,
            };
            self.vel = level + Vec3::Y * if self.wish.length() > 0.1 { 8.4 } else { 10.0 };
            self.trick(Trick::AxeLeap);
            self.let_go(true, tune);
            return;
        }
        let held = self.axe_tap || input.left || self.state_t < 0.1;
        if !held || input.crouch {
            self.let_go(false, tune);
            return;
        }
        let along = Vec3::new(-rope.normal.z, 0.0, rope.normal.x);
        rope.shift.x = (rope.shift.x + self.strafe.dot(along) * 3.0 * dt).clamp(-1.4, 1.4);
        rope.shift.y = (rope.shift.y + if input.down { 3.0 } else { -3.0 } * dt).clamp(0.0, 2.5);
        let goal = rope.anchor + rope.normal * (self.cap.radius + 0.06) - Vec3::Y * (HANG + rope.shift.y) + along * rope.shift.x;
        let to = goal - self.pos;
        let (before, dist) = (self.pos, to.length());
        self.vel = to.normalize_or_zero() * tune.axe_reel.min(dist / dt);
        self.slide_move(world, dt);
        rope.length = self.pos.distance(rope.anchor);
        self.rope = Some(rope);
        let moved = self.pos.distance(before);
        // Something in between: it lets go rather than drag the body along it.
        if dist > 0.6 && self.state_t > 0.15 && moved < tune.axe_reel * dt * 0.1 {
            self.let_go(false, tune);
        } else if dist < 0.1 {
            self.vel = Vec3::ZERO;
        }
    }

    // --- redirector ----------------------------------------------------------------

    /// All the speed there is, falling included, turned to the keys or the view.
    pub(super) fn pierce(&mut self, tune: &Tuning) {
        if self.grounded || self.path.is_some() || self.left_cd > 0.0 || !self.pierce_ready || !(self.state.is_air() || self.flying()) {
            self.events.push(MoveEvent::Denied(Denied::Pierce));
            return;
        }
        let dir = match self.wish.try_normalize() {
            // Along the keys, a touch upward so it does not end on the next roof.
            Some(w) => (w + Vec3::Y * 0.12).normalize(),
            None => look_dir(self.yaw, self.pitch),
        };
        self.shed_dive(tune);
        self.vel = dir * self.vel.length().max(8.0).min(self.top_speed(tune));
        self.fall_peak = 0.0;
        self.dive = None;
        self.pierce_ready = false;
        self.counts.left = self.counts.left.wrapping_add(1);
        self.wait_left(tune.pierce_cd);
        self.mark(T::Kick);
        self.events.push(MoveEvent::Pierce(dir));
        self.trick(Trick::Pierce);
    }
}
