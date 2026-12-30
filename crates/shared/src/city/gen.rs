//! City assembly: blocks, connections between roofs, long cables, courses.

use super::pieces::Face;
use super::*;
use crate::bot::{Leg, Waypoint};
use crate::lessons::Stage;
use crate::missions::Mission;
use crate::movement::{STAND, Tuning};
use crate::rng::Rng;
use crate::world::{Door, CollisionWorld, Features, LandingMat, Pad, Role, Solid, Surface, Zipline};
use glam::Quat;
use std::collections::HashMap;

/// Strip of roof that must stay clear of props.
#[derive(Clone, Copy, Debug)]
pub struct Lane {
    pub a: Vec2,
    pub b: Vec2,
    pub w: f32,
}

impl Lane {
    pub fn distance(&self, p: Vec2) -> f32 {
        let d = self.b - self.a;
        let t = if d.length_squared() > 0.0 { ((p - self.a).dot(d) / d.length_squared()).clamp(0.0, 1.0) } else { 0.0 };
        p.distance(self.a + d * t)
    }
}

#[derive(Clone, Copy)]
pub struct Look {
    pub surface: Surface,
    pub tint: f32,
}

pub struct Gen {
    pub seed: u64,
    pub solids: Vec<Solid>,
    pub pads: Vec<Pad>,
    pub mats: Vec<LandingMat>,
    pub zips: Vec<Zipline>,
    pub buildings: Vec<Building>,
    pub looks: Vec<Look>,
    pub lanes: Vec<Vec<Lane>>,
    /// Edge openings per building: side, coordinate along it, half width.
    pub doors: Vec<Vec<(usize, f32, f32)>>,
    /// Spots where a vault rail across the run-up makes sense: building, edge
    /// point, inward direction.
    pub rail_spots: Vec<(usize, Vec2, Vec2)>,
    pub links: Vec<Link>,
    pub courses: Vec<Course>,
    pub races: Vec<Course>,
    pub missions: Vec<Mission>,
    pub stages: Vec<Stage>,
    pub spawns: Vec<Spawn>,
    /// Areas ordinary connectors must stay out of.
    pub reserved: Vec<(Vec2, Vec2)>,
    /// Launch points for long cables, with the building they belong to.
    pub high_points: Vec<(Vec3, usize)>,
    pub spire: usize,
    /// The tower under construction.
    pub site: usize,
    pub spire_climbs: Vec<(usize, Vec<Waypoint>)>,
    pub tower_stages: Vec<(usize, Vec<(f32, f32)>)>,
    pub fans: Vec<Fan>,
    pub trees: Vec<Tree>,
    pub stashes: Vec<Stash>,
    /// Orbs to swing from, doors to run through, and climbable Metal Trusses.
    pub anchors: Vec<Vec3>,
    pub way_doors: Vec<Door>,
    pub trusses: Vec<crate::world::Truss>,
    /// Swing Bars bolted to what has been built.
    pub bars: Vec<crate::world::SwingBar>,
    /// Which of the solids each building's block is.
    pub hulls: Vec<usize>,
    /// Houses that are to be gone into, and where their stairhead is to stand: its middle, and
    /// whether it runs along z.
    pub heads: Vec<(usize, Vec2, bool)>,
    pub interiors: Vec<Interior>,
}

/// One straight crossing between two facing buildings.
#[derive(Clone, Copy)]
struct Cross {
    axis: usize,
    /// Coordinate on the other axis.
    c: f32,
    /// The two facing edges, `ea < eb`.
    ea: f32,
    eb: f32,
}

impl Cross {
    fn p(&self, u: f32, v: f32, y: f32) -> Vec3 {
        if self.axis == 0 { Vec3::new(u, y, self.c + v) } else { Vec3::new(self.c + v, y, u) }
    }
    fn gap(&self) -> f32 {
        self.eb - self.ea
    }
    /// The same crossing seen from the other side: `u` runs from b to a.
    fn dir(&self) -> Vec3 {
        if self.axis == 0 { Vec3::X } else { Vec3::Z }
    }
}

/// Endpoint of a crossing on one building, `inside(k)` metres from its edge.
#[derive(Clone, Copy)]
struct End {
    b: usize,
    edge: f32,
    /// Direction from this building toward the other, along the axis.
    out: f32,
    roof: f32,
    depth: f32,
}

impl End {
    fn inside(&self, k: f32) -> f32 {
        self.edge - self.out * k
    }
}

/// Highest edge a running jump across `gap` can still catch. Nobody climbs while
/// falling, so all that counts is where the hands are when the wall arrives.
fn grab_height(gap: f32) -> f32 {
    let t = Tuning::default();
    let late = gap / (t.run_speed - 0.6) - t.jump_vy / t.gravity_up;
    let feet = t.jump_vy * t.jump_vy / (2.0 * t.gravity_up) - 0.5 * t.gravity_down * late.max(0.0).powi(2);
    feet + 2.0
}

impl Gen {
    /// Nothing built yet.
    pub fn empty(seed: u64) -> Self {
        Self {
            seed,
            solids: Vec::new(),
            pads: Vec::new(),
            mats: Vec::new(),
            zips: Vec::new(),
            buildings: Vec::new(),
            looks: Vec::new(),
            lanes: Vec::new(),
            doors: Vec::new(),
            rail_spots: Vec::new(),
            links: Vec::new(),
            courses: Vec::new(),
            races: Vec::new(),
            missions: Vec::new(),
            stages: Vec::new(),
            spawns: Vec::new(),
            reserved: Vec::new(),
            high_points: Vec::new(),
            spire: 0,
            site: 0,
            spire_climbs: Vec::new(),
            tower_stages: Vec::new(),
            fans: Vec::new(),
            trees: Vec::new(),
            stashes: Vec::new(),
            anchors: Vec::new(),
            way_doors: Vec::new(),
            trusses: Vec::new(),
            bars: Vec::new(),
            hulls: Vec::new(),
            heads: Vec::new(),
            interiors: Vec::new(),
        }
    }

    pub fn rng(&self, a: i64, b: i64, salt: u64) -> Rng {
        Rng::fork(self.seed, a, b, salt)
    }

    /// By place and not by number, so that a block stays what it is when the city grows.
    pub fn block_rng(&self, i: i32, j: i32, salt: u64) -> Rng {
        self.rng((i - BLOCKS / 2 + 6) as i64, (j - BLOCKS / 2 + 6) as i64, salt)
    }

