//! Things to play with that no route depends on: anchor spots over the canyons,
//! access tunnels with doors to run through, and bounce pyramids. All of it goes in
//! last, from its own random streams, wherever nothing else is.

use super::r#gen::Gen;
use super::{BLOCKS, Building, District, Fan, KERB, Tree, block_center};
use crate::rng::Rng;
use crate::world::{BARK, BIN, CLOTHS, Door, DoorKind, Role, Solid, Surface};
use glam::{Quat, Vec2, Vec3, Vec3Swizzles};

/// Radius of the orb at an anchor spot, for whoever draws it.
pub const ORB: f32 = 0.42;
/// Inner size of a door in an access tunnel.
pub const DOOR: Vec2 = Vec2::new(0.95, 2.25);

/// Everything solid, sorted by where it is, so that nobody has to look through all of it.
struct Blocks(std::collections::HashMap<(i32, i32), Vec<(Vec3, Vec3)>>);

impl Blocks {
    const EDGE: f32 = 50.0;
    /// Things reach this much further than they are.
    const ROOM: f32 = 3.0;

    fn cell(v: f32) -> i32 {
        (v / Self::EDGE).floor() as i32
    }

    fn new(solids: &[Solid]) -> Self {
        let mut all = std::collections::HashMap::<_, Vec<_>>::new();
        for (lo, hi) in solids.iter().filter(|s| s.collides()).map(Solid::aabb) {
            for i in Self::cell(lo.x - Self::ROOM)..=Self::cell(hi.x + Self::ROOM) {
                for j in Self::cell(lo.z - Self::ROOM)..=Self::cell(hi.z + Self::ROOM) {
                    all.entry((i, j)).or_default().push((lo, hi));
                }
            }
        }
        Self(all)
    }

    /// What is within [`Self::ROOM`] of a point, and more.
    fn at(&self, p: Vec3) -> &[(Vec3, Vec3)] {
        self.0.get(&(Self::cell(p.x), Self::cell(p.z))).map_or(&[], |v| v)
    }

    /// What stands on a roof.
    fn on(&self, bl: &Building) -> Vec<(Vec3, Vec3)> {
        let mut out = Vec::new();
        for i in Self::cell(bl.min.x)..=Self::cell(bl.max.x) {
            for j in Self::cell(bl.min.y)..=Self::cell(bl.max.y) {
                out.extend(self.0.get(&(i, j)).into_iter().flatten().filter(|(lo, hi)| {
                    hi.y > bl.roof + 0.05 && lo.y < bl.roof + 4.0 && lo.x < bl.max.x && hi.x > bl.min.x && lo.z < bl.max.y && hi.z > bl.min.y
                }));
            }
        }
        out
    }
}

