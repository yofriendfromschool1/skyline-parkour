//! A simple runner that follows waypoints with the real controller. Tests use it
//! to prove links and courses are possible; the client uses it for `--bot`.

use crate::GameMode;
use crate::loadout::{BackGear, LeftGear};
use crate::movement::{MoveInput, MoveState, PlayerSim, Tuning, VaultMode, look_flat, yaw_of};
use crate::traffic::Traffic;
use crate::world::CollisionWorld;
use glam::{Vec2, Vec3};

/// How to get *to* a waypoint from the previous one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Leg {
    Run,
    /// Jump at the edge. Rolls on landing if the drop needs it.
    Jump,
    LongJump,
    /// Jump at a wall, climb it and pull up.
    Climb,
    /// Jump straight for a platform edge above.
    Ledge,
    /// Up between two walls: a crisp boost off each, then climb out.
    Chimney,
    /// Jump at the edge and run along the wall on the given side (+1 right).
    Wallrun(f32),
    /// Bounce along a canyon with walls on both sides; first wall as above.
    Corridor(f32),
    Zip,
    Pad,
    /// Touch down from a flight (pad or cable), no jump.
    Land,
    /// Slide under something on the way.
    Slide,
    /// Up or over on the winch, by a hold on the way there.
    Hook(Vec3),
    /// Through a point in the air, under a wing.
    Glide,
    /// Jump into a horizontal Swing Bar and launch across the gap.
    SwingBar,
    /// Climb a vertical steel lattice Truss or yellow pipe to the roof.
    Truss,
    /// Step into a mechanical updraft turbine column and ride it up to the landing roof.
    Updraft,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Waypoint {
    pub pos: Vec3,
    pub leg: Leg,
}

impl Waypoint {
    pub fn new(pos: Vec3, leg: Leg) -> Self {
        Self { pos, leg }
    }
}

/// The runner wants the height of a kick, not the speed of a dash: it waits until
/// a wallrun is past that.
const DASH_OVER: f32 = 0.47;

pub struct Bot {
    pub path: Vec<Waypoint>,
    pub next: usize,
    /// Seconds spent on the current leg.
    pub leg_t: f32,
    from: Vec3,
    yaw: f32,
    tap: bool,
    airborne: bool,
    slide_t: f32,
    /// The side of the last wall run along on this leg.
    kicked: f32,
    /// Jump is being held since the last take-off.
    held: bool,
    backing: bool,
    /// Backed up as far as the floor goes: from here it has to do.
    cornered: bool,
    /// The vault key is down.
    swapping: bool,
    /// Square to the last wall climbed: which way a shaft's walls face each other.
    shaft: Vec3,
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

impl Bot {
    pub fn new(path: Vec<Waypoint>, start: Vec3) -> Self {
        Self { path, next: 0, leg_t: 0.0, from: start, yaw: 0.0, tap: false, airborne: false, slide_t: 0.0, kicked: 0.0, held: false, backing: false, cornered: false, swapping: false, shaft: Vec3::ZERO }
    }

    pub fn done(&self) -> bool {
        self.next >= self.path.len()
    }

