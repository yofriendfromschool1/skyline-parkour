//! Speed lines, dust, the local rope and trail, first-person arms, own shadow.

use crate::player::{MainCamera, Player};
use crate::rig::{self, Drive, RigInput, RigMeshes, Skin};
use crate::session::{RemoteAssets, Session, place_rope};
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use shared::movement::*;
use shared::rng::Rng;
use std::f32::consts::{PI, TAU};

#[derive(Component)]
pub struct SpeedLine {
    angle: f32,
    radius: f32,
    z: f32,
    pace: f32,
}

#[derive(Component)]
pub struct Puff {
    vel: Vec3,
    life: f32,
    max: f32,
    size: f32,
}

#[derive(Component)]
pub struct OwnShadow;

#[derive(Component)]
pub struct OwnRope;

#[derive(Component)]
pub struct Arm {
    side: f32,
    hand: Vec3,
    elbow: Vec3,
}

#[derive(Resource)]
pub struct FxAssets {
    lines: Handle<StandardMaterial>,
    puff: Handle<Mesh>,
    dust: Handle<StandardMaterial>,
    spark: Handle<StandardMaterial>,
    rng: Rng,
}

const LINES: usize = 54;

pub fn setup(
    mut commands: Commands,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    rig_meshes: Res<RigMeshes>,
    camera: Query<Entity, With<MainCamera>>,
) {
    let lines = mats.add(StandardMaterial {
        base_color: Color::srgba(1.0, 1.0, 1.0, 0.0),
        unlit: true,
        alpha_mode: AlphaMode::Add,
        fog_enabled: false,
        cull_mode: None,
        ..default()
    });
    let Ok(cam) = camera.single() else { return };
    let streak = meshes.add(Cuboid::new(0.006, 0.006, 1.6));
    let mut rng = Rng::new(8);
    for _ in 0..LINES {
        let l = commands
            .spawn((
                SpeedLine { angle: rng.f() * TAU, radius: rng.range(1.15, 2.6), z: rng.range(-14.0, 0.0), pace: rng.range(0.8, 1.35) },
                Mesh3d(streak.clone()),
                MeshMaterial3d(lines.clone()),
                Transform::default(),
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        commands.entity(cam).add_child(l);
    }

    // Arms: sleeve plus glove, driven in camera space.
    let sleeve = mats.add(StandardMaterial { base_color: Color::srgb(0.88, 0.89, 0.92), perceptual_roughness: 0.7, ..default() });
    let glove = mats.add(StandardMaterial { base_color: Color::srgb(0.83, 0.07, 0.04), perceptual_roughness: 0.55, ..default() });
    let forearm = meshes.add(Capsule3d::new(0.034, 0.26).mesh().longitudes(14).latitudes(8).build());
    let palm = meshes.add(Sphere::new(0.5).mesh().uv(16, 12));
    let finger = meshes.add(Capsule3d::new(0.0105, 0.030).mesh().longitudes(8).latitudes(6).build());
    let cuff = meshes.add(Cylinder::new(0.040, 0.03).mesh().resolution(16));
    for side in [-1.0, 1.0] {
        let arm = commands
            .spawn((
                Arm { side, hand: Vec3::new(side * 0.3, -0.6, -0.3), elbow: Vec3::new(side * 0.4, -0.8, 0.0) },
                Transform::default(),
                Visibility::default(),
            ))
            .with_children(|p| {
                let mut part = |m: &Handle<Mesh>, mat: &Handle<StandardMaterial>, t: Transform| {
                    p.spawn((Mesh3d(m.clone()), MeshMaterial3d(mat.clone()), t, NotShadowCaster));
                };
                part(&forearm, &sleeve, Transform::default());
                part(&cuff, &glove, Transform::from_xyz(0.0, 0.150, 0.0));
                part(&palm, &glove, Transform::from_xyz(0.0, 0.200, 0.0).with_scale(Vec3::new(0.088, 0.096, 0.044)));
                // Loosely curled fingers, two joints each, and a thumb.
                for f in 0..4 {
                    let x = (f as f32 - 1.5) * 0.0205;
                    let len = [0.90, 1.0, 0.97, 0.80][f];
                    part(&finger, &glove, Transform::from_xyz(x, 0.248, -0.012).with_rotation(Quat::from_rotation_x(-0.65)).with_scale(Vec3::new(1.0, len, 1.0)));
                    part(&finger, &glove, Transform::from_xyz(x, 0.262, -0.044).with_rotation(Quat::from_rotation_x(-1.75)).with_scale(Vec3::new(0.94, len * 0.8, 0.94)));
                }
                part(&finger, &glove, Transform::from_xyz(-side * 0.046, 0.205, -0.020).with_rotation(Quat::from_euler(EulerRot::ZXY, side * 0.65, -0.7, 0.0)).with_scale(Vec3::new(1.2, 1.05, 1.2)));
            })
            .id();
        commands.entity(cam).add_child(arm);
    }

    let shadow = rig::spawn(&mut commands, &rig_meshes, &mut mats, Skin::Shadow);
    commands.entity(shadow).insert(OwnShadow);
    commands.insert_resource(FxAssets {
        lines,
        puff: meshes.add(Sphere::new(0.5).mesh().ico(1).unwrap()),
        dust: mats.add(StandardMaterial {
            base_color: Color::srgba(0.86, 0.84, 0.80, 0.30),
            alpha_mode: AlphaMode::Blend,
            perceptual_roughness: 1.0,
            ..default()
        }),
        spark: mats.add(StandardMaterial {
            base_color: Color::srgb(0.2, 0.9, 1.0),
            emissive: LinearRgba::rgb(0.05, 0.8, 1.0) * 8.0,
            ..default()
        }),
        rng,
    });
}

pub fn rope(mut commands: Commands, assets: Res<RemoteAssets>) {
    commands.spawn((OwnRope, assets.rope_parts(), Transform::default(), Visibility::Hidden, NotShadowCaster));
}

pub fn speed_lines(
    player: Res<Player>,
    mut q: Query<(&mut SpeedLine, &mut Transform)>,
    fx: Res<FxAssets>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    cam: Query<&Transform, (With<MainCamera>, Without<SpeedLine>)>,
    time: Res<Time>,
) {
    let v = player.sim.vel.length();
    let k = ((v - 13.0) / 9.0).clamp(0.0, 1.0);
    if let Some(mut m) = mats.get_mut(&fx.lines) {
        m.base_color = Color::srgba(1.0, 1.0, 1.0, k * 0.42);
    }
    if k <= 0.0 {
        return;
    }
    // Lines stream along the direction of travel, not the view.
    let Ok(cam) = cam.single() else { return };
    let dir = (cam.rotation.inverse() * player.sim.vel).normalize_or(Vec3::NEG_Z);
    let rot = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
    for (mut l, mut t) in &mut q {
        l.z += v * l.pace * 1.5 * time.delta_secs();
        if l.z > 2.0 {
            l.z = -14.0;
            l.angle = (l.angle * 7.3 + 1.7).rem_euclid(TAU);
        }
        let p = Vec3::new(l.angle.cos() * l.radius, l.angle.sin() * l.radius, l.z);
        *t = Transform::from_translation(rot * p).with_rotation(rot).with_scale(Vec3::new(1.0, 1.0, 0.5 + k));
    }
}

pub fn bursts(mut commands: Commands, player: Res<Player>, mut fx: ResMut<FxAssets>) {
    let feet = player.sim.pos;
    let fx = &mut *fx;
    let mut burst = |n: usize, at: Vec3, spread: f32, up: f32, size: f32, spark: bool| {
        for _ in 0..n {
            let a = fx.rng.f() * TAU;
            let s = fx.rng.range(0.3, 1.0) * spread;
            let life = fx.rng.range(0.25, 0.6);
            commands.spawn((
                Puff {
                    vel: Vec3::new(a.cos() * s, fx.rng.range(0.2, 1.0) * up, a.sin() * s) + player.sim.vel * 0.12,
                    life,
                    max: life,
                    size: size * fx.rng.range(0.6, 1.2),
                },
                Mesh3d(fx.puff.clone()),
                MeshMaterial3d(if spark { fx.spark.clone() } else { fx.dust.clone() }),
                Transform::from_translation(at + Vec3::Y * 0.05).with_scale(Vec3::ZERO),
                NotShadowCaster,
            ));
        }
    };
    for e in &player.events {
        match e {
            MoveEvent::Land { impact } if *impact > 6.0 => burst((impact * 0.8) as usize, feet, impact * 0.16, 1.2, 0.26, false),
            MoveEvent::HardLanding { .. } => burst(22, feet, 5.0, 2.0, 0.4, false),
            MoveEvent::MatLanding => burst(12, feet, 3.0, 1.0, 0.3, false),
            MoveEvent::Trick(Trick::Springboard) => burst(16, feet, 3.0, 7.0, 0.08, true),
            MoveEvent::Trick(Trick::LongJump | Trick::DashVault) => burst(9, feet, 2.4, 0.8, 0.2, false),
            MoveEvent::Trick(Trick::Wcb | Trick::DoubleWcb | Trick::WallKick) => burst(9, feet + Vec3::Y * 0.4, 2.6, 1.0, 0.18, false),
            MoveEvent::HookFired(at) => burst(8, *at, 2.0, 2.0, 0.07, true),
            _ => {}
        }
    }
}

pub fn puffs(mut commands: Commands, mut q: Query<(Entity, &mut Puff, &mut Transform)>, time: Res<Time>) {
    let dt = time.delta_secs();
    for (e, mut p, mut t) in &mut q {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(e).despawn();
            continue;
        }
        t.translation += p.vel * dt;
        p.vel *= 1.0 - (3.5 * dt).min(1.0);
        let k = 1.0 - p.life / p.max;
        // Pop out, then shrink away.
        t.scale = Vec3::splat(p.size * (k * PI).sin().max(0.0).sqrt());
    }
}

pub fn own_body(
    player: Res<Player>,
    session: Res<Session>,
    fixed: Res<Time<Fixed>>,
    mut shadow: Query<(&mut Transform, &mut Drive), With<OwnShadow>>,
    mut rope: Query<(&mut Transform, &mut Visibility), (With<OwnRope>, Without<OwnShadow>, Without<MainCamera>)>,
    cam: Query<&Transform, (With<MainCamera>, Without<OwnShadow>)>,
) {
    let _ = &session;
    let p = &player.sim;
    let feet = player.smooth_pos(fixed.overstep_fraction());
    if let Ok((mut t, mut d)) = shadow.single_mut() {
        t.translation = feet;
        d.0 = RigInput { state: p.state, vel: p.vel, yaw: player.yaw, pitch: player.pitch, since: p.state_t };
    }
    if let (Ok((mut t, mut v)), Ok(cam)) = (rope.single_mut(), cam.single()) {
        let hand = cam.transform_point(Vec3::new(-0.16, -0.12, -0.55));
        *v = place_rope(&mut t, hand, p.hook.map(|h| h.anchor));
    }
}

/// Where the hands go, in camera space, for each kind of movement.
fn hand_pose(state: MoveState, side: f32, phase: f32, t: f32, vy: f32, speed: f32) -> (Vec3, f32) {
    let s = (phase + if side > 0.0 { PI } else { 0.0 }).sin();
    let v = |x: f32, y: f32, z: f32| Vec3::new(side * x, y, z);
    // Second value: how stiffly the hand follows.
    match state {
        MoveState::Run => {
            let k = (speed / 10.0).clamp(0.0, 1.15);
            (v(0.33 - 0.06 * s * k, -0.35 + 0.09 * s * k + (1.0 - k) * -0.25, -0.50 - 0.14 * s * k), 18.0)
        }
        MoveState::Idle | MoveState::Crouch => (v(0.30, -0.60, -0.32), 8.0),
        MoveState::Air => {
            let fall = (-vy / 14.0).clamp(-0.5, 1.0);
            (v(0.40 + 0.08 * fall, -0.30 + 0.12 * fall, -0.52), 9.0)
        }
        MoveState::Slide => (if side < 0.0 { v(0.42, -0.24, -0.46) } else { v(0.34, -0.42, -0.28) }, 14.0),
        MoveState::Roll => (v(0.16, -0.26, -0.34), 22.0),
        MoveState::Vault => (if side < 0.0 { v(0.20, -0.42, -0.46) } else { v(0.38, -0.30, -0.34) }, 26.0),
        MoveState::Mantle => {
            let k = (t * 3.0).min(1.0);
            (v(0.23, 0.06 - 0.50 * k, -0.44), 24.0)
        }
        MoveState::WallrunL | MoveState::WallrunR => {
            let near = (state == MoveState::WallrunR) == (side > 0.0);
            if near { (v(0.50, -0.06 + 0.03 * s, -0.44), 16.0) } else { (v(0.33, -0.34 + 0.08 * s, -0.50 - 0.10 * s), 16.0) }
        }
        MoveState::WallClimb => (v(0.21, -0.04 + 0.22 * s, -0.42), 20.0),
        MoveState::Zipline => (v(0.09, 0.30, -0.30), 18.0),
        MoveState::Swing => (if side < 0.0 { v(0.14, -0.06, -0.52) } else { v(0.32, -0.38, -0.36) }, 20.0),
        MoveState::Stagger | MoveState::Dead => (v(0.28, -0.44, -0.44), 12.0),
    }
}

pub fn arms(player: Res<Player>, mut q: Query<(&mut Arm, &mut Transform, &mut Visibility)>, args: Res<crate::args::Args>, time: Res<Time>, mut phase: Local<f32>) {
    let dt = time.delta_secs().min(0.05);
    let p = &player.sim;
    *phase = if p.state == MoveState::WallClimb { *phase + dt * 11.0 } else { player.cam.bob };
    for (mut a, mut t, mut vis) in &mut q {
        *vis = if !args.views.is_empty() || args.follow > 0 { Visibility::Hidden } else { Visibility::Inherited };
        let (goal, rate) = hand_pose(p.state, a.side, *phase, p.state_t, p.vel.y, p.speed());
        let k = 1.0 - (-rate * dt).exp();
        a.hand = a.hand.lerp(goal, k);
        // The elbow trails low and behind, except when reaching overhead.
        let high = ((a.hand.y + 0.2) * 2.0).clamp(0.0, 1.0);
        let elbow = a.hand + Vec3::new(a.side * (0.13 - 0.05 * high), -0.13 - 0.14 * high, 0.24 - 0.12 * high);
        a.elbow = a.elbow.lerp(elbow, k);
        let d = (a.hand - a.elbow).normalize_or(Vec3::NEG_Z);
        *t = Transform::from_translation(a.hand - d * 0.20).with_rotation(Quat::from_rotation_arc(Vec3::Y, d));
    }
}
