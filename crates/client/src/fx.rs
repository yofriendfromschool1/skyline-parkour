//! Speed lines, dust, electrical sparks, the local cable and own shadow.

use crate::player::{MainCamera, Player};
use crate::rig::{self, Drive, RigInput, RigMeshes, Skin};
use crate::session::{RemoteAssets, Session, place_rope};
use bevy::asset::RenderAssetUsages;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::mesh::{Indices, PrimitiveTopology};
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

/// An electrical burst somewhere in the world.
#[derive(Message, Clone, Copy)]
pub struct SparkAt {
    pub pos: Vec3,
    pub color: [f32; 3],
}

/// A spark in flight, drawn as a line along its way.
#[derive(Component)]
pub struct Streak {
    vel: Vec3,
    life: f32,
    max: f32,
}

/// Short flash of light that fades out.
#[derive(Component)]
pub struct Flash {
    life: f32,
    max: f32,
    power: f32,
}

/// One segment of a lightning arc.
#[derive(Component)]
pub struct Arc(f32);

#[derive(Component)]
pub struct OwnShadow;

#[derive(Component)]
pub struct OwnRope;

/// 3D metallic firing grapple claw anchored right at the live cable hit point.
#[derive(Component)]
pub struct OwnHookHead;

#[derive(Resource)]
pub struct FxAssets {
    lines: Handle<StandardMaterial>,
    puff: Handle<Mesh>,
    arc: Handle<Mesh>,
    dust: Handle<StandardMaterial>,
    spark: Handle<StandardMaterial>,
    rng: Rng,
}

const LINES: usize = 72;
/// Speed lines start here and are at their strongest that much faster. Running,
/// even flat out, stays below.
const LINES_FROM: f32 = 18.0;
const LINES_RANGE: f32 = 7.0;

