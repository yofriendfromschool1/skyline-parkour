//! Geometry primitives and the collision interface the controller runs on.

use glam::{Quat, Vec2, Vec3};
use parry3d::{
    bounding_volume::Aabb,
    math::Pose,
    partitioning::{Bvh, BvhBuildStrategy},
    query::{self, Ray, ShapeCastOptions},
    shape::{Capsule as ParryCapsule, Cuboid, Cylinder, SharedShape},
};
use std::collections::HashMap;

/// Gap kept between the player capsule and any surface.
pub const SKIN: f32 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Shape {
    Box,
    /// Cylinder along local Y: `half.x` is the radius, `half.y` the half height.
    Cylinder,
}

/// Surface look. The client maps each one to a procedural material.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(u8)]
pub enum Surface {
    FacadeConcrete,
    FacadeGlass,
    FacadeBrick,
    FacadePanel,
    Concrete,
    RoofLight,
    RoofDark,
    Metal,
    Duct,
    White,
    Asphalt,
    Sidewalk,
    Grass,
    RunnerRed,
    RunnerOrange,
    RunnerCyan,
    RunnerYellow,
    MatRed,
    Skylight,
    /// Billboard art; the solid's tint picks which.
    Sign,
    NeonPink,
    NeonCyan,
    NeonAmber,
    NeonGreen,
    Beacon,
    /// Awnings, bark, bins: quiet colours, and the solid's tint picks which.
    Cloth,
    /// Solar cells.
    Solar,
    /// Floors and columns of a house nobody has put walls on yet.
    FacadeFrame,
    /// The sides of stacked containers.
    Crates,
    Water,
    /// Orange netting and steel mesh: one can see through both.
    Net,
    Grate,
    /// Clear glass with nothing behind it.
    Pane,
    /// Names of districts; the tint picks which.
    Plate,
    /// The front of a shop, frame and glass; the tint picks what is sold.
    Shop,
}

impl Surface {
    pub const ALL: [Surface; 35] = [
        Surface::FacadeConcrete,
        Surface::FacadeGlass,
        Surface::FacadeBrick,
        Surface::FacadePanel,
        Surface::Concrete,
        Surface::RoofLight,
        Surface::RoofDark,
        Surface::Metal,
        Surface::Duct,
        Surface::White,
        Surface::Asphalt,
        Surface::Sidewalk,
        Surface::Grass,
        Surface::RunnerRed,
        Surface::RunnerOrange,
        Surface::RunnerCyan,
        Surface::RunnerYellow,
        Surface::MatRed,
        Surface::Skylight,
        Surface::Sign,
        Surface::NeonPink,
        Surface::NeonCyan,
        Surface::NeonAmber,
        Surface::NeonGreen,
        Surface::Beacon,
        Surface::Cloth,
        Surface::Solar,
        Surface::FacadeFrame,
        Surface::Crates,
        Surface::Water,
        Surface::Net,
        Surface::Grate,
        Surface::Pane,
        Surface::Plate,
        Surface::Shop,
    ];

    pub fn is_facade(self) -> bool {
        matches!(
            self,
            Surface::FacadeConcrete
                | Surface::FacadeGlass
                | Surface::FacadeBrick
                | Surface::FacadePanel
                | Surface::FacadeFrame
        )
    }
}

/// How many colours [`Surface::Cloth`] comes in, and two that are not for awnings.
pub const CLOTHS: usize = 8;
pub const BARK: usize = 6;
pub const BIN: usize = 7;

/// What a solid is for. Drives LOD, tests and the debug overlay.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Role {
    Ground,
    /// Load-bearing building volume.
    Building,
    /// Part of a route: bridges, ramps, scaffolds, climb walls, crane booms.
    Route,
    /// Roof furniture.
    Prop,
    /// Decoration without a collider.
    Decor,
    /// The plain solid block inside something that is drawn from many pieces.
    Hidden,
}

#[derive(Clone, Copy, Debug)]
pub struct Solid {
    pub center: Vec3,
    pub half: Vec3,
    pub rot: Quat,
    pub shape: Shape,
    pub surface: Surface,
    pub role: Role,
    /// Per-object brightness/hue variation, 0..1.
    pub tint: f32,
}

