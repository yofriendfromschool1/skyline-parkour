//! How the runner holds themselves: a pose for every moment of movement.
//!
//! Forward is -Z. Pitch about +X takes a hanging limb forward and an upright trunk back;
//! roll about +Z takes a hanging limb to the right. Where a hand or a foot is on something,
//! it is put there, and the joints between follow.

use crate::bones::{self, ANKLE, Bone, Pose, euler, hand_turn};
use shared::glam::{Mat3, Quat, Vec3};
use shared::movement::{MoveState, VaultMode};
use std::f32::consts::{PI, TAU};

use Bone::*;

/// What a pose follows from.
#[derive(Clone, Copy, Debug)]
pub struct RigInput {
    pub state: MoveState,
    pub vel: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub since: f32,
    /// Extra turn of the whole body, on top of where it faces.
    pub spin: f32,
    /// On the board, also in the air with it.
    pub riding: bool,
    /// Going over something, how, and since when.
    pub vault: Option<(VaultMode, f32)>,
    /// Standing still, one hand is held out to be looked at: -1 the left, 1 the right.
    pub show: f32,
}

impl Default for RigInput {
    fn default() -> Self {
        Self { state: MoveState::Idle, vel: Vec3::ZERO, yaw: 0.0, pitch: 0.0, since: 0.0, spin: 0.0, riding: false, vault: None, show: 0.0 }
    }
}

/// The middle of the glider's bar, seen from the feet, and how far out the hands hold it.
pub const BAR: Vec3 = Vec3::new(0.0, 1.42, -0.72);
pub const BAR_HANDS: f32 = 0.27;

/// From the wrist to where a fist closes.
const FIST: f32 = 0.085;

const L: f32 = -1.0;
const R: f32 = 1.0;

fn pick(s: f32, l: Bone, r: Bone) -> Bone {
    if s < 0.0 { l } else { r }
}

/// A run, from one landing of the foot to the next: thigh, knee, ankle and toes.
const STRIDE: [[f32; 4]; 8] = [
    [0.58, -0.38, 0.12, 0.00],
    [0.18, -0.66, 0.16, 0.00],
    [-0.26, -0.44, 0.02, -0.18],
    [-0.52, -0.36, -0.55, -0.42],
    [-0.20, -1.32, -0.62, -0.10],
    [0.52, -2.02, -0.25, 0.00],
    [1.06, -1.72, 0.05, 0.00],
    [0.98, -0.86, 0.16, 0.00],
];

/// A place in that, going round once in a turn.
fn stride(phase: f32) -> [f32; 4] {
    let at = (phase / TAU).rem_euclid(1.0) * 8.0;
    let (i, t) = (at as usize % 8, at.fract());
    let get = |k: usize| STRIDE[(i + k + 7) % 8];
    let (a, b, c, d) = (get(0), get(1), get(2), get(3));
    std::array::from_fn(|n| {
        let (t2, t3) = (t * t, t * t * t);
        0.5 * (2.0 * b[n] + (c[n] - a[n]) * t + (2.0 * a[n] - 5.0 * b[n] + 4.0 * c[n] - d[n]) * t2 + (3.0 * b[n] - a[n] - 3.0 * c[n] + d[n]) * t3)
    })
}

/// Hands on a pose: small words for what poses are made of.
trait Hold {
    fn set(&mut self, b: Bone, pitch: f32, yaw: f32, roll: f32);
    /// The back bends as a whole.
    fn bow(&mut self, pitch: f32, yaw: f32, roll: f32);
    /// Head and neck share a look.
    fn look(&mut self, pitch: f32, yaw: f32, roll: f32);
    fn arm(&mut self, s: f32, pitch: f32, out: f32, elbow: f32);
    fn leg(&mut self, s: f32, pitch: f32, out: f32, knee: f32, foot: f32);
    /// Fingers: 0 loose, 1 a fist, below that flat.
    fn grip(&mut self, s: f32, k: f32);
    /// Turn a hand so that its fingers point one way and its back another, seen from the feet.
    fn palm(&mut self, s: f32, fingers: Vec3, back: Vec3);
    /// A fist round something at `at`, that runs along `rail`.
    fn hang(&mut self, s: f32, at: Vec3, elbow: Vec3, fingers: Vec3, back: Vec3);
}

impl Hold for Pose {
    fn set(&mut self, b: Bone, pitch: f32, yaw: f32, roll: f32) {
        self.turn[b as usize] = euler(pitch, yaw, roll);
    }
    fn bow(&mut self, pitch: f32, yaw: f32, roll: f32) {
        self.set(Spine, pitch * 0.45, yaw * 0.40, roll * 0.45);
        self.set(Chest, pitch * 0.55, yaw * 0.60, roll * 0.55);
    }
    fn look(&mut self, pitch: f32, yaw: f32, roll: f32) {
        self.set(Neck, pitch * 0.40, yaw * 0.40, roll * 0.45);
        self.set(Head, pitch * 0.60, yaw * 0.60, roll * 0.55);
    }
    fn arm(&mut self, s: f32, pitch: f32, out: f32, elbow: f32) {
        self.set(pick(s, ArmL, ArmR), pitch, 0.0, s * out);
        self.set(pick(s, ForeL, ForeR), elbow, 0.0, 0.0);
    }
    fn leg(&mut self, s: f32, pitch: f32, out: f32, knee: f32, foot: f32) {
        self.set(pick(s, ThighL, ThighR), pitch, 0.0, s * out);
        self.set(pick(s, ShinL, ShinR), knee, 0.0, 0.0);
        self.set(pick(s, FootL, FootR), foot, 0.0, 0.0);
    }
    fn grip(&mut self, s: f32, k: f32) {
        let turn = hand_turn(s);
        let curl = |a: f32| Quat::from_axis_angle(turn * Vec3::X, -a);
        self.turn[pick(s, FingL, FingR) as usize] = curl(k * if k > 0.0 { 1.15 } else { 0.55 });
        self.turn[pick(s, TipsL, TipsR) as usize] = curl(k * if k > 0.0 { 1.20 } else { 1.00 });
        let close = k.max(0.0);
        self.turn[pick(s, ThumbL, ThumbR) as usize] = Quat::from_axis_angle(turn * Vec3::Y, -s * 0.75 * close) * Quat::from_axis_angle(turn * Vec3::X, -0.35 * close);
    }
    fn palm(&mut self, s: f32, fingers: Vec3, back: Vec3) {
        let y = fingers.normalize_or(Vec3::Y);
        let z = (back - y * back.dot(y)).normalize_or(Vec3::Z);
        let want = Quat::from_mat3(&Mat3::from_cols(y.cross(z), y, z)) * hand_turn(s).inverse();
        let g = self.globals();
        let fore = Quat::from_mat4(&g[pick(s, ForeL, ForeR) as usize]);
        self.turn[pick(s, HandL, HandR) as usize] = fore.inverse() * want;
    }
    fn hang(&mut self, s: f32, at: Vec3, elbow: Vec3, fingers: Vec3, back: Vec3) {
        // The knuckles, not the wrist, are at it.
        self.reach(s, at - fingers.normalize_or(Vec3::Y) * FIST, elbow);
        self.palm(s, fingers, back);
        self.grip(s, 1.0);
    }
}

