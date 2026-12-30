//! Doors: steel ones on roofs, glass ones that slide aside in lobbies, leaves on hinges,
//! and panes that somebody goes through. What each of them is doing, for us and for
//! everybody else in the city, and how that looks and sounds.

use crate::audio::{self, Sfx, Sounds};
use crate::city_view::CityRes;
use crate::player::{MainCamera, Player};
use crate::session::Session;
use crate::settings::Settings;
use crate::toys::{Fixture, Near};
use bevy::light::NotShadowCaster;
use bevy::prelude::*;
use shared::movement::{DOOR_BACK, DoorAct, MoveEvent};
use shared::rng::Rng;
use shared::world::{CollisionWorld, Door, DoorKind};
use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// One leaf of a door: the hinge everything on it turns round, or the place it slides from.
/// Its own +X runs from there to the middle of the door.
#[derive(Component)]
pub struct Leaf {
    index: usize,
    rest: Transform,
    /// The way through the door, and which way along the wall this leaf moves aside.
    normal: Vec3,
    aside: Vec3,
    width: f32,
    height: f32,
    kind: DoorKind,
}

/// Interactive Foundry red lever pivoting arm linked to a `DoorKind::Blast` gate.
#[derive(Component)]
pub struct LeverHandle {
    door: usize,
    rest_rot: Quat,
}

/// Status lamp above an interactive Foundry lever (red locked -> green open).
#[derive(Component)]
pub struct LeverLamp(usize);

/// What has been done to a door, how long ago, and which way whoever did it was going.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Way {
    act: DoorAct,
    age: f32,
    going: f32,
}

/// Doors that are not simply shut.
#[derive(Resource, Default)]
pub struct Opened {
    ways: HashMap<usize, Way>,
    /// Shut by somebody else while we stand in it: done as soon as we are out of there.
    late: Vec<usize>,
    /// Set by trial/mission/race/match start to regenerate all smashed panes immediately.
    reset_pending: bool,
}

impl Opened {
    /// Immediately restore all smashed glass panes and shut doors on next tick.
    pub fn request_reset(&mut self) {
        self.reset_pending = true;
    }
}

/// A piece of glass on its way down.
#[derive(Component)]
pub struct Shard {
    vel: Vec3,
    axis: Vec3,
    spin: f32,
    life: f32,
    floor: f32,
}

#[derive(Resource)]
pub struct DoorAssets {
    cube: Handle<Mesh>,
    rod: Handle<Mesh>,
    shards: Vec<Handle<Mesh>>,
    red: Handle<StandardMaterial>,
    plate: Handle<StandardMaterial>,
    metal: Handle<StandardMaterial>,
    dark: Handle<StandardMaterial>,
    glass: Handle<StandardMaterial>,
    /// Broken, it catches the light on every edge.
    broken: Handle<StandardMaterial>,
    leaf: Handle<StandardMaterial>,
    frost: Handle<StandardMaterial>,
    lamp_red: Handle<StandardMaterial>,
    lamp_green: Handle<StandardMaterial>,
    rng: Rng,
}

/// How fast leaves get out of the way, and how long until one is shut again.
const SWING: f32 = 7.5;
const SHUTTING: f32 = 0.55;

