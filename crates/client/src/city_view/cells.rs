//! The city in squares of a hundred metres. Each has plain meshes that are always there,
//! and near the eye gives way to a finer set, made in the background when somebody comes
//! close: edges that catch the light, relief on the walls, everything small. Shadows and
//! rays have shapes of their own, so that nothing is drawn finer than anyone can see.

use super::*;
use bevy::camera::visibility::RenderLayers;
use bevy::tasks::{AsyncComputeTaskPool, Task, futures_lite::future};
use std::sync::Arc;

/// Edge of a square, metres.
pub const CELL: f32 = 100.0;
/// The layer of shapes that only throw shadows: the sun sees it and no camera does.
pub const SHADES: usize = 5;

/// How finely something is made.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Grade {
    /// For somebody who stands next to it.
    Fine,
    /// From a street away: no edges, nothing tiny, fewer sides to a pipe.
    Plain,
    /// For rays: as plain, and a little inside of what is drawn, so that a ray from a
    /// bevelled edge does not begin within.
    Ray,
}

impl Grade {
    /// What nobody could make out from where this grade is used.
    pub fn skips(self, s: &Solid) -> bool {
        if self != Self::Fine && style(s.surface, s.tint).0.open() {
            return true;
        }
        self != Self::Fine && s.role != Role::Building && {
            let h = s.half;
            let (most, least) = (h.max_element(), h.min_element());
            let middle = h.element_sum() - most - least;
            // Keep rooftop HVAC, billboards, railings, and street furniture crisp in RT reflections.
            let (tiny, thin) = if self == Self::Ray { (0.21, 0.062) } else { (0.10, 0.045) };
            let glows = neon_color(style(s.surface, s.tint).0).is_some();
            !s.collides() && !glows && (most < tiny || (middle < thin && most < 2.5)) || most < 0.10
        }
    }

    pub fn sides(self, radius: f32) -> usize {
        match self {
            Self::Fine => if radius < 0.15 { 6 } else if radius < 0.7 { 12 } else { 24 },
            _ => if radius < 0.05 { 3 } else if radius < 0.15 { 4 } else if radius < 0.7 { 8 } else { 14 },
        }
    }
}

/// A thing and its number, which decides what is random about it.
pub type Listed = (Solid, usize);
/// Numbers of the stones of a kerb, and of the bar that stands for them.
const STONE: usize = usize::MAX;
const BAR: usize = usize::MAX - 1;
type Made = (Vec<(Look, Mesh)>, Option<Mesh>);

/// What there is in a square, or in a house.
#[derive(Clone)]
enum Stuff {
    Street(Arc<Vec<Listed>>),
    House(Arc<House>),
}

enum Near {
    No,
    Coming(Task<Made>),
    /// What was put there, and for how many pictures it has been.
    There(Vec<Entity>, u8),
}

/// What stands in each square, and which of them are drawn finely.
#[derive(Resource, Default)]
pub struct Cells {
    all: Vec<Square>,
    /// Whether things that only stand about have been cleared away.
    pub cleared: bool,
}

/// Drawn for a square, near or far.
#[derive(Component)]
pub struct Drawn;

struct Square {
    stuff: Stuff,
    /// Corners and the height most of it stays below.
    min: Vec3,
    max: Vec3,
    near: Near,
}

impl Square {
    fn distance(&self, eye: Vec3) -> f32 {
        eye.distance(eye.clamp(self.min, self.max))
    }
}

/// One of the plain meshes of a square.
#[derive(Component)]
pub struct Plain {
    square: usize,
    detail: bool,
}

/// How near a square has to be for the finer set, by preset.
fn close(q: &crate::graphics::Quality) -> f32 {
    use crate::settings::Preset::*;
    match q.preset {
        Low => 35.0,
        Medium => 55.0,
        High => 80.0,
        Ultra => 100.0,
    }
}

