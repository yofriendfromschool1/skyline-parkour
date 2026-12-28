//! The runner's skeleton: where its joints are at rest, and how they hang together.
//!
//! Seventeen joints are posed; the others follow. Shoulders lift with raised arms, and at
//! elbows, knees, shoulders and hips a helper goes half the way, or cloth and flesh would
//! fold flat where a limb bends.

use shared::glam::{Mat4, Quat, Vec3};
use std::f32::consts::PI;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(usize)]
pub enum Bone {
    Hips,
    /// Between hips and chest; bends along with the chest.
    Spine,
    Chest,
    Neck,
    Head,
    ClavL,
    ClavR,
    ArmL,
    ArmR,
    ForeL,
    ForeR,
    HandL,
    HandR,
    ThighL,
    ThighR,
    ShinL,
    ShinR,
    FootL,
    FootR,
    ToesL,
    ToesR,
    /// All four fingers at the knuckles, then at their middle joints, and the thumb.
    FingL,
    FingR,
    TipsL,
    TipsR,
    ThumbL,
    ThumbR,
    /// Half of the next joint's turn.
    HalfShoulderL,
    HalfShoulderR,
    HalfElbowL,
    HalfElbowR,
    HalfHipL,
    HalfHipR,
    HalfKneeL,
    HalfKneeR,
}

use Bone::*;

pub const BONES: usize = 35;
/// Those up to here are posed; the rest are worked out.
pub const POSED: usize = 27;

pub const ALL: [Bone; BONES] = [
    Hips, Spine, Chest, Neck, Head, ClavL, ClavR, ArmL, ArmR, ForeL, ForeR, HandL, HandR, ThighL, ThighR, ShinL, ShinR, FootL, FootR, ToesL, ToesR, FingL, FingR, TipsL, TipsR, ThumbL, ThumbR, HalfShoulderL, HalfShoulderR, HalfElbowL, HalfElbowR, HalfHipL, HalfHipR,
    HalfKneeL, HalfKneeR,
];

/// Lengths in metres, for somebody of a metre eighty.
pub const UPPER_ARM: f32 = 0.285;
pub const FOREARM: f32 = 0.250;
pub const THIGH: f32 = 0.430;
pub const SHIN: f32 = 0.385;
/// The ankle above the sole.
pub const ANKLE: f32 = 0.085;
pub const HIP_HIGH: f32 = 0.955;
/// Outward from the middle to the hip joints, and how far below the pelvis they are.
pub const HIP_OUT: f32 = 0.092;
pub const HIP_DOWN: f32 = 0.055;
pub const SHOULDER: Vec3 = Vec3::new(0.180, 0.224, 0.004);
const CLAV: Vec3 = Vec3::new(0.030, 0.232, -0.010);
/// How far the back of the hand looks outward when the arm hangs: thumbs forward.
pub const NATURAL: f32 = 1.35;
/// Arms are modelled this far out from hanging, elbows a little bent, legs a little apart.
const ARMS_OUT: f32 = 0.80;
const ELBOW: f32 = 0.24;
const LEGS_OUT: f32 = 0.055;

/// Knuckles and middle joints of the fingers and the root of the thumb, in the hand's own
/// frame: from the wrist, +Y to the fingertips, +Z the back of the hand, right hand.
pub const KNUCKLES: Vec3 = Vec3::new(0.0, 0.088, 0.001);
pub const MIDDLES: Vec3 = Vec3::new(0.0, 0.131, -0.010);
pub const THUMB: Vec3 = Vec3::new(-0.024, 0.026, -0.008);

impl Bone {
    /// -1 left, 1 right, 0 in the middle.
    pub fn side(self) -> f32 {
        match self {
            Hips | Spine | Chest | Neck | Head => 0.0,
            b if (b as usize - 5).is_multiple_of(2) => -1.0,
            _ => 1.0,
        }
    }

    pub fn parent(self) -> Option<Bone> {
        let pair = |l: Bone, r: Bone| if self.side() < 0.0 { l } else { r };
        Some(match self {
            Hips => return None,
            Spine => Hips,
            Chest => Spine,
            Neck => Chest,
            Head => Neck,
            ClavL | ClavR => Chest,
            ArmL | ArmR | HalfShoulderL | HalfShoulderR => pair(ClavL, ClavR),
            ForeL | ForeR | HalfElbowL | HalfElbowR => pair(ArmL, ArmR),
            HandL | HandR => pair(ForeL, ForeR),
            FingL | FingR | ThumbL | ThumbR => pair(HandL, HandR),
            TipsL | TipsR => pair(FingL, FingR),
            ThighL | ThighR | HalfHipL | HalfHipR => Hips,
            ShinL | ShinR | HalfKneeL | HalfKneeR => pair(ThighL, ThighR),
            FootL | FootR => pair(ShinL, ShinR),
            ToesL | ToesR => pair(FootL, FootR),
        })
    }