impl Solid {
    pub fn block(center: Vec3, half: Vec3, surface: Surface, role: Role) -> Self {
        Self { center, half, rot: Quat::IDENTITY, shape: Shape::Box, surface, role, tint: 0.5 }
    }

    pub fn from_min_max(min: Vec3, max: Vec3, surface: Surface, role: Role) -> Self {
        Self::block((min + max) * 0.5, (max - min) * 0.5, surface, role)
    }

    pub fn cylinder(center: Vec3, radius: f32, half_height: f32, surface: Surface, role: Role) -> Self {
        Self {
            shape: Shape::Cylinder,
            ..Self::block(center, Vec3::new(radius, half_height, radius), surface, role)
        }
    }

    pub fn rotated(mut self, rot: Quat) -> Self {
        self.rot = rot;
        self
    }

    pub fn tinted(mut self, tint: f32) -> Self {
        self.tint = tint;
        self
    }

    pub fn collides(&self) -> bool {
        self.role != Role::Decor
    }

    pub fn aabb(&self) -> (Vec3, Vec3) {
        let m = glam::Mat3::from_quat(self.rot);
        let e = m.x_axis.abs() * self.half.x + m.y_axis.abs() * self.half.y + m.z_axis.abs() * self.half.z;
        (self.center - e, self.center + e)
    }

    pub fn top(&self) -> f32 {
        self.aabb().1.y
    }

    pub fn is_valid(&self) -> bool {
        self.center.is_finite()
            && self.half.is_finite()
            && self.half.min_element() > 0.004
            && self.rot.is_normalized()
    }
}

/// Launch pad. `launch` is the velocity it guarantees along its own direction.
#[derive(Clone, Copy, Debug)]
pub struct Pad {
    /// Centre of the top surface.
    pub pos: Vec3,
    pub radius: f32,
    pub launch: Vec3,
}

/// Safety mat: any fall that ends inside is harmless.
#[derive(Clone, Copy, Debug)]
pub struct LandingMat {
    /// Centre of the top surface.
    pub pos: Vec3,
    pub half: Vec2,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zipline {
    pub a: Vec3,
    pub b: Vec3,
}

impl Zipline {
    pub fn length(&self) -> f32 {
        self.a.distance(self.b)
    }
    pub fn dir(&self) -> Vec3 {
        (self.b - self.a).normalize_or(Vec3::X)
    }
}

/// A rooftop door that gives way to anyone in a hurry. It never stands in the way:
/// walking opens it, running smashes it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    /// Middle of the threshold, on the floor.
    pub pos: Vec3,
    /// The way through it, level.
    pub normal: Vec3,
    pub half_width: f32,
    pub height: f32,
}

const CELL: f32 = 25.0;
fn cell(v: f32) -> i32 {
    (v / CELL).floor() as i32
}

/// Interactive objects, with a grid so lookups stay cheap at 120 Hz.
#[derive(Clone, Debug, Default)]
pub struct Features {
    pub pads: Vec<Pad>,
    pub mats: Vec<LandingMat>,
    pub zips: Vec<Zipline>,
    /// Glowing spots in the air to swing from.
    pub anchors: Vec<Vec3>,
    pub doors: Vec<Door>,
    pad_grid: HashMap<(i32, i32), Vec<u32>>,
    mat_grid: HashMap<(i32, i32), Vec<u32>>,
    zip_grid: HashMap<(i32, i32), Vec<u32>>,
}

