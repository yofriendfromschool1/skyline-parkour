//! Things in the city that somebody can use or leave behind: anchor spots,
//! cables from a zipline pack and a can in flight.

use crate::city_view::CityRes;
use crate::player::Player;
use crate::session::Session;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use shared::city::ORB;
use shared::loadout::BackGear;
use shared::movement::*;
use shared::world::Zipline;
use std::f32::consts::{FRAC_PI_2, TAU};

/// Part of what comes with the city, replaced when it is.
#[derive(Component)]
pub struct Fixture;

/// An orb, and its lit core.
#[derive(Component)]
pub struct Orb(usize);

/// Cables and poles that players have put up.
#[derive(Component)]
pub struct Strung;

/// What the zipline pack is about to do.
#[derive(Component, Clone, Copy, PartialEq)]
pub enum Preview {
    /// The cable that would be set now.
    Cable,
    /// The pole that waits for it.
    First,
    /// Where the next pole goes, right by the feet: a ring on the floor, the pole.
    Ring,
    Next,
}

#[derive(Component)]
pub struct CanView;

/// An axe stuck in a wall.
#[derive(Component)]
pub struct AxeView;

#[derive(Resource)]
pub struct ToyAssets {
    ball: Handle<Mesh>,
    cube: Handle<Mesh>,
    rod: Handle<Mesh>,
    ring: Handle<Mesh>,
    chrome: Handle<StandardMaterial>,
    /// The band round an orb: quiet, or within reach.
    idle: Handle<StandardMaterial>,
    reach: Handle<StandardMaterial>,
    door: Handle<StandardMaterial>,
    metal: Handle<StandardMaterial>,
    line: Handle<StandardMaterial>,
    tip: Handle<StandardMaterial>,
    good: Handle<StandardMaterial>,
    strung: Vec<Zipline>,
}

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut lit = |c: LinearRgba, k: f32| mats.add(StandardMaterial { base_color: Color::LinearRgba(c), emissive: c * k, ..default() });
    let cyan = LinearRgba::rgb(0.05, 0.80, 1.0);
    let (idle, reach) = (lit(cyan, 3.0), lit(LinearRgba::rgb(0.25, 1.0, 0.45), 14.0));
    let (tip, good) = (lit(LinearRgba::rgb(1.0, 0.55, 0.10), 5.0), lit(LinearRgba::rgb(0.10, 1.0, 0.35), 6.0));
    let mut plain = |c: Color, rough: f32, metal: f32| mats.add(StandardMaterial { base_color: c, perceptual_roughness: rough, metallic: metal, ..default() });
    let assets = ToyAssets {
        ball: meshes.add(Sphere::new(1.0).mesh().uv(24, 14)),
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        rod: meshes.add(Cylinder::new(0.5, 1.0).mesh().resolution(14)),
        ring: meshes.add(Torus { minor_radius: 0.045, major_radius: 1.0 }.mesh().minor_resolution(6).major_resolution(32)),
        chrome: plain(Color::srgb(0.86, 0.90, 0.95), 0.06, 1.0),
        idle,
        reach,
        door: plain(Color::linear_rgb(0.62, 0.035, 0.025), 0.45, 0.1),
        metal: plain(Color::srgb(0.36, 0.38, 0.42), 0.32, 0.85),
        line: plain(Color::srgb(0.93, 0.95, 0.98), 0.35, 0.6),
        tip,
        good,
        strung: Vec::new(),
    };
    for (what, mesh, mat) in [(Preview::Cable, &assets.rod, &assets.good), (Preview::First, &assets.rod, &assets.tip), (Preview::Ring, &assets.ring, &assets.good), (Preview::Next, &assets.rod, &assets.good)] {
        commands.spawn((what, Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::default(), Visibility::Hidden, NotShadowCaster));
    }
    commands.spawn((CanView, Transform::default(), Visibility::Hidden)).with_children(|p| {
        p.spawn((Mesh3d(assets.rod.clone()), MeshMaterial3d(assets.good.clone()), Transform::from_scale(Vec3::new(0.11, 0.17, 0.11))));
        p.spawn((Mesh3d(assets.rod.clone()), MeshMaterial3d(assets.metal.clone()), Transform::from_scale(Vec3::new(0.09, 0.19, 0.09))));
    });
    // Ours, and those of whoever else hangs from one nearby.
    for _ in 0..4 {
        commands.spawn((AxeView, Transform::default(), Visibility::Hidden)).with_children(|p| {
            // +Z out of the wall, the handle hanging down.
            for (m, c, at, turn, s) in [
                (&assets.rod, &assets.metal, [0.0, -0.17, 0.150], 0.12, [0.020, 0.42, 0.026]),
                (&assets.rod, &assets.door, [0.0, -0.31, 0.166], 0.12, [0.030, 0.14, 0.036]),
                (&assets.cube, &assets.metal, [0.0, 0.030, 0.050], 0.30, [0.012, 0.034, 0.170]),
                (&assets.cube, &assets.metal, [0.0, 0.010, 0.185], -0.25, [0.050, 0.010, 0.070]),
                (&assets.cube, &assets.tip, [0.0, 0.032, 0.128], 0.0, [0.030, 0.030, 0.040]),
            ] {
                p.spawn((Mesh3d(m.clone()), MeshMaterial3d(c.clone()), Transform::from_translation(at.into()).with_rotation(Quat::from_rotation_x(turn)).with_scale(s.into())));
            }
        });
    }
    commands.insert_resource(assets);
}