    /// The joint a helper goes half the way of.
    pub fn half_of(self) -> Option<Bone> {
        Some(match self {
            HalfShoulderL => ArmL,
            HalfShoulderR => ArmR,
            HalfElbowL => ForeL,
            HalfElbowR => ForeR,
            HalfHipL => ThighL,
            HalfHipR => ThighR,
            HalfKneeL => ShinL,
            HalfKneeR => ShinR,
            _ => return None,
        })
    }

    /// Where it sits in its parent's frame.
    pub fn at(self) -> Vec3 {
        let s = self.side();
        let out = |v: Vec3| Vec3::new(v.x * s, v.y, v.z);
        match self {
            Hips => Vec3::Y * HIP_HIGH,
            Spine => Vec3::Y * 0.05,
            Chest => Vec3::Y * 0.17,
            Neck => Vec3::new(0.0, 0.320, 0.014),
            Head => Vec3::new(0.0, 0.085, -0.014),
            ClavL | ClavR => out(CLAV),
            ArmL | ArmR | HalfShoulderL | HalfShoulderR => out(SHOULDER - CLAV),
            ForeL | ForeR | HalfElbowL | HalfElbowR => Vec3::NEG_Y * UPPER_ARM,
            HandL | HandR => Vec3::NEG_Y * FOREARM,
            ThighL | ThighR | HalfHipL | HalfHipR => out(Vec3::new(HIP_OUT, -HIP_DOWN, 0.0)),
            ShinL | ShinR | HalfKneeL | HalfKneeR => Vec3::NEG_Y * THIGH,
            FootL | FootR => Vec3::NEG_Y * SHIN,
            ToesL | ToesR => Vec3::new(0.0, -0.058, -0.128),
            FingL | FingR => hand_to_bone(self.side(), KNUCKLES),
            TipsL | TipsR => hand_to_bone(self.side(), MIDDLES) - hand_to_bone(self.side(), KNUCKLES),
            ThumbL | ThumbR => hand_to_bone(self.side(), THUMB),
        }
    }

    /// Its turn in the pose everything is modelled in.
    pub fn at_rest(self) -> Quat {
        if let Some(whole) = self.half_of() {
            return Quat::IDENTITY.slerp(whole.at_rest(), 0.5);
        }
        let s = self.side();
        match self {
            ArmL | ArmR => Quat::from_rotation_z(s * ARMS_OUT),
            ForeL | ForeR => Quat::from_rotation_x(ELBOW),
            ThighL | ThighR => Quat::from_rotation_z(s * LEGS_OUT),
            FootL | FootR => Quat::from_rotation_z(-s * LEGS_OUT),
            _ => Quat::IDENTITY,
        }
    }
}

/// From the frame hands are modelled in, as a right hand, to the joint at the wrist, whose
/// fingers point down: thumbs forward, the back of the hand outward.
pub fn hand_to_bone(side: f32, p: Vec3) -> Vec3 {
    hand_turn(side) * Vec3::new(p.x * side, p.y, p.z)
}

/// The turn in that; the left hand is mirrored first.
pub fn hand_turn(side: f32) -> Quat {
    Quat::from_rotation_y(side * NATURAL) * Quat::from_rotation_z(PI)
}

/// Every joint's place and turn as seen from the feet, for these turns of the joints.
pub fn globals(hips: Vec3, turn: impl Fn(Bone) -> Quat) -> [Mat4; BONES] {
    let mut g = [Mat4::IDENTITY; BONES];
    // Parents come before their children, except that helpers come last.
    for b in ALL {
        let at = if b == Hips { hips } else { b.at() };
        let local = Mat4::from_rotation_translation(turn(b), at);
        g[b as usize] = b.parent().map_or(local, |p| g[p as usize] * local);
    }
    g
}

pub fn rest() -> [Mat4; BONES] {
    globals(Vec3::Y * HIP_HIGH, Bone::at_rest)
}

/// A pose: where the hips are and how every posed joint is turned. An arm or a leg that is
/// not turned hangs straight down.
#[derive(Clone, Copy, Debug)]
pub struct Pose {
    pub hips: Vec3,
    pub turn: [Quat; POSED],
    /// Arms whose hand was put somewhere, left and right: nothing may move them after.
    pub put: [bool; 2],
}

impl Default for Pose {
    fn default() -> Self {
        Self { hips: Vec3::Y * HIP_HIGH, turn: [Quat::IDENTITY; POSED], put: [false; 2] }
    }
}

