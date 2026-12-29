//! Everything done against a wall: climbs, climb boosts, wallruns, wall jumps.
//!
//! Each airtime has a fixed budget, refilled only by walkable ground or a
//! springboard: one wallrun per arm and two climb boosts. Nothing else gives
//! them back, no matter how many walls are touched in between.

use super::*;

/// How well a climb boost was timed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum BoostGrade {
    Fail,
    Good,
    Crisp,
}

impl BoostGrade {
    /// What a boost this many seconds after grabbing on is worth.
    pub fn of(held: f32, tune: &Tuning) -> Self {
        match held {
            t if t > tune.wcb_fail => Self::Fail,
            t if t > tune.wcb_crisp => Self::Good,
            _ => Self::Crisp,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Fail => "FAILBOOST",
            Self::Good => "GOOD",
            Self::Crisp => "CRISP",
        }
    }
}

/// One climb boost: how long after grabbing the wall it came, and what it gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Boost {
    pub ms: f32,
    pub grade: BoostGrade,
    /// Metres it will rise from the kick.
    pub height: f32,
}

/// One wallrun dash: how long the wall was held, the speed before and after, and
/// whether something charged led into it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Dash {
    pub ms: f32,
    pub from: f32,
    pub to: f32,
    pub charged: bool,
}

/// How much of a dash is left this many seconds into a wallrun, 1 to 0.
pub fn dash_fade(tune: &Tuning, held: f32) -> f32 {
    let mix = |a: f32, b: f32, from: f32, to: f32| a + (b - a) * ((held - from) / (to - from)).clamp(0.0, 1.0);
    if held <= tune.dash_crisp_time {
        mix(1.0, tune.dash_crisp, tune.dash_fresh, tune.dash_crisp_time)
    } else {
        mix(tune.dash_crisp, tune.dash_late, tune.dash_crisp_time, tune.dash_close)
    }
}

/// Speed after a dash worth `gain`. All of it at running pace, ever less above:
/// what makes a chain fast is what it starts with, not the last step repeated.
pub fn kick(tune: &Tuning, speed: f32, gain: f32) -> f32 {
    speed + gain / (1.0 + (speed - tune.dash_knee).max(0.0) / tune.dash_ease)
}

/// Something asked for that the rules do not allow right now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Denied {
    /// That arm has already had its wallrun this airtime: 0 left, 1 right.
    Arm(u8),
    /// Both climb boosts are used.
    Boost,
    /// Downshifts are set to need boots, and there are none.
    Downshift,
    /// Charge is still coming back.
    Charge,
    /// The winch has had its midair shot.
    Grapple,
    /// Falling too fast to catch hold without Down.
    Catch,
    /// Out of throws, turns or kicks until landing.
    Axe,
    Pierce,
    Upshift,
    /// All three cables are out, or there is no room for this one.
    Lines,
    LineBlocked,
    /// Nothing for the sword to do here.
    Sword,
    /// No legs left to slide on.
    Slide,
}

/// The view has to have turned this far off the wall for a boost: about sixty
/// degrees.
const AWAY: f32 = -0.5;
/// How far the hands stretch back to a wall just boosted off.
const REGRAB: f32 = 1.7;
/// Rising faster than this, Up held since the take-off does not catch a wall yet.
const RISING: f32 = 3.0;
/// How far from its wall a bounce off the rail may have gone for a wall jump.
const MAG_REACH: f32 = 2.6;
/// How long a wall jump waits for the view to finish turning.
const TURN_GRACE: f32 = 0.08;

/// Height a boost gives, in metres above the kick, for a glove's wallclimb power.
pub fn boost_height(tune: &Tuning, held: f32, pitch: f32, power: f32) -> f32 {
    let time = if held <= tune.wcb_crisp {
        let k = ((held - tune.wcb_min) / (tune.wcb_crisp - tune.wcb_min)).clamp(0.0, 1.0);
        // Steep enough that hanging on costs more than the climb meanwhile gains.
        1.0 - 0.20 * k
    } else {
        let k = ((held - tune.wcb_crisp) / (tune.wcb_fail - tune.wcb_crisp)).clamp(0.0, 1.0);
        0.80 - 0.30 * k
    };
    tune.wcb_height * time * (0.45 + 0.55 * look_up(pitch)) * power
}

