//! Articulated runner figure, posed procedurally from movement state. Used for
//! other players, ghosts and the local player's own shadow.

use crate::rays::AlwaysForRays;
use crate::sculpt::{band, chamfered, joined, loft, loft_forward, mirrored, plate, sweep, tailored};
use bevy::camera::visibility::RenderLayers;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use crate::models::{self, Form, Paint, rod};
use shared::loadout::{BackGear, Glove, HipGear, LegGear, Loadout, skin};
use shared::movement::{MoveState, VaultMode};
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Accent colours handed out by the server, in join order.
pub const ACCENTS: [(f32, f32, f32); 10] = [
    (1.0, 0.10, 0.06),
    (0.02, 0.62, 0.95),
    (1.0, 0.56, 0.02),
    (0.16, 0.80, 0.24),
    (0.78, 0.14, 0.90),
    (1.0, 0.18, 0.50),
    (0.02, 0.78, 0.66),
    (0.95, 0.82, 0.05),
    (0.36, 0.30, 1.0),
    (0.92, 0.92, 0.95),
];

pub fn accent(i: u8) -> LinearRgba {
    let (r, g, b) = ACCENTS[i as usize % ACCENTS.len()];
    LinearRgba::rgb(r, g, b)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Joint {
    Hips,
    Chest,
    Head,
    ArmL,
    ArmR,
    ForeL,
    ForeR,
    ThighL,
    ThighR,
    ShinL,
    ShinR,
    /// Between hips and chest; bends along with the chest.
    Spine,
    FootL,
    FootR,
}

const JOINTS: usize = 14;

/// The middle of the glider's bar, seen from the feet.
const BAR: Vec3 = Vec3::new(0.0, 1.42, -0.74);

/// Joint angles in radians plus where the hips are.
#[derive(Clone, Copy, Debug)]
struct Pose {
    hips: Vec3,
    /// Pitch, yaw, roll per joint.
    rot: [Vec3; JOINTS],
}

#[derive(Component)]
pub struct Rig {
    joints: [Entity; JOINTS],
    pose: Pose,
    phase: f32,
    lean: f32,
    last_yaw: f32,
}

/// What the rig needs to know each frame.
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
}

/// Latest input for a rig; systems elsewhere fill this in.
#[derive(Component)]
pub struct Drive(pub RigInput);