/// The same for a house, and with it everything in its rooms. From further off nobody could
/// make out more than that there is a light on.
fn close_house(q: &crate::graphics::Quality) -> f32 {
    use crate::settings::Preset::*;
    match q.preset {
        Low => 24.0,
        Medium => 32.0,
        High => 42.0,
        Ultra => 52.0,
    }
}

fn at(s: &Solid) -> (i32, i32) {
    ((s.center.x / CELL).floor() as i32, (s.center.z / CELL).floor() as i32)
}

/// Everything in a square at one grade, by look.
fn build(solids: &[Listed], grade: Grade) -> BTreeMap<Key, Batch> {
    let mut b = BTreeMap::new();
    for (s, i) in solids.iter().filter(|s| s.1 != if grade == Grade::Fine { BAR } else { STONE }) {
        emit(&mut b, s, *i, grade);
        relief(&mut b, s);
        contact(&mut b, s, grade);
    }
    b
}

/// The same as one mesh that is only good for throwing shadows. `fine` for where one can
/// see what throws them.
fn shade(solids: &[Listed], fine: bool) -> Option<Mesh> {
    let (mut pos, mut idx): (Vec<[f32; 3]>, Vec<u32>) = default();
    for (s, _) in solids.iter().filter(|s| s.1 < BAR) {
        let look = style(s.surface, s.tint).0;
        let size = s.half.max_element();
        if s.role == Role::Hidden || s.role == Role::Ground || neon_color(look).is_some() || (look.open() && look != Look::Net) || matches!(look, Look::Water) || size < if fine { 0.10 } else { 0.45 } || s.half.min_element() < 0.012 {
            continue;
        }
        // Rails and pipes: from a street away their shadow is thinner than a pixel, and half
        // of all there is to draw.
        if !fine && s.half.element_sum() - size - s.half.min_element() < 0.10 {
            continue;
        }
        let turn = Mat3::from_quat(s.rot);
        let half = s.half - bevel(s) * 0.6;
        let first = pos.len() as u32;
        match s.shape {
            Shape::Box => {
                for c in 0..8 {
                    let g = Vec3::new(if c & 1 == 0 { -1.0 } else { 1.0 }, if c & 2 == 0 { -1.0 } else { 1.0 }, if c & 4 == 0 { -1.0 } else { 1.0 });
                    pos.push((s.center + turn * (g * half)).to_array());
                }
                // Four sides, the top, and below whatever does not stand on something.
                const FACES: [[u32; 4]; 6] = [[1, 3, 7, 5], [0, 4, 6, 2], [4, 5, 7, 6], [0, 2, 3, 1], [2, 6, 7, 3], [0, 1, 5, 4]];
                for q in FACES.iter().take(if s.role == Role::Building && s.rot == Quat::IDENTITY { 5 } else { 6 }) {
                    idx.extend([q[0], q[1], q[2], q[0], q[2], q[3]].map(|i| first + i));
                }
            }
            Shape::Cylinder => {
                let n = if s.half.x < 0.15 { 4 } else if fine && s.half.x > 0.6 { 20 } else { 8 };
                for k in 0..n {
                    let (z, x) = (k as f32 / n as f32 * TAU).sin_cos();
                    for y in [-1.0, 1.0] {
                        pos.push((s.center + turn * Vec3::new(x * s.half.x, y * s.half.y, z * s.half.x)).to_array());
                    }
                }
                let n = n as u32;
                for k in 0..n {
                    let (a, b) = (first + k * 2, first + (k + 1) % n * 2);
                    idx.extend([a, a + 1, b + 1, a, b + 1, b]);
                }
                for k in 1..n - 1 {
                    idx.extend([first + 1, first + k * 2 + 3, first + k * 2 + 1]);
                    idx.extend([first, first + k * 2, first + k * 2 + 2]);
                }
            }
        }
    }
    (!idx.is_empty()).then(|| {
        Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD).with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, pos).with_inserted_indices(Indices::U32(idx))
    })
}