    #[allow(clippy::too_many_arguments)]
    pub fn building(
        &mut self,
        block: (i32, i32),
        district: District,
        min: Vec2,
        max: Vec2,
        roof: f32,
        surface: Surface,
        tint: f32,
    ) -> usize {
        self.solids.push(
            Solid::from_min_max(Vec3::new(min.x, 0.0, min.y), Vec3::new(max.x, roof, max.y), surface, Role::Building)
                .tinted(tint),
        );
        self.hulls.push(self.solids.len() - 1);
        self.buildings.push(Building { block, district, min, max, roof, tower: None });
        self.looks.push(Look { surface, tint });
        self.lanes.push(Vec::new());
        self.doors.push(Vec::new());
        self.buildings.len() - 1
    }

    /// Smooth value noise in 0..1.
    pub fn noise(&self, p: Vec2, scale: f32, salt: u64) -> f32 {
        let q = p / scale;
        let (i, f) = (q.floor(), q - q.floor());
        let h = |dx: f32, dy: f32| self.rng((i.x + dx) as i64, (i.y + dy) as i64, salt).f();
        let s = f * f * (3.0 - 2.0 * f);
        let a = h(0.0, 0.0) + (h(1.0, 0.0) - h(0.0, 0.0)) * s.x;
        let b = h(0.0, 1.0) + (h(1.0, 1.0) - h(0.0, 1.0)) * s.x;
        a + (b - a) * s.y
    }

    fn blocks(&mut self) {
        // Tiled on purpose: shape casts lose precision against kilometre-wide boxes.
        for i in -3..BLOCKS + 3 {
            for j in -3..BLOCKS + 3 {
                let c = block_center(i, j);
                if i < 0 {
                    // The harbour.
                    continue;
                }
                self.solids.push(Solid::from_min_max(
                    Vec3::new(c.x - PITCH * 0.5, -3.0, c.y - PITCH * 0.5),
                    Vec3::new(c.x + PITCH * 0.5, 0.0, c.y + PITCH * 0.5),
                    Surface::Asphalt,
                    Role::Ground,
                ));
            }
        }
        for i in 0..BLOCKS {
            for j in 0..BLOCKS {
                let c = block_center(i, j);
                let district = District::of_block(i, j);
                self.solids.push(Solid::from_min_max(
                    Vec3::new(c.x - KERB, -0.5, c.y - KERB),
                    Vec3::new(c.x + KERB, 0.18, c.y + KERB),
                    Surface::Sidewalk,
                    Role::Ground,
                ));
                match district {
                    District::Starter => self.starter_block(i, j, c),
                    District::Downtown => self.downtown_block(i, j, c),
                    District::Industrial if super::districts::is_yard(i, j) => self.yard_block(i, j, c),
                    District::Industrial => self.industrial_block(i, j, c),
                    District::Midtown => self.midtown_block(i, j, c),
                    District::Construction if (i, j) == super::districts::site() => self.site_base(i, j, c),
                    District::Construction => self.construction_block(i, j, c),
                    District::Spire => {}
                }
            }
        }
        self.harbour();
        self.spire_buildings();
    }

    fn starter_block(&mut self, i: i32, j: i32, c: Vec2) {
        let mut r = self.block_rng(i, j, 1);
        let base = 17.0 + 13.0 * self.noise(c, 230.0, 11);
        for gx in 0..3 {
            for gz in 0..3 {
                let o = c + (Vec2::new(gx as f32, gz as f32) - 1.0) * 28.0;
                let half = Vec2::new(r.range(10.6, 12.0), r.range(10.6, 12.0));
                let roof = base + (r.below(5) as f32 - 2.0) * 1.3 + self.noise(o, 60.0, 12) * 2.0;
                let surface = *r.pick(&[Surface::FacadeBrick, Surface::FacadeConcrete, Surface::FacadePanel, Surface::FacadeBrick]);
                let tint = r.f();
                self.building((i, j), District::Starter, o - half, o + half, roof, surface, tint);
            }
        }
    }

    fn downtown_block(&mut self, i: i32, j: i32, c: Vec2) {
        let mut r = self.block_rng(i, j, 2);
        let base = 38.0 + 20.0 * self.noise(c, 260.0, 21);
        let level = base + 5.0 + r.range(13.0, 15.5);
        let near_center = 1.0 - (c.length() / 700.0).min(1.0);
        for gx in 0..2 {
            for gz in 0..2 {
                let o = c + (Vec2::new(gx as f32, gz as f32) - 0.5) * 42.5;
                let half = Vec2::new(r.range(17.4, 18.4), r.range(17.4, 18.4));
                let roof = base + (r.below(4) as f32) * 1.4;
                let surface = *r.pick(&[Surface::FacadePanel, Surface::FacadeConcrete, Surface::FacadeGlass]);
                let tint = r.f();
                let b = self.building((i, j), District::Downtown, o - half, o + half, roof, surface, tint);

                // Tower: a stack of setbacks, each low enough to climb.
                let count = 1 + r.below(2) + (r.f() < 0.35 + near_center) as usize;
                let mut stages = vec![(11.0, level)];
                for k in 1..count {
                    let prev = stages[k - 1];
                    stages.push((prev.0 - 2.2, prev.1 + r.range(12.0, 15.5)));
                }
                let glass = if r.chance(0.7) { Surface::FacadeGlass } else { Surface::FacadePanel };
                let mut floor = roof;
                for &(h, top) in &stages {
                    self.solids.push(
                        Solid::from_min_max(
                            Vec3::new(o.x - h, floor - 0.5, o.y - h),
                            Vec3::new(o.x + h, top, o.y + h),
                            glass,
                            Role::Building,
                        )
                        .tinted(tint),
                    );
                    self.solids.push(Solid::block(
                        Vec3::new(o.x, top - 0.25, o.y),
                        Vec3::new(h + 0.05, 0.2, h + 0.05),
                        Surface::White,
                        Role::Decor,
                    ));
                    floor = top;
                }
                let (h, top) = *stages.last().unwrap();
                if r.chance(0.3 + near_center * 0.3) {
                    // Sheer glass crown: skyline only, or a target for the gear.
                    let crown = top + r.range(18.0, 55.0);
                    let hc = h - 2.4;
                    self.solids.push(
                        Solid::from_min_max(
                            Vec3::new(o.x - hc, top - 0.5, o.y - hc),
                            Vec3::new(o.x + hc, crown, o.y + hc),
                            Surface::FacadeGlass,
                            Role::Building,
                        )
                        .tinted(tint * 0.6),
                    );
                    self.solids.push(Solid::cylinder(
                        Vec3::new(o.x, crown + 6.0, o.y),
                        0.18,
                        6.0,
                        Surface::Metal,
                        Role::Decor,
                    ));
                } else {
                    self.high_points.push((Vec3::new(o.x, top, o.y), b));
                }
                self.buildings[b].tower = Some(11.0);
                self.tower_stages.push((b, stages));
            }
        }
    }

