//! Things that move in the city: traffic, rooftop fans and aviation beacons.
//!
//! Where the cars are is worked out in `shared::traffic`, the same for everybody. Here they
//! only get their looks: far away a car is one piece and its lights another; the few near
//! by are lent a body with wheels that turn, windows and lamps of its own.

use crate::args::Args;
use crate::city_view::{CityMaterials, CityPart, CityRes, Look, SHADES};
use crate::graphics::Quality;
use crate::player::MainCamera;
use crate::room::Room;
use crate::sky::Skies;
use crate::vehicles;
use bevy::asset::RenderAssetUsages;
use bevy::camera::visibility::RenderLayers;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use shared::rng::Rng;
use shared::traffic::{Model, Pose, Traffic};
use std::f32::consts::TAU;

/// The cars of the city now loaded.
#[derive(Resource)]
pub struct Streets(pub Traffic);

/// Nearer than this a car has a body on loan, as long as there are some left.
const NEAR: f32 = 75.0;
const BODIES: usize = 36;

/// A car as one piece, by its number in the traffic.
#[derive(Component)]
pub struct Car {
    index: usize,
    /// Which of the meshes of its model it wears.
    level: usize,
    glow: Entity,
    /// What throws its shadow.
    shade: Entity,
}

/// The lights of a car far away: lamps, and what they throw on the road.
#[derive(Component)]
pub struct Glow;

/// A body to lend: which car has it, and its parts, one set for every model.
#[derive(Component)]
pub struct Body {
    model: Model,
    lent: Option<usize>,
    coat: Entity,
    wheels: [Entity; 2],
    radius: f32,
    brakes: Entity,
    /// Left and right indicators.
    signs: [Entity; 2],
}

/// Standing side by side here instead, for pictures: the first car there is of every model.
fn parked(args: &Args, models: &[Model], index: usize) -> Option<Vec3> {
    let [x, z] = args.parade?;
    let place = Model::ALL.iter().position(|m| *m == models[index])?;
    (models.iter().position(|m| *m == models[index]) == Some(index)).then(|| Vec3::new(x + (place as f32 - 2.5) * 3.3, 0.0, z))
}

/// What cars are painted in, kept to give a borrowed body the right coat.
#[derive(Resource)]
pub struct Fleet {
    paints: Vec<Handle<StandardMaterial>>,
    paint: Vec<usize>,
    models: Vec<Model>,
    /// Every model in one piece, coarser and coarser; in the order of [`Model::ALL`].
    wholes: Vec<[Handle<Mesh>; 3]>,
}

/// Sleek futuristic elevated Mag-Tram gliding silently along Reborn monorail viaducts.
#[derive(Component)]
pub struct TramView {
    index: usize,
}

/// Autonomous futuristic delivery drone cruising between rooftops in Reborn mode.
#[derive(Component)]
pub struct SkyDrone {
    center: Vec3,
    radius: f32,
    speed: f32,
    phase: f32,
    bob: f32,
}

/// High-altitude distant sky-lane aerial traffic shuttle in Reborn mode.
#[derive(Component)]
pub struct SkyTraffic {
    origin: Vec3,
    dir: Vec3,
    span: f32,
    speed: f32,
    phase: f32,
}

/// Subtle animated rooftop holographic spire accent in Reborn mode.
#[derive(Component)]
pub struct SkyHolo {
    base_y: f32,
    phase: f32,
}

#[derive(Component)]
pub struct Blades {
    speed: f32,
    at: Vec2,
}

/// The light a car throws on the road, brighter after dark, and its lamps.
#[derive(Resource)]
pub struct TrafficGlow {
    head: Handle<StandardMaterial>,
    tail: Handle<StandardMaterial>,
    /// All lights of a car far away.
    far: Handle<StandardMaterial>,
    /// Back lamps driving and braking.
    red: [Handle<StandardMaterial>; 2],
    white: Handle<StandardMaterial>,
    amber: Handle<StandardMaterial>,
    /// The dark under a car.
    under: Handle<StandardMaterial>,
}

/// Small coloured meshes, a box or a sheet at a time.
#[derive(Default)]
pub struct Builder {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Builder {
    pub fn block(&mut self, c: Vec3, h: Vec3, color: [f32; 3]) {
        for axis in 0..3 {
            for sign in [-1.0f32, 1.0] {
                let mut n = Vec3::ZERO;
                n[axis] = sign;
                let u = if axis == 1 { Vec3::X } else { Vec3::Y };
                let v = n.cross(u);
                let b = self.pos.len() as u32;
                for (a, d) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                    self.pos.push((c + n * h + u * h * a + v * h * d).to_array());
                    self.nor.push(n.to_array());
                    self.col.push([color[0], color[1], color[2], 1.0]);
                }
                self.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
            }
        }
    }

    /// Four corners with a brightness each, for additive light.
    pub fn sheet(&mut self, corners: [(Vec3, f32); 4]) {
        let f = self.pos.len() as u32;
        for (p, v) in corners {
            self.pos.push(p.to_array());
            self.nor.push([0.0, 1.0, 0.0]);
            self.col.push([v, v, v, 1.0]);
        }
        self.idx.extend([f, f + 1, f + 2, f, f + 2, f + 3]);
    }