/// A line along z that fades out at both ends: two crossed strips.
fn streak(width: f32, length: f32) -> Mesh {
    let rows = [(-0.5, 0.0), (-0.15, 0.7), (0.22, 1.0), (0.5, 0.0)];
    let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
    for across in [Vec3::X, Vec3::Y] {
        let first = pos.len() as u32;
        for (z, a) in rows {
            for side in [-0.5, 0.5] {
                pos.push((across * side * width * (0.4 + 0.6 * a) + Vec3::Z * z * length).to_array());
                col.push([1.0, 1.0, 1.0, a]);
            }
        }
        for k in 0..rows.len() as u32 - 1 {
            let i = first + k * 2;
            idx.extend([i, i + 1, i + 2, i + 1, i + 3, i + 2]);
        }
    }
    let n = pos.len();
    Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 1.0, 0.0]; n])
        .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
        .with_inserted_indices(Indices::U32(idx))
}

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
    let line = meshes.add(streak(0.020, 2.6));
    let mut rng = Rng::new(8);
    for _ in 0..LINES {
        let l = commands
            .spawn((
                SpeedLine { angle: rng.f() * TAU, radius: rng.range(1.15, 2.6), z: rng.range(-14.0, 0.0), pace: rng.range(0.8, 1.35) },
                Mesh3d(line.clone()),
                MeshMaterial3d(lines.clone()),
                Transform::default(),
                NotShadowCaster,
                NotShadowReceiver,
            ))
            .id();
        crate::safe_cmd::try_add_child(&mut commands, cam, l);
    }

    let shadow = rig::spawn(&mut commands, &rig_meshes, &mut mats, Skin::Shadow);
    commands.entity(shadow).try_insert(OwnShadow);
    commands.insert_resource(FxAssets {
        lines,
        arc: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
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

pub fn rope(
    mut commands: Commands,
    assets: Res<RemoteAssets>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let rope = assets.spawn_rope(&mut commands);
    commands.entity(rope).try_insert(OwnRope);
    let steel = mats.add(StandardMaterial {
        base_color: Color::srgb(0.46, 0.50, 0.56),
        perceptual_roughness: 0.28,
        metallic: 0.92,
        ..default()
    });
    let glow = mats.add(StandardMaterial {
        base_color: Color::srgb(0.15, 0.92, 1.0),
        emissive: LinearRgba::rgb(0.08, 0.85, 1.0) * 6.0,
        ..default()
    });
    let tip = meshes.add(Cone { radius: 0.055, height: 0.16 }.mesh().resolution(12));
    let prong = meshes.add(Cuboid::new(0.022, 0.13, 0.028));
    let ring = meshes.add(Torus { minor_radius: 0.015, major_radius: 0.058 }.mesh().minor_resolution(8).major_resolution(16));
    commands
        .spawn((OwnHookHead, Transform::default(), Visibility::Hidden, NotShadowCaster))
        .with_children(|p| {
            p.spawn((Mesh3d(tip), MeshMaterial3d(steel.clone()), Transform::from_xyz(0.0, 0.04, 0.0), NotShadowCaster));
            p.spawn((Mesh3d(ring), MeshMaterial3d(glow), Transform::from_xyz(0.0, -0.02, 0.0), NotShadowCaster));
            for k in 0..3 {
                let a = k as f32 / 3.0 * TAU;
                p.spawn((
                    Mesh3d(prong.clone()),
                    MeshMaterial3d(steel.clone()),
                    Transform::from_xyz(a.cos() * 0.055, -0.02, a.sin() * 0.055)
                        .with_rotation(Quat::from_rotation_y(-a) * Quat::from_rotation_z(-0.85)),
                    NotShadowCaster,
                ));
            }
        });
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
    let k = ((v - LINES_FROM) / LINES_RANGE).clamp(0.0, 1.0);
    if let Some(mut m) = mats.get_mut(&fx.lines) {
        m.base_color = Color::srgba(0.86, 0.95, 1.0, (0.25 * (k * 8.0).min(1.0) + 0.55 * k).min(0.8));
    }
    if k <= 0.0 {
        return;
    }
    // Lines stream along the direction of travel, not the view.
    let Ok(cam) = cam.single() else { return };
    let dir = (cam.rotation.inverse() * player.sim.vel).normalize_or(Vec3::NEG_Z);
    let rot = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
    // The faster one falls, and the higher up, the harder the air comes.
    let rush = 1.5 + 1.6 * breeze(player.sim.pos.y, -player.sim.vel.y);
    for (mut l, mut t) in &mut q {
        l.z += v * l.pace * rush * time.delta_secs();
        if l.z > 2.0 {
            l.z = -14.0;
            l.angle = (l.angle * 7.3 + 1.7).rem_euclid(TAU);
        }
        let p = Vec3::new(l.angle.cos() * l.radius, l.angle.sin() * l.radius, l.z);
        *t = Transform::from_translation(rot * p).with_rotation(rot).with_scale(Vec3::new(1.0, 1.0, 0.45 + 1.1 * k));
    }
}

/// A thread of dust or vapour that shows the wind high over the streets: where it is, how
/// long and how wide, and how fast it goes along.
#[derive(Component)]
pub struct Wisp {
    at: Vec3,
    long: f32,
    wide: f32,
    pace: f32,
}

/// The one paint they share, thinner or thicker with height and speed.
#[derive(Resource)]
pub struct Wind(Handle<StandardMaterial>);

const WISPS: usize = 46;
/// They live in a box round the camera, this far to each side.
const AROUND: Vec3 = Vec3::new(46.0, 24.0, 46.0);
/// The same wind that carries the clouds, only slower down here.
const BLOWS: Vec3 = Vec3::new(8.8, 0.25, -4.7);

pub fn blow(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    // A ribbon along +X, a metre by a metre, clear at both ends and at its edges.
    let (mut pos, mut col, mut idx) = (vec![], vec![], vec![]);
    for (i, x) in [-0.5f32, -0.28, 0.0, 0.28, 0.5].into_iter().enumerate() {
        for (y, a) in [(-0.5, 0.0), (0.0, 1.0), (0.5, 0.0)] {
            pos.push([x, y, 0.0]);
            col.push([1.0, 1.0, 1.0, a * [0.0, 0.7, 1.0, 0.55, 0.0][i]]);
        }
        if i < 4 {
            let f = i as u32 * 3;
            for k in [0, 1] {
                idx.extend([f + k, f + k + 3, f + k + 4, f + k, f + k + 4, f + k + 1]);
            }
        }
    }
    let n = pos.len();
    let ribbon = meshes.add(
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; n])
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, col)
            .with_inserted_indices(Indices::U32(idx)),
    );
    let paint = mats.add(StandardMaterial { base_color: Color::NONE, unlit: true, alpha_mode: AlphaMode::Blend, cull_mode: None, fog_enabled: false, ..default() });
    let mut r = Rng::new(808);
    for _ in 0..WISPS {
        let at = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0)) * AROUND;
        let w = Wisp { at, long: r.range(4.0, 13.0), wide: r.range(0.020, 0.075), pace: r.range(0.7, 1.5) };
        commands.spawn((w, Mesh3d(ribbon.clone()), MeshMaterial3d(paint.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster, NotShadowReceiver, crate::rays::NotForRays));
    }
    commands.insert_resource(Wind(paint));
}

