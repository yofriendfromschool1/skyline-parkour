//! Turns the shared city into batched meshes, materials and Avian colliders.

use crate::textures::{self, FACADE_M, Facade, SurfaceMaps};
use avian3d::prelude::*;
use bevy::asset::RenderAssetUsages;
use bevy::light::NotShadowCaster;
use bevy::mesh::{Indices, PrimitiveTopology};
use bevy::prelude::*;
use shared::city::City;
use shared::rng::Rng;
use shared::world::{Role, Shape, Solid, Surface};
use std::collections::BTreeMap;
use std::f32::consts::TAU;

/// The generated city plus its headless collision world (used by the bot).
#[derive(Resource)]
pub struct CityRes {
    pub city: City,
}

/// Everything spawned for the current city, so it can be swapped for another seed.
#[derive(Component)]
pub struct CityPart;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Look {
    Concrete,
    Glass,
    Brick,
    Panel,
    Paint,
    Metal,
    RoofLight,
    RoofDark,
    Asphalt,
    Sidewalk,
    CueRed,
    CueOrange,
    CueCyan,
    CueYellow,
    NeonPink,
    NeonCyan,
    NeonAmber,
    Beacon,
    /// Baked contact shadows.
    Contact,
}

const LOOKS: [Look; 19] = [
    Look::Concrete,
    Look::Glass,
    Look::Brick,
    Look::Panel,
    Look::Paint,
    Look::Metal,
    Look::RoofLight,
    Look::RoofDark,
    Look::Asphalt,
    Look::Sidewalk,
    Look::CueRed,
    Look::CueOrange,
    Look::CueCyan,
    Look::CueYellow,
    Look::NeonPink,
    Look::NeonCyan,
    Look::NeonAmber,
    Look::Beacon,
    Look::Contact,
];

/// Paint colour of the runner cues. They glow after dark so routes stay readable.
pub fn cue_color(l: Look) -> Option<LinearRgba> {
    Some(match l {
        Look::CueRed => LinearRgba::rgb(0.86, 0.035, 0.025),
        Look::CueOrange => LinearRgba::rgb(1.0, 0.24, 0.02),
        Look::CueCyan => LinearRgba::rgb(0.02, 0.56, 0.72),
        Look::CueYellow => LinearRgba::rgb(1.0, 0.55, 0.02),
        _ => return None,
    })
}

#[derive(Resource)]
pub struct CityMaterials(pub BTreeMap<Look, Handle<StandardMaterial>>);

pub fn neon_color(l: Look) -> Option<LinearRgba> {
    Some(match l {
        Look::NeonPink => LinearRgba::rgb(1.0, 0.09, 0.42),
        Look::NeonCyan => LinearRgba::rgb(0.05, 0.85, 1.0),
        Look::NeonAmber => LinearRgba::rgb(1.0, 0.48, 0.08),
        Look::Beacon => LinearRgba::rgb(1.0, 0.12, 0.06),
        _ => return None,
    })
}

/// Material family, tint and texture scale (metres per repeat) of a surface.
fn style(s: Surface, tint: f32) -> (Look, Vec3, f32) {
    let v = 0.90 + 0.16 * tint;
    // Gentle hue drift so neighbouring buildings differ.
    let warm = Vec3::new(1.0 + (tint - 0.5) * 0.10, 1.0, 1.0 - (tint - 0.5) * 0.14);
    match s {
        Surface::FacadeConcrete => (Look::Concrete, warm * v, 1.0),
        Surface::FacadeGlass => (Look::Glass, Vec3::new(0.86 + 0.2 * tint, 0.95, 1.08 - 0.12 * tint), 1.0),
        Surface::FacadeBrick => (Look::Brick, warm * (0.92 + 0.2 * tint), 1.0),
        Surface::FacadePanel => (Look::Panel, warm * v, 1.0),
        Surface::Concrete => (Look::Paint, Vec3::new(0.46, 0.47, 0.49), 5.0),
        Surface::White => (Look::Paint, Vec3::new(0.78, 0.79, 0.80), 5.0),
        Surface::Grass => (Look::Paint, Vec3::new(0.18, 0.42, 0.13), 3.0),
        Surface::RunnerRed => (Look::CueRed, Vec3::ONE, 5.0),
        Surface::RunnerOrange => (Look::CueOrange, Vec3::ONE, 5.0),
        Surface::RunnerCyan => (Look::CueCyan, Vec3::ONE, 5.0),
        Surface::RunnerYellow => (Look::CueYellow, Vec3::ONE, 5.0),
        Surface::MatBlue => (Look::Paint, Vec3::new(0.03, 0.16, 0.62), 5.0),
        Surface::Metal => (Look::Metal, Vec3::new(0.42, 0.45, 0.48), 2.0),
        Surface::Duct => (Look::Metal, Vec3::new(0.66, 0.69, 0.71), 2.0),
        Surface::RoofLight => (Look::RoofLight, Vec3::ONE, 6.0),
        Surface::RoofDark => (Look::RoofDark, Vec3::ONE, 6.0),
        Surface::Asphalt => (Look::Asphalt, Vec3::ONE, 8.0),
        Surface::Sidewalk => (Look::Sidewalk, Vec3::ONE, 12.0),
        Surface::NeonPink => (Look::NeonPink, Vec3::ONE, 1.0),
        Surface::NeonCyan => (Look::NeonCyan, Vec3::ONE, 1.0),
        Surface::NeonAmber => (Look::NeonAmber, Vec3::ONE, 1.0),
        Surface::Beacon => (Look::Beacon, Vec3::ONE, 1.0),
    }
}

