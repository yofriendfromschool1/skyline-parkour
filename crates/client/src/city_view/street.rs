//! The street: kerbs, lanes and crossings, drains and patches, signals, and the crowns of
//! the trees. Nothing here can be bumped into; what can is part of the shared city.

use super::*;
use shared::traffic::{ROAD, kind, signals};
use crate::room::Room;
use crate::rays::AlsoForRays;
use crate::sculpt::{joined, sweep};
use shared::city::{BLOCKS, HALF_EXTENT, KERB, PITCH, Tree, block_center};
use std::f32::consts::{FRAC_PI_2, PI};

/// Road paint, worn from the day it was put down.
const WHITE: Vec3 = Vec3::new(0.56, 0.56, 0.54);
const AMBER: Vec3 = Vec3::new(0.62, 0.36, 0.05);
/// Height of the paint, clear of the asphalt from any distance it can be seen from.
const LIFT: f32 = 0.014;
/// Half of a crossing: from here on the street has its own markings.
const CROSSING: f32 = ROAD + 1.1;

/// Whether an avenue runs into the Spire here, whose plaza covers the middle.
fn blocked(avenue: f32, along: f32) -> bool {
    avenue.abs() < 1.0 && along.abs() < PITCH
}

type Batches = BTreeMap<Key, Batch>;

/// Something flat on the road: `half` and `turn` give its shape, seen from above.
fn flat(batches: &mut Batches, look: Look, at: Vec3, half: Vec2, turn: f32, color: Vec3) {
    let size = chunk(Layer::Detail);
    let b = batches.entry(((at.x / size).floor() as i32, (at.z / size).floor() as i32, Layer::Detail, look)).or_default();
    let (s, c) = turn.sin_cos();
    let (u, v) = (Vec3::new(c, 0.0, s), Vec3::new(-s, 0.0, c));
    let p = [at - u * half.x + v * half.y, at + u * half.x + v * half.y, at + u * half.x - v * half.y, at - u * half.x - v * half.y];
    let scale = scale_of(look);
    // Laid where it is: neighbours never show the same piece of the texture.
    let uv = p.map(|q| Vec2::new((q - at).dot(u) + at.x * 0.37 + at.z * 0.11, (q - at).dot(v) + at.z * 0.29) / scale);
    b.quad(p, Vec3::Y, (u, v), uv, color);
}

/// Walk down every street: the middle of each stretch between two crossings, whether it
/// runs along x, and a way to say "so far along it, so far across it".
fn stretches(mut each: impl FnMut(bool, &dyn Fn(f32, f32) -> Vec3)) {
    for k in 0..=BLOCKS {
        let avenue = (k as f32 - BLOCKS as f32 * 0.5) * PITCH;
        for i in 0..BLOCKS {
            let middle = (i as f32 + 0.5) * PITCH - HALF_EXTENT;
            for along_x in [false, true] {
                if !blocked(avenue, middle) {
                    each(along_x, &|a, o| if along_x { Vec3::new(middle + a, 0.0, avenue + o) } else { Vec3::new(avenue + o, 0.0, middle + a) });
                }
            }
        }
    }
}