/// 0 for a level view, 1 from fifty degrees up.
fn look_up(pitch: f32) -> f32 {
    let k = (pitch / 50f32.to_radians()).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

impl PlayerSim {
    // --- budgets -----------------------------------------------------------------

    /// Ground or a springboard underfoot: everything is available again.
    pub(super) fn refill(&mut self) {
        self.left_wallrun_used = false;
        self.right_wallrun_used = false;
        self.spare_runs = [self.perks.runs - 1; 2];
        self.wcb_charges = self.perks.boosts;
        self.climb_ready = true;
        self.coil_spent = false;
        self.reset_used = false;
        self.jet_used = false;
        self.cushion = 0.0;
        self.carry = 0.0;
        // The other arm may catch the same wall again, but not after a landing.
        self.run_wall = None;
        self.forget(T::LastRun);
    }

    /// Whether an arm has had its wallrun this airtime: 0 left, 1 right.
    pub fn arm_used(&self, side: usize) -> bool {
        if side == 0 { self.left_wallrun_used } else { self.right_wallrun_used }
    }

    /// Spend an arm. A climb, which needs a fresh wall, comes back.
    pub(super) fn use_arm(&mut self, side: usize) {
        if self.spare_runs[side] > 0 {
            self.spare_runs[side] -= 1;
        } else if side == 0 {
            self.left_wallrun_used = true;
        } else {
            self.right_wallrun_used = true;
        }
        self.climb_ready = true;
    }

    /// Outward normal of the wall being used, if any.
    pub fn wall_normal(&self) -> Option<Vec3> {
        self.wall.map(|w| w.normal)
    }

    /// While climbing: how much of the boost window is left, 1 to 0. For the
    /// crosshair ring.
    pub fn boost_cue(&self, tune: &Tuning) -> Option<f32> {
        self.boost_clock().map(|t| (1.0 - t / tune.wcb_fail).max(0.0))
    }

    /// Seconds since the hands went on, while a boost is still possible.
    pub fn boost_clock(&self) -> Option<f32> {
        (self.ago(T::Climb) < CLIMB_GRACE && self.wcb_charges > 0 && self.hands_hold()).then(|| self.ago(T::Grab))
    }

    /// In a wallrun: progress through the dash window, 0 to 1.
    pub fn dash_cue(&self, tune: &Tuning) -> Option<f32> {
        let k = (self.state_t - tune.wallrun_hold) / (tune.dash_close - tune.wallrun_hold);
        (self.state.is_wallrun() && (0.0..=1.0).contains(&k)).then_some(k)
    }

    pub(super) fn wall_ahead(&self, world: &impl CollisionWorld, dir: Vec3, reach: f32) -> Option<Hit> {
        // Chest height, so low obstacles do not count.
        let h = world.cast_ray(self.pos + Vec3::Y * 1.15, dir, self.cap.radius + reach)?;
        (h.normal.y.abs() < 0.2 && h.dist > 0.0).then_some(h)
    }

    // --- climbing ----------------------------------------------------------------

    /// Hands take a wall from the ground or on the way up, never while falling. Only
    /// a clamp holds anyway.
    pub(super) fn hands_hold(&self) -> bool {
        self.grounded || self.vel.y >= -APEX || self.loadout.left == LeftGear::Clamp
    }

    pub(super) fn try_climb(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let facing = look_flat(self.yaw);
        // Legs tucked on the way in do not keep the hands off, if Up is pressed for it.
        let tucked = !self.grounded && self.ago(T::JumpPress) < 0.2;
        if (input.down && !tucked) || input.crouch || !self.climb_ready || !self.onward() {
            return false;
        }
        if !self.hands_hold() {
            return false;
        }
        // Just boosted off this very wall: turning back to it is enough, a stretch
        // away or not. That is how two boosts follow each other hands-free.
        let near = self.wall_ahead(world, facing, 0.45);
        let again = || self.last_climb.filter(|_| self.ago(T::Pushed) < 1.0).and_then(|w| self.wall_ahead(world, facing, REGRAB).filter(|h| Wall::new(h).same_as(&w)));
        let Some(hit) = near.or_else(again) else {
            return false;
        };
        let wall = Wall::new(&hit);
        if wall.normal.dot(facing) > -0.72 {
            return false;
        }
        // The face must continue above head height, otherwise it is a ledge.
        let gap = ((self.pos - hit.point).dot(wall.normal) - self.cap.radius).max(0.0);
        if world.cast_ray(self.pos + Vec3::Y * 2.0, -wall.normal, self.cap.radius + gap + 0.8).is_none() {
            return false;
        }
        if !self.unfold(world) {
            return false;
        }
        let first = self.ago(T::Climbed) > 4.0;
        self.start_climb(wall, tune);
        self.climb_gap = gap;
        if first {
            self.trick(Trick::WallClimb);
        }
        true
    }

    pub(super) fn start_climb(&mut self, wall: Wall, tune: &Tuning) {
        self.wall = Some(wall);
        self.last_climb = Some(wall);
        self.climb_ready = false;
        self.climb_gap = 0.0;
        let base = tune.climb_vy * self.climb_power();
        // Coming in faster than a climb goes keeps its extra lift.
        self.climb_extra = (self.vel.y - base).max(0.0);
        self.climb_lift = self.vel.y.max(0.0);
        self.vel = Vec3::Y * (base + self.climb_extra);
        self.leave_ground();
        for t in [T::Grab, T::Climb, T::Climbed] {
            self.mark(t);
        }
        self.enter(MoveState::WallClimb);
    }

    /// Better gloves climb faster: height goes with wallclimb power, so speed goes
    /// with its root.
    fn climb_power(&self) -> f32 {
        self.perks.climb.sqrt()
    }

    pub(super) fn step_climb(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(wall) = self.wall else {
            self.enter(MoveState::Air);
            return;
        };
        self.mark(T::Climb);
        self.fall_peak = 0.0;
        if self.ago(T::JumpPress) < tune.buffer && self.climb_jump(wall, tune) {
            return;
        }
        let time = tune.climb_time * if self.is_reborn() { self.reborn_climb_scale() } else { 1.0 };
        let facing = look_flat(self.yaw);
        let toward = -wall.normal;
        if self.state_t > 0.04
            && let Some(l) = self.probe_ledge(world, toward, 0.5, 2.25)
            && self.pull_up(world, l, 5.4)
        {
            self.trick(Trick::Ledge);
            return;
        }
        let k = (self.state_t / time).min(1.0);
        for v in [&mut self.climb_extra, &mut self.climb_lift] {
            *v = (*v - tune.gravity_up * dt).max(0.0);
        }
        self.vel = Vec3::Y * (tune.climb_vy * self.climb_power() * (1.0 - 0.72 * k) + self.climb_extra) + toward * (self.climb_gap * 12.0).max(1.2);
        self.slide_move(world, dt);
        let hold = world.cast_ray(self.pos + Vec3::Y * 0.9, toward, self.cap.radius + self.climb_gap + 0.5);
        let on_wall = hold.is_some();
        self.climb_gap = hold.map_or(0.0, |h| (h.dist - self.cap.radius).max(0.0));
        // Looking away to line up a boost must not drop the climb.
        let holding = input.jump || self.wish.dot(facing) > 0.3 || self.state_t < 0.15;
        if self.state_t >= time || !on_wall || !holding || self.vel.y < 0.5 || self.wants_off(input) {
            self.enter(MoveState::Air);
        }
    }

    /// `UpMovement` during a climb or just after it. True once it has acted; a
    /// press that arrives too early waits for the hands to be on and the view to
    /// have turned.
    pub(super) fn climb_jump(&mut self, wall: Wall, tune: &Tuning) -> bool {
        if self.is_reborn() {
            // Reborn wallclimb kick-off (no Legacy WCB timing). Climber Glove boosts +26%!
            let along = self.strafe - wall.normal * self.strafe.dot(wall.normal);
            let boost = self.reborn_wallboost_scale();
            self.vel = wall.normal * (7.2 * boost.sqrt()) + along * 2.5 + Vec3::Y * (8.8 * boost);
            self.left_wallrun_used = false;
            self.right_wallrun_used = false;
            self.reborn_flow = (self.reborn_flow + 0.14).min(1.0);
            self.reborn_on_wall_boost();
            self.events.push(MoveEvent::Jump);
            self.kicked_off();
            return true;
        }
        let held = self.ago(T::Grab);
        if held < tune.wcb_min {
            return false;
        }
        if look_flat(self.yaw).dot(wall.normal) > AWAY {
            self.boost(wall, held, tune);
            return true;
        }
        if self.ago(T::JumpPress) < TURN_GRACE {
            return false;
        }
        // Still facing the wall: a small hop back, nothing gained.
        self.vel = wall.normal * 3.4 + Vec3::Y * 6.2;
        self.events.push(MoveEvent::Jump);
        self.kicked_off();
        true
    }

    /// Kick away from a climb. The sooner after grabbing on and the further up
    /// the view points, the higher it goes. Nearly all of it goes up: only a small
    /// push leaves the wall, and only strafing moves along it, so wherever the
    /// view swings the wall is still there for what comes next.
    pub(super) fn boost(&mut self, wall: Wall, held: f32, tune: &Tuning) {
        let along = self.strafe - wall.normal * self.strafe.dot(wall.normal);
        if self.wcb_charges == 0 {
            // Both are gone: no more than a push off the wall.
            self.vel = wall.normal * tune.fail_out + along * tune.wcb_steer * 0.5 + Vec3::Y * 4.5;
            self.events.push(MoveEvent::Denied(Denied::Boost));
            self.events.push(MoveEvent::Jump);
            self.kicked_off();
            return;
        }
        self.wcb_charges -= 1;
        // Whatever it was worth, the next climb is open again.
        self.climb_ready = true;
        let grade = BoostGrade::of(held, tune);
        let height = if grade == BoostGrade::Fail {
            tune.fail_height
        } else {
            let h = boost_height(tune, held, self.pitch, self.perks.climb);
            // Cyber Arm tradeoff: 2 wallruns on same arm, WCB height capped near SLJ height (~3.4 m).
            if self.loadout.glove == crate::loadout::Glove::CyberArm { h.min(3.4) } else { h }
        };
        let out = if grade == BoostGrade::Fail { tune.fail_out } else { tune.wcb_out };
        // The lift brought into the climb is added on top, not swallowed.
        self.vel = wall.normal * out + along * tune.wcb_steer + Vec3::Y * (2.0 * tune.gravity_up * height + self.climb_lift.powi(2)).sqrt();
        let boost = Boost { ms: held * 1000.0, grade, height };
        self.last_boost = Some(boost);
        self.events.push(MoveEvent::Boost(boost));
        if grade == BoostGrade::Fail {
            self.trick(Trick::Failboost);
        } else {
            let second = self.wcb_charges == 0 && self.ago(T::Wcb) < 6.0;
            self.trick(match (second, self.perks.boosts) {
                (true, 3) => Trick::TripleWcb,
                (true, _) => Trick::DoubleWcb,
                _ if self.perks.boosts == 3 && self.wcb_charges == 1 => Trick::DoubleWcb,
                _ => Trick::Wcb,
            });
            self.mark(T::Wcb);
        }
        self.kicked_off();
    }

    fn kicked_off(&mut self) {
        self.climb_extra = 0.0;
        self.forget(T::Grab);
        self.forget(T::Climb);
        self.mark(T::Kick);
        self.mark(T::Pushed);
        self.wall = None;
        self.leave_ground();
    }

    /// The moment after a push off a climb: strafing and going back to the wall
    /// work at once. Forward held while the view swings round does not, or it would
    /// carry the body away from the wall it is about to use again.
    pub(super) fn settle(&self, wish: Vec3) -> Vec3 {
        let Some(wall) = self.last_climb else { return wish };
        let t = self.ago(T::Pushed);
        let ramp = |from: f32, to: f32| ((t - from) / (to - from)).clamp(0.0, 1.0);
        let ahead = wish - self.strafe;
        let out = wall.normal * ahead.dot(wall.normal);
        let along = ahead - out;
        self.strafe + out * if ahead.dot(wall.normal) > 0.0 { ramp(0.15, 0.30) } else { 1.0 } + along * ramp(0.40, 0.60)
    }

    // --- static long jump --------------------------------------------------------

    /// Charge is ready and there is a wall to jump off just behind: Up means that.
    pub(super) fn slj_waits(&self, world: &impl CollisionWorld) -> bool {
        self.primed() && self.wall_behind(world).is_some()
    }

    /// A wall close behind the back; right after a dropdown the sides count too, and after
    /// a bounce off the rail its wall does from further off, unless it is being faced.
    fn wall_behind(&self, world: &impl CollisionWorld) -> Option<Wall> {
        let rail = self.mag_from.1.normal;
        if self.ago(T::Mag) < 1.2
            && look_flat(self.yaw).dot(rail) > -0.35
            && let Some(h) = self.wall_ahead(world, -rail, MAG_REACH)
            && Wall::new(&h).normal.dot(rail) > 0.8
        {
            return Some(Wall::new(&h));
        }
        let f = look_flat(self.yaw);
        let r = Vec3::new(-f.z, 0.0, f.x);
        let back = [-f, (-f + r * 0.8).normalize(), (-f - r * 0.8).normalize()];
        // Check back rays first, then side rays so back-to-wall AND side-to-wall SLJ both work.
        let sides: &[Vec3] = &[r, -r];
        back.iter()
            .chain(sides)
            .flat_map(|d| [(1.15, d), (0.35, d)])
            .filter_map(|(up, d)| world.cast_ray(self.pos + Vec3::Y * up, *d, self.cap.radius + SLJ_REACH))
            .filter(|h| h.normal.y.abs() < 0.2 && h.dist > 0.0)
            .min_by(|a, b| a.dist.total_cmp(&b.dist))
            .map(|h| Wall::new(&h))
    }

    /// `Charge` then `UpMovement` in midair with a wall behind or beside. Holding WASD
    /// launches strictly along that horizontal WASD vector (never camera pitch/look bias);
    /// holding NO WASD launches purely straight UP for Height Combos.
    pub(super) fn try_slj(&mut self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        if self.is_reborn() || self.grounded || !self.primed() || self.ago(T::JumpPress) >= tune.buffer || self.honest_fall(-self.vel.y, tune) > tune.slj_fall {
            return false;
        }
        // With a direction held, a tap this close behind a kick is a stray one from
        // the double-tap, and would trade the climb for a dash nobody asked for.
        // Off the rail there is no double tap: there it is meant.
        let bounced = self.ago(T::Mag) <= self.ago(T::Kick) + 0.01;
        let stray = !bounced && self.ago(T::Kick) - self.ago(T::JumpPress) < 0.1 && self.wish.length() > 0.1;
        let Some(wall) = self.wall_behind(world).filter(|_| !stray) else {
            return false;
        };
        self.climb_ready = true;
        if self.wish.length() < 0.1 {
            // Zero WASD held: purely straight UP (zero horizontal drift!), except Mag Bounce pull-back.
            self.vel = Vec3::Y * self.vel.y.max(0.0).hypot((2.0 * tune.gravity_up * tune.slj_height).sqrt());
            if bounced && self.ago(T::Mag) < 1.5 {
                let gap = self.pos.dot(wall.normal) - wall.offset - self.cap.radius;
                self.vel -= wall.normal * ((gap - 0.25) * 1.8).clamp(0.0, 3.0);
            }
        } else {
            // Strict horizontal WASD direction ONLY (transformed by yaw, zero pitch bias,
            // zero unconditional wall-normal pull off axis). Only avoid driving into solid wall behind.
            // During a dropdown (< 1.5 s), retain the tiny 0.03 wall clearance so dropdown dashes never clip the rim.
            let wish = self.wish.normalize();
            let min_off = if self.ago(T::Dropdown) < 1.5 { 0.03 } else { -0.05 };
            let dir = if self.ago(T::Dropdown) < 1.5 {
                (wish + wall.normal * (min_off - wish.dot(wall.normal)).max(0.0)).normalize_or(wall.normal)
            } else if wish.dot(wall.normal) < min_off {
                let tangent = wish - wall.normal * wish.dot(wall.normal);
                tangent.try_normalize().unwrap_or(wall.normal)
            } else {
                wish
            };
            let speed = self.speed().max(self.carry);
            // Fixed clean vertical SLJ arc — NEVER biased by camera pitch!
            let vy = if self.ago(T::Dropdown) < 1.5 { tune.slj_vy * 0.55 } else { tune.slj_vy };
            self.vel = dir * (speed + self.gain(speed, 2.2)).max(tune.slj_speed) + Vec3::Y * vy.max(self.vel.y * 0.6);
        }
        self.carry = 0.0;
        self.spend_charge(tune);
        self.mark(T::Charged);
        self.mark(T::Slj);
        self.trick(Trick::Slj);
        self.kinetic(tune);
        // Straight out of a coil it sets up a coil dash.
        if self.ago(T::Coiled) < 0.8 {
            self.mark(T::CoilJump);
        }
        self.mark(T::Kick);
        self.forget(T::Wallrun);
        self.wall = None;
        self.leave_ground();
        true
    }

    // --- wallruns ----------------------------------------------------------------

    /// Run along a wall beside the left or right arm. Which arm is decided by
    /// where the player looks, so turning round puts the other one on the wall.
    pub(super) fn try_wallrun(&mut self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let moving = self.speed();
        let speed = moving.max(self.carry);
        // A fall that the winch has turned ends in one way only: see `catch_save`.
        if self.hook_debt {
            return false;
        }
        // A dive is a fall on purpose: the wall takes it.
        if speed < 5.0 || self.ago(T::Jump) < 0.06 || (self.honest_fall(-self.vel.y, tune) > 15.0 && !self.catches_falls(tune)) {
            return false;
        }
        // A run is level at best, so Up held since the take-off waits until the jump has
        // given most of its height. A press of its own, or turning round onto the other
        // arm right after kicking off a wallrun, takes the wall at once.
        let turning_back = self.ago(T::LastRun) < 0.9 && !self.arm_used(1 - self.run_side);
        if self.vel.y > RISING && self.ago(T::JumpPress) >= 0.2 && !turning_back {
            return false;
        }
        let v = flat(self.vel) / moving.max(0.01);
        let facing = look_flat(self.yaw);
        let right = Vec3::new(-facing.z, 0.0, facing.x);
        for (side, dir) in [(1, right), (0, -right)] {
            // Kicked off this wall a moment ago with the other arm (including after a Mag Dash!):
            // turning round is enough to catch it again, from further out and with speed intact,
            // regardless of held W/A/S/D strafe keys.
            let mag_chain = self.ago(T::MagDash) < 0.9 && self.run_side != side;
            let other = (self.ago(T::LastRun) < 0.9 || mag_chain) && self.run_side != side;
            // An arm with another run in it does not even need that: leaning back to
            // the wall is enough, or one more press.
            let same = (self.perks.runs > 1 || self.is_reborn())
                && self.ago(T::LastRun) < 0.9
                && self.run_side == side
                && self.ago(T::Kick) > 0.18
                && (self.wish.dot(dir) > 0.3 || self.ago(T::JumpPress) + 0.05 < self.ago(T::Kick));
            let second = other || same;
            let second_reach = if mag_chain { 2.6 } else { SECOND_REACH };
            let back_ok = second || self.ago(T::Quickturn) < 0.8 || speed >= 3.5;
            let hit = self
                .wall_ahead(world, dir, 0.42)
                .or_else(|| self.wall_ahead(world, (dir + facing * 0.7).normalize(), 0.62))
                .or_else(|| back_ok.then(|| self.wall_ahead(world, (dir - facing * 0.7).normalize(), 0.62)).flatten())
                .or_else(|| second.then(|| self.wall_ahead(world, dir, second_reach)).flatten())
                // Straight over an edge the chest is still above it. The hips do.
                .or_else(|| {
                    let h = world.cast_ray(self.pos + Vec3::Y * 0.45, dir, self.cap.radius + 0.42).filter(|_| self.ago(T::Dropdown) < 2.0)?;
                    (h.normal.y.abs() < 0.2 && h.dist > 0.0).then_some(h)
                });
            let Some(hit) = hit else { continue };
            let wall = Wall::new(&hit);
            let double = second && self.run_wall.is_some_and(|w| w.same_as(&wall));
            let gap = (self.pos - hit.point).dot(wall.normal) - self.cap.radius;
            if gap > 0.7 && !double {
                continue;
            }
            // The slanted probe sees a wall before the body is beside it. Starting then
            // would let go again at once, with the arm spent.
            let beside = || world.cast_ray(self.pos + Vec3::Y * 0.45, -wall.normal, self.cap.radius + 0.8).filter(|_| self.ago(T::Dropdown) < 2.0);
            if !double && self.wall_ahead(world, -wall.normal, 1.0f32.max(gap + 0.4)).or_else(beside).is_none() {
                continue;
            }
            // Align wallrun travel direction along incoming velocity (supports backwards wallrunning
            // when facing opposite travel direction, e.g. after a 180° Quickturn or jumping with `S`!).
            let facing_along = facing - wall.normal * facing.dot(wall.normal);
            let v_along = flat(self.vel) - wall.normal * self.vel.dot(wall.normal);
            let allow_back = v_along.length() >= 3.5 || mag_chain || double || self.ago(T::Quickturn) < 0.8;
            let pressing_back = self.wish.dot(facing) < -0.1;
            let want_back = mag_chain || (allow_back && (pressing_back || !double) && v_along.dot(facing_along) < 0.0);
            let ahead = if want_back && v_along.length() > 1.5 {
                v_along.normalize()
            } else if facing_along.length() >= 0.55 {
                facing_along.normalize()
            } else if allow_back && v_along.length() > 1.5 {
                v_along.normalize()
            } else {
                continue;
            };
            // Only reject charging head-first into a wall when not chaining a double/Mag Dash.
            if !double && self.carry <= moving && wall.normal.dot(v) < -0.85 {
                continue;
            }
            // Needs air under the feet, otherwise it is just running next to a wall.
            if world.cast_ray(self.pos + Vec3::Y * 0.3, Vec3::NEG_Y, 0.9).is_some() && self.vel.y < 2.0 {
                continue;
            }
            // Something solid just ahead is a ledge or a dead end, not a run.
            if world.cast_capsule(self.cap, self.pos + Vec3::Y * 0.1 + wall.normal * 0.05, ahead, 2.2).is_some() {
                continue;
            }
            if self.arm_used(side) {
                if self.ago(T::JumpPress) < 0.012 {
                    self.events.push(MoveEvent::Denied(Denied::Arm(side as u8)));
                }
                continue;
            }
            if !self.unfold(world) {
                continue;
            }
            let pace = if double { speed.max(self.run_entry) } else { speed };
            self.begin_run(side, wall, ahead, pace, gap.max(0.0), tune);
            self.run_double = double;
            self.trick(if double { Trick::DoubleWallrun } else { Trick::Wallrun });
            if self.is_reborn() {
                self.reborn_on_wallrun_start(wall.normal);
            }
            return true;
        }
        false
    }

    /// Falling too fast for bare hands, but on purpose, or with gear that has only
    /// just taken hold: the run catches it.
    fn catches_falls(&self, tune: &Tuning) -> bool {
        let rail = self.ago(T::Mag).min(self.ago(T::MagBlocked)) < 0.45 && -self.vel.y < tune.mag_limit * tune.mag_rescue;
        // One dived into gets the time it has taken so far, not the depth.
        let dived = self.dived_from.is_some_and(|(_, vy)| tune.gravity_down * self.ago(T::Dived) - vy < tune.slj_fall);
        self.dive.is_some() || dived || rail || self.ago(T::Hook) < 0.7
    }

    pub(super) fn begin_run(&mut self, side: usize, wall: Wall, ahead: Vec3, speed: f32, gap: f32, tune: &Tuning) {
        self.use_arm(side);
        self.wall = Some(wall);
        self.run_wall = Some(wall);
        self.run_side = side;
        self.run_gap = gap;
        // A deadly fall ends here, if the gear got a hold of it in time.
        if self.ago(T::MagBlocked) < 0.45 {
            self.forget(T::MagBlocked);
            self.trick(Trick::MagFallCancel);
        }
        self.run_fall = if self.dive.take().is_some() { 0.0 } else { self.honest_fall(-self.vel.y, tune).max(0.0) };
        self.fall_peak = 0.0;
        self.run_held = 0.0;
        self.wallrun_corner_t = 0.0;
        self.run_double = false;
        // With the stim in, a run is faster than the legs brought.
        let speed = if self.overdrive > 0.0 { speed.max((speed * tune.overdrive_speed).min(tune.run_speed * tune.overdrive_speed)) } else { speed };
        self.run_pace = speed;
        self.run_entry = speed.max(tune.wallrun_min);
        self.carry = 0.0;
        // Nobody runs up a wall: it goes straight on and sinks from the first step, or
        // with magnets or claws in it, does not even that.
        let sink = if self.holds_level() { 0.0 } else { self.vel.y.clamp(-4.0 * tune.wallrun_sink, -tune.wallrun_sink) };
        self.vel = ahead * speed.max(tune.wallrun_min - 1.6) + Vec3::Y * sink;
        self.forget(T::JumpPress);
        self.mark(T::Wallrun);
        self.mark(T::LastRun);
        self.state = if side == 1 { MoveState::WallrunR } else { MoveState::WallrunL };
        self.state_t = 0.0;
    }

    /// A rail or a clamp takes the weight on a wallrun.
    fn holds_level(&self) -> bool {
        self.loadout.left == LeftGear::MagRail || (self.loadout.left == LeftGear::Clamp && self.powergrip)
    }

    /// Turned round on the wall: the other arm takes over, once.
    fn swap_arms(&mut self, wall: Wall, along: Vec3, speed: f32, tune: &Tuning) -> bool {
        let other = 1 - self.run_side;
        if self.arm_used(other) || self.state_t < tune.wallrun_hold {
            return false;
        }
        self.begin_run(other, wall, -along, speed.max(self.run_entry), 0.0, tune);
        self.run_fall = 0.0;
        self.run_double = true;
        self.trick(Trick::DoubleWallrun);
        true
    }

    pub(super) fn step_wallrun(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(wall) = self.wall else {
            self.enter(MoveState::Air);
            return;
        };
        self.mark(T::Wallrun);
        self.mark(T::LastRun);
        self.run_held = self.state_t;
        // Only motion along the wall counts; the inward press must not add up.
        let along = flat(self.vel) - wall.normal * self.vel.dot(wall.normal);
        let speed = along.length();
        let along = along.normalize_or_zero();
        let facing = look_flat(self.yaw);
        let reversed = facing.dot(along) < -0.6;
        // Quickturn (`Q`) or mouse-turn while holding forward swaps arms on a wall; do NOT hijack Space during backwards wallrunning (`S`)!
        if (input.quickturn || (input.jump && reversed && self.wish.dot(facing) >= -0.1)) && self.swap_arms(wall, along, speed, tune) {
            return;
        }
        // Pressed again, or with that setting on, let go of.
        let off = if self.hold_to_wallrun { !input.jump } else { self.ago(T::JumpPress) < tune.buffer };
        if off && self.state_t >= tune.wallrun_hold {
            let away = facing.dot(wall.normal);
            // Back to the wall with charge: a wall jump instead of a kick.
            if away > if self.wish.length() < 0.1 { 0.3 } else { 0.93 } && self.try_slj(world, tune) {
                return;
            }
            self.run_exit(wall, tune);
            return;
        }
        // A ledge at the end of the run is a grab, not a crash.
        if self.wish.dot(along) > 0.3
            && let Some(l) = self.probe_ledge(world, along, 0.4, 2.3)
            && l.top - self.pos.y > 0.3
            && self.pull_up(world, l, 6.0)
        {
            self.wall = None;
            self.trick(Trick::Ledge);
            return;
        }
        // Speed carries in and lasts at first, then bleeds away faster and faster.
        let time = tune.wallrun_time * if self.is_reborn() { self.reborn_wallrun_scale() } else { self.perks.wallrun };
        let speed = if speed < self.run_entry && self.state_t < 0.3 {
            (speed + 8.0 * dt).min(self.run_entry)
        } else {
            speed - self.run_entry * self.bleed(tune) * 2.0 * (self.state_t / time) / time * dt
        };
        if self.loadout.left == LeftGear::Clamp && self.powergrip {
            if self.climb_the_run(wall, along, world, tune, dt) {
                return;
            }
        } else {
            // On the rail it is a rail: dead level from end to end.
            let vy = if self.holds_level() { 0.0 } else { self.vel.y.min(0.0) - tune.wallrun_gravity / self.perks.wallrun.max(0.5) * dt };
            let press = (self.run_gap * 9.0).clamp(3.0, 13.0);
            self.vel = along * speed - wall.normal * press + Vec3::Y * vy;
            self.slide_move(world, dt);
        }
        self.fall_peak = 0.0;
        self.step_dist += speed * dt;
        if self.step_dist > 1.9 {
            self.step_dist = 0.0;
            self.events.push(MoveEvent::Step);
        }
        if let Some((d, n)) = self.probe_ground(world, 0.03)
            && self.vel.y <= 0.0
        {
            self.pos.y -= d - GAP;
            self.grounded = true;
            self.ground_normal = n;
            self.vel.y = 0.0;
            self.enter(MoveState::Run);
            return;
        }
        // Must reach further than the entry probes, or runs drop as they start.
        // Hip height counts too, so running along the top of a wall holds.
        let reach = 1.0f32.max(self.run_gap + 0.4);
        let attached = self.wall_ahead(world, -wall.normal, reach).or_else(|| {
            let h = world.cast_ray(self.pos + Vec3::Y * 0.45, -wall.normal, self.cap.radius + reach)?;
            (h.normal.y.abs() < 0.2 && h.dist > 0.0).then_some(h)
        });
        if let Some(h) = &attached {
            // Follow gently curved or faceted walls and reset corner persistence.
            self.wallrun_corner_t = 0.0;
            self.run_gap = (h.dist - self.cap.radius).max(0.0);
            let w = Wall::new(h);
            if w.normal.dot(wall.normal) > 0.8 {
                self.wall = Some(w);
                self.run_wall = Some(w);
            }
        } else {
            // Authentic 200 ms wallrun corner persistence for Cut Dashes & Wrap-Arounds!
            self.wallrun_corner_t += dt;
        }
        let corner_lost = attached.is_none() && self.wallrun_corner_t >= 0.20;
        if self.state_t > time
            || corner_lost
            || (flat(self.vel).dot(along) < 3.5 && !(self.loadout.left == LeftGear::Clamp && self.powergrip && self.run_pace > 3.5))
            || self.wants_off(input)
        {
            if self.is_reborn() {
                self.reborn_on_wallrun_exit(wall.normal, false);
            }
            self.wall = None;
            // Drop the inward press so leaving at a corner flies straight.
            let v = flat(self.vel);
            self.vel -= wall.normal * v.dot(wall.normal);
            self.enter(MoveState::Air);
        }
    }

    /// With the clamp's hold on, a wallrun goes where the view does: up the wall,
    /// down it, or level without sinking. True when it ended over the top.
    fn climb_the_run(&mut self, wall: Wall, along: Vec3, world: &impl CollisionWorld, tune: &Tuning, dt: f32) -> bool {
        // A few degrees either way are just looking about.
        let lean = ((self.pitch.abs() - 0.14) / 0.85).clamp(0.0, 1.0) * self.pitch.signum();
        let want = lean * if lean > 0.0 { tune.grip_up } else { tune.grip_down };
        let vy = self.vel.y + (want - self.vel.y) * (1.0 - (-9.0 * dt).exp());
        let time = tune.wallrun_time * self.perks.wallrun;
        self.run_pace -= self.run_entry * self.bleed(tune) * 2.0 * (self.state_t / time) / time * dt;
        let pace = self.run_pace * (1.0 - 0.55 * lean.abs());
        let press = (self.run_gap * 9.0).clamp(3.0, 13.0);
        self.vel = along * pace - wall.normal * press + Vec3::Y * vy;
        self.slide_move(world, dt);
        // Something in the way takes the pace for real.
        self.run_pace = self.run_pace.min(self.vel.dot(along).max(0.0) + self.run_pace * 0.56);
        // The top of the wall: over it.
        if lean > 0.2
            && let Some(l) = self.probe_ledge(world, -wall.normal, 0.6, 2.3)
            && self.pull_up(world, l, 5.4)
        {
            self.wall = None;
            self.trick(Trick::Ledge);
            return true;
        }
        false
    }

    /// Kick off a wallrun, or a moment after it: a dash early on, an ordinary kick
    /// later.
    pub(super) fn run_exit(&mut self, wall: Wall, tune: &Tuning) {
        let along = flat(self.vel) - wall.normal * self.vel.dot(wall.normal);
        // Going up or down the wall borrowed some of the pace; it comes back here.
        let speed = along.length().max(tune.wallrun_min * 0.8).max(if self.loadout.left == LeftGear::Clamp && self.powergrip { self.run_pace } else { 0.0 });
        let held = self.run_held + if self.state.is_wallrun() { 0.0 } else { self.ago(T::Wallrun) };
        let incoming_ok = speed.max(self.run_entry).max(self.run_fall) >= 13.5
            || self.ago(T::Charged) < 2.5
            || self.ago(T::Hook) < 2.2
            || self.ago(T::MagDash) < 1.2
            || self.run_double;
        if incoming_ok && (tune.wallrun_hold..=tune.dash_close).contains(&held) {
            self.wallrun_dash(wall.normal, speed, held, tune);
        } else {
            self.vel = self.off(wall.normal, speed + 0.6, tune) + Vec3::Y * tune.kick_vy;
            self.trick(Trick::WallKick);
        }
        if self.is_reborn() {
            self.reborn_on_wallrun_exit(wall.normal, true);
        }
        self.forget(T::Wallrun);
        self.mark(T::Kick);
        self.wall = None;
        self.leave_ground();
    }

    /// Which way feet push off a wall: where the player looks, all of it. Only keys that
    /// say nothing of forward mean another way. Into the wall it goes along it, and
    /// always just far enough off not to scrape.
    fn off(&self, normal: Vec3, speed: f32, tune: &Tuning) -> Vec3 {
        let facing = look_flat(self.yaw);
        let want = self.wish.try_normalize().filter(|w| w.dot(facing) < 0.3).unwrap_or(facing);
        let level = |v: Vec3| v - normal * v.dot(normal);
        // Straight at the wall there is no way on; then it is the way things were going.
        let along = [want, facing, flat(self.vel)].map(level).into_iter().find(|v| v.length() > 0.2 || want.dot(normal) > 0.9).map_or(Vec3::ZERO, Vec3::normalize_or_zero);
        let out = (want.dot(normal) * speed).max(tune.kick_out).min(speed);
        along * (speed * speed - out * out).max(0.0).sqrt() + normal * out
    }

    /// Out of a wallrun while it is fresh: all the speed and a push on top, the way the
    /// player looks. What came before the run decides how much, and what it is called.
    fn wallrun_dash(&mut self, normal: Vec3, speed: f32, held: f32, tune: &Tuning) {
        let coiled = self.ago(T::CoilJump) < 3.0;
        let dropped = self.run_fall >= 8.0;
        let hooked = self.ago(T::Hook) < 2.2;
        let dove = self.ago(T::Dive) < 2.5;
        // By itself the wall gives a push. The speed is in what led up to it.
        let charged = self.ago(T::Charged) < 2.5;
        let mut gain = if charged { tune.dash_charged } else { tune.dash_bare };
        for (did, extra) in [(self.run_double, tune.dash_double), (coiled, tune.dash_coil), (hooked, tune.dash_hooked)] {
            gain += if did { extra } else { 0.0 };
        }
        if dropped {
            gain += (self.run_fall * tune.drop_convert).min(3.0);
        }
        let fade = if self.run_double && held <= 0.25 { dash_fade(tune, held).max(0.85) } else { dash_fade(tune, held) };
        let to = self.kicked(tune, speed, gain * fade);
        self.vel = self.off(normal, to, tune) + Vec3::Y * tune.dash_vy;
        self.last_dash = Some(Dash { ms: held * 1000.0, from: speed, to, charged });
        self.forget(T::CoilJump);
        let name = if hooked {
            Trick::GrappleWallDash
        } else if dropped {
            Trick::DropDash
        } else if coiled {
            self.mark(T::CoilDash);
            Trick::CoilDash
        } else if self.run_double {
            Trick::DoubleWallrunDash
        } else if dove {
            Trick::DownshiftDash
        } else if charged {
            Trick::ChargedDash
        } else {
            Trick::WallrunDash
        };
        self.trick(name);
    }
}
