//! Geometry primitives and the collision interface the controller runs on.

use glam::{DVec3, Quat, Vec2, Vec3};
use parry3d::{
    bounding_volume::Aabb,
    math::Pose,
    partitioning::{Bvh, BvhBuildStrategy},
    query::{self, Ray, ShapeCastOptions},
    shape::{Capsule as ParryCapsule, Cuboid, Cylinder, SharedShape},
};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};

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
    /// Painted walls and ceilings indoors; the tint picks which of [`PAINTS`] colours.
    Plaster,
    /// Polished stone, boards and carpet to walk on indoors.
    Marble,
    Wood,
    Carpet,
    /// Panels of light on a ceiling, warm below a tint of a half and cool above. On by day as
    /// well.
    Lamp,
}

/// How many colours [`Surface::Plaster`] comes in.
pub const PAINTS: usize = 8;

impl Surface {
    pub const ALL: [Surface; 40] = [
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
        Surface::Plaster,
        Surface::Marble,
        Surface::Wood,
        Surface::Carpet,
        Surface::Lamp,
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

/// What larger thing a solid is a piece of. Decides who has to draw it and what can take it
/// away.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Part {
    #[default]
    City,
    /// Stands about without being part of any way through the city: a setting removes it.
    Clutter,
    /// A house one can go into, as one block: what it looks like from afar, and nothing to
    /// bump into.
    Hull(u16),
    /// The same house as it is built, walls with windows and floors with holes in them.
    Shell(u16),
    /// What stands in its rooms.
    Inside(u16),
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
    pub part: Part,
}

impl Solid {
    pub fn block(center: Vec3, half: Vec3, surface: Surface, role: Role) -> Self {
        Self { center, half, rot: Quat::IDENTITY, shape: Shape::Box, surface, role, tint: 0.5, part: Part::City }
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
        self.role != Role::Decor && !matches!(self.part, Part::Hull(_))
    }

    pub fn clutter(&self) -> bool {
        self.part == Part::Clutter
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

/// What a door is, and how it gives way.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum DoorKind {
    /// Red steel. Opened by hand, and off its hinges for anyone in a hurry.
    #[default]
    Red,
    /// Glass leaves that slide aside: by hand, or for somebody who comes running.
    Slide,
    /// A leaf on hinges, indoors or out to a terrace. The same.
    Swing,
    /// A sheet of glass. No handle: it breaks, or it stays.
    Pane,
    /// Heavy armored Foundry blast door opened by an interactive red lever (`[F]`).
    Blast,
}

/// Something in an opening that is in the way until it is opened or broken.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Door {
    /// Middle of the threshold, on the floor.
    pub pos: Vec3,
    /// The way through it, level.
    pub normal: Vec3,
    pub half_width: f32,
    pub height: f32,
    pub kind: DoorKind,
}

impl Door {
    /// What there is to bump into while it is shut.
    pub fn leaf(&self) -> Solid {
        let side = Vec3::new(self.normal.z, 0.0, self.normal.x).abs();
        let half = side * self.half_width + self.normal.abs() * 0.035 + Vec3::Y * (self.height * 0.5);
        Solid::block(self.pos + Vec3::Y * (self.height * 0.5), half, Surface::Pane, Role::Building)
    }

    /// Whether a point on the floor is right before it or behind it, and how far off.
    pub fn off(&self, feet: Vec3) -> Option<f32> {
        let to = feet - self.pos;
        let ahead = to.dot(self.normal);
        let side = (to - self.normal * ahead).dot(Vec3::new(-self.normal.z, 0.0, self.normal.x));
        ((-1.2..self.height).contains(&to.y) && side.abs() < self.half_width + 1.15).then_some(ahead)
    }
}

const CELL: f32 = 25.0;
fn cell(v: f32) -> i32 {
    (v / CELL).floor() as i32
}

/// Horizontal crimson/orange swing bar suspended across tower gaps in Reborn Glass City.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SwingBar {
    /// Center of the horizontal bar in world space.
    pub pos: Vec3,
    /// Unit horizontal axis along the bar's length.
    pub axis: Vec3,
    pub half_len: f32,
    /// Two world-space architectural anchor points where the bar's steel brackets/posts
    /// bolt solidly into adjacent walls or roof decks (zero floating poles!).
    pub mounts: [Vec3; 2],
}