pub(super) fn road(batches: &mut Batches, seed: u64) {
    let mut r = Rng::new(seed ^ 0x0057_9EE7);
    let end = PITCH * 0.5 - CROSSING;
    stretches(|along_x, at| {
        // `long` runs down the street whichever way that is.
        let turn = if along_x { 0.0 } else { FRAC_PI_2 };
        let mut line = |a: f32, o: f32, long: f32, wide: f32, c: Vec3| flat(batches, Look::Paint, at(a, o) + Vec3::Y * LIFT, Vec2::new(long, wide), turn, c);
        let (stop, half) = (end - 4.1, ROAD * 0.5);
        for side in [-1.0f32, 1.0] {
            // Two amber lines keep the directions apart, white ones the kerb.
            line(0.0, side * 0.13, stop, 0.055, AMBER);
            line(0.0, side * (ROAD - 0.28), stop, 0.055, WHITE);
            let mut a = -stop + 5.0;
            while a < stop - 4.0 {
                line(a, side * half, 1.5, 0.055, WHITE);
                a += 7.5;
            }
            // Zebra crossings on both ends, a stop line before each, and arrows.
            for k in 0..13 {
                line(side * (end - 1.55), (k as f32 - 6.0) * 0.96, 1.45, 0.25, WHITE);
            }
            // Who drives towards this end keeps to the right.
            let right = if along_x { side } else { -side };
            line(side * stop, right * (half + 0.08), 0.17, half - 0.32, WHITE);
            for lane in [0.5, 1.5] {
                line(side * (stop - 7.0), right * half * lane, 0.85, 0.055, WHITE);
            }
        }
        // Tar in the seams, patches where somebody dug, lids and drains.
        for _ in 0..r.below(3) {
            let (a, o) = (r.range(-32.0, 32.0), (r.below(4) as f32 - 1.5) * half);
            flat(batches, Look::Asphalt, at(a, o) + Vec3::Y * 0.005, Vec2::new(r.range(1.2, 4.5), r.range(0.7, 1.35)), turn, Vec3::splat(r.range(0.55, 0.80)));
        }
        for _ in 0..1 + r.below(2) {
            let p = at(r.range(-34.0, 34.0), (r.below(4) as f32 - 1.5) * half);
            for (radius, high, shade) in [(0.44, 0.010, 0.05), (0.37, 0.013, 0.16)] {
                disc(batches, p + Vec3::Y * high, radius, Vec3::splat(shade));
            }
        }
        for side in [-1.0f32, 1.0] {
            for a in [-26.0, 24.0] {
                let p = at(a, side * (ROAD - 0.24));
                flat(batches, Look::Steel, p + Vec3::Y * 0.010, Vec2::new(0.44, 0.20), turn, Vec3::splat(0.16));
                for k in 0..7 {
                    flat(batches, Look::Paint, at(a + (k as f32 - 3.0) * 0.115, side * (ROAD - 0.24)) + Vec3::Y * 0.013, Vec2::new(0.032, 0.16), turn, Vec3::splat(0.004));
                }
            }
        }
    });
}

/// What stands along the streets: kerbs, lamps and signals. For the eyes and for rays;
/// nobody can bump into it.
pub fn furniture() -> Vec<Solid> {
    let mut all = Vec::new();
    lamps(&mut all);
    posts(&mut all);
    all
}

fn disc(batches: &mut Batches, c: Vec3, radius: f32, color: Vec3) {
    let size = chunk(Layer::Detail);
    let b = batches.entry(((c.x / size).floor() as i32, (c.z / size).floor() as i32, Layer::Detail, Look::Steel)).or_default();
    let at = |k: usize| {
        let (s, co) = (k as f32 / 18.0 * std::f32::consts::TAU).sin_cos();
        c + Vec3::new(co, 0.0, s) * radius
    };
    for k in 0..18 {
        b.tri([c, at(k + 1), at(k)], Vec3::Y, Vec2::new(c.x, c.z), color);
    }
}

/// Stones along the edge of every pavement, with joints, or from further away one long bar
/// a side.
pub fn kerbs(all: &mut Vec<Solid>, stones: bool) {
    let stone = if stones { 3.12 } else { KERB * 2.0 };
    for i in 0..BLOCKS {
        for j in 0..BLOCKS {
            let c = block_center(i, j);
            for side in 0..4 {
                let (out, along) = [(Vec2::X, Vec2::Y), (Vec2::NEG_X, Vec2::Y), (Vec2::Y, Vec2::X), (Vec2::NEG_Y, Vec2::X)][side];
                let n = (KERB * 2.0 / stone).round() as i32;
                for k in 0..n {
                    let a = (k as f32 + 0.5) / n as f32 * KERB * 2.0 - KERB;
                    let m = c + out * (KERB - 0.09) + along * a;
                    let flat_ = |l: f32, w: f32, h: f32| (along.abs() * l + out.abs() * w).extend(h).xzy();
                    let s = Solid::block(Vec3::new(m.x, 0.085, m.y), flat_(KERB / n as f32 - 0.008, 0.10, 0.105), Surface::Concrete, Role::Decor);
                    all.push(s);
                }
            }
        }
    }
}