/// Put the material on that belongs to a look.
pub fn dress(e: &mut EntityCommands, mats: &CityMaterials, look: Look) {
    if look.special() {
        e.try_insert(MeshMaterial3d(mats.facades[&look].clone()));
    } else if let Some(m) = mats.outdoor.get(&look) {
        e.try_insert(MeshMaterial3d(m.clone()));
    } else {
        e.try_insert(MeshMaterial3d(mats.plain[&look].clone()));
    }
}

fn thrower(commands: &mut Commands, mats: &CityMaterials, mesh: Handle<Mesh>) -> Entity {
    commands.spawn((CityPart, Drawn, crate::rays::NotForRays, Mesh3d(mesh), MeshMaterial3d(mats.plain[&Look::Paint].clone()), Transform::IDENTITY, RenderLayers::layer(SHADES))).id()
}

/// Work through a list on all cores.
fn spread<T: Sync, R: Send>(items: &[T], f: impl Fn(&T) -> R + Sync) -> Vec<R> {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let n = std::thread::available_parallelism().map_or(4, |n| n.get());
    let mut out: Vec<(usize, R)> = std::thread::scope(|s| {
        let hands: Vec<_> = (0..n)
            .map(|_| {
                s.spawn(|| {
                    let mut got = vec![];
                    while let Some((i, item)) = { let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed); items.get(i).map(|t| (i, t)) } {
                        got.push((i, f(item)));
                    }
                    got
                })
            })
            .collect();
        hands.into_iter().flat_map(|h| h.join().expect("mesh thread")).collect()
    });
    out.sort_by_key(|o| o.0);
    out.into_iter().map(|o| o.1).collect()
}

/// Sort a city into squares and houses.
fn squares(city: &City, cleared: bool) -> Vec<Square> {
    let mut by: BTreeMap<(i32, i32), Vec<Listed>> = BTreeMap::new();
    for (i, s) in city.solids.iter().enumerate().filter(|(_, s)| street_side(s, cleared)) {
        by.entry(at(s)).or_default().push((*s, i));
    }
    if city.mode == shared::GameMode::Legacy && !city.is_lava_map {
        let mut street: Vec<Listed> = street::furniture().into_iter().map(|s| (s, 0)).collect();
        for (stones, number) in [(true, STONE), (false, BAR)] {
            let mut kerb = vec![];
            street::kerbs(&mut kerb, stones);
            street.extend(kerb.into_iter().map(|s| (s, number)));
        }
        for (s, i) in street {
            by.entry(at(&s)).or_default().push((s, i));
        }
    }
    by.into_iter()
        .map(|((i, j), solids)| {
            // Towers reach out of their square; whoever is up there is not near the street.
            let mut tops: Vec<f32> = solids.iter().filter(|s| s.0.role == Role::Prop).map(|s| s.0.top()).collect();
            tops.sort_by(f32::total_cmp);
            let top = tops.get(tops.len() * 19 / 20).copied().unwrap_or(5.0) + 2.0;
            let min = Vec3::new(i as f32, 0.0, j as f32) * CELL;
            Square { stuff: Stuff::Street(Arc::new(solids)), min, max: min + Vec3::new(CELL, top, CELL), near: Near::No }
        })
        .chain(houses(city).into_iter().map(|h| {
            let (min, max) = h.hull.aabb();
            Square { stuff: Stuff::House(Arc::new(h)), min, max, near: Near::No }
        }))
        .collect()
}

/// Neither a house to go into, which is a thing of its own, nor cleared away.
fn street_side(s: &Solid, cleared: bool) -> bool {
    s.part == Part::City || s.part == Part::Clutter && !cleared
}

