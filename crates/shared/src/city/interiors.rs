//! Houses one can go into. Some three dozen blocks of the city are hollow: walls with
//! windows and doors in place of a solid block, floors with stairs between them, a lobby, an
//! atrium where there is room, and a shaft from the lobby up to a stairhead on the roof.
//! Neighbours are joined by glass bridges.
//!
//! All of it comes last, from random streams of its own, so nothing outdoors depends on it.
//! From outside a house keeps the look and the walls it always had: whatever closes an
//! opening is flush with the facade.

use super::extras::DOOR;
use super::r#gen::Gen;
use super::pieces::Face;
use super::{Building, District, block_center};
use crate::bot::{Leg, Waypoint};
use crate::rng::Rng;
use crate::world::{BoxWorld, CLOTHS, Capsule, CollisionWorld, Door, DoorKind, PAINTS, Part, Role, Solid, Surface};
use glam::{Quat, Vec2, Vec2Swizzles, Vec3, Vec3Swizzles};
use std::collections::HashMap;

/// Thickness of outer walls, of floors, and of the roof.
const WALL: f32 = 0.35;
const SLAB: f32 = 0.30;
const TOP: f32 = 0.55;
/// The pavement, on which every ground floor lies.
pub const STREET: f32 = 0.18;
/// Height of a lobby, and about what other floors have.
const LOBBY: f32 = 6.2;
const STOREY: f32 = 5.2;
/// The stairs: how wide, and how much further than high.
const STAIR: f32 = 1.9;
const RUN: f32 = 1.35;
/// Inner half size of a shaft, along and across the stairhead above it.
const SHAFT: Vec2 = Vec2::new(1.30, DOOR.x + 0.08);
/// Depth of the ledges in a shaft: as much as it takes to pull oneself onto one.
const LEDGE: f32 = 0.88;
/// Houses there should be, by district in the order of [`District::ALL`].
const WANTED: [usize; 6] = [10, 9, 7, 4, 9, 5];

/// What a floor is used for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Rooms {
    Lobby,
    Office,
    Parking,
    Arcade,
    Store,
    /// Two long walls and no floor between them.
    Corridor,
}

/// A light on a ceiling.
#[derive(Clone, Copy, Debug)]
pub struct Lamp {
    pub pos: Vec3,
    /// 0 warm to 1 cool.
    pub cool: f32,
    /// How far it reaches, metres.
    pub reach: f32,
}

#[derive(Clone, Debug)]
pub struct Interior {
    pub building: usize,
    /// Which of the solids is the house as one block.
    pub hull: usize,
    pub min: Vec3,
    pub max: Vec3,
    /// Height of each floor, and what it is.
    pub floors: Vec<(f32, Rooms)>,
    pub lamps: Vec<Lamp>,
    /// Numbers of the doors that lead in from the street, and of the panes high up.
    pub entries: Vec<usize>,
    pub panes: Vec<usize>,
    /// Middle of the shaft, and whether there is an atrium.
    pub shaft: Vec2,
    pub atrium: Option<(Vec2, Vec2)>,
    /// Ways through it that a runner can do: up the stairs, up the shaft, over a bridge.
    pub routes: Vec<Vec<Waypoint>>,
    /// The house at the other end of a glass bridge.
    pub joined: Option<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Rect {
    lo: Vec2,
    hi: Vec2,
}

impl Rect {
    fn new(a: Vec2, b: Vec2) -> Self {
        Self { lo: a.min(b), hi: a.max(b) }
    }
    fn around(c: Vec2, half: Vec2) -> Self {
        Self { lo: c - half, hi: c + half }
    }
    fn grown(self, by: f32) -> Self {
        Self { lo: self.lo - by, hi: self.hi + by }
    }
    fn center(self) -> Vec2 {
        (self.lo + self.hi) * 0.5
    }
    fn half(self) -> Vec2 {
        (self.hi - self.lo) * 0.5
    }
    fn meets(self, o: Self) -> bool {
        self.lo.cmplt(o.hi).all() && self.hi.cmpgt(o.lo).all()
    }
    fn holds(self, p: Vec2) -> bool {
        p.cmpgt(self.lo).all() && p.cmplt(self.hi).all()
    }
    fn within(self, o: Self) -> bool {
        self.lo.cmpge(o.lo).all() && self.hi.cmple(o.hi).all()
    }
}

/// What is left of a rectangle with holes in it, in as few rectangles as rows allow.
fn without(whole: Rect, holes: &[Rect]) -> Vec<Rect> {
    let cuts = |k: usize| {
        let mut v = vec![whole.lo[k], whole.hi[k]];
        v.extend(holes.iter().flat_map(|h| [h.lo[k], h.hi[k]]).filter(|x| (whole.lo[k] + 1e-3..whole.hi[k] - 1e-3).contains(x)));
        v.sort_by(f32::total_cmp);
        v.dedup_by(|a, b| (*a - *b).abs() < 1e-3);
        v
    };
    let (xs, ys) = (cuts(0), cuts(1));
    let mut rows: Vec<Vec<(f32, f32)>> = Vec::new();
    for y in ys.windows(2) {
        let mut row: Vec<(f32, f32)> = Vec::new();
        for x in xs.windows(2) {
            let m = Vec2::new((x[0] + x[1]) * 0.5, (y[0] + y[1]) * 0.5);
            if holes.iter().any(|h| h.holds(m)) {
                continue;
            }
            match row.last_mut() {
                Some(l) if (l.1 - x[0]).abs() < 1e-3 => l.1 = x[1],
                _ => row.push((x[0], x[1])),
            }
        }
        rows.push(row);
    }
    // Rows that are alike become one.
    let mut out: Vec<Rect> = Vec::new();
    let mut from = 0;
    for k in 1..=rows.len() {
        if k == rows.len() || rows[k] != rows[from] {
            out.extend(rows[from].iter().map(|x| Rect::new(Vec2::new(x.0, ys[from]), Vec2::new(x.1, ys[k]))));
            from = k;
        }
    }
    out
}

/// A hole in an outer wall, along it and up, and what fills it.
#[derive(Clone, Copy, Debug)]
struct Opening {
    s: [f32; 2],
    y: [f32; 2],
    fill: Fill,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Fill {
    /// Fixed glass, in bays.
    Glass,
    Entry,
    Pane,
    Bridge,
}

/// One floor being furnished: where there is room.
struct Floor {
    y: f32,
    high: f32,
    inner: Rect,
    taken: Vec<Rect>,
    /// Where there is no ceiling, but a way on up.
    open: Vec<Rect>,
}

impl Floor {
    fn free(&self, r: Rect) -> bool {
        r.within(self.inner.grown(-0.25)) && !self.taken.iter().any(|t| t.meets(r))
    }

    /// One for so many square metres.
    fn share(&self, each: f32) -> usize {
        let s = self.inner.hi - self.inner.lo;
        (s.x * s.y / each).round().max(1.0) as usize
    }

    /// Somewhere for a thing of this half size, with room to walk round it.
    fn spot(&mut self, rng: &mut Rng, half: Vec2, round: f32) -> Option<Vec2> {
        let room = self.inner.grown(-0.3);
        let (lo, hi) = (room.lo + half, room.hi - half);
        if lo.cmpge(hi).any() {
            return None;
        }
        (0..40).map(|_| Vec2::new(rng.range(lo.x, hi.x), rng.range(lo.y, hi.y))).find(|p| self.free(Rect::around(*p, half + round))).inspect(|p| {
            self.taken.push(Rect::around(*p, half + round * 0.5));
        })
    }
}

fn paint(k: usize) -> f32 {
    (k as f32 + 0.5) / PAINTS as f32
}

fn cloth(k: usize) -> f32 {
    (k as f32 + 0.5) / CLOTHS as f32
}

/// The house being built: what is put into it goes here first.
struct House {
    k: u16,
    shell: Vec<Solid>,
    inside: Vec<Solid>,
}

impl House {
    fn wall(&mut self, s: Solid) {
        self.shell.push(Solid { part: Part::Shell(self.k), ..s });
    }
    fn put(&mut self, s: Solid) {
        self.inside.push(Solid { part: Part::Inside(self.k), ..s });
    }
    fn slab(&mut self, r: Rect, y: [f32; 2], s: Surface, role: Role, tint: f32) {
        self.wall(Solid::from_min_max(Vec3::new(r.lo.x, y[0], r.lo.y), Vec3::new(r.hi.x, y[1], r.hi.y), s, role).tinted(tint));
    }
    fn block(&mut self, r: Rect, y: [f32; 2], s: Surface, role: Role, tint: f32) {
        self.put(Solid::from_min_max(Vec3::new(r.lo.x, y[0], r.lo.y), Vec3::new(r.hi.x, y[1], r.hi.y), s, role).tinted(tint));
    }
    /// A round or square bar from one point to another.
    fn bar(&mut self, p: Vec3, q: Vec3, r: f32, s: Surface, role: Role) {
        let d = q - p;
        self.put(Solid::cylinder((p + q) * 0.5, r, d.length() * 0.5, s, role).rotated(Quat::from_rotation_arc(Vec3::Y, d.normalize())));
    }
}

impl Gen {
    /// Room on a roof for a stairhead: its middle, and whether it runs along z. Off every
    /// line, with a way round it, and not against a tower.
    fn head_spot(&self, b: usize, near: &[(Vec3, Vec3)]) -> Option<(Vec2, bool)> {
        let bl = &self.buildings[b];
        let mut r = self.rng(b as i64, 0, 119);
        let own: Vec<Rect> = near.iter().filter(|(lo, hi)| hi.y > bl.roof + 0.05 && lo.y < bl.roof + 4.0).map(|(lo, hi)| Rect::new(lo.xz(), hi.xz())).collect();
        let roof = Rect { lo: bl.min, hi: bl.max };
        (0..500).find_map(|_| {
            let turn = r.chance(0.5);
            let half = Vec2::new(2.45, 1.50);
            let half = if turn { half.yx() } else { half };
            let p = Vec2::new(r.range(bl.min.x, bl.max.x), r.range(bl.min.y, bl.max.y));
            let me = Rect::around(p, half);
            // The door opens this way, and wants floor before it.
            let porch = Rect::around(p + if turn { Vec2::Y } else { Vec2::X } * 3.4, Vec2::splat(1.0));
            let ok = me.grown(1.0).within(roof)
                && porch.within(roof)
                && bl.tower.is_none_or(|t| {
                    let tower = Rect::around(bl.center(), Vec2::splat(t + 0.9));
                    !tower.meets(me) && !tower.grown(-0.7).meets(porch)
                })
                && own.iter().all(|o| !o.grown(0.7).meets(me) && !o.meets(porch))
                && self.lanes[b].iter().all(|l| {
                    [Vec2::ZERO, Vec2::X, Vec2::Y, Vec2::ONE].iter().all(|c| l.distance(me.lo + (me.hi - me.lo) * *c) > l.w + 0.3) && l.distance(p) > l.w + 1.6
                })
                && self.spawns.iter().all(|s| s.pos.xz().distance(p) > 7.0)
                && self.courses.iter().chain(&self.races).flat_map(|c| &c.gates).all(|g| g.xz().distance(p) > 6.0)
                && self.missions.iter().all(|m| m.start.xz().distance(p) > 6.0);
            ok.then_some((p, turn))
        })
    }

