//! First-person kinematic parkour controller.
//!
//! A pure state machine: `step` takes last state + input + a [`CollisionWorld`]
//! and advances exactly one [`crate::SIM_DT`]. No engine types, no randomness,
//! no wall-clock time, so the same inputs always give the same run.

mod gear;
pub use gear::Senses;

use crate::loadout::{LeftGear, Loadout, Perks};
pub use crate::tricks::{Flow, Grade, MAX_TIER, Trick};
use crate::world::{Capsule, CollisionWorld, Features, Hit};
use glam::{Vec2, Vec3};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MoveState {
    #[default]
    Idle,
    Run,
    Air,
    /// Legs tucked in midair.
    Coil,
    /// Hanging from an edge after a dropdown.
    Hang,
    Crouch,
    Slide,
    Roll,
    Vault,
    Mantle,
    WallrunL,
    WallrunR,
    WallClimb,
    Zipline,
    /// Pulled along by the winch.
    Swing,
    /// Holding still on a wall by rail or clamp.
    MagHang,
    /// Coming down a wall under control.
    WallSlide,
    Glide,
    Stagger,
    Dead,
}

impl MoveState {
    pub fn label(self) -> &'static str {
        match self {
            Self::Idle => "IDLE",
            Self::Run => "RUN",
            Self::Air => "AIR",
            Self::Coil => "COIL",
            Self::Hang => "HANG",
            Self::Crouch => "CROUCH",
            Self::Slide => "SLIDE",
            Self::Roll => "ROLL",
            Self::Vault => "VAULT",
            Self::Mantle => "LEDGE",
            Self::WallrunL => "WALLRUN L",
            Self::WallrunR => "WALLRUN R",
            Self::WallClimb => "WALL CLIMB",
            Self::Zipline => "ZIPLINE",
            Self::Swing => "GRAPPLE",
            Self::MagHang => "WALL HANG",
            Self::WallSlide => "WALL SLIDE",
            Self::Glide => "GLIDE",
            Self::Stagger => "STAGGER",
            Self::Dead => "DOWN",
        }
    }

    pub fn is_wallrun(self) -> bool {
        matches!(self, Self::WallrunL | Self::WallrunR)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MoveEvent {
    Trick(Trick),
    Jump,
    /// A technique hit its tight timing window.
    Clean,
    /// A combo ended and its points are safe: score and number of moves.
    Banked { score: f32, chain: u32 },
    Step,
    Land { impact: f32 },
    HardLanding { damage: f32 },
    MatLanding,
    Died,
    Respawned,
    /// Electrical discharge at a wall.
    Spark(Vec3),
    /// Gear refused: nothing in reach, too fast, or not recharged.
    GearDenied,
    Overdrive,
    HookFired(Vec3),
    HookMissed,
    HookReleased,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct MoveInput {
    /// x = strafe right, y = forward; magnitude is clamped to 1.
    pub wish: Vec2,
    pub yaw: f32,
    pub pitch: f32,
    pub jump: bool,
    /// Sprint surge, long-jump primer and roll timing.
    pub charge: bool,
    pub crouch: bool,
    pub walk: bool,
    /// Left-arm gear.
    pub left: bool,
    /// Back or leg gear.
    pub back: bool,
    /// Pulse: the view just flipped 180 degrees.
    pub quickturn: bool,
}

/// Every number that shapes the feel. Metres, seconds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tuning {
    pub gravity_up: f32,
    pub gravity_down: f32,
    pub terminal: f32,
    pub run_speed: f32,
    pub flow_speed: f32,
    pub walk_speed: f32,
    pub jump_vy: f32,
    pub coyote: f32,
    pub buffer: f32,
    pub air_accel: f32,
    pub air_wish: f32,
    pub air_soft_cap: f32,
    pub long_min: f32,
    pub long_add: f32,
    pub long_vy: f32,
    pub climb_vy: f32,
    pub climb_time: f32,
    pub climb_cost: f32,
    pub wcb_vy: f32,
    pub wcb_out: f32,
    pub wcb_cost: f32,
    pub wallrun_time: f32,
    pub wallrun_gravity: f32,
    pub wallrun_min: f32,
    pub wallrun_cost: f32,
    pub kick_out: f32,
    pub kick_vy: f32,
    /// Extra top speed while charging.
    pub charge_speed: f32,
    pub slj_speed: f32,
    pub slj_vy: f32,
    /// Speed a wallrun dash adds, and the part of the run in which it works.
    pub dash_gain: f32,
    pub dash_open: f32,
    pub dash_close: f32,
    pub dash_vy: f32,
    /// How much of the fall into a wallrun a dash turns into speed.
    pub drop_convert: f32,
    pub coil_gain: f32,
    pub speed_vault: f32,
    /// Tight window for a clean climb boost.
    pub clean: f32,
    pub slide_boost: f32,
    pub slide_friction: f32,
    pub roll_window: f32,
    pub roll_late: f32,
    pub safe_impact: f32,
    pub lethal_impact: f32,
    pub roll_max_impact: f32,
    pub zip_speed: f32,
    pub hook_range: f32,
    pub hook_speed: f32,
    pub hook_pull: f32,
    pub hook_dash: f32,
    pub hook_high: f32,
    pub mag_vy: f32,
    pub mag_dash: f32,
    pub mag_cd: f32,
    /// How soon after a bounce a jump turns it into a dash.
    pub mag_link: f32,
    pub glide_time: f32,
    pub glide_sink: f32,
    pub overdrive_time: f32,
    pub overdrive_cd: f32,
    pub downshift: f32,
}

impl Default for Tuning {
    fn default() -> Self {
        Self {
            gravity_up: 20.0,
            gravity_down: 23.0,
            terminal: 62.0,
            run_speed: 9.8,
            flow_speed: 0.55,
            walk_speed: 3.4,
            jump_vy: 7.7,
            coyote: 0.12,
            buffer: 0.15,
            air_accel: 34.0,
            air_wish: 2.6,
            air_soft_cap: 17.0,
            long_min: 14.2,
            long_add: 3.6,
            long_vy: 6.7,
            climb_vy: 7.4,
            climb_time: 0.95,
            climb_cost: 0.20,
            wcb_vy: 9.8,
            wcb_out: 7.6,
            wcb_cost: 0.07,
            wallrun_time: 1.75,
            wallrun_gravity: 4.2,
            wallrun_min: 9.6,
            wallrun_cost: 0.09,
            kick_out: 6.4,
            kick_vy: 7.7,
            charge_speed: 0.9,
            slj_speed: 12.2,
            slj_vy: 6.6,
            dash_gain: 4.6,
            dash_open: 0.16,
            dash_close: 0.62,
            dash_vy: 3.8,
            drop_convert: 0.30,
            coil_gain: 1.8,
            speed_vault: 1.8,
            clean: 0.20,
            slide_boost: 2.6,
            slide_friction: 3.4,
            roll_window: 0.35,
            roll_late: 0.10,
            safe_impact: 14.5,
            lethal_impact: 29.0,
            roll_max_impact: 47.0,
            zip_speed: 21.0,
            hook_range: 42.0,
            hook_speed: 23.0,
            hook_pull: 46.0,
            hook_dash: 8.0,
            hook_high: 13.0,
            mag_vy: 9.4,
            mag_dash: 8.0,
            mag_cd: 0.5,
            mag_link: 0.32,
            glide_time: 9.0,
            glide_sink: 2.3,
            overdrive_time: 4.0,
            overdrive_cd: 14.0,
            downshift: 27.0,
        }
    }
}

pub const STAND: Capsule = Capsule { radius: 0.35, height: 1.8 };
pub const LOW: Capsule = Capsule { radius: 0.35, height: 0.95 };
/// Legs tucked: the head stays where it was and the feet come up by [`TUCK`].
pub const COILED: Capsule = Capsule { radius: 0.35, height: 1.2 };
pub const TUCK: f32 = 0.6;
pub const EYE_STAND: f32 = 1.64;
pub const EYE_LOW: f32 = 0.78;
/// Hands sit this far above the feet when hanging from a cable.
pub const ZIP_HANG: f32 = 2.15;
const STEP: f32 = 0.46;
/// Lowest walkable normal, about 48 degrees.
const WALKABLE: f32 = 0.66;
#[derive(Clone, Copy, Debug)]
struct Wall {
    normal: Vec3,
    /// Signed plane offset, used to tell one facade from the next.
    offset: f32,
}

impl Wall {
    fn new(h: &Hit) -> Self {
        let normal = Vec3::new(h.normal.x, 0.0, h.normal.z).normalize_or(Vec3::X);
        Self { normal, offset: h.point.dot(normal) }
    }
    fn same_as(&self, o: &Wall) -> bool {
        self.normal.dot(o.normal) > 0.8 && (self.offset - o.offset).abs() < 0.8
    }
}

/// Scripted (but still swept) motion for vaults and ledge pulls.
#[derive(Clone, Copy, Debug)]
struct Path {
    points: [Vec3; 2],
    next: usize,
    speed: [f32; 2],
    exit: Vec3,
}

#[derive(Clone, Copy, Debug)]
pub struct ZipRide {
    pub zip: usize,
    pub t: f32,
    pub sign: f32,
    pub speed: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Hook {
    pub anchor: Vec3,
    pub len: f32,
}

#[derive(Clone, Copy, Debug)]
struct Ledge {
    top: f32,
    normal: Vec3,
    /// Distance from the capsule surface to the wall face.
    gap: f32,
    /// Thickness, when there is a drop on the far side within vaulting range.
    thin: Option<f32>,
}

#[derive(Clone, Debug)]
pub struct PlayerSim {
    /// Feet position.
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub state: MoveState,
    pub state_t: f32,
    pub grounded: bool,
    pub ground_normal: Vec3,
    pub stamina: f32,
    pub health: f32,
    pub flow: Flow,
    pub loadout: Loadout,
    /// Time trials: ignore stat bonuses so every runner has the same body.
    pub even: bool,
    perks: Perks,
    pub hook: Option<Hook>,
    left_cd: f32,
    back_cd: f32,
    /// Seconds of overdrive left.
    pub overdrive: f32,
    glide_fuel: f32,
    grip: Option<gear::Grip>,
    /// Speed, wall and side at the last discharge, for the dash that may follow.
    mag_from: (f32, Wall, f32),
    dash_ready: bool,
    zaps: u8,
    /// Downshifting: the next landing is armoured and slides.
    slam: bool,
    pub zip: Option<ZipRide>,
    /// Where a respawn puts the player.
    pub safe_pos: Vec3,
    pub safe_yaw: f32,
    /// Set by the client while a trial runs so respawns go to its checkpoint.
    pub lock_safe: bool,
    pub events: Vec<MoveEvent>,
    cap: Capsule,
    wall: Option<Wall>,
    spent_climb: Option<Wall>,
    /// Last facade run on each side, left then right. Cleared by landing or by
    /// running on a different wall.
    spent_side: [Option<Wall>; 2],
    /// Downward speed and pace when the current wallrun began.
    run_fall: f32,
    run_entry: f32,
    run_side: usize,
    coil_spent: bool,
    charging: bool,
    /// A speed vault flows into a slide on touchdown.
    vault_slide: bool,
    path: Option<Path>,
    clock: [f32; T::Count as usize],
    last_climb: Option<Wall>,
    slide_cd: f32,
    long_cd: f32,
    step_dist: f32,
    safe_t: f32,
    fall_peak: f32,
    pending: Option<(Vec3, f32)>,
    jump_was: bool,
    crouch_was: bool,
    charge_was: bool,
    left_was: bool,
    back_was: bool,
}

const LONG_AGO: f32 = 100.0;

/// Things whose recency matters.
#[derive(Clone, Copy)]
enum T {
    Climb,
    Wallrun,
    Wcb,
    Kick,
    Ground,
    Jump,
    JumpPress,
    CrouchPress,
    ChargePress,
    Zip,
    Pad,
    Hurt,
    Vault,
    Coil,
    /// A long jump taken straight out of a coil.
    CoilJump,
    Slj,
    Dropdown,
    SpeedVault,
    Quickturn,
    /// Since the view turned away from the wall being climbed.
    Turned,
    Land,
    LeftPress,
    Mag,
    MagTry,
    MagDash,
    Hook,
    Count,
}

pub fn look_flat(yaw: f32) -> Vec3 {
    Vec3::new(-yaw.sin(), 0.0, -yaw.cos())
}

pub fn look_dir(yaw: f32, pitch: f32) -> Vec3 {
    look_flat(yaw) * pitch.cos() + Vec3::Y * pitch.sin()
}

/// Yaw that faces along `d`.
pub fn yaw_of(d: Vec3) -> f32 {
    (-d.x).atan2(-d.z)
}

fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0.0, v.z)
}