impl Features {
    pub fn new(pads: Vec<Pad>, mats: Vec<LandingMat>, zips: Vec<Zipline>) -> Self {
        let mut f = Self { pads, mats, zips, ..Default::default() };
        let put = |grid: &mut HashMap<(i32, i32), Vec<u32>>, lo: Vec2, hi: Vec2, i: usize| {
            for x in cell(lo.x)..=cell(hi.x) {
                for z in cell(lo.y)..=cell(hi.y) {
                    grid.entry((x, z)).or_default().push(i as u32);
                }
            }
        };
        for (i, p) in f.pads.iter().enumerate() {
            let (c, r) = (Vec2::new(p.pos.x, p.pos.z), Vec2::splat(p.radius + 0.5));
            put(&mut f.pad_grid, c - r, c + r, i);
        }
        for (i, m) in f.mats.iter().enumerate() {
            let (c, r) = (Vec2::new(m.pos.x, m.pos.z), m.half + 0.6);
            put(&mut f.mat_grid, c - r, c + r, i);
        }
        for (i, z) in f.zips.iter().enumerate() {
            let (a, b) = (Vec2::new(z.a.x, z.a.z), Vec2::new(z.b.x, z.b.z));
            put(&mut f.zip_grid, a.min(b) - 2.0, a.max(b) + 2.0, i);
        }
        f
    }

    pub fn with_anchors(mut self, anchors: Vec<Vec3>) -> Self {
        self.anchors = anchors;
        self
    }

    pub fn with_doors(mut self, doors: Vec<Door>) -> Self {
        self.doors = doors;
        self
    }

    pub fn pad_at(&self, feet: Vec3) -> Option<&Pad> {
        self.pad_grid.get(&(cell(feet.x), cell(feet.z)))?.iter().map(|&i| &self.pads[i as usize]).find(|p| {
            let d = feet - p.pos;
            d.y.abs() < 0.35 && Vec2::new(d.x, d.z).length() < p.radius + 0.15
        })
    }

    pub fn mat_at(&self, feet: Vec3) -> Option<&LandingMat> {
        self.mat_grid.get(&(cell(feet.x), cell(feet.z)))?.iter().map(|&i| &self.mats[i as usize]).find(|m| {
            let d = feet - m.pos;
            d.y.abs() < 0.5 && d.x.abs() < m.half.x + 0.4 && d.z.abs() < m.half.y + 0.4
        })
    }

    /// Closest cable to a point: `(index, distance along, separation)`.
    pub fn zip_near(&self, p: Vec3, max: f32) -> Option<(usize, f32, f32)> {
        let mut best: Option<(usize, f32, f32)> = None;
        for &i in self.zip_grid.get(&(cell(p.x), cell(p.z)))? {
            let z = &self.zips[i as usize];
            let t = (p - z.a).dot(z.dir()).clamp(0.0, z.length());
            let d = p.distance(z.a + z.dir() * t);
            if d < max && best.is_none_or(|b| d < b.2) {
                best = Some((i as usize, t, d));
            }
        }
        best
    }
}

/// Upright player capsule measured from the feet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Capsule {
    pub radius: f32,
    pub height: f32,
}