impl Default for Drive {
    fn default() -> Self {
        Self(RigInput { state: MoveState::Idle, vel: Vec3::ZERO, yaw: 0.0, pitch: 0.0, since: 0.0, spin: 0.0, riding: false, vault: None })
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Skin {
    Solid(LinearRgba),
    Ghost,
    /// Only seen by the sun: the local player's shadow.
    Shadow,
    /// The local player's own body: in first person without head and arms, from
    /// outside all of it.
    Own(LinearRgba),
}

#[derive(Resource)]
pub struct RigMeshes {
    pelvis: Handle<Mesh>,
    waist: Handle<Mesh>,
    hem: Handle<Mesh>,
    chest: Handle<Mesh>,
    collar: Handle<Mesh>,
    hood: Handle<Mesh>,
    neck: Handle<Mesh>,
    /// Straps over both shoulders and across the chest.
    harness: Handle<Mesh>,
    /// Zip, yoke and side seams of the jacket.
    seams: Handle<Mesh>,
    panels: Handle<Mesh>,
    belt: Handle<Mesh>,
    head: Handle<Mesh>,
    visor: Handle<Mesh>,
    mask: Handle<Mesh>,
    crest: Handle<Mesh>,
    brow: Handle<Mesh>,
    cap: Handle<Mesh>,
    arm: Handle<Mesh>,
    arm_band: Handle<Mesh>,
    elbow: Handle<Mesh>,
    fore: Handle<Mesh>,
    bracer: Handle<Mesh>,
    /// Left and right: palm, digits, guards, grip.
    hands: [[Handle<Mesh>; 4]; 2],
    thigh: Handle<Mesh>,
    thigh_strap: Handle<Mesh>,
    shin: Handle<Mesh>,
    sock: Handle<Mesh>,
    knee: Handle<Mesh>,
    knee_inner: Handle<Mesh>,
    braces: Handle<Mesh>,
    guard: Handle<Mesh>,
    shoe: Handle<Mesh>,
    midsole: Handle<Mesh>,
    outsole: Handle<Mesh>,
    toe: Handle<Mesh>,
    heel: Handle<Mesh>,
    ankle: Handle<Mesh>,
    laces: Handle<Mesh>,
    stripes: Handle<Mesh>,
    /// Rows of stitches on the jacket, tape that throws light back, pouches on the belt.
    stitches: Handle<Mesh>,
    tape: Handle<Mesh>,
    waist_tape: Handle<Mesh>,
    arm_tape: Handle<Mesh>,
    shin_tape: Handle<Mesh>,
    leg_stitch: Handle<Mesh>,
    pouches: Handle<Mesh>,
    pack: Handle<Mesh>,
    cube: Handle<Mesh>,
    ball: Handle<Mesh>,
    rod: Handle<Mesh>,
    ring: Handle<Mesh>,
    pill: Handle<Mesh>,
    cone: Handle<Mesh>,
    /// The glider: cloth and frame.
    wing: [Handle<Mesh>; 2],
    /// The sword: its light and its core.
    blade: [Handle<Mesh>; 2],
    /// Wingsuit cloth, wrist to hip on both sides and between the legs.
    suit_panels: Handle<Mesh>,
    cloth: Handle<StandardMaterial>,
    jacket: Handle<StandardMaterial>,
    pad: Handle<StandardMaterial>,
    rubber: Handle<StandardMaterial>,
    thread: Handle<StandardMaterial>,
    /// Tape that is bright in any light.
    safety: Handle<StandardMaterial>,
    steel: Handle<StandardMaterial>,
    ghost: Handle<StandardMaterial>,
    weave: Handle<Image>,
    wear: Handle<Image>,
    carbon: Handle<Image>,
    carbon_bumps: Handle<Image>,
}

impl RigMeshes {
    /// Give a material the surface of cloth; coated and metallic ones less of it.
    pub fn woven(&self, m: &mut StandardMaterial, metal: f32) {
        if metal < 0.3 {
            m.normal_map_texture = Some(self.weave.clone());
            m.metallic_roughness_texture = Some(self.wear.clone());
            m.uv_transform = bevy::math::Affine2::from_scale(Vec2::splat(1.0 / crate::textures::CLOTH_TILE));
        }
    }

    pub fn wing(&self) -> (Handle<Mesh>, Handle<Mesh>) {
        (self.wing[0].clone(), self.wing[1].clone())
    }

    /// Or of carbon fibre.
    pub fn fibre(&self, m: &mut StandardMaterial) {
        m.base_color_texture = Some(self.carbon.clone());
        m.normal_map_texture = Some(self.carbon_bumps.clone());
        m.uv_transform = bevy::math::Affine2::from_scale(Vec2::splat(0.6 / crate::textures::FIBRE_TILE));
    }
}

/// Double-sided cloth in the plane of the chest, as if the arms were held out: taut at
/// its seams, bellied between them, with a stiffening rib along each.
fn suit_mesh() -> Mesh {
    const N: usize = 8;
    let mut parts = Vec::new();
    let v = Vec3::new;
    for s in [-1.0f32, 1.0] {
        let (shoulder, wrist, hip, ankle) = (v(s * 0.17, 0.26, 0.0), v(s * 0.74, 0.12, 0.02), v(s * 0.13, -0.30, 0.0), v(s * 0.30, -1.02, 0.03));
        let knee = v(0.0, -0.80, 0.01);
        for [a, b, c] in [[shoulder, wrist, hip], [v(0.0, -0.30, 0.0), hip, knee], [hip, ankle, knee]] {
            // Rows from one side to the corner opposite.
            let rows: Vec<Vec<Vec3>> = (0..=N)
                .map(|i| {
                    let t = i as f32 / N as f32;
                    (0..=N)
                        .map(|k| {
                            let u = k as f32 / N as f32;
                            let (l, r) = (a.lerp(c, t), b.lerp(c, t));
                            l.lerp(r, u) + Vec3::Z * 0.055 * (u * PI).sin() * (t * PI).sin()
                        })
                        .collect()
                })
                .collect();
            parts.push(crate::sculpt::sheet(&rows, Vec3::Z));
            parts.push(crate::sculpt::sheet(&rows, Vec3::NEG_Z));
        }
        for (a, b) in [(shoulder, wrist), (wrist, hip), (hip, ankle), (v(s * 0.15, 0.02, 0.0), v(s * 0.52, 0.02, 0.045))] {
            parts.push(sweep(&[(a, 0.007, 0.007), (a.lerp(b, 0.5) + Vec3::Z * 0.004, 0.007, 0.007), (b, 0.007, 0.007)], Vec3::Z, 8, 2.0));
        }
    }
    joined(parts)
}

/// A row of stitches along a line: five millimetres of thread, four of cloth.
fn stitches(path: &[Vec3], out: Vec3) -> Vec<Mesh> {
    let mut parts = Vec::new();
    let mut left = 0.0;
    for w in path.windows(2) {
        let (d, long) = ((w[1] - w[0]).normalize_or(Vec3::Y), w[0].distance(w[1]));
        let turn = Quat::from_mat3(&Mat3::from_cols(d.cross(out).normalize_or(Vec3::X), d, d.cross(out).normalize_or(Vec3::X).cross(d)));
        let mut at = left;
        while at < long {
            parts.push(chamfered(0.3).transformed_by(Transform::from_translation(w[0] + d * at).with_rotation(turn).with_scale(Vec3::new(0.0015, 0.0052, 0.0012))));
            at += 0.0092;
        }
        left = at - long;
    }
    parts
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut images: ResMut<Assets<Image>>) {
    // Half widths and depths in metres, every joint at the origin of its part.
    let v = Vec3::new;
    let pelvis = loft(&[(-0.160, 0.045, 0.060, 0.0), (-0.115, 0.120, 0.095, 0.006), (-0.04, 0.140, 0.099, 0.006), (0.04, 0.128, 0.090, 0.003), (0.11, 0.118, 0.084, 0.0)], 28, 2.35);
    // Short enough that the legs swing clear of it.
    let waist = loft(&[(-0.090, 0.158, 0.120, 0.004), (-0.082, 0.163, 0.129, 0.006), (-0.055, 0.161, 0.125, 0.005), (-0.030, 0.158, 0.118, 0.005), (0.02, 0.137, 0.100, 0.002), (0.055, 0.139, 0.102, 0.001), (0.12, 0.137, 0.100, 0.0), (0.21, 0.150, 0.110, 0.0)], 30, 2.35);
    let hem = joined((0..4).map(|k| band((-0.098 + k as f32 * 0.0072, -0.0915 + k as f32 * 0.0072), (0.170, 0.136), 0.0095, (0.0, TAU), 0.006)));
    let chest = loft(
        &[(-0.09, 0.143, 0.106, 0.0), (0.0, 0.160, 0.115, -0.003), (0.09, 0.184, 0.124, -0.008), (0.17, 0.203, 0.124, -0.006), (0.225, 0.200, 0.113, 0.002), (0.275, 0.158, 0.092, 0.010), (0.312, 0.100, 0.076, 0.014), (0.332, 0.070, 0.066, 0.014)],
        34,
        2.5,
    );
    // A standing collar, open in front, and the hood lying behind it.
    let collar = joined([band((0.268, 0.338), (0.092, 0.080), 0.011, (-2.45, 2.45), 0.012), band((0.330, 0.342), (0.092, 0.080), 0.015, (-2.45, 2.45), 0.012)]);
    let hood = loft(&[(0.175, 0.040, 0.014, 0.118), (0.215, 0.088, 0.028, 0.116), (0.265, 0.112, 0.046, 0.100), (0.312, 0.108, 0.058, 0.074), (0.342, 0.090, 0.056, 0.054), (0.350, 0.074, 0.046, 0.050)], 24, 2.2);
    let neck = loft(&[(0.29, 0.060, 0.060, 0.010), (0.36, 0.050, 0.052, 0.004), (0.44, 0.050, 0.054, 0.0)], 18, 2.0);
    let strap = |x: f32| {
        let path = [(-0.085, -0.1105), (0.02, -0.1230), (0.11, -0.1375), (0.19, -0.1290), (0.248, -0.1030), (0.292, -0.0480), (0.303, 0.0080), (0.285, 0.0640), (0.225, 0.1130), (0.12, 0.1240), (0.0, 0.1210), (-0.08, 0.1120)];
        let lean = |y: f32| x * (1.0 - 0.22 * ((y - 0.10) / 0.2).clamp(0.0, 1.0));
        sweep(&path.map(|(y, z)| (v(lean(y), y, z), 0.0175, 0.0042)), Vec3::X, 12, 5.0)
    };
    let across = |y: f32, z: f32, w: f32| sweep(&[(v(-0.088, y, z + 0.004), w, 0.0040), (v(0.0, y - 0.004, z), w, 0.0040), (v(0.088, y, z + 0.004), w, 0.0040)], Vec3::Y, 10, 5.0);
    let harness = joined([strap(-0.090), strap(0.090), across(0.135, -0.1425, 0.0085), across(0.035, 0.1275, 0.0090)]);
    let line = |p: &[Vec3], side: Vec3| sweep(&p.iter().map(|p| (*p, 0.0021, 0.0021)).collect::<Vec<_>>(), side, 8, 2.0);
    let flank = line(&[v(0.140, -0.085, -0.020), v(0.158, 0.00, -0.024), v(0.181, 0.085, -0.028), v(0.196, 0.150, -0.030)], Vec3::Z);
    let yoke = line(&[v(0.186, 0.180, 0.052), v(0.120, 0.172, 0.106), v(0.0, 0.158, 0.1195), v(-0.120, 0.172, 0.106), v(-0.186, 0.180, 0.052)], Vec3::Y);
    let zip = sweep(&[(v(0.0, -0.088, -0.1070), 0.0058, 0.0030), (v(0.0, 0.0, -0.1190), 0.0058, 0.0030), (v(0.0, 0.09, -0.1330), 0.0058, 0.0030), (v(0.0, 0.17, -0.1310), 0.0058, 0.0030), (v(0.0, 0.225, -0.1120), 0.0058, 0.0030), (v(0.0, 0.272, -0.0840), 0.0050, 0.0026)], Vec3::X, 10, 4.0);
    let seams = joined([flank.clone(), mirrored(&flank), yoke, zip]);
    let panel = sweep(&[(v(0.1450, -0.080, 0.030), 0.018, 0.003), (v(0.1600, -0.010, 0.032), 0.030, 0.004), (v(0.1790, 0.065, 0.034), 0.026, 0.004), (v(0.1930, 0.125, 0.036), 0.010, 0.003)], Vec3::Z, 14, 3.0);
    let panels = joined([panel.clone(), mirrored(&panel)]);
    let belt = joined([band((0.052, 0.084), (0.1435, 0.1065), 0.0075, (0.0, TAU), 0.003), chamfered(0.14).transformed_by(Transform::from_xyz(0.0, 0.068, -0.1080).with_scale(v(0.046, 0.036, 0.012)))]);
    let head = loft(
        &[(-0.018, 0.040, 0.052, -0.014), (0.022, 0.064, 0.086, -0.012), (0.072, 0.080, 0.103, -0.003), (0.130, 0.0875, 0.111, 0.004), (0.188, 0.0815, 0.105, 0.009), (0.236, 0.057, 0.075, 0.012), (0.260, 0.019, 0.028, 0.012)],
        32,
        2.2,
    );
    let arm = loft(&[(0.062, 0.030, 0.034, 0.0), (0.034, 0.060, 0.062, 0.0), (-0.025, 0.0685, 0.0705, 0.0), (-0.095, 0.0610, 0.0635, 0.0), (-0.160, 0.0545, 0.0575, 0.002), (-0.195, 0.0555, 0.0580, 0.002), (-0.222, 0.0505, 0.0535, 0.001), (-0.246, 0.0530, 0.0555, 0.0), (-0.300, 0.0400, 0.0425, 0.0)], 22, 2.12);
    let arm_band = band((-0.150, -0.118), (0.0590, 0.0615), 0.0060, (0.0, TAU), 0.001);
    let fore = loft(&[(0.028, 0.040, 0.042, 0.0), (-0.020, 0.0495, 0.0510, 0.0), (-0.045, 0.0465, 0.0480, 0.0), (-0.070, 0.0490, 0.0500, 0.0), (-0.130, 0.0425, 0.0435, 0.0), (-0.215, 0.0310, 0.0290, 0.0), (-0.245, 0.0270, 0.0245, 0.0)], 20, 2.1);
    let bracer = joined([
        loft(&[(-0.078, 0.0470, 0.0480, 0.0), (-0.086, 0.0525, 0.0535, 0.0), (-0.14, 0.0475, 0.0485, 0.0), (-0.192, 0.0395, 0.0380, 0.0), (-0.200, 0.0330, 0.0310, 0.0)], 22, 2.2),
        band((-0.112, -0.098), (0.0510, 0.0520), 0.0060, (0.0, TAU), 0.0),
        band((-0.180, -0.168), (0.0425, 0.0415), 0.0055, (0.0, TAU), 0.0),
    ]);
    let thigh = loft(&[(0.052, 0.044, 0.054, 0.0), (0.012, 0.068, 0.082, 0.003), (-0.04, 0.0820, 0.0950, 0.002), (-0.09, 0.0910, 0.1010, 0.000), (-0.19, 0.0805, 0.0875, -0.004), (-0.235, 0.0815, 0.0880, -0.003), (-0.31, 0.0675, 0.0725, -0.003), (-0.40, 0.0610, 0.0650, 0.0), (-0.465, 0.0450, 0.0490, 0.0)], 24, 2.2);
    let thigh_strap = joined([band((-0.322, -0.296), (0.0685, 0.0735), 0.0060, (0.0, TAU), -0.003), chamfered(0.15).transformed_by(Transform::from_xyz(0.0, -0.309, -0.0800).with_scale(v(0.030, 0.026, 0.010)))]);
    // Joggers: loose down to the cuff, then a sock.
    let shin = loft(&[(0.040, 0.047, 0.051, 0.0), (-0.03, 0.0585, 0.0625, 0.004), (-0.11, 0.0625, 0.0690, 0.012), (-0.20, 0.0560, 0.0615, 0.011), (-0.270, 0.0495, 0.0530, 0.006), (-0.319, 0.0500, 0.0530, 0.003), (-0.338, 0.0420, 0.0445, 0.001), (-0.352, 0.0405, 0.0430, 0.0), (-0.362, 0.0340, 0.0360, 0.0)], 24, 2.15);
    let sock = loft(&[(-0.345, 0.0350, 0.0375, 0.0), (-0.372, 0.0360, 0.0385, 0.0), (-0.420, 0.0355, 0.0400, 0.002), (-0.440, 0.030, 0.034, 0.002)], 18, 2.1);
    // Shoes run from heel to toe.
    let shoe = loft_forward(
        &[(-0.080, 0.024, 0.030, 0.050), (-0.066, 0.0385, 0.044, 0.056), (-0.020, 0.0435, 0.047, 0.059), (0.030, 0.0440, 0.041, 0.054), (0.080, 0.0470, 0.032, 0.044), (0.130, 0.0480, 0.0255, 0.036), (0.175, 0.0430, 0.0195, 0.030), (0.203, 0.0240, 0.0115, 0.026), (0.210, 0.010, 0.006, 0.024)],
        24,
        2.5,
    );
    let midsole = loft_forward(&[(-0.098, 0.028, 0.0100, 0.0200), (-0.084, 0.0470, 0.0165, 0.0195), (-0.030, 0.0480, 0.0160, 0.0185), (0.045, 0.0500, 0.0145, 0.0165), (0.115, 0.0555, 0.0135, 0.0155), (0.180, 0.0505, 0.0115, 0.0185), (0.220, 0.0285, 0.0085, 0.0245), (0.229, 0.0100, 0.0050, 0.0275)], 22, 3.4);
    let mut lugs = vec![loft_forward(&[(-0.086, 0.030, 0.0030, 0.0040), (-0.074, 0.0430, 0.0036, 0.0036), (0.045, 0.0465, 0.0036, 0.0036), (0.115, 0.0520, 0.0036, 0.0036), (0.175, 0.0460, 0.0036, 0.0052), (0.206, 0.0220, 0.0030, 0.0105)], 18, 3.4)];
    lugs.extend((0..7).map(|k| chamfered(0.2).transformed_by(Transform::from_xyz(0.0, 0.0015, 0.066 - k as f32 * 0.036).with_scale(v(0.078 + 0.003 * k as f32, 0.006, 0.016)))));
    let toe = loft_forward(&[(0.136, 0.0490, 0.0235, 0.0330), (0.144, 0.0500, 0.0245, 0.0330), (0.178, 0.0440, 0.0205, 0.0300), (0.206, 0.0260, 0.0130, 0.0265), (0.215, 0.0100, 0.0060, 0.0245)], 20, 2.5);
    let heel = loft_forward(&[(-0.087, 0.0230, 0.0240, 0.0480), (-0.078, 0.0360, 0.0380, 0.0530), (-0.050, 0.0435, 0.0455, 0.0570), (-0.042, 0.0425, 0.0445, 0.0570)], 20, 2.5);
    let ankle = joined([band((0.090, 0.118), (0.0385, 0.0445), 0.0130, (0.0, TAU), 0.010), sweep(&[(v(0.0, 0.082, -0.092), 0.0200, 0.0045), (v(0.0, 0.108, -0.062), 0.0225, 0.0060), (v(0.0, 0.136, -0.044), 0.0200, 0.0050)], Vec3::X, 12, 3.2)]);
    let laces = joined((0..5).map(|k| {
        let (y, z) = [(0.1045, -0.060), (0.0955, -0.074), (0.0865, -0.089), (0.0775, -0.105), (0.0690, -0.121)][k];
        sweep(&[(v(-0.024, y - 0.007, z + 0.006), 0.0032, 0.0022), (v(0.0, y + 0.003, z), 0.0032, 0.0022), (v(0.024, y - 0.007, z + 0.006), 0.0032, 0.0022)], v(0.0, 0.6, -0.8), 8, 2.4)
    }));
    let stripe = sweep(&[(v(0.0425, 0.040, 0.040), 0.0040, 0.0020), (v(0.0452, 0.062, 0.000), 0.0056, 0.0022), (v(0.0462, 0.050, -0.045), 0.0062, 0.0022), (v(0.0490, 0.036, -0.090), 0.0036, 0.0018)], Vec3::Y, 8, 3.0);
    let stripes = joined([stripe.clone(), mirrored(&stripe)]);
    let pack = loft(&[(-0.10, 0.060, 0.012, 0.0), (-0.085, 0.082, 0.024, 0.0), (0.03, 0.090, 0.032, 0.0), (0.14, 0.076, 0.026, 0.0), (0.158, 0.050, 0.012, 0.0)], 20, 3.4);
    let crest = joined([
        sweep(&[(v(0.0, 0.196, -0.093), 0.0060, 0.0050), (v(0.0, 0.246, -0.046), 0.0085, 0.0070), (v(0.0, 0.268, 0.012), 0.0090, 0.0080), (v(0.0, 0.246, 0.076), 0.0080, 0.0070), (v(0.0, 0.186, 0.117), 0.0055, 0.0050)], Vec3::X, 12, 2.6),
        band((0.040, 0.052), (0.0755, 0.0960), 0.0070, (-1.9, 1.9), -0.010),
    ]);
    let brow = band((0.166, 0.178), (0.0880, 0.1100), 0.0090, (PI - 1.42, PI + 1.42), 0.006);
    let elbow = plate(v(0.060, 0.070, 0.064), 0.85, -0.85, 0.85);
    let cap = plate(v(0.082, 0.092, 0.084), 1.05, -0.35, 1.15);
    let braces = joined([
        band((0.044, 0.062), (0.0580, 0.0620), 0.0060, (0.0, TAU), 0.002),
        band((-0.082, -0.064), (0.0625, 0.0675), 0.0060, (0.0, TAU), 0.007),
        rod().transformed_by(Transform::from_xyz(0.0640, -0.008, 0.006).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(v(0.030, 0.012, 0.030))),
        rod().transformed_by(Transform::from_xyz(-0.0640, -0.008, 0.006).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(v(0.030, 0.012, 0.030))),
        chamfered(0.2).transformed_by(Transform::from_xyz(0.0640, 0.026, 0.004).with_scale(v(0.008, 0.060, 0.016))),
        chamfered(0.2).transformed_by(Transform::from_xyz(-0.0640, 0.026, 0.004).with_scale(v(0.008, 0.060, 0.016))),
    ]);
    let hands = [-1.0, 1.0].map(|s| {
        let h = models::hand(s);
        [h.palm, h.digits, h.guards, h.pads]
    });
    let sewn = {
        let near = |p: &[Vec3], by: Vec3| p.iter().map(|q| *q + by).collect::<Vec<_>>();
        let both = |v: Vec<Mesh>| { let m = joined(v); [m.clone(), mirrored(&m)] };
        // Along both sides of the zip, under the yoke, down the flanks, round the collar.
        let zip = [v(0.013, -0.085, -0.1078), v(0.013, 0.0, -0.1198), v(0.013, 0.09, -0.1336), v(0.013, 0.17, -0.1312), v(0.013, 0.225, -0.1118)];
        let yoke = [v(0.0, 0.151, 0.1198), v(0.060, 0.157, 0.1175), v(0.120, 0.165, 0.1068), v(0.160, 0.170, 0.0860), v(0.186, 0.173, 0.0535)];
        let side = [v(0.1405, -0.085, -0.0265), v(0.1585, 0.00, -0.0305), v(0.1812, 0.085, -0.0345), v(0.1960, 0.150, -0.0365)];
        joined(both(stitches(&zip, Vec3::NEG_Z)).into_iter().chain(both(stitches(&yoke, Vec3::Z))).chain(both(stitches(&side, Vec3::X))).chain(both(stitches(&near(&side, v(0.0, 0.0, 0.0125)), Vec3::X))))
    };
    // Down the outer seam of the trousers, and round the pocket.
    let leg_stitch = {
        let seam: Vec<Vec3> = [(-0.02, 0.0800), (-0.09, 0.0918), (-0.19, 0.0812), (-0.235, 0.0822), (-0.31, 0.0682), (-0.40, 0.0617)].iter().map(|(y, x)| v(*x, *y, -0.0065)).collect();
        let edge = [v(0.0996, -0.248, -0.046), v(0.0996, -0.248, 0.058), v(0.1000, -0.160, 0.058)];
        let m = joined(stitches(&seam, Vec3::X).into_iter().chain(stitches(&edge, Vec3::X)));
        joined([m.clone(), mirrored(&m)])
    };
    // Tape that is seen in headlights: round the waist, down the back, on arms and shins.
    let strip = |x: f32| sweep(&[(v(x, -0.082, 0.1080), 0.0105, 0.0016), (v(x, 0.0, 0.1130), 0.0105, 0.0016), (v(x * 1.05, 0.08, 0.1178), 0.0105, 0.0016), (v(x * 1.1, 0.145, 0.1180), 0.0105, 0.0016)], Vec3::X, 10, 5.0);
    let tape = joined([strip(0.122), strip(-0.122)]);
    let waist_tape = band((0.010, 0.031), (0.1385, 0.1018), 0.0040, (0.0, TAU), 0.0015);
    let arm_tape = joined([band((-0.169, -0.156), (0.0558, 0.0588), 0.0040, (0.0, TAU), 0.0018), band((-0.112, -0.099), (0.0608, 0.0632), 0.0040, (0.0, TAU), 0.0)]);
    let shin_tape = joined([band((-0.236, -0.220), (0.0540, 0.0588), 0.0040, (0.0, TAU), 0.0098)]);
    let pouches = joined([-1.0f32, 1.0].into_iter().flat_map(|s| {
        let at = |x: f32, y: f32, z: f32, w: Vec3| chamfered(0.16).transformed_by(Transform::from_xyz(s * x, y, z).with_rotation(Quat::from_rotation_y(s * 0.62)).with_scale(w));
        [at(0.106, 0.036, 0.092, v(0.066, 0.064, 0.030)), at(0.108, 0.058, 0.096, v(0.070, 0.026, 0.034)), at(0.113, 0.048, 0.112, v(0.014, 0.018, 0.006))]
    }));
    let c = crate::textures::cloths();
    let (weave, wear, carbon, carbon_bumps) = (images.add(c.weave), images.add(c.wear), images.add(c.carbon), images.add(c.carbon_bumps));
    let threads = bevy::math::Affine2::from_scale(Vec2::splat(1.0 / crate::textures::CLOTH_TILE));
    let fibres = bevy::math::Affine2::from_scale(Vec2::splat(1.0 / crate::textures::FIBRE_TILE));
    let mut add = |m: Mesh| meshes.add(m);
    let (visor, mask) = (add(plate(Vec3::new(0.0935, 0.094, 0.1165), 1.28, -0.32, 0.44)), add(plate(Vec3::new(0.079, 0.072, 0.103), 0.80, -0.62, 0.10)));
    let (knee, guard) = (add(plate(Vec3::new(0.071, 0.080, 0.077), 0.98, -0.80, 0.85)), add(plate(Vec3::new(0.064, 0.150, 0.0745), 0.50, -0.75, 0.70)));
    commands.insert_resource(RigMeshes {
        pelvis: add(pelvis),
        waist: add(tailored(waist, |_, n| n.x.abs() > 0.80)),
        hem: add(hem),
        chest: add(tailored(chest, |p, n| n.x.abs() > 0.80 && p.y < 0.20)),
        collar: add(collar),
        hood: add(hood),
        neck: add(neck),
        harness: add(harness),
        seams: add(seams),
        panels: add(panels),
        belt: add(belt),
        head: add(head),
        visor,
        mask,
        crest: add(crest),
        brow: add(brow),
        cap: add(cap),
        arm: add(tailored(arm, |_, n| n.z > 0.55)),
        arm_band: add(arm_band),
        elbow: add(elbow),
        fore: add(tailored(fore, |_, n| n.z > 0.45)),
        bracer: add(bracer),
        hands: hands.map(|h| h.map(&mut add)),
        thigh: add(thigh),
        thigh_strap: add(thigh_strap),
        shin: add(shin),
        sock: add(sock),
        knee,
        knee_inner: add(plate(Vec3::new(0.0755, 0.052, 0.0815), 0.52, -0.70, 0.75)),
        braces: add(braces),
        guard,
        shoe: add(shoe),
        midsole: add(midsole),
        outsole: add(joined(lugs)),
        toe: add(toe),
        heel: add(heel),
        ankle: add(ankle),
        laces: add(laces),
        stripes: add(stripes),
        stitches: add(sewn),
        tape: add(tape),
        waist_tape: add(waist_tape),
        arm_tape: add(arm_tape),
        shin_tape: add(shin_tape),
        leg_stitch: add(leg_stitch),
        pouches: add(pouches),
        pack: add(pack),
        cube: add(chamfered(0.07)),
        ball: add(Sphere::new(0.5).mesh().uv(28, 18)),
        rod: add(rod()),
        ring: add(Torus { minor_radius: 0.07, major_radius: 0.5 }.mesh().minor_resolution(8).major_resolution(28).build()),
        pill: add(Capsule3d::new(0.5, 1.0).mesh().longitudes(16).latitudes(8).build()),
        cone: add(Cone { radius: 0.5, height: 1.0 }.mesh().resolution(16).build()),
        wing: {
            let (cloth, frame) = models::canopy();
            [add(cloth), add(frame)]
        },
        blade: {
            let (light, core) = models::blade();
            [add(light), add(core)]
        },
        suit_panels: add(suit_mesh()),
        cloth: mats.add(StandardMaterial { base_color: Color::srgb(0.20, 0.22, 0.27), perceptual_roughness: 0.98, reflectance: 0.35, metallic_roughness_texture: Some(wear.clone()), normal_map_texture: Some(weave.clone()), uv_transform: threads, ..default() }),
        jacket: mats.add(StandardMaterial { base_color: Color::srgb(0.735, 0.74, 0.75), perceptual_roughness: 0.92, reflectance: 0.32, metallic_roughness_texture: Some(wear.clone()), normal_map_texture: Some(weave.clone()), uv_transform: threads, ..default() }),
        pad: mats.add(StandardMaterial {
            base_color: Color::srgb(0.16, 0.17, 0.19),
            base_color_texture: Some(carbon.clone()),
            normal_map_texture: Some(carbon_bumps.clone()),
            uv_transform: fibres,
            perceptual_roughness: 0.34,
            metallic: 0.20,
            ..default()
        }),
        thread: mats.add(StandardMaterial { base_color: Color::srgb(0.90, 0.88, 0.82), perceptual_roughness: 0.65, ..default() }),
        // Glass beads in grey cloth: more of any light comes back than from white.
        safety: mats.add(StandardMaterial { base_color: Color::srgb(0.86, 0.88, 0.90), perceptual_roughness: 0.30, metallic: 0.55, reflectance: 0.9, emissive: LinearRgba::rgb(0.10, 0.105, 0.11), ..default() }),
        steel: mats.add(StandardMaterial { base_color: Color::srgb(0.62, 0.64, 0.67), perceptual_roughness: 0.24, metallic: 0.95, ..default() }),
        weave,
        wear,
        carbon,
        carbon_bumps,
        rubber: mats.add(StandardMaterial { base_color: Color::srgb(0.90, 0.90, 0.88), perceptual_roughness: 0.7, ..default() }),
        ghost: mats.add(StandardMaterial {
            base_color: Color::srgba(0.35, 0.95, 1.0, 0.20),
            emissive: LinearRgba::rgb(0.05, 0.7, 1.0) * 0.5,
            alpha_mode: AlphaMode::Blend,
            ..default()
        }),
    });
}

/// Spawn a rig and return its root. The root sits at the feet.
pub fn spawn(commands: &mut Commands, m: &RigMeshes, mats: &mut Assets<StandardMaterial>, skin: Skin) -> Entity {
    build(commands, m, mats, skin, &m.ghost)
}

/// A ghost in a material of its own, so it can fade by itself.
pub fn echo(commands: &mut Commands, m: &RigMeshes, mats: &mut Assets<StandardMaterial>, glass: &Handle<StandardMaterial>) -> Entity {
    build(commands, m, mats, Skin::Ghost, glass)
}

fn build(commands: &mut Commands, m: &RigMeshes, mats: &mut Assets<StandardMaterial>, skin: Skin, glass: &Handle<StandardMaterial>) -> Entity {
    let tint = match skin {
        Skin::Solid(c) | Skin::Own(c) => Some(c),
        _ => None,
    };
    let ghost = || glass.clone();
    // Trim in the player's colour, the same as light, and the plain materials. The
    // local player's are copies, because theirs can be faded.
    let mut own = |h: &Handle<StandardMaterial>| match skin {
        Skin::Own(_) => mats.get(h).cloned().map_or_else(|| h.clone(), |c| mats.add(c)),
        _ if tint.is_some() => h.clone(),
        _ => ghost(),
    };
    let (cloth, jacket, pad, rubber) = (own(&m.cloth), own(&m.jacket), own(&m.pad), own(&m.rubber));
    let (thread, safety, steel) = (own(&m.thread), own(&m.safety), own(&m.steel));
    // The visor is glass in that colour: it mirrors the sky, and glows a little from within.
    let glass_ = match tint {
        Some(c) => mats.add(StandardMaterial { base_color: Color::LinearRgba(c * 0.22), emissive: c * 0.30, perceptual_roughness: 0.055, metallic: 0.35, reflectance: 1.0, ..default() }),
        None => ghost(),
    };
    let (accent, lit) = match tint {
        Some(c) => (
            mats.add(StandardMaterial { base_color: Color::LinearRgba(c), emissive: c * 0.12, perceptual_roughness: 0.45, ..default() }),
            // Enough glow to pick someone out across a night skyline.
            mats.add(StandardMaterial { base_color: Color::LinearRgba(c), emissive: c * 2.4, perceptual_roughness: 0.25, ..default() }),
        ),
        None => (ghost(), ghost()),
    };
    let root = commands.spawn((Transform::default(), Visibility::default(), Drive::default())).id();
    let mut joint = |parent: Entity, at: Vec3| {
        let e = commands.spawn((Transform::from_translation(at), Visibility::default())).id();
        commands.entity(parent).add_child(e);
        e
    };
    let hips = joint(root, Vec3::Y * 0.95);
    let spine = joint(hips, Vec3::Y * 0.05);
    let chest = joint(spine, Vec3::Y * 0.17);
    let head = joint(chest, Vec3::Y * 0.405);
    let (arm_l, arm_r) = (joint(chest, Vec3::new(-0.212, 0.222, 0.0)), joint(chest, Vec3::new(0.212, 0.222, 0.0)));
    let (fore_l, fore_r) = (joint(arm_l, Vec3::Y * -0.28), joint(arm_r, Vec3::Y * -0.28));
    let (th_l, th_r) = (joint(hips, Vec3::new(-0.092, -0.05, 0.0)), joint(hips, Vec3::new(0.092, -0.05, 0.0)));
    let (sh_l, sh_r) = (joint(th_l, Vec3::Y * -0.43), joint(th_r, Vec3::Y * -0.43));
    let (ft_l, ft_r) = (joint(sh_l, Vec3::Y * -0.43), joint(sh_r, Vec3::Y * -0.43));

    let mut part = |parent: Entity, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, tf: Transform| {
        let mut e = commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf));
        match skin {
            Skin::Ghost => {
                e.insert((NotShadowCaster, NotShadowReceiver));
            }
            Skin::Shadow => {
                e.insert(RenderLayers::layer(1));
            }
            // Its shadow is the separate shadow rig.
            Skin::Own(_) => {
                e.insert((NotShadowCaster, AlwaysForRays));
            }
            Skin::Solid(_) => {}
        }
        let id = e.id();
        commands.entity(parent).add_child(id);
    };
    let here = Transform::IDENTITY;
    let sized = |x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32| Transform::from_xyz(x, y, z).with_scale(Vec3::new(sx, sy, sz));