    /// Input for this tick. Call once per simulation step.
    pub fn think(&mut self, p: &PlayerSim, world: &impl CollisionWorld, dt: f32) -> MoveInput {
        self.leg_t += dt;
        self.arrive(p);
        // Missed a step up: go back to whichever waypoint this floor belongs to.
        if p.grounded
            && self.airborne
            && self.leg_t > 0.6
            && self.path.get(self.next).is_some_and(|w| w.pos.y - p.pos.y > 3.5 && matches!(w.leg, Leg::Ledge | Leg::Chimney))
            && let Some(back) = (0..self.next).rev().take(12).find(|&i| {
                let d = self.path[i].pos - p.pos;
                d.y.abs() < 0.7 && flat(d).length() < 5.0
            })
        {
            // Already up there: standing on it is enough to have arrived.
            self.next = back;
            self.from = p.pos;
            self.leg_t = 0.0;
            self.airborne = true;
            self.backing = false;
        }
        let Some(wp) = self.path.get(self.next).copied() else {
            return MoveInput { yaw: self.yaw, ..Default::default() };
        };
        let to = flat(wp.pos - p.pos);
        let dist = to.length();
        let mut input = MoveInput { wish: Vec2::Y, ..Default::default() };
        if dist > 0.3 {
            self.yaw = yaw_of(to);
        }
        if !p.grounded {
            self.airborne = true;
        }
        // On foot, follow the line between waypoints: beams and booms are narrow.
        if wp.leg == Leg::Run
            && p.grounded
            && let Some(prev) = self.next.checked_sub(1).map(|i| self.path[i].pos)
        {
            let line = flat(wp.pos - prev);
            let len = line.length();
            if len > 2.0 {
                let dir = line / len;
                let along = flat(p.pos - prev).dot(dir).clamp(0.0, len);
                let off = flat(p.pos - prev - dir * along).length();
                if (0.25..3.0).contains(&off) {
                    let aim = prev + dir * (along + 1.6 + p.speed() * 0.12).min(len);
                    self.yaw = yaw_of(flat(aim - p.pos));
                    // Slow down until back on it.
                    if off > 0.5 && p.speed() > 5.0 {
                        input.wish.y = 0.0;
                    }
                }
            }
        }

        // Ease off before a sharp turn on a small roof.
        if let Some(after) = self.path.get(self.next + 1)
            && p.grounded
            && wp.leg != Leg::Zip
        {
            // Platforms overhead are grabbed from a jog, not a sprint.
            if after.leg == Leg::Ledge && after.pos.y > wp.pos.y + 1.5 && dist < 3.0 && p.speed() > 3.5 {
                input.wish.y = 0.0;
            }
            let turn = to.normalize_or_zero().dot(flat(after.pos - wp.pos).normalize_or_zero());
            if turn < 0.6 && dist < p.speed() * 0.45 {
                input.wish.y = if p.speed() > 5.0 { 0.0 } else { 0.5 };
            }
        }

        let ahead = look_flat(self.yaw);
        let lead = 0.3 + p.speed() * 0.045;
        let at_edge = p.grounded && world.cast_ray(p.pos + ahead * lead + Vec3::Y * 0.5, Vec3::NEG_Y, 1.5).is_none();
        let mut jump = false;
        if p.state == MoveState::Truss && wp.leg != Leg::Truss {
            input.wish.y = -1.0;
            input.down = p.state_t > 0.21;
            input.yaw = self.yaw;
            return input;
        }
        match wp.leg {
            Leg::Land if p.state == MoveState::Glide => {
                // Down on the near half of it, for there is a lot of pace to lose.
                let short = to.normalize_or_zero() * 7.0f32.min(dist * 0.5);
                self.fly_at(wp.pos - short, p, &mut input);
                // Right over it, the wing has done its part.
                let low = p.pos.y - wp.pos.y < 2.0 && world.cast_ray(p.pos + Vec3::Y * 0.2, Vec3::NEG_Y, 2.2).is_some();
                input.back = (low || dist < 4.0 && p.pos.y - wp.pos.y > 3.0) && !self.tap;
                self.tap = input.back;
            }
            Leg::Land | Leg::Run if !p.grounded && (wp.leg == Leg::Land || p.pos.y > wp.pos.y + 2.0) => self.drop_onto(wp.pos, p, &mut input),
            Leg::Run | Leg::Pad | Leg::Land => {}
            // Off an edge a jump carries far: brake what would be too much.
            Leg::Jump | Leg::LongJump if !p.grounded && self.airborne && self.too_far(wp.pos, p) => self.drop_onto(wp.pos, p, &mut input),
            Leg::Jump => jump = at_edge,
            Leg::LongJump => {
                jump = at_edge;
                input.charge = at_edge;
            }
            // Held only while the edge is out of reach: into something low it
            // would mean a springboard.
            // At the pace of a jump off an edge there is no catching hold of a wall.
            Leg::Climb if !p.grounded && self.airborne && !self.held && p.speed() > 13.4 && dist < p.speed() * 0.6 => input.wish.y = -1.0,
            Leg::Climb => jump = at_edge || (!p.grounded && self.held && wp.pos.y - p.pos.y > 2.2) || (p.grounded && dist < 2.2),
            // Vaulted up and over it already: down onto it, not past it.
            Leg::Ledge if !p.grounded && p.state != MoveState::Vault && p.pos.y > wp.pos.y + 0.15 => self.drop_onto(wp.pos, p, &mut input),
            Leg::Ledge => {
                let rise = wp.pos.y - p.pos.y;
                // Ran underneath the platform: back out for another go.
                if p.grounded && rise > 1.2 {
                    self.backing = if self.cornered { dist < 1.0 } else if self.backing { dist < 3.5 } else { dist < 2.3 };
                    self.cornered &= dist >= 1.0;
                } else {
                    (self.backing, self.cornered) = (false, false);
                }
                if self.backing {
                    let away = flat(self.from - wp.pos).normalize_or_zero();
                    // No floor behind, or a wall: this is all the room there is.
                    let wall = world.cast_ray(p.pos + Vec3::Y * 1.15, away, 0.6).is_some();
                    let floor = !wall && world.cast_ray(p.pos + away * 0.7 + Vec3::Y * 0.5, Vec3::NEG_Y, 1.0).is_some();
                    self.backing = floor;
                    self.cornered = !floor;
                    if floor {
                        self.yaw = yaw_of(away);
                        input.wish.y = 0.6;
                    }
                }
                // One right beside, a pull up: on the spot first, and leaning over to it only
                // once hands can reach it, or the head is under it.
                let beside = dist < 1.75 && rise > 1.9;
                if beside && !self.backing {
                    input.wish.y = if !p.grounded && rise < 2.2 || p.grounded && p.speed() > 1.0 { input.wish.y * !p.grounded as u8 as f32 } else { 0.0 };
                }
                // Wait until any old momentum has turned toward the platform.
                // Flat against the wall below it there is none, and no need to wait.
                let at_wall = world.cast_ray(p.pos + Vec3::Y * 1.15, ahead, 0.7).is_some();
                let turned = at_wall || beside && p.speed() < 1.0 || p.vel.dot(ahead) > (p.speed() * 0.75).max(0.5);
                jump = !self.backing && if p.grounded { rise > 0.5 && dist < 4.4 && turned && !(beside && self.held) } else { rise > 1.45 };
            }
            Leg::Chimney if p.grounded => {
                // Walk up to the pillar, then a fresh press starts the climb.
                input.wish.y = if p.speed() > 5.0 { 0.0 } else { 1.0 };
                let face = world.cast_ray(p.pos + Vec3::Y * 1.15, ahead, 0.75).is_some();
                jump = face && !self.held;
            }
            Leg::Chimney => {
                // Flying at the exit, let go once it is at hip height, or it turns
                // into a springboard off the edge.
                jump = p.state == MoveState::WallClimb || wp.pos.y - p.pos.y > if p.vel.dot(to) > 0.0 { 1.5 } else { 0.0 };
                match p.wall_normal() {
                    // Reborn kicks off any climb, whichever way it looks: late, for the
                    // height of the climb first, and straight across.
                    Some(n) if p.state == MoveState::WallClimb && p.mode == GameMode::Reborn => {
                        self.yaw = yaw_of(-n);
                        self.shaft = n;
                        let topping = wp.pos.y - p.pos.y < 5.0 && to.dot(-n) > 0.0;
                        jump = topping || !(0.3..0.42).contains(&p.state_t);
                    }
                    Some(n) if p.state == MoveState::WallClimb => {
                        self.yaw = yaw_of(-n);
                        // In reach of the exit: just finish the climb.
                        let topping = wp.pos.y - p.pos.y < 5.0 && to.dot(-n) > 0.0;
                        if p.wcb_charges > 0 && !topping {
                            // Let go, flick round and up, press again: a crisp boost.
                            self.yaw = yaw_of(n);
                            input.pitch = 1.0;
                            jump = p.state_t > 0.045;
                        }
                    }
                    _ if !p.grounded && wp.pos.y > p.pos.y + 0.2 => {
                        // Keep flying at the opposite wall.
                        let mut v = flat(p.vel);
                        // In Reborn, square to the walls: a kick at a slant drifts out of the shaft.
                        if p.mode == GameMode::Reborn {
                            v = self.shaft * v.dot(self.shaft);
                        }
                        if v.length() > 1.0 {
                            self.yaw = yaw_of(v);
                        }
                        // In Reborn the far wall wants a press of its own, as it is reached.
                        if p.mode == GameMode::Reborn && world.cast_ray(p.pos + Vec3::Y * 1.15, look_flat(self.yaw), 0.75).is_some() {
                            jump = !self.held;
                        }
                    }
                    // Over the exit: drop onto it, no more steering about.
                    _ if !p.grounded && dist < 0.8 => input.wish = Vec2::ZERO,
                    _ => {}
                }
            }
            Leg::Wallrun(side) => {
                let line = flat(wp.pos - self.from).normalize_or_zero();
                if p.state.is_wallrun() {
                    self.yaw = yaw_of(line);
                    let left = flat(wp.pos - p.pos).dot(line);
                    jump = p.state_t < 0.1;
                    // Kick only when the run alone will not make it; kicks throw wide.
                    let time = (left - 1.5).max(0.0) / p.speed().max(5.0);
                    let low = p.pos.y + p.vel.y * time - 2.1 * time * time < wp.pos.y - 0.25;
                    if p.state_t > DASH_OVER && ((left < 6.0 && low) || (p.state_t > 1.1 && left > 3.0)) {
                        // The kick goes where the view points: at the landing.
                        self.yaw = yaw_of(to);
                        jump = self.tap;
                        self.tap = !self.tap;
                        self.kicked = side;
                    }
                    // Run clean past the landing: let go of the wall, down onto the floor.
                    if left < -0.5 {
                        input.down = true;
                        jump = false;
                        self.kicked = side;
                    }
                } else if p.grounded {
                    self.yaw = yaw_of(to);
                    jump = at_edge;
                } else if self.kicked != 0.0 {
                    // The wall is behind: on to the far side.
                    self.drop_onto(wp.pos, p, &mut input);
                } else {
                    self.yaw = yaw_of(line) - side * 0.18;
                    jump = true;
                    if p.flow.chain > 0 && p.wall_normal().is_none() && self.leg_t > 1.2 {
                        self.yaw = yaw_of(to);
                    }
                }
            }
            Leg::Corridor(side) => {
                let line = flat(wp.pos - self.from).normalize_or_zero();
                let left = flat(wp.pos - p.pos).dot(line);
                if p.state.is_wallrun() {
                    self.yaw = yaw_of(line);
                    jump = p.state_t < 0.1;
                    if p.state_t > DASH_OVER && (p.state_t > 0.95 || left < 7.0) {
                        // Across to the other wall, or out at the end of it.
                        let on = if p.state == MoveState::WallrunR { 1.0 } else { -1.0 };
                        self.yaw = if left < 7.0 { yaw_of(to) } else { yaw_of(line) + on * 0.55 };
                        jump = self.tap;
                        self.tap = !self.tap;
                    }
                } else if p.grounded && left > 0.0 {
                    self.yaw = yaw_of(line) - side * 0.12;
                    jump = at_edge;
                } else if p.grounded {
                    // Landed past the mark: walk back to it.
                    self.yaw = yaw_of(to);
                } else if self.airborne && p.vel.y > -11.0 && left > 7.0 {
                    // Off one wall, over to the other.
                    let lean = if self.kicked != 0.0 { -self.kicked * 0.4 } else { side * 0.2 };
                    self.yaw = yaw_of(line) - lean;
                    jump = true;
                } else if self.airborne {
                    self.drop_onto(wp.pos, p, &mut input);
                }
                match p.state {
                    MoveState::WallrunR => self.kicked = 1.0,
                    MoveState::WallrunL => self.kicked = -1.0,
                    _ => {}
                }
            }
            Leg::Zip => {
                jump = p.grounded && dist < 2.6;
            }
            Leg::SwingBar => {
                if p.state == MoveState::SwingBar {
                    // Wait until forward swing momentum builds, then launch cleanly across the canyon!
                    jump = p.state_t > 0.16 && !self.held;
                } else if p.grounded {
                    // Swung past the mark: walk back, without another leap.
                    let past = to.dot(flat(wp.pos - self.from)) < 0.0;
                    // A press, not a hold: whatever was held on the way would not count.
                    jump = !past && (at_edge || dist < 3.0) && !self.held;
                } else {
                    jump = false;
                }
            }
            Leg::Truss => {
                if p.state == MoveState::Truss {
                    if let Some(n) = p.wall_normal() {
                        self.yaw = yaw_of(-n);
                    }
                    input.wish.y = 1.0;
                    jump = false;
                } else {
                    input.wish.y = 1.0;
                    jump = wp.pos.y > p.pos.y + 1.5 && dist < 1.5 && !self.held;
                }
            }
            Leg::Updraft => {
                let rise_left = wp.pos.y - p.pos.y;
                if rise_left > 0.3 {
                    // Stay centered inside the turbine column until above the target roofline!
                    let to_fan = flat(self.from - p.pos);
                    if to_fan.length() > 0.65 {
                        self.yaw = yaw_of(to_fan);
                        input.wish.y = (to_fan.length() * 0.45).clamp(0.25, 0.85);
                    } else {
                        self.yaw = yaw_of(to);
                        input.wish.y = 0.0;
                    }
                } else {
                    // Cleared the lip: sprint cleanly onto the landing deck!
                    self.yaw = yaw_of(to);
                    input.wish.y = 1.0;
                }
                jump = false;
            }
            Leg::Hook(hold) if p.loadout.left == LeftGear::Grappler => {
                let eye = p.anchor() + Vec3::Y * p.eye_height();
                let line = hold - eye;
                if self.kicked == 0.0 {
                    // Up to the edge, or right to where it is in reach, and off.
                    self.yaw = yaw_of(flat(line));
                    input.pitch = (line.y / line.length()).asin();
                    let reach = Tuning::default().hook_range - 0.6;
                    let foot = p.grounded && flat(line).length() < 7.0;
                    if foot && p.speed() > 3.0 {
                        input.wish.y = 0.0;
                    }
                    jump = at_edge && !foot;
                    input.charge = at_edge && !foot;
                    let up = !p.grounded && p.vel.y < 2.5;
                    if line.length() < reach && (foot && p.speed() < 5.0 || up) && p.hook.is_none() {
                        input.left = !self.tap;
                        self.tap = !self.tap;
                    }
                    if p.state == MoveState::Swing {
                        self.kicked = 1.0;
                    }
                } else if p.state == MoveState::Swing {
                    self.yaw = yaw_of(flat(line));
                } else if !p.grounded && p.pos.y > wp.pos.y + 0.3 {
                    self.drop_onto(wp.pos, p, &mut input);
                } else {
                    jump = !p.grounded && wp.pos.y - p.pos.y > 0.3;
                    // Missed: once more from the ground.
                    if p.grounded && !(p.pos.y - wp.pos.y).abs().le(&0.8) {
                        self.kicked = 0.0;
                    }
                }
            }
            Leg::Hook(_) => {}
            Leg::Glide if p.state == MoveState::Glide => self.fly_at(wp.pos, p, &mut input),
            Leg::Glide => {
                // Classic Long Jump into Glide off tall launch edges.
                input.charge = at_edge;
                jump = at_edge;
                if !p.grounded && p.vel.y < 1.0 && p.loadout.back == BackGear::Glider {
                    input.back = !self.tap;
                    self.tap = !self.tap;
                }
            }
            Leg::Slide => {
                if self.slide_t <= 0.0 && dist < 5.5 && p.speed() > 6.0 {
                    self.slide_t = 0.9;
                }
                self.slide_t -= dt;
                input.down = self.slide_t > 0.0;
            }
        }
        // Something in the way: over it by hand. High where the way leads up, low and
        // fast where it goes on.
        let up = wp.pos.y - p.pos.y > 1.6 && dist < 6.0;
        // At the edge of a roof Speed is a leap of its own; the crossings want a jump.
        let want = if up || !matches!(wp.leg, Leg::Run | Leg::Slide) { VaultMode::Monkey } else { VaultMode::Speed };
        self.swapping = p.vault_mode != want && !self.swapping;
        input.swap = self.swapping;
        if !jump && !self.held && !p.state.is_wallrun() && p.vault_soon(0.12, world, &Tuning::default()) {
            jump = true;
        }
        // A little short of a roof: hands on the edge.
        jump |= !p.grounded && p.vel.y < 4.0 && !p.state.is_wallrun() && !matches!(wp.leg, Leg::Chimney | Leg::Ledge) && p.state != MoveState::Glide && p.edge_ahead(world);
        input.jump = jump;
        self.held = jump;

        // Time the roll: Down right before impact.
        if !p.grounded && p.vel.y < -12.0 && p.state != MoveState::Glide {
            let look = -p.vel.y * 0.07;
            input.down = world.cast_ray(p.pos + Vec3::Y * 0.2, Vec3::NEG_Y, look + 0.2).is_some();
        }
        input.yaw = self.yaw;
        // Turning back is at full pace at once, which on a small platform leads off its other
        // side. Gently, the nearer it is; and for a platform overhead hardly more than on the
        // spot, or the jump is under it before it is up.
        if p.grounded && input.wish.x == 0.0 && input.wish.y > 0.0 && p.speed() > 1.5 && flat(p.vel).dot(look_flat(self.yaw)) < -0.2 * p.speed() && !p.state.is_wallrun() {
            input.wish.y = if wp.leg == Leg::Ledge { 0.09 } else { input.wish.y * (dist * 0.3).clamp(0.2, 1.0) };
        }
        input
    }