    /// Which houses are to be gone into. Before the roofs are furnished, for each of them
    /// needs a stairhead up there.
    pub fn choose_houses(&mut self) {
        let mut r = self.rng(0, 0, 120);
        // What stands on each roof already.
        let mut on: HashMap<usize, Vec<(Vec3, Vec3)>> = HashMap::new();
        let mut by: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        let cell = |v: f32| (v / 40.0).floor() as i32;
        for (i, b) in self.buildings.iter().enumerate() {
            for x in cell(b.min.x)..=cell(b.max.x) {
                for z in cell(b.min.y)..=cell(b.max.y) {
                    by.entry((x, z)).or_default().push(i);
                }
            }
        }
        for (lo, hi) in self.solids.iter().filter(|s| s.collides() && s.role != Role::Ground).map(Solid::aabb) {
            for i in by.get(&(cell((lo.x + hi.x) * 0.5), cell((lo.z + hi.z) * 0.5))).into_iter().flatten() {
                on.entry(*i).or_default().push((lo, hi));
            }
        }
        let mut spots: HashMap<usize, Option<(Vec2, bool)>> = HashMap::new();
        let fit = |g: &Gen, b: usize| {
            let bl = &g.buildings[b];
            let size = bl.max - bl.min;
            size.min_element() > 20.0 && size.max_element() < 60.0 && (15.0..62.0).contains(&bl.roof) && g.looks[b].surface != Surface::Crates && b != g.spire && b != g.site
        };
        let mut picked: Vec<usize> = Vec::new();
        let mut spot_of = |g: &Gen, b: usize| *spots.entry(b).or_insert_with(|| g.head_spot(b, on.get(&b).map_or(&[], |v| v)));
        let world_check = BoxWorld::new(&self.solids);
        for (d, want) in District::ALL.into_iter().zip(WANTED) {
            let mut n = 0;
            // Guarantee at least 3 unmistakable enterable buildings directly bordering
            // Starter Plaza spawn (within 25-60 m of spawn) while preserving all other
            // districts' exact V7 placement and crossings.
            if d == District::Starter
                && let Some(sp) = self.spawns.iter().find(|s| s.district == District::Starter).map(|s| s.pos.xz())
            {
                let mut nearby: Vec<(f32, usize)> = (0..self.buildings.len())
                    .filter(|b| self.buildings[*b].district == d && fit(self, *b))
                    .map(|b| (self.buildings[b].center().distance(sp), b))
                    .filter(|(dist, _)| *dist >= 16.0 && *dist <= 62.0)
                    .collect();
                nearby.sort_by(|a, b| a.0.total_cmp(&b.0));
                for (_, b) in nearby {
                    if n >= 4 || n >= want {
                        break;
                    }
                    if picked.contains(&b) {
                        continue;
                    }
                    let Some((p, turn)) = spot_of(self, b) else { continue };
                    if self.plan(b, p, turn, &world_check).is_some() {
                        picked.push(b);
                        n += 1;
                    }
                }
            }
            let mut all: Vec<(f32, usize)> = (0..self.buildings.len()).filter(|b| self.buildings[*b].district == d && fit(self, *b)).map(|b| (r.f(), b)).collect();
            all.sort_by(|a, b| a.0.total_cmp(&b.0));
            // Spread out first, then wherever there is one.
            for apart in [150.0f32, 90.0, 45.0] {
                for (_, b) in &all {
                    let c = self.buildings[*b].center();
                    if n < want && !picked.contains(b) && picked.iter().all(|o| self.buildings[*o].center().distance(c) > apart) && spot_of(self, *b).is_some() {
                        picked.push(*b);
                        n += 1;
                        // Every other one with its neighbour across the lane, to be joined.
                        let near = |o: &usize| {
                            let (p, q) = (&self.buildings[*b], &self.buildings[*o]);
                            o != b && fit(self, *o) && !picked.contains(o) && facing(p, q).is_some()
                        };
                        if n < want
                            && r.chance(0.6)
                            && let Some(o) = (0..self.buildings.len()).filter(near).min_by_key(|o| (self.buildings[*o].center().distance(c) * 100.0) as i32)
                            && self.buildings[o].district == d
                            && spot_of(self, o).is_some()
                        {
                            picked.push(o);
                            n += 1;
                        }
                    }
                }
            }
        }
        for b in picked {
            let (p, turn) = spots[&b].expect("only those with room were picked");
            // Nothing else is put there.
            let along = if turn { Vec2::Y } else { Vec2::X };
            self.lanes[b].push(super::r#gen::Lane { a: p - along * 1.4, b: p + along * 3.6, w: 2.0 });
            self.heads.push((b, p, turn));
        }
    }

    /// Hollow them out.
    pub fn go_inside(&mut self) {
        // What is out there already, and must not be cut off from below.
        let world = BoxWorld::new(&self.solids);
        let plans: Vec<Plan> = self.heads.clone().into_iter().filter_map(|(b, p, turn)| self.plan(b, p, turn, &world)).collect();
        let mut plans = plans;
        self.bridges(&mut plans, &world);
        let mut cuts = vec![];
        for (k, plan) in plans.iter().enumerate() {
            self.build(k, plan, &mut cuts);
        }
        // The other end of a bridge is known by its number among the houses.
        for k in 0..plans.len() {
            self.interiors[k].joined = plans[k].bridge.map(|b| b.to);
        }
        self.span(&plans, &mut cuts);
        self.make_room(&cuts);
    }

    /// Take away whatever small decoration of the city is in one of these places.
    fn make_room(&mut self, cuts: &[(Vec3, Vec3)]) {
        const CELL: f32 = 20.0;
        let cell = |v: f32| (v / CELL).floor() as i32;
        let mut by: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
        for (i, (a, z)) in cuts.iter().enumerate() {
            for x in cell(a.x)..=cell(z.x) {
                for y in cell(a.z)..=cell(z.z) {
                    by.entry((x, y)).or_default().push(i);
                }
            }
        }
        // Bands that go round a whole house are blocks as large as the house: from inside, a
        // ceiling half way up the wall.
        let hulls: Vec<(Vec3, Vec3)> = self.interiors.iter().map(|i| (i.min, i.max)).collect();
        self.solids.retain(|s| {
            if s.role != Role::Decor || s.part != Part::City {
                return true;
            }
            let (lo, hi) = s.aabb();
            if s.half.x > 7.0 && s.half.z > 7.0 && hulls.iter().any(|(a, z)| lo.x < a.x + 0.3 && lo.z < a.z + 0.3 && hi.x > z.x - 0.3 && hi.z > z.z - 0.3 && lo.y < z.y - 0.2) {
                return false;
            }
            if s.half.max_element() > 14.0 {
                return true;
            }
            // A band round a whole house stays: what is cut out of it is glass anyway.
            let small = (hi - lo).xz().min_element() < 9.0;
            !small || !(cell(lo.x)..=cell(hi.x)).any(|x| (cell(lo.z)..=cell(hi.z)).any(|y| by.get(&(x, y)).is_some_and(|v| v.iter().any(|i| lo.cmplt(cuts[*i].1).all() && hi.cmpgt(cuts[*i].0).all()))))
        });
        // The blocks have moved up in the list.
        for (at, s) in self.solids.iter().enumerate() {
            if let Part::Hull(k) = s.part {
                self.interiors[k as usize].hull = at;
            }
        }
    }

    fn plan(&self, b: usize, p: Vec2, turn: bool, world: &BoxWorld) -> Option<Plan> {
        let bl = self.buildings[b].clone();
        let mut r = self.rng(b as i64, 0, 121);
        let outer = Rect { lo: bl.min, hi: bl.max };
        let inner = outer.grown(-WALL);
        // Floors.
        let top = bl.roof - TOP;
        let n = ((top - STREET - LOBBY) / STOREY).round().max(1.0);
        let step = (top - STREET - LOBBY) / n;
        let mut floors = vec![(STREET, Rooms::Lobby)];
        let uses: &[Rooms] = match bl.district {
            District::Starter => &[Rooms::Office, Rooms::Store, Rooms::Corridor],
            District::Downtown | District::Spire => &[Rooms::Office, Rooms::Office, Rooms::Corridor, Rooms::Office, Rooms::Parking],
            District::Industrial => &[Rooms::Store, Rooms::Parking, Rooms::Corridor, Rooms::Store],
            District::Midtown => &[Rooms::Arcade, Rooms::Office, Rooms::Corridor, Rooms::Arcade],
            District::Construction => &[Rooms::Parking, Rooms::Corridor, Rooms::Parking, Rooms::Store],
        };
        let first = r.below(uses.len());
        for k in 0..n as usize {
            floors.push((STREET + LOBBY + step * k as f32, uses[(first + k) % uses.len()]));
        }
        let shaft = Rect::around(p, if turn { SHAFT.yx() } else { SHAFT });
        // Stairs along the long side of the house, on the side away from the shaft.
        let size = inner.hi - inner.lo;
        let along = if size.x >= size.y { 0 } else { 1 };
        let across = 1 - along;
        let low = p[across] > inner.center()[across];
        let run = floors.windows(2).map(|w| (w[1].0 - w[0].0) * RUN).fold(0.0, f32::max);
        if size[along] < run + 4.4 {
            return None;
        }
        let mid = inner.center()[along] + r.range(-1.0, 1.0) * ((size[along] - run) * 0.5 - 2.2).max(0.0);
        let from = mid - run * 0.5;
        let strip = |k: usize| {
            let off = 0.12 + k as f32 * (STAIR + 0.16);
            let (a, z) = if low { (inner.lo[across] + off, inner.lo[across] + off + STAIR) } else { (inner.hi[across] - off - STAIR, inner.hi[across] - off) };
            let (mut lo, mut hi) = (Vec2::ZERO, Vec2::ZERO);
            (lo[along], hi[along], lo[across], hi[across]) = (from, from + run, a, z);
            Rect { lo, hi }
        };
        let stairs = [strip(0), strip(1)];
        if stairs.iter().any(|s| s.grown(1.3).meets(shaft)) {
            return None;
        }
        // An atrium where it leaves room to walk round it.
        let atrium = [Vec2::new(4.6, 3.6), Vec2::new(4.0, 3.0), Vec2::new(3.2, 2.6)].into_iter().find_map(|h| {
            let h = if along == 0 { h } else { h.yx() };
            (0..60).find_map(|_| {
                let room = inner.grown(-3.0);
                let (lo, hi) = (room.lo + h, room.hi - h);
                if lo.cmpge(hi).any() {
                    return None;
                }
                let a = Rect::around(Vec2::new(r.range(lo.x, hi.x), r.range(lo.y, hi.y)), h);
                (!a.grown(1.9).meets(shaft) && !stairs.iter().any(|s| s.grown(1.7).meets(a))).then_some(a)
            })
        });
        // The way in: from the street, wherever nothing stands before it.
        let c = block_center(bl.block.0, bl.block.1);
        let mut walls: [Vec<Opening>; 4] = Default::default();
        let mut entries = 0;
        let first = r.below(4);
        let mut sides: Vec<usize> = (0..4).map(|k| (first + k) % 4).collect();
        let face = |side: usize| Face::of(outer.center(), outer.half(), side);
        let starter_sp = (bl.district == District::Starter)
            .then(|| self.spawns.iter().find(|s| s.district == District::Starter).map(|s| s.pos.xz()))
            .flatten()
            .filter(|sp| bl.center().distance(*sp) < 70.0);
        sides.sort_by_key(|s| {
            let f = face(*s);
            let toward_spawn = starter_sp.is_some_and(|sp| (sp - f.o).normalize_or_zero().dot(f.n) > 0.35);
            let outer_street = (f.o - c).dot(f.n) >= 34.0;
            (!toward_spawn as u8) * 2 + (!outer_street as u8)
        });
        for side in sides.iter().copied() {
            let f = face(side);
            let half = 1.7;
            let spot = (0..40).map(|_| r.range(-f.half + 3.2, f.half - 3.2)).find(|s| {
                let clear = |d: f32| !world.overlaps(Capsule { radius: 1.35, height: 2.8 }, f.at(*s, d, STREET + 0.05));
                let step = f.at(*s, -2.0, 0.0).xz();
                // Not onto the stairs or against the shaft.
                clear(1.45) && clear(3.0) && !shaft.grown(2.2).holds(step) && !stairs.iter().any(|t| t.grown(1.0).holds(step)) && self.pads.iter().all(|p| p.pos.y > 8.0 || p.pos.distance(f.at(*s, 2.0, 0.2)) > 3.6)
            });
            let Some(s) = spot.filter(|_| entries < 2) else { continue };
            entries += 1;
            walls[side].push(Opening { s: [s - half, s + half], y: [STREET, STREET + 2.9], fill: Fill::Entry });
        }
        if entries == 0 {
            return None;
        }
        let plan = Plan { b, bl, inner, outer, floors, top, shaft, turn, stairs, along, atrium, walls: Default::default(), bridge: None };
        let floors = &plan.floors;
        // What a corridor takes up, walls and run-ups and all.
        let pits: Vec<Option<Rect>> = (0..floors.len()).map(|n| plan.pit(n).map(|p| p.0.grown(1.5))).collect();
        let mut exits: Vec<usize> = vec![];
        // Glass: tall in the lobby, bands above. Only where no scaffold or stair hangs on the
        // wall outside.
        let free = |f: &Face, s: [f32; 2], y: [f32; 2], out: f32| {
            let m = f.at((s[0] + s[1]) * 0.5, out * 0.5 + 0.1, (y[0] + y[1]) * 0.5);
            let n = ((s[1] - s[0]) / 0.6).ceil() as i32;
            let _ = m;
            (0..=n).all(|k| !world.overlaps(Capsule { radius: 0.3, height: (y[1] - y[0]).max(0.8) }, f.at(s[0] + (s[1] - s[0]) * k as f32 / n as f32, 0.40, y[0])))
                && (0..=n).all(|k| world.cast_ray(f.at(s[0] + (s[1] - s[0]) * k as f32 / n as f32, 0.05, (y[0] + y[1]) * 0.5), Vec3::new(f.n.x, 0.0, f.n.y), out).is_none())
        };
        for (side, wall) in walls.iter_mut().enumerate() {
            let f = face(side);
            // Bays of two windows, as the facade is laid out.
            let cells = (f.half * 2.0 / 3.2).round().max(1.0);
            let bay = f.half * 2.0 / cells;
            for (k, w) in floors.iter().enumerate() {
                let ceiling = floors.get(k + 1).map_or(top, |n| n.0 - SLAB);
                let (y0, y1) = if k == 0 { (STREET + 0.45, STREET + 4.6) } else { (w.0 + 0.95, (w.0 + 3.7).min(ceiling - 0.5)) };
                let mut i = 1.0;
                while i + 2.0 <= cells - 1.0 {
                    let s = [-f.half + i * bay + 0.25, -f.half + (i + 2.0) * bay - 0.25];
                    let near = wall.iter().any(|o| o.s[0] < s[1] + 0.5 && o.s[1] > s[0] - 0.5 && o.y[0] < y1 && o.y[1] > y0);
                    let share = if k == 0 { 0.92 } else { 0.62 };
                    let inside = Rect::new(f.at(s[0], -WALL - 0.6, 0.0).xz(), f.at(s[1], -WALL, 0.0).xz());
                    let blocked = shaft.grown(0.3).meets(inside);
                    if r.chance(share) && !near && !blocked && free(&f, s, [y0, y1], 0.7) {
                        // On some floors one of them goes down to the floor and gives way.
                        let way = Rect::new(f.at(s[0] + 1.2, -WALL - 4.4, 0.0).xz(), f.at(s[1] - 1.2, -WALL, 0.0).xz());
                        let open = way.within(outer) && !shaft.grown(0.4).meets(way) && !stairs.iter().any(|t| t.grown(0.3).meets(way)) && !atrium.is_some_and(|a| a.grown(0.2).meets(way)) && !pits[k].is_some_and(|p| p.meets(way));
                        let out = Vec3::new(f.n.x, 0.0, f.n.y);
                        let air = [-0.9, 0.0, 0.9].iter().all(|d| world.cast_ray(f.at((s[0] + s[1]) * 0.5 + d, 0.05, w.0 + 1.0), out, 8.0).is_none());
                        let door = k > 0 && open && air && (r.chance(0.16) || exits.is_empty() && k + 1 >= floors.len().min(3)) && exits.len() < 4;
                        if door {
                            let m = (s[0] + s[1]) * 0.5;
                            wall.push(Opening { s: [m - 1.25, m + 1.25], y: [w.0, w.0 + 2.8], fill: Fill::Pane });
                            exits.push(k);
                        } else {
                            wall.push(Opening { s, y: [y0, y1], fill: Fill::Glass });
                        }
                    }
                    i += if r.chance(0.7) { 2.0 } else { 3.0 };
                }
            }
        }
        // At least one pane to go out through, or it is no house for this.
        if exits.is_empty() {
            return None;
        }
        Some(Plan { walls, ..plan })
    }

    /// Join neighbours by a glass bridge, wherever nothing is in between.
    fn bridges(&self, plans: &mut [Plan], world: &BoxWorld) {
        for i in 0..plans.len() {
            for j in i + 1..plans.len() {
                if plans[i].bridge.is_some() || plans[j].bridge.is_some() {
                    continue;
                }
                let Some((axis, lo, hi)) = facing(&plans[i].bl, &plans[j].bl) else { continue };
                // `p` is the lower one along that axis.
                let (p, q) = if plans[i].bl.max[axis] < plans[j].bl.min[axis] { (i, j) } else { (j, i) };
                let (u0, u1) = (plans[p].bl.max[axis], plans[q].bl.min[axis]);
                let mut found = None;
                'search: for (a, fa) in plans[p].floors.iter().enumerate().skip(1) {
                    for (z, fz) in plans[q].floors.iter().enumerate().skip(1) {
                        // Hardly a slope, over the cars, and well below whoever jumps across.
                        let (low, high) = (fa.0.min(fz.0), fa.0.max(fz.0));
                        if (fa.0 - fz.0).abs() > (u1 - u0) * 0.20 || low < 6.4 || high + 3.4 > plans[p].bl.roof.min(plans[q].bl.roof) - 3.0 {
                            continue;
                        }
                        for k in 0..13 {
                            let c = lo + 2.6 + (hi - lo - 5.2) * (k as f32 / 12.0);
                            let at = |u: f32, y: f32| if axis == 0 { Vec3::new(u, y, c) } else { Vec3::new(c, y, u) };
                            let way = at(u1, fz.0) - at(u0, fa.0);
                            let wide = Capsule { radius: 1.75, height: 3.6 };
                            // Nor may it hang where a pad throws people.
                            let (a0, a1) = (at(u0, low - 0.7) - 2.2, at(u1, high + 3.4) + 2.2);
                            let flown = |p: &crate::world::Pad| {
                                p.pos.distance(at((u0 + u1) * 0.5, p.pos.y)) < 60.0 && super::pieces::launch_arc(p.pos, p.launch, 0.0).iter().any(|q| q.cmpgt(a0).all() && (*q + Vec3::Y * 1.8).cmplt(a1 + Vec3::Y * 1.8).all())
                            };
                            let clear = world.cast_capsule(wide, at(u0, fa.0 - 0.1) + way.normalize() * 1.9, way.normalize(), (way.length() - 3.8).max(0.05)).is_none() && !self.pads.iter().any(flown);
                            // Into rooms, not onto stairs, shafts or an atrium's edge.
                            let door = |plan: &Plan, u: f32, inward: f32| {
                                let r = Rect::new(at(u, 0.0).xz(), at(u + inward * 3.0, 0.0).xz()).grown(1.4);
                                !plan.shaft.grown(0.4).meets(r) && !plan.stairs.iter().any(|s| s.meets(r)) && !plan.atrium.is_some_and(|a| a.meets(r)) && !plan.pit(plan.floors.iter().position(|f| f.0 == if std::ptr::eq(plan, &plans[p]) { fa.0 } else { fz.0 }).unwrap_or(0)).is_some_and(|p| p.0.grown(0.5).meets(r))
                            };
                            if clear && door(&plans[p], u0, -1.0) && door(&plans[q], u1, 1.0) {
                                found = Some((a, z, c));
                                break 'search;
                            }
                        }
                    }
                }
                let Some((a, z, c)) = found else { continue };
                for (plan, other, floor, side) in [(p, q, a, axis), (q, p, z, axis + 2)] {
                    let f = Face::of(plans[plan].outer.center(), plans[plan].outer.half(), side);
                    let at = if axis == 0 { Vec2::new(f.o.x, c) } else { Vec2::new(c, f.o.y) };
                    let s = (at - f.o).dot(f.t);
                    let y = plans[plan].floors[floor].0;
                    // Whatever window was there gives way to it.
                    plans[plan].walls[side].retain(|o| !(o.s[0] < s + 1.9 && o.s[1] > s - 1.9 && o.y[0] < y + 3.3 && o.y[1] > y - 0.5));
                    plans[plan].walls[side].push(Opening { s: [s - 1.4, s + 1.4], y: [y, y + 2.9], fill: Fill::Bridge });
                    plans[plan].bridge = Some(Bridge { to: other, floor, at: Vec3::new(at.x, y, at.y), first: plan == p });
                }
            }
        }
    }