    // Trunk: trousers and belt, the jacket with its collar up and hood down, a harness.
    part(hips, &m.pelvis, &cloth, here);
    part(hips, &m.belt, &pad, here);
    part(hips, &m.pouches, &pad, here);
    // A carabiner on the belt, ready to clip on.
    part(hips, &m.ring, &steel, Transform::from_xyz(-0.118, 0.028, -0.094).with_rotation(Quat::from_euler(EulerRot::YXZ, 0.7, FRAC_PI_2, 0.0)).with_scale(Vec3::new(0.030, 0.060, 0.052)));
    part(spine, &m.waist_tape, &safety, here);
    part(spine, &m.waist, &jacket, here);
    part(spine, &m.hem, &accent, here);
    part(chest, &m.chest, &jacket, here);
    part(chest, &m.collar, &jacket, here);
    part(chest, &m.hood, &accent, here);
    part(chest, &m.neck, &pad, here);
    part(chest, &m.seams, &pad, here);
    part(chest, &m.panels, &accent, here);
    part(chest, &m.harness, &pad, here);
    part(chest, &m.stitches, &thread, here);
    part(chest, &m.tape, &safety, here);
    // Buckles, and a line of light on either strap.
    part(chest, &m.cube, &rubber, sized(0.0, 0.131, -0.1475, 0.030, 0.024, 0.009));
    for s in [-1.0, 1.0] {
        part(chest, &m.cube, &rubber, sized(s * 0.0895, 0.040, -0.1295, 0.040, 0.018, 0.010));
        part(chest, &m.cube, &lit, Transform::from_xyz(s * 0.0835, 0.165, -0.1385).with_rotation(Quat::from_rotation_x(0.16)).with_scale(Vec3::new(0.006, 0.058, 0.004)));
    }
    // Head: a shell with a ridge along it, a visor right across under its brow, a mask
    // and ear pods.
    part(head, &m.head, &pad, here);
    part(head, &m.crest, &accent, here);
    part(head, &m.brow, &pad, here);
    part(head, &m.visor, &glass_, Transform::from_xyz(0.0, 0.122, 0.002));
    // One line of light along its lower edge.
    part(head, &m.visor, &lit, Transform::from_xyz(0.0, 0.0985, 0.0015).with_scale(Vec3::new(1.004, 0.085, 1.004)));
    part(head, &m.mask, &cloth, Transform::from_xyz(0.0, 0.064, -0.006));
    part(head, &m.cube, &lit, sized(0.0, 0.122, 0.1155, 0.052, 0.007, 0.006));
    for s in [-1.0, 1.0] {
        // Filters either side of the chin.
        part(head, &m.rod, &accent, Transform::from_xyz(s * 0.042, 0.030, -0.090).with_rotation(Quat::from_euler(EulerRot::YXZ, s * -0.5, FRAC_PI_2, 0.0)).with_scale(Vec3::new(0.026, 0.014, 0.026)));
        part(head, &m.rod, &jacket, Transform::from_xyz(s * 0.087, 0.115, 0.014).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.058, 0.022, 0.058)));
        part(head, &m.rod, &accent, Transform::from_xyz(s * 0.099, 0.115, 0.014).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.034, 0.008, 0.034)));
        // A short blade up from the pod.
        part(head, &m.cube, &jacket, Transform::from_xyz(s * 0.0955, 0.160, 0.030).with_rotation(Quat::from_euler(EulerRot::XYZ, 0.42, 0.0, s * 0.10)).with_scale(Vec3::new(0.007, 0.070, 0.020)));
    }

    for (a, f, s) in [(arm_l, fore_l, -1.0f32), (arm_r, fore_r, 1.0)] {
        part(a, &m.arm, &jacket, here);
        part(a, &m.arm_band, &accent, here);
        part(a, &m.arm_tape, &safety, here);
        // Shoulder cap and elbow pad.
        part(a, &m.cap, &pad, Transform::from_xyz(s * 0.004, -0.018, 0.0).with_rotation(Quat::from_rotation_y(-s * FRAC_PI_2)));
        part(a, &m.cube, &lit, Transform::from_xyz(s * 0.0800, -0.012, 0.0).with_rotation(Quat::from_rotation_z(s * 0.10)).with_scale(Vec3::new(0.006, 0.036, 0.010)));
        part(a, &m.ball, &jacket, sized(0.0, -0.283, 0.004, 0.086, 0.086, 0.092));
        part(a, &m.elbow, &pad, Transform::from_xyz(0.0, -0.276, 0.002).with_rotation(Quat::from_rotation_y(PI)));
        part(f, &m.fore, &jacket, here);
        part(f, &m.bracer, &pad, here);
        part(f, &m.cube, &lit, sized(s * 0.0505, -0.138, 0.0, 0.006, 0.040, 0.014));
        part(f, &m.cube, &accent, sized(0.0, -0.142, 0.0480, 0.030, 0.046, 0.010));
    }
    for (t, s, b, side) in [(th_l, sh_l, ft_l, -1.0f32), (th_r, sh_r, ft_r, 1.0)] {
        part(t, &m.thigh, &cloth, here);
        part(t, &m.leg_stitch, &thread, here);
        part(t, &m.thigh_strap, &pad, here);
        // A cargo pocket with its flap and tab.
        part(t, &m.cube, &cloth, Transform::from_xyz(side * 0.0855, -0.185, 0.006).with_rotation(Quat::from_rotation_z(side * 0.05)).with_scale(Vec3::new(0.026, 0.130, 0.108)));
        part(t, &m.cube, &cloth, Transform::from_xyz(side * 0.0925, -0.134, 0.006).with_rotation(Quat::from_rotation_z(side * 0.05)).with_scale(Vec3::new(0.024, 0.040, 0.116)));
        part(t, &m.cube, &accent, sized(side * 0.1050, -0.152, 0.006, 0.006, 0.020, 0.022));
        part(s, &m.shin, &cloth, here);
        part(s, &m.sock, &rubber, here);
        part(s, &m.shin_tape, &safety, here);
        // Knee brace: straps and hinges, the pad and its inlay.
        part(s, &m.braces, &pad, here);
        part(s, &m.knee, &jacket, Transform::from_xyz(0.0, -0.006, 0.0));
        part(s, &m.knee_inner, &accent, Transform::from_xyz(0.0, -0.006, 0.0));
        part(s, &m.guard, &pad, Transform::from_xyz(0.0, -0.195, 0.008));
        part(s, &m.cube, &lit, sized(0.0, -0.195, -0.0685, 0.007, 0.110, 0.006));
        let foot = Transform::from_xyz(0.0, -0.050, 0.0);
        for (mesh, mat) in [(&m.shoe, &accent), (&m.midsole, &rubber), (&m.outsole, &accent), (&m.toe, &pad), (&m.heel, &pad), (&m.ankle, &cloth), (&m.laces, &rubber), (&m.stripes, &lit)] {
            part(b, mesh, mat, foot);
        }
    }
    commands.entity(root).insert(Rig {
        joints: [hips, chest, head, arm_l, arm_r, fore_l, fore_r, th_l, th_r, sh_l, sh_r, spine, ft_l, ft_r],
        pose: Pose { hips: Vec3::Y * 0.95, rot: [Vec3::ZERO; JOINTS] },
        phase: 0.0,
        lean: 0.0,
        last_yaw: 0.0,
    });
    root
}