fn rotate_toward(from: Vec3, to: Vec3, max: f32) -> Vec3 {
    let angle = from.dot(to).clamp(-1.0, 1.0).acos();
    if angle <= max {
        return to;
    }
    let side = if from.cross(to).y >= 0.0 { 1.0 } else { -1.0 };
    let (s, c) = (max * side).sin_cos();
    Vec3::new(from.x * c + from.z * s, 0.0, -from.x * s + from.z * c)
}

/// Speed gains shrink as speed grows instead of stopping at a wall: a chain can
/// always go faster, just ever more slowly.
fn soft_gain(speed: f32, gain: f32) -> f32 {
    gain / (1.0 + (speed - 14.0).max(0.0) / 9.0)
}

/// Extra clearance kept on top of the skin, so sliding along a surface is never
/// mistaken for hitting it.
const GAP: f32 = 0.003;

/// Sweep that shrugs off surfaces it is merely sliding along.
fn sweep(world: &impl CollisionWorld, cap: Capsule, feet: &mut Vec3, dir: Vec3, len: f32) -> Option<Hit> {
    for _ in 0..3 {
        match world.cast_capsule(cap, *feet, dir, len) {
            Some(h) if h.normal.dot(dir) > -0.03 => *feet += h.normal * GAP,
            other => return other,
        }
    }
    world.cast_capsule(cap, *feet, dir, len)
}

impl PlayerSim {
    pub fn new(pos: Vec3, yaw: f32) -> Self {
        Self {
            pos,
            vel: Vec3::ZERO,
            yaw,
            pitch: 0.0,
            state: MoveState::Air,
            state_t: 0.0,
            grounded: false,
            ground_normal: Vec3::Y,
            stamina: 1.0,
            health: 100.0,
            flow: Flow::default(),
            loadout: Loadout::default(),
            even: false,
            perks: Loadout::default().perks(),
            hook: None,
            left_cd: 0.0,
            back_cd: 0.0,
            overdrive: 0.0,
            glide_fuel: 1.0,
            grip: None,
            mag_from: (0.0, Wall { normal: Vec3::X, offset: 0.0 }, 0.0),
            dash_ready: false,
            zaps: 0,
            slam: false,
            zip: None,
            safe_pos: pos,
            safe_yaw: yaw,
            lock_safe: false,
            events: Vec::new(),
            cap: STAND,
            wall: None,
            spent_climb: None,
            spent_side: [None; 2],
            run_fall: 0.0,
            run_entry: 0.0,
            run_side: 0,
            coil_spent: false,
            charging: false,
            vault_slide: false,
            path: None,
            clock: [LONG_AGO; T::Count as usize],
            last_climb: None,
            slide_cd: 0.0,
            long_cd: 0.0,
            step_dist: 0.0,
            safe_t: 0.0,
            fall_peak: 0.0,
            pending: None,
            jump_was: false,
            crouch_was: false,
            charge_was: false,
            left_was: false,
            back_was: false,
        }
    }

    pub fn speed(&self) -> f32 {
        flat(self.vel).length()
    }

    pub fn capsule(&self) -> Capsule {
        self.cap
    }

    /// Target eye height for the current stance; the camera eases toward it.
    pub fn eye_height(&self) -> f32 {
        if self.cap == LOW { EYE_LOW } else { EYE_STAND }
    }

    /// Where the feet would be with the legs down. Unlike `pos` this does not
    /// jump when the player coils, so cameras and other players track it.
    pub fn anchor(&self) -> Vec3 {
        if self.cap == COILED { self.pos - Vec3::Y * TUCK } else { self.pos }
    }

    /// While climbing with the view turned away: how much of the clean boost
    /// window is left, 1 to 0. For the crosshair and the audio cue.
    pub fn boost_cue(&self, tune: &Tuning) -> Option<f32> {
        let ready = self.ago(T::Climb) < 0.22 && self.last_climb.is_some_and(|w| look_flat(self.yaw).dot(w.normal) > -0.25);
        ready.then(|| (1.0 - self.ago(T::Turned) / tune.clean).max(0.0))
    }

    /// In a wallrun: progress through the dash window, 0 to 1.
    pub fn dash_cue(&self, tune: &Tuning) -> Option<f32> {
        let k = (self.state_t - tune.dash_open) / (tune.dash_close - tune.dash_open);
        (self.state.is_wallrun() && (0.0..=1.0).contains(&k)).then_some(k)
    }

    /// Outward normal of the wall being used, if any.
    pub fn wall_normal(&self) -> Option<Vec3> {
        self.wall.map(|w| w.normal)
    }

    /// Move the player somewhere else with a clean slate.
    pub fn teleport(&mut self, pos: Vec3, yaw: f32) {
        let (loadout, events, lock) = (self.loadout, std::mem::take(&mut self.events), self.lock_safe);
        *self = Self::new(pos, yaw);
        self.loadout = loadout;
        self.perks = loadout.perks();
        self.events = events;
        self.lock_safe = lock;
        self.events.push(MoveEvent::Respawned);
    }

    pub fn respawn(&mut self) {
        self.teleport(self.safe_pos, self.safe_yaw);
    }

    /// Seconds since something last happened.
    fn ago(&self, t: T) -> f32 {
        self.clock[t as usize]
    }
    fn mark(&mut self, t: T) {
        self.clock[t as usize] = 0.0;
    }
    /// Make sure something no longer counts as recent.
    fn forget(&mut self, t: T) {
        self.clock[t as usize] = LONG_AGO;
    }

    fn enter(&mut self, s: MoveState) {
        if self.state != s {
            self.state = s;
            self.state_t = 0.0;
        }
    }

    fn trick(&mut self, t: Trick) {
        self.flow.add(t, if self.loadout.gearless() { 1.2 } else { 1.0 });
        self.events.push(MoveEvent::Trick(t));
    }

