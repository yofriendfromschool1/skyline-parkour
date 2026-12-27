//! First-person hands, gloves, arm gear and legs. Everything is assembled from
//! primitives and moved by code.

use crate::args::Args;
use crate::player::{MainCamera, Player};
use crate::profile::Profile;
use crate::rig::{self, Dress, Drive, Rig, RigInput, RigMeshes, Skin};
use crate::settings::Settings;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use crate::models::{self, Form, Paint, Piece};
use shared::loadout::{BackGear, Glove, LeftGear, Loadout, skin};
use shared::movement::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// One arm. Local +Y runs from elbow to fingertips, +Z is the back of the hand.
#[derive(Component)]
pub struct Arm {
    side: f32,
    hand: Vec3,
    elbow: Vec3,
    /// Recoil along the arm, metres, and its speed.
    kick: f32,
    kick_v: f32,
}

/// Rebuilt whenever the loadout changes.
#[derive(Component)]
pub struct Dressing;

/// Parts that move on their own.
#[derive(Component, Clone, Copy)]
pub enum Moving {
    /// Clamp jaw: which finger, and its rest angle.
    Jaw(f32),
    /// Winch drum.
    Drum,
    /// Hook head, gone while the cable is out.
    HookTip,
    /// The axe on its straps, gone while it is in a wall.
    Strapped,
    /// Control bar of the glider, only there in flight.
    Bar,
    /// The sword, drawn for a cut or a parry.
    Blade,
    /// A can on its way to the mouth.
    Can,
}

/// The player's own runner: without head and arms from inside, whole from outside.
#[derive(Component)]
pub struct OwnBody;

#[derive(Component)]
pub struct Canopy;

#[derive(Resource)]
pub struct Parts {
    cube: Handle<Mesh>,
    ball: Handle<Mesh>,
    rod: Handle<Mesh>,
    pill: Handle<Mesh>,
    ring: Handle<Mesh>,
    cone: Handle<Mesh>,
    wing: Handle<Mesh>,
    /// Glow of the left gear, flashed on discharge.
    pub glow: Handle<StandardMaterial>,
}

impl Parts {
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

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    rig_meshes: Res<RigMeshes>,
    camera: Query<Entity, With<MainCamera>>,
) {
    let parts = Parts {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        ball: meshes.add(Sphere::new(0.5).mesh().uv(20, 14)),
        rod: meshes.add(Cylinder::new(0.5, 1.0).mesh().resolution(20)),
        pill: meshes.add(Capsule3d::new(0.5, 1.0).mesh().longitudes(16).latitudes(8).build()),
        ring: meshes.add(Torus { minor_radius: 0.09, major_radius: 0.5 }.mesh().minor_resolution(8).major_resolution(24)),
        cone: meshes.add(Cone { radius: 0.5, height: 1.0 }.mesh().resolution(16)),
        wing: meshes.add(wing_mesh()),
        glow: mats.add(StandardMaterial::default()),
    };
    if let Ok(cam) = camera.single() {
        for side in [-1.0, 1.0] {
            let arm = commands
                .spawn((
                    Arm { side, hand: Vec3::new(side * 0.3, -0.6, -0.3), elbow: Vec3::new(side * 0.4, -0.8, 0.0), kick: 0.0, kick_v: 0.0 },
                    Transform::default(),
                    Visibility::default(),
                ))
                .id();
            commands.entity(cam).add_child(arm);
        }
    }
    let body = rig::spawn(&mut commands, &rig_meshes, &mut mats, Skin::Own(rig::accent(0)));
    commands.entity(body).insert((OwnBody, rig::Dress::default()));
    let canvas = mats.add(StandardMaterial { base_color: Color::srgb(0.92, 0.34, 0.08), perceptual_roughness: 0.7, double_sided: true, cull_mode: None, ..default() });
    commands.spawn((Canopy, Mesh3d(parts.wing.clone()), MeshMaterial3d(canvas), Transform::default(), Visibility::Hidden));
    commands.insert_resource(parts);
}

/// Flat delta wing with a slight dihedral, nose toward -Z.
pub fn wing_mesh() -> Mesh {
    use bevy::asset::RenderAssetUsages;
    use bevy::mesh::{Indices, PrimitiveTopology};
    let (nose, tail) = (Vec3::new(0.0, 0.0, -0.75), Vec3::new(0.0, 0.05, 0.45));
    let mut pos = Vec::new();
    for s in [-1.0f32, 1.0] {
        let tip = Vec3::new(s * 1.75, 0.24, 0.62);
        let mid = Vec3::new(s * 0.85, 0.16, 0.36);
        for t in [[nose, tip, mid], [nose, mid, tail]] {
            pos.extend(if s < 0.0 { [t[0], t[1], t[2]] } else { [t[0], t[2], t[1]] });
        }
    }
    let nor: Vec<[f32; 3]> = pos.chunks(3).flat_map(|t| {
        let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize();
        [n.to_array(); 3]
    }).collect();
    let n = pos.len() as u32;
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos.iter().map(|p| p.to_array()).collect::<Vec<_>>())
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, nor)
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0f32, 0.0]; n as usize])
        .with_inserted_indices(Indices::U32((0..n).collect()))
}

fn paint(c: [f32; 3]) -> Color {
    Color::linear_rgb(c[0], c[1], c[2])
}