/// Angled or vertical Runner's Vision wallrun billboard hung off skyscraper facades.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Billboard {
    pub pos: Vec3,
    /// Outward surface normal.
    pub normal: Vec3,
    pub half_width: f32,
    pub half_height: f32,
}

/// Climbable industrial steel lattice Truss (or yellow/orange vertical climb pipe in Reborn).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Truss {
    /// Center of the bottom of the truss/pipe on the wall or ground.
    pub base: Vec3,
    /// Total climbable height (metres).
    pub height: f32,
    /// Outward unit horizontal normal facing the climber.
    pub normal: Vec3,
    /// Half width of the truss face (~0.52 m for steel truss, ~0.22 m for pipe).
    pub half_width: f32,
    /// True for Reborn yellow/orange vertical climb pipes; false for industrial steel lattice Trusses.
    pub pipe: bool,
}

/// Rooftop swimming pool that safely catches any fall with splash VFX/SFX.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WaterPool {
    /// Center of the water surface (`y` = water level).
    pub center: Vec3,
    pub half: Vec2,
    pub depth: f32,
}

/// Interactive Foundry wall lever (`[F]`) linked to a `DoorKind::Blast` door index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lever {
    pub pos: Vec3,
    /// Outward horizontal normal facing the runner.
    pub normal: Vec3,
    /// Index into `Features::doors`.
    pub door: usize,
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
    /// Horizontal swing poles (Reborn mode).
    pub bars: Vec<SwingBar>,
    /// Wallrun billboards (Reborn mode).
    pub billboards: Vec<Billboard>,
    /// Climbable metal Trusses & Reborn vertical climb pipes.
    pub trusses: Vec<Truss>,
    /// Functional rooftop updraft fans & Foundry giant wind-tunnel fans.
    pub fans: Vec<crate::city::Fan>,
    /// Safe rooftop swimming pools (Reborn City of Vera).
    pub pools: Vec<WaterPool>,
    /// Interactive red levers controlling blast doors (The Foundry).
    pub levers: Vec<Lever>,
    pad_grid: HashMap<(i32, i32), Vec<u32>>,
    mat_grid: HashMap<(i32, i32), Vec<u32>>,
    zip_grid: HashMap<(i32, i32), Vec<u32>>,
    door_grid: HashMap<(i32, i32), Vec<u32>>,
    bar_grid: HashMap<(i32, i32), Vec<u32>>,
    truss_grid: HashMap<(i32, i32), Vec<u32>>,
    pool_grid: HashMap<(i32, i32), Vec<u32>>,
    lever_grid: HashMap<(i32, i32), Vec<u32>>,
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

    pub fn with_fans(mut self, fans: Vec<crate::city::Fan>) -> Self {
        self.fans = fans;
        self
    }

    pub fn with_doors(mut self, doors: Vec<Door>) -> Self {
        self.doors = doors;
        for (i, d) in self.doors.iter().enumerate() {
            for x in cell(d.pos.x - 4.0)..=cell(d.pos.x + 4.0) {
                for z in cell(d.pos.z - 4.0)..=cell(d.pos.z + 4.0) {
                    self.door_grid.entry((x, z)).or_default().push(i as u32);
                }
            }
        }
        self
    }

    pub fn with_bars(mut self, bars: Vec<SwingBar>) -> Self {
        self.bars = bars;
        for (i, b) in self.bars.iter().enumerate() {
            let ext = b.axis.abs() * b.half_len + Vec3::splat(3.0);
            for x in cell(b.pos.x - ext.x)..=cell(b.pos.x + ext.x) {
                for z in cell(b.pos.z - ext.z)..=cell(b.pos.z + ext.z) {
                    self.bar_grid.entry((x, z)).or_default().push(i as u32);
                }
            }
        }
        self
    }

    pub fn with_billboards(mut self, billboards: Vec<Billboard>) -> Self {
        self.billboards = billboards;
        self
    }

    pub fn with_trusses(mut self, trusses: Vec<Truss>) -> Self {
        self.trusses = trusses;
        for (i, t) in self.trusses.iter().enumerate() {
            for x in cell(t.base.x - 3.0)..=cell(t.base.x + 3.0) {
                for z in cell(t.base.z - 3.0)..=cell(t.base.z + 3.0) {
                    self.truss_grid.entry((x, z)).or_default().push(i as u32);
                }
            }
        }
        self
    }

    pub fn with_pools(mut self, pools: Vec<WaterPool>) -> Self {
        self.pools = pools;
        for (i, p) in self.pools.iter().enumerate() {
            for x in cell(p.center.x - p.half.x - 1.0)..=cell(p.center.x + p.half.x + 1.0) {
                for z in cell(p.center.z - p.half.y - 1.0)..=cell(p.center.z + p.half.y + 1.0) {
                    self.pool_grid.entry((x, z)).or_default().push(i as u32);
                }
            }
        }
        self
    }

    pub fn with_levers(mut self, levers: Vec<Lever>) -> Self {
        self.levers = levers;
        for (i, l) in self.levers.iter().enumerate() {
            for x in cell(l.pos.x - 3.5)..=cell(l.pos.x + 3.5) {
                for z in cell(l.pos.z - 3.5)..=cell(l.pos.z + 3.5) {
                    self.lever_grid.entry((x, z)).or_default().push(i as u32);
                }
            }
        }
        self
    }

    /// Rooftop swimming pool containing the runner's feet (cancels all fall damage).
    pub fn pool_at(&self, feet: Vec3) -> Option<&WaterPool> {
        self.pool_grid
            .get(&(cell(feet.x), cell(feet.z)))?
            .iter()
            .map(|&i| &self.pools[i as usize])
            .find(|p| {
                let d = feet - p.center;
                d.x.abs() <= p.half.x + 0.35
                    && d.z.abs() <= p.half.y + 0.35
                    && feet.y >= p.center.y - p.depth - 0.8
                    && feet.y <= p.center.y + 0.65
            })
    }

    /// Nearest interactive Foundry lever within `reach` metres of the runner's feet.
    pub fn lever_near(&self, feet: Vec3, reach: f32) -> Option<(usize, &Lever)> {
        let mut best: Option<(f32, usize, &Lever)> = None;
        for &i in self.lever_grid.get(&(cell(feet.x), cell(feet.z)))? {
            let l = &self.levers[i as usize];
            let d = (feet + Vec3::Y * 0.9).distance(l.pos + Vec3::Y * 0.9);
            if d <= reach && best.is_none_or(|b| d < b.0) {
                best = Some((d, i as usize, l));
            }
        }
        best.map(|(_, i, l)| (i, l))
    }

    /// Nearest climbable Metal Truss or vertical pipe overlapping the runner capsule within `reach`.
    pub fn truss_near(&self, feet: Vec3, cap_h: f32, reach: f32) -> Option<(usize, &Truss)> {
        let list = self.truss_grid.get(&(cell(feet.x), cell(feet.z)))?;
        let mut best: Option<(f32, usize, &Truss)> = None;
        for &i in list {
            let t = &self.trusses[i as usize];
            if feet.y + cap_h < t.base.y + 0.15 || feet.y > t.base.y + t.height + 0.25 {
                continue;
            }
            let rel = feet - t.base;
            let dist_n = rel.dot(t.normal);
            if dist_n < -0.35 || dist_n > reach + 0.45 {
                continue;
            }
            let side = Vec3::new(-t.normal.z, 0.0, t.normal.x);
            let lat = rel.dot(side).abs();
            if lat > t.half_width + reach {
                continue;
            }
            let score = dist_n.abs() + lat * 0.5;
            if best.is_none_or(|b| score < b.0) {
                best = Some((score, i as usize, t));
            }
        }
        best.map(|(_, i, t)| (i, t))
    }

    /// Nearest horizontal swing bar within `max` metres of the hands (`p`).
    pub fn bar_near(&self, p: Vec3, max: f32) -> Option<(usize, &SwingBar, Vec3)> {
        let mut best: Option<(f32, usize, &SwingBar, Vec3)> = None;
        for &i in self.bar_grid.get(&(cell(p.x), cell(p.z)))? {
            let b = &self.bars[i as usize];
            let along = (p - b.pos).dot(b.axis).clamp(-b.half_len, b.half_len);
            let grip = b.pos + b.axis * along;
            let d = p.distance(grip);
            if d < max && best.is_none_or(|o| d < o.0) {
                best = Some((d, i as usize, b, grip));
            }
        }
        best.map(|(_, i, b, grip)| (i, b, grip))
    }

    /// Whether a wall point sits on one of Reborn's facade wallrun billboards.
    pub fn billboard_near(&self, p: Vec3, wall_normal: Vec3) -> bool {
        self.billboards.iter().any(|b| {
            let d = p - b.pos;
            b.normal.dot(wall_normal) > 0.75
                && d.dot(b.normal).abs() < 1.35
                && d.y.abs() < b.half_height + 1.0
                && (d - Vec3::Y * d.y - b.normal * d.dot(b.normal)).length() < b.half_width + 1.2
        })
    }

    /// Doors within a few steps of a point.
    pub fn doors_by(&self, p: Vec3) -> impl Iterator<Item = (usize, &Door)> {
        self.door_grid.get(&(cell(p.x), cell(p.z))).into_iter().flatten().map(|i| (*i as usize, &self.doors[*i as usize]))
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

/// The only thing the movement controller knows about the world. [`BoxWorld`] answers for
/// the game as well as for tests and tools.
pub trait CollisionWorld {
    fn cast_ray(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<Hit>;
    /// Sweep the capsule. Stops [`SKIN`] short of surfaces, and ignores surfaces
    /// it is already touching when moving away from them.
    fn cast_capsule(&self, cap: Capsule, feet: Vec3, dir: Vec3, max: f32) -> Option<Hit>;
    fn overlaps(&self, cap: Capsule, feet: Vec3) -> bool;
    /// Offset that moves the capsule out of anything it is stuck in.
    fn depenetrate(&self, cap: Capsule, feet: Vec3) -> Vec3;
    /// Whether the door with this number stands open. A world without doors has none in the
    /// way.
    fn door_open(&self, _door: usize) -> bool {
        true
    }
    fn set_door(&self, _door: usize, _open: bool) {}
    /// Reset every door and breakable glass pane back to shut/intact.
    fn reset_doors(&self) {}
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

/// What decides whether something solid is there just now.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Tag {
    /// Always.
    #[default]
    Fixed,
    /// Clutter, which a setting takes away.
    Clutter,
    /// The leaf of the door with this number, unless it stands open.
    Leaf(u16),
}

/// A shape, and how it is asked for hits.
enum Form {
    /// A box standing upright, turned by this about the vertical: solved exactly.
    Upright { half: Vec3, turn: Quat },
    /// Anything else, by general means.
    Other,
}

struct Thing {
    pose: Pose,
    shape: SharedShape,
    form: Form,
    tag: Tag,
}

/// The collision world of the game, the server and the tests: shapes in a tree.
///
/// Nearly all of the city is upright boxes, and the body is an upright capsule. Of these two
/// the path of one past the other has an exact solution, with no more error on a wall half a
/// kilometre long than on a crate; general shape casts lose hits there.
pub struct BoxWorld {
    things: Vec<Thing>,
    bvh: Bvh,
    clutter_gone: AtomicBool,
    doors: Vec<AtomicBool>,
}

/// Where a point moving along `d` from `o` first meets a box of half size `h` rounded off by
/// `r`, and the way out of the box there. Something it is touching already only counts if it
/// is getting nearer.
fn into_rounded(o: DVec3, d: DVec3, h: DVec3, r: f64, max: f64) -> Option<(f64, DVec3)> {
    let near = o.clamp(-h, h);
    let gap = o - near;
    let far2 = gap.length_squared();
    if far2 < r * r {
        let n = if far2 > 1e-18 {
            gap / far2.sqrt()
        } else {
            // The very middle of it is inside: out by the shortest way.
            let left = h - o.abs();
            let mut n = DVec3::ZERO;
            let k = if left.x <= left.y && left.x <= left.z { 0 } else if left.y <= left.z { 1 } else { 2 };
            n[k] = if o[k] < 0.0 { -1.0 } else { 1.0 };
            n
        };
        return (d.dot(n) < -1e-7).then_some((0.0, n));
    }
    // Into the box with square corners first.
    let big = h + r;
    let (mut t0, mut t1, mut face) = (f64::MIN, max, 0);
    for k in 0..3 {
        if d[k].abs() < 1e-14 {
            if o[k].abs() >= big[k] {
                return None;
            }
            continue;
        }
        let (a, b) = ((-big[k] - o[k]) / d[k], (big[k] - o[k]) / d[k]);
        let (a, b) = (a.min(b), a.max(b));
        if a > t0 {
            (t0, face) = (a, k);
        }
        t1 = t1.min(b);
    }
    if t0 > t1 || t1 < 0.0 {
        return None;
    }
    if t0 >= 0.0 {
        let p = o + d * t0;
        if (0..3).all(|k| k == face || p[k].abs() <= h[k]) {
            let mut n = DVec3::ZERO;
            n[face] = -d[face].signum();
            return Some((t0, n));
        }
    }
    // Past a flat side it can only be a rounded edge or corner.
    let mut best = f64::INFINITY;
    let mut root = |a: f64, b: f64, c: f64, ok: &dyn Fn(f64) -> bool| {
        let q = b * b - a * c;
        if a > 1e-14 && q >= 0.0 {
            let t = (-b - q.sqrt()) / a;
            if t >= 0.0 && t < best && ok(t) {
                best = t;
            }
        }
    };
    for k in 0..3 {
        let (i, j) = ((k + 1) % 3, (k + 2) % 3);
        for (si, sj) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
            let (u, v) = (o[i] - si * h[i], o[j] - sj * h[j]);
            root(d[i] * d[i] + d[j] * d[j], u * d[i] + v * d[j], u * u + v * v - r * r, &|t| (o[k] + d[k] * t).abs() <= h[k]);
        }
    }
    for c in 0..8 {
        let g = DVec3::new(if c & 1 == 0 { -1.0 } else { 1.0 }, if c & 2 == 0 { -1.0 } else { 1.0 }, if c & 4 == 0 { -1.0 } else { 1.0 });
        let u = o - g * h;
        root(d.length_squared(), u.dot(d), u.length_squared() - r * r, &|_| true);
    }
    (best <= max).then(|| {
        let p = o + d * best;
        (best, (p - p.clamp(-h, h)).normalize_or(-d))
    })
}

impl BoxWorld {
    pub fn new<'a>(solids: impl IntoIterator<Item = &'a Solid>) -> Self {
        Self::tagged(solids.into_iter().map(|s| (s, Tag::Fixed)), 0)
    }

    /// With things in it that can be taken away, and so many doors, all of them shut.
    pub fn tagged<'a>(solids: impl IntoIterator<Item = (&'a Solid, Tag)>, doors: usize) -> Self {
        let mut things = Vec::new();
        let mut boxes = Vec::new();
        for (s, tag) in solids.into_iter().filter(|s| s.0.collides()) {
            let shape = match s.shape {
                Shape::Box => SharedShape::new(Cuboid::new(s.half)),
                Shape::Cylinder => SharedShape::new(Cylinder::new(s.half.y, s.half.x)),
            };
            let pose = Pose::from_parts(s.center, s.rot);
            let form = if s.shape == Shape::Box && (s.rot * Vec3::Y).y > 0.999_999 { Form::Upright { half: s.half, turn: s.rot } } else { Form::Other };
            boxes.push(shape.compute_aabb(&pose));
            things.push(Thing { pose, shape, form, tag });
        }
        Self { bvh: Bvh::from_leaves(BvhBuildStrategy::Binned, &boxes), things, clutter_gone: AtomicBool::new(false), doors: (0..doors).map(|_| AtomicBool::new(false)).collect() }
    }

    /// Take the clutter away, or put it back.
    pub fn clear_clutter(&self, gone: bool) {
        self.clutter_gone.store(gone, Ordering::Relaxed);
    }

    pub fn clutter_cleared(&self) -> bool {
        self.clutter_gone.load(Ordering::Relaxed)
    }

    fn there(&self, i: u32) -> bool {
        match self.things[i as usize].tag {
            Tag::Fixed => true,
            Tag::Clutter => !self.clutter_cleared(),
            Tag::Leaf(k) => !self.door_open(k as usize),
        }
    }

    /// The first thing along a ray, counted among those given that collide.
    pub fn pick(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<(usize, Hit)> {
        let ray = Ray::new(origin, dir);
        let (i, dist) = self.bvh.cast_ray(&ray, max, |i, best| {
            let t = &self.things[i as usize];
            if self.there(i) { t.shape.cast_ray(&t.pose, &ray, best, true) } else { None }
        })?;
        let t = &self.things[i as usize];
        let hit = t.shape.cast_ray_and_get_normal(&t.pose, &ray, max, true)?;
        Some((i as usize, Hit { dist, normal: hit.normal, point: origin + dir * dist }))
    }

    fn capsule(cap: Capsule) -> ParryCapsule {
        let h = Vec3::Y * cap.segment() * 0.5;
        ParryCapsule::new(-h, h, cap.radius)
    }

    /// Everything the body is in, or nearer to than nothing: the way out and how far.
    fn contacts(&self, cap: Capsule, feet: Vec3) -> Vec<(Vec3, f32)> {
        let shape = Self::capsule(cap);
        let pose = Pose::from_translation(cap.center(feet));
        let r = Vec3::new(cap.radius, cap.height * 0.5, cap.radius);
        let aabb = Aabb::new(pose.translation - r, pose.translation + r);
        self.bvh
            .intersect_aabb(&aabb)
            .filter(|i| self.there(*i))
            .filter_map(|i| {
                let t = &self.things[i as usize];
                let Form::Upright { half, turn } = t.form else {
                    let c = query::contact(&t.pose, &*t.shape, &pose, &shape, 0.0).ok()??;
                    return Some((c.normal1, -c.dist));
                };
                let o = turn.inverse() * (pose.translation - t.pose.translation);
                let h = half + Vec3::Y * cap.segment() * 0.5;
                let gap = o - o.clamp(-h, h);
                let far = gap.length();
                if far > 1e-6 {
                    return (far < cap.radius).then(|| (turn * (gap / far), cap.radius - far));
                }
                let left = h - o.abs();
                let k = if left.x <= left.y && left.x <= left.z { 0 } else if left.y <= left.z { 1 } else { 2 };
                let mut n = Vec3::ZERO;
                n[k] = if o[k] < 0.0 { -1.0 } else { 1.0 };
                Some((turn * n, cap.radius + left[k]))
            })
            .collect()
    }
}

