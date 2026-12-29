//! What makes roofs and streets look used: machines in cages, tanks on trusses, dishes,
//! fire escapes, bus stops, vending machines, and signs that say where one is.
//!
//! Things made of many pieces have one plain block inside that is all there is to bump
//! into.

use super::r#gen::Gen;
use super::pieces::Face;
use super::{BLOCKS, District, KERB, PITCH, block_center};
use crate::rng::Rng;
use crate::world::{BARK, CLOTHS, Role, Solid, Surface};
use glam::{Quat, Vec2, Vec3, Vec3Swizzles};
use std::f32::consts::{FRAC_PI_4, TAU};

/// Names on the signs, in the order of [`District::ALL`].
pub const PLATES: usize = 8;

fn cloth(k: usize) -> f32 {
    (k as f32 + 0.5) / CLOTHS as f32
}

/// A place with a direction: along `a`, up, and across.
#[derive(Clone, Copy)]
pub struct Spot {
    pub at: Vec3,
    pub turn: bool,
}

impl Spot {
    fn p(&self, a: f32, h: f32, b: f32) -> Vec3 {
        self.at + if self.turn { Vec3::new(b, h, a) } else { Vec3::new(a, h, b) }
    }
    fn h(&self, a: f32, h: f32, b: f32) -> Vec3 {
        if self.turn { Vec3::new(b, h, a) } else { Vec3::new(a, h, b) }
    }
    fn block(&self, c: [f32; 3], h: [f32; 3], s: Surface, role: Role) -> Solid {
        Solid::block(self.p(c[0], c[1], c[2]), self.h(h[0], h[1], h[2]), s, role)
    }
}

impl Gen {
    /// An air handler on skids: panels behind mesh, a fan under a guard, and a duct that
    /// bends down through the roof.
    pub fn hvac(&mut self, s: Spot) {
        let mut out = vec![s.block([0.0, 0.55, 0.0], [1.15, 0.55, 0.80], Surface::White, Role::Hidden)];
        let mut decor = |c: [f32; 3], h: [f32; 3], m: Surface| out.push(s.block(c, h, m, Role::Decor));
        for b in [-0.62, 0.62] {
            decor([0.0, 0.05, b], [1.12, 0.05, 0.06], Surface::Metal);
        }
        decor([0.02, 0.56, 0.0], [1.02, 0.44, 0.68], Surface::White);
        // The cage: posts, rails and mesh between them.
        for (a, b) in [(-1.10, -0.76), (1.10, -0.76), (-1.10, 0.76), (1.10, 0.76)] {
            decor([a, 0.58, b], [0.035, 0.50, 0.035], Surface::Metal);
        }
        for h in [0.14, 1.06] {
            for b in [-0.76, 0.76] {
                decor([0.0, h, b], [1.10, 0.028, 0.028], Surface::Metal);
            }
            for a in [-1.10, 1.10] {
                decor([a, h, 0.0], [0.028, 0.028, 0.76], Surface::Metal);
            }
        }
        for b in [-0.775, 0.775] {
            decor([0.0, 0.60, b], [1.07, 0.44, 0.006], Surface::Grate);
        }
        // Service hatch with its handle, and a plate that says what it is.
        decor([1.045, 0.56, -0.20], [0.012, 0.32, 0.34], Surface::Duct);
        decor([1.065, 0.58, 0.05], [0.018, 0.07, 0.014], Surface::Metal);
        decor([1.062, 0.80, -0.36], [0.006, 0.045, 0.08], Surface::RunnerYellow);
        // Out at the end, round the bend, down through a collar.
        decor([-1.24, 0.66, 0.0], [0.14, 0.24, 0.28], Surface::Duct);
        decor([-1.38, 0.20, 0.0], [0.13, 0.20, 0.27], Surface::Duct);
        decor([-1.38, 0.035, 0.0], [0.20, 0.035, 0.34], Surface::Metal);
        decor([-1.12, 0.66, 0.0], [0.022, 0.27, 0.31], Surface::Metal);
        let bend = Solid::block(s.p(-1.33, 0.52, 0.0), s.h(0.17, 0.17, 0.275), Surface::Duct, Role::Decor).rotated(if s.turn { Quat::from_rotation_x(FRAC_PI_4) } else { Quat::from_rotation_z(FRAC_PI_4) });
        out.push(bend);
        // The fan sits in a ring; what turns is drawn by whoever draws fans.
        let fan = s.p(0.30, 0.0, 0.0);
        out.push(Solid::cylinder(fan + Vec3::Y * 1.06, 0.62, 0.075, Surface::Metal, Role::Decor));
        out.push(Solid::cylinder(fan + Vec3::Y * 1.10, 0.56, 0.05, Surface::RoofDark, Role::Decor));
        self.solids.extend(out);
        self.fans.push(super::Fan { pos: fan + Vec3::Y * 1.165, radius: 0.54, updraft: false });
    }