    fn build(&mut self, k: usize, plan: &Plan, cuts: &mut Vec<(Vec3, Vec3)>) {
        let mut r = self.rng(plan.b as i64, 0, 122);
        let hull = self.hulls[plan.b];
        let whole = self.solids[hull];
        self.solids[hull].part = Part::Hull(k as u16);
        let (look, tint) = (whole.surface, whole.tint);
        let mut h = House { k: k as u16, shell: vec![], inside: vec![] };
        let bl = &plan.bl;
        let (mut entries, mut panes) = (vec![], vec![]);
        let wall_paint = match bl.district {
            District::Starter => [0, 2][r.below(2)],
            District::Downtown | District::Spire => [1, 0, 7][r.below(3)],
            District::Midtown => [3, 5, 1][r.below(3)],
            _ => [1, 4][r.below(2)],
        };
        // --- walls -------------------------------------------------------------------
        for side in 0..4 {
            let f = Face::of(plan.outer.center(), plan.outer.half(), side);
            // Two sides run the full length, the others fit between them.
            let end = if side % 2 == 0 { f.half } else { f.half - WALL };
            let face = Rect::new(Vec2::new(-end, 0.0), Vec2::new(end, plan.top));
            let holes: Vec<Rect> = plan.walls[side].iter().map(|o| Rect::new(Vec2::new(o.s[0], o.y[0]), Vec2::new(o.s[1], o.y[1]))).collect();
            for p in without(face, &holes) {
                h.wall(f.block([p.lo.x, p.hi.x], [-WALL, 0.0], [p.lo.y, p.hi.y], look, Role::Building).tinted(tint));
            }
            // Painted on the inside, floor by floor.
            for (n, w) in plan.floors.iter().enumerate() {
                let ceiling = plan.floors.get(n + 1).map_or(plan.top, |x| x.0 - SLAB);
                let room = Rect::new(Vec2::new(-f.half + WALL, w.0), Vec2::new(f.half - WALL, ceiling));
                let tone = if w.1 == Rooms::Parking || w.1 == Rooms::Store { 4 } else { wall_paint };
                for p in without(room, &holes) {
                    h.wall(f.block([p.lo.x, p.hi.x], [-WALL - 0.025, -WALL + 0.01], [p.lo.y, p.hi.y], Surface::Plaster, Role::Decor).tinted(paint(tone)));
                }
            }
            for o in &plan.walls[side] {
                self.fill(&mut h, &f, o, &mut entries, &mut panes);
            }
            // Shop windows and signs give way to real ones.
            cuts.extend(plan.walls[side].iter().map(|o| f.block([o.s[0] - 0.05, o.s[1] + 0.05], [0.001, if o.fill == Fill::Glass { 0.7 } else { 1.9 }], [o.y[0], o.y[1]], look, Role::Decor).aabb()));
        }
        // --- floors and the roof ---------------------------------------------------------
        let hatch = plan.shaft;
        for p in without(plan.outer, &[hatch]) {
            h.slab(p, [plan.top, bl.roof], look, Role::Building, tint);
        }
        let mut lamps = vec![];
        for (n, &(y, use_)) in plan.floors.iter().enumerate() {
            let last = n + 1 == plan.floors.len();
            let ceiling = if last { plan.top } else { plan.floors[n + 1].0 - SLAB };
            let holes = plan.holes(n);
            let (floor, tone) = match use_ {
                Rooms::Lobby => (Surface::Marble, r.f()),
                Rooms::Office => (Surface::Carpet, r.f()),
                Rooms::Arcade => (Surface::Marble, 0.1),
                Rooms::Store | Rooms::Corridor => (Surface::Wood, r.f()),
                Rooms::Parking => (Surface::Marble, 0.9),
            };
            if n > 0 {
                for p in without(plan.inner, &holes) {
                    h.slab(p, [y - SLAB, y - 0.014], Surface::Plaster, Role::Building, paint(1));
                    // What one walks on, without a joint to feel.
                    h.slab(p, [y - 0.014, y], floor, Role::Building, tone);
                }
            } else {
                h.slab(plan.inner.grown(WALL), [0.0, STREET + 0.004], floor, Role::Building, tone);
            }
            // The ceiling, and light on it.
            let over = if last { vec![hatch] } else { plan.holes(n + 1) };
            for p in without(plan.inner, &over) {
                h.slab(p, [ceiling - 0.02, ceiling + 0.004], Surface::Plaster, Role::Decor, paint(if use_ == Rooms::Parking { 1 } else { 0 }));
            }
            self.light(&mut h, plan, n, ceiling, &over, &mut lamps, &mut r);
            self.furnish_floor(&mut h, plan, n, ceiling, &mut r);
        }
        self.stairs(&mut h, plan);
        self.shaft(&mut h, plan, &mut lamps);
        if let Some(a) = plan.atrium {
            self.atrium(&mut h, plan, a, &mut r);
        }
        // --- ways through ------------------------------------------------------------------
        let routes = plan.routes(&entries.iter().map(|i| self.way_doors[*i]).collect::<Vec<_>>());
        self.solids.extend(h.shell);
        self.solids.extend(h.inside);
        self.interiors.push(Interior {
            building: plan.b,
            hull,
            min: Vec3::new(plan.outer.lo.x, 0.0, plan.outer.lo.y),
            max: Vec3::new(plan.outer.hi.x, bl.roof, plan.outer.hi.y),
            floors: plan.floors.clone(),
            lamps,
            entries,
            panes,
            shaft: plan.shaft.center(),
            atrium: plan.atrium.map(|a| (a.lo, a.hi)),
            routes,
            joined: None,
        });
    }