impl Stuff {
    fn plain(&self) -> Made {
        match self {
            Self::Street(s) => (vec![], shade(s, false)),
            Self::House(h) => (h.plain().into_iter().map(|((.., look), b)| (look, b.mesh())).collect(), shade(&h.whole(), false)),
        }
    }

    fn fine(&self) -> Made {
        match self {
            Self::Street(solids) => {
                // Near by, all of one look is one piece, large and small.
                let mut one: BTreeMap<Look, Batch> = BTreeMap::new();
                for ((_, _, layer, look), b) in build(solids, Grade::Fine) {
                    if layer != Layer::Far {
                        one.entry(look).or_default().append(b);
                    }
                }
                (one.into_iter().map(|(l, b)| (l, b.mesh())).collect(), shade(solids, true))
            }
            Self::House(h) => {
                let (plain, lit) = h.fine();
                let mut all: Vec<(Look, Mesh)> = plain.into_iter().map(|(l, b)| (l, b.mesh())).collect();
                all.extend(lit.into_iter().map(|(l, (b, light))| (l, b.mesh().with_inserted_attribute(Mesh::ATTRIBUTE_UV_1, light))));
                (all, shade(&h.shades(), true))
            }
        }
    }
}

pub fn spawn(commands: &mut Commands, meshes: &mut Assets<Mesh>, mats: &CityMaterials, city: &City, cleared: bool) {
    let squares = squares(city, cleared);
    let made = spread(&squares, |q| {
        let (looks, shade) = q.stuff.plain();
        let looks: Vec<(Layer, Look, Mesh)> = match &q.stuff {
            Stuff::Street(s) => build(s, Grade::Plain).into_iter().map(|((_, _, layer, look), b)| (layer, look, b.mesh())).collect(),
            Stuff::House(_) => looks.into_iter().map(|(look, m)| (Layer::Main, look, m)).collect(),
        };
        (looks, shade)
    });
    for (square, (looks, shade)) in made.into_iter().enumerate() {
        for (layer, look, mesh) in looks {
            let mut e = commands.spawn((CityPart, Drawn, crate::rays::NotForRays, Mesh3d(meshes.add(mesh)), Transform::IDENTITY, NotShadowCaster));
            dress(&mut e, mats, look);
            if layer != Layer::Far {
                e.try_insert(Plain { square, detail: layer == Layer::Detail });
            }
        }
        if let Some(mesh) = shade {
            let e = thrower(commands, mats, meshes.add(mesh));
            commands.entity(e).try_insert(Plain { square, detail: false });
        }
    }
    commands.insert_resource(Cells { all: squares, cleared });
}

/// Clear away what only stands about, or put it back, as the settings say.
pub fn tidy(
    mut commands: Commands,
    cells: Option<Res<Cells>>,
    settings: Res<crate::settings::Settings>,
    drawn: Query<Entity, With<Drawn>>,
    mut meshes: ResMut<Assets<Mesh>>,
    (mats, city): (Res<CityMaterials>, Res<CityRes>),
) {
    let cleared = settings.gameplay.disable_props;
    if cells.is_none_or(|c| c.cleared == cleared) {
        return;
    }
    let began = std::time::Instant::now();
    drawn.iter().for_each(|e| commands.entity(e).try_despawn());
    spawn(&mut commands, &mut meshes, &mats, &city.city, cleared);
    info!("props {} in {:.0} ms", if cleared { "cleared" } else { "put back" }, began.elapsed().as_secs_f32() * 1000.0);
}