/// Dress both arms for the current loadout.
pub fn dress(
    mut commands: Commands,
    profile: Res<Profile>,
    parts: Res<Parts>,
    arms: Query<(Entity, &Arm)>,
    old: Query<Entity, With<Dressing>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut worn: Local<Option<Loadout>>,
) {
    let l = profile.data.loadout;
    let level = profile.data.gear_level();
    if *worn == Some(l) || arms.is_empty() {
        return;
    }
    *worn = Some(l);
    for e in &old {
        commands.entity(e).despawn();
    }
    let ls = skin(l.left_skin);
    if let Some(mut g) = mats.get_mut(&parts.glow) {
        *g = StandardMaterial { base_color: paint(ls.glow), emissive: LinearRgba::rgb(ls.glow[0], ls.glow[1], ls.glow[2]) * 3.0, ..default() };
    }
    let mut mat = |c: Color, rough: f32, metal: f32| {
        mats.add(StandardMaterial { base_color: c, perceptual_roughness: rough, metallic: metal, reflectance: 0.45, ..default() })
    };
    let sleeve = mat(Color::srgb(0.80, 0.81, 0.84), 0.82, 0.0);
    let skin_tone = mat(Color::srgb(0.58, 0.42, 0.33), 0.62, 0.0);
    let tape = mat(Color::srgb(0.86, 0.83, 0.76), 0.92, 0.0);
    let steel = mat(Color::srgb(0.42, 0.44, 0.47), 0.32, 0.9);
    let dark = mat(Color::srgb(0.055, 0.06, 0.07), 0.5, 0.3);
    let look = models::finish(&l);
    let fabric = mat(paint(look.base), look.rough, look.metal);
    let trim = mat(paint(look.trim), 0.38, 0.35);
    let rail_base = mat(paint(ls.base), 0.34, 0.55);
    let rail_trim = mat(paint(ls.trim), 0.30, 0.8);
    let shine = LinearRgba::rgb(look.glow[0], look.glow[1], look.glow[2]);
    let lit = mats.add(StandardMaterial { base_color: paint(look.glow), emissive: shine * look.light, ..default() });
    if let Some(mut m) = mats.get_mut(&fabric) {
        m.emissive = shine * look.wash;
    }
    for (e, _) in &arms {
        commands.entity(e).insert(crate::rig::Shimmer { lit: lit.clone(), wash: fabric.clone(), cycle: if l.glove.takes_cycle() { l.cycle } else { 0 }, light: look.light, washed: look.wash });
    }
    let glow = &parts.glow;
    let glowing = |mats: &mut Assets<StandardMaterial>, c: [f32; 3], k: f32| mats.add(StandardMaterial { base_color: paint(c), emissive: LinearRgba::rgb(c[0], c[1], c[2]) * k, ..default() });
    let violet = glowing(&mut mats, crate::kit_fx::PHASE, 6.0);
    let can = glowing(&mut mats, [0.10, 0.75, 0.30], 0.25);

    for (arm, a) in &arms {
        let s = a.side;
        commands.entity(arm).with_children(|p| {
            let mut put = |m: &Handle<Mesh>, c: &Handle<StandardMaterial>, t: Transform| {
                p.spawn((Dressing, Mesh3d(m.clone()), MeshMaterial3d(c.clone()), t, NotShadowCaster)).id()
            };
            let at = |x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32| Transform::from_xyz(x, y, z).with_scale(Vec3::new(sx, sy, sz));

            // Upper arm, for poses that show the elbow.
            put(&parts.pill, &sleeve, at(0.0, -0.330, -0.004, 0.100, 0.230, 0.094));
            // Forearm: tapered sleeve with a couple of seams.
            put(&parts.pill, &sleeve, at(0.0, -0.01, 0.0, 0.082, 0.165, 0.076));
            put(&parts.pill, &sleeve, at(0.0, -0.10, 0.0, 0.092, 0.11, 0.086));
            for y in [-0.13, -0.04, 0.05] {
                put(&parts.rod, &dark, at(0.0, y, 0.0, 0.088 - (y + 0.13) * 0.05, 0.004, 0.082 - (y + 0.13) * 0.05));
            }

            // Hand.
            let palm = match l.glove {
                Glove::Bare => &skin_tone,
                Glove::CyberArm => &steel,
                g if g.is_tool() => &tape,
                _ => &fabric,
            };
            let digits = if l.glove == Glove::CyberArm && s > 0.0 { &steel } else if l.glove == Glove::Bare || l.glove.is_tool() { &skin_tone } else { &fabric };
            put(&parts.ball, palm, at(0.0, 0.200, 0.0, 0.092, 0.104, 0.046));
            put(&parts.cube, palm, at(0.0, 0.212, 0.002, 0.074, 0.050, 0.030));
            for f in 0..4 {
                let x = (f as f32 - 1.5) * 0.0205;
                let len = [0.92, 1.0, 0.97, 0.80][f];
                let bend = |y: f32, z: f32, r: f32, l: f32, w: f32| {
                    Transform::from_xyz(x, y, z).with_rotation(Quat::from_rotation_x(r)).with_scale(Vec3::new(0.0205 * w, 0.030 * l * len, 0.0205 * w))
                };
                put(&parts.pill, digits, bend(0.250, -0.010, -0.60, 1.0, 1.0));
                put(&parts.pill, digits, bend(0.268, -0.040, -1.50, 0.85, 0.94));
                put(&parts.pill, digits, bend(0.255, -0.062, -2.45, 0.70, 0.88));
            }
            let thumb = |y: f32, z: f32, r: f32, l: f32| {
                Transform::from_xyz(-s * 0.046, y, z).with_rotation(Quat::from_euler(EulerRot::ZXY, s * 0.65, r, 0.0)).with_scale(Vec3::new(0.0235, 0.030 * l, 0.0235))
            };
            put(&parts.pill, digits, thumb(0.200, -0.016, -0.7, 1.05));
            put(&parts.pill, digits, thumb(0.222, -0.036, -1.1, 0.8));

            // Wrist, and whatever else the glove has on it.
            let paint_of = |p: Paint| match p {
                Paint::Base => &fabric,
                Paint::Trim => &trim,
                Paint::Glow => &lit,
                Paint::Dark => &dark,
                Paint::Steel => &steel,
            };
            let plain = l.glove == Glove::Bare || l.glove.is_tool();
            if plain {
                put(&parts.rod, &skin_tone, at(0.0, 0.135, 0.0, 0.070, 0.060, 0.058));
            }
            if l.glove.is_tool() && l.glove != Glove::CyberArm {
                for (i, y) in [0.120, 0.140].into_iter().enumerate() {
                    put(&parts.rod, &tape, Transform::from_xyz(0.0, y, 0.0).with_rotation(Quat::from_rotation_z([0.12, -0.10][i])).with_scale(Vec3::new(0.079, 0.018, 0.068)));
                }
            }
            if !l.glove.is_tool() {
                for Piece { form, paint, tf } in models::glove(l.glove, level) {
                    // Mirrored for the other hand, so the thumb side stays the thumb side.
                    put(parts.form(form), paint_of(paint), tf);
                }
            }
            if s > 0.0 {
                for Piece { form, paint, tf } in models::right_tool(l.glove) {
                    put(parts.form(form), paint_of(paint), tf);
                }
            }
            if s > 0.0 {
                return;
            }

            // Left-arm gear on top of the forearm.
            match l.left {
                LeftGear::None => {}
                LeftGear::Tether | LeftGear::IceAxe | LeftGear::Redirector => {
                    for Piece { form, paint, tf } in models::left_tool(l.left) {
                        let m = match paint {
                            Paint::Base => &rail_base,
                            Paint::Trim => &rail_trim,
                            Paint::Glow => glow,
                            Paint::Dark => &dark,
                            Paint::Steel => &steel,
                        };
                        // Everything of the axe but its straps goes with it.
                        if l.left == LeftGear::IceAxe && paint != Paint::Dark {
                            p.spawn((Dressing, Moving::Strapped, Mesh3d(parts.form(form).clone()), MeshMaterial3d(m.clone()), tf, NotShadowCaster));
                        } else {
                            p.spawn((Dressing, Mesh3d(parts.form(form).clone()), MeshMaterial3d(m.clone()), tf, NotShadowCaster));
                        }
                    }
                }
                LeftGear::MagRail => {
                    for y in [-0.115, 0.070] {
                        put(&parts.rod, &dark, at(0.0, y, 0.0, 0.106, 0.026, 0.100));
                        put(&parts.rod, &rail_trim, at(0.0, y, 0.0, 0.109, 0.006, 0.103));
                    }
                    put(&parts.cube, &dark, at(0.0, -0.02, 0.050, 0.046, 0.250, 0.018));
                    for x in [-0.021, 0.021] {
                        put(&parts.cube, &rail_base, at(x, 0.010, 0.069, 0.013, 0.330, 0.022));
                        put(&parts.cube, &rail_trim, at(x, 0.010, 0.0815, 0.007, 0.330, 0.004));
                        // Flared emitters past the wrist.
                        put(&parts.cube, &rail_trim, Transform::from_xyz(x * 1.25, 0.182, 0.066).with_rotation(Quat::from_rotation_z(-x * 9.0)).with_scale(Vec3::new(0.010, 0.040, 0.018)));
                    }
                    put(&parts.cube, glow, at(0.0, 0.010, 0.064, 0.020, 0.310, 0.008));
                    for i in 0..5 {
                        let y = -0.120 + i as f32 * 0.058;
                        put(&parts.cube, &rail_trim, at(0.0, y, 0.072, 0.064, 0.012, 0.030));
                        put(&parts.cube, glow, at(0.0, y + 0.0095, 0.0855, 0.030, 0.003, 0.004));
                    }
                    let lying = |y: f32, z: f32, w: f32, d: f32| Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(d, w, d));
                    put(&parts.rod, &rail_base, lying(-0.160, 0.066, 0.074, 0.042));
                    put(&parts.rod, glow, lying(-0.160, 0.066, 0.078, 0.024));
                }
                LeftGear::Grappler => {
                    for y in [-0.10, 0.075] {
                        put(&parts.rod, &dark, at(0.0, y, 0.0, 0.106, 0.024, 0.100));
                    }
                    put(&parts.cube, &rail_base, at(0.0, -0.045, 0.058, 0.060, 0.150, 0.034));
                    let across = |y: f32, z: f32, w: f32, d: f32| Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(d, w, d));
                    let drum = put(&parts.rod, &steel, across(-0.070, 0.092, 0.050, 0.066));
                    let _ = drum;
                    for x in [-0.030, 0.030] {
                        put(&parts.rod, &rail_trim, Transform::from_xyz(x, -0.070, 0.092).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.086, 0.007, 0.086)));
                    }
                    put(&parts.rod, &dark, at(0.0, 0.070, 0.078, 0.030, 0.190, 0.030));
                    put(&parts.rod, &rail_trim, at(0.0, 0.160, 0.078, 0.038, 0.016, 0.038));
                    put(&parts.ring, glow, at(0.0, 0.128, 0.078, 0.042, 0.030, 0.042));
                }
                LeftGear::Pulse => {
                    // A drum round the forearm, vents at the back, the nozzle over the
                    // knuckles.
                    put(&parts.rod, &rail_base, at(0.0, -0.020, 0.0, 0.124, 0.190, 0.116));
                    for y in [-0.115, 0.075] {
                        put(&parts.rod, &rail_trim, at(0.0, y, 0.0, 0.132, 0.016, 0.124));
                    }
                    put(&parts.ring, glow, at(0.0, 0.030, 0.0, 0.126, 0.080, 0.118));
                    for i in 0..5 {
                        let a = -0.9 + i as f32 * 0.45;
                        let t = Transform::from_xyz(a.sin() * 0.066, -0.070, a.cos() * 0.062).with_rotation(Quat::from_rotation_y(a)).with_scale(Vec3::new(0.012, 0.060, 0.014));
                        put(&parts.cube, &dark, t);
                    }
                    put(&parts.rod, &steel, at(0.0, 0.232, 0.026, 0.086, 0.036, 0.050));
                    put(&parts.ring, &rail_trim, at(0.0, 0.252, 0.024, 0.098, 0.060, 0.060));
                    put(&parts.rod, glow, at(0.0, 0.254, 0.024, 0.066, 0.006, 0.036));
                    for x in [-0.048, 0.048] {
                        put(&parts.rod, &steel, at(x, 0.150, 0.030, 0.012, 0.130, 0.012));
                    }
                }
                LeftGear::Clamp => {
                    put(&parts.pill, &rail_base, at(0.0, -0.010, 0.010, 0.122, 0.120, 0.112));
                    put(&parts.rod, &rail_trim, at(0.0, 0.092, 0.004, 0.118, 0.026, 0.108));
                    put(&parts.rod, &dark, at(0.0, -0.120, 0.004, 0.112, 0.020, 0.104));
                    put(&parts.cube, &dark, at(0.0, -0.010, 0.066, 0.052, 0.130, 0.014));
                    for i in 0..3 {
                        put(&parts.cube, glow, at(0.0, -0.055 + i as f32 * 0.045, 0.0745, 0.034, 0.010, 0.004));
                    }
                    for x in [-0.052, 0.052] {
                        put(&parts.rod, &steel, at(x, 0.020, 0.044, 0.014, 0.150, 0.014));
                    }
                }
            }
        });
        let mut hidden = |what: Moving, tf: Transform, bits: &[(&Handle<Mesh>, &Handle<StandardMaterial>, Transform)]| {
            let e = commands.spawn((Dressing, what, tf, Visibility::Hidden)).id();
            commands.entity(arm).add_child(e);
            for (m, c, t) in bits {
                let bit = commands.spawn((Mesh3d((*m).clone()), MeshMaterial3d((*c).clone()), *t, NotShadowCaster)).id();
                commands.entity(e).add_child(bit);
            }
        };
        let bit = |x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32| Transform::from_xyz(x, y, z).with_scale(Vec3::new(sx, sy, sz));
        if s > 0.0 && l.back == BackGear::Sword {
            // Out of the fist, along the way it points.
            let across = Transform::from_xyz(0.0, 0.225, -0.030).with_rotation(Quat::from_euler(EulerRot::XYZ, -0.25, 0.0, 0.55));
            hidden(Moving::Blade, across, &[(&parts.rod, &dark, bit(0.0, -0.02, 0.0, 0.026, 0.16, 0.026)), (&parts.cube, &trim, bit(0.0, 0.070, 0.0, 0.085, 0.014, 0.024)), (&parts.cube, &violet, bit(0.0, 0.46, 0.0, 0.034, 0.78, 0.008)), (&parts.cube, &steel, bit(0.0, 0.42, 0.0, 0.016, 0.70, 0.013))]);
        }
        if s < 0.0 && l.hip == shared::loadout::HipGear::Can {
            hidden(Moving::Can, Transform::from_xyz(0.0, 0.245, -0.055).with_rotation(Quat::from_rotation_z(FRAC_PI_2)), &[(&parts.rod, &can, bit(0.0, 0.0, 0.0, 0.058, 0.120, 0.058)), (&parts.rod, &steel, bit(0.0, 0.0, 0.0, 0.050, 0.128, 0.050))]);
        }
        if s > 0.0 {
            if l.back == BackGear::Glider {
                // One bar, held by both hands.
                hidden(Moving::Bar, Transform::from_xyz(0.0, 0.236, -0.030).with_rotation(Quat::from_rotation_z(FRAC_PI_2)), &[(&parts.rod, &steel, bit(0.0, 0.26, 0.0, 0.020, 0.86, 0.020)), (&parts.rod, &dark, bit(0.0, 0.0, 0.0, 0.030, 0.11, 0.030)), (&parts.rod, &dark, bit(0.0, 0.54, 0.0, 0.030, 0.11, 0.030))]);
            }
            continue;
        }
        // Moving parts are their own entities with pivots.
        commands.entity(arm).with_children(|p| match l.left {
            LeftGear::Grappler => {
                p.spawn((Dressing, Moving::HookTip, Transform::from_xyz(0.0, 0.176, 0.078), Visibility::default())).with_children(|p| {
                    p.spawn((Mesh3d(parts.cone.clone()), MeshMaterial3d(steel.clone()), Transform::from_xyz(0.0, 0.020, 0.0).with_scale(Vec3::new(0.022, 0.046, 0.022)), NotShadowCaster));
                    for k in 0..3 {
                        let a = k as f32 / 3.0 * TAU;
                        let t = Transform::from_xyz(a.cos() * 0.014, 0.012, a.sin() * 0.014)
                            .with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(-0.7))
                            .with_scale(Vec3::new(0.006, 0.034, 0.008));
                        p.spawn((Mesh3d(parts.cube.clone()), MeshMaterial3d(rail_trim.clone()), t, NotShadowCaster));
                    }
                });
                p.spawn((Dressing, Moving::Drum, Transform::from_xyz(0.0, -0.070, 0.092), Visibility::default())).with_children(|p| {
                    for k in 0..6 {
                        let a = k as f32 / 6.0 * TAU;
                        let t = Transform::from_xyz(0.0, a.cos() * 0.034, a.sin() * 0.034).with_scale(Vec3::new(0.052, 0.006, 0.006));
                        p.spawn((Mesh3d(parts.cube.clone()), MeshMaterial3d(dark.clone()), t, NotShadowCaster));
                    }
                });
            }
            LeftGear::Clamp => {
                for (x, rest) in [(-0.036, 0.0), (0.0, 0.06), (0.036, 0.0)] {
                    p.spawn((Dressing, Moving::Jaw(rest), Transform::from_xyz(x, 0.108, 0.046), Visibility::default())).with_children(|p| {
                        let mut bit = |m: &Handle<StandardMaterial>, y: f32, z: f32, r: f32, sc: Vec3| {
                            p.spawn((Mesh3d(parts.cube.clone()), MeshMaterial3d(m.clone()), Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_x(r)).with_scale(sc), NotShadowCaster));
                        };
                        bit(&rail_base, 0.055, 0.004, 0.0, Vec3::new(0.022, 0.110, 0.022));
                        bit(&rail_trim, 0.055, 0.017, 0.0, Vec3::new(0.012, 0.100, 0.005));
                        bit(&steel, 0.128, -0.014, -0.62, Vec3::new(0.018, 0.060, 0.018));
                        bit(&steel, 0.150, -0.046, -1.35, Vec3::new(0.012, 0.046, 0.012));
                    });
                }
            }
            _ => {}
        });
    }
}