pub fn make_materials(mut commands: Commands, mut images: ResMut<Assets<Image>>, mut mats: ResMut<Assets<StandardMaterial>>) {
    // Textures are independent of each other: build them on separate threads.
    let maps: Vec<(Look, Option<SurfaceMaps>)> = std::thread::scope(|s| {
        let jobs: Vec<_> = LOOKS
            .iter()
            .map(|&l| {
                s.spawn(move || {
                    let m = match l {
                        Look::Concrete => Some(textures::facade(Facade::Concrete)),
                        Look::Glass => Some(textures::facade(Facade::Glass)),
                        Look::Brick => Some(textures::facade(Facade::Brick)),
                        Look::Panel => Some(textures::facade(Facade::Panel)),
                        Look::Paint | Look::CueRed | Look::CueOrange | Look::CueCyan | Look::CueYellow => Some(textures::paint()),
                        Look::Metal => Some(textures::metal()),
                        Look::RoofLight => Some(textures::roof(false)),
                        Look::RoofDark => Some(textures::roof(true)),
                        Look::Asphalt => Some(textures::ground(false)),
                        Look::Sidewalk => Some(textures::ground(true)),
                        _ => None,
                    };
                    (l, m)
                })
            })
            .collect();
        jobs.into_iter().map(|j| j.join().expect("texture thread")).collect()
    });
    let mut out = BTreeMap::new();
    for (l, m) in maps {
        let mut mat = StandardMaterial { perceptual_roughness: 0.85, reflectance: 0.35, ..default() };
        if let Some(m) = m {
            mat.base_color_texture = Some(images.add(m.color));
            if let Some(orm) = m.orm {
                mat.metallic_roughness_texture = Some(images.add(orm));
                mat.perceptual_roughness = 1.0;
                mat.metallic = 1.0;
                mat.reflectance = 0.5;
            }
            mat.emissive_texture = m.glow.map(|g| images.add(g));
        }
        match l {
            Look::Paint => mat.perceptual_roughness = 0.62,
            Look::Metal => {
                mat.perceptual_roughness = 0.42;
                mat.metallic = 0.75;
            }
            _ => {}
        }
        if let Some(c) = cue_color(l) {
            mat.base_color = Color::LinearRgba(c);
            mat.perceptual_roughness = 0.5;
        }
        if let Some(c) = neon_color(l) {
            mat.base_color = Color::LinearRgba(c * 0.8);
        }
        if l == Look::Contact {
            mat.unlit = true;
            mat.alpha_mode = AlphaMode::Blend;
            mat.depth_bias = 40.0;
        }
        out.insert(l, mats.add(mat));
    }
    commands.insert_resource(CityMaterials(out));
}

#[derive(Default)]
struct Batch {
    pos: Vec<[f32; 3]>,
    nor: Vec<[f32; 3]>,
    uv: Vec<[f32; 2]>,
    col: Vec<[f32; 4]>,
    idx: Vec<u32>,
}