    /// Glass, doors and frames in an opening. The outermost of it is level with the wall.
    fn fill(&mut self, h: &mut House, f: &Face, o: &Opening, entries: &mut Vec<usize>, panes: &mut Vec<usize>) {
        let ([a, b], [y0, y1]) = (o.s, o.y);
        let dark = Surface::Metal;
        let frame = |h: &mut House, s: [f32; 2], y: [f32; 2], d: [f32; 2]| h.wall(f.block(s, d, y, dark, Role::Decor).tinted(0.12));
        match o.fill {
            Fill::Glass => {
                h.wall(f.block([a, b], [-0.05, 0.0], [y0, y1], Surface::Pane, Role::Building));
                let n = ((b - a) / 1.55).round().max(1.0) as i32;
                for k in 0..=n {
                    let s = a + (b - a) * k as f32 / n as f32;
                    let s = s.clamp(a + 0.03, b - 0.03);
                    frame(h, [s - 0.03, s + 0.03], [y0, y1], [-0.13, -0.002]);
                }
                for y in [y0 + 0.03, y1 - 0.03] {
                    frame(h, [a, b], [y - 0.03, y + 0.03], [-0.13, -0.002]);
                }
                if y1 - y0 > 3.4 {
                    frame(h, [a, b], [y0 + 2.42, y0 + 2.48], [-0.13, -0.002]);
                }
                // A sill to lean on.
                h.wall(f.block([a - 0.05, b + 0.05], [-WALL - 0.12, -WALL + 0.02], [y0 - 0.05, y0], Surface::Wood, Role::Decor).tinted(0.7));
            }
            Fill::Entry => {
                let m = (a + b) * 0.5;
                // Fixed panes on either side, and two leaves in the middle.
                for (s0, s1) in [(a, m - 1.15), (m + 1.15, b)] {
                    h.wall(f.block([s0, s1], [-0.05, 0.0], [y0, y1], Surface::Pane, Role::Building));
                }
                h.wall(f.block([m - 1.15, m + 1.15], [-0.05, 0.0], [y0 + 2.45, y1], Surface::Pane, Role::Building));
                for s in [a + 0.04, m - 1.19, m + 1.19, b - 0.04] {
                    frame(h, [s - 0.04, s + 0.04], [y0, y1], [-0.16, -0.002]);
                }
                for y in [y0 + 2.49, y1 - 0.04] {
                    frame(h, [a, b], [y - 0.04, y + 0.04], [-0.16, -0.002]);
                }
                // Bright, unmistakable architectural canopy with warm soffit lighting and
                // crisp cyan accent trim, plus lit side portal pilasters and welcome mat.
                h.wall(f.block([a - 0.55, b + 0.55], [0.0, 2.05], [y1 + 0.18, y1 + 0.36], dark, Role::Decor));
                h.wall(f.block([a - 0.55, b + 0.55], [2.02, 2.09], [y1 + 0.22, y1 + 0.32], Surface::NeonCyan, Role::Decor));
                h.wall(f.block([a - 0.30, b + 0.30], [0.18, 1.85], [y1 + 0.155, y1 + 0.18], Surface::Lamp, Role::Decor).tinted(0.22));
                for s in [a - 0.14, b + 0.14] {
                    h.wall(f.block([s - 0.05, s + 0.05], [0.0, 0.12], [STREET + 0.15, y1 + 0.18], Surface::Lamp, Role::Decor).tinted(0.25));
                }
                h.wall(f.block([a - 0.15, b + 0.15], [-WALL - 1.1, 1.45], [STREET + 0.005, STREET + 0.020], Surface::Carpet, Role::Decor).tinted(0.05));
                h.wall(f.block([a - 0.15, b + 0.15], [1.38, 1.46], [STREET + 0.006, STREET + 0.022], Surface::RunnerCyan, Role::Decor));
                entries.push(self.way_doors.len());
                self.way_doors.push(Door { pos: f.at(m, -0.035, STREET), normal: Vec3::new(f.n.x, 0.0, f.n.y), half_width: 1.15, height: 2.45, kind: DoorKind::Slide });
            }
            Fill::Pane => {
                for s in [a + 0.03, b - 0.03] {
                    frame(h, [s - 0.03, s + 0.03], [y0, y1], [-0.13, -0.002]);
                }
                frame(h, [a, b], [y1 - 0.06, y1], [-0.13, -0.002]);
                // A stripe on the floor and one over it say that this is a way out.
                h.wall(f.block([a, b], [-WALL - 0.7, -0.10], [y0 + 0.001, y0 + 0.012], Surface::RunnerOrange, Role::Decor));
                h.wall(f.block([a + 0.4, b - 0.4], [-WALL - 0.06, -WALL], [y1 + 0.10, y1 + 0.26], Surface::NeonGreen, Role::Decor));
                panes.push(self.way_doors.len());
                self.way_doors.push(Door { pos: f.at((a + b) * 0.5, -0.035, y0), normal: Vec3::new(f.n.x, 0.0, f.n.y), half_width: (b - a) * 0.5, height: y1 - y0, kind: DoorKind::Pane });
            }
            Fill::Bridge => {
                for s in [a + 0.05, b - 0.05] {
                    h.wall(f.block([s - 0.05, s + 0.05], [-WALL - 0.03, 0.0], [y0, y1], dark, Role::Decor));
                }
            }
        }
    }

    /// Panels in rows on the ceiling, over everything there is floor below.
    #[allow(clippy::too_many_arguments)]
    fn light(&self, h: &mut House, plan: &Plan, n: usize, ceiling: f32, over: &[Rect], lamps: &mut Vec<Lamp>, r: &mut Rng) {
        let use_ = plan.floors[n].1;
        let cool = match use_ {
            Rooms::Lobby => 0.25,
            Rooms::Office => if r.chance(0.4) { 0.45 } else { 0.8 },
            Rooms::Parking => 0.75,
            Rooms::Arcade => 0.3,
            Rooms::Store => 0.2,
            Rooms::Corridor => 0.9,
        };
        let size = plan.inner.hi - plan.inner.lo;
        let every = if use_ == Rooms::Lobby { 5.6 } else { 5.0 };
        let (nx, nz) = ((size.x / every).round().max(1.0), (size.y / every).round().max(1.0));
        let (long, thin) = match use_ {
            Rooms::Parking => (1.1, 0.07),
            Rooms::Office => (0.9, 0.16),
            Rooms::Store => (0.35, 0.35),
            _ => (1.3, 0.09),
        };
        let half = if plan.along == 0 { Vec2::new(long, thin) } else { Vec2::new(thin, long) };
        for i in 0..nx as i32 {
            for j in 0..nz as i32 {
                let c = plan.inner.lo + size * Vec2::new((i as f32 + 0.5) / nx, (j as f32 + 0.5) / nz);
                let panel = Rect::around(c, half);
                if over.iter().any(|o| o.grown(0.15).meets(panel)) || plan.shaft.grown(0.3).meets(panel) {
                    continue;
                }
                let y = ceiling - 0.02;
                h.slab(panel.grown(0.05), [y - 0.045, y], Surface::Metal, Role::Decor, 0.2);
                h.slab(panel, [y - 0.055, y - 0.040], Surface::Lamp, Role::Decor, cool);
                lamps.push(Lamp { pos: Vec3::new(c.x, y - 0.25, c.y), cool, reach: if use_ == Rooms::Lobby { 10.0 } else { 8.5 } });
            }
        }
        // A cove of light round the lobby.
        if use_ == Rooms::Lobby {
            for side in 0..4 {
                let f = Face::of(plan.inner.center(), plan.inner.half(), side);
                h.wall(f.block([-f.half + 0.3, f.half - 0.3], [-0.40, -0.30], [ceiling - 0.40, ceiling - 0.36], Surface::Lamp, Role::Decor).tinted(0.2));
                h.wall(f.block([-f.half + 0.3, f.half - 0.3], [-0.42, -0.0], [ceiling - 0.36, ceiling - 0.30], Surface::Plaster, Role::Decor).tinted(paint(0)));
            }
        }
    }