/// How strong the wind shows, 0 to 1: not in the streets, a little over the roofs, plainly
/// from the towers, and most in a long fall.
pub fn breeze(high: f32, fall: f32) -> f32 {
    let up = ((high - 28.0) / 130.0).clamp(0.0, 1.0);
    let down = ((fall - 16.0) / 40.0).clamp(0.0, 1.0);
    (0.62 * up + 0.60 * down * (0.35 + 0.65 * up)).min(1.0)
}

#[allow(clippy::too_many_arguments)]
pub fn wisps(
    player: Res<Player>,
    (wind, skies, city): (Option<Res<Wind>>, Res<crate::sky::Skies>, Res<crate::city_view::CityRes>),
    room: Res<crate::room::Room>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut q: Query<(&mut Wisp, &mut Transform, &mut Visibility)>,
    cam: Query<&Transform, (With<MainCamera>, Without<Wisp>)>,
    time: Res<Time>,
) {
    let (Some(wind), Ok(cam)) = (wind, cam.single()) else { return };
    let (eye, v) = (cam.translation, player.sim.vel);
    let inside = city.city.house_at(player.sim.pos).is_some();
    let k = if inside { 0.0 } else { breeze(eye.y, -v.y) * (0.75 + 0.5 * room.air.wind) };
    if let Some(mut m) = mats.get_mut(&wind.0) {
        // As bright as the haze it is made of.
        let c = skies.vapour();
        m.base_color = Color::linear_rgba(c.x, c.y, c.z, 0.34 * k.min(1.0));
    }
    let dt = time.delta_secs().min(0.05);
    for (mut w, mut t, mut vis) in &mut q {
        vis.set_if_neq(if k > 0.01 { Visibility::Inherited } else { Visibility::Hidden });
        if k <= 0.01 {
            continue;
        }
        let blows = BLOWS * w.pace * (1.0 + 0.9 * room.air.wind);
        let off = w.at + blows * dt - eye;
        // Out on one side, in on the other.
        let wrap = |v: f32, r: f32| (v + r).rem_euclid(r * 2.0) - r;
        let off = Vec3::new(wrap(off.x, AROUND.x), wrap(off.y, AROUND.y), wrap(off.z, AROUND.z));
        w.at = eye + off;
        // Drawn out along the air as it goes past whoever flies through it.
        let flow = blows - v * 0.55;
        let along = flow.normalize_or(Vec3::X);
        let face = along.cross(off).normalize_or(Vec3::Y);
        let edge = (off / AROUND).abs().max_element();
        let near = (off.length() / 5.0 - 0.4).clamp(0.0, 1.0);
        let shown = near * (1.0 - ((edge - 0.72) / 0.28).clamp(0.0, 1.0));
        t.translation = w.at;
        t.rotation = Quat::from_mat3(&Mat3::from_cols(along, face, along.cross(face)));
        t.scale = Vec3::new(w.long * (0.7 + flow.length() * 0.045).min(4.0), w.wide * shown * (1.0 + 0.04 * off.length()), 1.0);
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
            MoveEvent::Trick(Trick::Roll) => burst(18, feet, 3.4, 1.5, 0.30, false),
            MoveEvent::Trick(Trick::Springboard) => burst(16, feet, 3.0, 7.0, 0.08, true),
            MoveEvent::Trick(Trick::LongJump | Trick::HighJump | Trick::SlideJump | Trick::Slj | Trick::MonkeyHop | Trick::SpeedVault) => burst(9, feet, 2.4, 0.8, 0.2, false),
            MoveEvent::Trick(t) if t.grade() == Grade::Dash => burst(14, feet + Vec3::Y * 0.5, 3.6, 1.0, 0.2, false),
            MoveEvent::Trick(Trick::Wcb | Trick::DoubleWcb | Trick::WallKick) => burst(9, feet + Vec3::Y * 0.4, 2.6, 1.0, 0.18, false),
            _ => {}
        }
    }
}

pub fn puffs(mut commands: Commands, mut q: Query<(Entity, &mut Puff, &mut Transform)>, time: Res<Time>) {
    let dt = time.delta_secs();
    for (e, mut p, mut t) in &mut q {
        p.life -= dt;
        if p.life <= 0.0 {
            commands.entity(e).try_despawn();
            continue;
        }
        t.translation += p.vel * dt;
        p.vel *= 1.0 - (3.5 * dt).min(1.0);
        let k = 1.0 - p.life / p.max;
        // Pop out, then shrink away.
        t.scale = Vec3::splat(p.size * (k * PI).sin().max(0.0).sqrt());
    }
}