impl Rig {
    /// Joints that would be in the way of one's own eyes: head and both arms.
    pub fn in_the_way(&self) -> [Entity; 3] {
        [Joint::Head, Joint::ArmL, Joint::ArmR].map(|j| self.joints[j as usize])
    }

    /// Where the neck is in the current pose, as seen from the feet facing -Z.
    pub fn neck(&self) -> Vec3 {
        let turn = |j: Joint| {
            let r = self.pose.rot[j as usize];
            Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z)
        };
        let hips = turn(Joint::Hips);
        let spine = hips * turn(Joint::Spine);
        let chest = spine * turn(Joint::Chest);
        self.pose.hips + hips * (Vec3::Y * 0.05) + spine * (Vec3::Y * 0.17) + chest * (Vec3::Y * 0.405)
    }
}

/// Target pose for a moment of movement. Forward is -Z; positive pitch on a limb
/// swings it backward, so forward swings are negative... except that joints hang
/// down, where rotating about +X brings the tip forward (-Z).
fn target(d: &RigInput, phase: f32, lean: f32) -> Pose {
    use Joint::*;
    let mut p = Pose { hips: Vec3::Y * 0.95, rot: [Vec3::ZERO; JOINTS] };
    let speed = Vec2::new(d.vel.x, d.vel.z).length();
    let (s, c) = phase.sin_cos();
    let mut set = |j: Joint, pitch: f32, yaw: f32, roll: f32| p.rot[j as usize] = Vec3::new(pitch, yaw, roll);
    let mut hips = Vec3::Y * 0.95;
    // Between a few poses, by time.
    let part = |a: f32, b: f32| ((d.vault.map_or(0.0, |v| v.1) - a) / (b - a)).clamp(0.0, 1.0);
    match d.state {
        _ if d.vault.is_some_and(|v| v.0 == VaultMode::Monkey) => {
            // Both hands down on it, knees up between them, and out in front.
            let (through, out) = (part(0.07, 0.20), part(0.24, 0.46));
            hips.y = 1.02 + 0.06 * through;
            set(Hips, -0.62 + 0.95 * through - 0.30 * out, 0.0, 0.0);
            set(Chest, -0.62 + 0.30 * through + 0.18 * out, 0.0, 0.0);
            set(Head, 0.75 - 0.45 * through, 0.0, 0.0);
            // Straight arms, a shoulder's width apart, then swept back past the hips.
            let arm = 1.42 - 1.95 * through + 0.90 * out;
            set(ArmL, arm, 0.0, -0.10 - 0.42 * through);
            set(ArmR, arm, 0.0, 0.10 + 0.42 * through);
            set(ForeL, 0.08 + 0.30 * through, 0.0, 0.0);
            set(ForeR, 0.08 + 0.30 * through, 0.0, 0.0);
            let (thigh, shin) = (1.55 + 0.65 * through - 1.10 * out, -2.10 + 0.55 * through + 0.95 * out);
            set(ThighL, thigh, 0.0, -0.10);
            set(ThighR, thigh - 0.16 * out, 0.0, 0.10);
            set(ShinL, shin, 0.0, 0.0);
            set(ShinR, shin - 0.10, 0.0, 0.0);
        }
        _ if d.vault.is_some() => {
            // One palm on it and the whole body whipped past, low and lying on its side;
            // then square again, already running.
            let (whip, out) = (part(0.0, 0.13), part(0.20, 0.44));
            let side = whip * (1.0 - out);
            hips.y = 0.95 - 0.20 * side;
            set(Hips, -0.18 - 0.12 * side, 0.55 * side, -1.05 * side);
            set(Chest, -0.30, -0.70 * side, 0.42 * side);
            set(Head, 0.35, 0.10 * side, 0.55 * side);
            // The planted arm trails behind as the obstacle goes by.
            set(ArmL, 0.95 - 1.75 * part(0.04, 0.24), 0.0, -0.55 * side - 0.12);
            set(ForeL, 0.10 + 0.75 * out, 0.0, 0.0);
            set(ArmR, 1.55 * side + 0.35 * out, 0.0, 0.35 * side + 0.10);
            set(ForeR, 1.15, 0.0, 0.0);
            set(ThighL, 0.55 * side + 0.85 * out, 0.0, -0.10);
            set(ThighR, 1.35 * side - 0.25 * out, 0.0, 0.25 * side);
            set(ShinL, -0.35 - 0.55 * out, 0.0, 0.0);
            set(ShinR, -0.95 * side - 0.65 * out, 0.0, 0.0);
        }
        MoveState::Idle | MoveState::Dead | MoveState::Stagger => {
            let breathe = (d.since * 1.8).sin() * 0.02;
            let slump = if d.state == MoveState::Idle { 0.0 } else { 0.7 };
            hips.y -= 0.02 + slump * 0.32;
            set(Chest, -0.04 - slump * 0.7 + breathe, 0.0, 0.0);
            set(Head, 0.04 + d.pitch * 0.6 - slump * 0.3, 0.0, 0.0);
            set(ArmL, 0.10 + slump * 0.7, 0.0, -0.13);
            set(ArmR, 0.10 + slump * 0.7, 0.0, 0.13);
            set(ForeL, 0.35, 0.0, 0.0);
            set(ForeR, 0.35, 0.0, 0.0);
            set(ThighL, 0.06 + slump * 1.1, 0.0, -0.05);
            set(ThighR, 0.02 + slump * 0.9, 0.0, 0.05);
            set(ShinL, -0.08 - slump * 1.7, 0.0, 0.0);
            set(ShinR, -0.04 - slump * 1.5, 0.0, 0.0);
        }
        MoveState::Run | MoveState::Crouch | MoveState::WallrunL | MoveState::WallrunR => {
            let k = (speed / 10.0).clamp(0.15, 1.25);
            let stride = 0.95 * k;
            let crouch = if d.state == MoveState::Crouch { 1.0 } else { 0.0 };
            // Faster than legs alone go: right down into it.
            let rush = ((speed - 11.0) / 13.0).clamp(0.0, 1.0);
            hips.y += -0.05 * k + (phase * 2.0).cos().abs() * 0.055 * k - crouch * 0.36;
            let wall = match d.state {
                MoveState::WallrunL => 1.0,
                MoveState::WallrunR => -1.0,
                _ => 0.0,
            };
            set(Hips, -0.10 * k, s * 0.12 * k, wall * -0.42 + lean);
            set(Chest, -0.20 * k - crouch * 0.6 - rush * 0.34, -s * 0.26 * k, wall * 0.10);
            set(Head, 0.22 * k + crouch * 0.4 + rush * 0.34 + d.pitch * 0.4, s * 0.10 * k, wall * 0.18 - lean * 0.6);
            // Arms oppose legs; the arm next to a wall reaches out to it.
            let reach = |side: f32| if wall * side > 0.0 { 1.15 } else { 0.0 };
            set(ArmL, -s * 0.95 * k + 0.1, 0.0, -0.14 - reach(1.0));
            set(ArmR, s * 0.95 * k + 0.1, 0.0, 0.14 + reach(-1.0));
            set(ForeL, 1.35 - reach(1.0) * 0.8, 0.0, 0.0);
            set(ForeR, 1.35 - reach(-1.0) * 0.8, 0.0, 0.0);
            set(ThighL, s * stride + 0.22 * k + crouch * 0.8, 0.0, 0.0);
            set(ThighR, -s * stride + 0.22 * k + crouch * 0.8, 0.0, 0.0);
            // Knees fold while the leg swings through.
            set(ShinL, -(0.25 + 1.25 * (c * 0.5 + 0.5)) * k.min(1.0) - crouch * 0.9, 0.0, 0.0);
            set(ShinR, -(0.25 + 1.25 * (-c * 0.5 + 0.5)) * k.min(1.0) - crouch * 0.9, 0.0, 0.0);
        }
        MoveState::Air => {
            // Tucked on the way up, reaching for the ground on the way down.
            let fall = ((-d.vel.y) / 12.0).clamp(-0.7, 1.0);
            let flail = if d.vel.y < -14.0 { (d.since * 13.0).sin() * 0.35 } else { 0.0 };
            set(Hips, -0.12, 0.0, lean);
            set(Chest, -0.14 - fall * 0.08, 0.0, 0.0);
            set(Head, 0.12 + d.pitch * 0.4, 0.0, 0.0);
            set(ArmL, 0.55 + fall * 0.7 + flail, 0.0, -0.75 - fall * 0.65);
            set(ArmR, -0.35 + fall * 0.9 - flail, 0.0, 0.75 + fall * 0.65);
            set(ForeL, 0.55, 0.0, 0.0);
            set(ForeR, 0.65, 0.0, 0.0);
            set(ThighL, 1.15 - fall * 0.55, 0.0, -0.05);
            set(ThighR, -0.25 + fall * 0.45, 0.0, 0.05);
            set(ShinL, -1.05 + fall * 0.55, 0.0, 0.0);
            set(ShinR, -0.95 + fall * 0.45, 0.0, 0.0);
        }
        MoveState::Coil => {
            // Knees to chest; the root is where the feet would be.
            hips.y = 1.12;
            set(Hips, -0.25, 0.0, lean);
            set(Chest, -0.55, 0.0, 0.0);
            set(Head, 0.35, 0.0, 0.0);
            set(ArmL, 1.15, 0.0, -0.25);
            set(ArmR, 1.15, 0.0, 0.25);
            set(ForeL, 0.75, 0.0, 0.0);
            set(ForeR, 0.75, 0.0, 0.0);
            set(ThighL, 2.05, 0.0, -0.05);
            set(ThighR, 1.95, 0.0, 0.05);
            set(ShinL, -2.05, 0.0, 0.0);
            set(ShinR, -1.95, 0.0, 0.0);
        }
        MoveState::Dropdown => {
            // One hand trailing up the wall, knees ready.
            let k = (d.since * 4.0).min(1.0);
            set(Hips, -0.10, 0.0, 0.16);
            set(Chest, -0.12, 0.30, -0.06);
            set(Head, 0.10 + d.pitch * 0.4, -0.25, 0.0);
            set(ArmL, 2.95 - k * 0.25, 0.0, -0.30);
            set(ArmR, 0.45, 0.0, 0.75);
            set(ForeL, 0.15, 0.0, 0.0);
            set(ForeR, 0.60, 0.0, 0.0);
            set(ThighL, 0.95, 0.0, -0.10);
            set(ThighR, 0.35, 0.0, 0.10);
            set(ShinL, -1.35, 0.0, 0.0);
            set(ShinR, -0.80, 0.0, 0.0);
        }
        MoveState::Boost => {
            // Thrown upward off the wall: arms high, one leg still pushing.
            set(Hips, 0.16, 0.0, lean);
            set(Chest, 0.14, 0.0, 0.0);
            set(Head, 0.35 + d.pitch * 0.3, 0.0, 0.0);
            set(ArmL, 2.75, 0.0, -0.35);
            set(ArmR, 2.60, 0.0, 0.40);
            set(ForeL, 0.30, 0.0, 0.0);
            set(ForeR, 0.35, 0.0, 0.0);
            set(ThighL, 1.35, 0.0, -0.05);
            set(ThighR, -0.35, 0.0, 0.05);
            set(ShinL, -1.60, 0.0, 0.0);
            set(ShinR, -0.15, 0.0, 0.0);
        }
        MoveState::Downshift => {
            // Feet first, body in one line, arms out behind.
            let shiver = (d.since * 31.0).sin() * 0.03;
            set(Hips, 0.22, 0.0, lean);
            set(Chest, -0.18, 0.0, 0.0);
            set(Head, -0.25, 0.0, 0.0);
            set(ArmL, -0.75 + shiver, 0.0, -0.55);
            set(ArmR, -0.75 - shiver, 0.0, 0.55);
            set(ForeL, 0.35, 0.0, 0.0);
            set(ForeR, 0.35, 0.0, 0.0);
            set(ThighL, 0.30, 0.0, -0.03);
            set(ThighR, 0.10, 0.0, 0.03);
            set(ShinL, -0.20, 0.0, 0.0);
            set(ShinR, -0.10, 0.0, 0.0);
        }
        MoveState::Slide => {
            hips.y = 0.32;
            set(Hips, 0.95, 0.0, 0.10);
            set(Chest, -0.35, 0.0, 0.0);
            set(Head, -0.40, 0.0, 0.0);
            set(ArmL, -0.75, 0.0, -0.55);
            set(ArmR, 0.75, 0.0, 0.35);
            set(ForeL, 0.25, 0.0, 0.0);
            set(ForeR, 0.85, 0.0, 0.0);
            set(ThighL, 0.45, 0.0, 0.0);
            set(ThighR, 1.05, 0.0, 0.0);
            set(ShinL, -0.10, 0.0, 0.0);
            set(ShinR, -1.35, 0.0, 0.0);
        }
        MoveState::Roll => {
            // Ball up; the spin itself is applied to the hips afterwards.
            hips.y = 0.48;
            set(Chest, -1.10, 0.0, 0.0);
            set(Head, -0.75, 0.0, 0.0);
            set(ArmL, 1.35, 0.0, 0.2);
            set(ArmR, 1.35, 0.0, -0.2);
            set(ForeL, 1.4, 0.0, 0.0);
            set(ForeR, 1.4, 0.0, 0.0);
            set(ThighL, 2.0, 0.0, 0.0);
            set(ThighR, 2.0, 0.0, 0.0);
            set(ShinL, -2.2, 0.0, 0.0);
            set(ShinR, -2.2, 0.0, 0.0);
        }
        MoveState::Vault => {
            hips.y = 0.72;
            set(Hips, -0.30, 0.0, 0.55);
            set(Chest, -0.35, 0.0, -0.15);
            set(Head, 0.45, 0.0, -0.35);
            set(ArmL, 0.55, 0.0, -0.10);
            set(ArmR, -0.7, 0.0, 0.95);
            set(ForeL, 0.10, 0.0, 0.0);
            set(ForeR, 0.7, 0.0, 0.0);
            set(ThighL, 1.45, 0.0, 0.25);
            set(ThighR, 1.15, 0.0, 0.45);
            set(ShinL, -0.95, 0.0, 0.0);
            set(ShinR, -0.55, 0.0, 0.0);
        }
        MoveState::Mantle => {
            let k = (d.since * 3.2).min(1.0);
            set(Chest, -0.25, 0.0, 0.0);
            set(Head, 0.45, 0.0, 0.0);
            set(ArmL, 2.7 - k * 1.9, 0.0, -0.15);
            set(ArmR, 2.7 - k * 1.9, 0.0, 0.15);
            set(ForeL, 0.35 + k * 0.5, 0.0, 0.0);
            set(ForeR, 0.35 + k * 0.5, 0.0, 0.0);
            set(ThighL, 0.35 + k * 1.2, 0.0, 0.0);
            set(ThighR, 0.05, 0.0, 0.0);
            set(ShinL, -0.7 - k * 0.8, 0.0, 0.0);
            set(ShinR, -0.35, 0.0, 0.0);
        }
        MoveState::WallClimb => {
            set(Hips, 0.08, 0.0, s * 0.06);
            set(Chest, -0.02, s * 0.12, 0.0);
            set(Head, 0.55, 0.0, 0.0);
            set(ArmL, 2.35 + s * 0.55, 0.0, -0.18);
            set(ArmR, 2.35 - s * 0.55, 0.0, 0.18);
            set(ForeL, 0.65 - s * 0.45, 0.0, 0.0);
            set(ForeR, 0.65 + s * 0.45, 0.0, 0.0);
            set(ThighL, 0.75 - s * 0.7, 0.0, 0.0);
            set(ThighR, 0.75 + s * 0.7, 0.0, 0.0);
            set(ShinL, -1.05 + s * 0.4, 0.0, 0.0);
            set(ShinR, -1.05 - s * 0.4, 0.0, 0.0);
        }
        MoveState::MagHang | MoveState::WallSlide => {
            // One arm locked to the wall, body hanging off it.
            let sway = (d.since * 2.6).sin() * 0.05;
            set(Hips, 0.05, 0.0, 0.22);
            set(Chest, -0.05, 0.25, -0.08);
            set(Head, 0.15, -0.35, 0.0);
            set(ArmL, 1.65, 0.0, -0.85);
            set(ArmR, 0.25, 0.0, 0.55);
            set(ForeL, 0.25, 0.0, 0.0);
            set(ForeR, 0.55, 0.0, 0.0);
            set(ThighL, 0.95 + sway, 0.0, -0.10);
            set(ThighR, 0.30 - sway, 0.0, 0.12);
            set(ShinL, -1.25, 0.0, 0.0);
            set(ShinR, -0.65, 0.0, 0.0);
        }
        MoveState::Glide => {
            // Prone under the wing, hands on its bar.
            let sway = (d.since * 1.9).sin() * 0.04;
            hips.y = 1.45;
            set(Hips, -1.05, 0.0, lean * 1.5);
            set(Chest, -0.12, 0.0, 0.0);
            set(Head, 0.95 + d.pitch * 0.4, 0.0, 0.0);
            set(ArmL, 1.25, 0.0, -0.35);
            set(ArmR, 1.25, 0.0, 0.35);
            set(ForeL, 1.65, 0.0, 0.0);
            set(ForeR, 1.65, 0.0, 0.0);
            set(ThighL, -0.08 + sway, 0.0, -0.05);
            set(ThighR, -0.08 - sway, 0.0, 0.05);
            set(ShinL, -0.22, 0.0, 0.0);
            set(ShinR, -0.18, 0.0, 0.0);
        }
        MoveState::Wingsuit => {
            // Flat out, arms and legs spread, trembling a little at speed.
            let shiver = (d.since * 37.0).sin() * 0.012 * (speed / 20.0).min(2.0);
            hips.y = 1.0;
            set(Hips, -1.35 + (d.vel.y / 30.0).clamp(-0.6, 0.5), 0.0, lean * 2.0);
            set(Chest, 0.10, 0.0, 0.0);
            set(Head, 0.95 + d.pitch * 0.3, 0.0, 0.0);
            set(ArmL, 0.10 + shiver, 0.0, -1.35);
            set(ArmR, 0.10 - shiver, 0.0, 1.35);
            set(ForeL, 0.10, 0.0, -0.10);
            set(ForeR, 0.10, 0.0, 0.10);
            set(ThighL, 0.02, 0.0, -0.24);
            set(ThighR, 0.02, 0.0, 0.24);
            set(ShinL, -0.12, 0.0, 0.0);
            set(ShinR, -0.12, 0.0, 0.0);
        }
        MoveState::Skate => {
            // Side on, knees soft, arms out for balance.
            let sway = (d.since * 2.1).sin() * 0.05;
            hips.y = 0.90;
            set(Hips, -0.10, -0.95, lean * 1.2);
            set(Chest, -0.18, 0.35, 0.0);
            set(Head, 0.05 + d.pitch * 0.4, 0.60, 0.0);
            set(ArmL, 0.25 + sway, 0.0, -0.95);
            set(ArmR, 0.10 - sway, 0.0, 1.00);
            set(ForeL, 0.35, 0.0, 0.0);
            set(ForeR, 0.35, 0.0, 0.0);
            set(ThighL, 0.40, 0.0, -0.36);
            set(ThighR, 0.40, 0.0, 0.36);
            set(ShinL, -0.62, 0.0, 0.12);
            set(ShinR, -0.62, 0.0, -0.12);
        }
        MoveState::Skydive | MoveState::Dive => {
            // Belly down, limbs wide; head first when looking down.
            let dive = (-d.pitch / 1.2).clamp(0.0, 1.0);
            let shiver = (d.since * 31.0).sin() * 0.03;
            hips.y = 1.0;
            set(Hips, -1.45 - 0.75 * dive, 0.0, lean);
            set(Chest, 0.28 * (1.0 - dive), 0.0, 0.0);
            set(Head, 0.55 * (1.0 - dive), 0.0, 0.0);
            set(ArmL, 0.9 * (1.0 - dive) + shiver, 0.0, -1.35 + 1.15 * dive);
            set(ArmR, 0.9 * (1.0 - dive) - shiver, 0.0, 1.35 - 1.15 * dive);
            set(ForeL, 0.55 * (1.0 - dive), 0.0, 0.0);
            set(ForeR, 0.55 * (1.0 - dive), 0.0, 0.0);
            set(ThighL, -0.15, 0.0, -0.30 * (1.0 - dive));
            set(ThighR, -0.15, 0.0, 0.30 * (1.0 - dive));
            set(ShinL, -0.70 * (1.0 - dive) - 0.05 + shiver, 0.0, 0.0);
            set(ShinR, -0.70 * (1.0 - dive) - 0.05 - shiver, 0.0, 0.0);
        }
        MoveState::Phase => {
            // Drawn out thin behind the blade.
            set(Hips, -0.55, 0.0, 0.0);
            set(Chest, -0.25, 0.0, 0.0);
            set(Head, 0.55, 0.0, 0.0);
            set(ArmL, -0.8, 0.0, -0.25);
            set(ArmR, 1.75, 0.0, 0.05);
            set(ForeL, 0.2, 0.0, 0.0);
            set(ForeR, 0.1, 0.0, 0.0);
            set(ThighL, 0.75, 0.0, 0.0);
            set(ThighR, -0.55, 0.0, 0.0);
            set(ShinL, -0.8, 0.0, 0.0);
            set(ShinR, -0.35, 0.0, 0.0);
        }
        MoveState::AxeHang => {
            let sway = (d.since * 2.2).sin() * 0.04;
            set(Hips, 0.10, 0.0, sway);
            set(Chest, -0.05, 0.20, 0.0);
            set(Head, 0.25, -0.15, 0.0);
            set(ArmL, 2.85, 0.0, -0.05);
            set(ArmR, 1.25, 0.0, 0.35);
            set(ForeL, 0.15, 0.0, 0.0);
            set(ForeR, 0.75, 0.0, 0.0);
            set(ThighL, 0.85 + sway, 0.0, -0.10);
            set(ThighR, 0.35, 0.0, 0.10);
            set(ShinL, -1.25, 0.0, 0.0);
            set(ShinR, -0.75, 0.0, 0.0);
        }
        MoveState::Zipline | MoveState::Swing | MoveState::Tether => {
            let sway = (d.since * 3.0).sin() * 0.08;
            let drag = (speed / 22.0).min(1.0);
            set(Hips, 0.35 * drag + sway, 0.0, lean);
            set(Chest, 0.05, 0.0, 0.0);
            set(Head, 0.05 + d.pitch * 0.3, 0.0, 0.0);
            // Reach straight up in the world, whatever the body does.
            let up = 2.95 - 0.35 * drag;
            set(ArmL, up, 0.0, -0.08);
            set(ArmR, if d.state == MoveState::Swing { 0.4 } else { up }, 0.0, 0.10);
            set(ForeL, 0.12, 0.0, 0.0);
            set(ForeR, if d.state == MoveState::Swing { 0.9 } else { 0.12 }, 0.0, 0.0);
            set(ThighL, 0.35 + sway, 0.0, 0.0);
            set(ThighR, 0.10 - sway, 0.0, 0.0);
            set(ShinL, -0.75, 0.0, 0.0);
            set(ShinR, -0.45, 0.0, 0.0);
        }
    }
    // Feet: flat on the ground under a leg that carries, toes trailing behind one that
    // swings through, pointed in the air, braced against a wall.
    for (foot, thigh, shin) in [(FootL, ThighL, ShinL), (FootR, ThighR, ShinR)] {
        let (thigh, fold) = (p.rot[thigh as usize].x, p.rot[shin as usize].x);
        let level = -(p.rot[Hips as usize].x + thigh + fold);
        let carries = (1.0 - (-fold - 0.45) / 0.8).clamp(0.0, 1.0);
        let pitch = match d.state {
            MoveState::Idle | MoveState::Dead | MoveState::Stagger => level.clamp(-0.7, 0.7),
            MoveState::Run | MoveState::Crouch | MoveState::WallrunL | MoveState::WallrunR => {
                // On its way back the heel comes up first.
                let push = (-thigh * 0.8).clamp(0.0, 0.45);
                (level - push).clamp(-0.55, 0.5) * carries - 0.38 * (1.0 - carries)
            }
            MoveState::WallClimb | MoveState::Dropdown | MoveState::WallSlide | MoveState::MagHang => 0.30,
            MoveState::Slide => 0.22,
            MoveState::Coil | MoveState::Roll => -0.25,
            _ => -0.45,
        };
        p.rot[foot as usize] = Vec3::new(pitch, 0.0, 0.0);
    }
    // The back bends as a whole, not at one hinge.
    let bend = p.rot[Chest as usize];
    p.rot[Spine as usize] = bend * 0.5;
    p.rot[Chest as usize] = bend * 0.6;
    p.hips = hips;
    p
}