    pub fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

/// Light on the road: widens and fades along its length, soft at the sides.
fn beam(from: f32, to: f32, half: f32) -> Mesh {
    let mut b = Builder::default();
    let steps = 8;
    let at = |k: usize, side: f32| {
        let f = k as f32 / steps as f32;
        // Bright just past the bumper, gone at the far end.
        let v = (1.0 - f).powi(2) * (f * 5.0 + 0.25).min(1.0) * (1.0 - side.abs());
        ([side * half * (0.55 + 0.75 * f), 0.0, from + (to - from) * f], [v, v, v, 1.0])
    };
    for k in 0..steps {
        for (l, r) in [(-1.0, -0.4), (-0.4, 0.0), (0.0, 0.4), (0.4, 1.0)] {
            let f = b.pos.len() as u32;
            for (p, c) in [at(k, l), at(k, r), at(k + 1, r), at(k + 1, l)] {
                b.pos.push(p);
                b.nor.push([0.0, 1.0, 0.0]);
                b.col.push(c);
            }
            // Seen from above whichever way it runs.
            b.idx.extend([f, f + 1, f + 2, f, f + 2, f + 3, f, f + 2, f + 1, f, f + 3, f + 2]);
        }
    }
    b.mesh()
}

fn fan_mesh() -> Mesh {
    let mut b = Builder::default();
    // Five pitched blades and a hub, one metre in radius.
    for k in 0..5 {
        let a = k as f32 / 5.0 * TAU;
        let r = Quat::from_rotation_y(a) * Quat::from_rotation_x(0.42);
        let f = b.pos.len() as u32;
        let n = (r * Vec3::Y).to_array();
        for (x, z) in [(0.12, -0.10), (0.96, -0.20), (0.96, 0.20), (0.12, 0.10)] {
            b.pos.push((r * Vec3::new(x, 0.0, z)).to_array());
            b.nor.push(n);
            b.col.push([0.30, 0.32, 0.34, 1.0]);
        }
        b.idx.extend([f, f + 2, f + 1, f, f + 3, f + 2, f, f + 1, f + 2, f, f + 2, f + 3]);
    }
    b.block(Vec3::ZERO, Vec3::new(0.14, 0.06, 0.14), [0.12, 0.13, 0.14]);
    b.mesh()
}

/// Lights of a car seen from far off, to be added on top: two in front, two behind, and
/// what they throw on the road.
fn far_lights(model: Model) -> Mesh {
    let half = model.length() * 0.5;
    let (wide, y) = (model.girth().0 * 0.72, if model == Model::Bus { 0.75 } else { 0.66 });
    let mut b = Builder::default();
    for x in [-wide, wide] {
        for (z, c) in [(-half - 0.02, [1.0f32, 0.90, 0.72]), (half + 0.02, [0.62, 0.030, 0.018])] {
            let f = b.pos.len() as u32;
            for (dx, dy) in [(-0.13, -0.07), (0.13, -0.07), (0.13, 0.07), (-0.13, 0.07)] {
                b.pos.push([x + dx, y + dy, z]);
                b.nor.push([0.0, 0.0, z.signum()]);
                b.col.push([c[0] * 9.0, c[1] * 9.0, c[2] * 9.0, 1.0]);
            }
            b.idx.extend([f, f + 1, f + 2, f, f + 2, f + 3, f, f + 2, f + 1, f, f + 3, f + 2]);
        }
    }
    for (from, to, c) in [(-half, -half - 13.0, [1.0f32, 0.86, 0.62]), (half, half + 6.0, [0.45, 0.027, 0.014])] {
        let f = b.pos.len() as u32;
        for (x, z, v) in [(-1.7, from, 0.55f32), (1.7, from, 0.55), (2.6, to, 0.0), (-2.6, to, 0.0)] {
            b.pos.push([x, 0.06, z]);
            b.nor.push([0.0, 1.0, 0.0]);
            b.col.push([c[0] * v, c[1] * v, c[2] * v, 1.0]);
        }
        b.idx.extend([f, f + 1, f + 2, f, f + 2, f + 3, f, f + 2, f + 1, f, f + 3, f + 2]);
    }
    b.mesh()
}

/// What a car is to the sun: its hull, a cabin that narrows, and wheels. All of it a
/// little inside of what is drawn.
fn hull(model: Model) -> Mesh {
    let mut b = Builder::default();
    let grey = [0.5; 3];
    for (k, (c, h)) in model.boxes().iter().enumerate() {
        let h = *h - Vec3::splat(0.04);
        if k == 0 {
            b.block(*c, h, grey);
            continue;
        }
        let f = b.pos.len() as u32;
        for (y, wide, long) in [(-1.0, 1.0, 1.18), (1.0, 0.86, 0.72)] {
            for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                b.pos.push((*c + Vec3::new(x * wide * h.x, y * h.y, z * long * h.z)).to_array());
                b.nor.push([0.0, 1.0, 0.0]);
                b.col.push([0.5, 0.5, 0.5, 1.0]);
            }
        }
        b.idx.extend([4, 6, 5, 4, 7, 6].map(|i| f + i));
        for k in 0..4 {
            let n = (k + 1) % 4;
            b.idx.extend([k, k + 4, n + 4, k, n + 4, n].map(|i| f + i));
        }
    }
    let (w, l) = (model.girth().0 - 0.16, model.length() * 0.30);
    for (x, z) in [(-w, -l), (w, -l), (-w, l), (w, l)] {
        b.block(Vec3::new(x, 0.28, z), Vec3::new(0.09, 0.25, 0.27), grey);
    }
    b.mesh()
}

/// The dark a car keeps under itself, soft for a stretch around it. Wet asphalt there would
/// mirror the car's belly, which is never on the screen, and took the sky for it instead.
fn under(model: Model) -> Mesh {
    const ROUND: usize = 20;
    let mut b = Builder::default();
    let (w, l) = (model.girth().0, model.length() * 0.5);
    b.pos.push([0.0; 3]);
    b.col.push([0.0, 0.0, 0.0, 0.94]);
    // Rings from under the sills outwards, their corners ever rounder.
    for (out, dark) in [(-0.12f32, 0.94), (0.06, 0.78), (0.28, 0.42), (0.62, 0.13), (1.05, 0.0)] {
        for k in 0..ROUND {
            let a = (k as f32 + 0.5) / ROUND as f32 * TAU;
            let r = 0.22 + out.max(0.0) * 0.9;
            let (c, s) = (a.cos(), a.sin());
            b.pos.push([c.signum() * (w + out - r) + c * r, 0.0, s.signum() * (l + out - r) + s * r]);
            b.col.push([0.0, 0.0, 0.0, dark]);
        }
    }
    b.nor = vec![[0.0, 1.0, 0.0]; b.pos.len()];
    let n = ROUND as u32;
    for k in 0..n {
        let m = (k + 1) % n;
        b.idx.extend([0, 1 + m, 1 + k]);
        for ring in 0..4 {
            let (i, o) = (1 + ring * n, 1 + (ring + 1) * n);
            b.idx.extend([i + k, i + m, o + k, i + m, o + m, o + k]);
        }
    }
    b.mesh()
}

/// The amber lamps on one side of a car, front and back.
fn indicators(model: Model, side: f32) -> Mesh {
    let mut b = Builder::default();
    let (w, l) = (model.girth().0 - 0.06, model.length() * 0.5 - 0.10);
    for z in [-l, l] {
        b.block(Vec3::new(side * w, 0.72, z), Vec3::new(0.085, 0.045, 0.115), [1.0; 3]);
    }
    b.mesh()
}