pub fn setup(mut commands: Commands, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    let mut plain = |c: Color, rough: f32, metal: f32| mats.add(StandardMaterial { base_color: c, perceptual_roughness: rough, metallic: metal, ..default() });
    let (red, plate) = (plain(Color::linear_rgb(0.42, 0.030, 0.022), 0.48, 0.1), plain(Color::srgb(0.82, 0.83, 0.85), 0.5, 0.1));
    let (metal, dark) = (plain(Color::srgb(0.52, 0.53, 0.55), 0.30, 0.9), plain(Color::srgb(0.085, 0.088, 0.095), 0.42, 0.7));
    let (leaf, frost) = (plain(Color::srgb(0.20, 0.215, 0.235), 0.55, 0.15), plain(Color::srgb(0.80, 0.83, 0.85), 0.7, 0.0));
    let glass = mats.add(StandardMaterial {
        base_color: Color::srgba(0.62, 0.72, 0.74, 0.16),
        perceptual_roughness: 0.04,
        reflectance: 0.55,
        alpha_mode: AlphaMode::Blend,
        cull_mode: None,
        double_sided: true,
        ..default()
    });
    let broken = mats.add(StandardMaterial { base_color: Color::srgba(0.80, 0.92, 0.94, 0.55), perceptual_roughness: 0.12, reflectance: 1.0, alpha_mode: AlphaMode::Blend, cull_mode: None, double_sided: true, ..default() });
    let lamp_red = mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.18, 0.12), emissive: LinearRgba::rgb(1.0, 0.16, 0.10) * 6.0, ..default() });
    let lamp_green = mats.add(StandardMaterial { base_color: Color::srgb(0.18, 1.0, 0.42), emissive: LinearRgba::rgb(0.16, 1.0, 0.40) * 6.0, ..default() });
    commands.insert_resource(DoorAssets {
        cube: meshes.add(Cuboid::new(1.0, 1.0, 1.0)),
        rod: meshes.add(Cylinder::new(0.5, 1.0).mesh().resolution(16)),
        shards: (0..5).map(|k| meshes.add(splinter(k))).collect(),
        red,
        plate,
        metal,
        dark,
        glass,
        broken,
        leaf,
        frost,
        lamp_red,
        lamp_green,
        rng: Rng::new(4711),
    });
    commands.init_resource::<Opened>();
}

/// A broken piece of glass, flat, with a few corners.
fn splinter(k: u64) -> Mesh {
    let mut r = Rng::new(900 + k);
    let n = 3 + k as usize % 3;
    let rim: Vec<Vec3> = (0..n)
        .map(|i| {
            let a = (i as f32 + r.range(-0.28, 0.28)) / n as f32 * TAU;
            Vec3::new(a.cos(), a.sin() * 0.7, 0.0) * r.range(0.55, 1.0)
        })
        .collect();
    let mut at = Vec::new();
    for i in 1..n - 1 {
        at.extend([rim[0], rim[i], rim[i + 1]]);
    }
    let count = at.len();
    Mesh::new(bevy::mesh::PrimitiveTopology::TriangleList, bevy::asset::RenderAssetUsages::RENDER_WORLD)
        .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, at)
        .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, vec![[0.0, 0.0, 1.0]; count])
        .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, vec![[0.0, 0.0]; count])
}

