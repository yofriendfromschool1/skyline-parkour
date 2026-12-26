//! Things that move in the city: traffic, rooftop fans and aviation beacons.

use crate::city_view::{CityMaterials, CityPart, CityRes, Look};
use crate::graphics::Quality;
use crate::player::MainCamera;
use crate::sky::Skies;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use shared::city::{BLOCKS, HALF_EXTENT, PITCH};
use shared::rng::Rng;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// A car on an endless loop along one avenue.
#[derive(Component)]
pub struct Car {
    /// Runs along x (true) or z.
    along_x: bool,
    /// +1 or -1.
    dir: f32,
    /// Position across the street and phase along it.
    lane: f32,
    phase: f32,
    speed: f32,
}

#[derive(Component)]
pub struct Blades {
    speed: f32,
    at: Vec2,
}

/// The light trail behind and ahead of a car, brighter after dark.
#[derive(Resource)]
pub struct TrafficGlow {
    head: Handle<StandardMaterial>,
    tail: Handle<StandardMaterial>,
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

/// Simple car facing -Z: body, cabin, wheels.
fn car_mesh(paint: [f32; 3], van: bool) -> Mesh {
    let mut b = Builder::default();
    let glass = [0.03, 0.045, 0.055];
    b.block(Vec3::new(0.0, 0.62, 0.0), Vec3::new(0.92, 0.32, 2.15), paint);
    if van {
        b.block(Vec3::new(0.0, 1.35, 0.35), Vec3::new(0.90, 0.55, 1.75), paint);
        b.block(Vec3::new(0.0, 1.28, -1.42), Vec3::new(0.82, 0.32, 0.05), glass);
    } else {
        b.block(Vec3::new(0.0, 1.14, 0.18), Vec3::new(0.78, 0.24, 1.10), glass);
        b.block(Vec3::new(0.0, 1.40, 0.18), Vec3::new(0.74, 0.04, 0.95), paint);
    }
    for (x, z) in [(-0.86, -1.32), (0.86, -1.32), (-0.86, 1.32), (0.86, 1.32)] {
        b.block(Vec3::new(x, 0.33, z), Vec3::new(0.12, 0.33, 0.33), [0.02, 0.02, 0.022]);
    }
    b.mesh()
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

/// Two small lamps at one end of a car.
fn lamps(z: f32) -> Mesh {
    let mut b = Builder::default();
    for x in [-0.66, 0.66] {
        b.block(Vec3::new(x, 0.70, z), Vec3::new(0.17, 0.08, 0.04), [1.0; 3]);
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

/// (Re)build traffic and fans when the city or the quality changes.
pub fn populate(
    mut commands: Commands,
    city: Res<CityRes>,
    quality: Res<Quality>,
    old: Query<Entity, Or<(With<Car>, With<Blades>)>>,
    mut meshes: ResMut<Assets<Mesh>>,
    mut mats: ResMut<Assets<StandardMaterial>>,
    mut last: Local<Option<(u64, usize, bool)>>,
) {
    let want = (city.city.seed, quality.traffic, quality.fans);
    if *last == Some(want) {
        return;
    }
    *last = Some(want);
    for e in &old {
        commands.entity(e).despawn();
    }
    let body = mats.add(StandardMaterial { perceptual_roughness: 0.32, metallic: 0.2, reflectance: 0.6, ..default() });
    let mut glow = |c: LinearRgba| {
        mats.add(StandardMaterial { base_color: Color::LinearRgba(c), unlit: true, alpha_mode: AlphaMode::Add, fog_enabled: false, ..default() })
    };
    let (head, tail) = (glow(LinearRgba::BLACK), glow(LinearRgba::BLACK));
    let mut bulb = |c: LinearRgba| mats.add(StandardMaterial { base_color: Color::LinearRgba(c), unlit: true, ..default() });
    let (white, red) = (bulb(LinearRgba::rgb(3.2, 2.9, 2.3)), bulb(LinearRgba::rgb(2.6, 0.10, 0.06)));
    let paints = [[0.62, 0.63, 0.65], [0.05, 0.055, 0.065], [0.45, 0.03, 0.025], [0.04, 0.12, 0.34], [0.72, 0.42, 0.03], [0.30, 0.31, 0.33]];
    let cars: Vec<Handle<Mesh>> = paints.iter().enumerate().map(|(i, p)| meshes.add(car_mesh(*p, i % 3 == 2))).collect();
    let (front, back) = (meshes.add(beam(-2.2, -17.0, 1.9)), meshes.add(beam(2.2, 11.0, 1.5)));
    let (front_lamps, back_lamps) = (meshes.add(lamps(-2.15)), meshes.add(lamps(2.15)));
    let mut r = Rng::new(city.city.seed ^ 0x007A_FF1C);
    let span = HALF_EXTENT * 2.0 + 160.0;
    for i in 0..quality.traffic {
        let along_x = i % 2 == 0;
        let dir = if r.chance(0.5) { 1.0 } else { -1.0 };
        // Avenue centre lines lie between blocks; keep to the right of them.
        let avenue = (r.below(BLOCKS as usize + 1) as f32 - BLOCKS as f32 * 0.5) * PITCH;
        let side = if along_x { dir } else { -dir };
        let car = Car { along_x, dir, lane: avenue + side * 1.55, phase: r.f() * span, speed: r.range(9.0, 17.0) };
        commands
            .spawn((CityPart, car, Mesh3d(cars[r.below(cars.len())].clone()), MeshMaterial3d(body.clone()), Transform::default()))
            .with_children(|p| {
                for (m, h, y) in [(&front, &head, 0.05), (&back, &tail, 0.05), (&front_lamps, &white, 0.0), (&back_lamps, &red, 0.0)] {
                    p.spawn((Mesh3d(m.clone()), MeshMaterial3d(h.clone()), Transform::from_xyz(0.0, y, 0.0), NotShadowCaster));
                }
            });
    }
    commands.insert_resource(TrafficGlow { head, tail });
    if quality.fans {
        let blades = meshes.add(fan_mesh());
        for f in &city.city.fans {
            commands.spawn((
                CityPart,
                Blades { speed: r.range(5.0, 11.0) / f.radius.sqrt(), at: Vec2::new(f.pos.x, f.pos.z) },
                Mesh3d(blades.clone()),
                MeshMaterial3d(body.clone()),
                Transform::from_translation(f.pos).with_scale(Vec3::new(f.radius, 1.0, f.radius)),
                NotShadowCaster,
            ));
        }
    }
}

pub fn drive(mut q: Query<(&Car, &mut Transform)>, time: Res<Time>) {
    let t = time.elapsed_secs_wrapped();
    let span = HALF_EXTENT * 2.0 + 160.0;
    for (c, mut tf) in &mut q {
        let s = (c.phase + t * c.speed).rem_euclid(span) - span * 0.5;
        let along = s * c.dir;
        // Cars face -Z; turn them down their street.
        *tf = if c.along_x {
            Transform::from_xyz(along, 0.0, c.lane).with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * c.dir))
        } else {
            Transform::from_xyz(c.lane, 0.0, along).with_rotation(Quat::from_rotation_y(if c.dir > 0.0 { PI } else { 0.0 }))
        };
    }
}

/// Turn the fans near the camera and hide the rest.
pub fn spin(quality: Res<Quality>, cam: Query<&Transform, (With<MainCamera>, Without<Blades>)>, mut q: Query<(&Blades, &mut Transform, &mut Visibility)>, time: Res<Time>) {
    let Ok(cam) = cam.single() else { return };
    let eye = Vec2::new(cam.translation.x, cam.translation.z);
    let reach = quality.detail * 0.5;
    for (b, mut t, mut v) in &mut q {
        let near = b.at.distance(eye) < reach;
        v.set_if_neq(if near { Visibility::Inherited } else { Visibility::Hidden });
        if near {
            t.rotate_y(b.speed * time.delta_secs());
        }
    }
}

/// Red beacons breathe in and out; headlights come on with the dark.
pub fn lights(skies: Res<Skies>, set: Res<CityMaterials>, glow: Option<Res<TrafficGlow>>, mut mats: ResMut<Assets<StandardMaterial>>, time: Res<Time>, mut last: Local<Option<usize>>) {
    let beat = (time.elapsed_secs() * 0.62).fract();
    let on = if beat < 0.5 { (beat * TAU).sin().max(0.0).powf(0.6) } else { 0.0 };
    if let Some(mut m) = set.plain.get(&Look::Beacon).and_then(|h| mats.get_mut(h)) {
        let k = [6.0, 11.0, 18.0][skies.current];
        m.emissive = LinearRgba::rgb(1.0, 0.07, 0.03) * (0.25 + k * on);
    }
    let Some(glow) = glow else { return };
    if !glow.is_added() && *last == Some(skies.current) {
        return;
    }
    *last = Some(skies.current);
    let k = [0.0, 0.30, 0.95][skies.current];
    if let Some(mut m) = mats.get_mut(&glow.head) {
        m.base_color = Color::LinearRgba(LinearRgba::rgb(1.0, 0.86, 0.62) * k);
    }
    if let Some(mut m) = mats.get_mut(&glow.tail) {
        m.base_color = Color::LinearRgba(LinearRgba::rgb(1.0, 0.06, 0.03) * k * 1.3);
    }
}