    fn industrial_block(&mut self, i: i32, j: i32, c: Vec2) {
        let mut r = self.block_rng(i, j, 3);
        let base = 22.0 + 20.0 * self.noise(c, 250.0, 31);
        // Two long sheds and one square plant, or a plain 2x2. The one a wing from the
        // Spire comes down on is always long, and high enough.
        let split = r.below(3);
        let strip = c.distance(Vec2::new(-250.0, -50.0)) < 1.0;
        let (base, split) = if strip { (base.max(33.0), 0) } else { (base, split) };
        let lots: &[(Vec2, Vec2)] = match split {
            0 => &[
                (Vec2::new(0.0, -21.0), Vec2::new(39.0, 18.0)),
                (Vec2::new(-21.0, 21.0), Vec2::new(18.0, 18.0)),
                (Vec2::new(21.0, 21.0), Vec2::new(18.0, 18.0)),
            ],
            1 => &[
                (Vec2::new(-21.0, 0.0), Vec2::new(18.0, 39.0)),
                (Vec2::new(21.0, -21.0), Vec2::new(18.0, 18.0)),
                (Vec2::new(21.0, 21.0), Vec2::new(18.0, 18.0)),
            ],
            _ => &[
                (Vec2::new(-21.0, -21.0), Vec2::new(18.0, 18.0)),
                (Vec2::new(-21.0, 21.0), Vec2::new(18.0, 18.0)),
                (Vec2::new(21.0, -21.0), Vec2::new(18.0, 18.0)),
                (Vec2::new(21.0, 21.0), Vec2::new(18.0, 18.0)),
            ],
        };
        for (k, (o, half)) in lots.iter().enumerate() {
            let shrink = Vec2::new(r.range(-0.6, 0.8), r.range(-0.6, 0.8));
            let half = *half + shrink.min(Vec2::splat(0.5));
            let roof = base + ((k * 2 + r.below(3)) % 5) as f32 * 1.7;
            let surface = *r.pick(&[Surface::FacadeConcrete, Surface::FacadeBrick, Surface::FacadePanel]);
            let tint = r.range(0.0, 0.6);
            self.building((i, j), District::Industrial, c + *o - half, c + *o + half, roof, surface, tint);
        }
    }

    // --- connections -------------------------------------------------------------

    fn ends(&self, a: usize, b: usize, x: &Cross) -> (End, End) {
        let depth = |i: usize| {
            let bl = &self.buildings[i];
            let size = bl.max - bl.min;
            let half = if x.axis == 0 { size.x } else { size.y } * 0.5;
            half - bl.tower.unwrap_or(0.0)
        };
        (
            End { b: a, edge: x.ea, out: 1.0, roof: self.buildings[a].roof, depth: depth(a) },
            End { b, edge: x.eb, out: -1.0, roof: self.buildings[b].roof, depth: depth(b) },
        )
    }

    /// Reserve the approach from a building edge to its interior.
    fn open_lane(&mut self, x: &Cross, e: &End, w: f32) {
        let bl = &self.buildings[e.b];
        let v2 = |p: Vec3| Vec2::new(p.x, p.z);
        let c = bl.center();
        let tower = bl.tower.is_some();
        let inner = v2(x.p(e.inside(e.depth.min(8.0)), 0.0, 0.0));
        self.lanes[e.b].push(Lane { a: v2(x.p(e.edge, 0.0, 0.0)), b: inner, w });
        if !tower {
            self.lanes[e.b].push(Lane { a: inner, b: c, w: 1.5 });
        }
        let side = match (x.axis, e.out > 0.0) {
            (0, true) => 0,
            (1, true) => 1,
            (0, false) => 2,
            _ => 3,
        };
        self.doors[e.b].push((side, x.c, w));
    }

    fn rail_spot(&mut self, x: &Cross, e: &End) {
        let p = x.p(e.edge, 0.0, 0.0);
        let d = x.dir() * -e.out;
        self.rail_spots.push((e.b, Vec2::new(p.x, p.z), Vec2::new(d.x, d.z)));
    }

    fn link(&mut self, kind: LinkKind, from: usize, to: usize, path: Vec<Waypoint>) {
        self.links.push(Link { kind, from, to, path });
    }