/// The doors of a new city.
pub fn hang(mut commands: Commands, city: Res<CityRes>, a: Res<DoorAssets>, mut opened: ResMut<Opened>, shards: Query<Entity, With<Shard>>) {
    if !city.is_changed() {
        return;
    }
    for e in &shards {
        commands.entity(e).try_despawn();
    }
    *opened = Opened::default();
    for (index, d) in city.city.features.doors.iter().enumerate() {
        let side = Vec3::new(-d.normal.z, 0.0, d.normal.x);
        let range = match d.kind {
            DoorKind::Red => 170.0,
            DoorKind::Pane => 120.0,
            _ => 90.0,
        };
        let two = d.kind == DoorKind::Slide || d.kind == DoorKind::Swing && d.half_width > 0.8;
        let sides: &[f32] = if two { &[-1.0, 1.0] } else { &[-1.0] };
        for s in sides {
            // From this end of the opening to the middle, or right across.
            let along = -side * *s;
            let width = if two { d.half_width } else { d.half_width * 2.0 };
            let rest = Transform::from_translation(d.pos + side * *s * d.half_width).with_rotation(Quat::from_rotation_y(f32::atan2(-along.z, along.x)));
            let leaf = Leaf { index, rest, normal: d.normal, aside: -along, width, height: d.height, kind: d.kind };
            let mut e = commands.spawn((Fixture, Near::new(d.pos, range), leaf, rest, Visibility::default()));
            e.with_children(|p| dress(p, &a, d, width));
        }
    }
    // Interactive Foundry levers linked to `DoorKind::Blast` gates.
    for l in &city.city.features.levers {
        let base_rot = Quat::from_rotation_y(f32::atan2(l.normal.x, l.normal.z));
        let rest_rot = Quat::from_rotation_x(-0.55);
        commands
            .spawn((Fixture, Near::new(l.pos, 140.0), Transform::from_translation(l.pos).with_rotation(base_rot), Visibility::default()))
            .with_children(|p| {
                // Dark steel console pedestal & housing.
                p.spawn((Mesh3d(a.cube.clone()), MeshMaterial3d(a.dark.clone()), Transform::from_xyz(0.0, 0.65, -0.10).with_scale(Vec3::new(0.52, 1.30, 0.34))));
                p.spawn((Mesh3d(a.cube.clone()), MeshMaterial3d(a.metal.clone()), Transform::from_xyz(0.0, 1.15, 0.08).with_scale(Vec3::new(0.40, 0.56, 0.14))));
                // Status lamp (flips red -> green when pulled).
                p.spawn((LeverLamp(l.door), Mesh3d(a.cube.clone()), MeshMaterial3d(a.lamp_red.clone()), Transform::from_xyz(0.0, 1.54, 0.06).with_scale(Vec3::new(0.28, 0.12, 0.16))));
                // Pivoting crimson handle bar.
                p.spawn((LeverHandle { door: l.door, rest_rot }, Transform::from_xyz(0.0, 1.10, 0.16).with_rotation(rest_rot), Visibility::default())).with_children(|h| {
                    h.spawn((Mesh3d(a.rod.clone()), MeshMaterial3d(a.metal.clone()), Transform::from_xyz(0.0, 0.28, 0.0).with_scale(Vec3::new(0.055, 0.56, 0.055))));
                    h.spawn((Mesh3d(a.rod.clone()), MeshMaterial3d(a.red.clone()), Transform::from_xyz(0.0, 0.56, 0.0).with_rotation(Quat::from_rotation_z(FRAC_PI_2)).with_scale(Vec3::new(0.11, 0.34, 0.11))));
                });
            });
    }
}