#[allow(clippy::too_many_arguments)]
pub fn own_body(
    player: Res<Player>,
    session: Res<Session>,
    fixed: Res<Time<Fixed>>,
    mut shadow: Query<(&mut Transform, &mut Drive), With<OwnShadow>>,
    mut rope: Query<(&mut Transform, &mut Visibility, &MeshMaterial3d<StandardMaterial>), (With<OwnRope>, Without<OwnShadow>, Without<OwnHookHead>, Without<MainCamera>)>,
    mut head: Query<(&mut Transform, &mut Visibility), (With<OwnHookHead>, Without<OwnRope>, Without<OwnShadow>, Without<MainCamera>)>,
    cam: Query<&Transform, (With<MainCamera>, Without<OwnShadow>, Without<OwnHookHead>)>,
    mut mats: ResMut<Assets<StandardMaterial>>,
) {
    let _ = &session;
    let p = &player.sim;
    let feet = player.smooth_pos(fixed.overstep_fraction());
    if let Ok((mut t, mut d)) = shadow.single_mut() {
        t.translation = feet;
        d.0 = RigInput { state: p.state, vel: p.vel, yaw: player.yaw, pitch: player.pitch, since: p.state_t, spin: p.spin(), riding: p.deck.is_some(), vault: p.vault_pose(), show: 0.0 };
    }
    if let (Ok((mut t, mut v, rope_mat)), Ok(cam)) = (rope.single_mut(), cam.single()) {
        // Anchor cable straight from the left-forearm launcher muzzle.
        let hand = match p.state {
            MoveState::Tether => Vec3::new(-0.18, 0.22, -0.44),
            MoveState::AxeHang => Vec3::new(-0.10, 0.30, -0.46),
            MoveState::Swing if p.is_reborn() => Vec3::new(-0.20, -0.10, -0.56),
            _ => Vec3::new(-0.16, -0.12, -0.55),
        };
        // An axe that has been reeled in needs no line any more.
        let near = p.rope.is_some_and(|r| r.kind == RopeKind::Axe && r.length < 2.4);
        let origin = cam.transform_point(hand);
        let target = p.cable().filter(|_| !near);
        *v = place_rope(&mut t, origin, target);
        if let Some(mut m) = mats.get_mut(&rope_mat.0) {
            let (base, em) = if p.is_reborn() {
                match p.reborn_loadout.primary {
                    shared::loadout::RebornPrimary::SwingGrappler => (
                        Color::srgb(1.0, 0.38, 0.14),
                        LinearRgba::rgb(1.0, 0.28, 0.08) * 7.5,
                    ),
                    shared::loadout::RebornPrimary::YankGrappler if p.reborn_loadout.yank_tier >= 3 => (
                        Color::srgb(1.0, 0.78, 0.20),
                        LinearRgba::rgb(1.0, 0.65, 0.10) * 7.5,
                    ),
                    _ => (
                        Color::srgb(0.10, 0.92, 1.0),
                        LinearRgba::rgb(0.06, 0.85, 1.0) * 7.0,
                    ),
                }
            } else {
                (Color::srgb(0.1, 0.9, 1.0), LinearRgba::rgb(0.05, 0.8, 1.0) * 6.0)
            };
            if m.base_color != base {
                m.base_color = base;
                m.emissive = em;
            }
        }
        if let Ok((mut ht, mut hv)) = head.single_mut() {
            if let Some(end) = target {
                let d = (end - origin).normalize_or(Vec3::Y);
                ht.translation = end;
                ht.rotation = Quat::from_rotation_arc(Vec3::Y, d);
                hv.set_if_neq(Visibility::Inherited);
            } else {
                hv.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// Turn discharges, ours and other players', into arcs, sparks and light.
pub fn sparks(mut commands: Commands, player: Res<Player>, mut heard: MessageReader<SparkAt>, mut fx: ResMut<FxAssets>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let own = shared::loadout::skin(player.loadout.left_skin).glow;
    let ours = player.events.iter().filter_map(|e| if let MoveEvent::Spark(p) = e { Some(SparkAt { pos: *p, color: own }) } else { None });
    let all: Vec<SparkAt> = ours.chain(heard.read().copied()).collect();
    let fx = &mut *fx;
    for s in all {
        let c = LinearRgba::rgb(s.color[0], s.color[1], s.color[2]);
        let hot = c.mix(&LinearRgba::WHITE, 0.35);
        let mat = mats.add(StandardMaterial { base_color: Color::LinearRgba(c), emissive: hot * 26.0, ..default() });
        commands.spawn((
            Flash { life: 0.22, max: 0.22, power: 900_000.0 },
            PointLight { color: Color::LinearRgba(hot), intensity: 900_000.0, range: 16.0, ..default() },
            Transform::from_translation(s.pos),
        ));
        // Jagged arcs crawling outward.
        for _ in 0..7 {
            let mut p = s.pos;
            let mut d = Vec3::new(fx.rng.range(-1.0, 1.0), fx.rng.range(-0.8, 1.0), fx.rng.range(-1.0, 1.0)).normalize_or(Vec3::Y);
            for _ in 0..4 {
                let len = fx.rng.range(0.10, 0.30);
                let q = p + d * len;
                commands.spawn((
                    Arc(fx.rng.range(0.07, 0.19)),
                    Mesh3d(fx.arc.clone()),
                    MeshMaterial3d(mat.clone()),
                    Transform::from_translation((p + q) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d)).with_scale(Vec3::new(0.011, len, 0.011)),
                    NotShadowCaster,
                ));
                p = q;
                d = (d + Vec3::new(fx.rng.range(-0.9, 0.9), fx.rng.range(-0.9, 0.9), fx.rng.range(-0.9, 0.9))).normalize_or(d);
            }
        }
        fly(&mut commands, fx, s.pos, &mat, 34, 9.5);
    }
}

/// Throw `n` sparks out of a point.
fn fly(commands: &mut Commands, fx: &mut FxAssets, at: Vec3, mat: &Handle<StandardMaterial>, n: usize, pace: f32) {
    for _ in 0..n {
        let vel = Vec3::new(fx.rng.range(-1.0, 1.0), fx.rng.range(-0.4, 1.0), fx.rng.range(-1.0, 1.0)).normalize_or(Vec3::Y) * fx.rng.range(0.25, 1.0) * pace;
        let life = fx.rng.range(0.16, 0.46);
        commands.spawn((
            Streak { vel, life, max: life },
            Mesh3d(fx.arc.clone()),
            MeshMaterial3d(mat.clone()),
            Transform::from_translation(at).with_scale(Vec3::ZERO),
            NotShadowCaster,
        ));
    }
}

/// The hook biting, and sparks from it for as long as it pulls.
pub fn hook(mut commands: Commands, player: Res<Player>, mut fx: ResMut<FxAssets>, time: Res<Time>, mut due: Local<f32>) {
    let fx = &mut *fx;
    let mat = fx.spark.clone();
    for e in &player.events {
        match e {
            MoveEvent::HookFired(at) | MoveEvent::Roped(at) => {
                fly(&mut commands, fx, *at, &mat, 26, 7.0);
                commands.spawn((
                    Flash { life: 0.18, max: 0.18, power: 500_000.0 },
                    PointLight { color: Color::srgb(0.3, 0.85, 1.0), intensity: 500_000.0, range: 12.0, ..default() },
                    Transform::from_translation(*at),
                ));
            }
            _ => {}
        }
    }
    let Some(anchor) = player.sim.cable() else { return };
    *due -= time.delta_secs();
    if *due <= 0.0 {
        *due = 0.035;
        fly(&mut commands, fx, anchor, &mat, 2, 4.5);
    }
}

pub fn streaks(mut commands: Commands, mut q: Query<(Entity, &mut Streak, &mut Transform)>, time: Res<Time>) {
    let dt = time.delta_secs();
    for (e, mut s, mut t) in &mut q {
        s.life -= dt;
        if s.life <= 0.0 {
            commands.entity(e).try_despawn();
            continue;
        }
        s.vel.y -= 13.0 * dt;
        t.translation += s.vel * dt;
        let k = s.life / s.max;
        t.rotation = Quat::from_rotation_arc(Vec3::Y, s.vel.normalize_or(Vec3::Y));
        t.scale = Vec3::new(0.011 * k, s.vel.length() * 0.040 * k.sqrt(), 0.011 * k);
    }
}

pub fn fade(mut commands: Commands, mut lights: Query<(Entity, &mut Flash, &mut PointLight)>, mut arcs: Query<(Entity, &mut Arc)>, time: Res<Time>) {
    let dt = time.delta_secs();
    for (e, mut f, mut l) in &mut lights {
        f.life -= dt;
        if f.life <= 0.0 {
            commands.entity(e).try_despawn();
        } else {
            l.intensity = f.power * (f.life / f.max).powi(2);
        }
    }
    for (e, mut a) in &mut arcs {
        a.0 -= dt;
        if a.0 <= 0.0 {
            commands.entity(e).try_despawn();
        }
    }
}