pub fn animate(mut rigs: Query<(&mut Rig, &Drive, &mut Transform)>, mut joints: Query<&mut Transform, Without<Rig>>, time: Res<Time>) {
    let dt = time.delta_secs().min(0.05);
    for (mut rig, drive, mut root) in &mut rigs {
        let d = drive.0;
        let speed = Vec2::new(d.vel.x, d.vel.z).length();
        let cadence = match d.state {
            MoveState::WallClimb => 11.0,
            _ => 3.6 + speed * 0.95,
        };
        rig.phase = (rig.phase + cadence * dt).rem_euclid(TAU * 8.0);
        // Bank into turns.
        let turn = (d.yaw - rig.last_yaw + std::f32::consts::PI).rem_euclid(TAU) - std::f32::consts::PI;
        rig.last_yaw = d.yaw;
        // Under the canopy everything hangs level.
        let bank = if d.state == MoveState::Glide { 0.0 } else { (speed / 8.0).min(1.0) };
        let want = (turn / dt.max(1e-3) * 0.05).clamp(-0.35, 0.35) * bank;
        rig.lean += (want - rig.lean) * (1.0 - (-7.0 * dt).exp());
        let mut goal = target(&d, rig.phase, rig.lean);
        if d.spin != 0.0 {
            // Whipped off a wall: arms and legs drawn in, one arm still thrown out.
            let k = (d.spin.abs() / TAU * std::f32::consts::PI).sin();
            for (j, r) in [(Joint::ArmL, Vec3::new(0.5, 0.0, -1.5)), (Joint::ArmR, Vec3::new(1.2, 0.0, -0.3)), (Joint::ThighL, Vec3::new(1.4, 0.0, 0.0)), (Joint::ShinL, Vec3::new(-1.7, 0.0, 0.0)), (Joint::ThighR, Vec3::new(0.5, 0.0, 0.0)), (Joint::ShinR, Vec3::new(-1.0, 0.0, 0.0))] {
                goal.rot[j as usize] = goal.rot[j as usize].lerp(r, k);
            }
        }
        let quick = d.vault.is_some() || matches!(d.state, MoveState::Vault | MoveState::Roll | MoveState::Mantle | MoveState::Slide | MoveState::Coil | MoveState::Dropdown | MoveState::Boost | MoveState::Downshift);
        let k = 1.0 - (-(if quick { 26.0 } else { 16.0 }) * dt).exp();
        rig.pose.hips = rig.pose.hips.lerp(goal.hips, k);
        for j in 0..JOINTS {
            rig.pose.rot[j] = rig.pose.rot[j].lerp(goal.rot[j], k);
        }
        // Face the way the body travels on walls, otherwise where it looks.
        root.rotation = Quat::from_rotation_y(d.yaw + d.spin);
        for j in 0..JOINTS {
            let Ok(mut t) = joints.get_mut(rig.joints[j]) else { continue };
            let r = rig.pose.rot[j];
            t.rotation = Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z);
            if j == Joint::Hips as usize {
                t.translation = rig.pose.hips;
                if d.state == MoveState::Roll {
                    let spin = (d.since / 0.42).min(1.0) * TAU;
                    t.rotation = Quat::from_rotation_x(-spin);
                }
            }
        }
        let _ = FRAC_PI_2;
    }
}