/// Sleek 3-car aerodynamic stark-white + cerulean glass Mag-Tram mesh for Reborn mode.
/// Main car hull spans `y = 0.14..2.90` (exact match with `MagTram::solids_at` roof height `pos.y + 2.90`).
fn mag_tram_mesh() -> (Mesh, Mesh, Mesh) {
    let mut hull = Builder::default();
    let mut glass = Builder::default();
    let mut stripe = Builder::default();
    let white = [0.94, 0.96, 0.98];
    let trim = [0.16, 0.19, 0.23];
    let cyan = [0.15, 0.88, 1.0];
    let glass_col = [0.08, 0.24, 0.34];
    for car in [-1.0f32, 0.0, 1.0] {
        let zc = car * 11.6;
        // Aerodynamic body shell (`1.52 + 1.38 = 2.90 m` flat walkable roof).
        hull.block(Vec3::new(0.0, 1.52, zc), Vec3::new(1.55, 1.38, 5.25), white);
        // Dark lower mag-lev skirt.
        hull.block(Vec3::new(0.0, 0.30, zc), Vec3::new(1.38, 0.26, 4.95), trim);
        // Sloped nose & tail cones on end cars.
        if car != 0.0 {
            hull.block(Vec3::new(0.0, 1.15, zc + car * 5.65), Vec3::new(1.35, 0.85, 0.65), white);
        }
        // Continuous panoramic cerulean window band.
        glass.block(Vec3::new(0.0, 1.88, zc), Vec3::new(1.60, 0.56, 4.82), glass_col);
        // Subtle cyan transit accent stripe along both flanks & nose.
        stripe.block(Vec3::new(0.0, 0.90, zc), Vec3::new(1.62, 0.09, 5.15), cyan);
    }
    (hull.mesh(), glass.mesh(), stripe.mesh())
}

fn drone_mesh() -> Mesh {
    let mut b = Builder::default();
    b.block(Vec3::ZERO, Vec3::new(0.55, 0.18, 0.72), [0.95, 0.97, 1.0]);
    for sx in [-0.72f32, 0.72] {
        for sz in [-0.55f32, 0.55] {
            b.block(Vec3::new(sx, 0.05, sz), Vec3::new(0.28, 0.05, 0.28), [0.18, 0.22, 0.26]);
        }
    }
    b.block(Vec3::new(0.0, 0.0, 0.74), Vec3::new(0.28, 0.06, 0.06), [0.22, 0.92, 1.0]);
    b.mesh()
}

fn shuttle_mesh() -> Mesh {
    let mut b = Builder::default();
    b.block(Vec3::ZERO, Vec3::new(0.55, 0.28, 4.8), [0.96, 0.98, 1.0]);
    b.mesh()
}

fn turbine_rotor_mesh() -> Mesh {
    let mut b = Builder::default();
    b.block(Vec3::ZERO, Vec3::splat(0.26), [0.96, 0.98, 1.0]);
    for i in 0..3 {
        let a = i as f32 / 3.0 * TAU;
        let (s, c) = a.sin_cos();
        b.block(Vec3::new(c * 1.45, 0.0, s * 1.45), Vec3::new(1.35 * c.abs() + 0.12, 0.06, 1.35 * s.abs() + 0.12), [0.98, 0.99, 1.0]);
    }
    b.mesh()
}

fn holo_ring_mesh() -> Mesh {
    let mut b = Builder::default();
    for i in 0..4 {
        let a = i as f32 / 4.0 * TAU;
        let p = Vec3::new(a.cos() * 2.2, 0.0, a.sin() * 2.2);
        b.block(p, if i % 2 == 0 { Vec3::new(0.12, 0.12, 2.2) } else { Vec3::new(2.2, 0.12, 0.12) }, [0.35, 0.90, 1.0]);
    }
    b.mesh()
}

