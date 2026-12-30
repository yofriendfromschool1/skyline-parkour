//! What gear looks like in the world: shock rings, air cones, afterimages, spring
//! pads and the phase hologram. Other players' gear raises the same effects.

use crate::player::{MainCamera, Player};
use crate::rig::{self, Drive, RigInput, RigMeshes};
use crate::session::Session;
use bevy::light::{NotShadowCaster, NotShadowReceiver};
use bevy::prelude::*;
use shared::glam::Vec3Swizzles;
use shared::loadout::skin;
use shared::movement::*;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    /// Off a wall by rail: rings along the way out.
    Mag,
    /// The same shock as the player who made it sees it.
    Sweep,
    /// A punch of air: a cone and rings ahead of the fist.
    Pulse,
    /// Gone from here (`at`) to there (`dir` is the way between).
    Blink,
    Reset,
    Jets,
    Spring,
    /// Speed turned on the spot: a dart of light and rings the way it went.
    Pierce,
    /// A fall cut off at the ground.
    Parry,
    /// A leg kicking straight up.
    Upshift,
    /// Something let loose.
    Burst,
    /// Somebody else's can, thrown this way.
    Can,
}

#[derive(Message, Clone, Copy, Debug)]
pub struct Show {
    pub kind: Kind,
    pub at: Vec3,
    pub dir: Vec3,
    pub color: [f32; 3],
}

/// Something that grows, thins out and is gone.
#[derive(Component)]
pub struct Wave {
    age: f32,
    /// Before it appears, and how long it lasts.
    delay: f32,
    life: f32,
    from: Vec3,
    to: Vec3,
    drift: Vec3,
    color: LinearRgba,
    alpha: f32,
}

/// The runner's shape left behind for a moment.
#[derive(Component)]
pub struct Echo {
    age: f32,
    delay: f32,
    life: f32,
    alpha: f32,
    glass: Handle<StandardMaterial>,
}

/// A spring pad: which one, counted over everyone's.
#[derive(Component)]
pub struct Pad;

#[derive(Component)]
pub struct Hologram;

/// Where the next punch of air goes.
#[derive(Component)]
pub struct PulseAim;

#[derive(Resource)]
pub struct KitAssets {
    ring: Handle<Mesh>,
    hoop: Handle<Mesh>,
    cone: Handle<Mesh>,
    disc: Handle<Mesh>,
    coil: Handle<Mesh>,
    metal: Handle<StandardMaterial>,
    glow: Handle<StandardMaterial>,
    /// Pads on the ground right now, so they are only rebuilt when they change.
    pads: Vec<Vec3>,
}

