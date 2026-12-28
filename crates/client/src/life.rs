//! Things that move in the city: traffic, rooftop fans and aviation beacons.

use crate::args::Args;
use crate::city_view::{CityMaterials, CityPart, CityRes, Look};
use crate::graphics::Quality;
use crate::player::MainCamera;
use crate::sky::Skies;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use crate::vehicles::{self, Model};
use shared::city::{BLOCKS, HALF_EXTENT, PITCH};
use shared::rng::Rng;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

/// Middle of the road to its kerb, and one of its four lanes.
pub const ROAD: f32 = 6.3;
const LANE: f32 = ROAD / 2.0;
/// Everybody drives at the same speed, metres a second. Crossings are [`PITCH`] apart, so
/// whoever finds one of them free finds all of them free.
const SPEED: f32 = 12.5;
/// Endless loops, a whole number of blocks long.
const LOOP: f32 = HALF_EXTENT * 2.0 + PITCH * 2.0;
/// How far a car falls behind and catches up again, metres, and how often, 1/s.
const SWAY: (f32, f32) = (2.4, 0.62);
/// Wheels turn and windows shine up to here; further off a car is one piece.
const NEAR: f32 = 130.0;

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
    sway: f32,
    /// Standing here instead, for pictures.
    parked: Option<Vec3>,
    close: Entity,
    far: Entity,
    wheels: [Entity; 2],
    radius: f32,
    brakes: Entity,
}

impl Car {
    /// Metres along its loop, and whether it is on the brakes.
    fn at(&self, clock: f32) -> (f32, bool) {
        let a = clock * SWAY.1 + self.sway;
        (self.phase + clock * SPEED + SWAY.0 * a.sin(), a.sin() > 0.45)
    }
}

/// Where the cars of a street may be at the start, metres after a crossing. Those of the
/// other direction are half a block behind, so that they get there when these are gone.
fn window(along_x: bool, slot: usize) -> f32 {
    (if along_x { 0.0 } else { PITCH * 0.5 }) + [0.0, 18.0][slot]
}