/// Lamp posts along every avenue: where each stands, and the lamp at the end of its arm.
fn posts_of_lamps(mut each: impl FnMut(&dyn Fn(f32, f32) -> Vec3, f32)) {
    const EVERY: f32 = 25.0;
    for k in 0..=BLOCKS {
        let avenue = (k as f32 - BLOCKS as f32 * 0.5) * PITCH;
        for i in 0..(HALF_EXTENT * 2.0 / EVERY) as i32 {
            let along = -HALF_EXTENT + (i as f32 + 0.5) * EVERY;
            let side = if i % 2 == 0 { 1.0 } else { -1.0 };
            for swap in [false, true] {
                if !blocked(avenue, along) {
                    // Metres from the post towards the road, and height.
                    each(&|o, y| { let a = avenue + side * (ROAD + 0.55 - o); if swap { Vec3::new(a, y, along) } else { Vec3::new(along, y, a) } }, if swap { 1.0 } else { 0.0 });
                }
            }
        }
    }
}

fn lamps(all: &mut Vec<Solid>) {
    posts_of_lamps(|at, swap| {
        let half = |o: f32, y: f32, l: f32| if swap > 0.5 { Vec3::new(o, y, l) } else { Vec3::new(l, y, o) };
        all.push(Solid::cylinder(at(0.0, 0.30), 0.13, 0.14, Surface::Metal, Role::Decor));
        all.push(Solid::cylinder(at(0.0, 3.5), 0.065, 3.3, Surface::Metal, Role::Decor));
        all.push(Solid::block(at(0.85, 6.78), half(0.90, 0.035, 0.045), Surface::Metal, Role::Decor));
        all.push(Solid::block(at(1.55, 6.77), half(0.42, 0.045, 0.14), Surface::Metal, Role::Decor));
        all.push(Solid::block(at(1.55, 6.715), half(0.34, 0.012, 0.10), Surface::NeonAmber, Role::Decor));
        // A bowl of glass under it, in a rim, with the driver box on top and a sleeve on the arm.
        all.push(Solid::block(at(1.55, 6.655), half(0.36, 0.050, 0.115), Surface::Pane, Role::Decor));
        all.push(Solid::block(at(1.55, 6.600), half(0.27, 0.008, 0.080), Surface::Pane, Role::Decor));
        for o in [1.165, 1.935] {
            all.push(Solid::block(at(o, 6.665), half(0.018, 0.062, 0.125), Surface::Metal, Role::Decor));
        }
        all.push(Solid::block(at(1.42, 6.84), half(0.16, 0.030, 0.085), Surface::Duct, Role::Decor));
        all.push(Solid::block(at(0.06, 6.78), half(0.10, 0.075, 0.075), Surface::Duct, Role::Decor));
    });
}

/// The pool of light under each of them, for lighting that knows no lamps.
pub(super) fn pools(batches: &mut Batches) {
    const N: usize = 18;
    posts_of_lamps(|at, _| {
        // Just above the pavement, so that one flat disc covers road and kerb.
        let c = at(1.55, 0.205);
        let rim = |j: usize, r: f32| {
            let (s, co) = (j as f32 / N as f32 * PI * 2.0).sin_cos();
            c + Vec3::new(co * r, 0.0, -s * r)
        };
        for j in 0..N {
            for (r0, r1, a, b) in [(0.0, 2.2, 0.80, 0.62), (2.2, 4.4, 0.62, 0.30), (4.4, 7.0, 0.30, 0.10), (7.0, 11.0, 0.10, 0.0)] {
                glow_quad(batches, [rim(j, r0), rim(j, r1), rim(j + 1, r1), rim(j + 1, r0)], [a, b, b, a]);
            }
        }
    });
}