pub const PHASE: [f32; 3] = [0.35, 0.20, 1.0];
const RESET: [f32; 3] = [0.05, 0.85, 1.0];
const AIR: [f32; 3] = [0.75, 0.92, 1.0];

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let holo = mats.add(StandardMaterial {
        base_color: Color::linear_rgba(PHASE[0], PHASE[1], PHASE[2], 0.30),
        emissive: LinearRgba::rgb(PHASE[0], PHASE[1], PHASE[2]) * 5.0,
        alpha_mode: AlphaMode::Add,
        ..default()
    });
    let body = meshes.add(Capsule3d::new(0.33, 1.05).mesh().longitudes(20).latitudes(10).build());
    let ring = meshes.add(Torus { minor_radius: 0.03, major_radius: 0.5 }.mesh().minor_resolution(8).major_resolution(48));
    commands
        .spawn((Hologram, Transform::default(), Visibility::Hidden))
        .with_children(|p| {
            p.spawn((Mesh3d(body), MeshMaterial3d(holo.clone()), Transform::from_xyz(0.0, 0.9, 0.0), NotShadowCaster, NotShadowReceiver));
            for (y, s) in [(0.04, 1.5), (0.04, 1.1)] {
                p.spawn((Mesh3d(ring.clone()), MeshMaterial3d(holo.clone()), Transform::from_xyz(0.0, y, 0.0).with_scale(Vec3::new(s, 0.6, s)), NotShadowCaster, NotShadowReceiver));
            }
        });
    let faint = mats.add(StandardMaterial { base_color: Color::linear_rgba(AIR[0], AIR[1], AIR[2], 0.20), unlit: true, alpha_mode: AlphaMode::Add, fog_enabled: false, cull_mode: None, ..default() });
    commands.spawn((PulseAim, Transform::default(), Visibility::Hidden)).with_children(|p| {
        // Three chevrons pointing the way.
        for k in 0..3 {
            for side in [-1.0f32, 1.0] {
                let t = Transform::from_xyz(side * 0.085, k as f32 * 0.42, 0.0).with_rotation(Quat::from_rotation_z(side * 0.85)).with_scale(Vec3::new(0.018, 0.25 - k as f32 * 0.05, 0.018));
                p.spawn((Mesh3d(meshes.add(Cuboid::new(1.0, 1.0, 1.0))), MeshMaterial3d(faint.clone()), t, NotShadowCaster, NotShadowReceiver));
            }
        }
    });
    commands.insert_resource(KitAssets {
        cone: meshes.add(ConicalFrustum { radius_top: 0.5, radius_bottom: 0.12, height: 1.0 }.mesh().resolution(28)),
        disc: meshes.add(Cylinder::new(0.5, 1.0).mesh().resolution(32)),
        coil: meshes.add(Torus { minor_radius: 0.045, major_radius: 0.5 }.mesh().minor_resolution(8).major_resolution(28)),
        metal: mats.add(StandardMaterial { base_color: Color::srgb(0.16, 0.17, 0.20), perceptual_roughness: 0.35, metallic: 0.8, ..default() }),
        glow: mats.add(StandardMaterial { base_color: Color::srgb(0.2, 1.0, 0.55), emissive: LinearRgba::rgb(0.05, 1.0, 0.35) * 7.0, ..default() }),
        ring,
        // Thin enough to grow past the camera.
        hoop: meshes.add(Torus { minor_radius: 0.008, major_radius: 0.5 }.mesh().minor_resolution(6).major_resolution(72)),
        pads: Vec::new(),
    });
}

/// The local player's own gear, in the same words as everyone else's.
fn own(player: &Player) -> Vec<Show> {
    let glow = skin(player.loadout.left_skin).glow;
    let at = player.sim.pos + Vec3::Y * 1.0;
    let mut out = Vec::new();
    for e in &player.events {
        // The rings go off behind the player's back; one more sweeps past the eyes.
        if let MoveEvent::Spark(_) = e {
            let look = Vec3::new(-player.yaw.sin() * player.pitch.cos(), player.pitch.sin(), -player.yaw.cos() * player.pitch.cos());
            out.push(Show { kind: Kind::Sweep, at: player.sim.anchor() + Vec3::Y * player.sim.eye_height() + look * 2.6, dir: look, color: glow });
        }
        let (kind, at, dir, color) = match e {
            MoveEvent::Spark(p) => (Kind::Mag, *p, player.sim.vel.normalize_or(Vec3::Y), glow),
            MoveEvent::Pulse(d) => (Kind::Pulse, at + *d * 0.9, *d, AIR),
            MoveEvent::Blink { from, to } => (Kind::Blink, *from, *to - *from, PHASE),
            MoveEvent::Reset => (Kind::Reset, at, Vec3::Y, RESET),
            MoveEvent::Jets => (Kind::Jets, player.sim.pos, Vec3::NEG_Y, [1.0, 0.55, 0.15]),
            MoveEvent::Trick(Trick::SpringPad) => (Kind::Spring, player.sim.pos, Vec3::Y, [0.1, 1.0, 0.45]),
            MoveEvent::Trick(Trick::SpringVault) => (Kind::Spring, player.sim.pos, player.sim.vel.normalize_or(Vec3::Y), [0.85, 0.90, 1.0]),
            MoveEvent::Trick(Trick::CanHop) => (Kind::Spring, player.sim.pos, Vec3::Y, [0.15, 1.0, 0.4]),
            MoveEvent::Pierce(d) => (Kind::Pierce, at + *d * 1.2, *d, glow),
            MoveEvent::Parry(p) => (Kind::Parry, *p, Vec3::Y, PHASE),
            MoveEvent::Through { from, to } => (Kind::Blink, *from, (*to - *from).clamp_length_max(6.0), PHASE),
            MoveEvent::Upshift => (Kind::Upshift, player.sim.pos, Vec3::Y, [1.0, 0.45, 0.10]),
            MoveEvent::Uncapped(_) => (Kind::Burst, at, Vec3::Y, [1.0, 0.45, 0.10]),
            MoveEvent::RocketBlast(p) => (Kind::Burst, *p, Vec3::Y, [1.0, 0.48, 0.10]),
            MoveEvent::Updraft => (Kind::Pulse, player.sim.pos + Vec3::Y * 0.4, Vec3::Y, AIR),
            MoveEvent::Afterboost { good: true, .. } => (Kind::Sweep, player.sim.pos + Vec3::Y * 1.2, player.sim.vel.normalize_or(Vec3::NEG_Z), [0.18, 0.94, 1.0]),
            MoveEvent::PoolSplash(p) => (Kind::Spring, *p, Vec3::Y, [0.16, 0.80, 1.0]),
            MoveEvent::DropkickHit(p) => (Kind::Burst, *p, player.sim.vel.normalize_or(Vec3::Y), [1.0, 0.24, 0.28]),
            MoveEvent::SpringHook => (Kind::Spring, player.sim.pos, Vec3::Y, [0.35, 1.0, 0.72]),
            _ => continue,
        };
        out.push(Show { kind, at, dir, color });
    }
    out
}