/// Which squares are drawn how: fine near the eye, plain further off, and beyond where one
/// could tell only what is large.
pub fn refine(
    mut commands: Commands,
    mut cells: ResMut<Cells>,
    mut meshes: ResMut<Assets<Mesh>>,
    mats: Res<CityMaterials>,
    quality: Res<crate::graphics::Quality>,
    cam: Query<&Transform, With<crate::player::MainCamera>>,
    mut plain: Query<(&Plain, &mut Visibility)>,
    (mut calm, mut last): (Local<u32>, Local<Vec3>),
) {
    let Ok(cam) = cam.single() else { return };
    let eye = cam.translation;
    let (street, house, first) = (close(&quality), close_house(&quality), *calm < 40);
    let reach: Vec<f32> = cells.all.iter().map(|c| if matches!(c.stuff, Stuff::House(_)) { house } else { street }).collect();
    *calm = if last.distance(eye) > 60.0 { 0 } else { *calm + 1 };
    *last = eye;
    // New ones go to the card a few at a time, or one would feel it.
    let mut room = if first { 6 } else { 1 };
    let far: Vec<f32> = cells.all.iter().map(|c| c.distance(eye)).collect();
    let mut order: Vec<usize> = (0..far.len()).filter(|i| far[*i] < reach[*i] + 45.0 || !matches!(cells.all[*i].near, Near::No)).collect();
    order.sort_by(|a, b| far[*a].total_cmp(&far[*b]));
    for i in order {
        let (c, near) = (&mut cells.all[i], reach[i]);
        match &mut c.near {
            // A house takes longer to make, and is to be ready before anybody is at the door.
            Near::No if far[i] < near + if matches!(c.stuff, Stuff::House(_)) { 42.0 } else { 30.0 } => {
                let stuff = c.stuff.clone();
                c.near = Near::Coming(AsyncComputeTaskPool::get().spawn(async move { stuff.fine() }));
            }
            Near::Coming(task) if room > 0 => {
                if let Some((looks, shade)) = future::block_on(future::poll_once(task)) {
                    room -= 1;
                    let mut put: Vec<Entity> = looks
                        .into_iter()
                        .map(|(look, mesh)| {
                            let mut e = commands.spawn((CityPart, Drawn, crate::rays::NotForRays, Mesh3d(meshes.add(mesh)), Transform::IDENTITY, NotShadowCaster));
                            dress(&mut e, &mats, look);
                            e.id()
                        })
                        .collect();
                    put.extend(shade.map(|m| thrower(&mut commands, &mats, meshes.add(m))));
                    c.near = Near::There(put, 0);
                }
            }
            Near::There(put, age) => {
                *age = age.saturating_add(1);
                if far[i] > near + 55.0 {
                    for e in put.drain(..) {
                        commands.entity(e).try_despawn();
                    }
                    c.near = Near::No;
                }
            }
            _ => {}
        }
    }
    for (p, mut v) in &mut plain {
        let Some(sq) = cells.all.get(p.square) else { continue };
        let Some(&dist) = far.get(p.square) else { continue };
        // Both for a moment, until the finer one has arrived on the card.
        let hidden = matches!(sq.near, Near::There(_, age) if age > 3) || (p.detail && dist > quality.detail);
        v.set_if_neq(if hidden { Visibility::Hidden } else { Visibility::Inherited });
    }
}