    fn run_cap(&self, tune: &Tuning) -> f32 {
        tune.run_speed + tune.flow_speed * self.flow.tier as f32 + if self.overdrive > 0.0 { 2.6 } else { 0.0 }
    }

    fn wall_side(state: MoveState) -> usize {
        (state == MoveState::WallrunR) as usize
    }

    /// Advance one fixed tick.
    pub fn step(
        &mut self,
        input: &MoveInput,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
        dt: f32,
    ) {
        self.yaw = input.yaw;
        self.pitch = input.pitch;
        self.state_t += dt;
        self.clock.iter_mut().for_each(|t| *t += dt);
        self.perks = if self.even { Loadout::default().perks() } else { self.loadout.perks() };
        for t in [&mut self.slide_cd, &mut self.long_cd] {
            *t = (*t - dt).max(0.0);
        }
        let jump_press = input.jump && !self.jump_was;
        if jump_press {
            self.mark(T::JumpPress);
        }
        if input.crouch && !self.crouch_was {
            self.mark(T::CrouchPress);
        }
        if input.charge && !self.charge_was {
            self.mark(T::ChargePress);
        }
        self.charge_was = input.charge;
        self.charging = input.charge;
        self.jump_was = input.jump;
        self.crouch_was = input.crouch;

        if self.state == MoveState::Dead {
            if self.state_t > 1.1 {
                self.respawn();
            }
            return;
        }
        if self.pos.y < -20.0 {
            self.die();
            return;
        }

        // Never start a tick inside geometry (teleports, stance changes).
        let fix = world.depenetrate(self.cap, self.pos);
        if fix != Vec3::ZERO {
            self.pos += fix.clamp_length_max(0.6);
        }

        let mut wish = {
            let w = input.wish.clamp_length_max(1.0);
            let f = look_flat(self.yaw);
            f * w.y + Vec3::new(-f.z, 0.0, f.x) * w.x
        };
        if self.state == MoveState::Stagger {
            wish *= 0.2;
        }

        self.step_gear(input, world, tune, dt);

        match self.state {
            MoveState::Vault | MoveState::Mantle => self.step_path(world, dt),
            MoveState::Zipline => self.step_zip(world, features, tune, dt),
            MoveState::Swing => self.step_swing(input, wish, world, tune, dt),
            MoveState::WallClimb => self.step_climb(input, wish, world, tune, dt),
            MoveState::WallrunL | MoveState::WallrunR => self.step_wallrun(input, wish, world, tune, dt),
            MoveState::Hang => self.step_hang(input, world, tune, dt),
            MoveState::MagHang | MoveState::WallSlide => self.step_grip(input, world, tune, dt),
            MoveState::Glide => self.step_glide(input, wish, world, features, tune, dt),
            _ if self.grounded => self.step_ground(input, wish, world, tune, dt),
            _ => self.step_air(input, wish, world, features, tune, dt),
        }

        self.late_landing(tune);
        self.check_pads(features);
        self.regen(tune, dt);
        if input.quickturn {
            self.mark(T::Quickturn);
        }
        if let Some((score, chain)) = self.flow.tick(dt, self.vel.length()) {
            self.events.push(MoveEvent::Banked { score, chain });
        }
        self.track_safe(world, dt);
    }

    // --- shared motion helpers -------------------------------------------------

    /// Collide-and-slide along `vel * dt`. Returns the last wall-ish hit.
    fn slide_move(&mut self, world: &impl CollisionWorld, dt: f32) -> Option<Hit> {
        let mut remaining = self.vel * dt;
        let mut planes: [Vec3; 5] = [Vec3::ZERO; 5];
        let mut n = 0;
        let mut wall = None;
        while n < planes.len() {
            let len = remaining.length();
            if len < 1e-6 {
                break;
            }
            let dir = remaining / len;
            let Some(hit) = world.cast_capsule(self.cap, self.pos, dir, len) else {
                self.pos += remaining;
                break;
            };
            self.pos += dir * hit.dist + hit.normal * GAP;
            remaining = dir * (len - hit.dist);
            if hit.normal.y.abs() < 0.5 {
                wall = Some(hit);
            }
            planes[n] = hit.normal;
            n += 1;
            // Clip against every plane touched this tick; in a crease, follow it.
            let clip = |v: Vec3| {
                let mut out = v;
                for (i, p) in planes[..n].iter().enumerate() {
                    if out.dot(*p) < 0.0 {
                        out -= *p * out.dot(*p);
                        for q in &planes[..i] {
                            if out.dot(*q) < -1e-5 {
                                let axis = p.cross(*q).normalize_or_zero();
                                out = axis * v.dot(axis);
                            }
                        }
                    }
                }
                out
            };
            remaining = clip(remaining);
            self.vel = clip(self.vel);
        }
        wall
    }

    /// Find walkable ground within `dist` below the feet.
    fn probe_ground(&self, world: &impl CollisionWorld, dist: f32) -> Option<(f32, Vec3)> {
        let hit = world.cast_capsule(self.cap, self.pos, Vec3::NEG_Y, dist)?;
        if hit.normal.y >= WALKABLE {
            return Some((hit.dist, hit.normal));
        }
        // On an edge the contact normal leans outward. Look at the real face.
        if hit.normal.y > 0.05 {
            let inward = -flat(hit.normal).normalize_or_zero() * 0.03;
            let ray = world.cast_ray(hit.point + inward + Vec3::Y * 0.1, Vec3::NEG_Y, 0.3)?;
            if ray.normal.y >= WALKABLE && ray.dist > 0.0 {
                return Some((hit.dist, ray.normal));
            }
        }
        None
    }

    fn set_stance(&mut self, world: &impl CollisionWorld, low: bool) -> bool {
        if self.cap == COILED && !self.grounded {
            return self.uncoil(world);
        }
        if low {
            self.cap = LOW;
            true
        } else if self.cap == STAND || !world.overlaps(STAND, self.pos + Vec3::Y * 0.01) {
            self.cap = STAND;
            true
        } else {
            false
        }
    }

    fn coil(&mut self) {
        // The tucked body fits inside the standing one, so this never collides.
        self.pos.y += TUCK;
        self.cap = COILED;
        self.coil_spent = true;
        self.mark(T::Coil);
        self.enter(MoveState::Coil);
        self.trick(Trick::Coil);
    }

    /// Put the legs back down if there is room.
    fn uncoil(&mut self, world: &impl CollisionWorld) -> bool {
        let feet = self.pos - Vec3::Y * TUCK;
        if world.overlaps(STAND, feet) {
            return false;
        }
        self.pos = feet;
        self.cap = STAND;
        true
    }

    /// Look for something to climb onto or over in direction `dir`.
    fn probe_ledge(&self, world: &impl CollisionWorld, dir: Vec3, reach: f32, max_h: f32) -> Option<Ledge> {
        // Start with a small upward offset so kerbs do not register as walls.
        let feet = self.pos + Vec3::Y * 0.12;
        // A tall probe finds thin platforms overhead; if what it finds cannot be
        // climbed (a lintel, say) look again at body height only.
        let tall = (max_h > 1.5).then(|| self.probe_ledge_with(world, feet, dir, reach, max_h, max_h - 0.1));
        tall.flatten().or_else(|| self.probe_ledge_with(world, feet, dir, reach, max_h, 1.0))
    }

    fn probe_ledge_with(
        &self,
        world: &impl CollisionWorld,
        feet: Vec3,
        dir: Vec3,
        reach: f32,
        max_h: f32,
        probe_h: f32,
    ) -> Option<Ledge> {
        let hit = world.cast_capsule(Capsule { height: probe_h, ..self.cap }, feet, dir, reach)?;
        let normal = flat(hit.normal).try_normalize()?;
        if hit.normal.y.abs() > 0.4 || normal.dot(dir) > -0.45 {
            return None;
        }
        let start_h = max_h + 0.35;
        let inside = hit.point - normal * 0.12;
        let from = Vec3::new(inside.x, self.pos.y + start_h, inside.z);
        let down = world.cast_ray(from, Vec3::NEG_Y, start_h)?;
        if down.dist <= 0.0 || down.normal.y < WALKABLE {
            return None;
        }
        let top = from.y - down.dist;
        let height = top - self.pos.y;
        if height > max_h || height < 0.05 {
            return None;
        }
        // How deep is it? Sample beyond the face for a drop.
        let mut thin = None;
        for i in 1..=9 {
            let d = 0.12 + i as f32 * 0.25;
            let p = hit.point - normal * d;
            let from = Vec3::new(p.x, top + 0.3, p.z);
            match world.cast_ray(from, Vec3::NEG_Y, 0.3 + 0.35) {
                Some(h) if h.dist <= 0.0 => break,
                Some(_) => {}
                None => {
                    thin = Some(d);
                    break;
                }
            }
        }
        Some(Ledge { top, normal, gap: hit.dist, thin })
    }