const ECHOES: usize = 5;

pub fn show(mut commands: Commands, player: Res<Player>, mut heard: MessageReader<Show>, assets: Res<KitAssets>, rig_meshes: Res<RigMeshes>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut echoes = Vec::new();
    for s in own(&player).into_iter().chain(heard.read().copied()) {
        let c = LinearRgba::rgb(s.color[0], s.color[1], s.color[2]);
        let dir = s.dir.normalize_or(Vec3::Y);
        let face = Quat::from_rotation_arc(Vec3::Y, dir);
        let mut wave = |mesh: &Handle<Mesh>, at: Vec3, rot: Quat, from: Vec3, to: Vec3, drift: Vec3, (delay, life, alpha): (f32, f32, f32)| {
            let mat = mats.add(StandardMaterial { base_color: Color::NONE, emissive: LinearRgba::BLACK, alpha_mode: AlphaMode::Add, cull_mode: None, fog_enabled: false, ..default() });
            commands.spawn((
                Wave { age: 0.0, delay, life, from, to, drift, color: c, alpha },
                Mesh3d(mesh.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(at).with_rotation(rot).with_scale(Vec3::ZERO),
                NotShadowCaster,
                NotShadowReceiver,
            ));
        };
        let flat = |d: f32, y: f32| Vec3::new(d, y, d);
        match s.kind {
            Kind::Mag => {
                for k in 0..3 {
                    let k = k as f32;
                    wave(&assets.ring, s.at + dir * k * 0.45, face, flat(0.3, 1.0), flat(2.6 - k * 0.5, 0.5), dir * 2.0, (k * 0.035, 0.32, 0.9));
                }
            }
            Kind::Sweep => {
                for k in 0..2 {
                    let k = k as f32;
                    wave(&assets.hoop, s.at, face, flat(0.5, 1.0), flat(6.5, 1.0), Vec3::ZERO, (k * 0.045, 0.30, 0.9 - 0.3 * k));
                }
            }
            Kind::Pulse => {
                wave(&assets.cone, s.at + dir * 0.7, face, Vec3::new(0.3, 0.6, 0.3), Vec3::new(1.9, 2.6, 1.9), dir * 5.0, (0.0, 0.24, 0.22));
                for k in 0..4 {
                    let k = k as f32;
                    wave(&assets.hoop, s.at + dir * (0.4 + k * 0.7), face, flat(0.2, 1.0), flat(1.2 + k * 0.6, 1.0), dir * 6.0, (k * 0.03, 0.26, 1.0));
                }
            }
            Kind::Blink => {
                // Afterimages along the way, the last ones the strongest, and a ring
                // at each end.
                let run = RigInput { state: MoveState::Run, vel: s.dir.normalize_or_zero() * 9.0, yaw: f32::atan2(-s.dir.x, -s.dir.z), pitch: 0.0, since: 0.0, spin: 0.0, riding: false, vault: None, show: 0.0 };
                for k in 0..ECHOES {
                    let k = k as f32 / (ECHOES - 1) as f32;
                    echoes.push((s.at + s.dir * k * 0.94, run, k));
                }
                for end in [s.at, s.at + s.dir] {
                    wave(&assets.ring, end + Vec3::Y * 0.1, Quat::IDENTITY, flat(0.4, 1.0), flat(3.2, 0.4), Vec3::Y * 1.5, (0.0, 0.38, 0.9));
                }
            }
            Kind::Reset => {
                for k in 0..3 {
                    let k = k as f32;
                    wave(&assets.ring, s.at + Vec3::Y * (k - 1.0) * 0.5, Quat::IDENTITY, flat(3.4, 0.6), flat(0.4, 1.2), Vec3::ZERO, (k * 0.05, 0.30, 1.0));
                }
                wave(&assets.ring, s.at, Quat::from_rotation_x(FRAC_PI_2), flat(0.3, 1.0), flat(3.6, 0.4), Vec3::ZERO, (0.16, 0.34, 0.8));
            }
            Kind::Jets => {
                for x in [-0.12, 0.12] {
                    wave(&assets.cone, s.at + Vec3::new(x, -0.25, 0.0), Quat::from_rotation_x(PI), Vec3::new(0.25, 0.3, 0.25), Vec3::new(0.55, 1.5, 0.55), Vec3::NEG_Y * 2.5, (0.0, 0.26, 0.55));
                }
                wave(&assets.ring, s.at, Quat::IDENTITY, flat(0.3, 1.0), flat(2.4, 0.4), Vec3::NEG_Y * 2.0, (0.02, 0.30, 0.8));
            }
            Kind::Pierce => {
                wave(&assets.cone, s.at + dir * 0.6, face * Quat::from_rotation_x(PI), Vec3::new(0.7, 0.4, 0.7), Vec3::new(0.15, 4.5, 0.15), dir * 9.0, (0.0, 0.26, 0.45));
                for k in 0..3 {
                    let k = k as f32;
                    wave(&assets.hoop, s.at + dir * (k * 1.1), face, flat(1.6 - k * 0.3, 1.0), flat(0.3, 1.0), dir * 7.0, (k * 0.035, 0.24, 1.0));
                }
            }
            Kind::Parry => {
                for k in 0..3 {
                    let k = k as f32;
                    wave(&assets.ring, s.at + Vec3::Y * 0.06, Quat::IDENTITY, flat(0.4, 0.6), flat(4.4 - k, 0.25), Vec3::ZERO, (k * 0.05, 0.36, 0.95));
                }
            }
            Kind::Upshift => {
                wave(&assets.cone, s.at, Quat::from_rotation_x(PI), Vec3::new(0.4, 0.5, 0.4), Vec3::new(1.1, 3.4, 1.1), Vec3::NEG_Y * 3.0, (0.0, 0.30, 0.55));
                for k in 0..3 {
                    let k = k as f32;
                    wave(&assets.hoop, s.at + Vec3::Y * (k * 0.9), Quat::IDENTITY, flat(0.4, 1.0), flat(2.6 - k * 0.5, 1.0), Vec3::Y * 5.0, (k * 0.04, 0.32, 1.0));
                }
            }
            Kind::Can => {
                let wave = Wave { age: 0.0, delay: 0.0, life: 1.4, from: Vec3::new(0.11, 0.17, 0.11), to: Vec3::new(0.11, 0.17, 0.11), drift: dir * 9.0 - Vec3::Y * 4.0, color: c, alpha: 0.9 };
                let mat = mats.add(StandardMaterial { base_color: Color::LinearRgba(c), ..default() });
                commands.spawn((wave, Mesh3d(assets.disc.clone()), MeshMaterial3d(mat), Transform::from_translation(s.at).with_scale(Vec3::ZERO)));
            }
            Kind::Burst => {
                for (k, turn) in [Quat::IDENTITY, Quat::from_rotation_x(FRAC_PI_2), Quat::from_rotation_z(FRAC_PI_2)].into_iter().enumerate() {
                    wave(&assets.hoop, s.at, turn, flat(0.3, 1.0), flat(4.2, 1.0), Vec3::ZERO, (k as f32 * 0.04, 0.40, 1.0));
                }
            }
            Kind::Spring => wave(&assets.ring, s.at + Vec3::Y * 0.1, if s.dir.y > 0.9 { Quat::IDENTITY } else { face }, flat(1.2, 1.2), flat(3.4, 0.4), Vec3::Y * 4.0, (0.0, 0.34, 0.9)),
        }
    }
    for (at, run, k) in echoes {
        let glass = mats.add(StandardMaterial { base_color: Color::NONE, alpha_mode: AlphaMode::Add, fog_enabled: false, ..default() });
        let e = rig::echo(&mut commands, &rig_meshes, &mut mats, &glass);
        commands.entity(e).try_insert((
            Echo { age: 0.0, delay: k * 0.05, life: 0.24 + 0.30 * k, alpha: 0.10 + 0.16 * k, glass: glass.clone() },
            Drive(run),
            Transform::from_translation(at),
        ));
    }
}

/// Afterimages thin out and are gone.
pub fn echoes(mut commands: Commands, mut q: Query<(Entity, &mut Echo)>, mut mats: ResMut<Assets<StandardMaterial>>, time: Res<Time>) {
    for (e, mut x) in &mut q {
        x.age += time.delta_secs();
        let k = (x.age - x.delay) / x.life;
        if k >= 1.0 {
            commands.entity(e).try_despawn();
            continue;
        }
        let a = if k < 0.0 { 0.0 } else { x.alpha * (1.0 - k).powi(2) };
        if let Some(mut m) = mats.get_mut(&x.glass) {
            let c = LinearRgba::rgb(PHASE[0], PHASE[1], PHASE[2]);
            m.base_color = Color::LinearRgba(c.with_alpha(a));
            m.emissive = c * 7.0 * a;
        }
    }
}

pub fn fade(mut commands: Commands, mut q: Query<(Entity, &mut Wave, &mut Transform, &MeshMaterial3d<StandardMaterial>)>, mut mats: ResMut<Assets<StandardMaterial>>, time: Res<Time>) {
    let dt = time.delta_secs();
    for (e, mut w, mut t, m) in &mut q {
        w.age += dt;
        let k = (w.age - w.delay) / w.life;
        if k >= 1.0 {
            commands.entity(e).try_despawn();
            continue;
        }
        if k < 0.0 {
            continue;
        }
        let ease = 1.0 - (1.0 - k).powi(3);
        t.scale = w.from.lerp(w.to, ease);
        t.translation += w.drift * dt * (1.0 - k);
        if let Some(mut mat) = mats.get_mut(&m.0) {
            let a = w.alpha * (1.0 - k).powi(2);
            mat.base_color = Color::LinearRgba(w.color.with_alpha(a));
            mat.emissive = w.color * 9.0 * a;
        }
    }
}

/// Keep the pads in the world the same as the ones in the rules, and tell the
/// others when ours change.
pub fn pads(
    mut commands: Commands,
    mut player: ResMut<Player>,
    mut session: ResMut<Session>,
    mut assets: ResMut<KitAssets>,
    old: Query<Entity, With<Pad>>,
    mut sent: Local<Vec<Vec3>>,
) {
    let theirs: Vec<Vec3> = session.remotes.values().flat_map(|r| r.springs.iter().copied()).collect();
    if player.sim.other_springs != theirs {
        player.sim.other_springs = theirs;
    }
    if *sent != player.sim.springs {
        *sent = player.sim.springs.clone();
        if let Some(net) = &mut session.net {
            net.springs(&sent);
        }
    }
    let all: Vec<Vec3> = player.sim.springs.iter().chain(&player.sim.other_springs).copied().collect();
    if assets.pads == all {
        return;
    }
    for e in &old {
        commands.entity(e).try_despawn();
    }
    for at in &all {
        commands.spawn((Pad, Transform::from_translation(*at), Visibility::default())).with_children(|p| {
            let mut put = |mesh: &Handle<Mesh>, mat: &Handle<StandardMaterial>, y: f32, s: Vec3| {
                p.spawn((Mesh3d(mesh.clone()), MeshMaterial3d(mat.clone()), Transform::from_xyz(0.0, y, 0.0).with_scale(s)));
            };
            let d = SPRING_RADIUS * 2.0;
            put(&assets.disc, &assets.metal, 0.02, Vec3::new(d, 0.04, d));
            for (y, k) in [(0.07, 0.62), (0.12, 0.56), (0.17, 0.62)] {
                put(&assets.coil, &assets.metal, y, Vec3::new(d * k, 0.8, d * k));
            }
            put(&assets.disc, &assets.metal, 0.21, Vec3::new(d * 0.80, 0.03, d * 0.80));
            put(&assets.disc, &assets.glow, 0.228, Vec3::new(d * 0.42, 0.012, d * 0.42));
            put(&assets.coil, &assets.glow, 0.225, Vec3::new(d * 0.76, 0.35, d * 0.76));
        });
    }
    assets.pads = all;
}

/// Where the phase boots would land, turning slowly so it reads as not solid.
pub fn hologram(player: Res<Player>, mut q: Query<(&mut Transform, &mut Visibility), With<Hologram>>, cam: Query<&Transform, (With<MainCamera>, Without<Hologram>)>, time: Res<Time>) {
    let Ok((mut t, mut v)) = q.single_mut() else { return };
    let Some(at) = player.sim.blink_target() else {
        v.set_if_neq(Visibility::Hidden);
        return;
    };
    v.set_if_neq(Visibility::Inherited);
    t.translation = at;
    t.rotation = Quat::from_rotation_y(time.elapsed_secs() * 2.0 % TAU);
    // The same size to the eye near and far, within reason.
    let far = cam.single().map_or(10.0, |c| c.translation.xz().distance(at.xz()));
    t.scale = Vec3::splat(1.0 + 0.04 * (1.0 + (time.elapsed_secs() * 9.0).sin()) * (far / 10.0).min(1.5));
}

/// Chevrons ahead of the fist, along the way a punch would throw the runner.
pub fn pulse_aim(player: Res<Player>, mut q: Query<(&mut Transform, &mut Visibility), With<PulseAim>>, cam: Query<&Transform, (With<MainCamera>, Without<PulseAim>)>, time: Res<Time>) {
    let (Ok((mut t, mut v)), Ok(cam)) = (q.single_mut(), cam.single()) else { return };
    let Some(dir) = player.sim.pulse_aim() else {
        v.set_if_neq(Visibility::Hidden);
        return;
    };
    v.set_if_neq(Visibility::Inherited);
    // A little under the line of sight, sliding along it.
    let slide = (time.elapsed_secs() * 1.4).fract() * 0.42;
    t.translation = player.sim.anchor() + Vec3::Y * 0.95 + dir * (1.5 + slide);
    // Flat side toward the camera.
    let side = dir.cross(cam.translation - t.translation).normalize_or(Vec3::X);
    t.rotation = Quat::from_mat3(&Mat3::from_cols(side, dir, side.cross(dir)));
}