/// The whole city once more for rays: few and big pieces, as few as possible of them in
/// one place, and nothing that is only painted light. Colours sit in the tangents, which
/// rays have no use for.
pub fn ray_batches(city: &City, cleared: bool) -> Vec<(Look, Mesh)> {
    const CHUNK: f32 = 450.0;
    let mut by: BTreeMap<(i32, i32), Vec<Listed>> = BTreeMap::new();
    let mut street = Vec::new();
    if city.mode == shared::GameMode::Legacy && !city.is_lava_map {
        street = street::furniture();
        street::kerbs(&mut street, false);
    }
    for s in city.solids.iter().copied().enumerate().filter(|(_, s)| street_side(s, cleared)).map(|(i, s)| (s, i)).chain(street.into_iter().map(|s| (s, 0))) {
        by.entry(((s.0.center.x / CHUNK).floor() as i32, (s.0.center.z / CHUNK).floor() as i32)).or_default().push(s);
    }
    let mut parts: Vec<(Vec<Listed>, Vec<House>)> = by.into_values().map(|s| (s, vec![])).collect();
    // Houses by the street they are on: a few to a piece.
    let mut near: BTreeMap<(i32, i32), Vec<House>> = BTreeMap::new();
    for h in houses(city) {
        near.entry(((h.hull.center.x / CHUNK).floor() as i32, (h.hull.center.z / CHUNK).floor() as i32)).or_default().push(h);
    }
    parts.extend(near.into_values().map(|h| (vec![], h)));
    spread(&parts, |(solids, houses)| {
        let mut one = BTreeMap::new();
        for (s, i) in solids {
            emit(&mut one, s, *i, Grade::Ray);
        }
        for h in houses {
            h.rays(&mut one);
        }
        let mut all: BTreeMap<Look, Batch> = BTreeMap::new();
        for ((_, _, _, look), b) in one {
            all.entry(look).or_default().append(b);
        }
        all.into_iter()
            .map(|(look, b)| {
                let mesh = Mesh::new(PrimitiveTopology::TriangleList, RenderAssetUsages::RENDER_WORLD)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_POSITION, b.pos)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_NORMAL, b.nor)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_UV_0, b.uv)
                    .with_inserted_attribute(Mesh::ATTRIBUTE_TANGENT, b.col)
                    .with_inserted_indices(Indices::U32(b.idx));
                (look, mesh)
            })
            .collect::<Vec<_>>()
    })
    .into_iter()
    .flatten()
    .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rays_meet_the_same_city() {
        let city = City::generate(shared::DEFAULT_SEED);
        let met = ray_batches(&city, false);
        let count: usize = met.iter().map(|(_, m)| m.indices().unwrap().len() / 3).sum();
        // One layout only, or rays would silently miss it.
        for (_, m) in &met {
            let ids: Vec<_> = m.attributes().map(|a| a.0.id).collect();
            assert_eq!(ids, [Mesh::ATTRIBUTE_POSITION.id, Mesh::ATTRIBUTE_NORMAL.id, Mesh::ATTRIBUTE_UV_0.id, Mesh::ATTRIBUTE_TANGENT.id]);
        }
        let mut rooms = BTreeMap::new();
        houses(&city).iter().for_each(|h| h.rays(&mut rooms));
        let mut most: Vec<(usize, Look)> = rooms.iter().map(|(k, b)| (b.idx.len() / 3, k.3)).collect();
        most.sort();
        println!("{} pieces, {count} triangles for rays, {} of them in rooms: {:?}", met.len(), most.iter().map(|m| m.0).sum::<usize>(), most.iter().rev().take(9).collect::<Vec<_>>());
        assert!(met.len() < 1000 && (1_500_000..4_900_000).contains(&count), "{} {count}", met.len());
    }

    /// Everything one can walk on or run into is there in every grade, and throws a shadow.
    #[test]
    fn no_grade_leaves_out_anything_solid() {
        let city = City::generate(shared::DEFAULT_SEED);
        let all: Vec<Arc<Vec<Listed>>> = squares(&city, false).into_iter().filter_map(|q| if let Stuff::Street(s) = q.stuff { Some(s) } else { None }).collect();
        let (mut plain, mut fine, mut shades) = (0, 0, 0);
        for q in &all {
            for (s, _) in q.iter() {
                assert!(!(s.collides() && s.role != Role::Hidden && Grade::Plain.skips(s)), "{s:?} vanishes at a distance");
            }
            let count = |g| build(q, g).values().map(|b| b.idx.len() / 3).sum::<usize>();
            plain += count(Grade::Plain);
            fine += count(Grade::Fine);
            shades += shade(q, false).map_or(0, |m| m.indices().unwrap().len() / 3);
        }
        println!("{} squares: {plain} triangles plain, {fine} fine, {shades} for shadows", all.len());
        assert!(plain * 2 < fine && shades < plain && plain > 1_000_000);
    }
}