/// Lamps of the signals: for streets along x and along z at the first kind of crossing,
/// then the same at the second; green, amber and red.
#[derive(Resource, Default)]
pub struct Signals {
    lamps: [[Handle<StandardMaterial>; 3]; 4],
    shown: Option<[usize; 4]>,
}

const LAMPS: [Vec3; 3] = [Vec3::new(0.06, 1.0, 0.42), Vec3::new(1.0, 0.52, 0.04), Vec3::new(1.0, 0.045, 0.03)];

/// Poles at the crossings, each with an arm over the road it is for. Gives back the
/// lamps on them, which light up one by one.
fn posts(all: &mut Vec<Solid>) -> [[Batch; 3]; 4] {
    let mut lamps: [[Batch; 3]; 4] = default();
    for i in 0..=BLOCKS {
        for j in 0..=BLOCKS {
            let c = (Vec2::new(i as f32, j as f32) - BLOCKS as f32 * 0.5) * PITCH;
            // Inside the plaza, or out at the shore.
            if c.length() < 1.0 || c.abs().max_element() > HALF_EXTENT - 1.0 {
                continue;
            }
            // Which way those drive who look at it.
            for (k, d) in [Vec2::X, Vec2::NEG_X, Vec2::Y, Vec2::NEG_Y].into_iter().enumerate() {
                if blocked(if k < 2 { c.y } else { c.x }, if k < 2 { c.x - d.x * 50.0 } else { c.y - d.y * 50.0 }) {
                    continue;
                }
                let right = Vec2::new(-d.y, d.x);
                let at = |ahead: f32, out: f32, y: f32| (c + d * ahead + right * out).extend(y).xzy();
                let half = |ahead: f32, out: f32, y: f32| (d.abs() * ahead + right.abs() * out).extend(y).xzy();
                let foot = ROAD + 0.75;
                all.push(Solid::cylinder(at(foot, foot, 2.95), 0.085, 2.80, Surface::Metal, Role::Decor));
                all.push(Solid::cylinder(at(foot, foot, 0.32), 0.15, 0.16, Surface::Metal, Role::Decor));
                all.push(Solid::block(at(foot, foot - 2.4, 5.62), half(0.055, 2.45, 0.055), Surface::Metal, Role::Decor));
                for (out, y) in [(foot - 4.6, 5.25), (foot - 1.6, 5.25), (foot, 2.75)] {
                    let dark = 0.5 / shared::world::CLOTHS as f32;
                    all.push(Solid::block(at(foot - 0.17, out, y), half(0.10, 0.19, 0.52), Surface::Cloth, Role::Decor).tinted(dark));
                    for (n, lamp) in lamps[(k >= 2) as usize + 2 * kind(i, j) as usize].iter_mut().enumerate() {
                        let m = at(foot - 0.276, out, y - 0.32 + n as f32 * 0.32);
                        let (u, v) = (right.extend(0.0).xzy(), Vec3::Y);
                        let p = |a: f32| m + (u * a.cos() + v * a.sin()) * 0.115;
                        for s in 0..12 {
                            let (a, b) = (s as f32 / 12.0 * PI * 2.0, (s + 1) as f32 / 12.0 * PI * 2.0);
                            lamp.tri([m, p(a), p(b)], -d.extend(0.0).xzy(), Vec2::ZERO, Vec3::ONE);
                        }
                    }
                }
            }
        }
    }
    lamps
}

