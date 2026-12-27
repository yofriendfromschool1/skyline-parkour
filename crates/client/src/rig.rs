//! Articulated runner figure, posed procedurally from movement state. Used for
//! other players, ghosts and the local player's own shadow.

use crate::sculpt::{loft, loft_forward, plate};
use bevy::camera::visibility::RenderLayers;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use crate::models::{self, Form, Paint};
use shared::loadout::{BackGear, Glove, HipGear, LeftGear, LegGear, Loadout, skin};
use shared::movement::MoveState;
use std::f32::consts::{FRAC_PI_2, TAU};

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
}

const JOINTS: usize = 12;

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
}

/// Latest input for a rig; systems elsewhere fill this in.
#[derive(Component)]
pub struct Drive(pub RigInput);

impl Default for Drive {
    fn default() -> Self {
        Self(RigInput { state: MoveState::Idle, vel: Vec3::ZERO, yaw: 0.0, pitch: 0.0, since: 0.0, spin: 0.0, riding: false })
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
    hood: Handle<Mesh>,
    neck: Handle<Mesh>,
    head: Handle<Mesh>,
    visor: Handle<Mesh>,
    mask: Handle<Mesh>,
    arm: Handle<Mesh>,
    fore: Handle<Mesh>,
    bracer: Handle<Mesh>,
    hand: Handle<Mesh>,
    finger: Handle<Mesh>,
    thigh: Handle<Mesh>,
    shin: Handle<Mesh>,
    knee: Handle<Mesh>,
    guard: Handle<Mesh>,
    shoe: Handle<Mesh>,
    sole: Handle<Mesh>,
    pack: Handle<Mesh>,
    cube: Handle<Mesh>,
    ball: Handle<Mesh>,
    rod: Handle<Mesh>,
    ring: Handle<Mesh>,
    pill: Handle<Mesh>,
    cone: Handle<Mesh>,
    wing: Handle<Mesh>,
    /// Wingsuit cloth, wrist to hip on both sides and between the legs.
    suit_panels: Handle<Mesh>,
    cloth: Handle<StandardMaterial>,
    jacket: Handle<StandardMaterial>,
    pad: Handle<StandardMaterial>,
    rubber: Handle<StandardMaterial>,
    ghost: Handle<StandardMaterial>,
}

/// Double-sided cloth in the plane of the chest, as if the arms were held out.
fn suit_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let mut pos: Vec<Vec3> = Vec::new();
    for s in [-1.0f32, 1.0] {
        let (shoulder, wrist, hip, ankle) = (Vec3::new(s * 0.16, 0.26, 0.0), Vec3::new(s * 0.72, 0.12, 0.02), Vec3::new(s * 0.12, -0.30, 0.0), Vec3::new(s * 0.30, -1.02, 0.03));
        let knee = Vec3::new(0.0, -0.80, 0.01);
        for t in [[shoulder, wrist, hip], [Vec3::new(0.0, -0.30, 0.0), hip, knee], [hip, ankle, knee]] {
            pos.extend(t);
            pos.extend([t[0], t[2], t[1]]);
        }
    }
    let nor: Vec<[f32; 3]> = pos.chunks(3).flat_map(|t| [(t[1] - t[0]).cross(t[2] - t[0]).normalize().to_array(); 3]).collect();
    let n = pos.len() as u32;
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]; n as usize])
        .with_inserted_indices(Indices::U32((0..n).collect()))
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    // Half widths and depths in metres, every joint at the origin of its part.
    let pelvis = loft(&[(-0.155, 0.045, 0.060, 0.0), (-0.11, 0.120, 0.098, 0.006), (-0.03, 0.148, 0.110, 0.008), (0.05, 0.140, 0.102, 0.002), (0.11, 0.128, 0.094, 0.0)], 26, 2.3);
    let waist = loft(&[(-0.115, 0.150, 0.112, 0.004), (-0.105, 0.160, 0.121, 0.006), (-0.06, 0.156, 0.116, 0.005), (0.02, 0.137, 0.099, 0.002), (0.12, 0.136, 0.098, 0.0), (0.21, 0.147, 0.105, 0.0)], 26, 2.3);
    let hem = loft(&[(-0.120, 0.150, 0.112, 0.006), (-0.118, 0.163, 0.124, 0.006), (-0.098, 0.163, 0.124, 0.006), (-0.095, 0.150, 0.112, 0.006)], 26, 2.3);
    let chest = loft(
        &[(-0.09, 0.143, 0.104, 0.0), (0.0, 0.156, 0.112, -0.002), (0.10, 0.176, 0.120, -0.006), (0.19, 0.188, 0.118, -0.002), (0.255, 0.176, 0.102, 0.006), (0.30, 0.120, 0.082, 0.012), (0.33, 0.076, 0.070, 0.014)],
        30,
        2.5,
    );
    let hood = loft(&[(0.190, 0.040, 0.014, 0.112), (0.225, 0.082, 0.026, 0.108), (0.275, 0.106, 0.042, 0.090), (0.317, 0.102, 0.056, 0.060), (0.345, 0.084, 0.058, 0.038), (0.352, 0.070, 0.050, 0.034)], 22, 2.2);
    let neck = loft(&[(0.29, 0.060, 0.060, 0.010), (0.36, 0.050, 0.052, 0.004), (0.44, 0.050, 0.054, 0.0)], 16, 2.0);
    let head = loft(
        &[(-0.015, 0.040, 0.052, -0.012), (0.025, 0.062, 0.082, -0.010), (0.075, 0.077, 0.098, -0.002), (0.130, 0.084, 0.106, 0.004), (0.185, 0.078, 0.100, 0.008), (0.230, 0.054, 0.070, 0.010), (0.252, 0.018, 0.026, 0.010)],
        28,
        2.15,
    );
    let arm = loft(&[(0.045, 0.030, 0.034, 0.0), (0.010, 0.058, 0.060, 0.0), (-0.06, 0.061, 0.063, 0.0), (-0.16, 0.050, 0.053, 0.002), (-0.26, 0.042, 0.045, 0.0), (-0.305, 0.034, 0.036, 0.0)], 18, 2.1);
    let fore = loft(&[(0.025, 0.036, 0.038, 0.0), (-0.04, 0.045, 0.047, 0.0), (-0.12, 0.041, 0.042, 0.0), (-0.215, 0.029, 0.027, 0.0), (-0.245, 0.026, 0.024, 0.0)], 18, 2.1);
    let bracer = loft(&[(-0.045, 0.047, 0.049, 0.0), (-0.055, 0.052, 0.054, 0.0), (-0.13, 0.047, 0.048, 0.0), (-0.195, 0.038, 0.036, 0.0), (-0.203, 0.032, 0.030, 0.0)], 20, 2.05);
    let hand = loft(&[(-0.225, 0.024, 0.021, 0.0), (-0.250, 0.036, 0.022, 0.0), (-0.285, 0.041, 0.021, -0.002), (-0.315, 0.038, 0.018, -0.006), (-0.330, 0.030, 0.012, -0.008)], 16, 2.6);
    let finger = loft(&[(0.0, 0.0095, 0.010, 0.0), (-0.025, 0.0098, 0.0105, -0.002), (-0.052, 0.0085, 0.009, -0.010), (-0.070, 0.006, 0.006, -0.019)], 10, 2.2);
    let thigh = loft(&[(0.050, 0.050, 0.060, 0.0), (0.010, 0.083, 0.090, 0.002), (-0.09, 0.086, 0.094, -0.002), (-0.23, 0.071, 0.077, -0.004), (-0.36, 0.057, 0.061, -0.002), (-0.43, 0.053, 0.056, 0.0), (-0.465, 0.040, 0.044, 0.0)], 20, 2.15);
    let shin = loft(&[(0.035, 0.044, 0.048, 0.0), (-0.03, 0.053, 0.057, 0.004), (-0.11, 0.056, 0.063, 0.013), (-0.20, 0.047, 0.052, 0.012), (-0.31, 0.035, 0.037, 0.004), (-0.40, 0.033, 0.036, 0.0), (-0.435, 0.036, 0.040, -0.004)], 20, 2.1);
    // Heel to toe.
    let shoe = loft_forward(
        &[(-0.072, 0.020, 0.022, 0.050), (-0.064, 0.037, 0.040, 0.052), (-0.020, 0.043, 0.050, 0.060), (0.040, 0.044, 0.044, 0.054), (0.105, 0.048, 0.034, 0.042), (0.165, 0.046, 0.025, 0.033), (0.200, 0.030, 0.015, 0.026), (0.208, 0.012, 0.007, 0.022)],
        20,
        2.5,
    );
    let sole = loft_forward(&[(-0.082, 0.026, 0.008, 0.013), (-0.070, 0.042, 0.013, 0.013), (0.0, 0.046, 0.013, 0.013), (0.10, 0.052, 0.013, 0.013), (0.175, 0.049, 0.011, 0.015), (0.214, 0.030, 0.008, 0.020), (0.222, 0.010, 0.005, 0.023)], 18, 3.2);
    let pack = loft(&[(-0.10, 0.060, 0.012, 0.0), (-0.085, 0.082, 0.024, 0.0), (0.03, 0.090, 0.032, 0.0), (0.14, 0.076, 0.026, 0.0), (0.158, 0.050, 0.012, 0.0)], 18, 3.4);
    let mut add = |m: Mesh| meshes.add(m);
    let (visor, mask) = (add(plate(Vec3::new(0.0905, 0.092, 0.1125), 1.25, -0.34, 0.42)), add(plate(Vec3::new(0.076, 0.070, 0.100), 0.80, -0.62, 0.10)));
    let (knee, guard) = (add(plate(Vec3::new(0.066, 0.086, 0.070), 1.10, -0.85, 0.90)), add(plate(Vec3::new(0.060, 0.170, 0.064), 0.52, -0.80, 0.75)));
    commands.insert_resource(RigMeshes {
        pelvis: add(pelvis),
        waist: add(waist),
        hem: add(hem),
        chest: add(chest),
        hood: add(hood),
        neck: add(neck),
        head: add(head),
        visor,
        mask,
        arm: add(arm),
        fore: add(fore),
        bracer: add(bracer),
        hand: add(hand),
        finger: add(finger),
        thigh: add(thigh),
        shin: add(shin),
        knee,
        guard,
        shoe: add(shoe),
        sole: add(sole),
        pack: add(pack),
        cube: add(Cuboid::new(1.0, 1.0, 1.0).into()),
        ball: add(Sphere::new(0.5).mesh().uv(20, 14)),
        rod: add(Cylinder::new(0.5, 1.0).mesh().resolution(20).build()),
        ring: add(Torus { minor_radius: 0.07, major_radius: 0.5 }.mesh().minor_resolution(8).major_resolution(28).build()),
        pill: add(Capsule3d::new(0.5, 1.0).mesh().longitudes(16).latitudes(8).build()),
        cone: add(Cone { radius: 0.5, height: 1.0 }.mesh().resolution(16).build()),
        wing: add(crate::viewmodel::wing_mesh()),
        suit_panels: add(suit_mesh()),
        cloth: mats.add(StandardMaterial { base_color: Color::srgb(0.20, 0.22, 0.27), perceptual_roughness: 0.88, reflectance: 0.35, ..default() }),
        jacket: mats.add(StandardMaterial { base_color: Color::srgb(0.84, 0.85, 0.87), perceptual_roughness: 0.62, reflectance: 0.4, ..default() }),
        pad: mats.add(StandardMaterial { base_color: Color::srgb(0.075, 0.08, 0.095), perceptual_roughness: 0.38, metallic: 0.15, ..default() }),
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
    let (arm_l, arm_r) = (joint(chest, Vec3::new(-0.200, 0.225, 0.0)), joint(chest, Vec3::new(0.200, 0.225, 0.0)));
    let (fore_l, fore_r) = (joint(arm_l, Vec3::Y * -0.28), joint(arm_r, Vec3::Y * -0.28));
    let (th_l, th_r) = (joint(hips, Vec3::new(-0.088, -0.05, 0.0)), joint(hips, Vec3::new(0.088, -0.05, 0.0)));
    let (sh_l, sh_r) = (joint(th_l, Vec3::Y * -0.43), joint(th_r, Vec3::Y * -0.43));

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
                e.insert(NotShadowCaster);
            }
            Skin::Solid(_) => {}
        }
        let id = e.id();
        commands.entity(parent).add_child(id);
    };
    let here = Transform::IDENTITY;
    let sized = |x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32| Transform::from_xyz(x, y, z).with_scale(Vec3::new(sx, sy, sz));

    // Trunk: trousers, a dark underlayer, the jacket with its hood down.
    part(hips, &m.pelvis, &cloth, here);
    part(spine, &m.waist, &jacket, here);
    part(chest, &m.chest, &jacket, here);
    part(chest, &m.hood, &accent, here);
    part(chest, &m.neck, &pad, here);
    // Hem, zip, a yoke line over the shoulder blades.
    part(spine, &m.hem, &accent, here);
    part(chest, &m.cube, &pad, sized(0.0, 0.105, -0.1215, 0.008, 0.300, 0.012));
    for s in [-1.0, 1.0] {
        part(chest, &m.cube, &lit, Transform::from_xyz(s * 0.105, 0.155, -0.1105).with_rotation(Quat::from_euler(EulerRot::YXZ, s * -0.32, 0.0, s * 0.30)).with_scale(Vec3::new(0.007, 0.120, 0.006)));
        part(chest, &m.cube, &accent, Transform::from_xyz(s * 0.150, 0.03, 0.0).with_rotation(Quat::from_rotation_z(s * -0.13)).with_scale(Vec3::new(0.020, 0.170, 0.090)));
    }
    // Head: a smooth shell, a visor right across it, a mask and ear pods.
    part(head, &m.head, &pad, here);
    part(head, &m.visor, &lit, Transform::from_xyz(0.0, 0.122, 0.002));
    part(head, &m.mask, &cloth, Transform::from_xyz(0.0, 0.064, -0.006));
    for s in [-1.0, 1.0] {
        // Filters either side of the chin.
        part(head, &m.rod, &accent, Transform::from_xyz(s * 0.040, 0.030, -0.086).with_rotation(Quat::from_euler(EulerRot::YXZ, s * -0.5, FRAC_PI_2, 0.0)).with_scale(Vec3::new(0.026, 0.014, 0.026)));
    }
    for s in [-1.0, 1.0] {
        part(head, &m.rod, &jacket, Transform::from_xyz(s * 0.083, 0.115, 0.012).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.056, 0.020, 0.056)));
        part(head, &m.rod, &accent, Transform::from_xyz(s * 0.094, 0.115, 0.012).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.034, 0.008, 0.034)));
    }
    part(head, &m.cube, &accent, sized(0.0, 0.215, 0.062, 0.016, 0.060, 0.070));

    for (a, f, s) in [(arm_l, fore_l, -1.0), (arm_r, fore_r, 1.0)] {
        part(a, &m.arm, &jacket, here);
        part(a, &m.cube, &accent, sized(s * 0.057, -0.075, 0.0, 0.012, 0.150, 0.030));
        part(a, &m.ball, &jacket, sized(0.0, -0.283, 0.004, 0.082, 0.082, 0.088));
        part(f, &m.fore, &cloth, here);
        part(f, &m.bracer, &pad, here);
        part(f, &m.cube, &lit, sized(s * 0.048, -0.120, 0.0, 0.006, 0.095, 0.014));
        for (y, d) in [(-0.068, 0.106), (-0.182, 0.080)] {
            part(f, &m.rod, &accent, sized(0.0, y, 0.0, d, 0.012, d));
        }
    }
    for (t, s, side) in [(th_l, sh_l, -1.0), (th_r, sh_r, 1.0)] {
        part(t, &m.thigh, &cloth, here);
        // A cargo pocket, and piping down the outside.
        part(t, &m.pack, &cloth, Transform::from_xyz(side * 0.078, -0.215, 0.010).with_rotation(Quat::from_rotation_y(FRAC_PI_2)).with_scale(Vec3::new(0.52, 0.48, 0.55)));
        part(s, &m.shin, &cloth, here);
        part(s, &m.knee, &pad, Transform::from_xyz(0.0, -0.004, 0.0));
        part(s, &m.cube, &accent, sized(0.0, -0.004, -0.0695, 0.044, 0.012, 0.008));
        part(s, &m.guard, &jacket, Transform::from_xyz(0.0, -0.205, 0.004));
        part(s, &m.cube, &lit, sized(0.0, -0.205, -0.0600, 0.008, 0.150, 0.006));
        part(s, &m.ring, &pad, sized(0.0, -0.372, 0.0, 0.080, 0.75, 0.084));
        part(s, &m.shoe, &accent, Transform::from_xyz(0.0, -0.476, 0.0));
        part(s, &m.sole, &rubber, Transform::from_xyz(0.0, -0.480, 0.0));
        for (z, y) in [(-0.060, -0.396), (-0.085, -0.404), (-0.110, -0.413)] {
            part(s, &m.cube, &rubber, Transform::from_xyz(0.0, y - 0.004, z).with_rotation(Quat::from_rotation_x(-0.36)).with_scale(Vec3::new(0.050, 0.006, 0.010)));
        }
    }
    commands.entity(root).insert(Rig {
        joints: [hips, chest, head, arm_l, arm_r, fore_l, fore_r, th_l, th_r, sh_l, sh_r, spine],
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
    match d.state {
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
            // Prone under the wing.
            let sway = (d.since * 1.9).sin() * 0.04;
            hips.y = 1.45;
            set(Hips, -1.05, 0.0, lean * 1.5);
            set(Chest, -0.12, 0.0, 0.0);
            set(Head, 0.95 + d.pitch * 0.4, 0.0, 0.0);
            set(ArmL, 2.55, 0.0, -0.45);
            set(ArmR, 2.55, 0.0, 0.45);
            set(ForeL, 0.35, 0.0, 0.0);
            set(ForeR, 0.35, 0.0, 0.0);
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
        MoveState::Skydive => {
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
        let quick = matches!(d.state, MoveState::Vault | MoveState::Roll | MoveState::Mantle | MoveState::Slide | MoveState::Coil | MoveState::Dropdown | MoveState::Boost | MoveState::Downshift);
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
    mut q: Query<(Entity, &Rig, &Dress, Option<&mut Worn>), Changed<Dress>>,
    m: Res<RigMeshes>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    for (root, rig, dress, worn) in &mut q {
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
        }
        // Cloth is seen from both sides.
        let canvas = mats.add(StandardMaterial { base_color: c(ls.base).mix(&Color::WHITE, 0.08), perceptual_roughness: 0.75, double_sided: true, cull_mode: None, ..default() });
        commands.entity(root).insert(Shimmer { lit: glove_glow.clone(), wash: glove.clone(), cycle: if l.glove.takes_cycle() { l.cycle } else { 0 }, light: look.light * 1.4, washed: look.wash });
        let mut worn = Worn::default();
        let mut fit = Fitter { commands: &mut commands, joints: rig.joints, parts: Vec::new() };
        for (j, side) in [(Joint::ForeL, -1.0), (Joint::ForeR, 1.0)] {
            // The palm and thumb are taped or gloved; bare fingers show on tape.
            let palm = match l.glove {
                Glove::Bare => &bare,
                Glove::CyberArm => &steel,
                g if g.is_tool() => &tape,
                _ => &glove,
            };
            let digits = if l.glove == Glove::CyberArm && side > 0.0 { &steel } else if l.glove == Glove::Bare || l.glove.is_tool() { &bare } else { &glove };
            fit.set(j, &m.hand, palm, Transform::IDENTITY);
            for f in 0..4 {
                let k = f as f32 - 1.5;
                fit.set(j, &m.finger, digits, Transform::from_xyz(k * 0.0195, -0.317 + k.abs() * 0.004, -0.007).with_rotation(Quat::from_euler(EulerRot::XYZ, -0.35, 0.0, k * 0.05)));
            }
            fit.set(j, &m.finger, digits, Transform::from_xyz(-side * 0.034, -0.262, -0.006).with_rotation(Quat::from_euler(EulerRot::XYZ, -0.45, 0.0, -side * 0.55)).with_scale(Vec3::new(1.2, 0.95, 1.2)));
            let mut pieces = if l.glove.is_tool() { Vec::new() } else { models::glove(l.glove, dress.level) };
            if side > 0.0 {
                pieces.extend(models::right_tool(l.glove));
            }
            for p in pieces {
                let paint = match p.paint {
                    Paint::Base => &glove,
                    Paint::Trim => &glove_trim,
                    Paint::Glow => &glove_glow,
                    Paint::Dark => &dark,
                    Paint::Steel => &steel,
                };
                fit.set(j, m.form(p.form), paint, models::on_runner(&p));
            }
        }
        for p in models::left_tool(l.left) {
            let paint = match p.paint {
                Paint::Base => &base,
                Paint::Trim => &trim,
                Paint::Glow => &glow,
                Paint::Dark => &dark,
                Paint::Steel => &steel,
            };
            fit.set(Joint::ForeL, m.form(p.form), paint, models::on_runner(&p));
        }
        match l.left {
            LeftGear::None | LeftGear::Tether | LeftGear::IceAxe | LeftGear::Redirector => {}
            LeftGear::MagRail => {
                for x in [-0.03, 0.03] {
                    fit.put(Joint::ForeL, &m.cube, &base, [x, -0.14, 0.075], [0.022, 0.34, 0.035]);
                }
                fit.put(Joint::ForeL, &m.cube, &glow, [0.0, -0.14, 0.072], [0.030, 0.32, 0.016]);
                for i in 0..3 {
                    fit.put(Joint::ForeL, &m.cube, &trim, [0.0, -0.03 - i as f32 * 0.10, 0.082], [0.10, 0.022, 0.045]);
                }
            }
            LeftGear::Grappler => {
                fit.put(Joint::ForeL, &m.cube, &base, [0.0, -0.09, 0.07], [0.09, 0.17, 0.06]);
                fit.put(Joint::ForeL, &m.rod, &trim, [0.0, -0.24, 0.085], [0.045, 0.20, 0.045]);
                fit.put(Joint::ForeL, &m.rod, &glow, [0.0, -0.29, 0.085], [0.052, 0.02, 0.052]);
            }
            LeftGear::Pulse => {
                fit.put(Joint::ForeL, &m.rod, &base, [0.0, -0.13, 0.0], [0.165, 0.20, 0.165]);
                fit.put(Joint::ForeL, &m.rod, &trim, [0.0, -0.235, 0.0], [0.19, 0.035, 0.19]);
                fit.put(Joint::ForeL, &m.rod, &glow, [0.0, -0.262, 0.0], [0.15, 0.022, 0.15]);
                for x in [-0.09, 0.09] {
                    fit.put(Joint::ForeL, &m.cube, &trim, [x, -0.12, 0.0], [0.03, 0.15, 0.07]);
                }
            }
            LeftGear::Clamp => {
                fit.put(Joint::ForeL, &m.cube, &base, [0.0, -0.13, 0.01], [0.15, 0.22, 0.15]);
                for x in [-0.045, 0.0, 0.045] {
                    fit.put(Joint::ForeL, &m.cube, &trim, [x, -0.32, 0.055], [0.024, 0.17, 0.03]);
                }
                fit.put(Joint::ForeL, &m.cube, &glow, [0.0, -0.13, 0.088], [0.05, 0.12, 0.008]);
            }
        }
        match l.back {
            // Nothing technical: a slim runner's pack.
            BackGear::None => fit.set(Joint::Chest, &m.pack, &trim, Transform::from_xyz(0.0, 0.09, 0.128)),
            BackGear::Glider => {
                fit.put(Joint::Chest, &m.cube, &trim, [0.0, 0.120, 0.165], [0.17, 0.40, 0.07]);
                for x in [-0.11, 0.11] {
                    fit.put(Joint::Chest, &m.rod, &base, [x, 0.100, 0.160], [0.045, 0.52, 0.045]);
                }
                worn.sometimes.push((fit.cloth(root, &m.wing, &canvas, Transform::from_xyz(0.0, 2.34, -0.15).with_rotation(Quat::from_rotation_x(-0.30)).with_scale(Vec3::new(1.2, 1.6, 1.35))), When::Flying));
                // Its bar, and lines up to it.
                let bar = fit.group(root, Transform::from_xyz(0.0, 0.0, -0.55), &[(&m.cube, &steel, [0.0, 1.62, 0.0], [0.80, 0.022, 0.022]), (&m.cube, &dark, [-0.38, 1.95, 0.20], [0.010, 0.72, 0.010]), (&m.cube, &dark, [0.38, 1.95, 0.20], [0.010, 0.72, 0.010])]);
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
                worn.sometimes.push((fit.group(rig.joints[Joint::ForeR as usize], held, &[(&m.rod, &dark, [0.0, -0.02, 0.0], [0.030, 0.17, 0.030]), (&m.cube, &trim, [0.0, 0.075, 0.0], [0.095, 0.018, 0.030]), (&m.cube, &violet, [0.0, 0.47, 0.0], [0.040, 0.78, 0.010])]), When::Cutting));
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
                fit.put(Joint::ShinL, &m.cube, &flame, [0.0, -0.455, 0.050], [0.060, 0.020, 0.040]);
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
                    fit.put(j, &m.cube, &glow, [0.0, -0.462, -0.05], [0.100, 0.014, 0.255]);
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
                    fit.put(j, &m.cube, &violet, [0.0, -0.463, -0.05], [0.100, 0.012, 0.250]);
                }
            }
        }
        worn.parts = fit.parts;
        commands.entity(root).insert(worn);
    }
}

/// Wings open in flight, the board is under the feet or on the back, the sword in the
/// hand or in its sheath.
pub fn sometimes(q: Query<(&Drive, &Worn)>, mut vis: Query<&mut Visibility>) {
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
            if let Ok(mut v) = vis.get_mut(*e) {
                v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
    }
}