    /// Start a vault or a ledge pull if there is room for the body.
    fn start_path(&mut self, world: &impl CollisionWorld, l: Ledge, kick: Option<f32>, min_speed: f32) -> bool {
        if self.cap == COILED {
            self.uncoil(world);
        }
        let entry = self.speed();
        let into = -l.normal;
        let height = l.top - self.pos.y;
        // Hold the body just off the face so rising along it is a clean motion.
        let base = self.pos + Vec3::Y * 0.02 + l.normal * (0.05 - l.gap).max(0.0);
        let up = Vec3::new(base.x, l.top + 0.05, base.z);
        // Travel along the player's own heading so vaults never yank the aim.
        // Pull-ups go straight in: platforms can be narrow.
        let heading = flat(self.vel).try_normalize().filter(|h| kick.is_some() && h.dot(into) > 0.5).unwrap_or(into);
        let across = (l.gap + self.cap.radius * 2.0 + l.thin.unwrap_or(0.15)) / heading.dot(into).max(0.5);
        let over = up + heading * across;
        // The world is static, so checking both legs once is enough: after this
        // the motion cannot be interrupted halfway up a wall.
        if world.cast_capsule(LOW, base, Vec3::Y, (height + 0.05).max(0.01)).is_some()
            || world.cast_capsule(LOW, up, heading, across).is_some()
        {
            return false;
        }
        let vault = kick.is_some();
        let exit_speed = (entry + kick.unwrap_or(0.0)).max(min_speed);
        self.path = Some(Path {
            points: [up, over],
            next: 0,
            speed: if vault { [(entry * 0.9).max(9.0), exit_speed] } else { [6.6, 6.0] },
            exit: heading * exit_speed,
        });
        self.cap = LOW;
        self.grounded = false;
        self.vel = heading * exit_speed;
        self.fall_peak = 0.0;
        self.enter(if vault { MoveState::Vault } else { MoveState::Mantle });
        true
    }

    fn step_path(&mut self, world: &impl CollisionWorld, dt: f32) {
        let Some(mut path) = self.path else {
            self.enter(MoveState::Air);
            return;
        };
        let mut budget = dt;
        while budget > 0.0 && path.next < 2 {
            let to = path.points[path.next] - self.pos;
            let len = to.length();
            let step = (path.speed[path.next] * budget).min(len);
            if len > 1e-4 {
                self.pos += to / len * step;
            }
            if len - step < 1e-3 {
                path.next += 1;
            }
            budget -= (step / path.speed[path.next.min(1)]).max(1e-4);
        }
        // Pressing jump at any point in a vault turns it into a dash vault.
        if self.state == MoveState::Vault && self.ago(T::JumpPress) < dt * 1.5 {
            let v = path.exit.length();
            path.exit = path.exit.normalize_or_zero() * (v + soft_gain(v, 2.4)) + Vec3::Y * 4.6;
            self.vault_slide = false;
            self.forget(T::JumpPress);
            self.trick(Trick::DashVault);
        }
        if path.next >= 2 {
            self.vel = path.exit;
            self.path = None;
            self.mark(T::Vault);
            self.mark(T::Ground);
            self.set_stance(world, false);
            self.enter(MoveState::Air);
        } else {
            self.path = Some(path);
        }
    }

    // --- ground ----------------------------------------------------------------

    fn step_ground(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        self.mark(T::Ground);
        self.spent_climb = None;
        self.spent_side = [None; 2];
        self.last_climb = None;
        self.wall = None;
        self.coil_spent = false;
        let speed = self.speed();
        let crouch_buf = self.ago(T::CrouchPress) < 0.25;

        // Transitions out of the current ground state.
        #[allow(clippy::collapsible_match)] // a guard may not borrow `self` mutably
        match self.state {
            MoveState::Roll if self.state_t > 0.42 => self.enter(MoveState::Run),
            MoveState::Stagger if self.state_t > 0.75 && self.pending.is_none() => self.enter(MoveState::Run),
            MoveState::Slide => {
                let up = !input.crouch && self.state_t > 0.22;
                if (up && self.set_stance(world, false)) || speed < 3.4 {
                    self.enter(if input.crouch { MoveState::Crouch } else { MoveState::Run });
                }
            }
            MoveState::Run | MoveState::Idle if input.crouch => {
                if speed > 5.2 && crouch_buf {
                    self.start_slide(tune);
                } else if speed <= 5.2 || self.state_t > 0.25 {
                    self.enter(MoveState::Crouch);
                }
            }
            MoveState::Crouch if !input.crouch => {
                if self.set_stance(world, false) {
                    self.enter(MoveState::Run);
                }
            }
            _ => {}
        }
        let low = matches!(self.state, MoveState::Slide | MoveState::Roll | MoveState::Crouch);
        if !self.set_stance(world, low) && !low {
            // No headroom: stay down until there is.
            self.enter(MoveState::Crouch);
        }

        // Jumping cancels nearly everything.
        let can_jump = self.pending.is_none() && !(self.state == MoveState::Roll && self.state_t < 0.12);
        if self.ago(T::JumpPress) < tune.buffer && can_jump && self.try_jump(input, wish, world, tune) {
            return;
        }
        if self.try_dropdown(input, world) {
            return;
        }

        self.ground_velocity(input, wish, tune, dt);

        // Automatic vault when running into something waist high.
        if !matches!(self.state, MoveState::Stagger | MoveState::Crouch) && self.auto_vault(wish, world, tune, input) {
            return;
        }

        self.ground_move(world, dt);

        let speed = self.speed();
        if matches!(self.state, MoveState::Idle | MoveState::Run) {
            self.enter(if speed > 0.4 { MoveState::Run } else { MoveState::Idle });
        }
        if self.grounded && matches!(self.state, MoveState::Run) {
            self.step_dist += speed * dt;
            if self.step_dist > 1.5 + speed * 0.09 {
                self.step_dist = 0.0;
                self.events.push(MoveEvent::Step);
            }
        }
    }

    fn start_slide(&mut self, tune: &Tuning) {
        let speed = self.speed();
        // Out of a speed vault the slide always kicks: that is the dash chain.
        if self.slide_cd <= 0.0 || self.vault_slide || self.slam {
            let dir = flat(self.vel).normalize_or_zero();
            let slam = if self.slam { 3.2 } else { 0.0 };
            self.vel += dir * soft_gain(speed, tune.slide_boost * self.perks.slide + slam);
            self.trick(Trick::Slide);
        }
        self.vault_slide = false;
        self.slam = false;
        self.slide_cd = 0.9;
        self.cap = LOW;
        self.enter(MoveState::Slide);
    }

    fn ground_velocity(&mut self, input: &MoveInput, wish: Vec3, tune: &Tuning, dt: f32) {
        let mut v = flat(self.vel);
        let mut speed = v.length();
        let n = self.ground_normal;
        // Downhill direction, scaled by steepness.
        let downhill = flat(n);
        match self.state {
            MoveState::Slide => {
                v += downhill * 26.0 * dt;
                speed = v.length();
                let steep = downhill.length();
                let friction = if steep > 0.08 && v.dot(downhill) > 0.0 { 0.5 } else { tune.slide_friction / self.perks.slide };
                let slowed = (speed - friction * dt).max(0.0);
                v = v.normalize_or_zero() * slowed;
                if wish.length() > 0.1 && slowed > 1.0 {
                    v = rotate_toward(v / slowed, wish.normalize(), 1.6 * dt) * slowed;
                }
            }
            MoveState::Roll => {
                if wish.length() > 0.1 && speed > 1.0 {
                    v = rotate_toward(v / speed, wish.normalize(), 2.4 * dt) * speed;
                }
                // Not pushing onward digs the heels in: rolls end before edges.
                if speed > 0.5 && wish.dot(v / speed) < 0.2 {
                    v *= (speed - 26.0 * dt).max(0.0) / speed;
                }
            }
            _ => {
                let cap = match self.state {
                    MoveState::Crouch => tune.walk_speed,
                    _ if input.walk => tune.walk_speed,
                    _ if input.charge && self.stamina > 0.02 => self.run_cap(tune) + tune.charge_speed,
                    _ => self.run_cap(tune),
                } * wish.length();
                if wish.length() < 0.05 {
                    speed = (speed - 32.0 * dt).max(0.0);
                    v = v.normalize_or_zero() * speed;
                } else {
                    let dir = wish.normalize();
                    if speed > 0.5 {
                        let cur = v / speed;
                        if cur.dot(dir) > -0.2 {
                            // Carve: redirect speed instead of losing it.
                            let turned = rotate_toward(cur, dir, (13.0 - speed * 0.35).max(5.5) * dt);
                            let angle = cur.dot(turned).clamp(-1.0, 1.0).acos();
                            speed *= 1.0 - 0.22 * angle;
                            v = turned * speed;
                        } else {
                            v *= (1.0 - 11.0 * dt).max(0.0);
                            v += dir * 40.0 * dt;
                            speed = v.length();
                        }
                    }
                    if speed < cap {
                        // Punchy off the line, then a smooth build to top speed.
                        let k = ((speed - 5.0) / (cap - 5.0).max(0.5)).clamp(0.0, 1.0);
                        let accel = 48.0 + (7.0 - 48.0) * k.powf(0.7);
                        let add = accel * dt;
                        v = if speed > 0.5 { v / speed * (speed + add).min(cap) } else { v + dir * add };
                    } else {
                        // Above the cap, bleed slowly: momentum is the reward.
                        let bleed = if self.state == MoveState::Crouch || input.walk { 24.0 } else { 2.2 };
                        v = v / speed * (speed - bleed * dt).max(cap);
                    }
                }
            }
        }
        // Follow the slope.
        self.vel = v - Vec3::Y * (v.dot(n) / n.y.max(0.3));
    }