/// The lamps of the signals and the crowns of the trees, which have materials of their own.
pub fn furnish(mut commands: Commands, city: Res<CityRes>, mut meshes: ResMut<Assets<Mesh>>, mut mats: ResMut<Assets<StandardMaterial>>, mut signals: ResMut<Signals>, mut leaves: Local<Option<[Handle<StandardMaterial>; 2]>>) {
    if !city.is_changed() {
        return;
    }
    signals.shown = None;
    if city.city.mode == shared::GameMode::Legacy {
        for (axis, set) in posts(&mut vec![]).into_iter().enumerate() {
            for (k, lamp) in set.into_iter().enumerate() {
                let c = LAMPS[k] * 0.10;
                if signals.lamps[axis][k] == Handle::default() {
                    signals.lamps[axis][k] = mats.add(StandardMaterial { base_color: Color::linear_rgb(c.x, c.y, c.z), perceptual_roughness: 0.3, ..default() });
                }
                commands.spawn((CityPart, crate::rays::NotForRays, Mesh3d(meshes.add(lamp.mesh())), MeshMaterial3d(signals.lamps[axis][k].clone()), NotShadowCaster));
            }
        }
    }
    let [leaf, bark] = leaves
        .get_or_insert_with(|| {
            [
                mats.add(StandardMaterial { perceptual_roughness: 0.62, reflectance: 0.35, cull_mode: None, double_sided: true, ..default() }),
                mats.add(StandardMaterial { base_color: Color::linear_rgb(0.105, 0.070, 0.045), perceptual_roughness: 0.9, ..default() }),
            ]
        })
        .clone();
    let mut kinds = Kinds::default();
    for k in 0..4 {
        let (a, b) = crown(k, true);
        kinds.near.push(meshes.add(a));
        kinds.far.push(meshes.add(crown(k, false).0));
        kinds.wood.push(meshes.add(b));
    }
    // What a crown looks like to the sun.
    let blob = meshes.add(Sphere::new(1.0).mesh().ico(1).expect("a small one"));
    for (k, Tree { pos, size }) in city.city.trees.iter().enumerate() {
        let kind = k % 4;
        let t = Transform::from_translation(*pos).with_rotation(Quat::from_rotation_y(k as f32 * 2.4)).with_scale(Vec3::splat(*size));
        commands.spawn((CityPart, AlsoForRays, NotShadowCaster, Leaves { at: pos.xz(), kind, near: false }, Mesh3d(kinds.far[kind].clone()), MeshMaterial3d(leaf.clone()), t));
        commands.spawn((CityPart, AlsoForRays, NotShadowCaster, Trunk(pos.xz()), Mesh3d(kinds.wood[kind].clone()), MeshMaterial3d(bark.clone()), t));
        let round = Transform::from_translation(*pos + Vec3::Y * 3.55 * *size).with_scale(Vec3::new(1.25, 1.05, 1.25) * *size);
        commands.spawn((CityPart, crate::rays::NotForRays, Shade(pos.xz()), Mesh3d(blob.clone()), MeshMaterial3d(bark.clone()), round, bevy::camera::visibility::RenderLayers::layer(SHADES)));
    }
    commands.insert_resource(kinds);
}

/// Meshes of the crowns: leaf by leaf, from across the street, and the branches.
#[derive(Resource, Default)]
pub struct Kinds {
    near: Vec<Handle<Mesh>>,
    far: Vec<Handle<Mesh>>,
    wood: Vec<Handle<Mesh>>,
}

#[derive(Component)]
pub struct Leaves {
    at: Vec2,
    kind: usize,
    near: bool,
}

/// The round thing that throws a tree's shadow where nobody can tell its leaves.
#[derive(Component)]
pub struct Shade(Vec2);

/// Trunk and branches kept visible at the exact same distance as the leaves so crowns never float.
#[derive(Component)]
pub struct Trunk(Vec2);

