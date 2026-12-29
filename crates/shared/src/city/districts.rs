//! The outer city: Midtown and its neon, the harbour with its container yard and
//! cranes, and the building sites up north with the tower that is still going up.

use super::r#gen::{Gen, Lane};
use super::pieces::{Face, Piece};
use super::{BLOCKS, District, HALF_EXTENT, Kit, Level, Link, LinkKind, PITCH, WATER, block_center};
use crate::bot::{Leg, Waypoint};
use crate::world::{CLOTHS, Role, Solid, Surface};
use glam::{Quat, Vec2, Vec3};

/// Half size and roof height of each stage of the tower under construction.
pub const STOREYS: [(f32, f32); 4] = [(38.0, 30.0), (29.0, 67.0), (21.0, 92.6), (14.0, 117.6)];
/// Where its crane has its arm.
pub const JIB: f32 = 146.0;
/// Height of one container, and of the arms of the harbour cranes.
const BOX: f32 = 2.59;
const BOOM: f32 = 36.0;
/// From here on west there is water.
pub const QUAY: f32 = -HALF_EXTENT - 25.0;

/// The block with the unfinished tower.
pub fn site() -> (i32, i32) {
    (BLOCKS / 2, 1)
}

/// Blocks with containers instead of houses.
pub fn is_yard(i: i32, j: i32) -> bool {
    i < 2 && District::of_block(i, j) == District::Industrial
}

impl Gen {
    pub fn midtown_block(&mut self, i: i32, j: i32, c: Vec2) {
        let mut r = self.block_rng(i, j, 4);
        let base = 27.0 + 17.0 * self.noise(c, 240.0, 41);
        for gx in 0..2 {
            for gz in 0..3 {
                let o = c + Vec2::new((gx as f32 - 0.5) * 42.0, (gz as f32 - 1.0) * 28.0);
                let half = Vec2::new(r.range(17.0, 18.0), r.range(10.6, 11.6));
                let roof = base + (r.below(5) as f32 - 2.0) * 1.5 + self.noise(o, 70.0, 42) * 2.0;
                let surface = *r.pick(&[Surface::FacadePanel, Surface::FacadeGlass, Surface::FacadeBrick, Surface::FacadeConcrete]);
                let tint = r.f();
                self.building((i, j), District::Midtown, o - half, o + half, roof, surface, tint);
            }
        }
    }

    /// Concrete frames without walls, in various states.
    pub fn construction_block(&mut self, i: i32, j: i32, c: Vec2) {
        let mut r = self.block_rng(i, j, 5);
        let base = 26.0 + 16.0 * self.noise(c, 230.0, 51);
        for gx in 0..2 {
            for gz in 0..2 {
                let o = c + (Vec2::new(gx as f32, gz as f32) - 0.5) * 42.0;
                let half = Vec2::new(r.range(17.2, 18.2), r.range(17.2, 18.2));
                let roof = base + (r.below(5) as f32) * 1.7;
                let surface = *r.pick(&[Surface::FacadeFrame, Surface::FacadeFrame, Surface::FacadeFrame, Surface::FacadeConcrete]);
                let tint = r.range(0.46, 1.0);
                self.building((i, j), District::Construction, o - half, o + half, roof, surface, tint);
            }
        }
    }

    /// Stacks of containers, three containers long and as high as the crane left them.
    pub fn yard_block(&mut self, i: i32, j: i32, c: Vec2) {
        let mut r = self.block_rng(i, j, 6);
        for gx in 0..2 {
            for gz in 0..3 {
                let o = c + Vec2::new((gx as f32 - 0.5) * 42.0, (gz as f32 - 1.0) * 27.5);
                let half = Vec2::new(18.3, 9.8);
                let roof = BOX * (5 + r.below(3)) as f32;
                self.building((i, j), District::Industrial, o - half, o + half, roof, Surface::Crates, r.f());
            }
        }
    }