impl Batch {
    fn quad(&mut self, p: [Vec3; 4], n: Vec3, uv: [Vec2; 4], c: Vec3) {
        let b = self.pos.len() as u32;
        for k in 0..4 {
            self.pos.push(p[k].to_array());
            self.nor.push(n.to_array());
            self.uv.push(uv[k].to_array());
            self.col.push([c.x, c.y, c.z, 1.0]);
        }
        self.idx.extend([b, b + 1, b + 2, b, b + 2, b + 3]);
    }

    fn mesh(self) -> Mesh {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
            .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, self.pos)
            .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, self.nor)
            .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, self.uv)
            .with_inserted_attribute(Mesh::ATTRIBUTE_COLOR, self.col)
            .with_inserted_indices(Indices::U32(self.idx))
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Layer {
    /// Always drawn, casts shadows.
    Main,
    /// Small things that fade out with distance.
    Detail,
    /// Far scenery beyond the playable area.
    Far,
}

fn layer(s: &Solid) -> Layer {
    let size = s.half.max_element();
    match s.role {
        Role::Decor if size > 14.0 && s.surface.is_facade() => Layer::Far,
        Role::Ground | Role::Building => Layer::Main,
        Role::Route => Layer::Main,
        Role::Prop if size > 4.5 => Layer::Main,
        Role::Decor if size > 9.0 => Layer::Main,
        _ => Layer::Detail,
    }
}

type Key = (i32, i32, Layer, Look);

/// Chunk edge in metres. Big enough to keep draw calls low, small enough to cull;
/// accents have so few triangles that whole districts can share a mesh.
fn chunk(l: Layer, look: Look) -> f32 {
    let accent = cue_color(look).is_some() || neon_color(look).is_some();
    match l {
        Layer::Far => 700.0,
        Layer::Main if accent => 400.0,
        Layer::Main | Layer::Detail => 200.0,
    }
}

fn emit(batches: &mut BTreeMap<Key, Batch>, s: &Solid, index: usize) {
    let lay = layer(s);
    let size = chunk(lay, style(s.surface, s.tint).0);
    let (cx, cz) = ((s.center.x / size).floor() as i32, (s.center.z / size).floor() as i32);
    let (look, color, scale) = style(s.surface, s.tint);
    let facade = s.surface.is_facade();
    // Offset facades by whole windows so lit patterns differ per building.
    let mut r = Rng::new(index as u64);
    let shift = Vec2::new(r.below(8) as f32, r.below(8) as f32) / 8.0;
    let r3 = Mat3::from_quat(s.rot);
    match s.shape {
        Shape::Box => {
            for axis in 0..3 {
                for sign in [-1.0f32, 1.0] {
                    let mut n = Vec3::ZERO;
                    n[axis] = sign;
                    let wn = r3 * n;
                    // Undersides at ground level are never seen.
                    if s.role == Role::Ground && axis != 1 || (sign < 0.0 && axis == 1 && s.center.y - s.half.y < 0.5) {
                        continue;
                    }
                    let (ua, va) = match axis {
                        0 => (Vec3::Z * -sign, Vec3::Y),
                        1 => (Vec3::X, Vec3::Z * -sign),
                        _ => (Vec3::X * sign, Vec3::Y),
                    };
                    let (hu, hv) = ((ua.abs() * s.half).element_sum(), (va.abs() * s.half).element_sum());
                    let c = n * s.half;
                    let p = [c - ua * hu - va * hv, c + ua * hu - va * hv, c + ua * hu + va * hv, c - ua * hu + va * hv];
                    let top = facade && axis == 1;
                    let (look, color, scale) =
                        if top { (if s.tint > 0.45 { Look::RoofLight } else { Look::RoofDark }, Vec3::ONE, 6.0) } else { (look, color, scale) };
                    let uv = if facade && !top {
                        // Fit whole windows across the wall; floors count from the top so
                        // roof lines are always clean.
                        let cells = (hu * 2.0 / (FACADE_M.x / 8.0)).round().max(1.0) / 8.0;
                        let h = hv * 2.0 / FACADE_M.y;
                        let o = shift + Vec2::new(axis as f32 * 0.25 + (sign + 1.0) * 0.125, 0.0);
                        [Vec2::new(0.0, h), Vec2::new(cells, h), Vec2::new(cells, 0.0), Vec2::ZERO].map(|q| q + o)
                    } else {
                        // World-aligned so neighbouring pieces line up.
                        let w = |q: Vec3| {
                            let q = if s.rot == Quat::IDENTITY { q + s.center } else { q };
                            Vec2::new(q.dot(ua.abs()), -q.dot(va.abs())) / scale
                        };
                        [w(p[0]), w(p[1]), w(p[2]), w(p[3])]
                    };
                    let b = batches.entry((cx, cz, lay, look)).or_default();
                    b.quad(p.map(|q| s.center + r3 * q), wn, uv, color);
                }
            }
        }
        Shape::Cylinder => {
            let (rad, h) = (s.half.x, s.half.y);
            let sides = if rad < 0.15 { 6 } else if rad < 0.7 { 12 } else { 24 };
            let b = batches.entry((cx, cz, lay, look)).or_default();
            let at = |k: usize| {
                let a = k as f32 / sides as f32 * TAU;
                Vec3::new(a.cos(), 0.0, a.sin())
            };
            for k in 0..sides {
                let (d0, d1) = (at(k), at(k + 1));
                let base = b.pos.len() as u32;
                for (d, y) in [(d1, -h), (d0, -h), (d0, h), (d1, h)] {
                    let u = if d == d0 { k } else { k + 1 } as f32 / sides as f32 * (TAU * rad / scale).max(1.0).round();
                    b.pos.push((s.center + r3 * (d * rad + Vec3::Y * y)).to_array());
                    b.nor.push((r3 * d).to_array());
                    b.uv.push([u, y / scale]);
                    b.col.push([color.x, color.y, color.z, 1.0]);
                }
                b.idx.extend([base, base + 1, base + 2, base, base + 2, base + 3]);
                for sign in [-1.0f32, 1.0] {
                    let c = Vec3::Y * h * sign;
                    let base = b.pos.len() as u32;
                    let (e, f) = if sign > 0.0 { (d1, d0) } else { (d0, d1) };
                    for q in [c, c + e * rad, c + f * rad] {
                        b.pos.push((s.center + r3 * q).to_array());
                        b.nor.push((r3 * Vec3::Y * sign).to_array());
                        b.uv.push([q.x / scale, q.z / scale]);
                        b.col.push([color.x, color.y, color.z, 1.0]);
                    }
                    b.idx.extend([base, base + 1, base + 2]);
                }
            }
        }
    }
}