/// Leaves one by one near the eye, fewer and larger ones further off.
pub fn prune(
    mut commands: Commands,
    kinds: Option<Res<Kinds>>,
    quality: Res<crate::graphics::Quality>,
    cam: Query<&Transform, With<crate::player::MainCamera>>,
    mut leaves: Query<(Entity, &mut Leaves, &mut Mesh3d, &mut Visibility)>,
    mut trunks: Query<(&Trunk, &mut Visibility), Without<Leaves>>,
    mut shades: Query<(&Shade, &mut Visibility), (Without<Leaves>, Without<Trunk>)>,
) {
    let (Some(kinds), Ok(cam)) = (kinds, cam.single()) else { return };
    const NEAR: f32 = 65.0;
    let eye = cam.translation.xz();
    for (e, mut l, mut mesh, mut v) in &mut leaves {
        let far = l.at.distance(eye);
        v.set_if_neq(if far < quality.detail { Visibility::Inherited } else { Visibility::Hidden });
        let near = far < if l.near { NEAR + 8.0 } else { NEAR };
        if near != l.near {
            l.near = near;
            mesh.0 = if near { &kinds.near } else { &kinds.far }[l.kind].clone();
            if near {
                commands.entity(e).try_remove::<NotShadowCaster>();
            } else {
                commands.entity(e).try_insert(NotShadowCaster);
            }
        }
    }
    for (tr, mut v) in &mut trunks {
        let far = tr.0.distance(eye);
        v.set_if_neq(if far < quality.detail { Visibility::Inherited } else { Visibility::Hidden });
    }
    for (s, mut v) in &mut shades {
        let far = s.0.distance(eye);
        v.set_if_neq(if (NEAR..quality.shadow_range + 40.0).contains(&far) { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// A crown of some hundred leaves in clumps around a few branches, standing on a trunk
/// 2.6 m tall, and those branches. From far away a third of the leaves will do, if they are
/// larger.
fn crown(kind: u64, fine: bool) -> (Mesh, Mesh) {
    let mut r = Rng::new(0x1EAF ^ kind.wrapping_mul(7919));
    let (mut b, mut wood) = (Batch::default(), vec![]);
    let top = Vec3::Y * 2.55;
    // Tapered trunk grounded from base to crown so trees never float at any distance or planter height.
    wood.push(sweep(&[(Vec3::new(0.0, -0.05, 0.0), 0.13, 0.13), (top * 0.55, 0.095, 0.095), (top, 0.072, 0.072)], Vec3::X, 6, 2.0));
    let mut clumps = vec![(Vec3::Y * 3.9, 0.95)];
    for k in 0..7 {
        let a = k as f32 / 7.0 * PI * 2.0 + r.range(-0.3, 0.3);
        let high = r.range(2.95, 4.35);
        let out = Vec3::new(a.cos(), 0.0, a.sin()) * r.range(0.65, 1.0);
        clumps.push((out + Vec3::Y * high, r.range(0.55, 0.82)));
        wood.push(sweep(&[(top - Vec3::Y * 0.2, 0.055, 0.055), (top + out * 0.35 + Vec3::Y * (high - 2.55) * 0.5, 0.035, 0.035), (out + Vec3::Y * high, 0.012, 0.012)], Vec3::X, 5, 2.0));
    }
    let middle = Vec3::Y * 3.6;
    let hue = [Vec3::new(0.060, 0.130, 0.028), Vec3::new(0.085, 0.145, 0.030), Vec3::new(0.045, 0.110, 0.035), Vec3::new(0.075, 0.120, 0.022)][kind as usize % 4];
    for (c, radius) in &clumps {
        let (many, large) = if fine { (178.0, 0.82) } else { (58.0, 1.45) };
        for _ in 0..(many * radius) as usize {
            let d = Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0)).normalize_or(Vec3::Y);
            let p = *c + d * Vec3::new(1.0, 0.82, 1.0) * radius * r.range(0.55, 1.0);
            // Leaves shade each other as one round thing does.
            let n = ((p - middle).normalize_or(Vec3::Y) + d * 0.7 + Vec3::Y * 0.25).normalize();
            let u = d.cross(Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), r.range(-1.0, 1.0))).normalize_or(Vec3::X);
            let v = (d * r.range(0.2, 0.9)).cross(u) + u.cross(n) * 0.6;
            let (l, w) = (r.range(0.10, 0.17) * large, r.range(0.055, 0.085) * large);
            let (u, v) = (u * l, v.normalize_or(Vec3::Z) * w);
            // Darker inside and below.
            let open = ((p - middle).length() / 1.5).clamp(0.35, 1.0) * (0.72 + 0.28 * d.y);
            // Widest near the stalk and drawn out to a tip, not a square stood on its corner.
            b.quad([p - u, p + v - u * 0.3, p + u * 1.35, p - v - u * 0.3], n, (u.normalize(), v.normalize()), [Vec2::ZERO; 4], hue * open * r.range(0.75, 1.35));
        }
    }
    (b.mesh(), joined(wood))
}