impl Pose {
    pub fn get(&self, b: Bone) -> Quat {
        self.turn[b as usize]
    }

    /// The turn of any joint: posed, or following from the pose.
    pub fn of(&self, b: Bone) -> Quat {
        match b.half_of() {
            Some(whole) => Quat::IDENTITY.slerp(self.turn[whole as usize], 0.5),
            None => self.turn[b as usize],
        }
    }

    /// Part of the way to another pose.
    pub fn toward(&mut self, goal: &Pose, k: f32) {
        self.hips = self.hips.lerp(goal.hips, k);
        for (a, b) in self.turn.iter_mut().zip(&goal.turn) {
            *a = a.slerp(*b, k);
        }
    }

    pub fn globals(&self) -> [Mat4; BONES] {
        globals(self.hips, |b| self.of(b))
    }

    /// How low the lowest sole is, heel or ball.
    pub fn lowest(&self) -> f32 {
        let g = self.globals();
        [FootL, FootR].iter().flat_map(|f| [Vec3::new(0.0, -ANKLE, 0.045), Vec3::new(0.0, -ANKLE, -0.120)].map(|o| g[*f as usize].transform_point3(o).y)).fold(f32::MAX, f32::min)
    }

    /// Stand a foot at `ankle`, seen from the feet of the whole body, the knee toward `knee`;
    /// a leg that is too short reaches as far as it can. The foot gets the turn `sole`.
    pub fn plant(&mut self, side: f32, ankle: Vec3, knee: Vec3, sole: Quat) {
        let (thigh, shin, foot) = if side < 0.0 { (ThighL, ShinL, FootL) } else { (ThighR, ShinR, FootR) };
        let pelvis = self.get(Hips);
        let hip = self.hips + pelvis * thigh.at();
        let to = ankle - hip;
        let far = to.length().clamp(0.12, THIGH + SHIN - 0.002);
        let way = to.normalize_or(Vec3::NEG_Y);
        // Law of cosines: how far the knee is off the straight line.
        let along = ((far * far + THIGH * THIGH - SHIN * SHIN) / (2.0 * far)).clamp(-THIGH, THIGH);
        let off = (THIGH * THIGH - along * along).max(0.0).sqrt();
        let out = (knee - way * knee.dot(way)).normalize_or(Vec3::NEG_Z);
        let bend = hip + way * along + out * off;
        let end = hip + way * far;
        let limb = |down: Vec3, front: Vec3| {
            // A frame whose -Y runs along the bone and whose -Z looks where the knee does.
            let y = -down.normalize_or(Vec3::NEG_Y);
            let z = -(front - y * front.dot(y)).normalize_or(Vec3::NEG_Z);
            Quat::from_mat3(&shared::glam::Mat3::from_cols(y.cross(z), y, z))
        };
        let (a, b) = (limb(bend - hip, out), limb(end - bend, out + way * 0.001));
        self.turn[thigh as usize] = pelvis.inverse() * a;
        self.turn[shin as usize] = a.inverse() * b;
        self.turn[foot as usize] = b.inverse() * sole;
    }

    /// Put the wrist of an arm at `wrist`, seen from the feet, the elbow toward `elbow`.
    pub fn reach(&mut self, side: f32, wrist: Vec3, elbow: Vec3) {
        let (clav, arm, fore) = if side < 0.0 { (ClavL, ArmL, ForeL) } else { (ClavR, ArmR, ForeR) };
        self.put[(side > 0.0) as usize] = true;
        let g = self.globals();
        let base = Quat::from_mat4(&g[clav as usize]);
        let shoulder = g[arm as usize].w_axis.truncate();
        let to = wrist - shoulder;
        let far = to.length().clamp(0.08, UPPER_ARM + FOREARM - 0.002);
        let way = to.normalize_or(Vec3::NEG_Y);
        let along = ((far * far + UPPER_ARM * UPPER_ARM - FOREARM * FOREARM) / (2.0 * far)).clamp(-UPPER_ARM, UPPER_ARM);
        let off = (UPPER_ARM * UPPER_ARM - along * along).max(0.0).sqrt();
        let out = (elbow - way * elbow.dot(way)).normalize_or(Vec3::Z);
        let bend = shoulder + way * along + out * off;
        let end = shoulder + way * far;
        let limb = |down: Vec3, back: Vec3| {
            let y = -down.normalize_or(Vec3::NEG_Y);
            let z = (back - y * back.dot(y)).normalize_or(Vec3::Z);
            Quat::from_mat3(&shared::glam::Mat3::from_cols(y.cross(z), y, z))
        };
        let (a, b) = (limb(bend - shoulder, out), limb(end - bend, out));
        self.turn[arm as usize] = base.inverse() * a;
        self.turn[fore as usize] = a.inverse() * b;
    }