/// Where the hands go, in camera space, and how stiffly they follow.
fn hand_pose(p: &PlayerSim, loadout: &Loadout, side: f32, phase: f32, wall: Option<Vec3>) -> (Vec3, f32) {
    let s = (phase + if side > 0.0 { PI } else { 0.0 }).sin();
    let v = |x: f32, y: f32, z: f32| Vec3::new(side * x, y, z);
    let (t, vy, speed) = (p.state_t, p.vel.y, p.speed());
    // A wall within reach on this side gets a palm on it.
    let brace = |y: f32| wall.filter(|w| w.x * side > 0.15).map(|w| Vec3::new(w.x * 0.92, y, w.z.min(-0.12) - 0.14));
    match p.state {
        MoveState::Run => {
            let k = (speed / 10.0).clamp(0.0, 1.15);
            (v(0.33 - 0.06 * s * k, -0.33 + 0.09 * s * k + (1.0 - k) * -0.22, -0.52 - 0.14 * s * k), 18.0)
        }
        // Ready stance: gear stays in view without blocking it.
        MoveState::Idle => {
            let breathe = (t * 1.7).sin() * 0.006;
            if side < 0.0 && loadout.left != LeftGear::None { (v(0.27, -0.30 + breathe, -0.52), 7.0) } else { (v(0.31, -0.38 + breathe, -0.52), 7.0) }
        }
        MoveState::Crouch => (v(0.30, -0.36, -0.48), 8.0),
        MoveState::Coil => (v(0.24, -0.36, -0.44), 16.0),
        // The near hand slides down the wall, both fly up in a boost, and in a
        // downshift they are pressed down and back.
        MoveState::Dropdown => match brace(0.18) {
            Some(h) => (h, 24.0),
            None => (v(0.34, -0.20, -0.46), 16.0),
        },
        MoveState::Boost => (v(0.27, 0.16 + 0.10 * (t * 6.0).min(1.0), -0.46), 22.0),
        MoveState::Downshift => (v(0.44, -0.44, -0.34), 24.0),
        MoveState::Air => {
            let fall = (-vy / 14.0).clamp(-0.5, 1.0);
            (v(0.39 + 0.08 * fall, -0.28 + 0.12 * fall, -0.54), 9.0)
        }
        MoveState::Slide => (if side < 0.0 { v(0.40, -0.22, -0.50) } else { v(0.36, -0.40, -0.30) }, 14.0),
        MoveState::Roll => (v(0.16, -0.26, -0.36), 22.0),
        MoveState::Vault => (if side < 0.0 { v(0.20, -0.40, -0.48) } else { v(0.38, -0.28, -0.38) }, 26.0),
        MoveState::Mantle => {
            let k = (t * 3.0).min(1.0);
            (v(0.23, 0.06 - 0.50 * k, -0.46), 24.0)
        }
        MoveState::WallrunL | MoveState::WallrunR => match brace(-0.10 + 0.02 * s) {
            Some(h) => (h, 20.0),
            None => (v(0.33, -0.32 + 0.08 * s, -0.52 - 0.10 * s), 16.0),
        },
        MoveState::MagHang | MoveState::WallSlide => match brace(0.06) {
            Some(h) => (h, 26.0),
            // Facing the wall: the geared hand goes straight to it.
            None if side < 0.0 => (v(0.12, 0.02, -0.38), 24.0),
            None => (v(0.34, -0.34, -0.46), 12.0),
        },
        MoveState::WallClimb => (v(0.21, -0.04 + 0.22 * s, -0.44), 20.0),
        MoveState::Zipline => (v(0.09, 0.30, -0.34), 18.0),
        MoveState::Glide => (v(0.27, 0.24, -0.44), 14.0),
        // Out to the sides, just inside the view.
        MoveState::Wingsuit => (v(0.62, -0.10 + (t * 37.0).sin() * 0.004, -0.62), 14.0),
        // Both hands on the rope, or one on the axe and one on the wall.
        MoveState::Tether => (v(0.07, 0.24 + if side < 0.0 { 0.07 } else { 0.0 }, -0.42), 20.0),
        MoveState::AxeHang => match brace(0.10) {
            Some(h) if side > 0.0 => (h, 20.0),
            _ if side < 0.0 => (v(0.10, 0.18, -0.46), 26.0),
            _ => (v(0.30, -0.14, -0.44), 16.0),
        },
        MoveState::Skate => (v(0.46, -0.30 + (t * 2.3).sin() * 0.012, -0.50), 9.0),
        MoveState::Skydive => (v(0.56, -0.12 + (t * 31.0).sin() * 0.005, -0.60), 10.0),
        MoveState::Phase => (if side > 0.0 { v(0.10, -0.06, -0.56) } else { v(0.32, -0.34, -0.42) }, 28.0),
        MoveState::Swing => (if side < 0.0 { v(0.13, -0.10, -0.60) } else { v(0.34, -0.36, -0.42) }, 24.0),
        MoveState::Stagger | MoveState::Dead => (v(0.28, -0.42, -0.46), 12.0),
    }
}