impl CollisionWorld for BoxWorld {
    fn cast_ray(&self, origin: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        self.pick(origin, dir, max).map(|h| h.1)
    }

    fn cast_capsule(&self, cap: Capsule, feet: Vec3, dir: Vec3, max: f32) -> Option<Hit> {
        let start = cap.center(feet);
        let r = Vec3::new(cap.radius, cap.height * 0.5, cap.radius) + SKIN * 2.0;
        let end = start + dir * max;
        let aabb = Aabb::new(start.min(end) - r, start.max(end) + r);
        let tall = cap.segment() * 0.5;
        let mut best: Option<Hit> = None;
        for i in self.bvh.intersect_aabb(&aabb).filter(|i| self.there(*i)) {
            let t = &self.things[i as usize];
            let most = best.map_or(max, |h| h.dist);
            if let Form::Upright { half, turn } = t.form {
                let back = turn.inverse();
                let (o, d) = ((back * (start - t.pose.translation)).as_dvec3(), (back * dir).as_dvec3());
                if let Some((dist, n)) = into_rounded(o, d, (half + Vec3::Y * tall).as_dvec3(), (cap.radius + SKIN) as f64, most as f64)
                    && best.is_none_or(|b| (dist as f32) < b.dist)
                {
                    let at = (o + d * dist).as_vec3().clamp(-half, half);
                    best = Some(Hit { dist: dist as f32, normal: turn * n.as_vec3(), point: t.pose.translation + turn * at });
                }
                continue;
            }
            let opts = ShapeCastOptions { max_time_of_impact: most, target_distance: SKIN, stop_at_penetration: false, compute_impact_geometry_on_penetration: true };
            if let Ok(Some(h)) = query::cast_shapes(&t.pose, Vec3::ZERO, &*t.shape, &Pose::from_translation(start), dir, &Self::capsule(cap), opts)
                && best.is_none_or(|b| h.time_of_impact < b.dist)
            {
                best = Some(Hit { dist: h.time_of_impact, normal: t.pose.rotation * h.normal1, point: t.pose * h.witness1 });
            }
        }
        best
    }