/// Orbs for a new city.
pub fn furnish(mut commands: Commands, city: Res<CityRes>, a: Res<ToyAssets>, old: Query<Entity, With<Fixture>>) {
    if !city.is_changed() {
        return;
    }
    for e in &old {
        commands.entity(e).try_despawn();
    }
    let f = &city.city.features;
    for (i, at) in f.anchors.iter().enumerate() {
        let near = Near { at: *at, range: 330.0 };
        commands.spawn((Fixture, near, Transform::from_translation(*at), Visibility::default())).with_children(|p| {
            // A mirror ball with a band of light round its middle.
            p.spawn((Mesh3d(a.ball.clone()), MeshMaterial3d(a.chrome.clone()), Transform::from_scale(Vec3::splat(ORB)), NotShadowCaster));
            // The hoop it hangs in.
            p.spawn((Mesh3d(a.ring.clone()), MeshMaterial3d(a.metal.clone()), Transform::from_rotation(Quat::from_euler(EulerRot::YXZ, FRAC_PI_2 * (i % 2) as f32, FRAC_PI_2, 0.0)).with_scale(Vec3::splat(0.78)), NotShadowCaster));
            for turn in [Quat::IDENTITY, Quat::from_rotation_x(FRAC_PI_2)] {
                p.spawn((Orb(i), Mesh3d(a.ring.clone()), MeshMaterial3d(a.idle.clone()), Transform::from_rotation(turn).with_scale(Vec3::splat(ORB * 1.03)), NotShadowCaster, NotShadowReceiver));
            }
        });
    }
}

/// Something small, not worth drawing from further away than this.
#[derive(Component)]
pub struct Near {
    at: Vec3,
    range: f32,
}

impl Near {
    pub fn new(at: Vec3, range: f32) -> Self {
        Self { at, range }
    }
}

pub fn near(cam: Query<&Transform, With<crate::player::MainCamera>>, mut q: Query<(&Near, &mut Visibility)>) {
    let Ok(cam) = cam.single() else { return };
    for (n, mut v) in &mut q {
        let on = cam.translation.distance_squared(n.at) < n.range * n.range;
        v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Orbs light up when a rope would reach them.
pub fn orbs(player: Res<Player>, city: Res<CityRes>, a: Res<ToyAssets>, mut q: Query<(&Orb, &mut MeshMaterial3d<StandardMaterial>)>, mut lit: Local<Option<usize>>) {
    let f = &city.city.features;
    let at = player.sim.rope.filter(|r| r.kind == RopeKind::Anchor).map(|r| r.anchor).or_else(|| player.sim.anchor_in_reach(&city.world, f, &player.tune));
    let now = at.and_then(|p| f.anchors.iter().position(|a| *a == p));
    if *lit == now {
        return;
    }
    for (o, mut m) in &mut q {
        if Some(o.0) == now {
            m.0 = a.reach.clone();
        } else if Some(o.0) == *lit {
            m.0 = a.idle.clone();
        }
    }
    *lit = now;
}

/// From one point to another, as a rod.
fn rod(a: Vec3, b: Vec3, thick: f32) -> Transform {
    let d = b - a;
    Transform::from_translation((a + b) * 0.5).with_rotation(Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y))).with_scale(Vec3::new(thick, d.length().max(0.01), thick))
}