/// (Re)build traffic, mag-trams, drones, sky-traffic, wind turbines, holos, and fans when the city or quality changes.
pub fn populate(
    mut commands: Commands,
    city: Res<CityRes>,
    quality: Res<Quality>,
    old: Query<Entity, Or<(With<Car>, With<Body>, With<Glow>, With<Blades>, With<TramView>, With<SkyDrone>, With<SkyTraffic>, With<SkyHolo>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut last: Local<Option<(u64, bool)>>,
) {
    let want = (city.generation, quality.fans);
    if *last == Some(want) {
        return;
    }
    *last = Some(want);
    for e in &old {
        commands.entity(e).try_despawn();
    }
    if city.city.is_lava_map {
        commands.remove_resource::<Streets>();
        commands.remove_resource::<Fleet>();
        commands.remove_resource::<TrafficGlow>();
        if quality.fans && !city.city.fans.is_empty() {
            let mut r = Rng::new(city.city.seed ^ 0xFA25);
            let blades = meshes.add(fan_mesh());
            let body = mats.add(StandardMaterial { base_color: Color::srgb(0.16, 0.17, 0.19), metallic: 0.72, perceptual_roughness: 0.42, ..default() });
            for f in &city.city.fans {
                commands.spawn((
                    CityPart,
                    crate::rays::NotForRays,
                    Blades { speed: r.range(5.0, 11.0) / f.radius.sqrt(), at: Vec2::new(f.pos.x, f.pos.z) },
                    Mesh3d(blades.clone()),
                    MeshMaterial3d(body.clone()),
                    Transform::from_translation(f.pos).with_scale(Vec3::new(f.radius, 1.0, f.radius)),
                    NotShadowCaster,
                ));
            }
        }
        return;
    }
    if city.city.mode == shared::GameMode::Reborn {
        commands.remove_resource::<Streets>();
        commands.remove_resource::<Fleet>();
        commands.remove_resource::<TrafficGlow>();
        let (hull_m, glass_m, stripe_m) = mag_tram_mesh();
        let (hull_h, glass_h, stripe_h) = (meshes.add(hull_m), meshes.add(glass_m), meshes.add(stripe_m));
        let shell_mat = mats.add(StandardMaterial { base_color: Color::srgb(0.95, 0.97, 0.99), perceptual_roughness: 0.18, metallic: 0.15, clearcoat: 0.85, clearcoat_perceptual_roughness: 0.06, ..default() });
        let win_mat = mats.add(StandardMaterial { base_color: Color::srgb(0.06, 0.22, 0.34), perceptual_roughness: 0.04, metallic: 0.25, reflectance: 0.9, ..default() });
        let glow_mat = mats.add(StandardMaterial { base_color: Color::srgb(0.20, 0.92, 1.0), emissive: LinearRgba::rgb(0.15, 0.92, 1.0) * 6.5, ..default() });
        let crimson_glow = mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.28, 0.24), emissive: LinearRgba::rgb(1.0, 0.22, 0.18) * 5.0, ..default() });
        let warm_glow = mats.add(StandardMaterial { base_color: Color::srgb(1.0, 0.82, 0.45), emissive: LinearRgba::rgb(1.0, 0.78, 0.40) * 4.5, ..default() });
        for (index, tram) in city.city.trams.iter().enumerate() {
            let (p, d, _) = tram.state_at(0.0);
            let rot = Quat::from_rotation_y(d.x.atan2(d.z));
            commands
                .spawn((
                    CityPart,
                    crate::rays::AlsoForRays,
                    TramView { index },
                    Mesh3d(hull_h.clone()),
                    MeshMaterial3d(shell_mat.clone()),
                    Transform::from_translation(p).with_rotation(rot),
                    NotShadowCaster,
                ))
                .with_children(|c| {
                    c.spawn((Mesh3d(glass_h.clone()), MeshMaterial3d(win_mat.clone()), NotShadowCaster));
                    c.spawn((Mesh3d(stripe_h.clone()), MeshMaterial3d(glow_mat.clone()), NotShadowCaster));
                });
        }
        // ~36 autonomous flying delivery drones weaving between rooftops.
        let mut r = Rng::new(city.city.seed ^ 0xD20E_F194);
        let drone_h = meshes.add(drone_mesh());
        for i in 0..36 {
            let center = Vec3::new(r.range(-680.0, 680.0), r.range(38.0, 138.0), r.range(-680.0, 680.0));
            commands.spawn((
                CityPart,
                SkyDrone {
                    center,
                    radius: r.range(28.0, 95.0),
                    speed: r.range(0.18, 0.42) * if i % 2 == 0 { 1.0 } else { -1.0 },
                    phase: r.range(0.0, TAU),
                    bob: r.range(1.5, 4.5),
                },
                Mesh3d(drone_h.clone()),
                MeshMaterial3d(if i % 3 == 0 { crimson_glow.clone() } else { shell_mat.clone() }),
                Transform::from_translation(center),
                NotShadowCaster,
            ));
        }
        // ~80 distant high-altitude sky-lane air-traffic light trails.
        let shuttle_h = meshes.add(shuttle_mesh());
        for i in 0..80 {
            let along_x = i % 2 == 0;
            let y = r.range(120.0, 360.0);
            let lane = r.range(-2100.0, 2100.0);
            let dir = if along_x {
                if i % 4 == 0 { Vec3::X } else { Vec3::NEG_X }
            } else if i % 4 == 1 {
                Vec3::Z
            } else {
                Vec3::NEG_Z
            };
            let origin = if along_x { Vec3::new(0.0, y, lane) } else { Vec3::new(lane, y, 0.0) };
            let mat = match i % 3 {
                0 => warm_glow.clone(),
                1 => glow_mat.clone(),
                _ => crimson_glow.clone(),
            };
            commands.spawn((
                CityPart,
                SkyTraffic { origin, dir, span: 5200.0, speed: r.range(55.0, 130.0), phase: r.f() },
                Mesh3d(shuttle_h.clone()),
                MeshMaterial3d(mat),
                Transform::from_translation(origin).with_rotation(Quat::from_rotation_y(dir.x.atan2(dir.z))),
                NotShadowCaster,
            ));
        }
        // Spinning rooftop architectural wind turbines + horizontal updraft fans in Reborn.
        if quality.fans {
            let rotor_h = meshes.add(turbine_rotor_mesh());
            let blades_h = meshes.add(fan_mesh());
            let dark_metal = mats.add(StandardMaterial { base_color: Color::srgb(0.14, 0.16, 0.19), perceptual_roughness: 0.42, metallic: 0.85, ..default() });
            for fan in &city.city.fans {
                if fan.updraft {
                    commands.spawn((
                        CityPart,
                        Blades { speed: 8.0 / fan.radius.sqrt().max(0.5), at: Vec2::new(fan.pos.x, fan.pos.z) },
                        Mesh3d(blades_h.clone()),
                        MeshMaterial3d(dark_metal.clone()),
                        Transform::from_translation(fan.pos).with_scale(Vec3::new(fan.radius, 1.0, fan.radius)),
                        NotShadowCaster,
                    ));
                } else {
                    commands.spawn((
                        CityPart,
                        Blades { speed: 1.8 + (fan.pos.x * 0.013).sin().abs() * 1.4, at: Vec2::new(fan.pos.x, fan.pos.z) },
                        Mesh3d(rotor_h.clone()),
                        MeshMaterial3d(shell_mat.clone()),
                        Transform::from_translation(fan.pos).with_scale(Vec3::splat((fan.radius / 2.6).clamp(0.7, 1.8))),
                        NotShadowCaster,
                    ));
                }
            }
        }
        // Warm amber industrial fill lights inside The Foundry's Reactor Core hall (tagged CityPart for 0-leak soak).
        for (pos, intensity, range, color) in [
            (Vec3::new(-145.0, 14.0, -442.0), 420_000.0, 58.0, Color::srgb(1.0, 0.62, 0.26)),
            (Vec3::new(-162.5, 9.5, -455.0), 260_000.0, 42.0, Color::srgb(1.0, 0.56, 0.20)),
            (Vec3::new(-127.5, 9.5, -455.0), 260_000.0, 42.0, Color::srgb(1.0, 0.56, 0.20)),
        ] {
            commands.spawn((
                CityPart,
                PointLight {
                    intensity,
                    range,
                    radius: 1.5,
                    color,
                    shadow_maps_enabled: false,
                    ..default()
                },
                Transform::from_translation(pos),
            ));
        }
        // ~24 subtle animated rooftop holographic sculptures across Skyline Heights & Glass Spire Core.
        let holo_h = meshes.add(holo_ring_mesh());
        for (idx, b) in city.city.buildings.iter().enumerate().filter(|(_, b)| b.roof > 26.0 && b.roof < 140.0).step_by(7).take(24) {
            let c = b.center();
            let y = b.roof + 4.8;
            commands.spawn((
                CityPart,
                SkyHolo { base_y: y, phase: idx as f32 * 0.7 },
                Mesh3d(holo_h.clone()),
                MeshMaterial3d(if idx % 2 == 0 { glow_mat.clone() } else { warm_glow.clone() }),
                Transform::from_translation(Vec3::new(c.x, y, c.y)),
                NotShadowCaster,
            ));
        }
        return;
    }
    let traffic = Traffic::new(city.city.seed);
    let body = mats.add(StandardMaterial { perceptual_roughness: 0.45, metallic: 0.3, ..default() });
    let mut glow = |c: LinearRgba| {
        mats.add(StandardMaterial { base_color: Color::LinearRgba(c), unlit: true, alpha_mode: AlphaMode::Add, fog_enabled: false, ..default() })
    };
    let (head, tail, far_glow) = (glow(LinearRgba::BLACK), glow(LinearRgba::BLACK), glow(LinearRgba::BLACK));
    let dark = mats.add(StandardMaterial { base_color: Color::WHITE, unlit: true, alpha_mode: AlphaMode::Blend, fog_enabled: false, ..default() });
    let mut bulb = |c: [f32; 3]| mats.add(StandardMaterial { base_color: Color::linear_rgb(c[0], c[1], c[2]), perceptual_roughness: 0.18, ..default() });
    let (white, red) = (bulb([0.80, 0.82, 0.85]), [bulb([0.30, 0.012, 0.010]), bulb([0.42, 0.015, 0.012])]);
    let amber = bulb([0.9, 0.35, 0.02]);
    // What cars are painted in: mostly no colour at all, and never a loud one.
    let paints: Vec<_> = [[0.74, 0.75, 0.76], [0.42, 0.44, 0.46], [0.15, 0.16, 0.175], [0.022, 0.024, 0.028], [0.030, 0.060, 0.130], [0.190, 0.018, 0.020], [0.055, 0.085, 0.070], [0.36, 0.31, 0.24], [0.80, 0.46, 0.030]]
        .iter()
        // Two layers, as in life: flakes of metal in the colour, and clear lacquer over it.
        .map(|c| mats.add(StandardMaterial { base_color: Color::linear_rgb(c[0], c[1], c[2]), perceptual_roughness: 0.42, metallic: 0.45, reflectance: 0.5, clearcoat: 1.0, clearcoat_perceptual_roughness: 0.035, ..default() }))
        .collect();
    let taxi_paint = paints.len() - 1;
    let pane = mats.add(StandardMaterial { base_color: Color::linear_rgb(0.008, 0.011, 0.013), perceptual_roughness: 0.035, reflectance: 0.85, ..default() });
    let trim = mats.add(StandardMaterial { perceptual_roughness: 0.52, metallic: 0.25, ..default() });
    let part = |m: &Handle<Mesh>, h: &Handle<StandardMaterial>| (Mesh3d(m.clone()), MeshMaterial3d(h.clone()));
    let paint_of = |k: usize| {
        let c = &traffic.cars[k];
        let n = c.shade as usize;
        match c.model {
            Model::Taxi => taxi_paint,
            Model::Van => n % 3,
            Model::Bus => [0, 4, 6][n % 3],
            _ => n % taxi_paint,
        }
    };
    // Every model once; bodies and far cars share its meshes.
    let mut far = Vec::new();
    for m in Model::ALL {
        let p = vehicles::build(m);
        let half = m.length() * 0.5;
        let mut add = |m| meshes.add(m);
        far.push((m, p.far.map(&mut add), add(far_lights(m)), add(hull(m))));
        let [coat, glass, bits, axle, lamps, tails] = [p.paint, p.glass, p.trim, p.axle, p.front_lamps, p.back_lamps].map(&mut add);
        let beams = [add(beam(-half, -half - 14.5, 1.9)), add(beam(half, half + 8.5, 1.5))];
        let belly = add(under(m));
        let amber_side = [add(indicators(m, -1.0)), add(indicators(m, 1.0))];
        // Buses are rare, and two of them near are plenty.
        let count = match m {
            Model::Bus => 3,
            Model::Van => 6,
            Model::Coupe | Model::Taxi => 7,
            _ => (BODIES - 23).div_ceil(2) + 1,
        };
        for _ in 0..count {
            let coat = commands.spawn((part(&coat, &paints[0]), NotShadowCaster)).id();
            let wheels = [0, 1].map(|k| commands.spawn((part(&axle, &body), Transform::from_translation(p.axles[k]), NotShadowCaster)).id());
            let brakes = commands.spawn((part(&tails, &red[0]), NotShadowCaster)).id();
            let signs = amber_side.each_ref().map(|s| commands.spawn((part(s, &amber), NotShadowCaster, Visibility::Hidden)).id());
            let car = commands.spawn((CityPart, Body { model: m, lent: None, coat, wheels, radius: p.axles[0].y, brakes, signs }, Transform::default(), Visibility::Hidden)).id();
            for child in [coat, wheels[0], wheels[1], brakes, signs[0], signs[1]] {
                crate::safe_cmd::try_add_child(&mut commands, car, child);
            }
            commands.entity(car).with_children(|c| {
                    c.spawn((part(&glass, &pane), NotShadowCaster));
                    c.spawn((part(&bits, &trim), NotShadowCaster));
                    c.spawn((part(&lamps, &white), NotShadowCaster));
                    c.spawn((part(&belly, &dark), Transform::from_xyz(0.0, 0.035, 0.0), NotShadowCaster, crate::rays::NotForRays));
                    for (m, h) in beams.iter().zip([&head, &tail]) {
                        c.spawn((part(m, h), Transform::from_xyz(0.0, 0.05, 0.0), NotShadowCaster));
                    }
                });
        }
    }
    let paint: Vec<usize> = (0..traffic.cars.len()).map(paint_of).collect();
    for (k, c) in traffic.cars.iter().enumerate() {
        let (_, whole, lights, shape) = far.iter().find(|f| f.0 == c.model).expect("every model was built");
        let glow = commands.spawn((CityPart, Glow, part(lights, &far_glow), Transform::default(), Visibility::Hidden, NotShadowCaster, crate::rays::NotForRays)).id();
        let shade = commands.spawn((CityPart, Glow, part(shape, &body), Transform::default(), Visibility::Hidden, RenderLayers::layer(SHADES), crate::rays::NotForRays)).id();
        commands.spawn((CityPart, crate::rays::AlsoForRays, Car { index: k, level: 2, glow, shade }, crate::rays::AsForRays(whole[1].clone()), part(&whole[2], &paints[paint[k]]), Transform::default(), NotShadowCaster));
    }
    commands.insert_resource(Fleet { paints, paint, models: traffic.cars.iter().map(|c| c.model).collect(), wholes: far.into_iter().map(|f| f.1).collect() });
    commands.insert_resource(Streets(traffic));
    commands.insert_resource(TrafficGlow { head, tail, far: far_glow, red, white, amber, under: dark });
    if quality.fans {
        let mut r = Rng::new(city.city.seed ^ 0xFA25);
        let blades = meshes.add(fan_mesh());
        for f in &city.city.fans {
            commands.spawn((
                CityPart,
                crate::rays::AlsoForRays,
                Blades { speed: r.range(5.0, 11.0) / f.radius.sqrt(), at: Vec2::new(f.pos.x, f.pos.z) },
                Mesh3d(blades.clone()),
                MeshMaterial3d(body.clone()),
                Transform::from_translation(f.pos).with_scale(Vec3::new(f.radius, 1.0, f.radius)),
                NotShadowCaster,
            ));
        }
    }
}