    fn ground_move(&mut self, world: &impl CollisionWorld, dt: f32) {
        let before = self.pos;
        let vel = self.vel;
        let hit = self.slide_move(world, dt);
        if hit.is_some() {
            // Blocked: try again from one step height up.
            let blocked = (self.pos, self.vel);
            self.pos = before;
            let head = sweep(world, self.cap, &mut self.pos, Vec3::Y, STEP).map_or(STEP, |h| h.dist);
            self.pos.y += head;
            self.vel = vel;
            self.slide_move(world, dt);
            let landed = self.probe_ground(world, head + 0.02);
            let gained = flat(self.pos - before).length() > flat(blocked.0 - before).length() + 1e-4;
            match landed {
                Some((d, _)) if gained => self.pos.y -= d - GAP,
                _ => (self.pos, self.vel) = blocked,
            }
        }
        // Stick to the ground over small drops and down slopes.
        let snap = 0.12 + self.speed() * dt * 1.2;
        match self.probe_ground(world, snap) {
            Some((d, n)) => {
                self.pos.y -= d - GAP;
                self.ground_normal = n;
                self.grounded = true;
            }
            None => {
                self.grounded = false;
                self.ground_normal = Vec3::Y;
                self.fall_peak = 0.0;
                if self.state != MoveState::Roll {
                    self.set_stance(world, false);
                }
                self.enter(MoveState::Air);
            }
        }
    }

    fn try_jump(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let speed = self.speed();
        let facing = look_flat(self.yaw);
        // Against a wall, jump becomes a ledge grab or a wall climb.
        if wish.dot(facing) > 0.3 && !input.crouch {
            if let Some(l) = self.probe_ledge(world, facing, 0.55, 2.35)
                && l.top - self.pos.y > 0.4
            {
                let h = l.top - self.pos.y;
                let ok = if h <= 1.4 {
                    self.start_path(world, l, Some(2.8), 10.5)
                } else {
                    self.start_path(world, l, None, 5.0)
                };
                if ok {
                    self.forget(T::JumpPress);
                    self.trick(if h <= 1.4 { Trick::DashVault } else { Trick::Ledge });
                    return true;
                }
            }
            if self.try_climb(input, wish, world, tune) {
                return true;
            }
        }
        if !self.set_stance(world, false) {
            return false;
        }
        let facing_wish = if wish.length() > 0.1 { wish.normalize() } else { facing };
        let ramp = self.vel.y.max(0.0) * 0.6;
        let primed = self.ago(T::Coil) < 1.6;
        let coil_add = if primed { 1.0 } else { 0.0 };
        if (input.charge || input.crouch || self.ago(T::CrouchPress) < 0.25) && speed > 4.0 {
            let dir = rotate_toward(flat(self.vel) / speed, facing_wish, 0.5);
            // Repeating it does not stack: speed comes from linking other moves.
            let stale = self.long_cd > 0.0 || self.flow.last() == Some(Trick::LongJump);
            let add = if stale { 0.4 } else { tune.long_add } + coil_add;
            let target = (speed + soft_gain(speed, add)).max(tune.long_min + coil_add);
            self.vel = dir * target + Vec3::Y * (tune.long_vy + ramp);
            self.long_cd = 0.5;
            self.trick(Trick::LongJump);
        } else if input.charge {
            self.static_jump(facing_wish, tune.slj_speed + coil_add, tune.slj_vy + ramp);
        } else {
            self.vel.y = tune.jump_vy + ramp + if self.overdrive > 0.0 { 1.1 } else { 0.0 };
            self.events.push(MoveEvent::Jump);
            self.stim_hop();
            self.leave_ground();
            return true;
        }
        self.stim_hop();
        if primed {
            self.mark(T::CoilJump);
            self.forget(T::Coil);
        }
        self.leave_ground();
        true
    }

    /// Overdrive rewards jumping again the instant the feet touch.
    fn stim_hop(&mut self) {
        let speed = self.speed();
        if self.overdrive > 0.0 && self.ago(T::Land) < 0.16 && speed > 5.0 {
            self.vel += flat(self.vel) / speed * soft_gain(speed, 2.0);
            self.trick(Trick::StimHop);
        }
    }

    /// Static long jump: all the speed at once, from standing.
    fn static_jump(&mut self, dir: Vec3, speed: f32, vy: f32) {
        self.vel = dir * speed + Vec3::Y * vy;
        self.mark(T::Slj);
        self.trick(Trick::Slj);
    }

    /// Backing over an edge with crouch held: turn to the wall and hang.
    fn try_dropdown(&mut self, input: &MoveInput, world: &impl CollisionWorld) -> bool {
        if !input.crouch || input.wish.y > -0.3 || self.speed() > 6.0 || self.pos.y < 2.5 {
            return false;
        }
        let out = -look_flat(self.yaw);
        // Nothing underfoot just behind...
        if world.cast_ray(self.pos + out * 0.62 + Vec3::Y * 0.4, Vec3::NEG_Y, 1.8).is_some() {
            return false;
        }
        // ...and a proper wall below the edge.
        let Some(hit) = world.cast_ray(self.pos + out * 1.0 - Vec3::Y * 0.6, -out, 1.6) else {
            return false;
        };
        if hit.normal.y.abs() > 0.2 || hit.normal.dot(out) < 0.7 {
            return false;
        }
        let wall = Wall::new(&hit);
        let at = Vec3::new(hit.point.x, self.pos.y - 1.86, hit.point.z) + wall.normal * (STAND.radius + 0.05);
        if world.overlaps(STAND, at) {
            return false;
        }
        self.pos = at;
        self.cap = STAND;
        self.vel = Vec3::ZERO;
        self.grounded = false;
        self.wall = Some(wall);
        self.spent_climb = None;
        self.spent_side = [None; 2];
        self.fall_peak = 0.0;
        self.mark(T::Dropdown);
        self.forget(T::JumpPress);
        self.enter(MoveState::Hang);
        self.trick(Trick::Dropdown);
        true
    }

    fn step_hang(&mut self, input: &MoveInput, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(wall) = self.wall else {
            self.enter(MoveState::Air);
            return;
        };
        self.fall_peak = 0.0;
        self.vel = Vec3::ZERO;
        self.mark(T::Dropdown);
        self.stamina -= 0.03 * dt;
        let facing = look_flat(self.yaw);
        let away = facing.dot(wall.normal);
        if self.ago(T::JumpPress) < tune.buffer {
            if input.charge {
                // Static long jump off the wall, never into it.
                let dir = (facing + wall.normal * (0.30 - away).max(0.0)).normalize_or(wall.normal);
                // Flat, or the wall would end under the runner's hands.
                self.static_jump(dir, tune.slj_speed, 2.6);
            } else if away < -0.3 {
                self.forget(T::JumpPress);
                if let Some(l) = self.probe_ledge(world, -wall.normal, 0.5, 2.3)
                    && self.start_path(world, l, None, 5.0)
                {
                    self.trick(Trick::Ledge);
                    return;
                }
            } else {
                self.vel = facing * 6.5 + wall.normal * 2.5 + Vec3::Y * 6.4;
                self.events.push(MoveEvent::Jump);
            }
            self.mark(T::Kick);
            self.wall = None;
            self.leave_ground();
            return;
        }
        // Let go by releasing crouch, or when the arms give out: drop close to
        // the wall, ready to run or climb it.
        if (!input.crouch && self.state_t > 0.25) || self.stamina <= 0.0 {
            self.stamina = self.stamina.max(0.0);
            self.vel = Vec3::NEG_Y * 2.0;
            self.wall = None;
            self.enter(MoveState::Air);
        }
    }

    fn leave_ground(&mut self) {
        self.forget(T::JumpPress);
        self.forget(T::Ground);
        self.mark(T::Jump);
        self.grounded = false;
        self.ground_normal = Vec3::Y;
        self.fall_peak = 0.0;
        self.enter(MoveState::Air);
    }

    fn auto_vault(&mut self, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning, input: &MoveInput) -> bool {
        let speed = self.speed();
        if speed < 3.6 || wish.length() < 0.3 {
            return false;
        }
        let dir = flat(self.vel) / speed;
        if dir.dot(wish) < 0.4 {
            return false;
        }
        let reach = 0.12 + speed * 0.045;
        let Some(l) = self.probe_ledge(world, dir, reach, 1.4) else {
            return false;
        };
        let min_h = if self.grounded { STEP } else { 0.08 };
        if l.top - self.pos.y <= min_h {
            return false;
        }
        let button = self.ago(T::JumpPress) < 0.22 || (input.jump && !self.grounded && self.ago(T::Jump) > 0.2);
        // Fast approaches flow over; slow ones clamber.
        let fast = !button && speed >= 9.0;
        // Dropdown, run the wall, vault, slide: the longest chain there is.
        let mag = fast && self.ago(T::Mag).min(self.ago(T::MagDash)) < 1.8;
        let chain = fast && !mag && self.ago(T::Dropdown) < 7.0 && self.ago(T::Kick) < 3.5;
        let ok = if button {
            self.start_path(world, l, Some(soft_gain(speed, 2.8)), tune.run_speed + 0.8)
        } else if fast {
            self.start_path(world, l, Some(soft_gain(speed, tune.speed_vault + if mag { 3.2 } else if chain { 2.6 } else { 0.0 })), 8.4)
        } else {
            self.start_path(world, l, Some(0.9), 7.0)
        };
        if ok {
            if button {
                self.forget(T::JumpPress);
                if let Some(p) = &mut self.path
                    && l.thin.is_some()
                {
                    p.exit.y = 4.6;
                }
            }
            if fast {
                self.mark(T::SpeedVault);
                self.vault_slide = true;
            }
            if chain {
                self.forget(T::Dropdown);
            }
            self.trick(match (button, fast, chain) {
                (true, ..) => Trick::DashVault,
                _ if mag => Trick::MagVaultDash,
                (_, _, true) => Trick::DropdownDash,
                (_, true, _) => Trick::SpeedVault,
                _ => Trick::Vault,
            });
        }
        ok
    }