/// Light on somebody's gloves that runs through the colours.
#[derive(Component)]
pub struct Shimmer {
    pub lit: Handle<StandardMaterial>,
    pub wash: Handle<StandardMaterial>,
    /// 0 stands still.
    pub cycle: u8,
    pub light: f32,
    pub washed: f32,
}

pub fn shimmer(q: Query<&Shimmer>, mut mats: ResMut<Assets<StandardMaterial>>, time: Res<Time>) {
    for s in &q {
        if s.cycle == 0 {
            continue;
        }
        let c = Color::hsl((time.elapsed_secs() * [0.0, 24.0, 70.0, 180.0][s.cycle as usize % 4]).rem_euclid(360.0), 0.95, 0.55).to_linear();
        for (h, k) in [(&s.lit, s.light), (&s.wash, s.washed)] {
            if k > 0.0
                && let Some(mut m) = mats.get_mut(h)
            {
                m.emissive = c * k;
            }
        }
    }
}

/// Ribbon behind the right hand, for gloves that leave one.
#[derive(Component)]
pub struct Trail {
    ribbon: Entity,
    points: std::collections::VecDeque<Vec3>,
    age: f32,
}

/// The strip itself, and whose hand it follows.
#[derive(Component)]
pub struct RibbonOf(Entity);

/// Lay the ribbon along where the hand has been.
#[allow(clippy::type_complexity)]
pub fn trails(
    mut commands: Commands,
    assets: Res<crate::session::RemoteAssets>,
    mut q: Query<(Entity, &Rig, &Dress, &InheritedVisibility, Option<&mut Trail>)>,
    joints: Query<&GlobalTransform>,
    mut strips: Query<(Entity, &RibbonOf, &Mesh3d, &mut Visibility), Without<Rig>>,
    mut meshes: ResMut<Assets<Mesh>>,
    cam: Query<&Transform, With<crate::player::MainCamera>>,
    (settings, player): (Res<crate::settings::Settings>, Res<crate::player::Player>),
    own: Query<(), With<crate::viewmodel::OwnBody>>,
    time: Res<Time>,
) {
    let Ok(cam) = cam.single() else { return };
    // Whoever left takes theirs along.
    for (e, of, ..) in &strips {
        if !q.contains(of.0) {
            commands.entity(e).despawn();
        }
    }
    for (root, rig, dress, seen, trail) in &mut q {
        let l = &dress.loadout;
        let Some(mut t) = trail else {
            if l.glove.trails() {
                let ribbon = commands
                    .spawn((RibbonOf(root), Mesh3d(meshes.add(crate::session::empty_ribbon())), MeshMaterial3d(assets.ribbon_material()), Transform::IDENTITY, Visibility::Hidden, NotShadowCaster, bevy::camera::visibility::NoCpuCulling))
                    .id();
                commands.entity(root).insert(Trail { ribbon, points: default(), age: 0.0 });
            }
            continue;
        };
        if !l.glove.trails() {
            commands.entity(t.ribbon).despawn();
            commands.entity(root).remove::<Trail>();
            continue;
        }
        t.age += time.delta_secs();
        let Ok(hand) = joints.get(rig.joints[Joint::ForeR as usize]) else { continue };
        let at = hand.transform_point(Vec3::new(0.0, -0.29, 0.0));
        // Not in front of one's own eyes, and not across a teleport.
        let shown = seen.get() && (player.seen_from_outside(&settings) || !own.contains(root));
        if !shown || t.points.front().is_some_and(|p| p.distance(at) > 6.0) {
            t.points.clear();
        }
        if shown && t.age > 1.0 / 90.0 {
            t.age = 0.0;
            t.points.push_front(at);
            t.points.truncate(34);
        }
        let Ok((_, _, mesh, mut vis)) = strips.get_mut(t.ribbon) else { continue };
        let long = t.points.len() > 3 && t.points.front().zip(t.points.back()).is_some_and(|(a, b)| a.distance(*b) > 0.35);
        vis.set_if_neq(if long { Visibility::Inherited } else { Visibility::Hidden });
        if long && let Some(mut m) = meshes.get_mut(&mesh.0) {
            let look = models::finish(l);
            let c = if l.cycle > 0 { Color::hsl((time.elapsed_secs() * [0.0, 24.0, 70.0, 180.0][l.cycle as usize % 4]).rem_euclid(360.0), 0.95, 0.55).to_linear() } else { LinearRgba::rgb(look.glow[0], look.glow[1], look.glow[2]) };
            crate::session::fill_ribbon(&mut m, t.points.make_contiguous(), cam.translation, c, 0.035);
        }
    }
}