    /// Two flights side by side, one up and one further up the other way.
    fn stairs(&self, h: &mut House, plan: &Plan) {
        for (n, w) in plan.floors.windows(2).enumerate() {
            let (y0, y1) = (w[0].0, w[1].0);
            let s = plan.stairs[n % 2];
            let (a, b, mid) = plan.flight(n);
            let _ = s;
            let at = |t: f32, y: f32, off: f32| plan.v3(t, mid + off, y);
            // One smooth slope for the feet, with steps on it for the eye.
            let (p, q) = (at(a, y0, 0.0), at(b, y1, 0.0));
            let d = q - p;
            let rot = if plan.along == 0 { Quat::from_rotation_z(d.y.atan2(d.x)) } else { Quat::from_rotation_x(-d.y.atan2(d.z)) };
            let up = rot * Vec3::Y;
            let up = if up.y < 0.0 { -up } else { up };
            let long = d.length() * 0.5 + 0.02;
            let half = |l: f32, t: f32, c: f32| if plan.along == 0 { Vec3::new(l, t, c) } else { Vec3::new(c, t, l) };
            h.wall(Solid::block((p + q) * 0.5 - up * 0.11, half(long, 0.11, STAIR * 0.5), Surface::Plaster, Role::Hidden).rotated(rot));
            h.wall(Solid::block((p + q) * 0.5 - up * 0.20, half(long, 0.07, STAIR * 0.5), Surface::Plaster, Role::Decor).rotated(rot).tinted(paint(1)));
            let steps = ((y1 - y0) / 0.175).round() as i32;
            for k in 0..steps {
                let t = (k as f32 + 0.5) / steps as f32;
                let c = p.lerp(q, t);
                let tread = (b - a).abs() / steps as f32;
                h.wall(Solid::block(c - Vec3::Y * 0.075, half(tread * 0.56, 0.085, STAIR * 0.5), Surface::Wood, Role::Decor).tinted(0.45));
            }
            // Handrails: to see, not to bump into.
            for off in [-STAIR * 0.5 + 0.04, STAIR * 0.5 - 0.04] {
                h.bar(at(a, y0 + 0.92, off), at(b, y1 + 0.92, off), 0.024, Surface::Metal, Role::Decor);
                for k in 0..=5 {
                    let t = k as f32 / 5.0;
                    let c = at(a + (b - a) * t, y0 + (y1 - y0) * t, off);
                    h.bar(c, c + Vec3::Y * 0.92, 0.014, Surface::Metal, Role::Decor);
                }
            }
        }
        // Low glass along the open side of each stairwell.
        for n in 1..plan.floors.len() {
            let y = plan.floors[n].0;
            for hole in plan.holes(n).into_iter().filter(|r| plan.stairs.iter().any(|s| s.meets(*r))) {
                let c = 1 - plan.along;
                // The side away from the wall.
                let room = plan.inner.center()[c] > hole.center()[c];
                let edge = if room { hole.hi[c] } else { hole.lo[c] };
                let (mut lo, mut hi) = (hole.lo, hole.hi);
                (lo[c], hi[c]) = if room { (edge, edge + 0.08) } else { (edge - 0.08, edge) };
                let rail = Rect { lo, hi };
                if plan.stairs.iter().any(|s| s.meets(rail.grown(-0.02))) {
                    continue;
                }
                h.block(rail, [y, y + 0.98], Surface::Pane, Role::Prop, 0.5);
                h.block(rail.grown(0.015), [y + 0.98, y + 1.03], Surface::Metal, Role::Decor, 0.3);
            }
        }
    }

    /// The shaft: walls all the way up, a way in on each floor, and ledges by turns left and
    /// right for whoever has no better way to climb.
    fn shaft(&self, h: &mut House, plan: &Plan, lamps: &mut Vec<Lamp>) {
        const T: f32 = 0.16;
        let s = plan.shaft;
        let (c, half) = (s.center(), s.half());
        // `u` along the stairhead, `v` across it.
        let at = |u: f32, v: f32| if plan.turn { c + Vec2::new(v, u) } else { c + Vec2::new(u, v) };
        let half = if plan.turn { half.yx() } else { half };
        let rect = |u: [f32; 2], v: [f32; 2]| Rect::new(at(u[0], v[0]), at(u[1], v[1]));
        for n in 0..plan.floors.len() {
            let y0 = plan.floors[n].0;
            // Through the floor above as well, so that there is no lip on the way up.
            let y1 = plan.floors.get(n + 1).map_or(plan.top, |f| f.0);
            for side in [-1.0f32, 1.0] {
                h.slab(rect([-half.x - T, half.x + T], [side * half.y, side * (half.y + T)]), [y0, y1], Surface::Plaster, Role::Building, paint(1));
            }
            h.slab(rect([-half.x - T, -half.x], [-half.y, half.y]), [y0, y1], Surface::Plaster, Role::Building, paint(1));
            // The open end: a lintel over a way in as wide as the shaft.
            let head = (y0 + 2.6).min(y1);
            if y1 - head > 0.05 {
                h.slab(rect([half.x, half.x + T], [-half.y, half.y]), [head, y1], Surface::Plaster, Role::Building, paint(1));
            }
            for side in [-1.0f32, 1.0] {
                h.block(rect([half.x + T, half.x + T + 0.03], [side * (half.y - 0.10), side * (half.y + 0.22)]), [y0, head + 0.12], Surface::RunnerRed, Role::Decor, 0.5);
            }
            h.block(rect([half.x + T, half.x + T + 0.03], [-half.y - 0.22, half.y + 0.22]), [head, head + 0.14], Surface::NeonAmber, Role::Decor, 0.5);
            // Rails of the lift that never came, and a line of light up each corner.
            for v in [-0.5, 0.5] {
                h.block(rect([-half.x, -half.x + 0.05], [v - 0.03, v + 0.03]), [y0, y1], Surface::Metal, Role::Decor, 0.5);
            }
            for v in [-half.y + 0.03, half.y - 0.03] {
                h.block(rect([-half.x + 0.01, -half.x + 0.05], [v - 0.02, v + 0.02]), [y0 + 0.2, y1 - 0.2], Surface::Lamp, Role::Decor, 0.1);
            }
            let mut y = y1 - 0.4;
            while y > y0 + 1.5 {
                let m = at(half.x * 0.3, 0.0);
                lamps.push(Lamp { pos: Vec3::new(m.x, y, m.y), cool: 0.1, reach: 4.6 });
                y -= 2.6;
            }
        }
        // The slab between the floors has an edge of its own all round; the shaft's walls hide it.
        for (k, y) in plan.ledges().into_iter().enumerate() {
            let v = if k % 2 == 0 { [-half.y, -0.02] } else { [0.02, half.y] };
            h.block(rect([-half.x, -half.x + LEDGE], v), [y - 0.10, y], Surface::Metal, Role::Route, 0.5);
            h.block(rect([-half.x + LEDGE - 0.04, -half.x + LEDGE + 0.01], v), [y - 0.11, y + 0.006], Surface::RunnerRed, Role::Decor, 0.5);
        }
        // Through the roof.
        for side in [-1.0f32, 1.0] {
            h.slab(rect([-half.x, half.x], [side * half.y, side * (half.y + 0.05)]), [plan.top, plan.bl.roof - 0.02], Surface::Concrete, Role::Decor, 0.5);
        }
    }

    /// Round the void: a low rail to go over, and beams hung across it.
    fn atrium(&self, h: &mut House, plan: &Plan, a: Rect, r: &mut Rng) {
        for n in 1..plan.floors.len() {
            let y = plan.floors[n].0;
            for side in 0..4 {
                let f = Face::of(a.center(), a.half(), side);
                // Open in the middle of one side, to jump from.
                let gap = if side == (n + 1) % 4 { 1.1 } else { 0.0 };
                for (s0, s1) in [(-f.half, -gap), (gap, f.half)] {
                    if s1 - s0 < 0.3 {
                        continue;
                    }
                    h.put(f.block([s0, s1], [0.0, 0.07], [y, y + 0.92], Surface::Pane, Role::Prop));
                    h.put(f.block([s0, s1], [-0.02, 0.09], [y + 0.92, y + 0.98], Surface::Metal, Role::Prop));
                }
                h.put(f.block([-f.half, f.half], [-0.014, 0.0], [y - SLAB, y - 0.02], if plan.bl.district == District::Midtown { Surface::NeonPink } else { Surface::Lamp }, Role::Decor).tinted(0.2));
            }
            // A beam from side to side, half a storey up, by turns along and across.
            let next = plan.floors.get(n + 1).map_or(plan.top, |f| f.0);
            if next - y > 4.4 {
                let (c, half) = (a.center(), a.half());
                let b = y + 1.6 - r.f() * 0.4;
                let beam = if n % 2 == 0 { Rect::around(c + Vec2::new(0.0, r.range(-0.8, 0.8)), Vec2::new(half.x + 0.05, 0.30)) } else { Rect::around(c + Vec2::new(r.range(-0.8, 0.8), 0.0), Vec2::new(0.30, half.y + 0.05)) };
                h.block(beam, [b - 0.30, b], Surface::RunnerOrange, Role::Route, 0.5);
                h.block(beam.grown(-0.10), [b - 0.55, b - 0.30], Surface::Metal, Role::Decor, 0.5);
            }
        }
    }

    // --- rooms -------------------------------------------------------------------------