/// What the signals show at a time: for streets along x, then along z. 0 is green, 1
/// amber, 2 red.
pub fn signals(clock: f32) -> [usize; 2] {
    let at = (clock * SPEED).rem_euclid(PITCH);
    // Cars along x arrive while this is between 80 and 100, the others half a turn later.
    let show = |v: f32| if (0.0..44.0).contains(&v) { 0 } else if (44.0..50.0).contains(&v) { 1 } else { 2 };
    [show((at - 66.0).rem_euclid(PITCH)), show((at - 16.0).rem_euclid(PITCH))]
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
    /// Back lamps driving and braking.
    red: [Handle<StandardMaterial>; 2],
    white: Handle<StandardMaterial>,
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

/// (Re)build traffic and fans when the city or the quality changes.
pub fn populate(
    mut commands: Commands,
    city: Res<CityRes>,
    quality: Res<Quality>,
    args: Res<Args>,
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
    let body = mats.add(StandardMaterial { perceptual_roughness: 0.45, metallic: 0.3, ..default() });
    let mut glow = |c: LinearRgba| {
        mats.add(StandardMaterial { base_color: Color::LinearRgba(c), unlit: true, alpha_mode: AlphaMode::Add, fog_enabled: false, ..default() })
    };
    let (head, tail) = (glow(LinearRgba::BLACK), glow(LinearRgba::BLACK));
    let mut bulb = |c: [f32; 3]| mats.add(StandardMaterial { base_color: Color::linear_rgb(c[0], c[1], c[2]), perceptual_roughness: 0.18, ..default() });
    let (white, red) = (bulb([0.80, 0.82, 0.85]), [bulb([0.30, 0.012, 0.010]), bulb([0.42, 0.015, 0.012])]);
    // What cars are painted in: mostly no colour at all, and never a loud one.
    let paints: Vec<_> = [[0.74, 0.75, 0.76], [0.42, 0.44, 0.46], [0.15, 0.16, 0.175], [0.022, 0.024, 0.028], [0.030, 0.060, 0.130], [0.190, 0.018, 0.020], [0.055, 0.085, 0.070], [0.36, 0.31, 0.24], [0.80, 0.46, 0.030]]
        .iter()
        .map(|c| mats.add(StandardMaterial { base_color: Color::linear_rgb(c[0], c[1], c[2]), perceptual_roughness: 0.24, metallic: 0.15, reflectance: 0.62, ..default() }))
        .collect();
    let taxi_paint = paints.len() - 1;
    let pane = mats.add(StandardMaterial { base_color: Color::linear_rgb(0.012, 0.016, 0.019), perceptual_roughness: 0.07, reflectance: 0.6, ..default() });
    let trim = mats.add(StandardMaterial { perceptual_roughness: 0.52, metallic: 0.25, ..default() });
    let models: Vec<_> = Model::ALL
        .iter()
        .map(|m| {
            let p = vehicles::build(*m);
            let half = m.length() * 0.5;
            let mut add = |m| meshes.add(m);
            (*m, p.axles, add(p.paint), add(p.glass), add(p.trim), add(p.axle), add(p.far), add(p.front_lamps), add(p.back_lamps), add(beam(-half, -half - 14.5, 1.9)), add(beam(half, half + 8.5, 1.5)))
        })
        .collect();
    let mut r = Rng::new(city.city.seed ^ 0x007A_FF1C);
    // The two avenues in the middle end at the Spire.
    let avenues: Vec<i32> = (0..=BLOCKS).filter(|k| *k != BLOCKS / 2).collect();
    let cells = (LOOP / PITCH) as usize;
    let mut places: Vec<(bool, i32, f32, f32, usize)> = Vec::new();
    for along_x in [false, true] {
        for a in &avenues {
            for dir in [-1.0, 1.0] {
                for lane in [0.5, 1.5] {
                    places.extend((0..cells * 2).map(|k| (along_x, *a, dir, lane, k)));
                }
            }
        }
    }
    let shown = args.parade.map_or(0, |_| Model::ALL.len());
    for i in 0..quality.traffic.min(places.len()) {
        // Any place that is still free.
        let j = i + r.below(places.len() - i);
        places.swap(i, j);
        let (along_x, a, dir, lane, k) = places[i];
        let avenue = (a as f32 - BLOCKS as f32 * 0.5) * PITCH;
        let side = if along_x { dir } else { -dir };
        // Long ones only where nobody follows close behind.
        let long = k % 2 == 0 && !places[..i].contains(&(along_x, a, dir, lane, k + 1));
        let pick = r.f();
        let model = match pick {
            x if x < 0.34 => Model::Sedan,
            x if x < 0.46 => Model::Taxi,
            x if x < 0.58 => Model::Coupe,
            x if x < 0.80 => Model::Hatch,
            x if x < 0.92 || !long || lane < 1.0 => Model::Van,
            _ => Model::Bus,
        };
        let model = if i < shown { Model::ALL[i] } else { model };
        let parked = args.parade.filter(|_| i < shown).map(|[x, z]| Vec3::new(x + (i as f32 - 2.5) * 3.3, 0.0, z));
        let paint = match model {
            Model::Taxi => taxi_paint,
            Model::Van => r.below(3),
            Model::Bus => [0, 4, 6][r.below(3)],
            _ => r.below(taxi_paint),
        };
        let paint = if parked.is_some() { [5, 8, 4, 1, 0, 6][i] } else { paint };
        let paint = &paints[paint];
        let (_, axles, coat, glass, bits, axle, far, lamps, tails, front, back) = models.iter().find(|m| m.0 == model).unwrap();
        let hidden = Visibility::Hidden;
        let part = |m: &Handle<Mesh>, h: &Handle<StandardMaterial>| (Mesh3d(m.clone()), MeshMaterial3d(h.clone()));
        let whole = commands.spawn(part(far, paint)).id();
        let wheels = [0, 1].map(|k| commands.spawn((part(axle, &body), Transform::from_translation(axles[k]))).id());
        let brakes = commands.spawn((part(tails, &red[0]), NotShadowCaster)).id();
        let close = commands.spawn((Transform::default(), hidden)).with_children(|p| {
            p.spawn(part(coat, paint));
            p.spawn(part(glass, &pane));
            p.spawn(part(bits, &trim));
        }).add_children(&wheels).id();
        let car = Car { along_x, dir, lane: avenue + side * LANE * lane, phase: (k / 2) as f32 * PITCH + window(along_x, k % 2), sway: (a as f32 * 1.7 + lane * 3.1 + dir + (k / 2) as f32 * 2.3).rem_euclid(TAU), parked, close, far: whole, wheels, radius: axles[0].y, brakes };
        commands
            .spawn((CityPart, car, Transform::default(), Visibility::default()))
            .add_children(&[close, whole, brakes])
            .with_children(|p| {
                p.spawn((part(lamps, &white), NotShadowCaster));
                for (m, h) in [(front, &head), (back, &tail)] {
                    p.spawn((part(m, h), Transform::from_xyz(0.0, 0.05, 0.0), NotShadowCaster));
                }
            });
    }
    commands.insert_resource(TrafficGlow { head, tail, red, white });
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

pub fn drive(
    mut cars: Query<(&Car, &mut Transform)>,
    mut wheels: Query<&mut Transform, Without<Car>>,
    mut shown: Query<&mut Visibility>,
    mut lamps: Query<&mut MeshMaterial3d<StandardMaterial>>,
    cam: Query<&GlobalTransform, With<MainCamera>>,
    glow: Option<Res<TrafficGlow>>,
    time: Res<Time>,
) {
    let clock = time.elapsed_secs_wrapped();
    let eye = cam.single().map_or(Vec3::ZERO, |t| t.translation());
    for (c, mut tf) in &mut cars {
        let (s, braking) = c.at(clock);
        let along = (s.rem_euclid(LOOP) - LOOP * 0.5) * c.dir;
        // Cars face -Z; turn them down their street.
        *tf = if c.along_x {
            Transform::from_xyz(along, 0.0, c.lane).with_rotation(Quat::from_rotation_y(-FRAC_PI_2 * c.dir))
        } else {
            Transform::from_xyz(c.lane, 0.0, along).with_rotation(Quat::from_rotation_y(if c.dir > 0.0 { PI } else { 0.0 }))
        };
        if let Some(p) = c.parked {
            *tf = Transform::from_translation(p);
        }
        let near = tf.translation.distance_squared(eye) < NEAR * NEAR;
        for (e, on) in [(c.close, near), (c.far, !near)] {
            if let Ok(mut v) = shown.get_mut(e) {
                v.set_if_neq(if on { Visibility::Inherited } else { Visibility::Hidden });
            }
        }
        if near {
            for w in c.wheels {
                if let Ok(mut t) = wheels.get_mut(w) {
                    t.rotation = Quat::from_rotation_x(-(s / c.radius) % TAU);
                }
            }
        }
        if let (Ok(mut m), Some(g)) = (lamps.get_mut(c.brakes), &glow) {
            let want = &g.red[braking as usize];
            if m.0 != *want {
                m.0 = want.clone();
            }
        }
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
    let k = [0.0, 0.07, 0.24][skies.current];
    if let Some(mut m) = mats.get_mut(&glow.head) {
        m.base_color = Color::LinearRgba(LinearRgba::rgb(1.0, 0.86, 0.62) * k);
    }
    if let Some(mut m) = mats.get_mut(&glow.tail) {
        m.base_color = Color::LinearRgba(LinearRgba::rgb(1.0, 0.06, 0.03) * k * 0.45);
    }
    // By day only the brakes shine; after dark all lamps do.
    for (h, c) in [(&glow.white, LinearRgba::rgb(3.4, 3.1, 2.6) * [0.25, 0.9, 1.0][skies.current]), (&glow.red[0], LinearRgba::rgb(1.9, 0.05, 0.03) * [0.0, 0.55, 0.7][skies.current]), (&glow.red[1], LinearRgba::rgb(4.6, 0.13, 0.07))] {
        if let Some(mut m) = mats.get_mut(h) {
            m.emissive = c;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Two cars on crossing streets are never in the crossing together, whatever they
    /// are: half a bus and half a road from its middle at the least.
    #[test]
    fn nobody_drives_through_anybody() {
        let reach = ROAD + Model::Bus.length() * 0.5;
        let from_crossing = |along_x: bool, slot: usize, sway: f32, clock: f32| {
            let s = window(along_x, slot) + clock * SPEED + sway;
            (s + PITCH * 0.5).rem_euclid(PITCH) - PITCH * 0.5
        };
        for t in 0..800 {
            let clock = t as f32 * 0.01;
            for (i, j) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
                for (a, b) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                    let (x, z) = (from_crossing(true, i, a * SWAY.0, clock), from_crossing(false, j, b * SWAY.0, clock));
                    assert!(x.abs() > reach || z.abs() > reach, "{x} and {z} at {clock}");
                }
            }
            // And the signals are true: whoever is in the middle has green or amber.
            for (k, along_x) in [true, false].into_iter().enumerate() {
                for slot in 0..2 {
                    for sway in [-SWAY.0, SWAY.0] {
                        if from_crossing(along_x, slot, sway, clock).abs() < ROAD {
                            assert!(signals(clock)[k] < 2, "red for {along_x} at {clock}");
                        }
                    }
                }
            }
            let s = signals(clock);
            assert!(s.contains(&2), "{s:?}: both may go");
        }
        // Behind each other on one lane there is room for the longest that goes there.
        const { assert!(18.0 - 2.0 * SWAY.0 > 11.6 * 0.5 + 6.3 * 0.5) };
    }
}