    /// Look left and right: down in the street, wait for whatever would be there by the
    /// time one is. Whoever is in the way already runs on.
    pub fn mind_traffic(&self, input: &mut MoveInput, p: &PlayerSim, traffic: &Traffic, clock: f64) {
        if !p.grounded || p.pos.y > 2.5 || input.wish.length() < 0.1 {
            return;
        }
        let ahead = look_flat(input.yaw);
        let right = Vec3::new(-ahead.z, 0.0, ahead.x);
        let way = (ahead * input.wish.y + right * input.wish.x).normalize_or_zero();
        // Struck within the next second and a half, going at this pace or standing here.
        let struck = |pace: f32| {
            (1..=30).any(|k| {
                let t = k as f32 * 0.05;
                let at = p.pos + way * pace * t;
                traffic.near(at, 9.0, clock + t as f64).any(|(c, pose)| (-1..=1).any(|o| traffic.hit(c, &pose, at + way * o as f32 * 0.8, 0.8, 1.8).is_some()))
            })
        };
        if struck(p.speed().max(8.0)) && !struck(0.0) {
            (input.wish, input.jump) = (Vec2::ZERO, false);
        }
    }

    /// Under a wing: turn to a point, and hold the nose so as to come in at its height.
    fn fly_at(&mut self, spot: Vec3, p: &PlayerSim, input: &mut MoveInput) {
        let to = spot - p.pos;
        self.yaw = yaw_of(flat(to));
        let speed = p.speed().max(8.0);
        let climb = to.y / (flat(to).length() / speed).max(0.25) + Tuning::default().glide_sink;
        let nose = if climb < 0.0 { climb / 16.0 } else { climb / ((speed - 9.0).max(1.0) * 0.55) };
        input.pitch = nose.clamp(-0.85, 0.5).asin();
        input.wish = Vec2::ZERO;
    }