    fn furnish_floor(&self, h: &mut House, plan: &Plan, n: usize, ceiling: f32, r: &mut Rng) {
        let (y, use_) = plan.floors[n];
        let mut fl = Floor { y, high: ceiling - y, inner: plan.inner, taken: vec![], open: if n + 1 < plan.floors.len() { plan.holes(n + 1) } else { vec![] } };
        // Nothing before doors, on the stairs, round holes, or where a bridge comes in.
        fl.taken.push(plan.shaft.grown(2.0));
        fl.taken.extend(plan.stairs.iter().map(|s| s.grown(1.2)));
        fl.taken.extend(plan.holes(n).into_iter().map(|h| h.grown(1.2)));
        if n == 0 {
            // It is what one sees first.
            fl.taken.extend(plan.atrium.map(|a| a.grown(0.2)));
        }
        for side in 0..4 {
            let f = Face::of(plan.outer.center(), plan.outer.half(), side);
            for o in plan.walls[side].iter().filter(|o| o.fill != Fill::Glass && (o.y[0] - y).abs() < 0.5) {
                fl.taken.push(Rect::new(f.at(o.s[0], 0.0, 0.0).xz(), f.at(o.s[1], -4.2, 0.0).xz()).grown(0.4));
            }
        }
        // Columns first: they carry the house. None where there is no ceiling to carry.
        let size = plan.inner.hi - plan.inner.lo;
        let bays = (size / 8.5).round().max(Vec2::ONE);
        for i in 1..bays.x as i32 {
            for j in 1..bays.y as i32 {
                let c = plan.inner.lo + size * Vec2::new(i as f32, j as f32) / bays;
                let r = Rect::around(c, Vec2::splat(0.32));
                if fl.free(r.grown(0.4)) && !fl.open.iter().any(|o| o.grown(0.5).meets(r)) {
                    h.block(r, [y, ceiling], if use_ == Rooms::Lobby { Surface::Marble } else { Surface::Concrete }, Role::Building, 0.35);
                    fl.taken.push(r.grown(1.0));
                }
            }
        }
        match use_ {
            Rooms::Lobby => self.lobby(h, plan, &mut fl, r),
            Rooms::Office => self.office(h, &mut fl, r),
            Rooms::Parking => self.parking(h, plan, &mut fl, r),
            Rooms::Arcade => self.arcade(h, &mut fl, r),
            Rooms::Store => self.store(h, &mut fl, r),
            Rooms::Corridor => self.corridor(h, plan, n, &mut fl, ceiling),
        }
    }

    fn lobby(&self, h: &mut House, plan: &Plan, fl: &mut Floor, r: &mut Rng) {
        let y = fl.y;
        // Reception: a long desk with a lit front, screens, and the name of the district behind.
        let turn = r.chance(0.5);
        let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
        if let Some(p) = fl.spot(r, ext(2.3, 1.5), 0.7) {
            h.block(Rect::around(p, ext(2.1, 0.40)), [y, y + 1.05], Surface::Wood, Role::Prop, 0.8);
            h.block(Rect::around(p, ext(2.2, 0.50)), [y + 1.05, y + 1.11], Surface::Marble, Role::Prop, 0.2);
            h.block(Rect::around(p + ext(0.0, 0.41), ext(1.9, 0.012)), [y + 0.12, y + 0.17], Surface::Lamp, Role::Decor, 0.2);
            for a in [-0.9, 0.7] {
                h.block(Rect::around(p + ext(a, -0.1), ext(0.28, 0.02)), [y + 1.20, y + 1.52], Surface::Metal, Role::Decor, 0.1);
                h.block(Rect::around(p + ext(a, -0.125), ext(0.26, 0.006)), [y + 1.22, y + 1.50], Surface::Sign, Role::Decor, r.f());
            }
            let back = p + ext(0.0, -1.35);
            h.block(Rect::around(back, ext(2.2, 0.10)), [y, y + 3.0], Surface::Wood, Role::Prop, 0.3);
            let name = (District::ALL.iter().position(|a| *a == plan.bl.district).expect("listed") as f32 + 0.5) / super::PLATES as f32;
            h.block(Rect::around(back + ext(0.0, 0.115), ext(1.7, 0.015)), [y + 1.75, y + 2.60], Surface::Plate, Role::Decor, name);
        }
        // Turnstiles, hip high: walk between them or go over.
        let turn = !turn;
        let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
        if let Some(p) = fl.spot(r, ext(2.5, 0.8), 0.8) {
            for k in 0..4 {
                let a = (k as f32 - 1.5) * 1.35;
                h.block(Rect::around(p + ext(a, 0.0), ext(0.13, 0.62)), [y, y + 0.98], Surface::Metal, Role::Prop, 0.5);
                h.block(Rect::around(p + ext(a, 0.0), ext(0.135, 0.25)), [y + 0.975, y + 0.99], if k == 2 { Surface::NeonAmber } else { Surface::NeonGreen }, Role::Decor, 0.5);
                if k < 3 {
                    for s in [-1.0f32, 1.0] {
                        h.block(Rect::around(p + ext(a + 0.675 + s * 0.36, 0.0), ext(0.17, 0.012)), [y + 0.35, y + 0.92], Surface::Pane, Role::Decor, 0.5);
                    }
                }
            }
        }
        // Somewhere to wait.
        self.screens(h, fl, r, fl.share(420.0), 0.3);
        for _ in 0..fl.share(190.0) {
            let turn = r.chance(0.5);
            let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
            let Some(p) = fl.spot(r, ext(1.3, 1.6), 0.6) else { continue };
            let tone = cloth([0, 3, 5][r.below(3)]);
            for s in [-1.0f32, 1.0] {
                h.block(Rect::around(p + ext(0.0, s * 1.15), ext(1.05, 0.38)), [y + 0.10, y + 0.42], Surface::Cloth, Role::Prop, tone);
                h.block(Rect::around(p + ext(0.0, s * 1.46), ext(1.05, 0.10)), [y + 0.10, y + 0.80], Surface::Cloth, Role::Prop, tone);
            }
            h.block(Rect::around(p, ext(0.55, 0.32)), [y + 0.30, y + 0.36], Surface::Wood, Role::Prop, 0.6);
            h.block(Rect::around(p, ext(0.40, 0.20)), [y, y + 0.30], Surface::Metal, Role::Decor, 0.3);
        }
        for _ in 0..fl.share(120.0) {
            let Some(p) = fl.spot(r, Vec2::splat(0.36), 0.5) else { continue };
            plant(h, p, y);
        }
    }

    /// Walls that stand free in a room, up to the ceiling: they make places out of a floor,
    /// and are long enough to run along. `bare` of them are concrete.
    fn screens(&self, h: &mut House, fl: &mut Floor, r: &mut Rng, n: usize, bare: f32) {
        let y = fl.y;
        for _ in 0..n {
            let turn = r.chance(0.5);
            let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
            let long = r.range(2.2, 4.2);
            let Some(p) = fl.spot(r, ext(long, 0.12), 1.0).filter(|p| !fl.open.iter().any(|o| o.grown(0.4).meets(Rect::around(*p, ext(long, 0.12))))) else { continue };
            let raw = r.chance(bare);
            let tone = paint([3, 5, 7, 2][r.below(4)]);
            h.block(Rect::around(p, ext(long, 0.10)), [y, y + fl.high], if raw { Surface::Concrete } else { Surface::Plaster }, Role::Building, if raw { 0.5 } else { tone });
            h.block(Rect::around(p, ext(long + 0.01, 0.112)), [y, y + 0.11], Surface::Metal, Role::Decor, 0.2);
            // Something to look at on each side.
            for s in [-1.0f32, 1.0] {
                if r.chance(0.7) {
                    let a = r.range(-0.5, 0.5) * long;
                    h.block(Rect::around(p + ext(a, s * 0.115), ext(0.92, 0.014)), [y + 1.25, y + 2.17], Surface::Sign, Role::Decor, r.f());
                    h.block(Rect::around(p + ext(a, s * 0.108), ext(0.96, 0.012)), [y + 1.21, y + 2.21], Surface::Metal, Role::Decor, 0.1);
                }
            }
        }
    }

    fn office(&self, h: &mut House, fl: &mut Floor, r: &mut Rng) {
        let y = fl.y;
        self.screens(h, fl, r, fl.share(210.0), 0.0);
        // Rooms of glass for meetings.
        for _ in 0..fl.share(420.0) {
            let turn = r.chance(0.5);
            let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
            let Some(p) = fl.spot(r, ext(2.9, 2.2), 0.9) else { continue };
            for s in [-1.0f32, 1.0] {
                h.block(Rect::around(p + ext(s * 2.8, 0.0), ext(0.04, 2.1)), [y, y + 2.5], Surface::Pane, Role::Prop, 0.5);
            }
            h.block(Rect::around(p + ext(0.0, 2.1), ext(2.84, 0.04)), [y, y + 2.5], Surface::Pane, Role::Prop, 0.5);
            for a in [-2.8, -0.95, 0.95, 2.8] {
                h.block(Rect::around(p + ext(a, 2.1), ext(0.05, 0.06)), [y, y + 2.56], Surface::Metal, Role::Decor, 0.2);
            }
            h.block(Rect::around(p, ext(1.5, 0.6)), [y + 0.70, y + 0.76], Surface::Wood, Role::Prop, 0.35);
            h.block(Rect::around(p, ext(0.9, 0.16)), [y, y + 0.70], Surface::Metal, Role::Decor, 0.2);
        }
        // Desks in fours, with screens between them to go over.
        for _ in 0..fl.share(48.0) {
            let turn = r.chance(0.5);
            let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
            let Some(p) = fl.spot(r, ext(1.75, 1.05), 0.75) else { continue };
            let tone = cloth([5, 3, 2, 5][r.below(4)]);
            h.block(Rect::around(p, ext(1.7, 0.05)), [y, y + 1.12], Surface::Cloth, Role::Prop, tone);
            h.block(Rect::around(p, ext(0.05, 0.95)), [y, y + 1.12], Surface::Cloth, Role::Prop, tone);
            h.block(Rect::around(p, ext(1.72, 0.06)), [y + 1.12, y + 1.15], Surface::Metal, Role::Decor, 0.3);
            for (a, b) in [(-0.88, -0.5), (0.88, -0.5), (-0.88, 0.5), (0.88, 0.5)] {
                let c = p + ext(a, b);
                h.block(Rect::around(c, ext(0.76, 0.38)), [y + 0.70, y + 0.74], Surface::Wood, Role::Prop, 0.7);
                h.block(Rect::around(c + ext(0.0, -0.25 * b.signum()), ext(0.27, 0.02)), [y + 0.86, y + 1.18], Surface::Metal, Role::Decor, 0.1);
                if r.chance(0.6) {
                    h.block(Rect::around(c + ext(0.0, -0.22 * b.signum()), ext(0.25, 0.006)), [y + 0.88, y + 1.16], Surface::Sign, Role::Decor, r.f());
                }
                // A chair, pushed in or not.
                let seat = c + ext(r.range(-0.2, 0.2), b.signum() * r.range(0.35, 0.62));
                h.block(Rect::around(seat, Vec2::splat(0.22)), [y + 0.42, y + 0.50], Surface::Cloth, Role::Decor, cloth(0));
                h.block(Rect::around(seat, Vec2::splat(0.03)), [y + 0.06, y + 0.42], Surface::Metal, Role::Decor, 0.3);
                h.block(Rect::around(seat, Vec2::splat(0.20)), [y + 0.02, y + 0.06], Surface::Metal, Role::Decor, 0.2);
            }
        }
        for _ in 0..fl.share(110.0) {
            let Some(p) = fl.spot(r, Vec2::splat(0.36), 0.4) else { continue };
            plant(h, p, y);
        }
    }