    fn overlaps(&self, cap: Capsule, feet: Vec3) -> bool {
        self.contacts(cap, feet).iter().any(|c| c.1 > 1e-3)
    }

    fn depenetrate(&self, cap: Capsule, feet: Vec3) -> Vec3 {
        resolve_penetrations(&self.contacts(cap, feet))
    }

    fn door_open(&self, door: usize) -> bool {
        self.doors.get(door).is_none_or(|d| d.load(Ordering::Relaxed))
    }

    fn set_door(&self, door: usize, open: bool) {
        if let Some(d) = self.doors.get(door) {
            d.store(open, Ordering::Relaxed);
        }
    }

    fn reset_doors(&self) {
        for d in &self.doors {
            d.store(false, Ordering::Relaxed);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rng::Rng;

    /// Against the general method, on boxes small enough for that one to be right.
    #[test]
    fn the_exact_sweep_agrees_with_the_general_one() {
        let mut r = Rng::new(11);
        let cap = Capsule { radius: 0.35, height: 1.8 };
        let (mut hits, mut misses, mut worst) = (0, 0, 0f32);
        for _ in 0..40_000 {
            let half = Vec3::new(r.range(0.05, 2.5), r.range(0.05, 2.5), r.range(0.05, 2.5));
            let turn = if r.chance(0.5) { Quat::IDENTITY } else { Quat::from_rotation_y(r.range(-3.0, 3.0)) };
            let s = Solid::block(Vec3::new(r.range(-1.0, 1.0), r.range(-1.0, 1.0), 0.0), half, Surface::Concrete, Role::Prop).rotated(turn);
            let w = BoxWorld::new([&s]);
            let feet = Vec3::new(r.range(-5.0, 5.0), r.range(-5.0, 5.0), r.range(-5.0, 5.0));
            if w.overlaps(Capsule { radius: cap.radius + SKIN + 0.01, height: cap.height + 0.06 }, feet - Vec3::Y * 0.03) {
                continue;
            }
            // Roughly at it, or most would go by.
            let dir = (s.center - feet + Vec3::new(r.range(-3.0, 3.0), r.range(-3.0, 3.0), r.range(-3.0, 3.0))).normalize_or(Vec3::X);
            let mine = w.cast_capsule(cap, feet, dir, 9.0);
            let t = &w.things[0];
            let opts = ShapeCastOptions { max_time_of_impact: 9.0, target_distance: SKIN, stop_at_penetration: false, compute_impact_geometry_on_penetration: true };
            let theirs = query::cast_shapes(&t.pose, Vec3::ZERO, &*t.shape, &Pose::from_translation(cap.center(feet)), dir, &BoxWorld::capsule(cap), opts).unwrap();
            match (mine, theirs) {
                (Some(m), Some(h)) => {
                    hits += 1;
                    worst = worst.max((m.dist - h.time_of_impact).abs());
                    assert!((m.dist - h.time_of_impact).abs() < 0.03, "{} against {}, {s:?} from {feet} along {dir}", m.dist, h.time_of_impact);
                    // And that is where the gap is one skin.
                    let at = cap.center(feet + dir * m.dist) - s.center;
                    let o = turn.inverse() * at;
                    let h = half + Vec3::Y * cap.segment() * 0.5;
                    let gap = o.distance(o.clamp(-h, h)) - cap.radius;
                    assert!((gap - SKIN).abs() < 1e-4, "{gap}");
                }
                (None, None) => misses += 1,
                // Grazing: one says just past it and the other just not.
                (Some(m), None) => assert!(dir.dot(m.normal) > -0.12, "{m:?}"),
                (None, Some(h)) => assert!(dir.dot(t.pose.rotation * h.normal1) > -0.12, "{h:?}"),
            }
        }
        println!("{hits} hits, {misses} misses, {worst:.4} m apart at most");
        assert!(hits > 5_000 && misses > 5_000);
    }

    /// The case that slipped through before: nearly along a wall a kilometre long.
    #[test]
    fn a_wall_of_any_length_is_as_solid_as_a_short_one() {
        let w = BoxWorld::new([&Solid::from_min_max(Vec3::new(-30.0, 0.0, -900.0), Vec3::new(0.0, 900.0, 900.0), Surface::Concrete, Role::Building)]);
        let cap = Capsule { radius: 0.35, height: 1.8 };
        let mut r = Rng::new(3);
        for _ in 0..20_000 {
            let feet = Vec3::new(0.35 + r.range(0.0, 0.06), r.range(1.0, 890.0), r.range(-890.0, 890.0));
            let into = r.range(0.0001, 0.2);
            let dir = Vec3::new(-into, r.range(-1.0, 1.0), r.range(-1.0, 1.0)).normalize();
            let hit = w.cast_capsule(cap, feet, dir, 0.6);
            let left = (feet.x - 0.35 - SKIN).max(0.0) / -dir.x;
            match hit {
                Some(h) => assert!((h.dist - left).abs() < 1e-3 * (1.0 + 1.0 / into) && h.normal.distance(Vec3::X) < 1e-4, "{h:?} for {left}"),
                None => assert!(left > 0.6 - 1e-3 * (1.0 + 1.0 / into), "through the wall from {feet} along {dir}"),
            }
        }
    }

    #[test]
    fn clutter_and_doors_come_and_go() {
        let post = |x: f32| Solid::block(Vec3::new(x, 1.0, 0.0), Vec3::new(0.3, 1.0, 0.3), Surface::Metal, Role::Prop);
        let (a, b, c) = (post(0.0), post(5.0), post(10.0));
        let w = BoxWorld::tagged([(&a, Tag::Fixed), (&b, Tag::Clutter), (&c, Tag::Leaf(0))], 1);
        let there = |x: f32| {
            let (ray, body) = (w.cast_ray(Vec3::new(x, 1.0, 3.0), Vec3::NEG_Z, 6.0).is_some(), w.overlaps(Capsule { radius: 0.35, height: 1.8 }, Vec3::new(x, 0.0, 0.0)));
            assert_eq!(ray, body);
            ray
        };
        assert!(there(0.0) && there(5.0) && there(10.0) && !w.door_open(0));
        w.clear_clutter(true);
        w.set_door(0, true);
        assert!(there(0.0) && !there(5.0) && !there(10.0) && w.door_open(0));
        w.clear_clutter(false);
        w.set_door(0, false);
        assert!(there(5.0) && there(10.0));
        assert!(w.door_open(7), "a door nobody has built is no obstacle");
    }
}