/// Smoothly from 0 to 1 between two moments.
fn part(t: f32, a: f32, b: f32) -> f32 {
    let k = ((t - a) / (b - a)).clamp(0.0, 1.0);
    k * k * (3.0 - 2.0 * k)
}

fn standing(p: &mut Pose, d: &RigInput) {
    let t = d.since;
    // Weight on one leg, and now and then on the other. Breath lifts chest and shoulders.
    let sway = (t * 0.36).sin();
    let shift = 0.030 * (sway * 2.2).tanh();
    let breath = (t * 1.55).sin();
    p.hips = Vec3::new(shift, bones::HIP_HIGH - 0.019 - shift.abs() * 0.10 + breath * 0.0012, 0.004);
    p.set(Hips, 0.010, -0.05 + shift * 1.4, shift * 1.9);
    p.bow(-0.012 + breath * 0.016, 0.05 - shift * 1.2, -shift * 2.6);
    // The head goes where the eyes look, and stays level.
    p.look(0.035 + d.pitch * 0.72 - breath * 0.008, shift * -0.4, shift * 0.6);
    for s in [L, R] {
        let lag = (t * 1.55 - 0.5 + s * 0.4).sin();
        let near = shift * s;
        p.arm(s, 0.035 + lag * 0.012 - near * 0.8, 0.105 + near * 0.6, 0.30 + lag * 0.02 + near * 1.2);
        p.set(pick(s, HandL, HandR), 0.10, -s * 0.10, 0.0);
        p.grip(s, 0.12 + lag * 0.02);
        p.set(pick(s, ClavL, ClavR), 0.0, 0.0, s * (0.022 + breath * 0.016));
    }
    if d.show != 0.0 {
        // Held up before the chest, the back of the hand and what is strapped on to the eye.
        let s = d.show.signum();
        p.arm(s, 0.60 + breath * 0.012, 0.26, 1.42 + breath * 0.02);
        p.set(pick(s, HandL, HandR), 0.16, s * 0.35, 0.0);
        p.grip(s, 0.20 + 0.06 * (t * 0.7).sin());
        p.look(0.20, -s * 0.30, 0.0);
    }
    // Feet a little apart, toes out, one a half step ahead.
    p.plant(L, Vec3::new(-0.118, ANKLE, -0.045), Vec3::new(-0.26, 0.0, -1.0), Quat::from_rotation_y(0.24));
    p.plant(R, Vec3::new(0.110, ANKLE, 0.055), Vec3::new(0.30, 0.0, -1.0), Quat::from_rotation_y(-0.30));
}

/// Low on both feet, one ahead: ready to go. `down` 1 is as low as it gets.
fn ducked(p: &mut Pose, d: &RigInput, phase: f32, speed: f32) {
    let breath = (d.since * 1.9).sin();
    let go = (speed / 3.4).clamp(0.0, 1.0);
    let (a, b) = (stride(phase), stride(phase + PI));
    p.hips = Vec3::new(0.0, 0.600 + breath * 0.003 + go * 0.015 * (phase * 2.0).cos(), 0.075);
    p.set(Hips, -0.50, 0.10 * (1.0 - go) + go * 0.10 * phase.sin(), 0.0);
    p.bow(-0.40, -0.14 * (1.0 - go), 0.0);
    p.look(0.78 + d.pitch * 0.5, 0.05 * (1.0 - go), 0.0);
    p.arm(L, 0.95 - 0.35 * go * a[0], 0.16, 1.15);
    p.arm(R, 0.55 - 0.35 * go * b[0], 0.20, 1.35);
    p.grip(L, 0.30);
    p.grip(R, 0.30);
    // Creeping, each foot goes ahead in turn.
    for (s, w, still) in [(L, a, -0.200f32), (R, b, 0.230)] {
        let z = still * (1.0 - go) - (w[0] - 0.2) * 0.34 * go;
        let up = go * (-(w[1] + 0.9)).max(0.0) * 0.10;
        let heel = if s > 0.0 { 1.0 - go } else { 0.0 };
        p.plant(s, Vec3::new(s * 0.125, ANKLE + 0.055 * heel + up, z), Vec3::new(s * 0.32, 0.0, -1.0), Quat::from_rotation_x(-0.62 * heel - up * 3.0));
        p.set(pick(s, ToesL, ToesR), 0.60 * heel, 0.0, 0.0);
    }
}