    /// The edge of the city to the west: a quay, and water as far as the eye reaches.
    pub fn harbour(&mut self) {
        let long = (BLOCKS + 6) as f32 * PITCH * 0.5;
        let n = BLOCKS + 6;
        for k in 0..n {
            let z = -long + (k as f32 + 0.5) * PITCH;
            // The quay in pieces, and the bottom, far below the surface.
            let slab = |x0: f32, x1: f32, y0: f32, y1: f32, s: Surface| Solid::from_min_max(Vec3::new(x0, y0, z - PITCH * 0.5), Vec3::new(x1, y1, z + PITCH * 0.5), s, Role::Ground);
            self.solids.push(slab(QUAY, -HALF_EXTENT, -6.0, 0.0, Surface::Asphalt));
            self.solids.push(slab(QUAY - 0.05, QUAY, -6.0, -0.02, Surface::Concrete));
            for m in 0..4 {
                self.solids.push(slab(QUAY - (m + 1) as f32 * PITCH, QUAY - m as f32 * PITCH, -7.0, -6.0, Surface::Concrete));
            }
            // Coping stones, ladders of tyres, and something to tie a ship to.
            self.solids.push(Solid::block(Vec3::new(QUAY + 0.45, 0.12, z), Vec3::new(0.45, 0.12, PITCH * 0.5 - 0.02), Surface::Concrete, Role::Prop));
            for m in 0..5 {
                let z = z + (m as f32 - 2.0) * 20.0;
                self.solids.push(Solid::cylinder(Vec3::new(QUAY + 1.6, 0.36, z), 0.20, 0.36, Surface::Metal, Role::Prop));
                self.solids.push(Solid::cylinder(Vec3::new(QUAY + 1.6, 0.76, z), 0.30, 0.07, Surface::Metal, Role::Decor));
                self.solids.push(Solid::block(Vec3::new(QUAY - 0.2, -0.75, z + 6.0), Vec3::new(0.16, 0.7, 0.45), Surface::Cloth, Role::Decor).tinted(0.01));
            }
        }
        for a in 0..9 {
            for b in -4..n + 4 {
                let c = Vec3::new(QUAY - (a as f32 + 0.5) * PITCH, WATER, -long + (b as f32 + 0.5) * PITCH);
                self.solids.push(Solid::block(c, Vec3::new(PITCH * 0.5, 0.02, PITCH * 0.5), Surface::Water, Role::Decor));
            }
        }
        // Whoever goes in is out, so nothing but the bottom is solid out there.
        let mut r = self.block_rng(0, 0, 61);
        for k in 0..3 {
            self.ship(Vec2::new(QUAY - 24.0 - 3.0 * k as f32, -640.0 + 330.0 * k as f32), &mut r);
        }
    }

    /// A freighter at the quay, to look at only.
    fn ship(&mut self, at: Vec2, r: &mut crate::rng::Rng) {
        let b = |x: f32, y: f32, z: f32, h: Vec3, s: Surface| Solid::block(Vec3::new(at.x + x, y, at.y + z), h, s, Role::Decor);
        let cloth = |k: usize| (k as f32 + 0.5) / CLOTHS as f32;
        let hull = [3, 4, 0][r.below(3)];
        self.solids.push(b(0.0, 1.6, 0.0, Vec3::new(9.0, 3.4, 52.0), Surface::Cloth).tinted(cloth(hull)));
        self.solids.push(b(0.0, 4.4, 58.0, Vec3::new(6.2, 1.2, 8.0), Surface::Cloth).tinted(cloth(hull)));
        self.solids.push(b(0.0, 2.6, 56.0, Vec3::new(7.2, 2.6, 6.0), Surface::Cloth).tinted(cloth(hull)));
        self.solids.push(b(0.0, -1.2, 0.0, Vec3::new(9.04, 0.5, 52.04), Surface::Cloth).tinted(cloth(4)));
        self.solids.push(b(0.0, 11.0, -44.0, Vec3::new(7.4, 6.2, 4.5), Surface::White));
        self.solids.push(b(0.0, 15.2, -39.44, Vec3::new(7.0, 0.8, 0.06), Surface::Skylight));
        self.solids.push(b(0.0, 17.6, -44.0, Vec3::new(9.0, 0.25, 2.0), Surface::White));
        self.solids.push(Solid::cylinder(Vec3::new(at.x, 20.5, at.y - 46.0), 1.3, 3.0, Surface::RunnerOrange, Role::Decor));
        for row in 0..7 {
            let high = 2 + r.below(4);
            let h = BOX * high as f32 * 0.5;
            self.solids.push(b(0.0, 5.0 + h, -30.0 + 12.6 * row as f32, Vec3::new(8.5, h, 6.1), Surface::Crates).tinted(r.f()));
        }
    }