    // --- air -------------------------------------------------------------------

    fn step_air(
        &mut self,
        input: &MoveInput,
        wish: Vec3,
        world: &impl CollisionWorld,
        features: &Features,
        tune: &Tuning,
        dt: f32,
    ) {
        // Coyote jump: ran off an edge a moment ago.
        if self.ago(T::JumpPress) < tune.buffer
            && self.ago(T::Ground) < tune.coyote
            && self.pending.is_none()
            && self.try_jump(input, wish, world, tune)
        {
            return;
        }
        if self.ago(T::JumpPress) < tune.buffer && self.wall_exit_jump(tune) {
            return;
        }
        if self.cap == LOW {
            self.set_stance(world, false);
        }
        if self.cap == COILED {
            if !input.crouch || self.ago(T::Coil) > 0.9 {
                self.uncoil(world);
            }
        } else if !self.coil_spent && !self.slam && self.ago(T::CrouchPress) < dt * 1.5 && self.ago(T::Jump) > 0.05 {
            self.coil();
        }
        self.enter(if self.cap == COILED { MoveState::Coil } else { MoveState::Air });
        if self.try_zip(features) {
            return;
        }

        // Air strafing: speed can only be added along the wish direction, up to
        // a small cap, which rewards turning into a strafe. From a standstill the
        // cap is higher so short hops stay controllable.
        if wish.length() > 0.05 {
            let dir = wish.normalize();
            let speed = self.speed();
            let cap = if speed < 6.0 { 6.0 } else { tune.air_wish };
            let add = (cap - self.vel.dot(dir)).clamp(0.0, tune.air_accel * dt);
            let mut v = flat(self.vel) + dir * add;
            let limit = speed.max(tune.air_soft_cap);
            if v.length() > limit {
                v = v.normalize() * limit;
            }
            // Gentle steering toward where the player points.
            let s = v.length();
            if s > 1.0 && v.dot(dir) > 0.0 {
                let steer = ((self.ago(T::Kick) - 0.35) / 0.3).clamp(0.0, 1.0);
                v = rotate_toward(v / s, dir, 1.15 * steer * dt) * s;
            }
            self.vel.x = v.x;
            self.vel.z = v.z;
        }

        let facing = look_flat(self.yaw);
        let forward = wish.dot(facing) > 0.3;
        if forward {
            // Ledge first, then climb, then wallrun: whichever fits.
            if self.ago(T::Wcb) > 0.12 && self.ago(T::Wallrun) > 0.12 && self.vel.y < 5.5 {
                if self.auto_vault(wish, world, tune, input) {
                    return;
                }
                if let Some(l) = self.probe_ledge(world, facing, 0.38, 2.3)
                    && (input.jump || self.vel.y < 1.0)
                    && l.top - self.pos.y > 0.3
                    && self.start_path(world, l, None, 5.0)
                {
                    self.trick(Trick::Ledge);
                    return;
                }
            }
            let wants_wall = input.jump || self.ago(T::JumpPress) < 0.2;
            if wants_wall && (self.try_climb(input, wish, world, tune) || self.try_wallrun(world, tune)) {
                return;
            }
        }

        // Gravity, integrated with the midpoint rule for accurate arcs.
        let g = if self.vel.y > 0.0 { tune.gravity_up } else { tune.gravity_down };
        let vy = (self.vel.y - g * dt).max(-tune.terminal);
        self.vel.y = (self.vel.y + vy) * 0.5;
        let fall_before = -vy;
        let applied = self.vel;
        self.slide_move(world, dt);
        if (self.vel.y - applied.y).abs() < 1e-4 {
            self.vel.y = vy;
        }
        self.fall_peak = self.fall_peak.max(fall_before);

        if self.vel.y <= 0.5
            && self.ago(T::Pad) > 0.1
            && let Some((d, n)) = self.probe_ground(world, 0.04)
        {
            self.pos.y -= d - GAP;
            self.land(n, features, input, tune, world);
        }
    }

    fn land(&mut self, normal: Vec3, features: &Features, input: &MoveInput, tune: &Tuning, world: &impl CollisionWorld) {
        let impact = self.fall_peak;
        self.fall_peak = 0.0;
        self.grounded = true;
        self.ground_normal = normal;
        self.mark(T::Ground);
        self.mark(T::Land);
        self.vel.y = 0.0;
        if self.ago(T::SpeedVault) > 1.2 {
            self.vault_slide = false;
        }
        if features.pad_at(self.pos).is_some() {
            // The pad will throw us before anything else matters.
            return;
        }
        if features.mat_at(self.pos).is_some() {
            if impact > 9.0 {
                self.events.push(MoveEvent::MatLanding);
            }
            self.enter(MoveState::Run);
            return;
        }
        self.events.push(MoveEvent::Land { impact });
        if self.slam {
            // The boots take the hit; momentum goes straight into a slide.
            if self.speed() > 4.0 {
                self.start_slide(tune);
            } else {
                self.slam = false;
                self.enter(MoveState::Run);
            }
            return;
        }
        let armour = self.perks.landing;
        let rolled = self.ago(T::ChargePress) < tune.roll_window && impact > 7.0;
        if rolled && impact <= tune.roll_max_impact + armour {
            self.start_roll(flat(self.vel), world);
        } else if impact > tune.safe_impact + armour {
            self.pending = Some((flat(self.vel), impact));
            self.enter(MoveState::Stagger);
        } else if (input.crouch || (self.vault_slide && self.ago(T::CrouchPress) < 0.75)) && self.speed() > 5.2 {
            self.start_slide(tune);
        } else {
            self.enter(MoveState::Run);
        }
    }

    fn start_roll(&mut self, vel: Vec3, world: &impl CollisionWorld) {
        // Horizontal speed survives, plus a touch extra for the timing.
        self.vel = vel + vel.normalize_or_zero() * 0.6;
        self.forget(T::ChargePress);
        self.set_stance(world, true);
        self.enter(MoveState::Roll);
        self.trick(Trick::Roll);
    }

    /// A hard landing is judged a few frames late so a roll pressed just after
    /// touching down still counts.
    fn late_landing(&mut self, tune: &Tuning) {
        let Some((vel, impact)) = self.pending else { return };
        if self.ago(T::ChargePress) < self.state_t && impact <= tune.roll_max_impact + self.perks.landing {
            self.pending = None;
            self.vel = vel + vel.normalize_or_zero() * 0.3;
            self.forget(T::ChargePress);
            self.cap = LOW;
            self.enter(MoveState::Roll);
            self.trick(Trick::Roll);
        } else if self.state_t >= tune.roll_late {
            self.pending = None;
            let damage = (impact - self.perks.landing - tune.safe_impact) / (tune.lethal_impact - tune.safe_impact) * 100.0;
            self.health -= damage;
            self.mark(T::Hurt);
            self.vel = vel * 0.22;
            self.flow.reset();
            self.events.push(MoveEvent::HardLanding { damage });
            if self.health <= 0.0 {
                self.die();
            }
        }
    }

    fn die(&mut self) {
        self.health = 0.0;
        self.vel = Vec3::ZERO;
        self.pending = None;
        self.path = None;
        self.hook = None;
        self.zip = None;
        self.grip = None;
        self.slam = false;
        self.overdrive = 0.0;
        self.flow.reset();
        self.enter(MoveState::Dead);
        self.events.push(MoveEvent::Died);
    }

    // --- walls -----------------------------------------------------------------

    fn wall_ahead(&self, world: &impl CollisionWorld, dir: Vec3, reach: f32) -> Option<Hit> {
        // Chest height, so low obstacles do not count.
        let h = world.cast_ray(self.pos + Vec3::Y * 1.15, dir, self.cap.radius + reach)?;
        (h.normal.y.abs() < 0.2 && h.dist > 0.0).then_some(h)
    }

    fn try_climb(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let facing = look_flat(self.yaw);
        if input.crouch || self.stamina < 0.08 || wish.dot(facing) < 0.3 {
            return false;
        }
        let Some(hit) = self.wall_ahead(world, facing, 0.45) else {
            return false;
        };
        let wall = Wall::new(&hit);
        if wall.normal.dot(facing) > -0.72 {
            return false;
        }
        // One climb per wall until the player touches ground or another wall.
        if self.spent_climb.is_some_and(|w| w.same_as(&wall)) {
            return false;
        }
        // The face must continue above head height, otherwise it is a ledge.
        if world.cast_ray(self.pos + Vec3::Y * 2.0, -wall.normal, self.cap.radius + 0.8).is_none() {
            return false;
        }
        // Falling too fast to catch hold, unless clamped.
        if self.vel.y < -16.0 && self.loadout.left != LeftGear::Clamp {
            return false;
        }
        let first = self.last_climb.is_none();
        self.wall = Some(wall);
        self.spent_climb = Some(wall);
        self.spent_side = [None; 2];
        let power = 1.0 + (self.perks.climb - 1.0) * 0.5;
        self.vel = Vec3::Y * (tune.climb_vy * power).max(self.vel.y.min(tune.climb_vy + 1.5));
        self.leave_ground();
        self.enter(MoveState::WallClimb);
        if first {
            self.trick(Trick::WallClimb);
        }
        true
    }