    /// Lift the shoulders with the arms, as far as shoulders go. Last of all; those that are
    /// lifted already stay as they are.
    pub fn shrug(&mut self) {
        for (clav, arm, s) in [(ClavL, ArmL, -1.0f32), (ClavR, ArmR, 1.0)] {
            if self.put[(s > 0.0) as usize] || self.get(clav).angle_between(Quat::IDENTITY) > 1e-4 {
                continue;
            }
            // How high the upper arm points, from hanging to straight up.
            let up = (self.get(arm) * Vec3::NEG_Y).y * 0.5 + 0.5;
            let ahead = -(self.get(arm) * Vec3::NEG_Y).z;
            let lift = Quat::from_rotation_z(s * 0.42 * up * up) * Quat::from_rotation_y(s * 0.16 * ahead.clamp(-1.0, 1.0));
            self.turn[clav as usize] = lift;
            // The arm still points where it was meant to.
            self.turn[arm as usize] = lift.inverse() * self.turn[arm as usize];
        }
    }
}

/// Turn from pitch, yaw and roll, as poses are written down: about +X the tip of a hanging
/// limb goes forward, about +Z it goes to the right.
pub fn euler(pitch: f32, yaw: f32, roll: f32) -> Quat {
    Quat::from_rotation_y(yaw) * Quat::from_rotation_x(pitch) * Quat::from_rotation_z(roll)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_body_at_rest_has_human_proportions() {
        let g = rest();
        let at = |b: Bone| g[b as usize].w_axis.truncate();
        for (l, r) in [(ArmL, ArmR), (ForeL, ForeR), (HandL, HandR), (ThighL, ThighR), (ShinL, ShinR), (FootL, FootR), (ToesL, ToesR), (FingL, FingR), (TipsL, TipsR), (ThumbL, ThumbR)] {
            let (a, b) = (at(l), at(r));
            assert!((a.x + b.x).abs() < 1e-5 && (a.y - b.y).abs() < 1e-5 && (a.z - b.z).abs() < 1e-5, "{l:?} {a} mirrors {r:?} {b}");
            assert!(b.x > 0.0);
        }
        assert!((at(FootR).y - ANKLE).abs() < 0.004, "{}", at(FootR));
        assert!((1.55..1.60).contains(&at(Head).y) && (1.36..1.42).contains(&at(ArmR).y));
        // Thumbs forward.
        assert!(hand_to_bone(1.0, THUMB).z < -0.015 && hand_to_bone(-1.0, THUMB).z < -0.015);
        for b in ALL {
            assert!(b.parent().is_none_or(|p| (p as usize) < b as usize), "{b:?}");
        }
    }

    #[test]
    fn feet_and_hands_go_where_they_are_put() {
        let mut p = Pose { hips: Vec3::new(0.03, 0.88, 0.02), ..Default::default() };
        p.turn[Hips as usize] = euler(-0.2, 0.3, 0.1);
        for (s, foot, hand) in [(-1.0f32, FootL, HandL), (1.0, FootR, HandR)] {
            let (a, w) = (Vec3::new(s * 0.14, ANKLE, -0.10 * s), Vec3::new(s * 0.30, 1.25, -0.30));
            p.plant(s, a, Vec3::new(s * 0.2, 0.0, -1.0), Quat::IDENTITY);
            p.reach(s, w, Vec3::new(s, -0.6, 0.6));
            let g = p.globals();
            assert!(g[foot as usize].w_axis.truncate().distance(a) < 1e-3, "{}", g[foot as usize].w_axis);
            assert!(g[hand as usize].w_axis.truncate().distance(w) < 1e-3, "{}", g[hand as usize].w_axis);
            // The sole is level.
            assert!((g[foot as usize].transform_vector3(Vec3::Y) - Vec3::Y).length() < 1e-3);
        }
    }

    #[test]
    fn shoulders_lift_and_arms_stay_where_they_point() {
        let mut p = Pose::default();
        p.turn[ArmR as usize] = euler(2.9, 0.0, 0.1);
        let before = p.globals()[ArmR as usize].transform_vector3(Vec3::NEG_Y);
        p.shrug();
        let g = p.globals();
        assert!((g[ArmR as usize].transform_vector3(Vec3::NEG_Y) - before).length() < 1e-3);
        assert!(g[ArmR as usize].w_axis.y > rest()[ArmR as usize].w_axis.y + 0.03, "raised: {}", g[ArmR as usize].w_axis.y);
    }
}