pub fn animate(
    player: Res<Player>,
    profile: Res<Profile>,
    parts: Res<Parts>,
    (args, settings): (Res<Args>, Res<Settings>),
    cam: Query<&Transform, (With<MainCamera>, Without<Arm>, Without<Moving>)>,
    mut q: Query<(&mut Arm, &mut Transform, &mut Visibility), Without<Moving>>,
    mut moving: Query<(&Moving, &mut Transform, &mut Visibility), Without<Arm>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    time: Res<Time>,
    mut phase: Local<f32>,
    mut flash: Local<f32>,
    mut grab: Local<f32>,
    (mut drawn, mut sip): (Local<f32>, Local<f32>),
) {
    let dt = time.delta_secs().min(0.05);
    *drawn = (*drawn - dt).max(0.0);
    *sip = (*sip - dt).max(0.0);
    let p = &player.sim;
    let Ok(cam) = cam.single() else { return };
    *phase = if p.state == MoveState::WallClimb { *phase + dt * 11.0 } else { player.cam.bob };
    let mut jolt = 0.0;
    for e in &player.events {
        match e {
            MoveEvent::Spark(_) => {
                *flash = 1.0;
                jolt = -2.6;
            }
            MoveEvent::HookFired(_) | MoveEvent::Roped(_) | MoveEvent::AxeStuck(_) => {
                *flash = 0.6;
                jolt = -2.0;
            }
            MoveEvent::Pierce(_) => {
                *flash = 1.0;
                jolt = 3.5;
            }
            MoveEvent::Parry(_) | MoveEvent::Through { .. } => *drawn = 0.45,
            MoveEvent::Drink => *sip = 0.55,
            // A straight punch: out, and back.
            MoveEvent::Pulse(_) => {
                *flash = 1.0;
                jolt = 4.5;
            }
            _ => {}
        }
    }
    *flash *= (-7.0 * dt).exp();
    let holding = matches!(p.state, MoveState::MagHang | MoveState::WallSlide);
    if let Some(mut m) = mats.get_mut(&parts.glow) {
        let g = skin(profile.data.loadout.left_skin).glow;
        // Idle hum, brighter while gripping, white-hot on discharge.
        let k = 2.2 + (time.elapsed_secs() * 3.0).sin() * 0.3 + if holding { 3.0 } else { 0.0 } + *flash * 22.0 - p.left_cooldown() * 1.6;
        m.emissive = LinearRgba::rgb(g[0] + *flash * 0.4, g[1] + *flash * 0.4, g[2] + *flash * 0.4) * k.max(0.3);
    }
    // The wall in camera space, for bracing hands.
    let wall = p.wall_normal().map(|n| cam.rotation.inverse() * (-n * (p.capsule().radius + 0.02)));
    let hidden = !args.views.is_empty() || args.follow > 0 || player.seen_from_outside(&settings) || settings.visuals.arms_transparency > 0.995 || p.scoped;
    for (mut a, mut t, mut vis) in &mut q {
        *vis = if hidden { Visibility::Hidden } else { Visibility::Inherited };
        let (mut goal, mut rate) = hand_pose(p, &profile.data.loadout, a.side, *phase, wall);
        if a.side < 0.0 && *sip > 0.0 {
            // Up to the mouth and away again.
            (goal, rate) = (Vec3::new(-0.06, -0.13, -0.30), 18.0);
        } else if a.side > 0.0 && *drawn > 0.0 && p.state != MoveState::Phase {
            (goal, rate) = (Vec3::new(0.16, -0.24, -0.50), 26.0);
        }
        let k = 1.0 - (-rate * dt).exp();
        a.hand = a.hand.lerp(goal, k);
        // The elbow trails low and behind, except when reaching overhead.
        let high = ((a.hand.y + 0.2) * 2.0).clamp(0.0, 1.0);
        let elbow = a.hand + Vec3::new(a.side * (0.13 - 0.05 * high), -0.13 - 0.14 * high, 0.24 - 0.12 * high);
        a.elbow = a.elbow.lerp(elbow, k);
        if a.side < 0.0 {
            a.kick_v += jolt;
        }
        a.kick_v += (-a.kick * 420.0 - a.kick_v * 26.0) * dt;
        a.kick += a.kick_v * dt;
        let d = (a.hand - a.elbow).normalize_or(Vec3::NEG_Z);
        // Roll the forearm so the gear on its back faces the camera a little.
        let base = Quat::from_rotation_arc(Vec3::NEG_Z, d) * Quat::from_rotation_x(-FRAC_PI_2);
        let roll = if a.side < 0.0 { -0.28 } else { 0.22 };
        *t = Transform::from_translation(a.hand - d * (0.20 - a.kick)).with_rotation(base * Quat::from_rotation_y(roll));
        // Off a wall the whole body whips round: the arms are flung with it.
        let spin = p.spin();
        if spin != 0.0 {
            let k = (spin.abs() / TAU * PI).sin() * spin.signum();
            // Moved more than turned, and low: turned far, the end of the sleeve
            // would swing into view.
            t.translation += Vec3::new(-k * 0.20, -0.05 * k.abs(), 0.02 * k.abs());
            t.rotation = Quat::from_rotation_y(k * 0.30) * Quat::from_rotation_z(k * 0.55) * t.rotation;
        }
    }
    let want = if holding { 1.0 } else { 0.0 };
    *grab += (want - *grab) * (1.0 - (-18.0 * dt).exp());
    for (m, mut t, mut vis) in &mut moving {
        match m {
            Moving::Jaw(rest) => t.rotation = Quat::from_rotation_x(0.32 + rest - *grab * 0.62),
            Moving::Drum => {
                if p.hook.is_some() {
                    t.rotate_local_x(dt * 26.0);
                }
            }
            Moving::HookTip => {
                vis.set_if_neq(if p.hook.is_some() { Visibility::Hidden } else { Visibility::Inherited });
            }
            Moving::Strapped => {
                vis.set_if_neq(if p.state == MoveState::AxeHang { Visibility::Hidden } else { Visibility::Inherited });
            }
            Moving::Bar => {
                vis.set_if_neq(if p.state == MoveState::Glide { Visibility::Inherited } else { Visibility::Hidden });
            }
            Moving::Blade => {
                vis.set_if_neq(if *drawn > 0.0 || p.state == MoveState::Phase { Visibility::Inherited } else { Visibility::Hidden });
            }
            Moving::Can => {
                vis.set_if_neq(if *sip > 0.0 { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
    }
}

/// How far to move a body from its feet, so that its neck ends up under and behind
/// the eyes. `back` is the least it moves backward, `bow` how far the head is bent
/// down, from 0 to 1: that carries the eyes forward over the chest.
fn hang(eye: Vec3, neck: Vec3, back: f32, bow: f32) -> Vec3 {
    const BEHIND: f32 = 0.13;
    const BELOW: f32 = 0.13;
    let reach = 0.17 * bow;
    Vec3::new(eye.x - neck.x, -(neck.y + BELOW - eye.y).max(0.0), (eye.z + BEHIND - neck.z).max(back) + reach)
}

/// Own legs, and the glider overhead.
#[allow(clippy::too_many_arguments)]
pub fn body(
    player: Res<Player>,
    profile: Res<Profile>,
    settings: Res<Settings>,
    args: Res<Args>,
    fixed: Res<Time<Fixed>>,
    mut own: Query<(&mut Transform, &mut Drive, &Rig, &mut Dress), (With<OwnBody>, Without<Canopy>)>,
    mut wing: Query<&mut Transform, (With<Canopy>, Without<OwnBody>)>,
    mut vis: Query<&mut Visibility>,
    ids: (Query<Entity, With<OwnBody>>, Query<Entity, With<Canopy>>),
    cam: Query<&Transform, (With<MainCamera>, Without<OwnBody>, Without<Canopy>)>,
) {
    let p = &player.sim;
    let feet = player.smooth_pos(fixed.overstep_fraction());
    let back = look_flat(player.yaw);
    let hidden = !args.views.is_empty() || args.follow > 0;
    let (v, outside) = (&settings.visuals, player.seen_from_outside(&settings));
    let mut show = |e: Entity, on: bool| {
        if let Ok(mut s) = vis.get_mut(e) {
            s.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
        }
    };
    if let Ok((mut t, mut d, rig, mut dress)) = own.single_mut() {
        // From inside, the body sits a little behind the eyes, so that looking down
        // shows a chest and legs, not the inside of a neck.
        let set = match p.state {
            _ if outside => 0.0,
            MoveState::Slide => 0.02,
            MoveState::Coil | MoveState::Roll => 0.24,
            MoveState::Wingsuit | MoveState::Glide => 0.30,
            _ => 0.14,
        };
        t.translation = feet - back * set;
        if let Ok(cam) = cam.single()
            && !outside
        {
            // Whatever the body does, it hangs from a neck just behind and below the
            // eyes: a vault lays it flat, and it must not swing across the view.
            // Behind as the player looks, even while the body whirls round.
            let turn = Quat::from_rotation_y(player.yaw);
            let neck = Quat::from_rotation_y(p.spin()) * rig.neck();
            t.translation = feet + turn * hang(turn.inverse() * (cam.translation - feet), neck, set, ((-player.pitch - 0.5) / 0.8).clamp(0.0, 1.0));
        }
        d.0 = RigInput { state: p.state, vel: p.vel, yaw: player.yaw, pitch: if outside { player.pitch } else { 0.0 }, since: p.state_t, spin: p.spin(), riding: p.deck.is_some() };
        let level = profile.data.gear_level();
        if dress.loadout != profile.data.loadout || dress.level != level {
            (dress.loadout, dress.level) = (profile.data.loadout, level);
        }
        let there = outside || (v.first_person_body && v.body_transparency < 0.995);
        ids.0.iter().for_each(|e| show(e, there && !hidden && p.state != MoveState::Dead));
        rig.in_the_way().into_iter().for_each(|e| show(e, outside));
    }
    if let Ok(mut t) = wing.single_mut() {
        // From outside the runner's own rig carries the wing.
        let on = p.state == MoveState::Glide && player.loadout.back == BackGear::Glider && !hidden && !outside;
        ids.1.iter().for_each(|e| show(e, on));
        t.translation = feet + Vec3::Y * 2.42 - back * 0.10;
        // Level, whatever the turn: a tilting wing reads as a tilting horizon.
        t.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, (p.vel.y * 0.03).clamp(-0.35, 0.2), 0.0);
    }
}

/// Fade the player's own body and arms as far as the settings say. Everything they
/// are made of belongs to them alone, so nobody else fades along.
pub fn see_through(
    (settings, player): (Res<Settings>, Res<Player>),
    roots: Query<(Entity, Has<OwnBody>), Or<(With<OwnBody>, With<Arm>)>>,
    children: Query<&Children>,
    made_of: Query<&MeshMaterial3d<StandardMaterial>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let (v, outside) = (&settings.visuals, player.seen_from_outside(&settings));
    for (root, is_body) in &roots {
        let gone = if is_body && outside { 0.0 } else if is_body { v.body_transparency } else { v.arms_transparency };
        let alpha = 1.0 - gone;
        for e in children.iter_descendants(root) {
            let Ok(h) = made_of.get(e) else { continue };
            if mats.get(&h.0).is_some_and(|m| (m.base_color.alpha() - alpha).abs() > 0.002)
                && let Some(mut m) = mats.get_mut(&h.0)
            {
                m.base_color.set_alpha(alpha);
                m.alpha_mode = if alpha > 0.998 { AlphaMode::Opaque } else { AlphaMode::Blend };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::harness::Game;

    #[test]
    fn the_own_body_never_gets_in_front_of_the_eyes() {
        // A neck ahead of and above the eyes is brought back; one that is well
        // behind and below them already only follows sideways.
        for (eye, neck, back) in [
            (Vec3::new(0.0, 0.9, 0.0), Vec3::new(0.3, 1.3, -0.4), 0.14),
            (Vec3::new(0.1, 1.6, 0.0), Vec3::new(0.0, 1.57, 0.0), 0.14),
            (Vec3::new(0.0, 1.6, -0.1), Vec3::new(-0.2, 1.1, 0.5), 0.02),
        ] {
            let n = neck + hang(eye, neck, back, 0.0);
            assert!((n.x - eye.x).abs() < 1e-5 && n.y <= eye.y - 0.129 && n.z >= eye.z + 0.129, "{n} for eyes at {eye}");
            assert!(hang(eye, neck, back, 0.0).z >= back && hang(eye, neck, back, 1.0).z > hang(eye, neck, back, 0.0).z + 0.1);
        }
    }

    /// Alphas of every material on the own body, or on the arms.
    fn alphas(g: &mut Game, body: bool) -> Vec<f32> {
        let w = g.app.world_mut();
        let roots: Vec<Entity> = if body { w.query_filtered::<Entity, With<OwnBody>>().iter(w).collect() } else { w.query_filtered::<Entity, With<Arm>>().iter(w).collect() };
        let mut stack = roots;
        let mut out = vec![];
        while let Some(e) = stack.pop() {
            stack.extend(w.get::<Children>(e).into_iter().flat_map(|c| c.iter()));
            if let Some(m) = w.get::<MeshMaterial3d<StandardMaterial>>(e) {
                out.push(w.resource::<Assets<StandardMaterial>>().get(&m.0).unwrap().base_color.alpha());
            }
        }
        out
    }

    fn shown(g: &mut Game) -> (bool, bool, bool) {
        let w = g.app.world_mut();
        let (e, rig) = w.query_filtered::<(Entity, &Rig), With<OwnBody>>().single(w).unwrap();
        let head = rig.in_the_way()[0];
        let seen = |w: &World, e| *w.get::<Visibility>(e).unwrap() != Visibility::Hidden;
        let arm = w.query_filtered::<Entity, With<Arm>>().iter(w).next().unwrap();
        (seen(w, e), seen(w, head), seen(w, arm))
    }

    #[test]
    fn body_and_arms_fade_by_themselves() {
        let mut g = Game::playing();
        g.frames(3);
        assert!(alphas(&mut g, true).len() > 40 && alphas(&mut g, false).len() > 30);
        assert!(alphas(&mut g, true).iter().chain(&alphas(&mut g, false)).all(|a| *a == 1.0));
        let set = |g: &mut Game, f: fn(&mut crate::settings::Visuals)| {
            f(&mut g.app.world_mut().resource_mut::<Settings>().visuals);
            g.frames(3);
        };
        set(&mut g, |v| v.body_transparency = 0.6);
        assert!(alphas(&mut g, true).iter().all(|a| (*a - 0.4).abs() < 0.01));
        assert!(alphas(&mut g, false).iter().all(|a| *a == 1.0));
        set(&mut g, |v| (v.body_transparency, v.arms_transparency) = (0.0, 0.3));
        assert!(alphas(&mut g, true).iter().all(|a| *a == 1.0) && alphas(&mut g, false).iter().all(|a| (*a - 0.7).abs() < 0.01));
        // New gear fades like the rest.
        g.app.world_mut().resource_mut::<Profile>().data.loadout.left = LeftGear::Pulse;
        g.frames(3);
        assert!(alphas(&mut g, false).iter().all(|a| (*a - 0.7).abs() < 0.01));
    }

    #[test]
    fn head_and_arms_only_show_seen_from_outside() {
        let mut g = Game::playing();
        g.frames(3);
        assert_eq!(shown(&mut g), (true, false, true), "from inside: body, no head, own hands");
        g.tap(KeyCode::F5);
        g.frames(2);
        assert_eq!(shown(&mut g), (true, true, false), "from outside: all of the runner, no floating hands");
        g.tap(KeyCode::F5);
        g.app.world_mut().resource_mut::<Settings>().visuals.first_person_body = false;
        g.frames(2);
        assert_eq!(shown(&mut g), (false, false, true));
        g.app.world_mut().resource_mut::<Settings>().visuals.arms_transparency = 1.0;
        g.frames(2);
        assert_eq!(shown(&mut g), (false, false, false));
    }
}