/// Everyone's cables, kept the same as in the rules, and ours sent to the others.
pub fn cables(
    mut commands: Commands,
    mut player: ResMut<Player>,
    mut session: ResMut<Session>,
    mut a: ResMut<ToyAssets>,
    old: Query<Entity, With<Strung>>,
    mut sent: Local<Vec<Zipline>>,
) {
    let theirs: Vec<Zipline> = session.remotes.values().flat_map(|r| r.lines.iter().copied()).collect();
    if player.sim.other_lines != theirs {
        player.sim.other_lines = theirs;
    }
    if *sent != player.sim.lines {
        *sent = player.sim.lines.clone();
        if let Some(net) = &mut session.net {
            net.lines(&sent);
        }
    }
    let all: Vec<Zipline> = player.sim.lines.iter().chain(&player.sim.other_lines).copied().collect();
    if a.strung == all {
        return;
    }
    for e in &old {
        commands.entity(e).try_despawn();
    }
    for z in &all {
        let mut put = |m: &Handle<Mesh>, c: &Handle<StandardMaterial>, t: Transform| {
            commands.spawn((Strung, Mesh3d(m.clone()), MeshMaterial3d(c.clone()), t));
        };
        put(&a.rod, &a.line, rod(z.a, z.b, 0.055));
        for (top, on) in [(z.a, true), (z.b, false)] {
            // The far end may be bolted straight to a wall.
            let foot = top - Vec3::Y * POLE;
            put(&a.ball, &a.tip, Transform::from_translation(top).with_scale(Vec3::splat(0.085)));
            if on || (z.b.y - foot.y - POLE).abs() < 0.01 {
                put(&a.rod, &a.metal, rod(foot, top, 0.075));
                put(&a.rod, &a.metal, Transform::from_translation(foot + Vec3::Y * 0.03).with_scale(Vec3::new(0.55, 0.06, 0.55)));
                put(&a.ring, &a.tip, Transform::from_translation(foot + Vec3::Y * 0.07).with_scale(Vec3::splat(0.24)));
            }
        }
    }
    a.strung = all;
}

/// The first pole, and the cable as it would run from there right now.
pub fn preview(player: Res<Player>, city: Res<CityRes>, mut q: Query<(&Preview, &mut Transform, &mut Visibility)>, time: Res<Time>) {
    let p = &player.sim;
    let pack = p.loadout.back == BackGear::ZipPack && p.lines.len() < shared::protocol::MAX_LINES && player.bot.is_none();
    let line = p.line_start.and_then(|_| p.line_end(&city.world, &player.tune));
    let next = pack.then(|| p.pole_spot(&city.world, &player.tune)).flatten().filter(|at| p.grounded && p.line_start.is_none_or(|s| s.distance(*at) > 1.3));
    let beat = 1.0 + 0.06 * (time.elapsed_secs() * 4.0).sin();
    for (what, mut t, mut v) in &mut q {
        let shown = match (what, p.line_start, line, next) {
            (Preview::Cable, _, Some((a, b)), _) => {
                *t = rod(a, b, 0.035);
                true
            }
            (Preview::First, Some(foot), ..) => {
                *t = rod(foot, foot + Vec3::Y * POLE, 0.08);
                true
            }
            (Preview::Ring, _, _, Some(at)) => {
                *t = Transform::from_translation(at + Vec3::Y * 0.03).with_scale(Vec3::new(0.42, 0.5, 0.42) * beat);
                true
            }
            // Standing somewhere, the other end is in reach: this is where it goes.
            (Preview::Next, _, Some((_, b)), Some(at)) if (b.y - at.y - POLE).abs() < 0.05 => {
                *t = rod(at, at + Vec3::Y * POLE, 0.05);
                true
            }
            _ => false,
        };
        v.set_if_neq(if shown { Visibility::Inherited } else { Visibility::Hidden });
    }
}

pub fn can(player: Res<Player>, mut q: Query<(&mut Transform, &mut Visibility), With<CanView>>) {
    let Ok((mut t, mut v)) = q.single_mut() else { return };
    let Some(c) = &player.sim.can else {
        v.set_if_neq(Visibility::Hidden);
        return;
    };
    v.set_if_neq(Visibility::Inherited);
    t.translation = c.pos;
    t.rotation = Quat::from_euler(EulerRot::XYZ, c.age * TAU * 1.4, c.age * 3.0, 0.4);
}

/// Axes in walls, ours and everyone else's.
pub fn axes(player: Res<Player>, session: Res<Session>, mut q: Query<(&mut Transform, &mut Visibility), With<AxeView>>) {
    let ours = (player.sim.state == MoveState::AxeHang).then(|| player.sim.cable()).flatten().map(|at| (at, player.sim.pos));
    let theirs = session.remotes.values().filter_map(|r| r.shown).filter(|s| s.state == MoveState::AxeHang).filter_map(|s| s.hook.map(|h| (h, s.pos)));
    let mut stuck = ours.into_iter().chain(theirs);
    for (mut t, mut v) in &mut q {
        let Some((at, body)) = stuck.next() else {
            v.set_if_neq(Visibility::Hidden);
            continue;
        };
        v.set_if_neq(Visibility::Inherited);
        // Out of the wall is where the body is.
        let out = Vec3::new(body.x - at.x, 0.0, body.z - at.z).normalize_or(Vec3::Z);
        *t = Transform::from_translation(at).with_rotation(Quat::from_rotation_y(out.x.atan2(out.z)));
    }
}