/// Everything on one leaf, in the leaf's own space.
fn dress(p: &mut ChildSpawnerCommands, a: &DoorAssets, d: &Door, width: f32) {
    let (w, h) = (width - 0.015, d.height - 0.03);
    let mut put = |m: &Handle<Mesh>, c: &Handle<StandardMaterial>, at: [f32; 3], s: [f32; 3]| {
        let mut e = p.spawn((Mesh3d(m.clone()), MeshMaterial3d(c.clone()), Transform::from_translation(at.into()).with_scale(s.into())));
        if *c == a.glass {
            e.try_insert(NotShadowCaster);
        }
    };
    let m = w * 0.5;
    match d.kind {
        DoorKind::Red => {
            put(&a.cube, &a.red, [m, h * 0.5, 0.0], [w, h, 0.055]);
            for z in [-0.031, 0.031] {
                // A pressed panel, the kick plate, and the bar across it.
                put(&a.cube, &a.red, [m, h * 0.74, z], [w * 0.72, h * 0.32, 0.010]);
                put(&a.cube, &a.plate, [m, h * 0.74, z * 1.16], [w * 0.40, h * 0.10, 0.006]);
                put(&a.cube, &a.metal, [m, 0.17, z], [w * 0.92, 0.28, 0.006]);
                put(&a.cube, &a.metal, [m, h * 0.44, z * 2.4], [w * 0.80, 0.040, 0.030]);
                for x in [0.12, 0.88] {
                    put(&a.cube, &a.dark, [w * x, h * 0.44, z * 1.7], [0.05, 0.075, 0.055]);
                }
            }
            for y in [0.16, 0.5, 0.84] {
                put(&a.rod, &a.metal, [0.0, h * y, 0.0], [0.034, 0.13, 0.034]);
            }
        }
        DoorKind::Slide => {
            put(&a.cube, &a.glass, [m, h * 0.5, 0.0], [w - 0.05, h - 0.10, 0.012]);
            // Slim rails all round, a heavier one at the foot.
            put(&a.cube, &a.dark, [m, 0.055, 0.0], [w, 0.11, 0.042]);
            put(&a.cube, &a.dark, [m, h - 0.03, 0.0], [w, 0.06, 0.042]);
            for x in [0.020, w - 0.020] {
                put(&a.cube, &a.dark, [x, h * 0.5, 0.0], [0.040, h, 0.040]);
            }
            for z in [-0.052, 0.052] {
                put(&a.rod, &a.metal, [w - 0.10, 1.08, z], [0.026, 0.90, 0.026]);
                for y in [0.70, 1.46] {
                    put(&a.cube, &a.metal, [w - 0.10, y, z * 0.55], [0.020, 0.020, 0.052]);
                }
            }
            // The line that keeps people from walking into it.
            for (y, t) in [(1.02, 0.018), (1.54, 0.050)] {
                put(&a.cube, &a.frost, [m, y, 0.0], [w - 0.09, t, 0.014]);
            }
        }
        DoorKind::Swing => {
            // A closed leaf with a tall slot of glass beside the handle.
            let slot = [w - 0.30, w - 0.16];
            put(&a.cube, &a.leaf, [slot[0] * 0.5, h * 0.5, 0.0], [slot[0], h, 0.045]);
            put(&a.cube, &a.leaf, [(slot[1] + w) * 0.5, h * 0.5, 0.0], [w - slot[1], h, 0.045]);
            for (lo, hi) in [(0.0, 0.62), (h - 0.30, h)] {
                put(&a.cube, &a.leaf, [(slot[0] + slot[1]) * 0.5, (lo + hi) * 0.5, 0.0], [slot[1] - slot[0], hi - lo, 0.045]);
            }
            put(&a.cube, &a.glass, [(slot[0] + slot[1]) * 0.5, (h + 0.32) * 0.5, 0.0], [slot[1] - slot[0], h - 0.92, 0.010]);
            for z in [-0.026, 0.026] {
                put(&a.cube, &a.metal, [m, 0.13, z], [w - 0.05, 0.22, 0.004]);
                put(&a.cube, &a.metal, [w - 0.075, 1.03, z * 1.2], [0.045, 0.16, 0.012]);
                put(&a.cube, &a.metal, [w - 0.135, 1.05, z * 2.5], [0.13, 0.020, 0.018]);
            }
        }
        DoorKind::Blast => {
            // Heavy armored industrial Foundry blast gate (opened by linked red lever).
            put(&a.cube, &a.dark, [m, h * 0.5, 0.0], [w, h, 0.18]);
            for y in [0.28, h * 0.5, h - 0.28] {
                put(&a.cube, &a.metal, [m, y, 0.0], [w * 0.96, 0.14, 0.22]);
            }
            for x in [0.22, 0.5, 0.78] {
                put(&a.cube, &a.red, [w * x, h * 0.22, 0.0], [w * 0.14, 0.16, 0.23]);
            }
        }
        DoorKind::Pane => {
            put(&a.cube, &a.glass, [m, h * 0.5, 0.0], [w, h, 0.012]);
            for (x, y, s) in [(m, 0.02, [w, 0.04, 0.050]), (m, h - 0.02, [w, 0.04, 0.050]), (0.02, h * 0.5, [0.04, h, 0.050]), (w - 0.02, h * 0.5, [0.04, h, 0.050])] {
                put(&a.cube, &a.dark, [x, y, 0.0], s);
            }
        }
    }
}

/// How loud something is from this far off.
fn heard(far: f32) -> f32 {
    (1.0 / (1.0 + (far / 7.0).powi(2))).max(0.0) * (far < 60.0) as u8 as f32
}

/// How far open a leaf stands, from nought to one, this long after something was done to it.
fn ajar(act: DoorAct, age: f32) -> f32 {
    match act {
        DoorAct::Open | DoorAct::Smash => 1.0 - (-age * SWING).exp(),
        // Off quickly, and the last bit gently against the frame.
        DoorAct::Shut => (1.0 - age / SHUTTING).clamp(0.0, 1.0).powf(1.6),
    }
}