/// Nothing in the city ever moves, so the solver only has to run long enough to
/// build the collider trees. After that the trees keep answering queries while
/// the simulation rests, which saves a pass over 20,000 bodies every tick.
pub fn rest_physics(city: Res<CityRes>, mut time: ResMut<Time<Physics>>, mut ticks: Local<u32>) {
    if city.is_changed() {
        *ticks = 0;
        time.unpause();
    }
    *ticks += 1;
    if *ticks == 24 {
        time.pause();
    }
}

/// Chunk of small props, with its centre: hidden when far away.
#[derive(Component)]
pub struct Detail(Vec2);

/// Distance LOD. Whole chunks switch at a range where their props are a few
/// pixels tall and already softened by haze.
pub fn lod(cam: Query<&Transform, With<crate::player::MainCamera>>, mut q: Query<(&Detail, &mut Visibility)>) {
    let Ok(cam) = cam.single() else { return };
    let eye = Vec2::new(cam.translation.x, cam.translation.z);
    for (d, mut v) in &mut q {
        let near = eye.distance(d.0) < 370.0;
        v.set_if_neq(if near { Visibility::Inherited } else { Visibility::Hidden });
    }
}

/// Soft dark skirt where something meets the roof it stands on. Baked rather
/// than screen-space: Bevy's contact shadows speckle walls lit at a shallow angle.
fn contact(batches: &mut BTreeMap<Key, Batch>, s: &Solid) {
    let low = s.center.y - s.half.y;
    let (base, reach, dark) = match s.role {
        // Towers are sunk half a metre into the roof below.
        Role::Building if low > 2.0 => (low + 0.5, 1.5, 0.50),
        Role::Prop if s.rot == Quat::IDENTITY && s.half.y > 0.12 && s.half.max_element() < 4.5 => (low, 0.25 + s.half.y.min(1.2) * 0.4, 0.55),
        _ => return,
    };
    let size = chunk(Layer::Detail, Look::Contact);
    let key = ((s.center.x / size).floor() as i32, (s.center.z / size).floor() as i32, Layer::Detail, Look::Contact);
    let b = batches.entry(key).or_default();
    let c = Vec3::new(s.center.x, base + 0.014, s.center.z);
    let round = s.shape == Shape::Cylinder;
    let n = if round { 16 } else { 4 };
    // Corner k of the footprint, grown by `r`.
    let at = |k: usize, r: f32| {
        if round {
            let a = k as f32 / n as f32 * TAU;
            c + Vec3::new(a.cos(), 0.0, a.sin()) * (s.half.x + r)
        } else {
            let (x, z) = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)][k % 4];
            c + Vec3::new(x * (s.half.x + r), 0.0, z * (s.half.z + r))
        }
    };
    for k in 0..n {
        // Two bands approximate a smooth falloff.
        for (r0, r1, a0, a1) in [(0.0, reach * 0.35, dark, dark * 0.36), (reach * 0.35, reach, dark * 0.36, 0.0)] {
            let i = b.pos.len() as u32;
            for (p, a) in [(at(k, r0), a0), (at(k + 1, r0), a0), (at(k + 1, r1), a1), (at(k, r1), a1)] {
                b.pos.push(p.to_array());
                b.nor.push([0.0, 1.0, 0.0]);
                b.uv.push([0.0, 0.0]);
                b.col.push([0.01, 0.015, 0.03, a]);
            }
            b.idx.extend([i, i + 1, i + 2, i, i + 2, i + 3]);
        }
    }
}