    /// Whether this flight goes well past a spot.
    fn too_far(&self, spot: Vec3, p: &PlayerSim) -> bool {
        let to = flat(spot - p.pos);
        flat(p.vel).dot(to.normalize_or_zero()) * Self::time_to(spot, p) > to.length() + 1.0
    }

    /// Seconds until a fall gets down to the height of a spot.
    fn time_to(spot: Vec3, p: &PlayerSim) -> f32 {
        let rise = p.vel.y.max(0.0);
        let top = p.pos.y + rise * rise / 40.0;
        let fall = (-p.vel.y).max(0.0);
        rise / 20.0 + ((fall * fall + 46.0 * (top - spot.y).max(0.0)).sqrt() - fall) / 23.0
    }

    /// Steer a fall onto a spot: turn to it, and carry no more speed than gets there.
    fn drop_onto(&mut self, spot: Vec3, p: &PlayerSim, input: &mut MoveInput) {
        let to = flat(spot - p.pos);
        let want = to / Self::time_to(spot, p).max(0.15);
        let off = want - flat(p.vel);
        if to.length() > 0.3 {
            self.yaw = yaw_of(to);
        }
        let ahead = look_flat(self.yaw);
        let right = Vec3::new(-ahead.z, 0.0, ahead.x);
        input.wish = if off.length() < 0.8 { Vec2::ZERO } else { Vec2::new(off.dot(right), off.dot(ahead)).normalize() };
    }