/// Doors do what was done to them, whoever did it; and those that were smashed are back
/// after a while, once nobody stands there.
#[allow(clippy::too_many_arguments)]
pub fn work(
    mut commands: Commands,
    player: Res<Player>,
    mut session: ResMut<Session>,
    city: Res<CityRes>,
    mut a: ResMut<DoorAssets>,
    (mut opened, sounds, settings): (ResMut<Opened>, Option<Res<Sounds>>, Res<Settings>),
    mut q: Query<(&Leaf, &mut Transform, &mut Visibility), (Without<MainCamera>, Without<LeverHandle>)>,
    mut levers: Query<(&LeverHandle, &mut Transform), (Without<MainCamera>, Without<Leaf>)>,
    mut lamps: Query<(&LeverLamp, &mut MeshMaterial3d<StandardMaterial>)>,
    cam: Query<&Transform, (With<MainCamera>, Without<Leaf>, Without<LeverHandle>)>,
    time: Res<Time>,
) {
    let (doors, world) = (&city.city.features.doors, &city.world);
    let ear = cam.single().map_or(player.sim.pos, |c| c.translation);
    let o = &mut *opened;
    if o.reset_pending {
        o.reset_pending = false;
        o.ways.clear();
        o.late.clear();
        world.reset_doors();
    }
    for w in o.ways.values_mut() {
        w.age += time.delta_secs();
    }
    let mut news: Vec<(usize, Way)> = Vec::new();
    for e in &player.events {
        match e {
            MoveEvent::Door { index, act } => {
                if let Some(d) = doors.get(*index) {
                    let v = player.sim.vel.dot(d.normal);
                    let going = if v.abs() > 0.5 { v.signum() } else { (d.pos - player.sim.pos).dot(d.normal).signum() };
                    news.push((*index, Way { act: *act, age: 0.0, going }));
                    o.late.retain(|l| l != index);
                    if let Some(net) = &mut session.net {
                        net.door(*index, *act);
                    }
                }
            }
            MoveEvent::LeverPulled { door, .. } if *door < doors.len() => {
                news.push((*door, Way { act: DoorAct::Open, age: 0.0, going: 1.0 }));
                o.late.retain(|l| l != door);
                if let Some(net) = &mut session.net {
                    net.door(*door, DoorAct::Open);
                }
            }
            _ => {}
        }
    }
    for (index, act, ago) in std::mem::take(&mut session.doors) {
        if index >= doors.len() || act == DoorAct::Smash && ago >= DOOR_BACK {
            continue;
        }
        o.late.retain(|l| *l != index);
        if act == DoorAct::Shut {
            o.late.push(index);
        } else {
            world.set_door(index, true);
            news.push((index, Way { act, age: ago, going: if index % 2 == 0 { 1.0 } else { -1.0 } }));
        }
    }
    // Smashed ones that are due, and those somebody else has shut.
    o.late.extend(o.ways.iter().filter(|(_, w)| w.act == DoorAct::Smash && w.age > DOOR_BACK).map(|(i, _)| *i));
    let sim = &player.sim;
    let mut late = std::mem::take(&mut o.late);
    late.retain(|&index| {
        world.set_door(index, false);
        if sim.stands_in(world) {
            world.set_door(index, true);
            return true;
        }
        match o.ways.get(&index) {
            // Put back while nobody looks: there is nothing to see or hear of it.
            Some(w) if w.act == DoorAct::Smash => drop(o.ways.remove(&index)),
            _ => news.push((index, Way { act: DoorAct::Shut, age: 0.0, going: 1.0 })),
        }
        false
    });
    late.sort_unstable();
    late.dedup();
    o.late = late;

    for (index, way) in news {
        let d = &doors[index];
        // Pushed again half way, it goes on from there. Nearly: from the nearest moment.
        let way = match o.ways.get(&index) {
            Some(w) if way.act == DoorAct::Shut && w.act == DoorAct::Open => Way { age: SHUTTING * (1.0 - ajar(w.act, w.age).powf(1.0 / 1.6)), going: w.going, ..way },
            Some(w) if way.act == DoorAct::Open && w.act == DoorAct::Shut => Way { age: -(1.0 - ajar(w.act, w.age).min(0.99)).ln() / SWING, going: w.going, ..way },
            _ => way,
        };
        o.ways.insert(index, way);
        if way.act == DoorAct::Smash && d.kind == DoorKind::Pane && way.age < 1.0 {
            shatter(&mut commands, &mut a, d, sim.vel);
        }
        let Some(sounds) = sounds.as_ref().filter(|_| way.age < 1.0) else { continue };
        let v = settings.audio.master * settings.audio.sfx * heard((d.pos + Vec3::Y).distance(ear));
        let mut out = |s: Sfx, volume: f32, speed: f32| audio::play(&mut commands, sounds, s, volume * v, speed);
        match (way.act, d.kind) {
            (DoorAct::Smash, DoorKind::Pane) => {
                out(Sfx::Shatter, 1.0, 1.0);
                out(Sfx::Latch, 0.35, 1.45);
            }
            (DoorAct::Smash, _) => out(Sfx::Smash, 0.9, 1.0),
            (DoorAct::Open, DoorKind::Slide) => out(Sfx::Slide, 0.65, 1.06),
            (DoorAct::Shut, DoorKind::Slide) => out(Sfx::Slide, 0.65, 0.92),
            (DoorAct::Open, _) => out(Sfx::Latch, 0.75, 1.0),
            (DoorAct::Shut, _) => out(Sfx::Shut, 0.80, 1.0),
        }
    }
    o.ways.retain(|_, w| w.act != DoorAct::Shut || w.age < SHUTTING);

    for (leaf, mut t, mut v) in &mut q {
        let Some(w) = o.ways.get(&leaf.index) else {
            if *t != leaf.rest {
                *t = leaf.rest;
                v.set_if_neq(Visibility::Inherited);
            }
            continue;
        };
        let k = ajar(w.act, w.age);
        match (w.act, leaf.kind) {
            (DoorAct::Smash, DoorKind::Red) => {
                // Off its hinges and end over end, then gone until it is put back.
                let (age, way) = (w.age, w.going);
                let fall = (age * 1.9).min(1.0);
                let axis = leaf.normal.cross(Vec3::Y) * -way;
                let spin = Quat::from_axis_angle(axis.normalize_or(Vec3::X), fall * (FRAC_PI_2 - 0.03)) * Quat::from_rotation_y((1.0 - fall) * age * 1.2 * way);
                t.translation = leaf.rest.translation + leaf.normal * way * (8.5 * (1.0 - (-age * 4.5).exp())) + Vec3::Y * ((age * 3.0).min(1.0) * PI).sin().max(0.0) * 0.35 + Vec3::Y * 0.05;
                t.rotation = spin * leaf.rest.rotation;
                if age > 6.0 {
                    v.set_if_neq(Visibility::Hidden);
                }
            }
            (_, DoorKind::Pane) => {
                v.set_if_neq(Visibility::Hidden);
            }
            // Into the wall beside it, all but the handle.
            (_, DoorKind::Slide) => t.translation = leaf.rest.translation + leaf.aside * k * (leaf.width - 0.16),
            // Heavy Foundry blast gate slides smoothly upward!
            (_, DoorKind::Blast) => t.translation = leaf.rest.translation + Vec3::Y * k * (leaf.height - 0.18),
            _ => {
                // Away from whoever pushed it.
                let turn = -w.going * leaf.normal.cross(-leaf.aside).y.signum();
                t.rotation = Quat::from_rotation_y(turn * k * 1.72) * leaf.rest.rotation;
                t.translation = leaf.rest.translation;
            }
        }
    }
    for (lh, mut t) in &mut levers {
        let open = world.door_open(lh.door);
        let target = if open { lh.rest_rot * Quat::from_rotation_x(1.25) } else { lh.rest_rot };
        t.rotation = t.rotation.slerp(target, (12.0 * time.delta_secs()).min(1.0));
    }
    for (ll, mut mat) in &mut lamps {
        let want = if world.door_open(ll.0) { &a.lamp_green } else { &a.lamp_red };
        if mat.0 != *want {
            mat.0 = want.clone();
        }
    }
}