    /// Industrial rooftop updraft turbine fan (real mechanical shroud + spinning steel blades,
    /// NOT a glowing sci-fi pad!). Bigger radius = higher updraft lift column.
    pub fn updraft_fan(&mut self, at: Vec3, radius: f32) {
        let rim = radius + 0.28;
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.42, rim, 0.42, Surface::Metal, Role::Prop).tinted(0.24));
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.78, radius * 0.96, 0.08, Surface::RoofDark, Role::Decor));
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.90, radius * 0.98, 0.02, Surface::Grate, Role::Decor));
        // Subtle industrial safety yellow rim collar (mechanical, matte).
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.85, rim + 0.04, 0.05, Surface::RunnerYellow, Role::Decor).tinted(0.75));
        self.fans.push(super::Fan { pos: at + Vec3::Y * 0.92, radius, updraft: true });
    }

    /// A corrugated tank on a steel truss, with a cone for a lid and a ladder.
    pub fn tank(&mut self, at: Vec3, r: &mut Rng) {
        let p = |x: f32, y: f32, z: f32| at + Vec3::new(x, y, z);
        let mut out = vec![Solid::block(p(0.0, 0.42, 0.0), Vec3::new(1.15, 0.42, 1.15), Surface::Metal, Role::Hidden), Solid::cylinder(p(0.0, 2.2, 0.0), 1.5, 1.4, Surface::White, Role::Hidden)];
        for (x, z) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            out.push(Solid::block(p(x, 0.42, z), Vec3::new(0.055, 0.42, 0.055), Surface::Metal, Role::Decor));
            out.push(Solid::block(p(x, 0.03, z), Vec3::new(0.14, 0.03, 0.14), Surface::Concrete, Role::Decor));
        }
        for k in [-1.0, 1.0] {
            out.push(Solid::block(p(0.0, 0.80, k), Vec3::new(1.12, 0.05, 0.05), Surface::Metal, Role::Decor));
            out.push(Solid::block(p(k, 0.80, 0.0), Vec3::new(0.05, 0.05, 1.12), Surface::Metal, Role::Decor));
            out.push(Solid::block(p(0.0, 0.80, k * 0.35), Vec3::new(1.0, 0.04, 0.04), Surface::Metal, Role::Decor));
        }
        // Its skin, and the ribs in it.
        let rust = r.chance(0.35);
        let skin = if rust { Surface::Metal } else { Surface::White };
        out.push(Solid::cylinder(p(0.0, 2.10, 0.0), 1.43, 1.25, skin, Role::Decor));
        for k in 0..11 {
            out.push(Solid::cylinder(p(0.0, 0.98 + k as f32 * 0.224, 0.0), 1.475, 0.048, Surface::Duct, Role::Decor));
        }
        for (k, (radius, y)) in [(1.52, 3.38), (1.18, 3.47), (0.80, 3.56), (0.40, 3.65)].into_iter().enumerate() {
            out.push(Solid::cylinder(p(0.0, y, 0.0), radius, 0.05, if k == 0 { Surface::Metal } else { Surface::Duct }, Role::Decor));
        }
        out.push(Solid::cylinder(p(0.0, 3.76, 0.0), 0.16, 0.07, Surface::Metal, Role::Decor));
        // Ladder, pipe and valve.
        for z in [-0.19, 0.19] {
            out.push(Solid::block(p(1.60, 1.85, z), Vec3::new(0.021, 1.80, 0.021), Surface::RunnerYellow, Role::Decor));
        }
        for k in 0..12 {
            out.push(Solid::block(p(1.60, 0.30 + k as f32 * 0.29, 0.0), Vec3::new(0.014, 0.014, 0.19), Surface::RunnerYellow, Role::Decor));
        }
        out.push(Solid::cylinder(p(-0.55, 0.42, 0.55), 0.075, 0.42, Surface::Duct, Role::Decor));
        out.push(Solid::cylinder(p(-0.55, 0.40, 0.55), 0.13, 0.03, Surface::RunnerRed, Role::Decor));
        self.solids.extend(out);
        for (a, b) in [((-1.0, -1.0), (1.0, -1.0)), ((1.0, 1.0), (-1.0, 1.0)), ((1.0, -1.0), (1.0, 1.0)), ((-1.0, 1.0), (-1.0, -1.0))] {
            self.cable(p(a.0, 0.06, a.1), p(b.0, 0.78, b.1), 0.018, Surface::Metal);
            self.cable(p(b.0, 0.06, b.1), p(a.0, 0.78, a.1), 0.018, Surface::Metal);
        }
    }

    /// A dish that listens to the sky, on a mast with a cabinet at its foot.
    pub fn dish(&mut self, at: Vec3, r: &mut Rng) {
        let size = r.range(0.62, 0.95);
        let p = |x: f32, y: f32, z: f32| at + Vec3::new(x, y, z);
        self.solids.push(Solid::block(p(0.0, 0.08, 0.0), Vec3::new(0.62, 0.08, 0.62), Surface::Concrete, Role::Prop));
        self.solids.push(Solid::cylinder(p(0.0, 0.85, 0.0), 0.07, 0.77, Surface::Metal, Role::Prop));
        self.solids.push(Solid::block(p(0.36, 0.42, 0.30), Vec3::new(0.18, 0.26, 0.12), Surface::Duct, Role::Decor));
        // Southwards and up, all of them much alike.
        let turn = Quat::from_rotation_y(r.range(-0.5, 0.5)) * Quat::from_rotation_x(0.78);
        let hub = p(0.0, 1.72, 0.0);
        let along = |k: f32| hub + turn * Vec3::Y * k;
        for (k, (radius, high)) in [(0.34, 0.02), (0.62, 0.055), (0.84, 0.11), (1.0, 0.185)].into_iter().enumerate() {
            self.solids.push(Solid::cylinder(along(high * size), radius * size, 0.030, if k == 3 { Surface::Metal } else { Surface::White }, Role::Decor).rotated(turn));
        }
        let horn = along(0.72 * size);
        for k in 0..3 {
            let a = k as f32 / 3.0 * TAU;
            self.cable(hub + turn * Vec3::new(a.cos() * 0.90, 0.17, a.sin() * 0.90) * size, horn, 0.012, Surface::Metal);
        }
        self.solids.push(Solid::cylinder(horn, 0.055, 0.09, Surface::RunnerRed, Role::Decor).rotated(turn));
    }

    /// A machine with cold drinks. Its back is to a wall, or to nothing in particular.
    fn vending(&mut self, s: Spot, front: f32, r: &mut Rng) {
        let paint = [Surface::RunnerRed, Surface::RunnerCyan, Surface::White][r.below(3)];
        let f = |b: f32| b * front;
        let mut out = vec![s.block([0.0, 0.95, 0.0], [0.46, 0.95, 0.36], paint, Role::Prop)];
        let mut decor = |c: [f32; 3], h: [f32; 3], m: Surface| out.push(s.block(c, h, m, Role::Decor));
        decor([-0.09, 1.12, f(0.365)], [0.31, 0.62, 0.012], Surface::Skylight);
        for row in 0..4 {
            decor([-0.09, 0.66 + row as f32 * 0.28, f(0.385)], [0.30, 0.012, 0.014], Surface::Metal);
            for k in 0..5 {
                let m = [Surface::RunnerRed, Surface::RunnerCyan, Surface::RunnerYellow, Surface::NeonGreen, Surface::White][(row * 2 + k * 3) % 5];
                decor([-0.33 + k as f32 * 0.12, 0.76 + row as f32 * 0.28, f(0.384)], [0.034, 0.075, 0.018], m);
            }
        }
        decor([0.33, 1.20, f(0.37)], [0.075, 0.20, 0.012], Surface::Metal);
        decor([0.33, 1.33, f(0.385)], [0.050, 0.032, 0.006], Surface::NeonCyan);
        decor([-0.05, 0.27, f(0.37)], [0.26, 0.10, 0.014], Surface::RoofDark);
        decor([0.0, 1.84, f(0.37)], [0.42, 0.045, 0.014], Surface::NeonCyan);
        self.solids.extend(out);
    }

    /// A bus stop: glass at the back, a roof with light under it, a lit poster, a bench.
    fn shelter(&mut self, s: Spot, road: f32, r: &mut Rng) {
        let f = |b: f32| b * road;
        let brand = (r.below(8) as f32 + 0.5) / 8.0;
        let mut out = Vec::new();
        for (a, b) in [(-1.75, -0.62), (0.0, -0.62), (1.75, -0.62), (-1.75, 0.55), (1.75, 0.55)] {
            out.push(s.block([a, 1.22, f(b)], [0.035, 1.22, 0.035], Surface::Metal, Role::Decor));
        }
        out.push(s.block([0.0, 2.50, f(-0.02)], [1.95, 0.055, 0.80], Surface::White, Role::Prop));
        out.push(s.block([0.0, 2.435, f(-0.02)], [1.70, 0.012, 0.06], Surface::Skylight, Role::Decor));
        out.push(s.block([0.0, 2.50, f(0.79)], [1.95, 0.075, 0.018], Surface::NeonCyan, Role::Decor));
        for a in [-0.87, 0.87] {
            out.push(s.block([a, 1.22, f(-0.62)], [0.83, 0.92, 0.012], Surface::Solar, Role::Hidden));
            out.push(s.block([a, 1.22, f(-0.62)], [0.83, 0.92, 0.008], Surface::Pane, Role::Decor));
        }
        // The poster at one end, bright on both sides.
        out.push(s.block([1.75, 1.25, f(-0.04)], [0.07, 0.95, 0.56], Surface::Metal, Role::Prop));
        for e in [-1.0f32, 1.0] {
            out.push(s.block([1.75 + e * 0.075, 1.30, f(-0.04)], [0.008, 0.28, 0.52], Surface::Sign, Role::Decor).tinted(brand));
            out.push(s.block([1.75 + e * 0.073, 0.80, f(-0.04)], [0.006, 0.16, 0.50], Surface::Skylight, Role::Decor));
        }
        out.push(s.block([-0.45, 0.45, f(-0.36)], [0.95, 0.030, 0.19], Surface::Cloth, Role::Prop).tinted(cloth(BARK)));
        for a in [-1.2, 0.3] {
            out.push(s.block([a, 0.22, f(-0.36)], [0.03, 0.22, 0.15], Surface::Metal, Role::Decor));
        }
        // The pole with the sign, a little apart.
        out.push(Solid::cylinder(s.p(-2.45, 1.45, f(0.55)), 0.030, 1.45, Surface::Metal, Role::Decor));
        out.push(s.block([-2.45, 2.72, f(0.55)], [0.25, 0.25, 0.018], Surface::RunnerCyan, Role::Decor));
        out.push(s.block([-2.45, 2.72, f(0.55)], [0.15, 0.06, 0.024], Surface::White, Role::Decor));
        self.solids.extend(out);
    }

    /// Stops and machines along the pavements, wherever nothing comes down or stands.
    pub fn street_life(&mut self) {
        let from = self.solids.len();
        let mut r = self.block_rng(0, 0, 94);
        const FLOOR: f32 = 0.18;
        // What is down here already, by street block.
        let mut low: std::collections::HashMap<(i32, i32), Vec<(Vec3, Vec3)>> = std::collections::HashMap::new();
        let cell = |p: Vec3| ((p.x / PITCH).floor() as i32, (p.z / PITCH).floor() as i32);
        for (a, b) in self.solids.iter().filter(|s| s.collides() && !matches!(s.role, Role::Ground | Role::Building)).map(Solid::aabb).filter(|a| a.0.y < 8.0) {
            for i in cell(a).0..=cell(b).0 {
                for j in cell(a).1..=cell(b).1 {
                    low.entry((i, j)).or_default().push((a, b));
                }
            }
        }
        let pads: Vec<Vec3> = self.pads.iter().map(|p| p.pos).filter(|p| p.y < 8.0).collect();
        let lines: Vec<(Vec3, Vec3)> = self.links.iter().flat_map(|l| l.path.windows(2).map(|w| (w[0].pos, w[1].pos)).collect::<Vec<_>>()).filter(|(a, b)| a.y.min(b.y) < 6.0).collect();
        let free = |p: Vec3, room: f32| {
            let q = p.xz();
            pads.iter().all(|a| a.xz().distance(q) > room + 4.0)
                && low.get(&cell(p)).is_none_or(|v| v.iter().all(|(a, b)| q.clamp(a.xz(), b.xz()).distance(q) > room))
                && lines.iter().filter(|(a, _)| a.xz().distance(q) < 40.0).all(|(a, b)| (0..=10).all(|k| a.lerp(*b, k as f32 / 10.0).xz().distance(q) > room + 1.0))
        };
        let mut stops = Vec::new();
        for i in 0..BLOCKS {
            for j in 0..BLOCKS {
                let d = District::of_block(i, j);
                if matches!(d, District::Spire) || super::districts::is_yard(i, j) {
                    continue;
                }
                let c = block_center(i, j);
                for side in 0..4 {
                    // Not every street has a bus, and building sites have none.
                    if d == District::Construction || !r.chance(0.30) {
                        continue;
                    }
                    let (out, along) = [(Vec2::X, Vec2::Y), (Vec2::NEG_X, Vec2::Y), (Vec2::Y, Vec2::X), (Vec2::NEG_Y, Vec2::X)][side];
                    for k in [12.5, -12.5] {
                        let p = c + out * (KERB - 1.75) + along * k;
                        let at = Vec3::new(p.x, FLOOR, p.y);
                        if free(at, 2.9) {
                            let turn = along.y.abs() > 0.5;
                            stops.push((Spot { at, turn }, if turn { out.x } else { out.y }));
                            break;
                        }
                    }
                }
            }
        }
        for (s, road) in stops {
            self.shelter(s, road, &mut r);
        }
        let mut machines = Vec::new();
        for b in 0..self.buildings.len() {
            let bl = &self.buildings[b];
            if self.looks[b].surface == Surface::Crates || matches!(bl.district, District::Spire | District::Construction) || !r.chance(0.42) {
                continue;
            }
            let c = block_center(bl.block.0, bl.block.1);
            for side in 0..4 {
                let f = Face::of(bl.center(), (bl.max - bl.min) * 0.5, side);
                if (f.o - c).dot(f.n) < 34.0 {
                    continue;
                }
                let s = r.range(-f.half + 1.2, f.half - 1.2);
                let at = f.at(s, 0.55, FLOOR);
                if free(at, 1.1) {
                    machines.push((Spot { at, turn: f.t.y.abs() > 0.5 }, f.n.x + f.n.y));
                    break;
                }
            }
        }
        for (s, front) in machines {
            self.vending(s, front, &mut r);
        }
        self.district_signs();
        self.clutter_from(from);
    }

    /// Over the streets where one district ends and the next begins, and large on some of
    /// the roofs.
    fn district_signs(&mut self) {
        let name = |d: District| (District::ALL.iter().position(|a| *a == d).expect("listed") as f32 + 0.5) / PLATES as f32;
        let line = |k: i32| (k as f32 - BLOCKS as f32 * 0.5) * PITCH;
        for k in 1..BLOCKS {
            for m in 1..BLOCKS {
                for along_x in [false, true] {
                    // Streets on both sides of a crossing, on the side of the lower blocks.
                    let of = |step: i32| if along_x { District::of_block((m + step).clamp(0, BLOCKS - 1), k) } else { District::of_block(k, (m + step).clamp(0, BLOCKS - 1)) };
                    let (from, to) = (of(-1), of(0));
                    if from == to || matches!(from, District::Spire) || matches!(to, District::Spire) {
                        continue;
                    }
                    let c = if along_x { Vec3::new(line(m) - 16.0, 0.0, line(k)) } else { Vec3::new(line(k), 0.0, line(m) - 16.0) };
                    let s = Spot { at: c, turn: along_x };
                    // Nothing solid may be in the way of it, or it stays away.
                    let clear = self.solids.iter().filter(|q| q.collides() && q.role != Role::Ground).all(|q| {
                        let (a, z) = q.aabb();
                        let (lo, hi) = (s.at - s.h(8.6, 0.0, 0.7), s.at + s.h(8.6, 8.8, 0.7));
                        !(a.cmplt(hi).all() && z.cmpgt(lo + Vec3::Y * 0.3).all())
                    });
                    if !clear {
                        continue;
                    }
                    let mut out = Vec::new();
                    for a in [-7.6, 7.6] {
                        out.push(Solid::cylinder(s.p(a, 3.9, 0.0), 0.13, 3.9, Surface::Metal, Role::Prop));
                        out.push(s.block([a, 0.30, 0.0], [0.28, 0.30, 0.28], Surface::Concrete, Role::Decor));
                    }
                    for h in [6.35, 8.25] {
                        out.push(s.block([0.0, h, 0.0], [7.7, 0.07, 0.07], Surface::Metal, Role::Decor));
                    }
                    for (face, d) in [(-1.0f32, to), (1.0, from)] {
                        out.push(s.block([0.0, 7.30, face * 0.12], [3.6, 0.90, 0.03], Surface::Plate, Role::Decor).tinted(name(d)));
                        out.push(s.block([0.0, 6.22, face * 0.55], [2.6, 0.035, 0.05], Surface::Skylight, Role::Decor));
                    }
                    self.solids.extend(out);
                }
            }
        }
        // Large rooftop industrial updraft turbines & billboards across Legacy roofs.
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            let mut r = self.rng(b as i64, 0, 97);
            if bl.tower.is_some() || self.looks[b].surface == Surface::Crates || bl.roof < 15.0 || !matches!(bl.district, District::Starter | District::Downtown | District::Midtown | District::Industrial) {
                continue;
            }
            if !r.chance(0.48) {
                continue;
            }
            let radius = if bl.district == District::Starter { r.range(1.5, 2.1) } else { r.range(1.6, 2.4) };
            let near: Vec<(Vec3, Vec3)> = self.solids.iter().filter(|s| s.collides()).map(Solid::aabb).filter(|(lo, hi)| hi.y > bl.roof + 0.05 && lo.y < bl.roof + 5.0 && lo.x < bl.max.x && hi.x > bl.min.x && lo.z < bl.max.y && hi.z > bl.min.y).collect();
            if let Some(p) = self.clearing(b, &bl, &near, &[], radius + 1.5, &mut r) {
                let keep_out = radius * 1.25 + 1.8;
                let clear_links = self.links.iter().filter(|l| l.from == b || l.to == b).all(|l| {
                    l.path.iter().all(|w| (w.pos.y - bl.roof).abs() > 5.0 || Vec2::new(w.pos.x, w.pos.z).distance(p) > keep_out)
                });
                let clear_zips = self.zips.iter().all(|z| {
                    let a_ok = (z.a.y - bl.roof).abs() > 5.0 || Vec2::new(z.a.x, z.a.z).distance(p) > keep_out;
                    let b_ok = (z.b.y - bl.roof).abs() > 5.0 || Vec2::new(z.b.x, z.b.z).distance(p) > keep_out;
                    a_ok && b_ok
                });
                if clear_links && clear_zips {
                    self.updraft_fan(Vec3::new(p.x, bl.roof, p.y), radius);
                }
            }
        }
        // Letters as high as a man on every so many roofs.
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            let mut r = self.rng(b as i64, 0, 95);
            if bl.tower.is_some() || !r.chance(0.035) {
                continue;
            }
            let near: Vec<(Vec3, Vec3)> = self.solids.iter().filter(|s| s.collides()).map(Solid::aabb).filter(|(lo, hi)| hi.y > bl.roof + 0.05 && lo.y < bl.roof + 5.0 && lo.x < bl.max.x && hi.x > bl.min.x && lo.z < bl.max.y && hi.z > bl.min.y).collect();
            if let Some(p) = self.clearing(b, &bl, &near, &[], 3.4, &mut r) {
                let s = Spot { at: Vec3::new(p.x, bl.roof, p.y), turn: r.chance(0.5) };
                let mut out = vec![s.block([0.0, 2.65, 0.0], [3.2, 0.80, 0.08], Surface::Metal, Role::Prop)];
                for e in [-1.0f32, 1.0] {
                    out.push(s.block([0.0, 2.65, e * 0.10], [3.12, 0.78, 0.02], Surface::Plate, Role::Decor).tinted(name(bl.district)));
                }
                for a in [-2.4, 0.0, 2.4] {
                    out.push(s.block([a, 0.95, 0.0], [0.06, 0.95, 0.06], Surface::Metal, Role::Prop));
                }
                self.solids.extend(out);
            }
        }
    }

    /// Iron stairs down the backs of brick houses, where no line lands.
    pub fn fire_escapes(&mut self) {
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            if self.looks[b].surface != Surface::FacadeBrick || bl.tower.is_some() {
                continue;
            }
            let mut r = self.rng(b as i64, 0, 96);
            let first = r.below(4);
            let side = (0..4).map(|k| (first + k) % 4).find(|side| {
                let f = Face::of(bl.center(), (bl.max - bl.min) * 0.5, *side);
                // Nothing leads over this edge, and there is air in front of it.
                self.doors[b].iter().all(|d| d.0 != *side)
                    && self.buildings.iter().enumerate().filter(|(k, o)| *k != b && (o.block.0 - bl.block.0).abs() < 2 && (o.block.1 - bl.block.1).abs() < 2).all(|(_, o)| {
                        let q = f.at(0.0, 4.0, 0.0).xz();
                        q.clamp(o.min, o.max).distance(q) > 3.4
                    })
            });
            let Some(side) = side else { continue };
            let f = Face::of(bl.center(), (bl.max - bl.min) * 0.5, side);
            let s0 = r.range(-f.half + 3.2, (f.half - 3.2).max(-f.half + 3.3));
            const STOREY: f32 = 3.5;
            let floors = ((bl.roof - 5.0) / STOREY).floor() as i32;
            let mut out = Vec::new();
            for k in 0..floors {
                let y = bl.roof - 1.1 - STOREY * (floors - 1 - k) as f32;
                // Open iron to look at: whoever runs along the wall is not to be stopped by it.
                out.push(f.block([s0 - 1.9, s0 + 1.9], [0.06, 1.16], [y - 0.012, y], Surface::Grate, Role::Decor));
                for d in [0.08, 1.14] {
                    out.push(f.block([s0 - 1.9, s0 + 1.9], [d - 0.025, d + 0.025], [y - 0.10, y - 0.01], Surface::Metal, Role::Decor));
                }
                for h in [0.52, 1.0] {
                    out.push(f.block([s0 - 1.9, s0 + 1.9], [1.125, 1.155], [y + h - 0.015, y + h + 0.015], Surface::Metal, Role::Decor));
                    for e in [-1.9, 1.88] {
                        out.push(f.block([s0 + e, s0 + e + 0.025], [0.10, 1.14], [y + h - 0.015, y + h + 0.015], Surface::Metal, Role::Decor));
                    }
                }
                for n in 0..=6 {
                    let s = s0 - 1.88 + n as f32 * 0.626;
                    out.push(f.block([s - 0.012, s + 0.012], [1.128, 1.152], [y, y + 1.0], Surface::Metal, Role::Decor));
                }
                // Brackets, and the flight up to the next one, there and back by turns.
                for s in [s0 - 1.5, s0 + 1.5] {
                    self.cable(f.at(s, 0.04, y - 0.85), f.at(s, 1.05, y - 0.06), 0.024, Surface::Metal);
                }
                if k + 1 < floors {
                    let way = if k % 2 == 0 { 1.0 } else { -1.0 };
                    let (a, b) = (s0 - way * 1.55, s0 + way * 1.20);
                    for d in [0.34, 0.82] {
                        self.cable(f.at(a, d, y), f.at(b, d, y + STOREY), 0.030, Surface::Metal);
                    }
                    for n in 1..9 {
                        let t = n as f32 / 9.0;
                        let s = a + (b - a) * t;
                        out.push(f.block([s - 0.11, s + 0.11], [0.34, 0.82], [y + STOREY * t - 0.012, y + STOREY * t + 0.012], Surface::Grate, Role::Decor));
                    }
                }
            }
            self.solids.extend(out);
        }
    }
}