    /// Cranes that load the ships. Their arms reach from over the yard out over the
    /// water, and one can run all the way.
    pub fn harbour_cranes(&mut self) {
        for j in (1..BLOCKS).step_by(2).filter(|j| is_yard(0, *j)) {
            let c = block_center(0, j);
            // The stack in the middle, on the side of the water.
            let Some(stack) = (0..self.buildings.len()).find(|&b| {
                let bl = &self.buildings[b];
                bl.block == (0, j) && bl.center().x < c.x && (bl.center().y - c.y).abs() < 2.0
            }) else {
                continue;
            };
            let z = c.y;
            let roof = self.buildings[stack].roof;
            let (inner, outer) = (-HALF_EXTENT + 29.0, QUAY - 58.0);
            let y = BOOM;
            let bar = |x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, s: Surface, role: Role| {
                Solid::from_min_max(Vec3::new(x0.min(x1), y0, z + z0), Vec3::new(x0.max(x1), y1, z + z1), s, role)
            };
            let paint = [Surface::RunnerCyan, Surface::RunnerOrange, Surface::RunnerRed][j as usize / 2 % 3];
            // Deck of the arm, with a hole over the water where it folds up.
            let fold = QUAY - 6.0;
            for (a, b) in [(inner, fold), (fold - 4.4, outer)] {
                self.solids.push(bar(a, b, y - 0.45, y, -1.5, 1.5, Surface::Metal, Role::Route));
                for side in [-1.0f32, 1.0] {
                    let (z0, z1) = (side * 1.62 - 0.12, side * 1.62 + 0.12);
                    self.solids.push(bar(a, b, y - 1.5, y + 0.22, z0, z1, paint, Role::Route));
                    let n = ((a - b) / 3.2) as i32;
                    for k in 0..=n {
                        let x = a - (a - b) * k as f32 / n as f32;
                        self.solids.push(bar(x - 0.03, x + 0.03, y + 0.2, y + 1.15, side * 1.62 - 0.03, side * 1.62 + 0.03, Surface::Metal, Role::Decor));
                    }
                    self.solids.push(bar(a, b, y + 1.12, y + 1.18, side * 1.62 - 0.03, side * 1.62 + 0.03, Surface::Metal, Role::Decor));
                }
            }
            // Four legs that straddle the road of the quay, tied together above the cars.
            let (front, back) = (QUAY + 3.0, -HALF_EXTENT + 8.9);
            for x in [front, back] {
                for side in [-1.0f32, 1.0] {
                    self.solids.push(bar(x - 0.75, x + 0.75, 0.0, y - 0.45, side * 8.0 - 0.75, side * 8.0 + 0.75, paint, Role::Building));
                    self.solids.push(bar(x - 1.3, x + 1.3, 0.0, 1.1, side * 8.0 - 1.6, side * 8.0 + 1.6, Surface::Metal, Role::Prop));
                }
                self.solids.push(bar(x - 0.6, x + 0.6, y - 2.0, y - 0.5, -8.0, 8.0, paint, Role::Route));
                self.solids.push(bar(x - 0.45, x + 0.45, 12.4, 13.6, -8.0, 8.0, paint, Role::Route));
            }
            for side in [-1.0f32, 1.0] {
                self.solids.push(bar(front, back, 12.4, 13.6, side * 8.0 - 0.45, side * 8.0 + 0.45, paint, Role::Route));
                let (a, b) = (Vec3::new(front, 13.0, z + side * 8.0), Vec3::new(back, y - 1.4, z + side * 8.0));
                self.cable(a, b, 0.32, paint);
            }
            // Machinery across the deck: up, over and down again.
            let house = -HALF_EXTENT - 2.0;
            self.solids.push(bar(house - 4.0, house + 4.0, y, y + 2.5, -1.5, 1.5, Surface::White, Role::Route));
            self.solids.push(bar(house - 4.02, house + 4.02, y + 2.1, y + 2.3, -1.52, 1.52, paint, Role::Decor));
            for k in 0..4 {
                let x = house - 3.0 + 2.0 * k as f32;
                self.solids.push(bar(x - 0.6, x + 0.6, y + 0.7, y + 1.6, 1.5, 1.54, Surface::Metal, Role::Decor));
            }
            // The mast above the front legs, and the stays that hold the arm.
            let top = Vec3::new(front, y + 17.0, z);
            for side in [-1.0f32, 1.0] {
                let foot = Vec3::new(front, y, z + side * 7.6);
                self.cable(foot, top, 0.42, paint);
                for x in [outer + 6.0, outer + 26.0, inner - 4.0] {
                    self.cable(top, Vec3::new(x, y + 0.2, z + side * 1.62), 0.07, Surface::Metal);
                }
            }
            self.solids.push(Solid::block(top + Vec3::Y * 0.4, Vec3::splat(0.35), Surface::Beacon, Role::Decor));
            // What hangs below: the cabin, and a container on its way.
            let x = fold - 26.0;
            self.solids.push(bar(x - 1.4, x + 1.4, y - 3.6, y - 1.6, -1.1, 1.1, Surface::White, Role::Decor));
            self.solids.push(bar(x - 1.42, x + 1.42, y - 3.2, y - 2.2, -1.12, 1.12, Surface::Skylight, Role::Decor));
            for (dx, dz) in [(-1.0, -4.0), (1.0, -4.0), (-1.0, 4.0), (1.0, 4.0)] {
                self.cable(Vec3::new(x + 6.0 + dx, y - 1.5, z + dz * 0.3), Vec3::new(x + 6.0 + dx, y - 13.0, z + dz), 0.03, Surface::Metal);
            }
            self.solids.push(Solid::block(Vec3::new(x + 6.0, y - 14.4, z), Vec3::new(1.22, BOX * 0.5, 6.1), Surface::Cloth, Role::Decor).tinted(0.55));

            // Up there from the stack via a steel catwalk + vertical lattice Truss ladder on the south edge (clear of stack-to-stack runs!).
            let from = Vec3::new(inner + 12.5, roof, z);
            let to = Vec3::new(inner - 6.5, y, z);
            let leg_x = inner + 0.05;
            let tz = z - 1.3;
            self.solids.push(Solid::from_min_max(Vec3::new(leg_x, roof - 0.30, z - 1.8), Vec3::new(from.x + 1.5, roof, z + 1.1), Surface::Metal, Role::Route));
            self.trusses.push(crate::world::Truss {
                base: Vec3::new(leg_x, roof, tz),
                height: (y - roof + 0.15).max(3.0),
                normal: Vec3::X,
                half_width: 0.42,
                pipe: false,
            });
            let v = |p: Vec3| Vec2::new(p.x, p.z);
            self.lanes[stack].push(Lane { a: v(from), b: v(from) + Vec2::new(5.5, 0.0), w: 2.2 });
            let run = |x: f32, y: f32, leg: Leg| Waypoint::new(Vec3::new(x, y, z), leg);
            let path = vec![
                run(from.x + 5.0, roof, Leg::Run),
                Waypoint::new(Vec3::new(leg_x + 0.85, roof, tz), Leg::Run),
                run(to.x, y, Leg::Truss),
                run(house + 12.0, y, Leg::Run),
                run(house + 2.6, y + 2.5, Leg::Climb),
                run(house - 2.8, y + 2.5, Leg::Run),
                run(house - 8.0, y, Leg::Run),
                run(fold + 2.2, y, Leg::Run),
                run(fold - 8.0, y, Leg::Jump),
                run(outer + 6.0, y, Leg::Run),
            ];
            self.links.push(Link { kind: LinkKind::Climb, from: stack, to: stack, path });
            self.high_points.push((Vec3::new(outer + 3.0, y, z), stack));
        }
    }