/// How coarse a car may be so far away. Whoever stands right at the border does not flicker.
fn level(far: f32, was: usize) -> usize {
    vehicles::REACH.iter().enumerate().filter(|(k, r)| far > **r * if was > *k { 0.95 } else { 1.0 }).count()
}

fn place(p: &Pose) -> Transform {
    Transform::from_translation(p.pos).with_rotation(p.rot())
}

/// Put every car (or Reborn Mag-Tram / drone / sky-lane shuttle / holo) where it is at this moment.
#[allow(clippy::type_complexity)]
pub fn drive(
    (streets, fleet, glow): (Option<Res<Streets>>, Option<Res<Fleet>>, Option<Res<TrafficGlow>>),
    (city, room, quality, skies, args): (Res<CityRes>, Res<Room>, Res<Quality>, Res<Skies>, Res<Args>),
    cam: Query<&GlobalTransform, With<MainCamera>>,
    mut trams: Query<(&TramView, &mut Transform), (Without<Car>, Without<Body>, Without<Glow>, Without<SkyDrone>, Without<SkyTraffic>, Without<SkyHolo>)>,
    mut drones: Query<(&SkyDrone, &mut Transform), (Without<Car>, Without<Body>, Without<Glow>, Without<TramView>, Without<SkyTraffic>, Without<SkyHolo>)>,
    mut shuttles: Query<(&SkyTraffic, &mut Transform), (Without<Car>, Without<Body>, Without<Glow>, Without<TramView>, Without<SkyDrone>, Without<SkyHolo>)>,
    mut holos: Query<(&SkyHolo, &mut Transform), (Without<Car>, Without<Body>, Without<Glow>, Without<TramView>, Without<SkyDrone>, Without<SkyTraffic>)>,
    mut cars: Query<(&mut Car, &mut Transform, &mut Visibility, &mut Mesh3d), (Without<Body>, Without<Glow>, Without<TramView>, Without<SkyDrone>, Without<SkyTraffic>, Without<SkyHolo>)>,
    mut glows: Query<(&mut Transform, &mut Visibility), (With<Glow>, Without<Car>, Without<Body>, Without<TramView>, Without<SkyDrone>, Without<SkyTraffic>, Without<SkyHolo>)>,
    mut bodies: Query<(&mut Body, &mut Transform, &mut Visibility), (Without<Car>, Without<Glow>, Without<TramView>, Without<SkyDrone>, Without<SkyTraffic>, Without<SkyHolo>)>,
    mut parts: Query<(&mut Transform, &mut Visibility), (Without<Car>, Without<Body>, Without<Glow>, Without<TramView>, Without<SkyDrone>, Without<SkyTraffic>, Without<SkyHolo>)>,
    mut lamps: Query<&mut MeshMaterial3d<StandardMaterial>>,
) {
    let clk = room.clock as f32;
    for (tv, mut tf) in &mut trams {
        if let Some(tram) = city.city.trams.get(tv.index) {
            let (p, d, _) = tram.state_at(room.clock);
            tf.translation = p;
            tf.rotation = Quat::from_rotation_y(d.x.atan2(d.z));
        }
    }
    for (dr, mut tf) in &mut drones {
        let a = clk * dr.speed + dr.phase;
        let next = dr.center + Vec3::new(a.cos() * dr.radius, (a * 1.7).sin() * dr.bob, a.sin() * dr.radius);
        let fwd = Vec3::new(-a.sin() * dr.speed, 0.0, a.cos() * dr.speed);
        tf.translation = next;
        tf.rotation = Quat::from_rotation_y(fwd.x.atan2(fwd.z));
    }
    for (st, mut tf) in &mut shuttles {
        let t = ((room.clock * st.speed as f64 / st.span as f64) + st.phase as f64).rem_euclid(1.0) as f32;
        tf.translation = st.origin + st.dir * ((t - 0.5) * st.span);
    }
    for (h, mut tf) in &mut holos {
        tf.translation.y = h.base_y + (clk * 1.1 + h.phase).sin() * 0.65;
        tf.rotation = Quat::from_rotation_y(clk * 0.35 + h.phase);
    }
    let (Some(streets), Some(fleet), Some(glow)) = (streets, fleet, glow) else { return };
    let eye = cam.single().map_or(Vec3::ZERO, |t| t.translation());
    // High above the streets the small are not worth a look.
    let reach = (quality.detail * 2.1).max(320.0) + (eye.y - 40.0).max(0.0) * 1.2;
    let lit = skies.beams() > 0.004;
    let mut near: Vec<(f32, usize, Pose)> = Vec::new();
    for (mut c, mut tf, mut v, mut mesh) in &mut cars {
        let mut p = streets.0.pose(c.index, room.clock);
        if let Some(at) = parked(&args, &fleet.models, c.index) {
            p = Pose { pos: at, yaw: 0.0, speed: 0.0, braking: true, signs: 0, rolled: 0.0 };
        }
        let far = p.pos.distance(eye);
        let seen = far < reach;
        v.set_if_neq(if seen { Visibility::Inherited } else { Visibility::Hidden });
        if seen {
            *tf = place(&p);
            let level = level(far, c.level);
            if level != c.level {
                c.level = level;
                if let Some(k) = Model::ALL.iter().position(|m| *m == fleet.models[c.index]) {
                    mesh.0 = fleet.wholes[k][level].clone();
                }
            }
        }
        if let Ok((mut t, mut v)) = glows.get_mut(c.glow) {
            v.set_if_neq(if seen && lit { Visibility::Inherited } else { Visibility::Hidden });
            if seen && lit {
                *t = place(&p);
            }
        }
        if let Ok((mut t, mut v)) = glows.get_mut(c.shade) {
            let throws = far < quality.shadow_range * 0.8;
            v.set_if_neq(if throws { Visibility::Inherited } else { Visibility::Hidden });
            if throws {
                *t = place(&p);
            }
        }
        if far < NEAR {
            near.push((far, c.index, p));
        }
    }
    near.sort_by(|a, b| a.0.total_cmp(&b.0));
    // A body goes back when its car has gone, and only then to another.
    for (mut b, _, mut v) in &mut bodies {
        if let Some(k) = b.lent
            && !near.iter().any(|n| n.1 == k)
        {
            b.lent = None;
            v.set_if_neq(Visibility::Hidden);
        }
    }
    let blink = (room.clock * 1.5).fract() < 0.5;
    let mut lent = Vec::new();
    for (_, k, p) in &near {
        let model = fleet.models[*k];
        let found = bodies.iter_mut().filter(|b| b.0.model == model && b.0.lent.is_none_or(|l| l == *k)).max_by_key(|b| b.0.lent == Some(*k));
        let Some((mut b, mut tf, mut v)) = found else { continue };
        if b.lent != Some(*k) {
            b.lent = Some(*k);
            if let Ok(mut m) = lamps.get_mut(b.coat) {
                m.0 = fleet.paints[fleet.paint[*k]].clone();
            }
        }
        lent.push(*k);
        v.set_if_neq(Visibility::Inherited);
        *tf = place(p);
        for w in b.wheels {
            if let Ok((mut t, _)) = parts.get_mut(w) {
                t.rotation = Quat::from_rotation_x(-(p.rolled / b.radius) % TAU);
            }
        }
        for (side, e) in b.signs.into_iter().enumerate() {
            if let Ok((_, mut v)) = parts.get_mut(e) {
                let on = blink && p.signs == [-1, 1][side];
                v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
        if let Ok(mut m) = lamps.get_mut(b.brakes) {
            let want = &glow.red[p.braking as usize];
            if m.0 != *want {
                m.0 = want.clone();
            }
        }
    }
    // Whoever has a body of its own is not drawn twice.
    for (c, _, mut v, _) in &mut cars {
        if lent.contains(&c.index) {
            v.set_if_neq(Visibility::Hidden);
            if let Ok((_, mut v)) = glows.get_mut(c.glow) {
                v.set_if_neq(Visibility::Hidden);
            }
        }
    }
}

/// Light that a car throws, in front or behind; lent to whichever cars are nearest.
#[derive(Component)]
pub struct Throw {
    rank: usize,
    front: bool,
}

/// This many cars light the road for real. For the rest the painted light has to do.
const THROWS: usize = 7;

pub fn hang_lights(mut commands: Commands) {
    for rank in 0..THROWS {
        commands.spawn((Throw { rank, front: true }, SpotLight { intensity: 0.0, range: 34.0, radius: 0.10, inner_angle: 0.20, outer_angle: 0.58, color: Color::srgb(1.0, 0.95, 0.86), shadow_maps_enabled: false, ..default() }, Transform::default(), Visibility::Hidden));
        commands.spawn((Throw { rank, front: false }, SpotLight { intensity: 0.0, range: 7.5, radius: 0.20, inner_angle: 0.5, outer_angle: 1.25, color: Color::srgb(1.0, 0.07, 0.035), shadow_maps_enabled: false, ..default() }, Transform::default(), Visibility::Hidden));
    }
}

/// Head and tail lights of the nearest cars on the road, on walls and on each other; and for
/// rays the strips themselves, wherever they are just now.
/// Uses persistent slot hysteresis + smooth 15 m distance fade + gain ramping so cars never
/// pop off/on while walking slowly along a street.
#[allow(clippy::too_many_arguments)]
pub fn throw(
    (streets, fleet): (Option<Res<Streets>>, Option<Res<Fleet>>),
    (room, skies, args, time): (Res<Room>, Res<Skies>, Res<Args>, Res<Time>),
    cam: Query<&GlobalTransform, With<MainCamera>>,
    traced: Query<(), With<crate::rays::Traced>>,
    mut moving: ResMut<crate::rays::Moving>,
    mut q: Query<(&Throw, &mut SpotLight, &mut Transform, &mut Visibility)>,
    mut active_gain: Local<std::collections::HashMap<usize, f32>>,
) {
    let (Some(streets), Some(fleet)) = (streets, fleet) else { return };
    let eye = cam.single().map_or(Vec3::ZERO, |t| t.translation());
    let dt = time.delta_secs().clamp(1.0 / 240.0, 0.1);
    let on = (skies.beams() / 0.24).clamp(0.0, 1.2);
    let mut ranked: Vec<(f32, f32, usize, Transform, Model, bool)> = vec![];
    if on > 0.02 && eye.y < 90.0 {
        for (k, model) in fleet.models.iter().enumerate() {
            let mut p = streets.0.pose(k, room.clock);
            if let Some(at) = parked(&args, &fleet.models, k) {
                p = Pose { pos: at, yaw: 0.0, speed: 0.0, braking: true, signs: 0, rolled: 0.0 };
            }
            let far = p.pos.distance(eye);
            let prev = active_gain.get(&k).copied().unwrap_or(0.0);
            let keep_limit = if prev > 0.01 { 87.0 } else { 75.0 };
            if far < keep_limit {
                // 12 m selection hysteresis prevents #7/#8 cars swapping every meter walked.
                let score = far - if prev > 0.01 { 12.0 } else { 0.0 };
                ranked.push((score, far, k, place(&p), *model, p.braking));
            }
        }
        ranked.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.2.cmp(&b.2)));
        ranked.truncate(THROWS);
    }
    let selected: std::collections::HashSet<usize> = ranked.iter().map(|r| r.2).collect();
    // Smoothly ramp active car gains in and unselected ones out (~0.28 s fade).
    let ramp = dt * 3.5;
    for (_, _, k, ..) in &ranked {
        let g = active_gain.entry(*k).or_insert(0.0);
        *g = (*g + ramp).min(1.0);
    }
    active_gain.retain(|k, g| {
        if !selected.contains(k) {
            *g = (*g - ramp).max(0.0);
        }
        *g > 0.005
    });
    // Sort selected cars deterministically by car ID so spotlight/GPU slots never scramble.
    ranked.sort_by_key(|r| r.2);
    let smooth_fade = |far: f32| {
        let t = ((75.0 - far) / 15.0).clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    };
    let rays = !traced.is_empty();
    moving.0.clear();
    if rays {
        for (_, far, k, t, m, braking) in &ranked {
            let gain = on * smooth_fade(*far) * active_gain.get(k).copied().unwrap_or(0.0);
            if gain <= 0.002 {
                continue;
            }
            let (half, wide) = (m.length() * 0.5, m.girth().0 * 0.80);
            let y = if *m == Model::Bus { 0.72 } else { 0.64 };
            let side = t.rotation * Vec3::X * wide;
            moving.0.push((t.transform_point(Vec3::new(0.0, y, -half - 0.10)), side, 0.05, Vec3::new(1.0, 0.95, 0.86) * 48.0 * gain));
            moving.0.push((t.transform_point(Vec3::new(0.0, y + 0.18, half + 0.10)), side, 0.03, Vec3::new(1.0, 0.045, 0.025) * if *braking { 34.0 } else { 15.0 } * gain));
        }
    }
    for (th, mut l, mut t, mut v) in &mut q {
        let Some((_, far, k, at, m, braking)) = ranked.get(th.rank).filter(|_| !rays) else {
            v.set_if_neq(Visibility::Hidden);
            continue;
        };
        let share = on * smooth_fade(*far) * active_gain.get(k).copied().unwrap_or(0.0);
        if share <= 0.002 {
            v.set_if_neq(Visibility::Hidden);
            continue;
        }
        v.set_if_neq(Visibility::Inherited);
        let half = m.length() * 0.5;
        let (z, way) = if th.front { (-half - 0.05, Vec3::new(0.0, -0.115, -1.0)) } else { (half + 0.05, Vec3::new(0.0, -0.75, 1.0)) };
        l.intensity = if th.front { 520_000.0 } else if *braking { 95_000.0 } else { 42_000.0 } * share;
        *t = Transform::from_translation(at.transform_point(Vec3::new(0.0, 0.68, z))).looking_to(at.rotation * way, Vec3::Y);
    }
}