    fn parking(&self, h: &mut House, plan: &Plan, fl: &mut Floor, r: &mut Rng) {
        let y = fl.y;
        // Barriers to go over, painted bays, and pipes under the ceiling.
        self.screens(h, fl, r, fl.share(420.0), 0.8);
        for _ in 0..fl.share(130.0) {
            let turn = r.chance(0.5);
            let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
            let Some(p) = fl.spot(r, ext(1.6, 0.35), 1.1) else { continue };
            h.block(Rect::around(p, ext(1.5, 0.28)), [y, y + 0.30], Surface::Concrete, Role::Prop, 0.5);
            h.block(Rect::around(p, ext(1.5, 0.14)), [y + 0.30, y + 0.88], Surface::Concrete, Role::Prop, 0.5);
            for a in [-0.9, 0.0, 0.9] {
                h.block(Rect::around(p + ext(a, 0.0), ext(0.18, 0.146)), [y + 0.55, y + 0.75], Surface::RunnerYellow, Role::Decor, 0.5);
            }
        }
        for _ in 0..fl.share(140.0) {
            let Some(p) = fl.spot(r, Vec2::new(1.1, 1.1), 0.9) else { continue };
            let high = [1.2, 2.3][r.below(2)];
            h.block(Rect::around(p, Vec2::splat(0.95)), [y, y + high], Surface::Cloth, Role::Prop, cloth([6, 5, 3][r.below(3)]));
            for a in [-0.9, 0.9] {
                h.block(Rect::around(p + Vec2::new(a, 0.0), Vec2::new(0.07, 0.97)), [y, y + high + 0.02], Surface::Metal, Role::Decor, 0.3);
            }
        }
        let lift = (fl.high - 0.6).min(3.4);
        let c = plan.inner.center();
        let half = plan.inner.half();
        let (mut a, mut b) = (c, c);
        (a[plan.along], b[plan.along]) = (c[plan.along] - half[plan.along] + 0.2, c[plan.along] + half[plan.along] - 0.2);
        for (off, rad) in [(1.6, 0.16), (2.1, 0.09), (-2.4, 0.22)] {
            let k = 1 - plan.along;
            (a[k], b[k]) = (c[k] + off, c[k] + off);
            let r2 = Rect::new(a, b).grown(0.3);
            if !plan.shaft.grown(0.3).meets(r2) && !plan.atrium.is_some_and(|v| v.meets(r2)) && !plan.stairs.iter().any(|s| s.meets(r2)) {
                h.bar(Vec3::new(a.x, y + lift, a.y), Vec3::new(b.x, y + lift, b.y), rad, Surface::Duct, Role::Decor);
            }
        }
        for _ in 0..fl.share(60.0) {
            // Bays, painted on the floor.
            let turn = r.chance(0.5);
            let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
            let p = plan.inner.lo + (plan.inner.hi - plan.inner.lo) * Vec2::new(r.f(), r.f());
            let line = Rect::around(p, ext(2.3, 0.05));
            if line.within(plan.inner) && !plan.shaft.meets(line) && !plan.atrium.is_some_and(|v| v.grown(0.1).meets(line)) && !plan.stairs.iter().any(|s| s.meets(line)) {
                h.block(line, [y + 0.001, y + 0.012], Surface::RunnerYellow, Role::Decor, 0.5);
            }
        }
    }

    fn arcade(&self, h: &mut House, fl: &mut Floor, r: &mut Rng) {
        let y = fl.y;
        const TUBE: [Surface; 3] = [Surface::NeonPink, Surface::NeonCyan, Surface::NeonAmber];
        // Machines back to back in rows, a bar, and light round everything.
        self.screens(h, fl, r, fl.share(260.0), 0.5);
        for _ in 0..fl.share(60.0) {
            let turn = r.chance(0.5);
            let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
            let n = 2 + r.below(3);
            let Some(p) = fl.spot(r, ext(n as f32 * 0.42, 0.80), 0.85) else { continue };
            let glow = TUBE[r.below(3)];
            for k in 0..n {
                let a = (k as f32 - (n - 1) as f32 * 0.5) * 0.84;
                for s in [-1.0f32, 1.0] {
                    let c = p + ext(a, s * 0.40);
                    let paint = cloth([0, 3, 4][r.below(3)]);
                    h.block(Rect::around(c, ext(0.38, 0.36)), [y, y + 1.78], Surface::Cloth, Role::Prop, paint);
                    h.block(Rect::around(c + ext(0.0, s * 0.365), ext(0.30, 0.012)), [y + 1.02, y + 1.46], Surface::Sign, Role::Decor, r.f());
                    h.block(Rect::around(c + ext(0.0, s * 0.42), ext(0.34, 0.10)), [y + 0.86, y + 0.94], Surface::Metal, Role::Decor, 0.2);
                    h.block(Rect::around(c + ext(0.0, s * 0.37), ext(0.34, 0.012)), [y + 1.56, y + 1.70], glow, Role::Decor, 0.5);
                }
            }
        }
        let turn = r.chance(0.5);
        let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
        if let Some(p) = fl.spot(r, ext(2.4, 0.5), 1.0) {
            h.block(Rect::around(p, ext(2.2, 0.32)), [y, y + 1.02], Surface::Wood, Role::Prop, 0.2);
            h.block(Rect::around(p, ext(2.3, 0.42)), [y + 1.02, y + 1.07], Surface::Marble, Role::Prop, 0.1);
            h.block(Rect::around(p + ext(0.0, 0.33), ext(2.15, 0.012)), [y + 0.90, y + 0.94], Surface::NeonCyan, Role::Decor, 0.5);
        }
        for side in 0..4 {
            let f = Face::of(fl.inner.center(), fl.inner.half(), side);
            h.put(f.block([-f.half + 0.2, f.half - 0.2], [-0.10, -0.06], [y + fl.high - 0.75, y + fl.high - 0.70], TUBE[side % 3], Role::Decor));
        }
    }

    fn store(&self, h: &mut House, fl: &mut Floor, r: &mut Rng) {
        let y = fl.y;
        // Racks full of boxes, high enough to run along the top of.
        for _ in 0..fl.share(52.0) {
            let turn = r.chance(0.5);
            let ext = |a: f32, b: f32| if turn { Vec2::new(b, a) } else { Vec2::new(a, b) };
            let Some(p) = fl.spot(r, ext(2.2, 0.55), 0.95) else { continue };
            let high = if fl.high > 4.6 { 2.35 } else { 1.7 };
            h.block(Rect::around(p, ext(2.1, 0.50)), [y, y + high], Surface::Metal, Role::Hidden, 0.5);
            for a in [-2.06, 0.0, 2.06] {
                for b in [-0.46, 0.46] {
                    h.block(Rect::around(p + ext(a, b), Vec2::splat(0.035)), [y, y + high], Surface::RunnerOrange, Role::Decor, 0.5);
                }
            }
            let shelves = if high > 2.0 { 3 } else { 2 };
            for s in 0..=shelves {
                let at = y + 0.10 + (high - 0.13) * s as f32 / shelves as f32;
                h.block(Rect::around(p, ext(2.1, 0.50)), [at - 0.03, at + 0.03], Surface::Metal, Role::Decor, 0.4);
                if s == shelves {
                    continue;
                }
                let room = (high - 0.13) / shelves as f32 - 0.10;
                let mut a = -1.95;
                while a < 1.6 {
                    let w = r.range(0.32, 0.72);
                    if r.chance(0.82) {
                        h.block(Rect::around(p + ext(a + w * 0.5, r.range(-0.08, 0.08)), ext(w * 0.46, 0.36)), [at + 0.03, at + 0.03 + room * r.range(0.55, 0.95)], Surface::Cloth, Role::Decor, cloth([1, 1, 6, 1, 5][r.below(5)]));
                    }
                    a += w;
                }
            }
        }
        for _ in 0..fl.share(110.0) {
            let Some(p) = fl.spot(r, Vec2::splat(0.75), 0.7) else { continue };
            h.block(Rect::around(p, Vec2::splat(0.62)), [y, y + 0.14], Surface::Wood, Role::Decor, 0.5);
            h.block(Rect::around(p, Vec2::splat(0.56)), [y + 0.14, y + 0.95], Surface::Cloth, Role::Prop, cloth(1));
        }
    }

    /// Two walls to run along, over a floor that is not there.
    fn corridor(&self, h: &mut House, plan: &Plan, n: usize, fl: &mut Floor, ceiling: f32) {
        let Some((pit, walls)) = plan.pit(n) else { return self.store(h, fl, &mut self.rng(plan.b as i64, n as i64, 123)) };
        let y = fl.y;
        for (k, w) in walls.into_iter().enumerate() {
            h.block(w, [y, (y + 4.2).min(ceiling)], Surface::Plaster, Role::Building, paint(3));
            // The line to run on.
            let c = 1 - plan.along;
            let (mut lo, mut hi) = (w.lo, w.hi);
            let face = if k == 0 { w.hi[c] } else { w.lo[c] };
            (lo[c], hi[c]) = (face - 0.012, face + 0.012);
            h.block(Rect { lo, hi }, [y + 1.0, y + 1.22], if k == 0 { Surface::RunnerCyan } else { Surface::RunnerOrange }, Role::Decor, 0.5);
            h.block(Rect { lo, hi }, [y + 2.9, y + 2.94], Surface::Lamp, Role::Decor, 0.9);
        }
        // Its ends are marked on the floor.
        for e in [pit.lo[plan.along], pit.hi[plan.along]] {
            let (mut lo, mut hi) = (pit.lo, pit.hi);
            (lo[plan.along], hi[plan.along]) = if e == pit.lo[plan.along] { (e - 0.35, e - 0.02) } else { (e + 0.02, e + 0.35) };
            h.block(Rect { lo, hi }, [y + 0.001, y + 0.012], Surface::RunnerOrange, Role::Decor, 0.5);
        }
        fl.taken.push(pit.grown(2.4));
        let mut r = self.rng(plan.b as i64, n as i64, 124);
        for _ in 0..3 {
            let Some(p) = fl.spot(&mut r, Vec2::splat(0.75), 0.8) else { continue };
            h.block(Rect::around(p, Vec2::splat(0.62)), [y, y + 1.1], Surface::Cloth, Role::Prop, cloth(5));
        }
    }

