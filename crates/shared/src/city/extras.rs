//! Things to play with that no route depends on: anchor spots over the canyons,
//! access tunnels with doors to run through, and bounce pyramids. All of it goes in
//! last, from its own random streams, wherever nothing else is.

use super::r#gen::Gen;
use super::{Building, District};
use crate::rng::Rng;
use crate::world::{Door, Pad, Role, Solid, Surface};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::TAU;

/// Radius of the orb at an anchor spot, for whoever draws it.
pub const ORB: f32 = 0.42;
/// Inner size of a door in an access tunnel.
const DOOR: Vec2 = Vec2::new(0.95, 2.25);

impl Gen {
    pub fn extras(&mut self) {
        self.anchor_spots();
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            let mut r = self.rng(b as i64, 0, 91);
            // What already stands on this roof.
            let near: Vec<(Vec3, Vec3)> = self
                .solids
                .iter()
                .filter(|s| s.collides())
                .map(Solid::aabb)
                .filter(|(lo, hi)| hi.y > bl.roof + 0.05 && lo.y < bl.roof + 4.0 && lo.x < bl.max.x && hi.x > bl.min.x && lo.z < bl.max.y && hi.z > bl.min.y)
                .collect();
            let mut taken: Vec<(Vec2, f32)> = Vec::new();
            if r.chance(0.95)
                && let Some(p) = self.clearing(b, &bl, &near, &taken, 4.2, &mut r)
            {
                taken.push((p, 4.2));
                self.access_tunnel(&bl, p, &mut r);
            }
            if r.chance(0.40)
                && let Some(p) = self.clearing(b, &bl, &near, &taken, 1.6, &mut r)
            {
                self.bounce_pyramid(&bl, p);
            }
        }
    }

    /// A free spot of radius `size` on a roof, off every line across it.
    fn clearing(&self, b: usize, bl: &Building, near: &[(Vec3, Vec3)], taken: &[(Vec2, f32)], size: f32, r: &mut Rng) -> Option<Vec2> {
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

    /// A short passage over the roof stairs, open at both ends but for the doors.
    fn access_tunnel(&mut self, bl: &Building, p: Vec2, r: &mut Rng) {
        let turn = r.chance(0.5);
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
            self.way_doors.push(Door { pos: at(side * 2.2, 0.0, 0.0), normal, half_width: DOOR.x, height: DOOR.y });
        }
        self.solids.push(Solid::block(at(0.0, top + 0.10, 0.0), half(2.42, 0.10, w + 0.30), Surface::White, Role::Prop));
        self.solids.push(Solid::block(at(0.0, top - 0.06, 0.0), half(1.7, 0.03, 0.06), Surface::Skylight, Role::Decor));
    }

    /// A green pyramid that throws whoever lands on it straight up.
    fn bounce_pyramid(&mut self, bl: &Building, p: Vec2) {
        let at = |h: f32| Vec3::new(p.x, bl.roof + h, p.y);
        self.solids.push(Solid::block(at(0.11), Vec3::new(1.35, 0.11, 1.35), Surface::Metal, Role::Prop));
        for k in 0..5 {
            let k = k as f32;
            self.solids.push(Solid::block(at(0.28 + k * 0.13), Vec3::new(1.18 - k * 0.24, 0.065, 1.18 - k * 0.24), if k as i32 % 2 == 0 { Surface::NeonGreen } else { Surface::Metal }, Role::Decor));
        }
        self.pads.push(Pad { pos: at(0.22), radius: 1.0, launch: Vec3::Y * 17.5 });
    }

    /// Orbs hung on wires between houses on either side of a street, high enough to
    /// swing under and low enough to reach from the roofs.
    fn anchor_spots(&mut self) {
        let mut r = self.rng(0, 0, 90);
        let all = self.buildings.clone();
        for (i, p) in all.iter().enumerate() {
            for (j, q) in all.iter().enumerate() {
                for axis in 0..2 {
                    let gap = q.min[axis] - p.max[axis];
                    let (lo, hi) = (p.min[1 - axis].max(q.min[1 - axis]) + 3.0, p.max[1 - axis].min(q.max[1 - axis]) - 3.0);
                    if !(8.0..30.0).contains(&gap) || hi - lo < 5.0 {
                        continue;
                    }
                    let canyon = [p, q].iter().any(|b| matches!(b.district, District::Downtown | District::Spire));
                    if !r.chance(if canyon { 0.95 } else { 0.55 }) {
                        continue;
                    }
                    let y = p.roof.min(q.roof) + r.range(4.5, 7.5);
                    let at = |edge: f32, s: f32, y: f32| if axis == 0 { Vec3::new(edge, y, s) } else { Vec3::new(s, y, edge) };
                    let s = r.range(lo, hi);
                    let spot = at((p.max[axis] + q.min[axis]) * 0.5, s, y);
                    // Clear of bridges, booms, cables and each other.
                    let clear = self.anchors.iter().all(|a| a.distance(spot) > 22.0)
                        && self.solids.iter().filter(|s| s.collides()).all(|b| {
                            let (a, z) = b.aabb();
                            spot.clamp(a, z).distance(spot) > 2.4
                        })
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
                    // A hoop round the orb, facing along the street.
                    for k in 0..12 {
                        let a = k as f32 / 12.0 * TAU;
                        let (sin, cos) = a.sin_cos();
                        let out = if axis == 0 { Vec3::new(cos, sin, 0.0) } else { Vec3::new(0.0, sin, cos) };
                        let along = if axis == 0 { Vec3::new(-sin, cos, 0.0) } else { Vec3::new(0.0, cos, -sin) };
                        let rot = Quat::from_rotation_arc(Vec3::Y, along);
                        self.solids.push(Solid::cylinder(spot + out * 0.78, 0.028, 0.215, Surface::Metal, Role::Decor).rotated(rot));
                    }
                }
            }
        }
    }
}