    fn step_climb(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(wall) = self.wall else {
            self.enter(MoveState::Air);
            return;
        };
        // Better gloves climb faster and for longer on the same stamina.
        let power = 1.0 + (self.perks.climb - 1.0) * 0.5;
        let time = tune.climb_time * power;
        self.stamina -= tune.climb_cost / time * dt;
        self.mark(T::Climb);
        self.last_climb = Some(wall);
        self.fall_peak = 0.0;
        if look_flat(self.yaw).dot(wall.normal) <= -0.25 {
            self.mark(T::Turned);
        }

        if self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.06 && self.wall_exit_jump(tune) {
            return;
        }
        let facing = look_flat(self.yaw);
        let toward = -wall.normal;
        if self.state_t > 0.04
            && let Some(l) = self.probe_ledge(world, toward, 0.5, 2.25)
            && self.start_path(world, l, None, 5.4)
        {
            self.trick(Trick::Ledge);
            return;
        }
        let k = (self.state_t / time).min(1.0);
        self.vel = Vec3::Y * (tune.climb_vy * power * (1.0 - 0.72 * k)) + toward * 1.2;
        self.slide_move(world, dt);
        let on_wall = world.cast_ray(self.pos + Vec3::Y * 0.9, toward, self.cap.radius + 0.5).is_some();
        // Looking away to line up a boost must not drop the climb.
        let holding = input.jump || wish.dot(facing) > 0.3 || self.state_t < 0.15;
        if self.state_t >= time || self.stamina <= 0.0 || !on_wall || !holding || self.vel.y < 0.5 || input.crouch {
            self.stamina = self.stamina.max(0.0);
            self.enter(MoveState::Air);
        }
    }

    /// Jumping off a wall: climb boost, or a wallrun kick. Works during the move
    /// and for a short grace period after it.
    fn wall_exit_jump(&mut self, tune: &Tuning) -> bool {
        let facing = look_flat(self.yaw);
        if self.ago(T::Climb) < 0.22
            && let Some(w) = self.last_climb
        {
            let away = facing.dot(w.normal);
            if away > -0.25 && self.stamina >= tune.wcb_cost * 0.5 {
                // Turned away: full boost along the view, always clear of the wall.
                // Flick and jump in one motion and it is stronger and free.
                let clean = self.ago(T::Turned) <= tune.clean;
                let dir = (facing + w.normal * (0.35 - away).max(0.0)).normalize_or(w.normal);
                self.vel = dir * (tune.wcb_out + if clean { 0.9 } else { 0.0 }) + Vec3::Y * (tune.wcb_vy + if clean { 0.7 } else { 0.0 });
                if clean {
                    self.events.push(MoveEvent::Clean);
                }
                self.stamina = (self.stamina - tune.wcb_cost * if clean { 0.4 } else { 1.0 }).max(0.0);
                let chained = self.ago(T::Wcb) < 2.4;
                self.trick(if chained { Trick::DoubleWcb } else { Trick::Wcb });
                self.mark(T::Wcb);
            } else {
                // Still facing the wall: small hop back.
                self.vel = w.normal * 4.6 + Vec3::Y * 6.2;
                self.events.push(MoveEvent::Jump);
            }
            self.forget(T::Climb);
            self.mark(T::Kick);
            self.wall = None;
            self.leave_ground();
            return true;
        }
        if self.ago(T::Wallrun) < 0.16
            && let Some(w) = self.spent_side[self.run_side]
        {
            let along = flat(self.vel) - w.normal * self.vel.dot(w.normal);
            let speed = along.length().max(tune.wallrun_min * 0.8);
            let away = facing.dot(w.normal);
            let in_window = self.state.is_wallrun() && (tune.dash_open..=tune.dash_close).contains(&self.state_t);
            if in_window && (0.17..0.93).contains(&away) {
                self.wallrun_dash(facing, w.normal, speed, away, tune);
            } else {
                let dir = if away > 0.15 {
                    // Go where the player looks, and carry the speed.
                    facing * (speed + 1.0) + w.normal * 1.5
                } else {
                    along.normalize_or(facing) * (speed + 0.4) + w.normal * tune.kick_out
                };
                self.vel = dir.clamp_length_max((speed + 2.5).max(12.0)) + Vec3::Y * tune.kick_vy;
                self.trick(Trick::WallKick);
            }
            self.forget(T::Wallrun);
            self.mark(T::Kick);
            self.wall = None;
            self.spent_climb = None;
            self.leave_ground();
            return true;
        }
        false
    }

    /// Turning out of a wallrun at its fastest: height is traded for speed.
    /// What came before the run decides how much, and what it is called.
    fn wallrun_dash(&mut self, facing: Vec3, normal: Vec3, speed: f32, away: f32, tune: &Tuning) {
        let coiled = self.ago(T::CoilJump) < 3.0;
        let dropped = self.run_fall >= 8.0;
        let hooked = self.ago(T::Hook) < 2.2;
        let mut gain = tune.dash_gain + if hooked { 2.0 } else { 0.0 };
        if coiled {
            gain += tune.coil_gain;
        }
        if dropped {
            gain += (self.run_fall * tune.drop_convert).min(4.5);
        }
        let dir = (facing + normal * (0.28 - away).max(0.0)).normalize();
        self.vel = dir * (speed + soft_gain(speed, gain)) + Vec3::Y * tune.dash_vy;
        self.forget(T::CoilJump);
        self.trick(if hooked {
            Trick::GrappleWallDash
        } else if dropped {
            Trick::DropDash
        } else if coiled {
            Trick::CoilDash
        } else {
            Trick::WallrunDash
        });
    }

    fn try_wallrun(&mut self, world: &impl CollisionWorld, tune: &Tuning) -> bool {
        let speed = self.speed();
        if speed < 5.0 || self.stamina < 0.05 || self.ago(T::Jump) < 0.06 || self.vel.y < -15.0 {
            return false;
        }
        let v = flat(self.vel) / speed;
        let right = Vec3::new(-v.z, 0.0, v.x);
        for (side, state) in [(right, MoveState::WallrunR), (-right, MoveState::WallrunL)] {
            // Probe slightly ahead as well, so approaching at an angle connects.
            let Some(hit) = self
                .wall_ahead(world, side, 0.42)
                .or_else(|| self.wall_ahead(world, (side + v * 0.7).normalize(), 0.62))
            else {
                continue;
            };
            let wall = Wall::new(&hit);
            let id = Self::wall_side(state);
            if self.spent_side[id].is_some_and(|w| w.same_as(&wall)) || wall.normal.dot(v) < -0.8 {
                continue;
            }
            let along = v - wall.normal * v.dot(wall.normal);
            // Looking along the wall or slightly into it, not away from it.
            if look_flat(self.yaw).dot(along) < 0.3 || along.length() < 0.55 {
                continue;
            }
            // Needs air under the feet, otherwise it is just running next to a wall.
            if world.cast_ray(self.pos + Vec3::Y * 0.3, Vec3::NEG_Y, 0.9).is_some() && self.vel.y < 2.0 {
                continue;
            }
            // Something solid just ahead is a ledge or a dead end, not a run.
            let ahead = along.normalize();
            if world.cast_capsule(self.cap, self.pos + Vec3::Y * 0.1 + wall.normal * 0.05, ahead, 2.2).is_some() {
                continue;
            }
            self.wall = Some(wall);
            if self.cap == COILED && !self.uncoil(world) {
                continue;
            }
            self.begin_run(id, wall);
            self.spent_climb = None;
            self.run_fall = (-self.vel.y).max(0.0);
            self.run_entry = speed.max(tune.wallrun_min);
            let s = speed.max(tune.wallrun_min - 1.6);
            // Fresh off an edge there is no wall above to rise along.
            let lift = if self.ago(T::Dropdown) < 1.5 { 0.8 } else { 2.8 };
            self.vel = ahead * s + Vec3::Y * self.vel.y.clamp(lift, 4.4);
            self.forget(T::JumpPress);
            self.enter(state);
            self.trick(Trick::Wallrun);
            return true;
        }
        false
    }

    /// Note a facade as used on one side. A different wall frees the other side.
    fn begin_run(&mut self, side: usize, wall: Wall) {
        self.spent_side[side] = Some(wall);
        if self.spent_side[1 - side].is_some_and(|w| !w.same_as(&wall)) {
            self.spent_side[1 - side] = None;
        }
        self.run_side = side;
    }