    /// The foot of the unfinished tower, a house like any other to its neighbours.
    pub fn site_base(&mut self, i: i32, j: i32, c: Vec2) {
        let (half, roof) = STOREYS[0];
        let half = Vec2::splat(half);
        self.site = self.building((i, j), District::Construction, c - half, c + half, roof, Surface::FacadeFrame, 0.8);
        self.buildings[self.site].tower = Some(STOREYS[1].0);
    }

    /// Bare floors, columns and beams, three climbs of shafts between them, and at the top
    /// the crane that is building it, with its arm to run out on.
    pub fn megatower(&mut self) {
        let c = self.buildings[self.site].center();
        let mut path: Vec<Waypoint> = Vec::new();
        let mut climbs = Vec::new();
        for w in STOREYS.windows(2) {
            let ((_, y0), (half, y1)) = (w[0], w[1]);
            self.solids.push(
                Solid::from_min_max(Vec3::new(c.x - half, y0 - 0.5, c.y - half), Vec3::new(c.x + half, y1, c.y + half), Surface::FacadeFrame, Role::Building).tinted(0.8),
            );
            // Steel at the corners, and a floor that sticks out under each terrace.
            for (sx, sz) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                let at = Vec3::new(c.x + sx * half, (y0 + y1) * 0.5, c.y + sz * half);
                for flange in [Vec3::new(0.32, 0.0, 0.05), Vec3::new(0.05, 0.0, 0.32)] {
                    self.solids.push(Solid::block(at, flange + Vec3::Y * ((y1 - y0) * 0.5 + 0.3), Surface::RunnerOrange, Role::Decor));
                }
            }
            for side in 0..4 {
                let f = Face::of(c, Vec2::splat(half), side);
                self.solids.push(f.block([-f.half, f.half], [0.0, 0.10], [y1 - 0.5, y1 - 0.02], Surface::Metal, Role::Decor));
            }
        }
        use Piece::*;
        let plans: [(usize, f32, &[Piece]); 3] = [
            (1, -26.0, &[Chimney, Scaffold, Chimney]),
            (3, -20.0, &[Chimney, Wallrun, Chimney]),
            (2, -12.0, &[Chimney, Scaffold]),
        ];
        for (k, (side, s0, seq)) in plans.into_iter().enumerate() {
            let (half, y1) = STOREYS[k + 1];
            let f = Face::of(c, Vec2::splat(half), side);
            let part = self.face_climb(f, s0, STOREYS[k].1, y1, seq);
            if let Some(last) = path.last().map(|w| w.pos) {
                let gap = STOREYS[k].0 - half;
                self.around_at(&mut path, c, last, part[0].pos, half + gap * 0.68);
            }
            climbs.push(part.clone());
            path.extend(part);
        }