/// Lane markings and crossings: cheap life for the street far below.
fn street_paint(batches: &mut BTreeMap<Key, Batch>) {
    use shared::city::{BLOCKS, PITCH, block_center};
    let mut strip = |c: Vec2, h: Vec2| {
        let s = Solid::block(Vec3::new(c.x, 0.012, c.y), Vec3::new(h.x, 0.006, h.y), Surface::White, Role::Decor);
        emit(batches, &s, 0);
    };
    for i in 0..BLOCKS {
        for j in 0..BLOCKS {
            let c = block_center(i, j);
            for k in -4..=4 {
                let d = k as f32 * 9.5;
                strip(c + Vec2::new(PITCH * 0.5, d), Vec2::new(0.09, 2.2));
                strip(c + Vec2::new(d, PITCH * 0.5), Vec2::new(2.2, 0.09));
            }
            for k in -2..=2 {
                let d = k as f32 * 1.1;
                strip(c + Vec2::new(PITCH * 0.5 + d, 45.2), Vec2::new(0.28, 1.4));
                strip(c + Vec2::new(45.2, PITCH * 0.5 + d), Vec2::new(1.4, 0.28));
            }
        }
    }
}

pub fn spawn_city(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &CityMaterials, city: &City) {
    let mut batches = BTreeMap::new();
    for (i, s) in city.solids.iter().enumerate() {
        emit(&mut batches, s, i);
        contact(&mut batches, s);
    }
    for z in &city.features.zips {
        // Two-tone cable: bright enough to read from far away.
        let d = z.b - z.a;
        let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize());
        let c = Solid::cylinder((z.a + z.b) * 0.5, 0.045, d.length() * 0.5, Surface::RunnerYellow, Role::Route).rotated(rot);
        emit(&mut batches, &c, 0);
    }
    street_paint(&mut batches);
    for ((cx, cz, layer, look), b) in batches {
        let mut e = commands.spawn((CityPart, Mesh3d(meshes.add(b.mesh())), MeshMaterial3d(mats.0[&look].clone()), Transform::IDENTITY));
        match layer {
            Layer::Main => {}
            Layer::Detail => {
                e.insert(Detail(Vec2::new(cx as f32 + 0.5, cz as f32 + 0.5) * chunk(layer, look)));
            }
            Layer::Far => {
                e.insert(NotShadowCaster);
            }
        }
        if neon_color(look).is_some() || look == Look::Contact {
            e.insert(NotShadowCaster);
        }
    }
    commands.spawn_batch(
        city.solids
            .iter()
            .filter(|s| s.collides())
            .map(|s| {
                let shape = match s.shape {
                    Shape::Box => Collider::cuboid(s.half.x * 2.0, s.half.y * 2.0, s.half.z * 2.0),
                    Shape::Cylinder => Collider::cylinder(s.half.x, s.half.y * 2.0),
                };
                (CityPart, RigidBody::Static, shape, Transform::from_translation(s.center).with_rotation(s.rot))
            })
            .collect::<Vec<_>>(),
    );
}
