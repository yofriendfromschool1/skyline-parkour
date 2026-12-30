//! First-person hands, gloves, arm gear and legs. Everything is assembled from
//! primitives and moved by code.

use crate::args::Args;
use crate::player::{MainCamera, Player};
use crate::profile::Profile;
use crate::rig::{self, Dress, Drive, Rig, RigInput, RigMeshes, Skin};
use crate::settings::Settings;
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use crate::models::{self, Form, Layer, Paint, Piece};
use crate::rays::NotForRays;
use crate::bones::{self, Bone};
use crate::flesh::Part;
use crate::sculpt::chamfered;
use bevy::camera::visibility::NoFrustumCulling;
use bevy::mesh::skinning::SkinnedMesh;
use crate::veil::{Veil, Veiled, cover};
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
    /// How far the fingers are closed: 0 loose, 1 a fist, below that flat.
    grip: f32,
    /// Wrist, knuckles, middle joints, thumb.
    joints: [Entity; 4],
}

impl Arm {
    /// From behind the elbow to beyond the fingers, as the camera sees it.
    pub fn reach(&self) -> (Vec3, Vec3) {
        let way = (self.hand - self.elbow).normalize_or(Vec3::NEG_Z);
        (self.elbow - way * 0.30, self.hand + way * 0.26)
    }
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
    /// The sword: its light and its core.
    blade: [Handle<Mesh>; 2],
    /// Glow of the left gear, flashed on discharge.
    pub glow: Handle<StandardMaterial>,
    /// Lights that tell something: charges left, a target in reach, coils filling up.
    pips: [Handle<StandardMaterial>; 3],
    lock: Handle<StandardMaterial>,
    coils: [Handle<StandardMaterial>; 5],
    edge: Handle<StandardMaterial>,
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
        cube: meshes.add(chamfered(0.07)),
        ball: meshes.add(Sphere::new(0.5).mesh().uv(28, 18)),
        rod: meshes.add(models::rod()),
        pill: meshes.add(Capsule3d::new(0.5, 1.0).mesh().longitudes(16).latitudes(8).build()),
        ring: meshes.add(Torus { minor_radius: 0.09, major_radius: 0.5 }.mesh().minor_resolution(8).major_resolution(24)),
        cone: meshes.add(Cone { radius: 0.5, height: 1.0 }.mesh().resolution(16)),
        blade: {
            let (light, core) = models::blade();
            [meshes.add(light), meshes.add(core)]
        },
        glow: mats.add(StandardMaterial::default()),
        pips: std::array::from_fn(|_| mats.add(StandardMaterial::default())),
        lock: mats.add(StandardMaterial::default()),
        coils: std::array::from_fn(|_| mats.add(StandardMaterial::default())),
        edge: mats.add(StandardMaterial { base_color: Color::srgba(0.45, 0.30, 1.0, 0.42), emissive: LinearRgba::rgb(0.35, 0.20, 1.0) * 5.0, alpha_mode: AlphaMode::Add, perceptual_roughness: 0.1, ..default() }),
    };
    if let Ok(cam) = camera.single() {
        for side in [-1.0, 1.0] {
            let arm = commands
                .spawn((
                    Transform::default(),
                    Visibility::default(),
                ))
                .id();
            let mut joint = |parent: Entity, at: Vec3| {
                let e = commands.spawn((Transform::from_translation(Vec3::new(at.x * side, at.y, at.z)), Visibility::default())).id();
                crate::safe_cmd::try_add_child(&mut commands, parent, e);
                e
            };
            let wrist = joint(arm, Vec3::Y * models::WRIST);
            let knuckles = joint(wrist, bones::KNUCKLES);
            let joints = [wrist, knuckles, joint(knuckles, bones::MIDDLES - bones::KNUCKLES), joint(wrist, bones::THUMB)];
            commands.entity(arm).try_insert(Arm { side, hand: Vec3::new(side * 0.3, -0.6, -0.3), elbow: Vec3::new(side * 0.4, -0.8, 0.0), kick: 0.0, kick_v: 0.0, grip: 0.1, joints });
            crate::safe_cmd::try_add_child(&mut commands, cam, arm);
        }
    }
    let body = rig::spawn(&mut commands, &rig_meshes, &mut mats, Skin::Own(rig::accent(0)));
    commands.entity(body).try_insert((OwnBody, rig::Dress::default()));
    let mut canvas = StandardMaterial { base_color: Color::srgb(0.92, 0.34, 0.08), perceptual_roughness: 0.72, double_sided: true, cull_mode: None, ..default() };
    rig_meshes.sailcloth(&mut canvas);
    let (cloth, frame) = rig_meshes.wing();
    let steel = mats.add(StandardMaterial { base_color: Color::srgb(0.42, 0.44, 0.47), perceptual_roughness: 0.32, metallic: 0.9, ..default() });
    commands.spawn((Canopy, Mesh3d(cloth), MeshMaterial3d(mats.add(canvas)), Transform::default(), Visibility::Hidden)).with_child((Mesh3d(frame), MeshMaterial3d(steel), Transform::default()));
    commands.insert_resource(parts);
}

fn paint(c: [f32; 3]) -> Color {
    Color::linear_rgb(c[0], c[1], c[2])
}