/// What a rig is wearing; changing it rebuilds the attached gear.
#[derive(Component, Default)]
pub struct Dress {
    pub loadout: Loadout,
    /// Gear that grows goes by it.
    pub level: u32,
}

/// Entities added by the last [`Dress`].
#[derive(Component, Default)]
pub struct Worn {
    parts: Vec<Entity>,
    /// Pieces that are only there some of the time.
    sometimes: Vec<(Entity, When)>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// In flight under a wing or in the suit.
    Flying,
    /// Riding the board, or not.
    Riding,
    Walking,
    /// The sword out, or in its sheath.
    Cutting,
    Sheathed,
}

/// Hangs pieces on joints and remembers them.
struct Fitter<'a, 'w, 's> {
    commands: &'a mut Commands<'w, 's>,
    joints: [Entity; JOINTS],
    parts: Vec<Entity>,
    /// The local player's: rays meet all of it, also what is hidden from their eyes.
    own: bool,
}

impl RigMeshes {
    fn form(&self, f: Form) -> &Handle<Mesh> {
        match f {
            Form::Cube => &self.cube,
            Form::Rod => &self.rod,
            Form::Ring => &self.ring,
            Form::Ball => &self.ball,
            Form::Pill => &self.pill,
            Form::Cone => &self.cone,
        }
    }
}

impl Fitter<'_, '_, '_> {
    fn put(&mut self, j: Joint, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, at: [f32; 3], size: [f32; 3]) {
        self.set(j, mesh, mat, Transform::from_translation(at.into()).with_scale(size.into()));
    }
    fn set(&mut self, j: Joint, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, tf: Transform) {
        let e = self.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf)).id();
        if self.own {
            self.commands.entity(e).insert(AlwaysForRays);
        }
        self.commands.entity(self.joints[j as usize]).add_child(e);
        self.parts.push(e);
    }
    /// Something that only shows in flight.
    fn cloth(&mut self, parent: Entity, mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, tf: Transform) -> Entity {
        let e = self.commands.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), tf, Visibility::Hidden)).id();
        self.commands.entity(parent).add_child(e);
        e
    }
    /// The same for something made of several parts.
    fn group(&mut self, parent: Entity, tf: Transform, bits: &[(&Handle<Mesh>, &Handle<StandardMaterial>, [f32; 3], [f32; 3])]) -> Entity {
        let e = self.commands.spawn((tf, Visibility::Hidden)).id();
        self.commands.entity(parent).add_child(e);
        for (mesh, mat, at, size) in bits {
            let b = self.commands.spawn((Mesh3d((*mesh).clone()), MeshMaterial3d((*mat).clone()), Transform::from_translation((*at).into()).with_scale((*size).into()))).id();
            self.commands.entity(e).add_child(b);
        }
        e
    }
}