    fn connect_all(&mut self) {
        let mut by_block: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, b) in self.buildings.iter().enumerate() {
            by_block.entry(b.block).or_default().push(i);
        }
        let n = self.buildings.len();
        for a in 0..n {
            for axis in 0..2 {
                let (i, j) = self.buildings[a].block;
                let mut near: Vec<usize> = Vec::new();
                for di in -1..=1 {
                    for dj in -1..=1 {
                        if let Some(v) = by_block.get(&(i + di, j + dj)) {
                            near.extend(v.iter().copied().filter(|&b| b != a));
                        }
                    }
                }
                near.sort_unstable();
                // Nearest building in the +axis direction for each overlap.
                let get = |v: Vec2, k: usize| if k == 0 { v.x } else { v.y };
                let (amin, amax) = (self.buildings[a].min, self.buildings[a].max);
                let mut facing: Vec<(f32, usize, f32, f32)> = near
                    .into_iter()
                    .filter_map(|b| {
                        let o = &self.buildings[b];
                        let gap = get(o.min, axis) - get(amax, axis);
                        let lo = get(o.min, 1 - axis).max(get(amin, 1 - axis));
                        let hi = get(o.max, 1 - axis).min(get(amax, 1 - axis));
                        (gap > 2.0 && gap < 27.0 && hi - lo > 7.0).then_some((gap, b, lo, hi))
                    })
                    .collect();
                facing.sort_by(|x, y| x.0.total_cmp(&y.0));
                let mut taken: Vec<(f32, f32)> = Vec::new();
                for (_, b, lo, hi) in facing {
                    if taken.iter().any(|t| lo < t.1 - 1.0 && hi > t.0 + 1.0) {
                        continue;
                    }
                    taken.push((lo, hi));
                    let mut r = self.rng(a as i64, b as i64, 40 + axis as u64);
                    let room = (hi - lo) * 0.5 - 3.2;
                    let c = (lo + hi) * 0.5 + r.range(-1.0, 1.0) * room.clamp(0.0, 4.5);
                    let x = Cross { axis, c, ea: get(amax, axis), eb: get(self.buildings[b].min, axis) };
                    let mid = x.p((x.ea + x.eb) * 0.5, 0.0, 0.0);
                    if self.reserved.iter().any(|(lo, hi)| {
                        mid.x > lo.x && mid.x < hi.x && mid.z > lo.y && mid.z < hi.y
                    }) {
                        continue;
                    }
                    if x.gap() <= 9.5 {
                        self.connect_near(x, a, b, &mut r);
                    } else {
                        self.connect_far(x, a, b, &mut r);
                    }
                }
            }
        }
    }

    /// Alley-width gaps: plain jumps and climbs, with help for tall steps.
    fn connect_near(&mut self, x: Cross, a: usize, b: usize, r: &mut Rng) {
        let (ea, eb) = self.ends(a, b, &x);
        let (lo, hi) = if ea.roof <= eb.roof { (ea, eb) } else { (eb, ea) };
        let dh = hi.roof - lo.roof;
        self.open_lane(&x, &ea, 1.9);
        self.open_lane(&x, &eb, 1.9);
        self.rail_spot(&x, &ea);
        self.rail_spot(&x, &eb);
        let run = |e: &End| x.p(e.inside(e.depth.min(9.0) - 1.2), 0.0, e.roof);
        let land = |e: &End| x.p(e.inside(2.4), 0.0, e.roof);

        // Upward.
        if dh <= 1.0 {
            self.link(LinkKind::Jump, lo.b, hi.b, vec![Waypoint::new(run(&lo), Leg::Run), Waypoint::new(land(&hi), Leg::Jump)]);
        } else if dh <= grab_height(x.gap()) {
            self.link(LinkKind::Climb, lo.b, hi.b, vec![Waypoint::new(run(&lo), Leg::Run), Waypoint::new(land(&hi), Leg::Climb)]);
        } else {
            // Balcony on the taller facade, then a window-washer rig.
            let bl = &self.buildings[hi.b];
            let (c, half) = (bl.center(), (bl.max - bl.min) * 0.5);
            let side = match (x.axis, hi.out > 0.0) {
                (0, true) => 0,
                (1, true) => 1,
                (0, false) => 2,
                _ => 3,
            };
            let mut f = Face::of(c, half, side);
            if r.chance(0.5) {
                f = f.flip();
            }
            let along = Vec2::new(x.p(hi.edge, 0.0, 0.0).x, x.p(hi.edge, 0.0, 0.0).z);
            let s = (along - f.o).dot(f.t).clamp(-f.half + 2.5, f.half - 9.5);
            let y = lo.roof - 0.3;
            // On building sites a shaft instead, where there is room for one.
            let shaft = bl.district == District::Construction && (5.0..7.6).contains(&x.gap()) && dh < 13.0 && s < f.half - 11.5;
            let mut path = vec![Waypoint::new(run(&lo), Leg::Run), Waypoint::new(f.at(s, if shaft { 1.75 } else { 1.2 }, y), Leg::Jump)];
            let (end, part) = if shaft {
                self.balcony(f, s - 2.0, 1.0, y, super::pieces::BALCONY);
                let (end, mut part) = self.chimney(f, s, y, hi.roof - y, 4.0, true);
                part.push(Waypoint::new(f.at(end, -1.3, hi.roof), Leg::Run));
                (end, part)
            } else {
                self.balcony(f, s - 2.0, 10.8, y, 2.4);
                self.scaffold(f, s, y, hi.roof - y, 0.0, 1.6)
            };
            path.extend(part);
            let p = f.at(end, -1.3, hi.roof);
            let q = Vec2::new(p.x, p.z);
            self.lanes[hi.b].push(Lane { a: q, b: q - f.n * 1.5, w: 2.0 });
            if self.buildings[hi.b].tower.is_none() {
                self.lanes[hi.b].push(Lane { a: q, b: c, w: 1.3 });
            }
            let door = if x.axis == 0 { p.z } else { p.x };
            self.doors[hi.b].push((side, door, 1.8));
            self.link(if shaft { LinkKind::Chimney } else { LinkKind::Scaffold }, lo.b, hi.b, path);
        }

        // Downward.
        if dh <= 13.0 {
            self.link(LinkKind::Jump, hi.b, lo.b, vec![Waypoint::new(run(&hi), Leg::Run), Waypoint::new(land(&lo), Leg::Jump)]);
        } else if lo.depth > 9.5 {
            // Long drop: aim a mat at where a running jump comes down.
            let reach = 9.8 * (0.385 + (2.0 * (dh + 1.5) / 23.0).sqrt());
            let k = (reach - x.gap()).clamp(3.5, lo.depth + 2.0);
            let at = x.p(lo.inside(k), 0.0, lo.roof);
            self.mat(at, Vec2::splat(3.2));
            self.link(LinkKind::Jump, hi.b, lo.b, vec![Waypoint::new(run(&hi), Leg::Run), Waypoint::new(at, Leg::Jump)]);
        }
    }

    /// Avenue-width gaps need something built across them.
    fn connect_far(&mut self, x: Cross, a: usize, b: usize, r: &mut Rng) {
        let (ea, eb) = self.ends(a, b, &x);
        let dh = eb.roof - ea.roof;
        let (lo, hi) = if dh >= 0.0 { (ea, eb) } else { (eb, ea) };
        let rise = dh.abs();
        let kind = self.buildings[a].district;
        let mixed = self.buildings[a].district != self.buildings[b].district;
        if !mixed && r.chance(0.12) {
            return;
        }
        let roll = r.f();
        // One wallrun and a kick off it is all there is: wider gaps get a bridge.
        let posters = if kind == District::Midtown { 0.75 } else { 0.45 };
        if rise <= 1.4 && roll < posters && x.gap() <= 22.0 {
            self.panel(x, &ea, &eb, r);
        } else if kind == District::Industrial && rise <= 6.0 && roll < 0.6 && hi.depth > 13.0 && lo.depth > 9.0 {
            self.crane(x, &hi, &lo);
            self.pad_up(x, &lo, &hi, r);
        } else if rise <= 4.6 {
            self.bridge(x, &ea, &eb, kind);
        } else {
            if rise / (x.gap() + 6.0) < 0.8 {
                self.zip_down(x, &hi, &lo);
            } else if lo.depth > 5.0 {
                let reach: f32 = 9.8 * (0.385 + (2.0 * (rise + 1.5) / 23.0).sqrt());
                if reach > x.gap() + 5.0 {
                    let k = (reach - x.gap()).min(lo.depth - 2.0);
                    let at = x.p(lo.inside(k), 0.0, lo.roof);
                    self.open_lane(&x, &lo, 3.4);
                    self.open_lane(&x, &hi, 1.9);
                    self.mat(at, Vec2::splat(3.2));
                    let run = x.p(hi.inside(hi.depth.min(9.0) - 1.2), 0.0, hi.roof);
                    self.link(LinkKind::Jump, hi.b, lo.b, vec![Waypoint::new(run, Leg::Run), Waypoint::new(at, Leg::Jump)]);
                }
            }
            if rise < 46.0 {
                self.pad_up(x, &lo, &hi, r);
            }
        }
    }

    fn bridge(&mut self, x: Cross, a: &End, b: &End, style: District) {
        self.open_lane(&x, a, 2.2);
        self.open_lane(&x, b, 2.2);
        let (u0, u1) = (x.ea - 0.7, x.eb + 0.7);
        let (len, dh) = (u1 - u0, b.roof - a.roof);
        let angle = (dh / len).atan();
        let rot = if x.axis == 0 { Quat::from_rotation_z(angle) } else { Quat::from_rotation_x(-angle) };
        let long = len.hypot(dh) * 0.5;
        let (w, thick, surface) = match style {
            District::Starter | District::Spire => (1.5, 0.16, Surface::White),
            District::Downtown => (0.75, 0.2, Surface::RunnerRed),
            District::Midtown => (0.75, 0.2, Surface::RunnerCyan),
            District::Construction => (0.62, 0.05, Surface::RunnerOrange),
            District::Industrial => (0.8, 0.1, Surface::Metal),
        };
        let mid = x.p((u0 + u1) * 0.5, 0.0, (a.roof + b.roof) * 0.5 + 0.02);
        let up = rot * Vec3::Y;
        let half = |along: f32, h: f32, across: f32| {
            if x.axis == 0 { Vec3::new(along, h, across) } else { Vec3::new(across, h, along) }
        };
        let across = if x.axis == 0 { Vec3::Z } else { Vec3::X };
        self.solids.push(Solid::block(mid - up * thick, half(long, thick, w), surface, Role::Route).rotated(rot));
        match style {
            District::Industrial => {
                // Fat pipes either side of the grating.
                let q = rot * if x.axis == 0 { Quat::from_rotation_z(std::f32::consts::FRAC_PI_2) } else { Quat::from_rotation_x(std::f32::consts::FRAC_PI_2) };
                for s in [-1.0, 1.0] {
                    self.solids.push(
                        Solid::cylinder(mid - up * 0.35 + across * s * 1.35, 0.5, long, Surface::Duct, Role::Route).rotated(q),
                    );
                }
            }
            District::Downtown => {
                self.solids.push(Solid::block(mid - up * 0.75, half(long, 0.35, 0.12), Surface::RunnerRed, Role::Decor).rotated(rot));
            }
            // A girder, on its side a web and another flange.
            District::Construction => {
                self.solids.push(Solid::block(mid - up * 0.55, half(long, 0.45, 0.06), Surface::RunnerOrange, Role::Decor).rotated(rot));
                self.solids.push(Solid::block(mid - up * 1.05, half(long, 0.05, 0.55), Surface::RunnerOrange, Role::Decor).rotated(rot));
            }
            District::Midtown => {
                self.solids.push(Solid::block(mid - up * 0.75, half(long, 0.35, 0.12), Surface::Metal, Role::Decor).rotated(rot));
                for s in [-1.0, 1.0] {
                    self.solids.push(Solid::block(mid + across * s * (w + 0.03) - up * 0.10, half(long, 0.04, 0.03), Surface::NeonPink, Role::Decor).rotated(rot));
                }
            }
            _ => {
                for s in [-1.0, 1.0] {
                    let side = across * s * (w - 0.06);
                    self.solids.push(Solid::block(mid + side + up * 0.95, half(long, 0.05, 0.05), Surface::RunnerOrange, Role::Route).rotated(rot));
                    for k in -2..=2 {
                        let p = mid + side + rot * x.dir() * (k as f32 * long * 0.45) + up * 0.45;
                        self.solids.push(Solid::block(p, Vec3::new(0.04, 0.45, 0.04), Surface::Metal, Role::Decor));
                    }
                    self.solids.push(Solid::block(mid + side - up * 0.5, half(long, 0.3, 0.05), Surface::White, Role::Decor).rotated(rot));
                }
            }
        }
        for (from, to) in [(a, b), (b, a)] {
            let path = vec![
                Waypoint::new(x.p(from.inside(3.0), 0.0, from.roof), Leg::Run),
                Waypoint::new(x.p(to.inside(3.0), 0.0, to.roof), Leg::Run),
            ];
            self.link(LinkKind::Bridge, from.b, to.b, path);
        }
    }

    /// Free-standing billboard to wallrun across an avenue.
    fn panel(&mut self, x: Cross, a: &End, b: &End, r: &mut Rng) {
        self.open_lane(&x, a, 3.2);
        self.open_lane(&x, b, 3.2);
        let v = if r.chance(0.5) { 1.0 } else { -1.0 };
        let y = a.roof.min(b.roof);
        let color = *r.pick(&[Surface::RunnerOrange, Surface::RunnerCyan, Surface::RunnerRed]);
        let (u0, u1) = (x.ea + 0.5, x.eb - 0.5);
        let mk = |u: [f32; 2], w: [f32; 2], h: [f32; 2], s: Surface, role: Role| {
            let (p, q) = (x.p(u[0], w[0], h[0]), x.p(u[1], w[1], h[1]));
            Solid::from_min_max(p.min(q), p.max(q), s, role)
        };
        self.solids.push(mk([u0, u1], [v * 1.1, v * 1.4], [y - 3.5, y + 5.5], Surface::White, Role::Route));
        self.solids.push(mk([u0 + 0.3, u1 - 0.3], [v * 1.07, v * 1.1], [y + 0.8, y + 1.5], color, Role::Decor));
        self.solids.push(mk([u0, u1], [v * 1.05, v * 1.45], [y + 5.5, y + 5.65], Surface::NeonAmber, Role::Decor));
        self.solids.push(mk([u0 + 0.6, u1 - 0.6], [v * 1.4, v * 1.44], [y - 2.6, y + 4.8], color, Role::Decor));
        for u in [u0 + 3.0, u1 - 3.0] {
            self.solids.push(Solid::cylinder(x.p(u, v * 1.85, (y + 3.0) * 0.5), 0.4, (y + 3.0) * 0.5, Surface::Metal, Role::Route));
        }
        for (from, to) in [(a, b), (b, a)] {
            let dir = Vec2::new(x.dir().x, x.dir().z) * from.out;
            let right = Vec2::new(-dir.y, dir.x);
            let wall = if x.axis == 0 { Vec2::new(0.0, v) } else { Vec2::new(v, 0.0) };
            let side = right.dot(wall).signum();
            let path = vec![
                Waypoint::new(x.p(from.inside(from.depth.min(9.0) - 1.2), 0.0, from.roof), Leg::Run),
                Waypoint::new(x.p(from.inside(1.5), v * 0.25, from.roof), Leg::Run),
                Waypoint::new(x.p(to.inside(3.0), -v * 1.0, to.roof), Leg::Wallrun(side)),
            ];
            self.link(LinkKind::Wallrun, from.b, to.b, path);
        }
    }

    fn zip_posts(&mut self, x: &Cross, u: f32, roof: f32, top: f32) {
        for v in [-1.15, 1.15] {
            self.solids.push(Solid::cylinder(x.p(u, v, (roof + top) * 0.5), 0.07, (top - roof) * 0.5, Surface::RunnerYellow, Role::Decor));
        }
        let half = if x.axis == 0 { Vec3::new(0.08, 0.08, 1.2) } else { Vec3::new(1.2, 0.08, 0.08) };
        self.solids.push(Solid::block(x.p(u, 0.0, top + 0.06), half, Surface::RunnerYellow, Role::Decor));
    }

    fn zip_down(&mut self, x: Cross, hi: &End, lo: &End) {
        self.open_lane(&x, hi, 1.9);
        self.open_lane(&x, lo, 1.9);
        let (ua, ub) = (hi.inside(0.6), lo.inside(4.6));
        let (ya, yb) = (hi.roof + 3.35, lo.roof + 3.0);
        self.zips.push(Zipline { a: x.p(ua, 0.0, ya), b: x.p(ub, 0.0, yb) });
        self.zip_posts(&x, ua, hi.roof, ya);
        self.zip_posts(&x, ub, lo.roof, yb);
        // Riders come off fast: keep the roof clear well past the far post.
        let v2 = |p: Vec3| Vec2::new(p.x, p.z);
        self.lanes[lo.b].push(Lane { a: v2(x.p(lo.edge, 0.0, 0.0)), b: v2(x.p(lo.inside(19.0), 0.0, 0.0)), w: 2.0 });
        let path = vec![
            Waypoint::new(x.p(hi.inside(hi.depth.min(9.0) - 1.2), 0.0, hi.roof), Leg::Run),
            Waypoint::new(x.p(hi.inside(1.2), 0.0, hi.roof), Leg::Zip),
            Waypoint::new(x.p(lo.inside(5.0), 0.0, lo.roof), Leg::Land),
        ];
        self.link(LinkKind::Zipline, hi.b, lo.b, path);
    }

    fn pad_up(&mut self, x: Cross, lo: &End, hi: &End, r: &mut Rng) {
        // Offset sideways so it does not sit under a cable or boom.
        let fits = |g: &Gen, e: &End, c: f32| {
            let bl = &g.buildings[e.b];
            let (l, h) = if x.axis == 0 { (bl.min.y, bl.max.y) } else { (bl.min.x, bl.max.x) };
            c > l + 1.8 && c < h - 1.8
        };
        let v = if r.chance(0.5) { 4.2 } else { -4.2 };
        let Some(c) = [v, -v, v * 0.8, -v * 0.8].iter().map(|v| x.c + v).find(|&c| fits(self, lo, c) && fits(self, hi, c)) else {
            return;
        };
        let x = Cross { c, ..x };
        let rise = hi.roof - lo.roof;
        if rise < 1.5 {
            return;
        }
        // Industrial sky-catwalk from `lo` across the avenue straight to a climbable steel Truss on `hi`.
        self.open_lane(&x, lo, 1.9);
        self.open_lane(&x, hi, 2.6);
        let p0 = x.p(lo.edge - lo.out * 0.2, 0.0, lo.roof);
        let p1 = x.p(hi.edge + hi.out * 0.15, 0.0, lo.roof);
        let deck_lo = Vec3::new(p0.x.min(p1.x), lo.roof - 0.30, p0.z.min(p1.z)) - if x.axis == 0 { Vec3::new(0.0, 0.0, 1.05) } else { Vec3::new(1.05, 0.0, 0.0) };
        let deck_hi = Vec3::new(p0.x.max(p1.x), lo.roof, p0.z.max(p1.z)) + if x.axis == 0 { Vec3::new(0.0, 0.0, 1.05) } else { Vec3::new(1.05, 0.0, 0.0) };
        self.solids.push(Solid::from_min_max(deck_lo, deck_hi, Surface::Metal, Role::Route));
        let normal = if x.axis == 0 { Vec3::new(hi.out, 0.0, 0.0) } else { Vec3::new(0.0, 0.0, hi.out) };
        let truss_base = x.p(hi.edge + hi.out * 0.05, 0.0, lo.roof);
        self.trusses.push(crate::world::Truss { base: truss_base, height: rise + 0.15, normal, half_width: 0.56, pipe: false });
        let path = vec![
            Waypoint::new(x.p(lo.inside(lo.depth.min(9.0) - 1.2), 0.0, lo.roof), Leg::Run),
            Waypoint::new(x.p(hi.edge + hi.out * 0.85, 0.0, lo.roof), Leg::Run),
            Waypoint::new(x.p(hi.inside(2.4), 0.0, hi.roof), Leg::Truss),
        ];
        self.link(LinkKind::Climb, lo.b, hi.b, path);
    }

    /// Tower crane whose boom crosses the avenue just above both roofs.
    fn crane(&mut self, x: Cross, hi: &End, lo: &End) {
        self.open_lane(&x, hi, 2.0);
        self.open_lane(&x, lo, 2.0);
        let y = hi.roof + 3.1;
        let (u0, u1) = (hi.inside(7.0), lo.inside(3.0));
        let mk = |u: [f32; 2], w: f32, h: [f32; 2], s: Surface, role: Role| {
            let (p, q) = (x.p(u[0], -w, h[0]), x.p(u[1], w, h[1]));
            Solid::from_min_max(p.min(q), p.max(q), s, role)
        };
        self.solids.push(mk([u0, u1], 0.8, [y - 0.35, y], Surface::RunnerYellow, Role::Route));
        // Lattice below the deck.
        let len = (u1 - u0).abs();
        let n = (len / 2.6) as i32;
        for k in 0..n {
            let u = u0 + (u1 - u0) * (k as f32 + 0.5) / n as f32;
            let a = if k % 2 == 0 { 0.8 } else { -0.8 };
            let rot = if x.axis == 0 { Quat::from_rotation_z(a) } else { Quat::from_rotation_x(a) };
            let inside = (u - hi.edge) * hi.out < 0.5 || (u - lo.edge) * lo.out < 0.5;
            if !inside {
                self.solids.push(Solid::block(x.p(u, 0.0, y - 1.15), Vec3::new(0.07, 1.0, 0.07), Surface::RunnerYellow, Role::Decor).rotated(rot));
            }
        }
        // On the yellow lines, where nobody drives.
        let mid = (x.ea + x.eb) * 0.5;
        let street = ((mid / PITCH).round() * PITCH).clamp(mid - 3.0, mid + 3.0);
        let mid = street;
        // Mast beside the boom, cab and jib apex above it.
        let v = 2.2;
        self.solids.push(Solid::from_min_max(
            x.p(mid - 0.55, v - 1.0, 0.0).min(x.p(mid + 0.55, v + 1.0, 0.0)),
            x.p(mid - 0.55, v - 1.0, y + 9.0).max(x.p(mid + 0.55, v + 1.0, y + 9.0)),
            Surface::RunnerYellow,
            Role::Route,
        ));
        self.solids.push(Solid::block(x.p(mid, v, y + 10.2), Vec3::splat(1.35), Surface::White, Role::Route));
        self.solids.push(Solid::block(x.p(mid, v, y + 11.7), Vec3::new(0.25, 0.25, 0.25), Surface::Beacon, Role::Decor));
        for end in [u0, u1] {
            let (p, q) = (x.p(end, 0.0, y), x.p(mid, v, y + 9.0));
            self.cable(p, q, 0.04, Surface::Metal);
        }
        let path = vec![
            Waypoint::new(x.p(hi.inside(9.0), 0.0, hi.roof), Leg::Run),
            Waypoint::new(x.p(hi.inside(5.6), 0.0, y), Leg::Ledge),
            Waypoint::new(x.p(lo.inside(1.2), 0.0, y), Leg::Run),
            Waypoint::new(x.p(lo.inside(8.0), 0.0, lo.roof), Leg::Jump),
        ];
        self.link(LinkKind::Crane, hi.b, lo.b, path);
    }

    /// Thin decorative strut between two points.
    pub fn cable(&mut self, p: Vec3, q: Vec3, r: f32, surface: Surface) {
        let d = q - p;
        let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize());
        self.solids.push(Solid::cylinder((p + q) * 0.5, r, d.length() * 0.5, surface, Role::Decor).rotated(rot));
    }

    /// Long cables from high places to roofs well below, only where the hanging
    /// body has a clear ride all the way.
    fn long_lines(&mut self) {
        let world = BoxWorld::new(&self.solids);
        let mut points = std::mem::take(&mut self.high_points);
        for (half, y) in [super::spire::TIERS[1], super::spire::TIERS[2], super::spire::TIERS[4]] {
            for (sx, sz) in [(1.0, 0.0), (-1.0, 0.0), (0.0, 1.0), (0.0, -1.0)] {
                points.push((Vec3::new(sx * (half - 3.0), y, sz * (half - 3.0)), self.spire));
            }
        }
        let mut count = 0;
        for (p, owner) in points {
            let from_spire = owner == self.spire || owner == self.site || owner == usize::MAX;
            if count > 130 {
                break;
            }
            let mut best: Option<(f32, usize, Vec3, Vec3)> = None;
            for (i, b) in self.buildings.iter().enumerate() {
                let size = b.max - b.min;
                if i == owner || b.tower.is_some() || size.min_element() < 20.0 {
                    continue;
                }
                let c = b.center();
                let d = c - Vec2::new(p.x, p.z);
                let dist = d.length();
                let drop = p.y - b.roof;
                let reach = if from_spire { 320.0 } else { 200.0 };
                if !(60.0..reach).contains(&dist) || !(0.10..0.62).contains(&(drop / dist)) {
                    continue;
                }
                let dir = d / dist;
                if from_spire && owner == self.spire {
                    // Leave the tower on the side the point is on.
                    let side = Vec2::new(p.x, p.z).normalize_or_zero();
                    if dir.dot(side) < 0.75 {
                        continue;
                    }
                }
                // Cranes have arms a stride wide.
                let slim = owner == self.site || self.looks.get(owner).is_some_and(|l| l.surface == Surface::Crates);
                let half = if slim { 0.6 } else if owner == usize::MAX { 2.0 } else { 2.6 };
                let a = Vec3::new(p.x + dir.x * half, p.y + 3.35, p.z + dir.y * half);
                let e = c - dir * 2.0;
                let z = Vec3::new(e.x, b.roof + 3.0, e.y);
                // Prefer long rides that finish in another district.
                let score = dist + if self.buildings.get(owner).is_none_or(|o| o.district != b.district) { 90.0 } else { 0.0 };
                if best.is_some_and(|b| b.0 >= score) {
                    continue;
                }
                // Nor through the air somebody is meant to glide through.
                let wings = self.courses.iter().flat_map(|c| c.path.windows(2)).filter(|w| w[1].leg == Leg::Glide || w[0].leg == Leg::Glide);
                let crossed = wings.into_iter().any(|w| {
                    (0..=24).any(|k| {
                        let p = w[0].pos.lerp(w[1].pos, k as f32 / 24.0);
                        let t = ((p - a).dot(z - a) / (z - a).length_squared()).clamp(0.0, 1.0);
                        p.distance(a.lerp(z, t)) < 8.0
                    })
                });
                if crossed {
                    continue;
                }
                let hang = Vec3::Y * (crate::movement::ZIP_HANG + 0.1);
                let line = z - a;
                let wide = crate::world::Capsule { radius: 0.6, height: 2.2 };
                if world.cast_capsule(wide, a - hang, line.normalize(), line.length() - 1.0).is_none()
                    && !world.overlaps(STAND, a - hang)
                {
                    best = Some((score, i, a, z));
                }
            }
            let Some((_, i, a, z)) = best else { continue };
            count += 1;
            self.zips.push(Zipline { a, b: z });
            let d = Vec2::new(z.x - a.x, z.z - a.z).normalize();
            let side = Vec3::new(-d.y, 0.0, d.x) * 1.15;
            let end_roof = self.buildings[i].roof;
            for (top, ground) in [(a, p.y), (z, end_roof)] {
                for s in [side, -side] {
                    self.cable(Vec3::new(top.x, ground, top.z) + s, top + s, 0.07, Surface::RunnerYellow);
                }
                self.cable(top + side + Vec3::Y * 0.06, top - side + Vec3::Y * 0.06, 0.08, Surface::RunnerYellow);
            }
            let v = |p: Vec3| Vec2::new(p.x, p.z);
            let land = v(z) + d * 6.0;
            self.lanes[i].push(Lane { a: v(z) - d * 24.0, b: land, w: 2.0 });
            let slim = owner == self.site || self.looks.get(owner).is_some_and(|l| l.surface == Surface::Crates);
            let back = if slim { Vec3::new(p.x, p.y, p.z) - Vec3::new(d.x, 0.0, d.y) * 0.8 } else { Vec3::new(a.x - d.x * 2.6, p.y, a.z - d.y * 2.6) };
            let path = vec![
                Waypoint::new(back, Leg::Run),
                Waypoint::new(Vec3::new(a.x, p.y, a.z), Leg::Zip),
                Waypoint::new(Vec3::new(z.x + d.x * 3.0, end_roof, z.z + d.y * 3.0), Leg::Land),
            ];
            if owner != usize::MAX {
                self.lanes[owner].push(Lane { a: v(back), b: v(a), w: 1.6 });
                self.link(LinkKind::Zipline, owner, i, path);
            }
        }
    }

    /// One way back up from the street per block.
    fn street_pads(&mut self) {
        let world = BoxWorld::new(&self.solids);
        for i in 0..BLOCKS {
            for j in 0..BLOCKS {
                let c = block_center(i, j);
                let ids: Vec<usize> = (0..self.buildings.len()).filter(|&b| self.buildings[b].block == (i, j) && b != self.spire).collect();
                'found: for &b in &ids {
                    for side in 0..4 {
                        let bl = &self.buildings[b];
                        let f = Face::of(bl.center(), (bl.max - bl.min) * 0.5, side);
                        // Only faces on the block's outer edge.
                        if (f.o - c).dot(f.n) < 36.0 && bl.district != District::Spire {
                            continue;
                        }
                        if bl.district == District::Spire && f.o.dot(f.n) < 80.0 {
                            continue;
                        }
                        let roof = bl.roof;
                        if roof > 54.0 {
                            continue;
                        }
                        for s in [-(f.half - 2.6), f.half - 2.6] {
                            // Exterior vertical steel lattice Truss climbing cleanly from pavement to roof.
                            let to = f.at(s, -2.9, roof);
                            let base = f.at(s, 0.05, 0.18);
                            let shaft_clear = world.cast_capsule(STAND, base + Vec3::new(f.n.x, 0.0, f.n.y) * 0.45 + Vec3::Y * 0.3, Vec3::Y, (roof - 0.5).max(0.5)).is_none();
                            let free = shaft_clear
                                && !world.overlaps(STAND, to + Vec3::Y * 0.5)
                                && self.trusses.iter().all(|t| t.base.distance(base) > 4.0);
                            if !free {
                                continue;
                            }
                            self.trusses.push(crate::world::Truss {
                                base,
                                height: (roof - 0.18 + 0.15).max(3.0),
                                normal: Vec3::new(f.n.x, 0.0, f.n.y),
                                half_width: 0.56,
                                pipe: false,
                            });
                            let p = Vec2::new(to.x, to.z);
                            self.lanes[b].push(Lane { a: p, b: p, w: 3.4 });
                            let door = if side % 2 == 0 { to.z } else { to.x };
                            self.doors[b].push((side, door, 2.2));
                            let path = vec![
                                Waypoint::new(f.at(s - s.signum() * 3.0, 2.0, 0.18), Leg::Run),
                                Waypoint::new(f.at(s, 0.85, 0.18), Leg::Run),
                                Waypoint::new(to, Leg::Truss),
                            ];
                            self.link(LinkKind::Climb, b, b, path);
                            break 'found;
                        }
                    }
                }
            }
        }
    }

    /// Hide stash bags where only movement gets you. Every one sits at the end of a
    /// line the generator already promises can be done.
    fn hide_stashes(&mut self) {
        let world = BoxWorld::new(&self.solids);
        let mut r = self.rng(0, 0, 88);
        let mut out: Vec<Stash> = Vec::new();
        let hide = |out: &mut Vec<Stash>, near: Vec3, rarity: Rarity, apart: f32, r: &mut Rng| {
            for _ in 0..12 {
                let p = near + Vec3::new(r.range(-1.0, 1.0), 0.0, r.range(-1.0, 1.0)) * 1.6;
                let Some(h) = world.cast_ray(p + Vec3::Y * 1.2, Vec3::NEG_Y, 2.0) else { continue };
                let at = p + Vec3::Y * (1.2 - h.dist);
                let level = h.normal.y > 0.95 && (at.y - near.y).abs() < 0.6;
                if level && !world.overlaps(STAND, at + Vec3::Y * 0.05) && out.iter().all(|s| s.pos.distance(at) > apart) {
                    out.push(Stash { pos: at, rarity });
                    return true;
                }
            }
            false
        };
        // Epic: the crown, each Spire stage, and the end of the alley.
        let top = Vec3::new(0.0, super::spire::CROWN, -4.6);
        hide(&mut out, top, Rarity::Epic, 6.0, &mut r);
        for (_, climb) in self.spire_climbs.clone() {
            hide(&mut out, climb.last().expect("climbs have steps").pos, Rarity::Epic, 6.0, &mut r);
        }
        // Rare: tops of downtown towers and the far ends of crane booms.
        let mut rare: Vec<Vec3> = self
            .links
            .iter()
            .filter(|l| l.from == l.to && matches!(l.kind, LinkKind::Scaffold | LinkKind::Chimney))
            .map(|l| l.path.last().expect("paths have steps").pos)
            .chain(self.links.iter().filter(|l| l.kind == LinkKind::Crane).map(|l| l.path[2].pos))
            .filter(|p| p.y > 40.0)
            .collect();
        // Common: ordinary roofs off the main line.
        let mut common: Vec<Vec3> = self
            .links
            .iter()
            .filter(|l| l.from != l.to && matches!(l.kind, LinkKind::Climb | LinkKind::Scaffold | LinkKind::Wallrun | LinkKind::Zipline))
            .map(|l| l.path.last().expect("paths have steps").pos)
            .collect();
        for (from, rarity, count, apart) in [(&mut rare, Rarity::Rare, 40, 55.0), (&mut common, Rarity::Common, 90, 70.0)] {
            let mut left = count;
            while left > 0 && !from.is_empty() {
                let p = from.swap_remove(r.below(from.len()));
                if hide(&mut out, p, rarity, apart, &mut r) {
                    left -= 1;
                }
            }
        }
        self.stashes = out;
    }
}