/// Switch the signals as the traffic comes and goes.
pub fn switch_signals(mut set: ResMut<Signals>, mut mats: ResMut<Assets<StandardMaterial>>, room: Res<Room>) {
    let ([a, b], [c, d]) = (signals(0, room.clock), signals(1, room.clock));
    let now = [a, b, c, d];
    if set.shown == Some(now) {
        return;
    }
    for (group, lamps) in set.lamps.iter().enumerate() {
        for (k, h) in lamps.iter().enumerate() {
            if let Some(mut m) = mats.get_mut(h) {
                let on = if now[group] == k { 5.0 } else { 0.0 };
                m.emissive = LinearRgba::rgb(LAMPS[k].x * on, LAMPS[k].y * on, LAMPS[k].z * on);
            }
        }
    }
    set.shown = Some(now);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markings_lie_on_the_road_and_kerbs_beside_it() {
        let mut b = default();
        road(&mut b, 7);
        // Metres from the middle of the nearest street.
        let off = |x: f32, z: f32| [x, z].map(|v| ((v / PITCH).round() * PITCH - v).abs()).into_iter().fold(f32::MAX, f32::min);
        let mut painted = 0;
        for ((_, _, _, look), b) in &b {
            for (p, n) in b.pos.iter().zip(&b.nor) {
                assert!(off(p[0], p[2]) < ROAD + 0.01 && n[1] > 0.99, "{look:?} beside the road at {p:?}");
                if *look == Look::Paint {
                    let plaza = |a: f32, b: f32| a.abs() < ROAD && b.abs() < 90.0;
                    assert!(!plaza(p[0], p[2]) && !plaza(p[2], p[0]), "paint under the Spire at {p:?}");
                    painted += 1;
                }
            }
        }
        assert!(painted > 10_000);
        // Whatever stands there stands clear of the cars, or hangs above them.
        let mut there = furniture();
        kerbs(&mut there, true);
        for s in there {
            let (lo, hi) = s.aabb();
            let gap = [(lo.x, lo.z), (hi.x, hi.z), (lo.x, hi.z), (hi.x, lo.z)].into_iter().map(|(x, z)| off(x, z)).fold(f32::MAX, f32::min);
            assert!(gap > ROAD - 0.05 || lo.y > 4.5, "{:?} at {} is in the way", s.surface, s.center);
        }
        assert!((ROAD - (PITCH * 0.5 - KERB)).abs() < 1e-4, "the road ends where the kerb stands");
    }

    #[test]
    fn crowns_are_round_and_above_everybody() {
        for k in 0..4 {
            let (green, _) = crown(k, true);
            let p = green.attribute(Mesh::ATTRIBUTE_POSITION).unwrap().as_float3().unwrap();
            assert!(p.iter().all(|p| p[1] > 1.9 && p[1] < 5.4 && p[0].hypot(p[2]) < 2.0), "crown {k}");
            assert!(p.len() < 4500, "{}", p.len());
        }
    }
}