    fn arrive(&mut self, p: &PlayerSim) {
        // Onto the pad or updraft turbine sooner than planned: up it goes all the same.
        if p.vel.y > 9.0 && self.path[self.next..].iter().take(2).map(|w| w.leg).eq([Leg::Run, Leg::Pad]) {
            self.next += 1;
        }
        if !p.grounded && (p.vel.y > 3.5 || p.pos.y > self.path[self.next].pos.y + 3.0) && self.path[self.next..].iter().take(2).map(|w| w.leg).eq([Leg::Run, Leg::Updraft]) {
            self.from = p.pos;
            self.next += 1;
            self.leg_t = 0.0;
        }
        let Some(wp) = self.path.get(self.next) else { return };
        let d = wp.pos - p.pos;
        let near = flat(d).length();
        let line = flat(wp.pos - self.from).normalize_or_zero();
        let passed = flat(d).dot(line) < 0.0 && near < 6.0;
        let level = d.y.abs() < 0.8;
        let reached = match wp.leg {
            Leg::Zip => p.state == MoveState::Zipline,
            Leg::Truss => p.grounded && level && near < 4.0,
            Leg::Updraft => p.grounded && d.y.abs() < 1.4 && (near < 4.5 || passed),
            Leg::SwingBar => p.grounded && level && self.airborne && (near < 3.5 || passed),
            Leg::Pad => p.vel.y > 9.0,
            Leg::Glide => p.state == MoveState::Glide && (d.length() < 2.0 || flat(d).dot(flat(p.vel)) < 0.0),
            Leg::Run | Leg::Slide => (near < 0.9 || (passed && near < 2.5)) && d.y.abs() < 1.6,
            Leg::Land => p.grounded && level && self.airborne && near < 14.0,
            _ => p.grounded && level && self.airborne && (near < 1.6 || passed || near < 5.0),
        };
        if reached {
            self.from = p.pos;
            self.next += 1;
            self.leg_t = 0.0;
            self.airborne = false;
            self.tap = false;
            self.kicked = 0.0;
        }
    }
}