pub fn generate(seed: u64) -> City {
    let mut g = Gen::empty(seed);
    g.blocks();
    g.alley();
    g.reserve_sets();
    g.connect_all();
    g.fire_escapes();
    for (b, stages) in g.tower_stages.clone() {
        g.tower_climbs(b, &stages);
    }
    g.harbour_cranes();
    g.spire_tower();
    g.megatower();
    g.courses();
    g.legacy_tall_towers();
    g.school();
    g.street_pads();
    g.long_lines();
    g.cable_courses();
    g.choose_houses();
    g.furnish();
    g.hide_stashes();
    g.backdrop();
    g.silhouettes();
    g.neon();
    g.extras();
    g.street_trees();
    g.street_life();
    g.roof_plant();
    g.place_trusses();
    g.go_inside();
    g.courses.sort_by_key(|c| c.level);
    g.spawns.sort_by_key(|s| District::ALL.iter().position(|d| *d == s.district));
    let mut city = City {
        seed,
        mode: crate::GameMode::Legacy,
        is_lava_map: false,
        lava_summit: None,
        fans: g.fans.clone(),
        trams: Vec::new(),
        trees: g.trees,
        stashes: g.stashes,
        features: Features::new(g.pads, g.mats, g.zips).with_anchors(g.anchors).with_doors(g.way_doors).with_trusses(g.trusses).with_fans(g.fans),
        solids: g.solids,
        buildings: g.buildings,
        links: g.links,
        courses: g.courses,
        races: g.races,
        missions: g.missions,
        stages: g.stages,
        spawns: g.spawns,
        interiors: g.interiors,
    };
    let starter = city.spawn(District::Starter);
    let check_world = city.world();
    super::place_starter_glass(&mut city.solids, &mut city.features.doors, starter, &city.courses, &city.links, &check_world);
    city
}