/// Dress both arms for the current loadout.
pub fn dress(
    mut commands: Commands,
    player: Res<Player>,
    profile: Res<Profile>,
    (parts, rig_meshes): (Res<Parts>, Res<RigMeshes>),
    arms: Query<(Entity, &Arm)>,
    old: Query<Entity, With<Dressing>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut worn: Local<Option<(Loadout, shared::GameMode, shared::loadout::RebornLoadout)>>,
) {
    // What is really worn: a trial may have taken some of it off, or lent something.
    let l = player.loadout;
    let reborn = player.sim.is_reborn();
    let rl = player.sim.reborn_loadout;
    let level = profile.data.gear_level();
    let key = (l, player.sim.mode, rl);
    if *worn == Some(key) || arms.is_empty() {
        return;
    }
    *worn = Some(key);
    for e in &old {
        // Those in a frame of tools go with it.
        commands.entity(e).try_despawn();
    }
    let ls = skin(l.left_skin);
    let (r_base, r_trim, r_glow) = if reborn {
        use shared::loadout::RebornPrimary;
        match rl.primary {
            RebornPrimary::YankGrappler => ([0.14, 0.16, 0.19], [0.46, 0.50, 0.56], [0.08, 0.86, 1.0]),
            RebornPrimary::SwingGrappler => ([0.08, 0.09, 0.11], [0.88, 0.24, 0.12], [1.0, 0.34, 0.14]),
            RebornPrimary::LaunchRail => ([0.12, 0.14, 0.18], [0.58, 0.64, 0.72], [0.06, 0.90, 1.0]),
            RebornPrimary::SpringHook => ([0.10, 0.15, 0.26], [0.44, 0.52, 0.64], [0.22, 0.64, 1.0]),
        }
    } else {
        (ls.base, ls.trim, ls.glow)
    };
    if let Some(mut g) = mats.get_mut(&parts.glow) {
        *g = StandardMaterial { base_color: paint(r_glow), emissive: LinearRgba::rgb(r_glow[0], r_glow[1], r_glow[2]) * 3.0, ..default() };
    }
    let mut mat = |c: Color, rough: f32, metal: f32| {
        mats.add(StandardMaterial { base_color: c, perceptual_roughness: rough, metallic: metal, reflectance: 0.45, ..default() })
    };
    let grip = mat(Color::srgb(0.07, 0.075, 0.085), 0.93, 0.0);
    let tape = mat(Color::srgb(0.86, 0.83, 0.76), 0.92, 0.0);
    let steel = mat(Color::srgb(0.42, 0.44, 0.47), 0.32, 0.9);
    let dark = mat(Color::srgb(0.055, 0.06, 0.07), 0.5, 0.3);
    let look = models::finish(&l);
    let fabric = mat(paint(look.base), look.rough, look.metal);
    let trim = mat(paint(look.trim), 0.38, 0.35);
    let rail_base = mat(paint(r_base), 0.32, 0.62);
    let rail_trim = mat(paint(r_trim), 0.28, 0.80);
    let shine = LinearRgba::rgb(look.glow[0], look.glow[1], look.glow[2]);
    let lit = mats.add(StandardMaterial { base_color: paint(look.glow), emissive: shine * look.light, ..default() });
    if let Some(mut m) = mats.get_mut(&fabric) {
        m.emissive = shine * look.wash;
        rig_meshes.woven(&mut m, look.metal);
    }
    if let Some(mut m) = mats.get_mut(&tape) {
        rig_meshes.woven(&mut m, 0.0);
    }
    // Copies: one's own arms can fade.
    let [sleeve, skin_tone] = [Part::Sleeve, Part::Hand].map(|p| {
        let m = mats.get(&rig_meshes.material(p)).cloned().unwrap_or_default();
        mats.add(m)
    });
    for h in [&dark, &rail_base] {
        if let Some(mut m) = mats.get_mut(h) {
            rig_meshes.fibre(&mut m);
        }
    }
    for (e, _) in &arms {
        commands.entity(e).try_insert(crate::rig::Shimmer { lit: lit.clone(), wash: fabric.clone(), cycle: if l.glove.takes_cycle() { l.cycle } else { 0 }, light: look.light, washed: look.wash });
    }
    let glow = &parts.glow;
    let glowing = |mats: &mut Assets<StandardMaterial>, c: [f32; 3], k: f32| mats.add(StandardMaterial { base_color: paint(c), emissive: LinearRgba::rgb(c[0], c[1], c[2]) * k, ..default() });
    let violet = glowing(&mut mats, crate::kit_fx::PHASE, 6.0);
    let can = glowing(&mut mats, [0.10, 0.75, 0.30], 0.25);

    for (arm, a) in &arms {
        let s = a.side;
        let [wrist, knuckles, middles, thumb] = a.joints;
        // Skins know the bones of a whole body; here all but the fingers are the wrist.
        let skeleton: Vec<Entity> = bones::ALL
            .iter()
            .map(|b| match b {
                Bone::FingL | Bone::FingR => knuckles,
                Bone::TipsL | Bone::TipsR => middles,
                Bone::ThumbL | Bone::ThumbR => thumb,
                _ => wrist,
            })
            .collect();
        let mut pull_on = |p: Part, c: &Handle<StandardMaterial>| {
            let (mesh, binds) = rig_meshes.own_arm(p, s > 0.0);
            let e = commands.spawn((Dressing, Mesh3d(mesh), MeshMaterial3d(c.clone()), SkinnedMesh { inverse_bindposes: binds, joints: skeleton.clone() }, NoFrustumCulling, Transform::IDENTITY, NotShadowCaster, NotForRays)).id();
            crate::safe_cmd::try_add_child(&mut commands, arm, e);
        };
        pull_on(Part::Sleeve, &sleeve);
        let paint_of = |p: Paint| match p {
            Paint::Base => &fabric,
            Paint::Trim => &trim,
            Paint::Glow => &lit,
            Paint::Dark => &dark,
            Paint::Steel => &steel,
            Paint::Pip(_) | Paint::Lock | Paint::Coil(_) => &lit,
        };
        for (p, layer) in models::layers(l.glove, level, s > 0.0) {
            let mat = match layer {
                Layer::Skin => &skin_tone,
                Layer::Tape => &tape,
                Layer::Paint(Paint::Dark) if p == Part::Grip => &grip,
                Layer::Paint(p) => paint_of(p),
            };
            pull_on(p, mat);
        }
        let mut put = |parent: Entity, form: Form, c: &Handle<StandardMaterial>, t: Transform| {
            let e = commands.spawn((Dressing, Mesh3d(parts.form(form).clone()), MeshMaterial3d(c.clone()), t, NotShadowCaster, NotForRays)).id();
            crate::safe_cmd::try_add_child(&mut commands, parent, e);
        };
        if !l.glove.is_tool() {
            for p in models::glove(l.glove, level) {
                // Mirrored for the other hand, so the thumb side stays the thumb side.
                let mut tf = p.tf;
                tf.translation.x *= s;
                if tf.translation.y > 0.094 {
                    tf.translation -= bones::KNUCKLES;
                    put(knuckles, p.form, paint_of(p.paint), tf);
                } else {
                    put(wrist, p.form, paint_of(p.paint), tf);
                }
            }
        }
        // Tools sit in a frame of their own, for they were measured on a thicker arm.
        let snug = Transform::from_xyz(0.0, models::WRIST * (1.0 - models::SNUG), 0.0).with_scale(Vec3::splat(models::SNUG));
        if s > 0.0 {
            for p in models::right_tool(l.glove) {
                let on_hand = l.glove == Glove::CyberArm && p.tf.translation.y > 0.150;
                if on_hand {
                    put(wrist, p.form, paint_of(p.paint), Transform::from_xyz(0.0, 0.0, -0.006).with_scale(Vec3::new(0.86, 0.92, 0.80)) * Transform::from_xyz(0.0, -models::WRIST, 0.0) * p.tf);
                } else {
                    put(arm, p.form, paint_of(p.paint), snug * p.tf);
                }
            }
        }
        let tools = commands.spawn((Dressing, snug, Visibility::default())).id();
        crate::safe_cmd::try_add_child(&mut commands, arm, tools);
        if s < 0.0 {
            // Left-arm gear on top of the forearm (distinct Reborn vs Legacy hardware!).
            let pieces = if reborn {
                models::reborn_left_tool(rl.primary, rl.primary_tier())
            } else {
                models::left_tool(l.left)
            };
            for Piece { form, paint, tf } in pieces {
                let m = match paint {
                    Paint::Base => &rail_base,
                    Paint::Trim => &rail_trim,
                    Paint::Glow => glow,
                    Paint::Dark => &dark,
                    Paint::Steel => &steel,
                    Paint::Pip(k) => &parts.pips[k as usize % 3],
                    Paint::Lock => &parts.lock,
                    Paint::Coil(k) => &parts.coils[k as usize % 5],
                };
                let e = commands.spawn((Dressing, Mesh3d(parts.form(form).clone()), MeshMaterial3d(m.clone()), tf, NotShadowCaster, NotForRays)).id();
                // Everything of the axe but its straps goes with it.
                if !reborn && l.left == LeftGear::IceAxe && paint != Paint::Dark {
                    commands.entity(e).try_insert(Moving::Strapped);
                }
                crate::safe_cmd::try_add_child(&mut commands, tools, e);
            }
        }
        let mut hidden = |what: Moving, tf: Transform, bits: &[(&Handle<Mesh>, &Handle<StandardMaterial>, Transform)]| {
            let e = commands.spawn((Dressing, what, tf, Visibility::Hidden)).id();
            crate::safe_cmd::try_add_child(&mut commands, arm, e);
            for (m, c, t) in bits {
                let bit = commands.spawn((Mesh3d((*m).clone()), MeshMaterial3d((*c).clone()), *t, NotShadowCaster, NotForRays)).id();
                crate::safe_cmd::try_add_child(&mut commands, e, bit);
            }
        };
        let bit = |x: f32, y: f32, z: f32, sx: f32, sy: f32, sz: f32| Transform::from_xyz(x, y, z).with_scale(Vec3::new(sx, sy, sz));
        if s > 0.0 && l.back == BackGear::Sword {
            // Out of the fist, along the way it points.
            let across = Transform::from_xyz(0.0, 0.225, -0.030).with_rotation(Quat::from_euler(EulerRot::XYZ, -0.25, 0.0, 0.55));
            hidden(Moving::Blade, across, &[
                (&parts.rod, &dark, bit(0.0, -0.015, 0.0, 0.025, 0.150, 0.025)),
                (&parts.rod, &steel, bit(0.0, -0.092, 0.0, 0.030, 0.018, 0.030)),
                (&parts.rod, &trim, bit(0.0, -0.045, 0.0, 0.028, 0.006, 0.028)),
                (&parts.rod, &trim, bit(0.0, 0.015, 0.0, 0.028, 0.006, 0.028)),
                (&parts.cube, &steel, bit(0.0, 0.064, 0.0, 0.050, 0.016, 0.026)),
                (&parts.cube, &trim, bit(-0.036, 0.074, 0.0, 0.032, 0.012, 0.018)),
                (&parts.cube, &trim, bit(0.036, 0.074, 0.0, 0.032, 0.012, 0.018)),
                (&parts.ball, &violet, bit(0.0, 0.066, 0.012, 0.014, 0.014, 0.010)),
                (&parts.blade[0], &parts.edge, Transform::IDENTITY),
                (&parts.blade[1], &violet, Transform::IDENTITY),
            ]);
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
        let want_reborn_grappler = reborn && matches!(rl.primary, shared::loadout::RebornPrimary::YankGrappler | shared::loadout::RebornPrimary::SwingGrappler);
        let want_swing_head = reborn && rl.primary == shared::loadout::RebornPrimary::SwingGrappler;
        commands.entity(tools).with_children(|p| {
            if want_reborn_grappler || (!reborn && l.left == LeftGear::Grappler) {
                let tip_y = if want_swing_head { 0.184 } else { 0.174 };
                let tip_z = if want_swing_head { 0.098 } else { 0.082 };
                p.spawn((Dressing, Moving::HookTip, Transform::from_xyz(0.0, tip_y, tip_z), Visibility::default())).with_children(|p| {
                    p.spawn((Mesh3d(parts.cone.clone()), MeshMaterial3d(steel.clone()), Transform::from_xyz(0.0, 0.022, 0.0).with_scale(Vec3::new(0.024, 0.050, 0.024)), NotShadowCaster, NotForRays));
                    if want_swing_head {
                        for x in [-1.0f32, 1.0] {
                            let t = Transform::from_xyz(x * 0.020, 0.018, 0.0)
                                .with_rotation(Quat::from_rotation_z(-x * 0.58))
                                .with_scale(Vec3::new(0.008, 0.054, 0.010));
                            p.spawn((Mesh3d(parts.cube.clone()), MeshMaterial3d(rail_trim.clone()), t, NotShadowCaster, NotForRays));
                            let barb = Transform::from_xyz(x * 0.028, 0.038, 0.002)
                                .with_rotation(Quat::from_rotation_z(-x * 1.08))
                                .with_scale(Vec3::new(0.005, 0.032, 0.007));
                            p.spawn((Mesh3d(parts.cube.clone()), MeshMaterial3d(glow.clone()), barb, NotShadowCaster, NotForRays));
                        }
                    } else {
                        for k in 0..3 {
                            let a = k as f32 / 3.0 * TAU;
                            let t = Transform::from_xyz(a.cos() * 0.015, 0.012, a.sin() * 0.015)
                                .with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(-0.72))
                                .with_scale(Vec3::new(0.007, 0.038, 0.009));
                            p.spawn((Mesh3d(parts.cube.clone()), MeshMaterial3d(rail_trim.clone()), t, NotShadowCaster, NotForRays));
                        }
                    }
                });
                p.spawn((Dressing, Moving::Drum, Transform::from_xyz(0.0, -0.074, 0.090), Visibility::default())).with_children(|p| {
                    let across = |x: f32, w: f32, d: f32| Transform::from_xyz(x, 0.0, 0.0).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(d, w, d));
                    p.spawn((Mesh3d(parts.rod.clone()), MeshMaterial3d(steel.clone()), across(0.0, 0.052, 0.046), NotShadowCaster, NotForRays));
                    for k in 0..7 {
                        p.spawn((Mesh3d(parts.rod.clone()), MeshMaterial3d(tape.clone()), across(-0.0198 + k as f32 * 0.0066, 0.0060, if k % 2 == 0 { 0.064 } else { 0.061 }), NotShadowCaster, NotForRays));
                    }
                    for k in 0..6 {
                        let a = k as f32 / 6.0 * TAU;
                        let t = Transform::from_xyz(0.0, a.cos() * 0.025, a.sin() * 0.025).with_scale(Vec3::new(0.056, 0.007, 0.007));
                        p.spawn((Mesh3d(parts.cube.clone()), MeshMaterial3d(dark.clone()), t, NotShadowCaster, NotForRays));
                    }
                });
            } else if !reborn && l.left == LeftGear::Clamp {
                for (x, rest) in [(-0.036, 0.0), (0.0, 0.06), (0.036, 0.0)] {
                    p.spawn((Dressing, Moving::Jaw(rest), Transform::from_xyz(x, 0.108, 0.046), Visibility::default())).with_children(|p| {
                        let mut bit = |m: &Handle<StandardMaterial>, y: f32, z: f32, r: f32, sc: Vec3| {
                            p.spawn((Mesh3d(parts.cube.clone()), MeshMaterial3d(m.clone()), Transform::from_xyz(0.0, y, z).with_rotation(Quat::from_rotation_x(r)).with_scale(sc), NotShadowCaster, NotForRays));
                        };
                        bit(&rail_base, 0.055, 0.004, 0.0, Vec3::new(0.022, 0.110, 0.022));
                        bit(&rail_trim, 0.055, 0.017, 0.0, Vec3::new(0.012, 0.100, 0.005));
                        bit(&steel, 0.128, -0.014, -0.62, Vec3::new(0.018, 0.060, 0.018));
                        bit(&steel, 0.150, -0.046, -1.35, Vec3::new(0.012, 0.046, 0.012));
                    });
                }
            }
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
    if let Some((style, a)) = p.vault_pose() {
        let part = |from: f32, to: f32| ((a - from) / (to - from)).clamp(0.0, 1.0);
        return match (style, side < 0.0) {
            // Both hands side by side on the edge, then pressed down and past the hips.
            (VaultMode::Monkey, _) => (v(0.150, -0.34, -0.56).lerp(v(0.27, -0.62, -0.18), part(0.09, 0.26)).lerp(v(0.38, -0.30, -0.52), part(0.28, 0.46)), 34.0),
            // One palm sweeps it aside, from the middle out and back.
            (VaultMode::Speed, true) => (v(0.02, -0.30, -0.60).lerp(v(0.46, -0.40, -0.16), part(0.03, 0.22)).lerp(v(0.36, -0.34, -0.50), part(0.26, 0.44)), 38.0),
            (VaultMode::Speed, false) => (v(0.30, -0.20, -0.44), 24.0),
        };
    }
    match p.state {
        MoveState::Run => {
            let k = (speed / 10.0).clamp(0.0, 1.15);
            (v(0.33 - 0.06 * s * k, -0.33 + 0.09 * s * k + (1.0 - k) * -0.22, -0.52 - 0.14 * s * k), 18.0)
        }
        // Ready stance: gear stays in view without blocking it.
        MoveState::Idle => {
            let breathe = (t * 1.7).sin() * 0.006;
            if side < 0.0 && (p.is_reborn() || loadout.left != LeftGear::None) {
                (v(0.248, -0.250 + breathe, -0.50), 8.0)
            } else {
                (v(0.295, -0.325 + breathe, -0.52), 7.0)
            }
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
        // Swept back along the body, with the elbows just in view.
        MoveState::Dive => {
            let shiver = (t * 29.0).sin() * 0.004 * (-vy / 30.0).clamp(0.0, 1.0);
            (v(0.43, -0.34 + shiver, -0.36), 13.0)
        }
        MoveState::Phase => (if side > 0.0 { v(0.10, -0.06, -0.56) } else { v(0.32, -0.34, -0.42) }, 28.0),
        MoveState::Swing => (if side < 0.0 { v(0.13, -0.10, -0.60) } else { v(0.34, -0.36, -0.42) }, 24.0),
        MoveState::SwingBar => (v(0.24, 0.30, -0.34), 24.0),
        MoveState::Truss => {
            let rung = (phase * 1.15 + if side > 0.0 { PI } else { 0.0 }).sin();
            (v(0.20, 0.04 + 0.22 * rung, -0.36), 24.0)
        }
        MoveState::LedgeHang => (v(0.24, 0.22, -0.34), 24.0),
        MoveState::Dropkick => (v(0.46, -0.36, -0.32), 20.0),
        MoveState::Stagger | MoveState::Dead => (v(0.28, -0.42, -0.46), 12.0),
    }
}

/// How far each hand is closed: round what it holds, flat on what it leans on.
fn grip_of(p: &PlayerSim, side: f32, braced: bool) -> f32 {
    let moving = p.speed() > 5.0;
    if let Some((mode, age)) = p.vault_pose() {
        return match (mode, side < 0.0) {
            (VaultMode::Monkey, _) | (VaultMode::Speed, true) => if age < 0.30 { -0.75 } else { 0.25 },
            _ => 0.30,
        };
    }
    match p.state {
        MoveState::Tether | MoveState::Zipline | MoveState::Glide | MoveState::SwingBar | MoveState::Truss | MoveState::LedgeHang => 1.0,
        MoveState::AxeHang => if side < 0.0 { 1.0 } else { -0.30 },
        MoveState::Swing => if side < 0.0 { 0.85 } else { 0.25 },
        MoveState::Phase => if side > 0.0 { 1.0 } else { 0.30 },
        MoveState::WallClimb => 0.10,
        MoveState::Mantle => -0.45,
        MoveState::Dive => -0.45,
        MoveState::Skydive | MoveState::Wingsuit => -0.35,
        MoveState::Roll | MoveState::Downshift => 0.60,
        MoveState::Slide => if side < 0.0 { -0.40 } else { 0.30 },
        _ if braced => -0.55,
        MoveState::Run if moving => 0.42,
        MoveState::Air | MoveState::Boost => 0.12,
        _ => 0.16,
    }
}

/// What a closed hand holds, in the frame of its arm.
const FIST: Vec3 = Vec3::new(0.0, models::WRIST + 0.084, -0.030);

pub fn animate(
    player: Res<Player>,
    parts: Res<Parts>,
    (args, settings, near): (Res<Args>, Res<Settings>, Option<Res<crate::hud::Sensed>>),
    cam: Query<&Transform, (With<MainCamera>, Without<Arm>, Without<Moving>)>,
    mut q: Query<(&mut Arm, &mut Transform, &mut Visibility), Without<Moving>>,
    mut moving: Query<(&Moving, &mut Transform, &mut Visibility), Without<Arm>>,
    mut joints: Query<&mut Transform, (Without<Moving>, Without<Arm>, Without<MainCamera>)>,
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
    let hue = if p.is_reborn() {
        use shared::loadout::RebornPrimary;
        match p.reborn_loadout.primary {
            RebornPrimary::YankGrappler if p.reborn_loadout.yank_tier >= 3 => [1.0, 0.72, 0.16],
            RebornPrimary::YankGrappler => [0.08, 0.88, 1.0],
            RebornPrimary::SwingGrappler => [1.0, 0.34, 0.14],
            RebornPrimary::LaunchRail => [0.06, 0.90, 1.0],
            RebornPrimary::SpringHook => [0.22, 0.64, 1.0],
        }
    } else {
        skin(player.loadout.left_skin).glow
    };
    if let Some(mut m) = mats.get_mut(&parts.glow) {
        // Idle hum, brighter while gripping, white-hot on discharge.
        let k = 2.2 + (time.elapsed_secs() * 3.0).sin() * 0.3 + if holding { 3.0 } else { 0.0 } + *flash * 22.0 - p.left_cooldown() * 1.6;
        m.emissive = LinearRgba::rgb(hue[0] + *flash * 0.4, hue[1] + *flash * 0.4, hue[2] + *flash * 0.4) * k.max(0.3);
    }
    // Charges, a target, coils: on the tools themselves.
    let mut light = |h: &Handle<StandardMaterial>, c: [f32; 3], k: f32| {
        let (e, b) = (LinearRgba::rgb(c[0], c[1], c[2]) * k, Color::linear_rgb(c[0] * 0.25, c[1] * 0.25, c[2] * 0.25));
        // Touching a material sends it to the graphics card again.
        if mats.get(h).is_some_and(|m| (m.emissive.red - e.red).abs() + (m.emissive.green - e.green).abs() + (m.emissive.blue - e.blue).abs() > 0.02)
            && let Some(mut m) = mats.get_mut(h)
        {
            (m.emissive, m.base_color) = (e, b);
        }
    };
    let left = if p.is_reborn() {
        p.reborn_air_charges_left().0
    } else {
        match player.loadout.left {
            LeftGear::Grappler => p.grapple_air_ammo,
            LeftGear::Pulse => p.pulse_charges(&player.tune).0,
            LeftGear::IceAxe => p.axe_ammo,
            LeftGear::Redirector => p.pierce_ready as u8,
            _ => 0,
        }
    };
    for (k, h) in parts.pips.iter().enumerate() {
        light(h, hue, if (k as u8) < left { 6.0 + *flash * 8.0 } else { 0.0 });
    }
    let seen = near.as_ref().is_some_and(|n| n.0.target.is_some() || n.0.anchor.is_some());
    light(&parts.lock, if seen { [0.15, 1.0, 0.35] } else { [1.0, 0.12, 0.05] }, if seen { 9.0 + (time.elapsed_secs() * 14.0).sin() * 2.5 } else { 1.6 });
    let full = 1.0 - p.left_cooldown();
    for (k, h) in parts.coils.iter().enumerate() {
        // Filling from the elbow up; full, a pulse runs along them.
        let run = (time.elapsed_secs() * 5.0 - k as f32 * 0.9).sin().max(0.0).powi(3);
        let on = ((full * 5.0 - k as f32).clamp(0.0, 1.0)).powi(2);
        light(h, hue, on * (2.0 + run * 3.5 + if holding { 5.0 } else { 0.0 }) + *flash * 16.0);
    }
    if p.state == MoveState::Phase || *drawn > 0.0 {
        light(&parts.edge, crate::kit_fx::PHASE, 4.0 + (time.elapsed_secs() * 41.0).sin() * 1.2 + (time.elapsed_secs() * 17.0).sin());
    }
    // The wall in camera space, for bracing hands.
    let wall = p.wall_normal().map(|n| cam.rotation.inverse() * (-n * (p.capsule().radius + 0.02)));
    let hidden = !args.views.is_empty() || args.follow > 0 || player.seen_from_outside(&settings) || settings.visuals.arms_transparency > 0.995 || p.scoped;
    let mut arms = [Transform::IDENTITY; 2];
    for (mut a, mut t, mut vis) in &mut q {
        *vis = if hidden { Visibility::Hidden } else { Visibility::Inherited };
        let (mut goal, mut rate) = hand_pose(p, &player.loadout, a.side, *phase, wall);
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
        // Fingers close and open a little after the arm.
        let braced = wall.is_some() && matches!(p.state, MoveState::WallrunL | MoveState::WallrunR | MoveState::MagHang | MoveState::WallSlide | MoveState::Dropdown);
        let held = (a.side < 0.0 && *sip > 0.0) || (a.side > 0.0 && *drawn > 0.0);
        let want = if held { 1.0 } else { grip_of(p, a.side, braced) };
        a.grip += (want - a.grip) * (1.0 - (-16.0 * dt).exp());
        let g = a.grip;
        let close = g.max(0.0);
        let turns = [
            // The hand gives a little against what it leans on.
            Quat::from_rotation_x((-g).max(0.0) * 0.45),
            Quat::from_rotation_x(-g * if g > 0.0 { 1.15 } else { 0.55 }),
            Quat::from_rotation_x(-g * if g > 0.0 { 1.20 } else { 1.0 }),
            Quat::from_rotation_y(-a.side * 0.75 * close) * Quat::from_rotation_x(-0.35 * close),
        ];
        for (e, turn) in a.joints.into_iter().zip(turns) {
            if let Ok(mut j) = joints.get_mut(e) {
                j.rotation = turn;
            }
        }
        // Off a wall the whole body whips round: the arms are flung with it.
        let spin = p.spin();
        if spin != 0.0 {
            let k = (spin.abs() / TAU * PI).sin() * spin.signum();
            // Moved more than turned, and low: turned far, the end of the sleeve
            // would swing into view.
            t.translation += Vec3::new(-k * 0.20, -0.05 * k.abs(), 0.02 * k.abs());
            t.rotation = Quat::from_rotation_y(k * 0.30) * Quat::from_rotation_z(k * 0.55) * t.rotation;
        }
        arms[(a.side > 0.0) as usize] = *t;
    }
    let want = if holding { 1.0 } else { 0.0 };
    *grab += (want - *grab) * (1.0 - (-18.0 * dt).exp());
    for (m, mut t, mut vis) in &mut moving {
        match m {
            Moving::Jaw(rest) => t.rotation = Quat::from_rotation_x(0.32 + rest - *grab * 0.62),
            Moving::Drum => {
                if p.cable().is_some() {
                    t.rotate_local_x(dt * 26.0);
                }
            }
            Moving::HookTip => {
                vis.set_if_neq(if p.cable().is_some() { Visibility::Hidden } else { Visibility::Inherited });
            }
            Moving::Strapped => {
                vis.set_if_neq(if p.state == MoveState::AxeHang { Visibility::Hidden } else { Visibility::Inherited });
            }
            Moving::Bar => {
                // From one fist to the other, wherever they are.
                let [left, right] = arms;
                let across = right.compute_affine().inverse().transform_point3(left * FIST) - FIST;
                *t = Transform::from_translation(FIST).with_rotation(Quat::from_rotation_arc(Vec3::Y, across.normalize_or(Vec3::NEG_X)));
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
        // While its gear is being chosen, a hand is held up to be seen.
        let held_out = match player.showroom.as_ref().and_then(|s| s.slot) {
            Some(crate::loadout_ui::Slot::RightArm) => 1.0,
            Some(crate::loadout_ui::Slot::LeftArm) => -1.0,
            _ => 0.0,
        };
        d.0 = RigInput { state: p.state, vel: p.vel, yaw: player.yaw, pitch: if outside { player.pitch } else { 0.0 }, since: p.state_t, spin: p.spin(), riding: p.deck.is_some(), vault: p.vault_pose(), show: held_out };
        let level = profile.data.gear_level();
        let want_reborn = p.is_reborn().then_some(p.reborn_loadout);
        if dress.loadout != player.loadout || dress.level != level || dress.reborn != want_reborn {
            (dress.loadout, dress.level, dress.reborn) = (player.loadout, level, want_reborn);
        }
        let there = outside || (v.first_person_body && v.body_transparency < 0.995);
        ids.0.iter().for_each(|e| show(e, there && !hidden && p.state != MoveState::Dead));
        rig.in_the_way().into_iter().for_each(|(e, outer)| show(e, outer == outside));
    }
    if let Ok(mut t) = wing.single_mut() {
        // From outside the runner's own rig carries the wing.
        let on = p.state == MoveState::Glide && player.loadout.back == BackGear::Glider && !hidden && !outside;
        ids.1.iter().for_each(|e| show(e, on));
        t.translation = feet + Vec3::Y * 2.42 - back * 0.10;
        // Level, whatever the turn: a tilting wing reads as a tilting horizon.
        t.rotation = Quat::from_euler(EulerRot::YXZ, player.yaw, (p.vel.y * 0.03).clamp(-0.35, 0.2), 0.0);
        t.scale = models::unfold(p.state_t);
    }
}

/// Mark of everything on the floating hands, for shaders: the roughness of a clear coat
/// that is not there. Rays and reflections treat the hands differently from the city; see
/// `HAND` in `rays.wesl`.
pub const HAND: f32 = 0.1;

/// Fade the player's own body and arms as far as the settings say. Everything they
/// are made of belongs to them alone, so nobody else fades along.
pub fn see_through(
    mut commands: Commands,
    (settings, player): (Res<Settings>, Res<Player>),
    roots: Query<(Entity, Has<OwnBody>), Or<(With<OwnBody>, With<Arm>)>>,
    children: Query<&Children>,
    made_of: Query<(&MeshMaterial3d<StandardMaterial>, &Mesh3d, Option<&SkinnedMesh>), Without<crate::rig::Stiff>>,
    veiled: Query<(Entity, &ChildOf), With<Veiled>>,
    (mut mats, mut veils): (ResMut<Assets<StandardMaterial>>, ResMut<Assets<Veil>>),
    mut veil: Local<Option<Handle<Veil>>>,
) {
    let veil = veil.get_or_insert_with(|| veils.add(Veil::default())).clone();
    let covered: std::collections::HashMap<Entity, Entity> = veiled.iter().map(|(e, p)| (p.parent(), e)).collect();
    let (v, outside) = (&settings.visuals, player.seen_from_outside(&settings));
    for (root, is_body) in &roots {
        let gone = if is_body && outside { 0.0 } else if is_body { v.body_transparency } else { v.arms_transparency };
        let alpha = 1.0 - gone;
        for e in children.iter_descendants(root) {
            let Ok((h, mesh, skinned)) = made_of.get(e) else { continue };
            if !is_body && mats.get(&h.0).is_some_and(|m| m.clearcoat_perceptual_roughness != HAND)
                && let Some(mut m) = mats.get_mut(&h.0)
            {
                m.clearcoat_perceptual_roughness = HAND;
            }
            // Only the nearest layer of something half there is ever seen.
            let solid = mats.get(&h.0).is_some_and(|m| m.alpha_mode != AlphaMode::Add);
            match (solid && (0.002..0.998).contains(&alpha), covered.get(&e)) {
                (true, None) => cover(&mut commands, e, &mesh.0, skinned, &veil),
                (false, Some(double)) => commands.entity(*double).try_despawn(),
                _ => {}
            }
            // What is only light stays as it is.
            if mats.get(&h.0).is_some_and(|m| m.alpha_mode != AlphaMode::Add && (m.base_color.alpha() - alpha).abs() > 0.002)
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
            if w.get::<crate::rig::Stiff>(e).is_none()
                && let Some(m) = w.get::<MeshMaterial3d<StandardMaterial>>(e)
            {
                out.push(w.resource::<Assets<StandardMaterial>>().get(&m.0).unwrap().base_color.alpha());
            }
        }
        out
    }

    fn shown(g: &mut Game) -> (bool, bool, bool) {
        let w = g.app.world_mut();
        let (e, rig) = w.query_filtered::<(Entity, &Rig), With<OwnBody>>().single(w).unwrap();
        let head = rig.in_the_way()[0].0;
        let seen = |w: &World, e| *w.get::<Visibility>(e).unwrap() != Visibility::Hidden;
        let arm = w.query_filtered::<Entity, With<Arm>>().iter(w).next().unwrap();
        (seen(w, e), seen(w, head), seen(w, arm))
    }

    #[test]
    fn body_and_arms_fade_by_themselves() {
        let mut g = Game::playing();
        g.frames(3);
        assert!(alphas(&mut g, true).len() > 14 && alphas(&mut g, false).len() > 5);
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

    /// Every mesh that is half there has one double that hides what is behind it, and
    /// solid ones have none, through any number of changes.
    #[test]
    fn half_there_means_one_layer() {
        let mut g = Game::playing();
        g.app.world_mut().resource_mut::<Profile>().data.sandbox = true;
        let count = |g: &mut Game| {
            let w = g.app.world_mut();
            let doubles: Vec<Entity> = w.query_filtered::<&ChildOf, With<Veiled>>().iter(w).map(|c| c.parent()).collect();
            let mut each = doubles.clone();
            each.sort();
            each.dedup();
            assert_eq!(each.len(), doubles.len(), "two doubles for one mesh");
            doubles.len()
        };
        // Meshes of the arms that are more than light.
        let solid = |g: &mut Game| {
            let w = g.app.world_mut();
            let mut stack: Vec<Entity> = w.query_filtered::<Entity, With<Arm>>().iter(w).collect();
            let mut n = 0;
            while let Some(e) = stack.pop() {
                stack.extend(w.get::<Children>(e).into_iter().flatten());
                if let Some(m) = w.get::<MeshMaterial3d<StandardMaterial>>(e) {
                    n += (w.resource::<Assets<StandardMaterial>>().get(&m.0).unwrap().alpha_mode != AlphaMode::Add) as usize;
                }
            }
            n
        };
        let set = |g: &mut Game, body: f32, arms: f32| {
            let v = &mut g.app.world_mut().resource_mut::<Settings>().visuals;
            (v.body_transparency, v.arms_transparency) = (body, arms);
            g.frames(3);
        };
        set(&mut g, 0.0, 0.0);
        assert_eq!(count(&mut g), 0);
        set(&mut g, 0.0, 0.5);
        let arms = count(&mut g);
        assert_eq!(arms, solid(&mut g), "one for each mesh of the arms");
        for left in [LeftGear::Grappler, LeftGear::Clamp, LeftGear::None, LeftGear::MagRail] {
            g.app.world_mut().resource_mut::<Profile>().data.loadout.left = left;
            g.frames(4);
            assert!(count(&mut g) > 0);
            assert_eq!(count(&mut g), solid(&mut g), "{left:?}");
        }
        set(&mut g, 0.5, 0.5);
        assert!(count(&mut g) > arms);
        set(&mut g, 1.0, 1.0);
        assert_eq!(count(&mut g), 0);
        set(&mut g, 0.0, 0.0);
        assert_eq!(count(&mut g), 0);
        // And every bit of the hands carries the mark that rays know them by.
        let w = g.app.world_mut();
        let mut stack: Vec<Entity> = w.query_filtered::<Entity, With<Arm>>().iter(w).collect();
        while let Some(e) = stack.pop() {
            stack.extend(w.get::<Children>(e).into_iter().flat_map(|c| c.iter()));
            if let Some(m) = w.get::<MeshMaterial3d<StandardMaterial>>(e) {
                assert_eq!(w.resource::<Assets<StandardMaterial>>().get(&m.0).unwrap().clearcoat_perceptual_roughness, HAND);
            }
        }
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