/// On foot, at any pace, on the ground or along a wall.
fn running(p: &mut Pose, d: &RigInput, phase: f32, lean: f32, speed: f32) {
    let k = (speed / 10.0).clamp(0.12, 1.15);
    // Slower, everything swings less.
    let far = k.powf(0.75).min(1.08);
    // Faster than legs alone go: right down into it.
    let rush = ((speed - 11.0) / 13.0).clamp(0.0, 1.0);
    let wall = match d.state {
        MoveState::WallrunL => L,
        MoveState::WallrunR => R,
        _ => 0.0,
    };
    let (a, b) = (stride(phase), stride(phase + PI));
    let (s, c) = phase.sin_cos();
    // Twice in a turn down onto a foot and up off it.
    let bob = (phase * 2.0 - 1.35).cos();
    p.hips = Vec3::new(c * 0.010 * k, bones::HIP_HIGH - 0.038 * k - bob * 0.026 * k, -0.02 * k);
    let twist = c * 0.17 * far;
    // Along a wall the feet are on it and the head is out in the street.
    p.set(Hips, -0.12 * k - rush * 0.16, twist, wall * 0.40 + lean + s * 0.035 * far);
    p.bow(-0.16 * k - rush * 0.30, -twist * 2.1, -wall * 0.16 - s * 0.05 * far);
    p.look(0.24 * k + rush * 0.40 + d.pitch * 0.5, twist * 1.1, -wall * 0.16 - lean * 0.7);
    for (side, w, o) in [(L, a, b), (R, b, a)] {
        let _ = w;
        // Arms go with the other leg, elbows closed in front and opening behind.
        let swing = (o[0] - 0.27) * 1.12;
        p.arm(side, (swing * 1.05 - 0.14) * far, 0.13 + 0.10 * (1.0 - far) + 0.05 * swing.abs(), (1.48 + swing * 0.42) * (0.35 + 0.65 * far));
        // Across the body in front.
        let arm = pick(side, ArmL, ArmR);
        p.turn[arm as usize] = Quat::from_rotation_y(-side * 0.22 * swing.max(0.0)) * p.turn[arm as usize];
        p.grip(side, 0.42 + 0.20 * k);
        let w = if side < 0.0 { a } else { b };
        p.leg(side, w[0] * far + 0.12 * k, 0.015, w[1] * (0.25 + 0.75 * far), w[2] * far);
        p.set(pick(side, ToesL, ToesR), -w[3] * far, 0.0, 0.0);
    }
    if wall == 0.0 {
        // No foot goes through the floor, whatever the stride.
        p.hips.y -= p.lowest().min(0.0);
    } else {
        // The near hand skims the wall.
        let hand = Vec3::new(wall * 0.335, 1.36 + s * 0.03, -0.24 + c * 0.05);
        p.reach(wall, hand, Vec3::new(wall * 0.2, -0.9, 0.5));
        p.palm(wall, Vec3::new(wall * 0.18, 0.80, -0.55), Vec3::new(-wall, 0.10, 0.0));
        p.grip(wall, -0.45);
    }
}

/// Both hands down on it, knees up between them, and out in front.
fn monkey(p: &mut Pose, t: f32) {
    let (plant, through, out) = (part(t, 0.0, 0.07), part(t, 0.06, 0.20), part(t, 0.23, 0.44));
    p.hips = Vec3::new(0.0, 0.98 + 0.10 * through - 0.04 * out, 0.02);
    p.set(Hips, -0.62 * plant + 0.98 * through - 0.40 * out, 0.0, 0.0);
    p.bow(-0.72 * plant + 0.10 * through + 0.36 * out, 0.0, 0.0);
    p.look(0.82 * plant - 0.42 * through - 0.20 * out, 0.0, 0.0);
    for s in [L, R] {
        // Straight arms, a shoulder's width apart, pushed down and swept back past the hips.
        p.arm(s, 1.42 * plant - 1.95 * through + 0.95 * out, 0.08 + 0.36 * through, 0.10 + 0.22 * through + 0.45 * out);
        p.set(pick(s, HandL, HandR), 1.05 * (1.0 - out), 0.0, 0.0);
        p.grip(s, -0.55 + 0.75 * out);
        p.leg(s, 1.25 * plant + 1.15 * through - 1.25 * out + if s < 0.0 { 0.10 * out } else { -0.16 * out }, 0.10 - 0.05 * through, -1.85 * plant - 0.42 * through + 1.45 * out, -0.35);
    }
}

/// One palm skims it and the whole body whips past, low and lying on the air; then square
/// again, already running.
fn skim(p: &mut Pose, t: f32) {
    let (whip, out) = (part(t, 0.0, 0.11), part(t, 0.20, 0.42));
    let side = whip * (1.0 - out);
    p.hips = Vec3::new(0.06 * side, 0.95 - 0.10 * side, 0.0);
    p.set(Hips, -0.16 - 0.10 * side, 0.42 * side, 0.92 * side);
    p.bow(-0.26 - 0.10 * side, -0.60 * side, -0.52 * side);
    p.look(0.36 + 0.10 * side, 0.12 * side, -0.38 * side);
    // Legs together, knees half bent, trailing to the right; the lower one leads out.
    p.leg(L, 0.95 * side + 1.00 * out, 0.02, -0.85 * side - 1.05 * out, -0.35);
    p.leg(R, 1.30 * side - 0.35 * out, 0.10 * side, -1.05 * side - 0.55 * out, -0.45);
    // The far arm balances ahead.
    p.arm(R, 1.05 * side + 0.45 * out, 0.42 * side + 0.12, 0.85 + 0.35 * out);
    p.grip(R, 0.25);
    // The palm stays put on the edge while the shoulder goes by it.
    let behind = part(t, 0.03, 0.26);
    if out < 0.5 {
        p.reach(L, Vec3::new(-0.36, 0.72 - 0.06 * behind, -0.34 + 0.72 * behind), Vec3::new(-0.7, 0.2, 0.7));
        p.palm(L, Vec3::new(-0.25, -0.12, -0.95), Vec3::new(-0.10, 0.96, -0.10));
        p.grip(L, -0.50);
    } else {
        p.arm(L, -0.75, 0.22, 1.20);
        p.grip(L, 0.35);
    }
}