/// A pane in sparkling ballistic shards flying forward along the runner's burst cone.
fn shatter(commands: &mut Commands, a: &mut DoorAssets, d: &Door, vel: Vec3) {
    let side = Vec3::new(-d.normal.z, 0.0, d.normal.x);
    let fwd = if vel.length_squared() > 1.0 { vel.normalize() } else { d.normal };
    let base_speed = vel.length().clamp(8.0, 28.0);
    let a = &mut *a;
    for k in 0..76 {
        let r = &mut a.rng;
        let at = d.pos + side * r.range(-1.0, 1.0) * d.half_width + Vec3::Y * r.range(0.08, d.height);
        let spread = side * r.range(-2.6, 2.6) + Vec3::Y * r.range(-0.4, 2.2) + fwd * r.range(-0.4, 2.0);
        let life = r.range(1.2, 2.5);
        commands.spawn((
            Shard {
                vel: fwd * (base_speed * r.range(0.35, 0.92)) + spread,
                axis: Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0)).normalize_or(Vec3::X),
                spin: r.range(5.0, 22.0),
                life,
                floor: d.pos.y,
            },
            Mesh3d(a.shards[k % a.shards.len()].clone()),
            MeshMaterial3d(a.broken.clone()),
            Transform::from_translation(at).with_rotation(Quat::from_rotation_y(r.range(0.0, TAU))).with_scale(Vec3::splat(r.range(0.04, 0.24))),
            NotShadowCaster,
        ));
    }
}