/// Turn the fans near the camera and hide the rest.
pub fn spin(quality: Res<Quality>, settings: Res<crate::settings::Settings>, cam: Query<&Transform, (With<MainCamera>, Without<Blades>)>, mut q: Query<(&Blades, &mut Transform, &mut Visibility)>, time: Res<Time>) {
    let Ok(cam) = cam.single() else { return };
    let eye = Vec2::new(cam.translation.x, cam.translation.z);
    // Without the boxes they sit in there is nothing for them to turn in.
    let reach = if settings.gameplay.disable_props { 0.0 } else { quality.detail * 0.5 };
    for (b, mut t, mut v) in &mut q {
        let near = b.at.distance(eye) < reach;
        v.set_if_neq(if near { Visibility::Inherited } else { Visibility::Hidden });
        if near {
            t.rotate_y(b.speed * time.delta_secs());
        }
    }
}

/// Red beacons breathe in and out; headlights come on with the dark.
pub fn lights((skies, room, rays): (Res<Skies>, Res<Room>, Query<(), With<crate::rays::Traced>>), set: Res<CityMaterials>, glow: Option<Res<TrafficGlow>>, mut mats: ResMut<Assets<StandardMaterial>>, time: Res<Time>, mut last: Local<Option<f32>>) {
    let beat = (time.elapsed_secs() * 0.62).fract();
    let on = if beat < 0.5 { (beat * TAU).sin().max(0.0).powf(0.6) } else { 0.0 };
    if let Some(mut m) = set.plain.get(&Look::Beacon).and_then(|h| mats.get_mut(h)) {
        m.emissive = LinearRgba::rgb(1.0, 0.07, 0.03) * (0.25 + skies.beacon() * on);
    }
    let Some(glow) = glow else { return };
    // Rays see for themselves how dark it is under a car. By day in the dry it is less so.
    let dark = if rays.is_empty() { 0.55 + 0.45 * room.air.wet } else { 0.0 };
    if mats.get(&glow.under).is_some_and(|m| (m.base_color.alpha() - dark).abs() > 0.004)
        && let Some(mut m) = mats.get_mut(&glow.under)
    {
        m.base_color.set_alpha(dark);
    }
    let k = skies.beams();
    if !glow.is_added() && last.is_some_and(|l| (l - k).abs() < 0.004) {
        return;
    }
    *last = Some(k);
    // A share of what they are at night.
    let on = (k / 0.24).clamp(0.0, 1.0);
    let mut paint = |h: &Handle<StandardMaterial>, c: LinearRgba| {
        if let Some(mut m) = mats.get_mut(h) {
            m.base_color = Color::LinearRgba(c);
        }
    };
    paint(&glow.head, LinearRgba::rgb(1.0, 0.86, 0.62) * k);
    paint(&glow.tail, LinearRgba::rgb(1.0, 0.06, 0.03) * k * 0.45);
    paint(&glow.far, LinearRgba::WHITE * k);
    // By day only the brakes shine; after dark all lamps do.
    for (h, c) in [
        (&glow.white, LinearRgba::rgb(3.4, 3.1, 2.6) * (0.25 + 0.75 * on.sqrt())),
        (&glow.red[0], LinearRgba::rgb(1.9, 0.05, 0.03) * (0.7 * on.sqrt())),
        (&glow.red[1], LinearRgba::rgb(4.6, 0.13, 0.07)),
        (&glow.amber, LinearRgba::rgb(5.0, 1.9, 0.10)),
    ] {
        if let Some(mut m) = mats.get_mut(h) {
            m.emissive = c;
        }
    }
}