/// Attach gloves, arm gear, back gear and leg gear to rigs whose outfit changed.
pub fn attire(
    mut commands: Commands,
    mut q: Query<(Entity, &Rig, &Dress, Option<&mut Worn>, Has<crate::viewmodel::OwnBody>), Changed<Dress>>,
    m: Res<RigMeshes>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let shapes = &*m;
    for (root, rig, dress, worn, own) in &mut q {
        if let Some(w) = worn {
            for e in w.parts.iter().chain(w.sometimes.iter().map(|s| &s.0)) {
                commands.entity(*e).despawn();
            }
        }
        let l = dress.loadout;
        let (look, ls) = (models::finish(&l), skin(l.left_skin));
        let c = |v: [f32; 3]| Color::linear_rgb(v[0], v[1], v[2]);
        let mut mat = |v: [f32; 3], rough: f32, metal: f32, glow: f32| {
            mats.add(StandardMaterial {
                base_color: c(v),
                perceptual_roughness: rough,
                metallic: metal,
                emissive: LinearRgba::rgb(v[0], v[1], v[2]) * glow,
                ..default()
            })
        };
        let (glove, glove_trim, glove_glow) = (mat(look.base, look.rough, look.metal, 0.05), mat(look.trim, 0.4, 0.4, 0.0), mat(look.glow, 0.4, 0.0, look.light * 1.4));
        let (base, trim, glow) = (mat(ls.base, 0.4, 0.5, 0.03), mat(ls.trim, 0.35, 0.7, 0.0), mat(ls.glow, 0.4, 0.0, 5.0));
        let tape = mat([0.70, 0.66, 0.56], 0.9, 0.0, 0.0);
        let (steel, dark) = (mat([0.40, 0.42, 0.46], 0.3, 0.9, 0.0), mat([0.02, 0.022, 0.028], 0.5, 0.3, 0.0));
        let bare = mat([0.30, 0.15, 0.09], 0.6, 0.0, 0.0);
        let (cyan, green) = (mat([0.05, 0.85, 1.0], 0.3, 0.0, 6.0), mat([0.05, 1.0, 0.35], 0.3, 0.0, 5.0));
        let (flame, violet) = (mat([1.0, 0.45, 0.10], 0.3, 0.0, 6.0), mat([0.35, 0.20, 1.0], 0.3, 0.0, 7.0));
        if let Some(mut m) = mats.get_mut(&glove) {
            m.emissive = LinearRgba::rgb(look.glow[0], look.glow[1], look.glow[2]) * look.wash;
            shapes.woven(&mut m, look.metal);
        }
        for h in [&dark, &base] {
            if let Some(mut m) = mats.get_mut(h) {
                shapes.fibre(&mut m);
            }
        }
        // Cloth is seen from both sides.
        let canvas = mats.add(StandardMaterial { base_color: c(ls.base).mix(&Color::WHITE, 0.08), perceptual_roughness: 0.75, double_sided: true, cull_mode: None, ..default() });
        commands.entity(root).insert(Shimmer { lit: glove_glow.clone(), wash: glove.clone(), cycle: if l.glove.takes_cycle() { l.cycle } else { 0 }, light: look.light * 1.4, washed: look.wash });
        let mut worn = Worn::default();
        let mut fit = Fitter { commands: &mut commands, joints: rig.joints, parts: Vec::new(), own };
        for (j, side) in [(Joint::ForeL, -1.0), (Joint::ForeR, 1.0)] {
            // The palm and thumb are taped or gloved; bare fingers show on tape.
            let palm = match l.glove {
                Glove::Bare => &bare,
                Glove::CyberArm => &steel,
                g if g.is_tool() => &tape,
                _ => &glove,
            };
            let digits = if l.glove == Glove::CyberArm && side > 0.0 { &steel } else if l.glove == Glove::Bare || l.glove.is_tool() { &bare } else { &glove };
            let shape = &m.hands[(side > 0.0) as usize];
            let worn_at = models::on_runner(&models::Piece { form: Form::Cube, paint: Paint::Base, tf: Transform::IDENTITY });
            fit.set(j, &shape[0], palm, worn_at);
            fit.set(j, &shape[1], digits, worn_at);
            let gloved = l.glove != Glove::Bare && !l.glove.is_tool();
            if gloved && models::rank(l.glove, dress.level) >= 3 {
                fit.set(j, &shape[2], if models::rank(l.glove, dress.level) >= 10 { &steel } else { &glove_trim }, worn_at);
            }
            if gloved {
                fit.set(j, &shape[3], &dark, worn_at);
            }
            let mut pieces = if l.glove.is_tool() { Vec::new() } else { models::glove(l.glove, dress.level) };
            if side > 0.0 {
                pieces.extend(models::right_tool(l.glove));
            }
            for p in pieces {
                let paint = match p.paint {
                    Paint::Base => &glove,
                    Paint::Trim => &glove_trim,
                    Paint::Glow | Paint::Pip(_) | Paint::Lock | Paint::Coil(_) => &glove_glow,
                    Paint::Dark => &dark,
                    Paint::Steel => &steel,
                };
                fit.set(j, m.form(p.form), paint, models::on_runner(&p));
            }
        }
        for p in models::left_tool(l.left).into_iter().chain(models::left_at_rest(l.left)) {
            let paint = match p.paint {
                Paint::Base => &base,
                Paint::Trim => &trim,
                Paint::Glow | Paint::Pip(_) | Paint::Lock | Paint::Coil(_) => &glow,
                Paint::Dark => &dark,
                Paint::Steel => &steel,
            };
            fit.set(Joint::ForeL, m.form(p.form), paint, models::on_runner(&p));
        }
        match l.back {
            // Nothing technical: a slim runner's pack.
            BackGear::None => fit.set(Joint::Chest, &m.pack, &trim, Transform::from_xyz(0.0, 0.09, 0.128)),
            BackGear::Glider => {
                fit.put(Joint::Chest, &m.cube, &trim, [0.0, 0.120, 0.165], [0.17, 0.40, 0.07]);
                for x in [-0.11, 0.11] {
                    fit.put(Joint::Chest, &m.rod, &base, [x, 0.100, 0.160], [0.045, 0.52, 0.045]);
                }
                worn.sometimes.push((fit.cloth(root, &m.wing[0], &canvas, Transform::from_xyz(0.0, 2.34, -0.15).with_rotation(Quat::from_rotation_x(-0.20))), When::Flying));
                worn.sometimes.push((fit.cloth(root, &m.wing[1], &steel, Transform::from_xyz(0.0, 2.34, -0.15).with_rotation(Quat::from_rotation_x(-0.20))), When::Flying));
                // Its bar, and lines up to it.
                let bar = fit.group(
                    root,
                    Transform::from_translation(BAR),
                    &[
                        (&m.cube, &steel, [0.0, 0.0, 0.0], [0.80, 0.020, 0.020]),
                        (&m.cube, &trim, [-0.30, 0.0, 0.0], [0.13, 0.028, 0.028]),
                        (&m.cube, &trim, [0.30, 0.0, 0.0], [0.13, 0.028, 0.028]),
                        (&m.cube, &dark, [-0.39, 0.425, 0.0], [0.010, 0.85, 0.010]),
                        (&m.cube, &dark, [0.39, 0.425, 0.0], [0.010, 0.85, 0.010]),
                        // What the runner hangs from.
                        (&m.cube, &dark, [0.0, 0.52, 0.59], [0.022, 0.70, 0.010]),
                    ],
                );
                worn.sometimes.push((bar, When::Flying));
            }
            BackGear::Overdrive => {
                fit.put(Joint::Hips, &m.rod, &trim, [0.0, 0.005, 0.006], [0.330, 0.040, 0.256]);
                for x in [-0.12, 0.0, 0.12] {
                    fit.put(Joint::Hips, &m.rod, &glow, [x * 0.75, 0.010, 0.140], [0.036, 0.085, 0.036]);
                }
            }
            BackGear::Wingsuit => {
                // A slim pack, with panels from wrist to hip that only show in flight.
                fit.put(Joint::Chest, &m.cube, &base, [0.0, 0.120, 0.205], [0.20, 0.34, 0.06]);
                fit.put(Joint::Chest, &m.cube, &glow, [0.0, 0.120, 0.238], [0.03, 0.26, 0.008]);
                worn.sometimes.push((fit.cloth(rig.joints[Joint::Chest as usize], &m.suit_panels, &canvas, Transform::from_xyz(0.0, 0.03, 0.02)), When::Flying));
            }
            BackGear::Resetter => {
                fit.put(Joint::Chest, &m.cube, &trim, [0.0, 0.120, 0.205], [0.24, 0.24, 0.05]);
                for (r, mat, z) in [(0.21, &base, 0.235), (0.15, &cyan, 0.244), (0.09, &base, 0.252), (0.05, &cyan, 0.262)] {
                    fit.set(Joint::Chest, &m.rod, mat, Transform::from_xyz(0.0, 0.12, z - 0.02).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(r, 0.02, r)));
                }
            }
            BackGear::Springs => {
                fit.put(Joint::Chest, &m.cube, &base, [0.0, -0.020, 0.20], [0.26, 0.06, 0.10]);
                for y in [0.17, 0.25, 0.33] {
                    fit.put(Joint::Chest, &m.rod, &trim, [0.0, y - 0.12, 0.225], [0.25, 0.035, 0.25]);
                    fit.put(Joint::Chest, &m.rod, &green, [0.0, y - 0.10, 0.225], [0.16, 0.008, 0.16]);
                }
            }
            BackGear::ZipPack | BackGear::Sword | BackGear::Deck | BackGear::Uncapper => {}
        }
        match l.back {
            BackGear::ZipPack => {
                // Three reels on a frame, one for each cable.
                fit.put(Joint::Chest, &m.cube, &dark, [0.0, 0.110, 0.180], [0.22, 0.36, 0.05]);
                for y in [-0.02, 0.11, 0.24] {
                    fit.set(Joint::Chest, &m.rod, &base, Transform::from_xyz(0.0, y, 0.245).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.105, 0.17, 0.105)));
                    for x in [-0.092, 0.092] {
                        fit.set(Joint::Chest, &m.rod, &steel, Transform::from_xyz(x, y, 0.245).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.128, 0.012, 0.128)));
                    }
                }
                fit.put(Joint::Chest, &m.rod, &glow, [0.125, 0.110, 0.200], [0.022, 0.52, 0.022]);
            }
            BackGear::Sword => {
                // Across the back in its sheath, or in the hand.
                let tilt = Transform::from_xyz(0.0, 0.08, 0.165).with_rotation(Quat::from_rotation_z(0.72));
                let hilt = [(&m.rod, &dark, [0.0, 0.40, 0.0], [0.030, 0.17, 0.030]), (&m.cube, &trim, [0.0, 0.305, 0.0], [0.095, 0.018, 0.030])];
                let sheath = [(&m.cube, &dark, [0.0, -0.10, 0.0], [0.055, 0.78, 0.022]), (&m.cube, &violet, [0.0, -0.10, 0.012], [0.010, 0.66, 0.004])];
                fit.set(Joint::Chest, &m.cube, &dark, tilt * Transform::from_xyz(0.0, -0.10, 0.0).with_scale(Vec3::new(0.055, 0.78, 0.022)));
                let resting: Vec<_> = hilt.iter().chain(&sheath[1..]).copied().collect();
                worn.sometimes.push((fit.group(rig.joints[Joint::Chest as usize], tilt, &resting), When::Sheathed));
                let held = Transform::from_xyz(0.0, -0.29, -0.02).with_rotation(Quat::from_rotation_x(-1.9));
                worn.sometimes.push((fit.group(rig.joints[Joint::ForeR as usize], held, &[(&m.rod, &dark, [0.0, -0.02, 0.0], [0.030, 0.17, 0.030]), (&m.cube, &trim, [0.0, 0.075, 0.0], [0.095, 0.018, 0.030]), (&m.blade[0], &violet, [0.0, 0.0, 0.0], [1.0, 1.0, 1.0]), (&m.blade[1], &cyan, [0.0, 0.0, 0.0], [1.6, 1.0, 1.6])]), When::Cutting));
            }
            BackGear::Deck => {
                let board = [
                    (&m.cube, &base, [0.0, 0.0, 0.0], [0.21, 0.018, 0.62]),
                    (&m.cube, &dark, [0.0, 0.010, 0.0], [0.20, 0.006, 0.60]),
                    (&m.cube, &base, [0.0, 0.028, -0.355], [0.20, 0.016, 0.12]),
                    (&m.cube, &base, [0.0, 0.028, 0.355], [0.20, 0.016, 0.12]),
                    (&m.cube, &steel, [0.0, -0.032, -0.22], [0.17, 0.022, 0.030]),
                    (&m.cube, &steel, [0.0, -0.032, 0.22], [0.17, 0.022, 0.030]),
                    (&m.ball, &trim, [-0.088, -0.050, -0.22], [0.030, 0.056, 0.056]),
                    (&m.ball, &trim, [0.088, -0.050, -0.22], [0.030, 0.056, 0.056]),
                    (&m.ball, &trim, [-0.088, -0.050, 0.22], [0.030, 0.056, 0.056]),
                    (&m.ball, &trim, [0.088, -0.050, 0.22], [0.030, 0.056, 0.056]),
                    (&m.cube, &glow, [0.0, -0.011, 0.0], [0.04, 0.004, 0.50]),
                ];
                worn.sometimes.push((fit.group(root, Transform::from_xyz(0.0, 0.082, 0.0), &board), When::Riding));
                let stowed = Transform::from_xyz(0.0, 0.06, 0.190).with_rotation(Quat::from_rotation_x(FRAC_PI_2) * Quat::from_rotation_y(0.0));
                worn.sometimes.push((fit.group(rig.joints[Joint::Chest as usize], stowed, &board), When::Walking));
            }
            BackGear::Uncapper => {
                // A core that looks as if it should not be opened.
                fit.put(Joint::Chest, &m.cube, &dark, [0.0, 0.110, 0.185], [0.20, 0.26, 0.06]);
                fit.put(Joint::Chest, &m.ball, &flame, [0.0, 0.120, 0.225], [0.10, 0.10, 0.05]);
                for a in [0.0, 1.05, 2.09] {
                    fit.set(Joint::Chest, &m.ring, &steel, Transform::from_xyz(0.0, 0.120, 0.226).with_rotation(Quat::from_rotation_z(a) * Quat::from_rotation_x(1.05)).with_scale(Vec3::new(0.15, 0.10, 0.15)));
                }
                for x in [-0.085, 0.085] {
                    fit.put(Joint::Chest, &m.cube, &flame, [x, 0.110, 0.218], [0.010, 0.20, 0.006]);
                }
            }
            _ => {}
        }
        match l.hip {
            HipGear::None => {}
            HipGear::Can => {
                fit.put(Joint::Hips, &m.cube, &dark, [-0.165, -0.045, 0.02], [0.030, 0.090, 0.090]);
                fit.put(Joint::Hips, &m.rod, &green, [-0.200, -0.030, 0.02], [0.062, 0.125, 0.062]);
                fit.put(Joint::Hips, &m.rod, &steel, [-0.200, -0.030, 0.02], [0.054, 0.133, 0.054]);
            }
            HipGear::CyberLeg => {
                // The whole left leg, from the thigh down.
                fit.put(Joint::ThighL, &m.rod, &steel, [0.0, -0.20, 0.0], [0.176, 0.24, 0.190]);
                for y in [-0.09, -0.31] {
                    fit.put(Joint::ThighL, &m.rod, &dark, [0.0, y, 0.0], [0.186, 0.022, 0.198]);
                }
                fit.put(Joint::ThighL, &m.cube, &glow, [-0.090, -0.20, 0.0], [0.008, 0.17, 0.030]);
                fit.put(Joint::ShinL, &m.ball, &dark, [0.0, 0.0, -0.01], [0.135, 0.135, 0.145]);
                fit.put(Joint::ShinL, &m.rod, &steel, [0.0, -0.16, 0.010], [0.125, 0.22, 0.140]);
                fit.put(Joint::ShinL, &m.rod, &dark, [0.0, -0.33, 0.055], [0.034, 0.17, 0.034]);
                fit.put(Joint::ShinL, &m.rod, &steel, [0.0, -0.37, 0.0], [0.095, 0.10, 0.100]);
                fit.put(Joint::FootL, &m.cube, &flame, [0.0, -0.025, 0.050], [0.060, 0.020, 0.040]);
                fit.put(Joint::ShinL, &m.cube, &glow, [0.0, -0.16, -0.064], [0.020, 0.17, 0.006]);
            }
        }
        match l.leg {
            LegGear::None => {}
            LegGear::Scope => {
                // On the right hip, lens forward.
                fit.put(Joint::ThighR, &m.cube, &dark, [0.095, -0.06, 0.0], [0.030, 0.11, 0.11]);
                for (z, d) in [(0.045, 0.052), (-0.030, 0.062), (-0.095, 0.074)] {
                    fit.set(Joint::ThighR, &m.rod, &trim, Transform::from_xyz(0.130, -0.06, z).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(d, 0.07, d)));
                }
                fit.set(Joint::ThighR, &m.rod, &cyan, Transform::from_xyz(0.130, -0.06, -0.133).with_rotation(Quat::from_rotation_x(FRAC_PI_2)).with_scale(Vec3::new(0.060, 0.006, 0.060)));
            }
            LegGear::Radio => {
                fit.put(Joint::ThighR, &m.cube, &base, [0.105, -0.07, 0.0], [0.045, 0.125, 0.085]);
                fit.set(Joint::ThighR, &m.rod, &dark, Transform::from_xyz(0.130, -0.09, 0.0).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.060, 0.008, 0.060)));
                fit.put(Joint::ThighR, &m.cube, &glow, [0.129, -0.030, 0.0], [0.006, 0.020, 0.060]);
                fit.put(Joint::ThighR, &m.rod, &steel, [0.110, 0.05, 0.030], [0.006, 0.16, 0.006]);
            }
            LegGear::Impact => {
                for j in [Joint::ShinL, Joint::ShinR] {
                    fit.put(j, &m.rod, &trim, [0.0, -0.345, 0.0], [0.104, 0.110, 0.108]);
                    fit.put(j, &m.rod, &base, [0.0, -0.295, 0.0], [0.116, 0.022, 0.120]);
                    fit.put(j, &m.rod, &base, [0.0, -0.395, 0.0], [0.112, 0.022, 0.118]);
                }
                for j in [Joint::FootL, Joint::FootR] {
                    fit.put(j, &m.cube, &glow, [0.0, -0.032, -0.05], [0.100, 0.014, 0.255]);
                }
            }
            LegGear::Thrusters => {
                for j in [Joint::ShinL, Joint::ShinR] {
                    fit.put(j, &m.rod, &base, [0.0, -0.20, 0.085], [0.075, 0.20, 0.075]);
                    fit.put(j, &m.rod, &trim, [0.0, -0.31, 0.085], [0.095, 0.045, 0.095]);
                    fit.put(j, &m.rod, &flame, [0.0, -0.338, 0.085], [0.065, 0.014, 0.065]);
                    fit.put(j, &m.rod, &trim, [0.0, -0.16, 0.0], [0.145, 0.03, 0.145]);
                }
            }
            LegGear::Phase => {
                for (j, x) in [(Joint::ShinL, -1.0), (Joint::ShinR, 1.0)] {
                    fit.put(j, &m.rod, &base, [0.0, -0.36, 0.0], [0.106, 0.085, 0.110]);
                    fit.put(j, &m.cube, &violet, [x * 0.060, -0.27, 0.02], [0.010, 0.24, 0.045]);
                }
                for j in [Joint::FootL, Joint::FootR] {
                    fit.put(j, &m.cube, &violet, [0.0, -0.033, -0.05], [0.100, 0.012, 0.250]);
                }
            }
        }
        worn.parts = fit.parts;
        commands.entity(root).insert(worn);
    }
}

/// Wings open in flight, the board is under the feet or on the back, the sword in the
/// hand or in its sheath.
pub fn sometimes(q: Query<(&Drive, &Worn)>, mut vis: Query<(&mut Visibility, &mut Transform)>) {
    for (d, w) in &q {
        let flying = matches!(d.0.state, MoveState::Glide | MoveState::Wingsuit);
        let riding = d.0.state == MoveState::Skate || d.0.riding;
        let cutting = d.0.state == MoveState::Phase;
        for (e, when) in &w.sometimes {
            let on = match when {
                When::Flying => flying,
                When::Riding => riding,
                When::Walking => !riding,
                When::Cutting => cutting,
                When::Sheathed => !cutting,
            };
            if let Ok((mut v, mut t)) = vis.get_mut(*e) {
                v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
                if on && *when == When::Flying {
                    t.scale = models::unfold(d.0.since);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a palm is in this pose, seen from the feet.
    fn palm(p: &Pose, left: bool) -> Vec3 {
        let turn = |j: Joint| {
            let r = p.rot[j as usize];
            Quat::from_euler(EulerRot::YXZ, r.y, r.x, r.z)
        };
        let (arm, fore, side) = if left { (Joint::ArmL, Joint::ForeL, -1.0) } else { (Joint::ArmR, Joint::ForeR, 1.0) };
        let (mut at, mut q) = (p.hips, turn(Joint::Hips));
        for (step, j) in [(Vec3::Y * 0.05, Joint::Spine), (Vec3::Y * 0.17, Joint::Chest), (Vec3::new(side * 0.212, 0.222, 0.0), arm), (Vec3::Y * -0.28, fore)] {
            at += q * step;
            q *= turn(j);
        }
        at + q * (Vec3::Y * -0.325)
    }

    #[test]
    fn the_glider_is_held_by_its_bar() {
        let p = target(&RigInput { state: MoveState::Glide, ..Drive::default().0 }, 0.0, 0.0);
        for left in [true, false] {
            let off = palm(&p, left) - BAR;
            assert!(off.yz().length() < 0.03 && (0.2..0.37).contains(&off.x.abs()), "{off}");
        }
    }
}