impl Gen {
    pub fn extras(&mut self) {
        self.anchor_spots();
        let blocks = Blocks::new(&self.solids);
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            let mut r = self.rng(b as i64, 0, 91);
            // What already stands on this roof.
            let near = blocks.on(&bl);
            let mut taken: Vec<(Vec2, f32)> = Vec::new();
            if let Some(&(_, p, turn)) = self.heads.iter().find(|h| h.0 == b) {
                taken.push((p, 4.2));
                self.access_tunnel(&bl, p, turn, true);
            } else if r.chance(0.95)
                && let Some(p) = self.clearing(b, &bl, &near, &taken, 4.2, &mut r)
            {
                taken.push((p, 4.2));
                let turn = r.chance(0.5);
                self.access_tunnel(&bl, p, turn, false);
            }
            if r.chance(0.55)
                && let Some(p) = self.clearing(b, &bl, &near, &taken, 2.2, &mut r)
            {
                self.roof_planter(&bl, p, &mut r);
            }
        }
    }

    /// What roofs are full of: panels that face the sun, plant that hums, and the pipes
    /// and drains between. The large things have colliders and stay off every line.
    pub fn roof_plant(&mut self) {
        let from = self.solids.len();
        let blocks = Blocks::new(&self.solids);
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            let mut r = self.rng(b as i64, 0, 93);
            let near = blocks.on(&bl);
            let mut taken: Vec<(Vec2, f32)> = Vec::new();
            let mut units = Vec::new();
            if r.chance(0.45)
                && let Some(p) = self.clearing(b, &bl, &near, &taken, 3.1, &mut r)
            {
                taken.push((p, 3.1));
                self.solar(&bl, p, &mut r);
                units.push(p);
            }
            for _ in 0..1 + r.below(2) {
                if r.chance(0.6)
                    && let Some(p) = self.clearing(b, &bl, &near, &taken, 2.0, &mut r)
                {
                    taken.push((p, 2.0));
                    self.plant(&bl, p, &mut r);
                    units.push(p);
                }
            }
            // Flat things nobody trips over: drains, and conduits from unit to unit.
            for _ in 0..2 {
                let p = Vec2::new(r.range(bl.min.x + 2.0, bl.max.x - 2.0), r.range(bl.min.y + 2.0, bl.max.y - 2.0));
                self.solids.push(Solid::cylinder(Vec3::new(p.x, bl.roof + 0.012, p.y), 0.19, 0.012, Surface::Cloth, Role::Decor).tinted(0.5 / CLOTHS as f32));
            }
            for w in units.windows(2) {
                let (a, z) = (w[0], w[1]);
                let corner = Vec2::new(z.x, a.y);
                for (m, h) in [((a + corner) * 0.5, Vec2::new((corner.x - a.x).abs() * 0.5, 0.035)), ((corner + z) * 0.5, Vec2::new(0.035, (z.y - corner.y).abs() * 0.5))] {
                    if h.max_element() > 0.3 {
                        self.solids.push(Solid::block(Vec3::new(m.x, bl.roof + 0.03, m.y), Vec3::new(h.x, 0.03, h.y), Surface::Metal, Role::Decor));
                    }
                }
            }
        }
        self.clutter_from(from);
    }

    /// Two or three rows of panels on low racks, leaning south to the sun.
    fn solar(&mut self, bl: &Building, p: Vec2, r: &mut Rng) {
        const LEAN: f32 = 0.24;
        let rows = 2 + r.below(2);
        for k in 0..rows {
            let z = p.y + (k as f32 - (rows as f32 - 1.0) * 0.5) * 1.75;
            let at = |x: f32, y: f32, d: f32| Vec3::new(p.x + x, bl.roof + y, z + d);
            let lean = Quat::from_rotation_x(-LEAN);
            self.solids.push(Solid::block(at(0.0, 0.42, 0.0), Vec3::new(2.05, 0.025, 0.55), Surface::Metal, Role::Prop).rotated(lean));
            // Dark glass in frames of four.
            for n in 0..4 {
                let c = at((n as f32 - 1.5) * 1.02, 0.42, 0.0) + lean * (Vec3::Y * 0.030);
                self.solids.push(Solid::block(c, Vec3::new(0.485, 0.008, 0.515), Surface::Solar, Role::Decor).rotated(lean));
            }
            for x in [-1.75, 0.0, 1.75] {
                self.solids.push(Solid::block(at(x, 0.15, 0.40), Vec3::new(0.03, 0.15, 0.03), Surface::Metal, Role::Decor));
                self.solids.push(Solid::block(at(x, 0.26, -0.40), Vec3::new(0.03, 0.26, 0.03), Surface::Metal, Role::Decor));
            }
        }
    }

    /// Air handlers side by side, with grilles, a duct between them and feet of concrete.
    fn plant(&mut self, bl: &Building, p: Vec2, r: &mut Rng) {
        let turn = r.chance(0.5);
        let half = |l: f32, h: f32, w: f32| if turn { Vec3::new(w, h, l) } else { Vec3::new(l, h, w) };
        let at = |l: f32, h: f32, w: f32| Vec3::new(p.x, bl.roof + h, p.y) + if turn { Vec3::new(w, 0.0, l) } else { Vec3::new(l, 0.0, w) };
        let tall = r.range(0.42, 0.62);
        for (k, s) in [-0.92f32, 0.92].into_iter().enumerate() {
            let w = if k == 0 { 0.62 } else { 0.50 };
            self.solids.push(Solid::block(at(s, 0.06, 0.0), half(0.74, 0.06, w + 0.06), Surface::Concrete, Role::Decor));
            self.solids.push(Solid::block(at(s, 0.12 + tall, 0.0), half(0.68, tall, w), if k == 0 { Surface::White } else { Surface::Duct }, Role::Prop));
            for g in 0..4 {
                let h = 0.12 + tall * (0.45 + g as f32 * 0.32);
                self.solids.push(Solid::block(at(s, h, w + 0.008), half(0.52, 0.045, 0.014), Surface::Metal, Role::Decor));
            }
        }
        self.solids.push(Solid::block(at(0.0, 0.12 + tall * 1.2, 0.0), half(0.26, 0.20, 0.22), Surface::Duct, Role::Decor));
        let fan = at(-0.92, 0.13 + tall * 2.0, 0.0);
        self.solids.push(Solid::cylinder(fan, 0.44, 0.05, Surface::Metal, Role::Decor));
        self.fans.push(Fan { pos: fan + Vec3::Y * 0.07, radius: 0.38, updraft: false });
    }

    /// Trees in planters along the kerbs, half way between the lamps, with a bench or a
    /// bin beside some of them.
    pub fn street_trees(&mut self) {
        let begin = self.solids.len();
        let mut r = self.rng(0, 0, 92);
        let cloth = |k: usize| (k as f32 + 0.5) / CLOTHS as f32;
        // Whatever comes down to the street has to stay free.
        let low: Vec<(Vec3, Vec3)> = self.solids.iter().filter(|s| s.collides() && !matches!(s.role, Role::Ground | Role::Building)).map(Solid::aabb).filter(|a| a.0.y < 8.0).collect();
        const FLOOR: f32 = 0.18;
        for i in 0..BLOCKS {
            for j in 0..BLOCKS {
                let share = match District::of_block(i, j) {
                    District::Starter => 0.80,
                    District::Downtown => 0.65,
                    District::Industrial if super::districts::is_yard(i, j) => continue,
                    District::Industrial | District::Construction => 0.18,
                    District::Midtown => 0.72,
                    District::Spire => continue,
                };
                let c = block_center(i, j);
                for side in 0..4 {
                    let (out, along) = [(Vec2::X, Vec2::Y), (Vec2::NEG_X, Vec2::Y), (Vec2::Y, Vec2::X), (Vec2::NEG_Y, Vec2::X)][side];
                    for k in [-25.0, 0.0, 25.0] {
                        let (grows, size, seat) = (r.chance(share), r.range(0.82, 1.18), r.below(5));
                        let p = c + out * (KERB - 1.35) + along * k;
                        let pads = &self.pads;
                        let free = |q: Vec2, room: f32| pads.iter().all(|p| p.pos.y > 8.0 || q.distance(p.pos.xz()) > room + 4.5) && low.iter().all(|(a, b)| q.clamp(Vec2::new(a.x, a.z), Vec2::new(b.x, b.z)).distance(q) > room);
                        if !grows || !free(p, 2.4) {
                            continue;
                        }
                        let at = |q: Vec2, y: f32| Vec3::new(q.x, FLOOR + y, q.y);
                        let flat = |a: f32, y: f32, o: f32| (along.abs() * a + out.abs() * o).extend(y).xzy();
                        self.solids.push(Solid::block(at(p, 0.24), Vec3::new(0.72, 0.24, 0.72), Surface::Concrete, Role::Prop));
                        self.solids.push(Solid::block(at(p, 0.485), Vec3::new(0.62, 0.012, 0.62), Surface::Cloth, Role::Decor).tinted(cloth(BARK)));
                        let tall = 1.35 * size;
                        self.solids.push(Solid::cylinder(at(p, 0.45 + tall), 0.085 * size, tall, Surface::Cloth, Role::Prop).tinted(cloth(BARK)));
                        self.trees.push(Tree { pos: at(p, 0.48), size });
                        let q = p + along * 2.3;
                        if seat < 2 && free(q, 1.6) {
                            self.solids.push(Solid::block(at(q, 0.44), flat(0.85, 0.035, 0.22), Surface::Cloth, Role::Prop).tinted(cloth(BARK)));
                            for e in [-0.62, 0.62] {
                                self.solids.push(Solid::block(at(q + along * e, 0.20), flat(0.04, 0.20, 0.18), Surface::Metal, Role::Decor));
                            }
                        } else if seat == 2 && free(q, 1.0) {
                            self.solids.push(Solid::cylinder(at(q, 0.45), 0.26, 0.45, Surface::Cloth, Role::Prop).tinted(cloth(BIN)));
                            self.solids.push(Solid::cylinder(at(q, 0.93), 0.28, 0.035, Surface::Metal, Role::Decor));
                        }
                    }
                }
            }
        }
        self.clutter_from(begin);
    }

    /// A free spot of radius `size` on a roof, off every line across it.
    pub fn clearing(&self, b: usize, bl: &Building, near: &[(Vec3, Vec3)], taken: &[(Vec2, f32)], size: f32, r: &mut Rng) -> Option<Vec2> {
        let (lo, hi) = (bl.min + size + 1.2, bl.max - size - 1.2);
        if lo.x >= hi.x || lo.y >= hi.y {
            return None;
        }
        let flat = |v: Vec3| Vec2::new(v.x, v.z);
        (0..150).map(|_| Vec2::new(r.range(lo.x, hi.x), r.range(lo.y, hi.y))).find(|p| {
            let tower = bl.tower.is_some_and(|t| (*p - bl.center()).abs().max_element() < t + 6.0 + size);
            !tower
                && self.lanes[b].iter().all(|l| l.distance(*p) > l.w + size + 0.3)
                && taken.iter().all(|(q, s)| q.distance(*p) > s + size + 1.0)
                && near.iter().all(|(a, z)| p.clamp(flat(*a), flat(*z)).distance(*p) > size + 0.8)
                && self.stashes.iter().all(|s| (s.pos.y - bl.roof).abs() > 4.0 || flat(s.pos).distance(*p) > size + 2.0)
                && self.spawns.iter().all(|s| flat(s.pos).distance(*p) > size + 6.0)
                && self.courses.iter().flat_map(|c| &c.gates).all(|g| flat(*g).distance(*p) > size + 4.0)
        })
    }

    /// A short passage over the roof stairs, open at both ends but for the doors. Over a
    /// house one can go into it is the head of the shaft, with a door at one end only.
    fn access_tunnel(&mut self, bl: &Building, p: Vec2, turn: bool, head: bool) {
        let y = bl.roof;
        let half = |along: f32, h: f32, across: f32| if turn { Vec3::new(across, h, along) } else { Vec3::new(along, h, across) };
        let at = |along: f32, h: f32, across: f32| if turn { Vec3::new(p.x + across, y + h, p.y + along) } else { Vec3::new(p.x + along, y + h, p.y + across) };
        let (w, top) = (DOOR.x + 0.22, DOOR.y + 0.35);
        for side in [-1.0, 1.0] {
            self.solids.push(Solid::block(at(0.0, top * 0.5, side * w), half(2.2, top * 0.5, 0.14), Surface::Concrete, Role::Prop));
            // Frames, a strip of light over each door, and a painted threshold.
            self.solids.push(Solid::block(at(side * 2.2, top * 0.5, w - 0.10), half(0.09, top * 0.5, 0.16), Surface::RunnerRed, Role::Decor));
            self.solids.push(Solid::block(at(side * 2.2, top * 0.5, -w + 0.10), half(0.09, top * 0.5, 0.16), Surface::RunnerRed, Role::Decor));
            self.solids.push(Solid::block(at(side * 2.34, top + 0.02, 0.0), half(0.03, 0.05, w), Surface::NeonAmber, Role::Decor));
            self.solids.push(Solid::block(at(side * 3.0, 0.012, 0.0), half(0.55, 0.012, DOOR.x), Surface::RunnerRed, Role::Decor));
            let normal = if turn { Vec3::Z } else { Vec3::X };
            if head && side < 0.0 {
                self.solids.push(Solid::block(at(-2.2, top * 0.5, 0.0), half(0.10, top * 0.5, w), Surface::Concrete, Role::Prop));
                continue;
            }
            // The leaf fills the frame, so that nobody squeezes by.
            self.way_doors.push(Door { pos: at(side * 2.2, 0.0, 0.0), normal, half_width: w - 0.14, height: top, kind: DoorKind::Red });
        }
        self.solids.push(Solid::block(at(0.0, top + 0.10, 0.0), half(2.42, 0.10, w + 0.30), Surface::White, Role::Prop));
        self.solids.push(Solid::block(at(0.0, top - 0.06, 0.0), half(1.7, 0.03, 0.06), Surface::Skylight, Role::Decor));
        if head {
            // Unmistakable enterable rooftop stairwell penthouse crown: glowing cyan perimeter
            // fascia band, illuminated door awning, and bright threshold so rooftop runners can
            // spot openable building access immediately from neighboring roofs.
            self.solids.push(Solid::block(at(0.0, top + 0.25, 0.0), half(2.48, 0.07, w + 0.34), Surface::NeonCyan, Role::Decor));
            self.solids.push(Solid::block(at(2.75, top + 0.02, 0.0), half(0.55, 0.06, w + 0.26), Surface::Metal, Role::Decor));
            self.solids.push(Solid::block(at(2.75, top - 0.05, 0.0), half(0.45, 0.02, w + 0.12), Surface::Lamp, Role::Decor).tinted(0.25));
            self.solids.push(Solid::block(at(3.55, 0.014, 0.0), half(0.18, 0.012, DOOR.x + 0.10), Surface::NeonCyan, Role::Decor));
        }
    }

    /// Landscaped rooftop planter with lush foliage tree (zero bounce pads!).
    fn roof_planter(&mut self, bl: &Building, p: Vec2, r: &mut Rng) {
        let y = bl.roof;
        let size = r.range(0.85, 1.25);
        self.solids.push(Solid::from_min_max(Vec3::new(p.x - 1.5, y, p.y - 1.5), Vec3::new(p.x + 1.5, y + 0.42, p.y + 1.5), Surface::Wood, Role::Prop).tinted(0.28));
        self.solids.push(Solid::from_min_max(Vec3::new(p.x - 1.32, y + 0.42, p.y - 1.32), Vec3::new(p.x + 1.32, y + 0.48, p.y + 1.32), Surface::Grass, Role::Decor));
        let tall = 1.35 * size;
        self.solids.push(Solid::cylinder(Vec3::new(p.x, y + 0.45 + tall, p.y), 0.085 * size, tall, Surface::Wood, Role::Prop).tinted(0.35));
        self.trees.push(Tree {
            pos: Vec3::new(p.x, y + 0.46, p.y),
            size,
        });
    }

    /// Orbs hung on wires between houses on either side of a street, high enough to
    /// swing under and low enough to reach from the roofs.
    fn anchor_spots(&mut self) {
        let mut r = self.rng(0, 0, 90);
        let all = self.buildings.clone();
        let blocks = Blocks::new(&self.solids);
        for (i, p) in all.iter().enumerate() {
            for (j, q) in all.iter().enumerate() {
                if (p.block.0 - q.block.0).abs() > 1 || (p.block.1 - q.block.1).abs() > 1 {
                    continue;
                }
                for axis in 0..2 {
                    let gap = q.min[axis] - p.max[axis];
                    let (lo, hi) = (p.min[1 - axis].max(q.min[1 - axis]) + 3.0, p.max[1 - axis].min(q.max[1 - axis]) - 3.0);
                    if !(8.0..30.0).contains(&gap) || hi - lo < 5.0 {
                        continue;
                    }
                    let canyon = [p, q].iter().any(|b| matches!(b.district, District::Downtown | District::Spire | District::Midtown));
                    if !r.chance(if canyon { 0.95 } else { 0.55 }) {
                        continue;
                    }
                    let y = p.roof.min(q.roof) + r.range(4.5, 7.5);
                    let at = |edge: f32, s: f32, y: f32| if axis == 0 { Vec3::new(edge, y, s) } else { Vec3::new(s, y, edge) };
                    let s = r.range(lo, hi);
                    let spot = at((p.max[axis] + q.min[axis]) * 0.5, s, y);
                    // Clear of bridges, booms, cables and each other.
                    let clear = self.anchors.iter().all(|a| a.distance(spot) > 22.0)
                        && blocks.at(spot).iter().all(|(a, z)| spot.clamp(*a, *z).distance(spot) > 2.4)
                        && self.zips.iter().all(|z| {
                            let t = (spot - z.a).dot(z.dir()).clamp(0.0, z.length());
                            spot.distance(z.a + z.dir() * t) > 5.0
                        });
                    if !clear {
                        continue;
                    }
                    self.anchors.push(spot);
                    // The wires end in the wall of a taller house, or on a mast at the
                    // edge of a lower one.
                    for (house, edge, inward) in [(i, p.max[axis], -0.35), (j, q.min[axis], 0.35)] {
                        let roof = all[house].roof;
                        let end = if roof > y + 1.0 { at(edge, s, y + 0.8) } else { at(edge + inward, s, y + 0.9) };
                        if roof <= y + 1.0 {
                            self.solids.push(Solid::cylinder(at(edge + inward, s, (roof + y + 1.0) * 0.5), 0.05, (y + 1.0 - roof) * 0.5, Surface::Metal, Role::Decor));
                        }
                        self.cable(end, spot + Vec3::Y * ORB, 0.022, Surface::Metal);
                    }
                }
            }
        }
    }
}