pub fn shards(mut commands: Commands, city: Res<CityRes>, mut q: Query<(Entity, &mut Shard, &mut Transform)>, time: Res<Time>) {
    let dt = time.delta_secs().min(0.05);
    for (e, mut s, mut t) in &mut q {
        s.life -= dt;
        if s.life <= 0.0 {
            commands.entity(e).try_despawn();
            continue;
        }
        s.vel.y -= 14.0 * dt;
        t.translation += s.vel * dt;
        // Over the sill it goes on down; on a floor it skips once or twice and lies there.
        if s.vel.y < 0.0 && t.translation.y < s.floor + 0.03 && city.world.cast_ray(t.translation + Vec3::Y * 0.3, Vec3::NEG_Y, 0.36).is_some() {
            s.vel *= Vec3::new(0.45, -0.24, 0.45);
            s.spin *= 0.35;
        }
        let (axis, turn) = (s.axis, s.spin * dt);
        t.rotate(Quat::from_axis_angle(axis, turn));
        if s.life < 0.3 {
            t.scale *= 1.0 - (dt / s.life.max(dt)).min(1.0) * 0.5;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_open_and_shut_without_a_jump() {
        for w in (0..200).map(|k| k as f32 * 0.005).collect::<Vec<_>>().windows(2) {
            for act in [DoorAct::Open, DoorAct::Shut] {
                assert!((ajar(act, w[0]) - ajar(act, w[1])).abs() < 0.05, "{act:?} at {}", w[0]);
            }
            assert!(ajar(DoorAct::Open, w[1]) >= ajar(DoorAct::Open, w[0]) && ajar(DoorAct::Shut, w[1]) <= ajar(DoorAct::Shut, w[0]));
        }
        assert_eq!((ajar(DoorAct::Open, 0.0), ajar(DoorAct::Shut, 0.0), ajar(DoorAct::Shut, SHUTTING)), (0.0, 1.0, 0.0));
        assert!(ajar(DoorAct::Open, 0.4) > 0.94);
    }

    #[test]
    fn doors_far_away_are_not_heard() {
        assert!(heard(1.0) > 0.9 && heard(20.0) < 0.15 && heard(61.0) == 0.0);
    }
}