        // The crane stands on the top floor: platforms round its mast, then the arm.
        let y0 = STOREYS[3].1;
        let core = 1.5;
        let mast = |x0: f32, x1: f32, y0: f32, y1: f32, z0: f32, z1: f32, s: Surface, role: Role| Solid::from_min_max(Vec3::new(c.x + x0, y0, c.y + z0), Vec3::new(c.x + x1, y1, c.y + z1), s, role);
        self.solids.push(mast(-core, core, y0 - 0.5, JIB - 0.6, -core, core, Surface::RunnerYellow, Role::Building));
        let last = path.last().expect("three climbs").pos;
        let steps = 9;
        let rise = (JIB - y0) / (steps + 1) as f32;
        let ring = core + 1.5;
        let corner = |k: usize| {
            let (x, z) = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][k % 4];
            Vec3::new(c.x + x * ring, 0.0, c.y + z * ring)
        };
        let start = corner(0) + Vec3::new(-3.4, y0, 0.0);
        self.around_at(&mut path, c, last, start, 6.4);
        path.push(Waypoint::new(start, Leg::Run));
        let mut wind = vec![Waypoint::new(start, Leg::Run)];
        for k in 0..steps {
            let top = y0 + rise * (k + 1) as f32;
            let at = corner(k) + Vec3::Y * (top - 0.15);
            self.solids.push(Solid::block(at, Vec3::new(1.5, 0.15, 1.5), Surface::Metal, Role::Route));
            self.solids.push(Solid::block(at + Vec3::Y * 0.16, Vec3::new(1.5, 0.006, 0.10), Surface::RunnerOrange, Role::Decor));
            wind.push(Waypoint::new(at + Vec3::Y * 0.15, Leg::Ledge));
        }
        // A cage round the mast with a hole over the last platform, then the arm, south.
        let (tail, tip) = (-16.0, 46.0);
        self.solids.push(mast(-core, core, JIB - 0.6, JIB, -core, core, Surface::Metal, Role::Route));
        self.solids.push(mast(-1.1, 1.1, JIB - 0.45, JIB, core, tip, Surface::Metal, Role::Route));
        self.solids.push(mast(core, 6.0, JIB - 0.45, JIB, -1.4, core + 1.4, Surface::Metal, Role::Route));
        self.solids.push(mast(-1.3, 1.3, JIB - 0.45, JIB, tail, -core, Surface::Metal, Role::Route));
        self.solids.push(mast(-1.6, 1.6, JIB - 3.4, JIB - 0.45, tail, tail + 3.4, Surface::Concrete, Role::Route));
        for side in [-1.0f32, 1.0] {
            self.solids.push(mast(side * 1.12 - 0.08, side * 1.12 + 0.08, JIB - 1.7, JIB + 0.16, core + 0.4, tip, Surface::RunnerYellow, Role::Decor));
            for k in 0..14 {
                let z = 4.0 + 3.0 * k as f32;
                let lean = if k % 2 == 0 { 0.75 } else { -0.75 };
                self.solids.push(Solid::block(Vec3::new(c.x + side * 1.12, JIB - 0.9, c.y + z), Vec3::new(0.05, 1.15, 0.05), Surface::RunnerYellow, Role::Decor).rotated(Quat::from_rotation_x(lean)));
            }
        }
        let head = Vec3::new(c.x, JIB + 9.0, c.y);
        for (dx, dz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
            self.cable(Vec3::new(c.x + dx * 1.3, JIB, c.y + dz * 1.3), head, 0.12, Surface::RunnerYellow);
        }
        for z in [tip - 3.0, tip - 20.0, tail + 1.5] {
            self.cable(head, Vec3::new(c.x, JIB + 0.1, c.y + z), 0.05, Surface::Metal);
        }
        self.solids.push(Solid::block(head + Vec3::Y * 0.4, Vec3::splat(0.4), Surface::Beacon, Role::Decor));
        self.solids.push(Solid::block(Vec3::new(c.x, JIB + 0.25, c.y + tip - 0.3), Vec3::splat(0.22), Surface::Beacon, Role::Decor));
        // From the last platform up to the cage on the side of the arm.
        let end = corner(steps - 1);
        let dx = (end.x - c.x).signum();
        let dz = (end.z - c.y).signum();
        self.solids.push(Solid::block(Vec3::new(c.x + dx * 3.2, JIB - 0.225, c.y + dz * 5.2), Vec3::new(1.4, 0.225, 1.5), Surface::Metal, Role::Route));
        wind.push(Waypoint::new(Vec3::new(c.x + dx * 3.0, JIB, c.y + dz * 4.6), Leg::Ledge));
        path.extend(wind.iter().skip(1).copied());
        climbs.push(wind);
        // Round over the cage: straight there leads through the hole in it.
        path.extend([Vec3::new(c.x, JIB, c.y + dz * 4.6), Vec3::new(c.x, JIB, c.y)].map(|p| Waypoint::new(p, Leg::Run)));
        let arm = [Vec3::new(c.x, JIB, c.y + 5.2), Vec3::new(c.x, JIB, c.y + tip - 4.0)];
        path.extend(arm.map(|p| Waypoint::new(p, Leg::Run)));

        let base = path[0].pos;
        let mut gates = vec![base];
        for part in &climbs {
            gates.push(part[part.len() / 2].pos);
            gates.push(part.last().expect("climbs have steps").pos);
        }
        gates.push(arm[1]);
        let begin = base + Vec3::new(0.0, 0.0, 4.0);
        let mut full = vec![Waypoint::new(begin, Leg::Run)];
        full.extend(path);
        self.course("Megatower Climb", "Shafts, girders and out on the arm of the crane", Level::Advanced, Kit::None, District::Construction, gates, full);
        for part in &climbs {
            self.links.push(Link { kind: LinkKind::Chimney, from: self.site, to: self.site, path: part.clone() });
        }
        self.high_points.push((Vec3::new(c.x, JIB, c.y + tip - 1.5), self.site));
    }

    /// Neon of Midtown: blades on the walls, screens over the street, tubes along edges.
    pub fn neon(&mut self) {
        const TUBE: [Surface; 4] = [Surface::NeonPink, Surface::NeonCyan, Surface::NeonAmber, Surface::NeonPink];
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            if bl.district != District::Midtown {
                continue;
            }
            let mut r = self.rng(b as i64, 0, 84);
            let half = (bl.max - bl.min) * 0.5;
            for side in 0..4 {
                let f = Face::of(bl.center(), half, side);
                // Only where there is a street to be seen from, and nobody runs along.
                let c = block_center(bl.block.0, bl.block.1);
                if (f.o - c).dot(f.n) < 36.0 {
                    continue;
                }
                let color = *r.pick(&TUBE);
                if r.chance(0.75) {
                    // A blade: a tall box out from the wall with tubes down both edges.
                    let s = r.range(-f.half + 1.5, f.half - 1.5);
                    let top = bl.roof - r.range(4.5, 7.0);
                    let low = (top - r.range(7.0, 13.0)).max(7.0);
                    self.solids.push(f.block([s - 0.14, s + 0.14], [0.35, 1.75], [low, top], Surface::Cloth, Role::Decor).tinted(0.01));
                    for d in [0.32, 1.78] {
                        self.solids.push(f.block([s - 0.17, s + 0.17], [d - 0.035, d + 0.035], [low - 0.05, top + 0.05], color, Role::Decor));
                    }
                    let n = ((top - low) / 1.5) as i32;
                    for k in 0..n {
                        let y = low + 0.6 + k as f32 * 1.5;
                        let w = 0.28 + 0.24 * r.f();
                        let mark = if r.chance(0.7) { color } else { Surface::Skylight };
                        self.solids.push(f.block([s - 0.16, s + 0.16], [1.05 - w, 1.05 + w], [y, y + 0.55 + 0.4 * r.f()], mark, Role::Decor));
                    }
                }
                if r.chance(0.45) && f.half > 9.0 {
                    // A lit poster across several floors.
                    let (w, h) = (f.half.min(11.0) * 0.72, f.half.min(11.0) * 0.36);
                    let y = (bl.roof - 9.0 - h).max(8.5 + h);
                    let s = r.range(-f.half + w + 0.6, f.half - w - 0.6);
                    if y + h < bl.roof - 2.0 {
                        let brand = (r.below(8) as f32 + 0.5) / 8.0;
                        self.solids.push(f.block([s - w, s + w], [0.12, 0.24], [y - h, y + h], Surface::Sign, Role::Decor).tinted(brand));
                        for e in [-1.0f32, 1.0] {
                            self.solids.push(f.block([s - w - 0.1, s + w + 0.1], [0.10, 0.30], [y + e * h - 0.05, y + e * h + 0.05], color, Role::Decor));
                            self.solids.push(f.block([s + e * w - 0.05, s + e * w + 0.05], [0.10, 0.30], [y - h, y + h], color, Role::Decor));
                        }
                    }
                }
            }
        }
    }
}