    /// The bridges themselves: a floor, a roof, glass on both sides.
    fn span(&mut self, plans: &[Plan], cuts: &mut Vec<(Vec3, Vec3)>) {
        for (k, plan) in plans.iter().enumerate() {
            let Some(b) = plan.bridge.filter(|b| b.first) else { continue };
            let end = plans[b.to].bridge.expect("both ends know of it");
            let (p, q) = (b.at, end.at);
            let axis = if (p - q).x.abs() > (p - q).z.abs() { 0 } else { 1 };
            let mut h = House { k: k as u16, shell: vec![], inside: vec![] };
            let d = q - p;
            let long = d.length() * 0.5;
            let rot = if axis == 0 { Quat::from_rotation_z(d.y.atan2(d.x)) } else { Quat::from_rotation_x(-d.y.atan2(d.z)) };
            let half = |l: f32, t: f32, c: f32| if axis == 0 { Vec3::new(l, t, c) } else { Vec3::new(c, t, l) };
            let side = if axis == 0 { Vec3::Z } else { Vec3::X };
            let m = (p + q) * 0.5;
            h.wall(Solid::block(m - Vec3::Y * 0.14, half(long + 0.02, 0.14, 1.4), Surface::Marble, Role::Building).rotated(rot).tinted(0.3));
            h.wall(Solid::block(m - Vec3::Y * 0.42, half(long, 0.13, 1.5), Surface::Metal, Role::Decor).rotated(rot));
            h.wall(Solid::block(m + Vec3::Y * 3.02, half(long + 0.02, 0.10, 1.55), Surface::White, Role::Building).rotated(rot));
            h.wall(Solid::block(m + Vec3::Y * 2.90, half(long - 0.4, 0.015, 0.09), Surface::Lamp, Role::Decor).rotated(rot).tinted(0.4));
            for s in [-1.0f32, 1.0] {
                h.wall(Solid::block(m + side * s * 1.44 + Vec3::Y * 1.42, half(long, 1.52, 0.04), Surface::Pane, Role::Building).rotated(rot));
                for y in [0.08, 1.05, 2.86] {
                    h.wall(Solid::block(m + side * s * 1.44 + Vec3::Y * y, half(long, 0.035, 0.055), Surface::Metal, Role::Decor).rotated(rot));
                }
                let n = (long * 2.0 / 2.4).ceil() as i32;
                for i in 0..=n {
                    let c = p.lerp(q, i as f32 / n as f32) + side * s * 1.44;
                    h.wall(Solid::block(c + Vec3::Y * 1.42, half(0.04, 1.55, 0.06), Surface::Metal, Role::Decor));
                }
            }
            // Wires and lanterns that hung across make room.
            cuts.push(((p.min(q) - side.abs() * 1.7 - Vec3::Y * 0.7), (p.max(q) + side.abs() * 1.7 + Vec3::Y * 3.3)));
            self.interiors[k].lamps.push(Lamp { pos: m + Vec3::Y * 2.7, cool: 0.4, reach: 9.0 });
            let along = d.normalize();
            let way = vec![Waypoint::new(p - along * 1.6 + Vec3::Y * (along.y * 1.6), Leg::Run), Waypoint::new(q + along * 1.6 - Vec3::Y * (along.y * 1.6), Leg::Run)];
            self.interiors[k].routes.push(way);
            self.solids.extend(h.shell);
        }
    }
}

/// A pot with something green in it: long leaves that rise and lean out, no two alike.
fn plant(h: &mut House, p: Vec2, y: f32) {
    h.put(Solid::cylinder(Vec3::new(p.x, y + 0.23, p.y), 0.24, 0.23, Surface::Concrete, Role::Prop).tinted(0.5));
    h.put(Solid::cylinder(Vec3::new(p.x, y + 0.455, p.y), 0.21, 0.012, Surface::Cloth, Role::Decor).tinted(cloth(6)));
    let mut r = Rng::new((p.x * 91.0) as i64 as u64 ^ ((p.y * 57.0) as i64 as u64) << 20);
    for k in 0..17 {
        let turn = k as f32 * 2.4 + r.range(-0.3, 0.3);
        let lean = r.range(0.10, 0.85);
        let long = r.range(0.26, 0.52) * (1.15 - lean * 0.35);
        let rot = Quat::from_rotation_y(turn) * Quat::from_rotation_z(-lean);
        let foot = Vec3::new(p.x, y + 0.44, p.y) + Quat::from_rotation_y(turn) * Vec3::X * 0.05;
        h.put(Solid::block(foot + rot * Vec3::Y * long, Vec3::new(0.006, long, r.range(0.030, 0.062)), Surface::Cloth, Role::Decor).rotated(rot).tinted(cloth(if k % 3 == 0 { 7 } else { 2 })));
    }
}

/// Two houses with a lane between them: the way from one to the other, and the stretch along
/// which they face each other.
fn facing(p: &Building, q: &Building) -> Option<(usize, f32, f32)> {
    (0..2).find_map(|axis| {
        let gap = (q.min[axis] - p.max[axis]).max(p.min[axis] - q.max[axis]);
        let (lo, hi) = (p.min[1 - axis].max(q.min[1 - axis]), p.max[1 - axis].min(q.max[1 - axis]));
        ((3.0..26.0).contains(&gap) && hi - lo > 8.0).then_some((axis, lo, hi))
    })
}

#[derive(Clone, Copy, Debug)]
struct Bridge {
    to: usize,
    #[allow(dead_code)]
    floor: usize,
    /// Middle of the threshold on this side, on the floor.
    at: Vec3,
    /// Whoever comes first builds it.
    first: bool,
}

/// A house before it is built.
struct Plan {
    b: usize,
    bl: Building,
    inner: Rect,
    outer: Rect,
    floors: Vec<(f32, Rooms)>,
    top: f32,
    shaft: Rect,
    turn: bool,
    stairs: [Rect; 2],
    /// The axis the stairs run along.
    along: usize,
    atrium: Option<Rect>,
    walls: [Vec<Opening>; 4],
    bridge: Option<Bridge>,
}

impl Plan {
    /// So far along, so far across, at this height.
    fn v3(&self, t: f32, c: f32, y: f32) -> Vec3 {
        if self.along == 0 { Vec3::new(t, y, c) } else { Vec3::new(c, y, t) }
    }

    /// The flight from floor `n` to the next: where it begins and ends along the house, and
    /// the middle of it across.
    fn flight(&self, n: usize) -> (f32, f32, f32) {
        let s = self.stairs[n % 2];
        let run = (self.floors[n + 1].0 - self.floors[n].0) * RUN;
        let (lo, hi) = (s.lo[self.along], s.hi[self.along]);
        let mid = s.center()[1 - self.along];
        if n.is_multiple_of(2) { (hi - run, hi, mid) } else { (lo + run, lo, mid) }
    }

    /// What is missing in floor `n`: the shaft, the stairwell, the atrium, a pit.
    fn holes(&self, n: usize) -> Vec<Rect> {
        if n == 0 {
            return vec![];
        }
        let (a, b, _) = self.flight(n - 1);
        let s = self.stairs[(n - 1) % 2];
        // From where heads would meet the floor above to the last step.
        let from = a + (b - a) * 0.24;
        let (mut lo, mut hi) = (s.lo, s.hi);
        (lo[self.along], hi[self.along]) = (from.min(b), from.max(b));
        let mut v = vec![self.shaft, Rect { lo, hi }];
        v.extend(self.atrium);
        v.extend(self.pit(n).map(|p| p.0));
        v
    }

    /// On floors with a corridor: the gap in the floor, and the walls on both sides of it.
    fn pit(&self, n: usize) -> Option<(Rect, [Rect; 2])> {
        if self.floors[n].1 != Rooms::Corridor || n == 0 {
            return None;
        }
        let (a, c) = (self.along, 1 - self.along);
        // Along the wall opposite the stairs, or beside the shaft, wherever there is a strip.
        let (inner, wide) = (self.inner, 2.7);
        let mut busy = vec![self.shaft.grown(1.3), self.stairs[0].grown(1.3), self.stairs[1].grown(1.3)];
        busy.extend(self.atrium.map(|r| r.grown(1.3)));
        let steps = ((inner.hi[c] - inner.lo[c] - wide - 1.0) / 0.5) as i32;
        for long in [9.0f32, 8.0, 7.0] {
            for k in 0..=steps.max(0) {
                let c0 = inner.lo[c] + 0.5 + k as f32 * 0.5;
                for t in [0.0f32, -0.25, 0.25, -0.4, 0.4] {
                    let m = inner.center()[a] + t * (inner.hi[a] - inner.lo[a] - long);
                    let (mut lo, mut hi) = (Vec2::ZERO, Vec2::ZERO);
                    (lo[a], hi[a], lo[c], hi[c]) = (m - long * 0.5, m + long * 0.5, c0, c0 + wide);
                    let pit = Rect { lo, hi };
                    // The walls reach beyond it on both ends, and there is a run-up.
                    let (mut elo, mut ehi) = (lo, hi);
                    (elo[a], ehi[a], elo[c], ehi[c]) = (lo[a] - 4.0, hi[a] + 4.0, lo[c] - 0.3, hi[c] + 0.3);
                    let all = Rect { lo: elo, hi: ehi };
                    // Nor may the stairs below end under it, or the floor below be missing.
                    if all.within(inner.grown(-0.1)) && !busy.iter().any(|b| b.meets(all)) {
                        let wall = |at: f32| {
                            let (mut wlo, mut whi) = (lo, hi);
                            (wlo[a], whi[a], wlo[c], whi[c]) = (lo[a] - 1.2, hi[a] + 1.2, at, at + 0.18);
                            Rect { lo: wlo, hi: whi }
                        };
                        return Some((pit, [wall(lo[c] - 0.18), wall(hi[c])]));
                    }
                }
            }
        }
        None
    }

    /// Heights of the ledges in the shaft: from the lobby up to just below the roof, never
    /// more than a pull apart.
    fn ledges(&self) -> Vec<f32> {
        let rise = self.bl.roof - STREET;
        let n = (rise / 2.95).floor();
        (1..n as i32).map(|k| STREET + rise * k as f32 / n).collect()
    }

    fn routes(&self, entries: &[Door]) -> Vec<Vec<Waypoint>> {
        let mut out = vec![];
        let (a, c) = (self.along, 1 - self.along);
        let run = |p: Vec3| Waypoint::new(p, Leg::Run);
        // In by the first door, and up the stairs to the top floor.
        let d = entries[0];
        let mut path = vec![run(d.pos + d.normal * 2.6), run(d.pos - d.normal * 1.8)];
        let first = self.flight(0);
        let foot = |n: usize| {
            let (s, e, m) = self.flight(n);
            (self.v3(s - (e - s).signum() * 0.9, m, self.floors[n].0), self.v3(e + (e - s).signum() * 0.8, m, self.floors[n + 1].0))
        };
        let _ = (first, c, a);
        for n in 0..self.floors.len() - 1 {
            let (below, above) = foot(n);
            path.push(run(below));
            path.push(run(above));
        }
        out.push(path);
        // From the lobby up the shaft, ledge by ledge, and out on the roof.
        let (m, half) = (self.shaft.center(), self.shaft.half());
        let along = if self.turn { Vec2::Y } else { Vec2::X };
        let across = Vec2::new(along.y, along.x);
        let (hu, hv) = if self.turn { (half.y, half.x) } else { (half.x, half.y) };
        let at = |u: f32, v: f32, y: f32| {
            let p = m + along * u + across * v;
            Vec3::new(p.x, y, p.y)
        };
        let mut up = vec![run(at(hu + 1.6, 0.0, STREET)), run(at(hu - 0.5, 0.0, STREET))];
        for (k, y) in self.ledges().into_iter().enumerate() {
            up.push(Waypoint::new(at(-hu + LEDGE * 0.5, if k % 2 == 0 { -hv * 0.5 } else { hv * 0.5 }, y), Leg::Ledge));
        }
        up.push(Waypoint::new(at(-hu - 0.42, 0.0, self.bl.roof), Leg::Ledge));
        out.push(up);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rectangles_with_holes_add_up() {
        let mut r = Rng::new(8);
        for _ in 0..400 {
            let whole = Rect::new(Vec2::ZERO, Vec2::new(20.0, 14.0));
            let holes: Vec<Rect> = (0..r.below(5)).map(|_| Rect::around(Vec2::new(r.range(1.0, 19.0), r.range(1.0, 13.0)), Vec2::new(r.range(0.4, 3.0), r.range(0.4, 3.0)))).collect();
            let left = without(whole, &holes);
            for _ in 0..60 {
                let p = Vec2::new(r.range(0.01, 19.99), r.range(0.01, 13.99));
                let edge = |h: &Rect| h.grown(0.002).holds(p) && !h.grown(-0.002).holds(p);
                if holes.iter().any(edge) || left.iter().any(edge) {
                    continue;
                }
                let n = left.iter().filter(|q| q.holds(p)).count();
                assert_eq!(n, !holes.iter().any(|h| h.holds(p)) as usize, "{p} in {left:?} without {holes:?}");
            }
        }
    }
}