    fn step_wallrun(&mut self, input: &MoveInput, wish: Vec3, world: &impl CollisionWorld, tune: &Tuning, dt: f32) {
        let Some(wall) = self.wall else {
            self.enter(MoveState::Air);
            return;
        };
        self.mark(T::Wallrun);
        self.stamina -= tune.wallrun_cost / self.perks.wallrun * dt;
        if self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.08 && self.wall_exit_jump(tune) {
            return;
        }
        // Only motion along the wall counts; the inward press must not add up.
        let along = flat(self.vel) - wall.normal * self.vel.dot(wall.normal);
        let speed = along.length();
        let along = along.normalize_or_zero();
        // A ledge at the end of the run is a grab, not a crash.
        if wish.dot(along) > 0.3
            && let Some(l) = self.probe_ledge(world, along, 0.4, 2.3)
            && l.top - self.pos.y > 0.3
            && self.start_path(world, l, None, 6.0)
        {
            self.wall = None;
            self.trick(Trick::Ledge);
            return;
        }
        // Quickturn: the same wall is now on the other side, if that side is free.
        if input.quickturn {
            let other = 1 - self.run_side;
            if self.state_t > 0.1 && self.spent_side[other].is_none_or(|w| !w.same_as(&wall)) {
                self.begin_run(other, wall);
                let lift = if self.ago(T::Dropdown) < 3.0 { 0.8 } else { 2.6 };
                self.vel = -along * speed.max(tune.wallrun_min) + Vec3::Y * self.vel.y.max(lift);
                self.run_fall = 0.0;
                self.run_entry = speed.max(tune.wallrun_min);
                self.state = if other == 1 { MoveState::WallrunR } else { MoveState::WallrunL };
                self.state_t = 0.0;
                self.trick(Trick::DoubleWallrun);
                return;
            }
        }
        // Builds to a peak in the first half second, then fades: the dash window
        // sits on that peak.
        let speed = if self.state_t < 0.45 {
            speed + (self.run_entry + 1.2 - speed).clamp(0.0, 8.0 * dt)
        } else {
            speed - 1.0 * dt
        };
        // The rail carries part of the weight on its own side.
        let rail = self.loadout.left == LeftGear::MagRail && self.state == MoveState::WallrunL;
        let vy = self.vel.y - tune.wallrun_gravity * if rail { 0.45 } else { 1.0 } * dt;
        self.vel = along * speed - wall.normal * 3.0 + Vec3::Y * vy;
        self.fall_peak = 0.0;
        self.slide_move(world, dt);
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
        let attached = self.wall_ahead(world, -wall.normal, 1.0).or_else(|| {
            let h = world.cast_ray(self.pos + Vec3::Y * 0.45, -wall.normal, self.cap.radius + 1.0)?;
            (h.normal.y.abs() < 0.2 && h.dist > 0.0).then_some(h)
        });
        if let Some(h) = &attached {
            // Follow gently curved or faceted walls.
            let w = Wall::new(h);
            if w.normal.dot(wall.normal) > 0.8 {
                self.wall = Some(w);
                self.spent_side[self.run_side] = Some(w);
            }
        }
        let forward = wish.dot(along);
        if self.state_t > tune.wallrun_time * self.perks.wallrun
            || attached.is_none()
            || forward < -0.1
            || (forward < 0.2 && self.state_t > 0.25)
            || flat(self.vel).dot(along) < 3.5
            || self.stamina <= 0.0
            || input.crouch
        {
            self.stamina = self.stamina.max(0.0);
            self.wall = None;
            // Drop the inward press so leaving at a corner flies straight.
            let v = flat(self.vel);
            self.vel -= wall.normal * v.dot(wall.normal);
            self.enter(MoveState::Air);
        }
    }

    // --- pads, cables, gear ------------------------------------------------------

    fn check_pads(&mut self, features: &Features) {
        if self.ago(T::Pad) < 0.3 || self.vel.y > 1.0 || matches!(self.state, MoveState::Dead | MoveState::Zipline) {
            return;
        }
        let Some(pad) = features.pad_at(self.pos) else { return };
        let push = flat(pad.launch);
        self.pos.y = self.pos.y.max(pad.pos.y + 0.03);
        let dash = self.charging;
        if dash {
            // Charging into a pad bends the launch forward.
            let v = self.speed().max(push.length());
            self.vel = look_flat(self.yaw) * (v + soft_gain(v, pad.launch.y * 0.42)) + Vec3::Y * pad.launch.y * 0.55;
        } else if push.length() > 0.5 {
            // Directional pads aim: line the run up with the pad and guarantee
            // its designed speed, so the landing spot is dependable.
            self.vel = pad.launch;
        } else {
            self.vel.y = pad.launch.y;
        }
        self.path = None;
        self.pending = None;
        self.spent_climb = None;
        self.spent_side = [None; 2];
        self.leave_ground();
        self.mark(T::Pad);
        self.trick(if dash { Trick::SpringboardDash } else { Trick::Springboard });
    }

    fn try_zip(&mut self, features: &Features) -> bool {
        if self.ago(T::Zip) < 0.7 {
            return false;
        }
        let hands = self.pos + Vec3::Y * ZIP_HANG;
        let Some((zip, t, _)) = features.zip_near(hands, 1.35) else {
            return false;
        };
        let z = features.zips[zip];
        // A mag rail rides either way, wherever the player looks.
        let up = self.loadout.left == LeftGear::MagRail && look_dir(self.yaw, self.pitch).dot(z.dir()) < -0.1;
        let sign = if up { -1.0 } else { 1.0 };
        if (if up { t } else { z.length() - t }) < 3.0 {
            return false;
        }
        let dir = z.dir() * sign;
        self.zip = Some(ZipRide { zip, t, sign, speed: self.vel.dot(dir).clamp(8.0, 24.0) });
        self.fall_peak = 0.0;
        self.spent_climb = None;
        self.spent_side = [None; 2];
        self.enter(MoveState::Zipline);
        self.trick(Trick::Zipline);
        true
    }

    fn step_zip(&mut self, world: &impl CollisionWorld, features: &Features, tune: &Tuning, dt: f32) {
        let Some(mut ride) = self.zip else {
            self.enter(MoveState::Air);
            return;
        };
        let z = features.zips[ride.zip];
        let dir = z.dir() * ride.sign;
        let powered = self.loadout.left == LeftGear::MagRail;
        ride.speed += if powered { 16.0 } else { 7.0 - dir.y * 14.0 } * dt;
        ride.speed = ride.speed.min(tune.zip_speed.max(ride.speed - 6.0 * dt));
        // Brake into the end post so the landing stays on the roof.
        let left = |t: f32| if ride.sign > 0.0 { z.length() - t } else { t };
        ride.speed = ride.speed.min(11.0 + left(ride.t).max(0.0) * 0.8);
        ride.t += ride.speed * ride.sign * dt;
        let target = z.a + z.dir() * ride.t - Vec3::Y * ZIP_HANG;
        // Ease onto the cable instead of snapping.
        let k = if self.state_t < 0.15 { 1.0 - (-24.0 * dt).exp() } else { 1.0 };
        let offset = target - self.pos;
        let along = dir * ride.speed * dt;
        let delta = along + (offset - along) * k;
        let len = delta.length();
        self.vel = dir * ride.speed;
        let mut done = left(ride.t) <= 1.3;
        if len > 1e-5 {
            let d = delta / len;
            match sweep(world, self.cap, &mut self.pos, d, len) {
                Some(h) => {
                    self.pos += d * h.dist;
                    done |= h.normal.dot(dir) < -0.5;
                }
                None => self.pos += delta,
            }
        }
        self.zip = Some(ride);
        let hop = self.ago(T::JumpPress) < tune.buffer && self.state_t > 0.15;
        if hop || done {
            self.zip = None;
            self.mark(T::Zip);
            self.vel = flat(dir * ride.speed) * if hop { 1.0 } else { 0.85 } + Vec3::Y * if hop { 7.2 } else { 3.4 };
            self.leave_ground();
        }
    }

    // --- upkeep ----------------------------------------------------------------

    fn regen(&mut self, _tune: &Tuning, dt: f32) {
        let rate = match self.state {
            MoveState::MagHang | MoveState::WallSlide | MoveState::Glide => 0.12,
            // Sprinting on charge costs a little instead of recovering.
            _ if self.grounded && self.charging && self.speed() > 8.0 => -0.06,
            _ if self.grounded => 0.85,
            MoveState::Zipline => 0.5,
            _ => 0.0,
        };
        self.stamina = (self.stamina + rate * dt).clamp(0.0, 1.0);
        if self.ago(T::Hurt) > 2.5 {
            self.health = (self.health + 22.0 * dt).min(100.0);
        }
    }

    /// Remember the last solid footing, well away from edges.
    fn track_safe(&mut self, world: &impl CollisionWorld, dt: f32) {
        let steady = self.grounded && matches!(self.state, MoveState::Idle | MoveState::Run) && self.ground_normal.y > 0.97;
        self.safe_t = if steady { self.safe_t + dt } else { 0.0 };
        if self.lock_safe || self.safe_t < 0.2 || self.pos.y < 2.0 {
            return;
        }
        self.safe_t = 0.0;
        let solid = [Vec3::X, Vec3::NEG_X, Vec3::Z, Vec3::NEG_Z]
            .iter()
            .all(|o| world.cast_ray(self.pos + *o * 0.9 + Vec3::Y * 0.4, Vec3::NEG_Y, 0.8).is_some());
        if solid && !world.overlaps(STAND, self.pos + Vec3::Y * 0.03) {
            self.safe_pos = self.pos + Vec3::Y * 0.03;
            self.safe_yaw = self.yaw;
        }
    }
}