impl Capsule {
    pub fn center(&self, feet: Vec3) -> Vec3 {
        feet + Vec3::Y * (self.height * 0.5)
    }
    /// Length of the straight middle section.
    pub fn segment(&self) -> f32 {
        (self.height - 2.0 * self.radius).max(0.01)
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Hit {
    pub dist: f32,
    pub normal: Vec3,
    pub point: Vec3,
}

/// The only thing the movement controller knows about the world. The client
/// backs it with Avian's spatial queries, tests and tools with [`BoxWorld`].
pub trait CollisionWorld {
    fn cast_ray(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<Hit>;
    /// Sweep the capsule. Stops [`SKIN`] short of surfaces, and ignores surfaces
    /// it is already touching when moving away from them.
    fn cast_capsule(&self, cap: Capsule, feet: Vec3, dir: Vec3, max: f32) -> Option<Hit>;
    fn overlaps(&self, cap: Capsule, feet: Vec3) -> bool;
    /// Offset that moves the capsule out of anything it is stuck in.
    fn depenetrate(&self, cap: Capsule, feet: Vec3) -> Vec3;
}

/// Combine `(outward normal, depth)` pairs into one correction.
pub fn resolve_penetrations(contacts: &[(Vec3, f32)]) -> Vec3 {
    let mut fix = Vec3::ZERO;
    for _ in 0..8 {
        let mut err = 0.0;
        for (n, depth) in contacts {
            let e = (depth - fix.dot(*n)).max(0.0);
            err += e;
            fix += *n * e;
        }
        if err < 1e-4 {
            break;
        }
    }
    fix
}

/// Static collision world: parry shapes in a BVH.
pub struct BoxWorld {
    shapes: Vec<(Pose, SharedShape)>,
    bvh: Bvh,
}

impl BoxWorld {
    pub fn new<'a>(solids: impl IntoIterator<Item = &'a Solid>) -> Self {
        let mut shapes = Vec::new();
        let mut boxes = Vec::new();
        for s in solids.into_iter().filter(|s| s.collides()) {
            let shape = match s.shape {
                Shape::Box => SharedShape::new(Cuboid::new(s.half)),
                Shape::Cylinder => SharedShape::new(Cylinder::new(s.half.y, s.half.x)),
            };
            let pose = Pose::from_parts(s.center, s.rot);
            boxes.push(shape.compute_aabb(&pose));
            shapes.push((pose, shape));
        }
        Self { bvh: Bvh::from_leaves(BvhBuildStrategy::Binned, &boxes), shapes }
    }

    /// The first thing along a ray, counted among those given that collide.
    pub fn pick(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<(usize, Hit)> {
        let ray = Ray::new(origin, dir);
        let (i, dist) = self.bvh.cast_ray(&ray, max, |i, best| {
            let (p, s) = &self.shapes[i as usize];
            s.cast_ray(p, &ray, best, true)
        })?;
        let (p, s) = &self.shapes[i as usize];
        let hit = s.cast_ray_and_get_normal(p, &ray, max, true)?;
        Some((i as usize, Hit { dist, normal: hit.normal, point: origin + dir * dist }))
    }

    fn capsule(cap: Capsule) -> ParryCapsule {
        let h = Vec3::Y * cap.segment() * 0.5;
        ParryCapsule::new(-h, h, cap.radius)
    }

    fn contacts(&self, cap: Capsule, feet: Vec3, margin: f32) -> Vec<(Vec3, f32)> {
        let shape = Self::capsule(cap);
        let pose = Pose::from_translation(cap.center(feet));
        let r = Vec3::new(cap.radius, cap.height * 0.5, cap.radius) + margin;
        let aabb = Aabb::new(pose.translation - r, pose.translation + r);
        self.bvh
            .intersect_aabb(&aabb)
            .filter_map(|i| {
                let (p, s) = &self.shapes[i as usize];
                let c = query::contact(p, &**s, &pose, &shape, margin).ok()??;
                Some((c.normal1, margin - c.dist))
            })
            .collect()
    }
}

impl CollisionWorld for BoxWorld {
    fn cast_ray(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        self.pick(origin, dir, max).map(|h| h.1)
    }

    fn cast_capsule(&self, cap: Capsule, feet: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        let shape = Self::capsule(cap);
        let start = Pose::from_translation(cap.center(feet));
        let r = Vec3::new(cap.radius, cap.height * 0.5, cap.radius) + SKIN * 2.0;
        let (a, b) = (start.translation, start.translation + dir * max);
        let aabb = Aabb::new(a.min(b) - r, a.max(b) + r);
        let mut best: Option<Hit> = None;
        for i in self.bvh.intersect_aabb(&aabb) {
            let (p, s) = &self.shapes[i as usize];
            let opts = ShapeCastOptions {
                max_time_of_impact: best.map_or(max, |h| h.dist),
                target_distance: SKIN,
                stop_at_penetration: false,
                compute_impact_geometry_on_penetration: true,
            };
            if let Ok(Some(h)) = query::cast_shapes(p, Vec3::ZERO, &**s, &start, dir, &shape, opts)
                && best.is_none_or(|b| h.time_of_impact < b.dist)
            {
                best = Some(Hit {
                    dist: h.time_of_impact,
                    normal: p.rotation * h.normal1,
                    point: *p * h.witness1,
                });
            }
        }
        best
    }

    fn overlaps(&self, cap: Capsule, feet: Vec3) -> bool {
        self.contacts(cap, feet, 0.0).iter().any(|c| c.1 > 1e-3)
    }

    fn depenetrate(&self, cap: Capsule, feet: Vec3) -> Vec3 {
        resolve_penetrations(&self.contacts(cap, feet, 0.0))
    }
}