pub fn target(d: &RigInput, phase: f32, lean: f32) -> Pose {
    let mut p = Pose::default();
    let speed = d.vel.x.hypot(d.vel.z);
    let (s, c) = phase.sin_cos();
    let t = d.since;
    match d.state {
        _ if d.vault.is_some_and(|v| v.0 == VaultMode::Monkey) => monkey(&mut p, d.vault.map_or(0.0, |v| v.1)),
        _ if d.vault.is_some() => skim(&mut p, d.vault.map_or(0.0, |v| v.1)),
        MoveState::Idle => standing(&mut p, d),
        MoveState::Run if speed < 0.6 => standing(&mut p, d),
        MoveState::Run | MoveState::WallrunL | MoveState::WallrunR => running(&mut p, d, phase, lean, speed),
        MoveState::Crouch => ducked(&mut p, d, phase, speed),
        MoveState::Dead | MoveState::Stagger => {
            // Down on one knee, a hand on the floor.
            let heave = (t * 5.0).sin() * 0.03;
            p.hips = Vec3::new(0.0, 0.50, 0.06);
            p.set(Hips, -0.55, 0.0, 0.05);
            p.bow(-0.62 + heave, 0.0, 0.0);
            p.look(0.30 - heave, 0.0, 0.0);
            p.plant(L, Vec3::new(-0.13, ANKLE, -0.24), Vec3::new(-0.2, 0.3, -1.0), Quat::IDENTITY);
            p.plant(R, Vec3::new(0.14, ANKLE + 0.02, 0.40), Vec3::new(0.2, -0.6, -1.0), Quat::from_rotation_x(-1.10));
            p.set(ToesR, 0.9, 0.0, 0.0);
            p.reach(R, Vec3::new(0.22, 0.10, -0.40), Vec3::new(0.9, 0.3, 0.6));
            p.palm(R, Vec3::new(0.15, -0.05, -1.0), Vec3::Y);
            p.grip(R, -0.35);
            p.arm(L, 0.75, 0.12, 1.25);
            p.grip(L, 0.35);
        }
        MoveState::Air => {
            // Tucked on the way up, reaching for the ground on the way down.
            let fall = ((-d.vel.y) / 12.0).clamp(-0.7, 1.0);
            let wave = if d.vel.y < -14.0 { (t * 11.0).sin() * 0.30 } else { (t * 3.1).sin() * 0.05 };
            p.set(Hips, -0.14 + 0.06 * fall, 0.10, lean);
            p.bow(-0.18 - fall * 0.10, -0.20, 0.0);
            p.look(0.20 + d.pitch * 0.5, 0.10, -lean * 0.5);
            p.arm(L, 0.72 + fall * 0.35 + wave, 0.62 + fall * 0.55, 0.62 - 0.20 * fall);
            p.arm(R, -0.42 + fall * 0.80 - wave, 0.66 + fall * 0.55, 0.78 - 0.25 * fall);
            p.leg(L, 1.18 - fall * 0.55, 0.05, -1.22 + fall * 0.68, -0.30 + 0.10 * fall);
            p.leg(R, -0.30 + fall * 0.55, 0.06, -0.92 + fall * 0.34, -0.55 + 0.25 * fall);
            p.grip(L, 0.10);
            p.grip(R, 0.15);
        }
        MoveState::Coil => {
            // Knees to chest; the root is where the feet would be.
            p.hips = Vec3::new(0.0, 1.10, 0.05);
            p.set(Hips, -0.05, 0.0, lean);
            p.bow(-0.78, 0.0, 0.0);
            p.look(0.55, 0.0, 0.0);
            for side in [L, R] {
                p.leg(side, 2.02 - side * 0.05, 0.07, -2.12 + side * 0.06, -0.35);
                // Hands on the shins.
                p.arm(side, 1.02, 0.16, 0.72);
                p.grip(side, 0.35);
            }
        }
        MoveState::Dropdown => {
            // The body faces along or out from the wall; one arm is up on it, knees ready.
            let k = part(t, 0.0, 0.25);
            let slip = (t * 7.0).sin() * 0.012;
            p.hips.y -= 0.03;
            p.set(Hips, -0.06, 0.12, 0.10);
            p.bow(-0.16, 0.22, -0.16);
            p.look(-0.10 + d.pitch * 0.6, -0.28, 0.0);
            p.arm(L, 2.85 - k * 0.20 + slip, 0.22, 0.30);
            p.set(HandL, -0.55, 0.0, 0.0);
            p.grip(L, 0.35);
            p.arm(R, 0.40, 0.62, 0.75);
            p.grip(R, 0.05);
            p.leg(L, 1.05 + slip * 2.0, 0.10, -1.45, 0.25);
            p.leg(R, 0.42, 0.10, -0.88, 0.10);
        }
        MoveState::Boost => {
            // Thrown upward off the wall: arms high, one leg still pushing.
            p.set(Hips, 0.14, 0.0, lean);
            p.bow(0.20, 0.10, 0.0);
            p.look(0.36 + d.pitch * 0.3, 0.0, 0.0);
            p.arm(L, 2.62, 0.22, 0.42);
            p.arm(R, 2.20, 0.34, 0.62);
            p.leg(L, 1.42, 0.04, -1.72, -0.30);
            p.leg(R, -0.38, 0.05, -0.18, -0.85);
            p.set(ToesR, 0.35, 0.0, 0.0);
        }
        MoveState::Downshift => {
            // Feet first, body in one line, arms out behind.
            let shiver = (t * 31.0).sin() * 0.025;
            p.set(Hips, 0.20, 0.0, lean);
            p.bow(-0.26, 0.0, 0.0);
            p.look(-0.22, 0.0, 0.0);
            p.arm(L, -0.72 + shiver, 0.52, 0.42);
            p.arm(R, -0.72 - shiver, 0.52, 0.42);
            p.leg(L, 0.34, 0.03, -0.24, -0.20);
            p.leg(R, 0.06, 0.03, -0.12, -0.35);
            p.grip(L, 0.55);
            p.grip(R, 0.55);
        }
        MoveState::Slide => {
            // On the hip, one leg out in front, the other folded under, a hand trailing.
            let jitter = (t * 38.0).sin() * 0.006;
            p.hips = Vec3::new(0.02, 0.235 + jitter, 0.10);
            p.set(Hips, 0.86, 0.10, 0.20);
            p.bow(-0.46, -0.20, -0.16);
            p.look(-0.34, 0.08, -0.08);
            p.leg(R, 0.62, 0.03, -0.16 + jitter, 0.18);
            p.leg(L, 1.34, 0.62, -2.12, -0.20);
            p.reach(L, Vec3::new(-0.44, 0.105 + jitter, 0.34), Vec3::new(-0.8, 0.7, 0.6));
            p.palm(L, Vec3::new(-0.45, -0.12, 0.60), Vec3::new(-0.05, 1.0, 0.05));
            p.grip(L, -0.30);
            p.arm(R, 1.02, 0.40, 0.95);
            p.grip(R, 0.35);
        }
        MoveState::Roll => {
            // Ball up over one shoulder; the turn itself is put on the hips afterwards.
            let open = part(t, 0.30, 0.42);
            p.hips = Vec3::new(0.0, 0.44 + 0.22 * open, 0.0);
            p.bow(-1.30 + 0.70 * open, 0.22 * (1.0 - open), 0.0);
            p.look(-0.85 + 0.95 * open, 0.35 * (1.0 - open), 0.0);
            p.arm(L, 1.55 - 0.70 * open, 0.02, 1.65);
            p.arm(R, 1.30 - 0.90 * open, 0.12, 1.75);
            p.leg(L, 2.10 - 0.70 * open, 0.05, -2.25 + 0.75 * open, -0.25);
            p.leg(R, 1.95 - 1.60 * open, 0.05, -2.15 + 0.95 * open, -0.25);
            p.grip(L, 0.45);
            p.grip(R, 0.45);
        }
        MoveState::Vault => {
            p.hips.y = 0.80;
            p.set(Hips, -0.34, 0.20, 0.42);
            p.bow(-0.40, -0.20, -0.20);
            p.look(0.50, 0.0, -0.25);
            p.arm(L, 0.60, 0.08, 0.10);
            p.set(HandL, 0.95, 0.0, 0.0);
            p.grip(L, -0.45);
            p.arm(R, -0.62, 0.80, 0.80);
            p.leg(L, 1.50, -0.18, -1.05, -0.30);
            p.leg(R, 1.18, 0.40, -0.70, -0.40);
        }
        MoveState::Mantle => {
            // Hands on the edge, then pushed down past the hips while a knee comes up.
            let k = part(t, 0.02, 0.30);
            p.set(Hips, -0.20 - 0.20 * k, 0.0, 0.0);
            p.bow(-0.20 - 0.26 * k, 0.0, 0.0);
            p.look(0.58, 0.0, 0.0);
            for side in [L, R] {
                p.arm(side, 2.62 - k * 1.95, 0.12 + 0.10 * k, 0.50 + 0.50 * (k * PI).sin());
                p.set(pick(side, HandL, HandR), 0.70 * k, 0.0, 0.0);
                p.grip(side, 0.35 - 0.70 * k);
            }
            p.leg(L, 0.40 + k * 1.30, 0.04, -0.75 - k * 1.05, -0.10);
            p.leg(R, 0.02 - 0.18 * k, 0.04, -0.35, -0.55);
        }
        MoveState::WallClimb => {
            // Hand over hand, feet running up the face.
            p.hips = Vec3::new(s * 0.015, bones::HIP_HIGH + 0.02, 0.03);
            p.set(Hips, -0.02, s * 0.08, s * 0.08);
            p.bow(0.04, -s * 0.12, -s * 0.10);
            p.look(0.62 + d.pitch * 0.2, 0.0, 0.0);
            for side in [L, R] {
                let up = side * s;
                p.set(pick(side, ClavL, ClavR), 0.0, 0.0, side * (0.26 + 0.12 * up));
                p.reach(side, Vec3::new(side * 0.20, 1.66 + 0.20 * up, -0.315), Vec3::new(side * 0.8, -0.8, 0.5));
                p.palm(side, Vec3::new(side * -0.12, 1.0, -0.10), Vec3::new(0.0, 0.10, 1.0));
                p.grip(side, 0.10);
                // The other way round below: toes on the wall.
                p.plant(side, Vec3::new(side * 0.115, 0.44 - 0.21 * up, -0.215 + 0.05 * (c * side)), Vec3::new(side * 0.55, 0.35, -1.0), Quat::from_rotation_x(0.62));
            }
        }
        MoveState::MagHang | MoveState::WallSlide => {
            // One arm locked to the wall on the left, the body hanging off it.
            let sway = (t * 2.3).sin() * 0.04;
            p.set(Hips, 0.04, 0.10, 0.16);
            p.bow(-0.04, 0.20, 0.10);
            p.look(0.14 + d.pitch * 0.4, -0.30, -0.10);
            p.set(ClavL, 0.0, 0.0, -0.30);
            p.reach(L, Vec3::new(-0.325, 1.62, -0.16), Vec3::new(-0.4, -1.0, 0.3));
            p.palm(L, Vec3::new(-0.10, 0.95, -0.25), Vec3::new(1.0, 0.0, 0.10));
            p.grip(L, 0.05);
            p.arm(R, 0.25 + sway, 0.45, 0.60);
            p.leg(L, 0.98 + sway, 0.16, -1.32, 0.10);
            p.leg(R, 0.30 - sway, 0.12, -0.70, -0.20);
        }
        MoveState::Glide => {
            // Prone under the wing, hands on its bar.
            let sway = (t * 1.9).sin() * 0.04;
            p.hips = Vec3::new(0.0, 1.45, 0.10);
            p.set(Hips, -1.10, 0.0, lean * 1.5);
            p.bow(-0.06, 0.0, 0.0);
            p.look(0.95 + d.pitch * 0.4, 0.0, 0.0);
            for side in [L, R] {
                p.hang(side, BAR + Vec3::X * side * BAR_HANDS, Vec3::new(side * 0.6, -0.8, 0.2), Vec3::new(0.0, 0.55, -0.80), Vec3::new(0.0, 0.80, 0.55));
                p.leg(side, -0.06 + sway * side, 0.04, -0.20, -0.75);
            }
        }
        MoveState::Wingsuit => {
            // Flat out, arms and legs spread, trembling a little at speed.
            let shiver = (t * 37.0).sin() * 0.012 * (speed / 20.0).min(2.0);
            p.hips.y = 1.0;
            p.set(Hips, -1.38 + (d.vel.y / 30.0).clamp(-0.6, 0.5), 0.0, lean * 2.0);
            p.bow(0.12, 0.0, 0.0);
            p.look(0.85 + d.pitch * 0.3, 0.0, 0.0);
            for side in [L, R] {
                p.arm(side, 0.10 + shiver * side, 1.32, 0.12);
                p.leg(side, 0.02, 0.24, -0.12, -0.85);
                p.grip(side, -0.30);
            }
        }
        MoveState::Skate => {
            // Side on, knees soft, arms out for balance.
            let sway = (t * 2.1).sin() * 0.05;
            p.hips = Vec3::new(0.0, 0.84, 0.0);
            p.set(Hips, -0.12, -1.05, lean * 1.2);
            p.bow(-0.20, 0.40, 0.0);
            p.look(0.12 + d.pitch * 0.4, 0.62, 0.0);
            p.arm(L, 0.30 + sway, 0.80, 0.45);
            p.arm(R, 0.05 - sway, 0.85, 0.40);
            let foot = Quat::from_rotation_y(-1.25);
            p.plant(L, Vec3::new(0.02, ANKLE + 0.095, -0.24), Vec3::new(0.9, 0.0, -0.75), foot);
            p.plant(R, Vec3::new(0.02, ANKLE + 0.095, 0.25), Vec3::new(0.9, 0.0, 0.45), foot);
        }
        MoveState::Skydive => {
            // Belly down, limbs wide; head first when looking down.
            let dive = (-d.pitch / 1.2).clamp(0.0, 1.0);
            let shiver = (t * 31.0).sin() * 0.03;
            p.hips.y = 1.0;
            p.set(Hips, -1.45 - 0.75 * dive, 0.0, lean);
            p.bow(0.34 * (1.0 - dive) + 0.08, 0.0, 0.0);
            p.look(0.70 - 0.30 * dive, 0.0, 0.0);
            for side in [L, R] {
                let open = 1.0 - dive;
                p.arm(side, 0.85 * open - 0.18 * dive - shiver * side, 1.25 - 0.98 * dive, 0.75 * open + 0.12);
                p.leg(side, -0.18 * open, 0.05 + 0.26 * open, -0.75 * open - 0.08 + shiver * side, -0.65);
                p.grip(side, -0.25);
            }
        }
        MoveState::Dive => {
            // Head first along the way it goes: arms laid back, legs closed, toes long.
            let flight = if d.vel.length() > 0.5 { d.vel / d.vel.length() } else { Vec3::NEG_Y };
            // Never quite level, and just short of straight down.
            let tip = flight.y.clamp(-1.0, 0.4).acos().clamp(1.30, 2.85);
            let shiver = (t * 29.0).sin() * 0.018 * (d.vel.length() / 30.0).min(1.3);
            let k = part(t, 0.0, 0.16);
            p.hips = Vec3::new(0.0, 0.95 + 0.05 * k, 0.0);
            p.set(Hips, -tip, 0.0, lean * 1.4);
            p.bow(0.24, 0.0, 0.0);
            // Eyes on where it is going to end.
            p.look(0.42 + (d.pitch * 0.25), 0.0, 0.0);
            for side in [L, R] {
                p.arm(side, -0.34 + shiver * side, 0.30, 0.16);
                p.set(pick(side, HandL, HandR), -0.15, 0.0, 0.0);
                p.grip(side, -0.22);
                p.set(pick(side, ClavL, ClavR), 0.0, -side * 0.12, 0.0);
            }
            p.leg(L, 0.02 + shiver, 0.015, -0.14, -0.95);
            p.leg(R, 0.20 - shiver, 0.015, -0.42, -0.95);
            p.set(ToesL, -0.25, 0.0, 0.0);
            p.set(ToesR, -0.25, 0.0, 0.0);
        }
        MoveState::Phase => {
            // Drawn out thin behind the blade.
            p.set(Hips, -0.55, 0.0, 0.0);
            p.bow(-0.30, 0.25, 0.0);
            p.look(0.60, -0.20, 0.0);
            p.arm(L, -0.80, 0.25, 0.30);
            p.arm(R, 1.72, 0.05, 0.14);
            p.grip(R, 1.0);
            p.leg(L, 0.90, 0.02, -1.00, 0.0);
            p.leg(R, -0.58, 0.02, -0.40, -0.70);
        }
        MoveState::AxeHang => {
            // The left hand on an axe in the wall ahead, feet braced against it.
            let sway = (t * 2.0).sin() * 0.03;
            p.set(Hips, -0.02, 0.0, sway);
            p.bow(0.02, 0.16, 0.0);
            p.look(0.34 + d.pitch * 0.3, -0.10, 0.0);
            p.set(ClavL, 0.0, 0.0, -0.36);
            p.arm(L, 2.82, 0.04, 0.20);
            p.grip(L, 1.0);
            p.reach(R, Vec3::new(0.24, 1.36, -0.30), Vec3::new(0.8, -0.8, 0.4));
            p.palm(R, Vec3::new(0.05, 1.0, -0.15), Vec3::new(0.0, 0.1, 1.0));
            p.grip(R, 0.0);
            p.plant(L, Vec3::new(-0.13, 0.42, -0.21), Vec3::new(-0.5, 0.4, -1.0), Quat::from_rotation_x(0.60));
            p.plant(R, Vec3::new(0.14, 0.26, -0.20), Vec3::new(0.5, 0.4, -1.0), Quat::from_rotation_x(0.60));
        }
        MoveState::Zipline | MoveState::Swing | MoveState::Tether => {
            let sway = (t * 2.8).sin() * 0.07;
            let drag = (speed / 22.0).min(1.0);
            let one = d.state == MoveState::Swing;
            p.set(Hips, 0.34 * drag + sway, 0.0, lean);
            p.bow(0.06 - 0.10 * drag, if one { 0.18 } else { 0.0 }, 0.0);
            p.look(0.08 + d.pitch * 0.4, 0.0, 0.0);
            // Straight up in the world, whatever the body does.
            for side in [L, R] {
                if one && side > 0.0 {
                    p.arm(R, 0.30, 0.35, 0.95);
                    p.grip(R, 0.25);
                    continue;
                }
                p.set(pick(side, ClavL, ClavR), 0.0, 0.0, side * 0.40);
                let ahead = if one { -0.30 } else { -0.03 };
                let at = Vec3::new(side * if one { 0.06 } else { 0.085 }, 2.05, ahead);
                p.hang(side, at, Vec3::new(side * 0.8, -0.3, 0.3), Vec3::new(0.0, 1.0, if one { -0.6 } else { 0.0 }), Vec3::new(side * 0.2, 0.0, 1.0));
            }
            p.leg(L, 0.42 + sway, 0.03, -0.85, -0.35);
            p.leg(R, 0.12 - sway, 0.03, -0.48, -0.45);
        }
        MoveState::SwingBar => {
            // Two hands gripping an overhead horizontal Swing Bar while legs whip forward through the arc.
            let arc = (t * 5.2).sin().clamp(-0.6, 1.0);
            p.set(Hips, 0.48 * arc, 0.0, lean * 0.5);
            p.bow(-0.18 * arc, 0.0, 0.0);
            p.look(0.10 + d.pitch * 0.35, 0.0, 0.0);
            for side in [L, R] {
                p.set(pick(side, ClavL, ClavR), 0.0, 0.0, side * 0.45);
                let at = Vec3::new(side * 0.24, 2.08, -0.06);
                p.hang(side, at, Vec3::new(side * 0.7, -0.25, 0.35), Vec3::new(0.0, 1.0, 0.0), Vec3::new(side * 0.15, 0.0, 1.0));
                p.grip(side, 1.0);
            }
            p.leg(L, 0.62 * arc + 0.18, 0.03, -0.70, -0.35);
            p.leg(R, 0.52 * arc + 0.06, 0.03, -0.58, -0.40);
        }
        MoveState::Truss => {
            // Alternating hands and feet climbing rungs on a steel lattice Truss.
            let step = (phase * 1.4).sin();
            p.set(Hips, -0.06, 0.0, step * 0.04);
            p.bow(0.08, -step * 0.06, 0.0);
            p.look(0.32 + d.pitch * 0.35, 0.0, 0.0);
            for side in [L, R] {
                let s = side * step;
                let h = 1.62 + s * 0.24;
                p.reach(side, Vec3::new(side * 0.22, h, -0.28), Vec3::new(side * 0.55, -0.45, 0.45));
                p.palm(side, Vec3::new(0.0, 1.0, -0.1), Vec3::new(0.0, 0.0, 1.0));
                p.grip(side, 0.95);
                p.plant(side, Vec3::new(side * 0.18, 0.38 - s * 0.16, -0.22), Vec3::new(side * 0.2, 0.2, -1.0), Quat::from_rotation_x(0.45));
            }
        }
        MoveState::LedgeHang => {
            // Hanging cleanly from a roof ledge with subtle shimmy sway.
            let sway = (phase * 1.1).sin() * 0.06;
            p.set(Hips, -0.05, 0.0, sway);
            p.bow(0.10, 0.0, 0.0);
            p.look(0.40 + d.pitch * 0.35, 0.0, 0.0);
            for side in [L, R] {
                let at = Vec3::new(side * 0.26, 1.98, -0.16);
                p.hang(side, at, Vec3::new(side * 0.65, -0.35, 0.40), Vec3::new(0.0, 1.0, 0.0), Vec3::new(side * 0.1, 0.0, 1.0));
                p.grip(side, 1.0);
            }
            p.leg(L, 0.15, 0.04, -0.22, -0.10);
            p.leg(R, 0.22, 0.04, -0.34, -0.12);
        }
        MoveState::Dropkick => {
            // Athletic midair Dropkick: torso leaned back, right leg thrust forward.
            p.set(Hips, -0.12, 0.0, 0.0);
            p.bow(-0.62, 0.0, 0.0);
            p.look(0.45, 0.0, 0.0);
            p.arm(L, 0.35, -0.55, 0.45);
            p.arm(R, 0.30, 0.55, 0.40);
            p.leg(L, 0.55, 0.12, -1.05, -0.25);
            p.leg(R, -1.15, -0.04, -0.08, 0.22);
        }
    }
    p.shrug();
    if d.spin != 0.0 && d.vault.is_none() {
        // Whipped off a wall: drawn in tight round the axis, one arm still thrown out.
        let k = (d.spin.abs() / TAU * PI).sin();
        let mut tight = p;
        tight.put = [false; 2];
        (tight.turn[ClavL as usize], tight.turn[ClavR as usize]) = (Quat::IDENTITY, Quat::IDENTITY);
        tight.bow(-0.20, 0.35, 0.0);
        tight.arm(L, 0.35, 1.25, 0.35);
        tight.arm(R, 1.05, 0.05, 1.75);
        tight.leg(L, 1.30, 0.02, -1.65, -0.30);
        tight.leg(R, 0.30, 0.02, -0.70, -0.55);
        tight.grip(R, 0.7);
        tight.shrug();
        p.toward(&tight, k);
    }
    if d.riding && d.state != MoveState::Skate {
        // In the air with the board under the feet.
        p.plant(L, Vec3::new(0.02, ANKLE + 0.095, -0.24), Vec3::new(0.9, 0.0, -0.75), Quat::from_rotation_y(-1.25));
        p.plant(R, Vec3::new(0.02, ANKLE + 0.095, 0.25), Vec3::new(0.9, 0.0, 0.45), Quat::from_rotation_y(-1.25));
    }
    p
}

/// How quickly a body gets into a pose: a share of the way each second, about.
pub fn quickness(d: &RigInput) -> f32 {
    match d.state {
        _ if d.vault.is_some() => 30.0,
        MoveState::Vault | MoveState::Roll | MoveState::Mantle | MoveState::Coil | MoveState::Boost => 26.0,
        MoveState::Slide | MoveState::Dropdown | MoveState::Downshift => 20.0,
        MoveState::Idle | MoveState::Crouch => 10.0,
        MoveState::Dive => 13.0,
        _ => 16.0,
    }
}

/// The turn of the hips in a roll, over the shoulder and back onto the feet.
pub fn tumble(since: f32) -> f32 {
    let k = (since / 0.42).min(1.0);
    k * TAU
}

/// Steps to a second, as a phase.
pub fn cadence(state: MoveState, speed: f32) -> f32 {
    match state {
        MoveState::WallClimb => 11.0,
        MoveState::Crouch => 1.2 + speed * 1.9,
        _ => 3.4 + speed * 0.97,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all_states() -> Vec<MoveState> {
        use MoveState::*;
        vec![Idle, Run, Air, Coil, Dropdown, Crouch, Slide, Roll, Vault, Mantle, WallrunL, WallrunR, WallClimb, Zipline, Swing, MagHang, WallSlide, Glide, Stagger, Dead, Boost, Downshift, Wingsuit, Skydive, Tether, AxeHang, Skate, Phase, Dive, SwingBar, Truss, LedgeHang]
    }

    /// How far a joint is bent about its own axis, forward or back.
    fn about(q: Quat) -> f32 {
        let (axis, a) = q.to_axis_angle();
        let a = if a > PI { a - TAU } else { a };
        a * axis.x.signum()
    }

    #[test]
    fn no_pose_bends_a_joint_the_wrong_way() {
        for state in all_states() {
            for k in 0..24 {
                let phase = k as f32 / 24.0 * TAU;
                let d = RigInput { state, vel: Vec3::new(0.0, -6.0, -10.0), since: k as f32 * 0.05, ..Default::default() };
                let p = target(&d, phase, 0.0);
                for b in [ShinL, ShinR] {
                    let bend = about(p.get(b));
                    assert!(bend < 0.15 && bend > -2.6, "{state:?} at {phase:.1}: knee {bend}");
                }
                for b in [ForeL, ForeR] {
                    let bend = about(p.get(b));
                    assert!((-0.12..2.7).contains(&bend), "{state:?} at {phase:.1}: elbow {bend}");
                }
                assert!(p.turn.iter().all(|q| q.is_finite() && (q.length() - 1.0).abs() < 1e-3), "{state:?}");
            }
        }
    }

    #[test]
    fn feet_are_on_the_ground_and_not_in_it() {
        for (state, speed) in [(MoveState::Idle, 0.0f32), (MoveState::Crouch, 0.0), (MoveState::Crouch, 3.0), (MoveState::Run, 4.0), (MoveState::Run, 10.7), (MoveState::Run, 18.0)] {
            let (mut lowest, mut highest) = (f32::MAX, f32::MIN);
            for k in 0..48 {
                let phase = k as f32 / 48.0 * TAU;
                let sole = target(&RigInput { state, vel: Vec3::NEG_Z * speed, since: k as f32 * 0.2, ..Default::default() }, phase, 0.0).lowest();
                lowest = lowest.min(sole);
                highest = highest.max(sole);
            }
            println!("{state:?} at {speed}: lowest sole from {lowest:.3} to {highest:.3}");
            assert!(lowest > -0.012, "{state:?} at {speed}: {lowest} into the ground");
            assert!(highest < if speed > 6.0 { 0.20 } else { 0.07 }, "{state:?} at {speed}: floats at {highest}");
        }
    }

    #[test]
    fn hands_are_where_they_hold() {
        // On the glider's bar.
        let g = target(&RigInput { state: MoveState::Glide, ..Default::default() }, 0.0, 0.0).globals();
        for (s, hand) in [(L, HandL), (R, HandR)] {
            let fist = g[hand as usize].transform_point3(bones::hand_to_bone(s, Vec3::Y * FIST));
            assert!(fist.distance(BAR + Vec3::X * s * BAR_HANDS) < 0.02, "{fist}");
        }
        // Flat against the wall in a wallrun: near it, and not in it.
        for (state, s, hand) in [(MoveState::WallrunL, L, HandL), (MoveState::WallrunR, R, HandR)] {
            let g = target(&RigInput { state, vel: Vec3::NEG_Z * 12.0, ..Default::default() }, 1.0, 0.0).globals();
            let x = g[hand as usize].w_axis.x * s;
            assert!((0.28..0.36).contains(&x), "{x}");
        }
    }

    #[test]
    fn a_dive_goes_head_first_the_way_it_falls() {
        for v in [Vec3::new(0.0, -30.0, -4.0), Vec3::new(0.0, -18.0, -18.0), Vec3::new(0.0, -8.0, -28.0)] {
            let g = target(&RigInput { state: MoveState::Dive, vel: v, since: 0.5, ..Default::default() }, 0.0, 0.0).globals();
            let line = (g[Head as usize].w_axis - g[Hips as usize].w_axis).truncate().normalize();
            assert!(line.dot(v.normalize()) > 0.90, "{v}: the body points {line}");
        }
    }
}
