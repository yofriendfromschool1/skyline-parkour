//! What breaks up the outline of the city against the sky: cable rails, light
//! trim, string lights, wires over the streets and lit crowns on far towers.
//!
//! All of it is decoration without colliders, drawn from its own random streams
//! after everything else, so no route, prop or facade depends on it.

use super::r#gen::Gen;
use super::pieces::Face;
use super::{Building, District, HALF_EXTENT};
use crate::rng::Rng;
use crate::world::{Role, Solid, Surface};
use glam::{Vec2, Vec3};

const NEON: [Surface; 3] = [Surface::NeonCyan, Surface::NeonPink, Surface::NeonAmber];

/// Height of a hanging line at `t` from 0 to 1, below the straight one between
/// its ends, for a sag of 1 in the middle.
fn sag(t: f32) -> f32 {
    4.0 * t * (1.0 - t)
}

impl Gen {
    pub fn silhouettes(&mut self) {
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            let mut r = self.rng(b as i64, 0, 80);
            if self.looks[b].surface == Surface::Crates {
                continue;
            }
            self.cable_rails(b, &bl);
            self.roof_trim(&bl, &mut r);
            if bl.district == District::Starter && bl.tower.is_none() && r.chance(0.4) {
                self.string_lights(b, &bl, &mut r);
            }
        }
        self.crowns();
        self.street_wires();
        self.far_crowns();
    }

    /// A line of short posts with two wires, along roof edges no route crosses.
    fn cable_rails(&mut self, b: usize, bl: &Building) {
        let half = (bl.max - bl.min) * 0.5;
        for side in (0..4).filter(|s| self.doors[b].iter().all(|d| d.0 != *s)) {
            let f = Face::of(bl.center(), half, side);
            let (y, w) = (bl.roof + super::props::COPING, f.half - 0.25);
            let n = (w * 2.0 / 3.0).ceil() as i32;
            for k in 0..=n {
                let s = -w + w * 2.0 * k as f32 / n as f32;
                self.solids.push(f.block([s - 0.022, s + 0.022], [-0.19, -0.146], [y, y + 0.46], Surface::Metal, Role::Decor));
            }
            for h in [0.22, 0.44] {
                self.solids.push(f.block([-w, w], [-0.180, -0.156], [y + h - 0.012, y + h + 0.012], Surface::Metal, Role::Decor));
            }
        }
    }

    /// A line of light under the parapet.
    fn roof_trim(&mut self, bl: &Building, r: &mut Rng) {
        let (odds, color) = match bl.district {
            District::Starter => (0.12, Surface::NeonAmber),
            District::Downtown => (0.42, *r.pick(&NEON)),
            District::Industrial => (0.08, Surface::NeonAmber),
            District::Spire => (0.70, Surface::NeonCyan),
            District::Midtown => (0.80, *r.pick(&NEON)),
            District::Construction => (0.0, Surface::NeonAmber),
        };
        if r.chance(odds) {
            self.light_band(bl.center(), (bl.max - bl.min) * 0.5, bl.roof - 0.42, 0.035, color);
        }
    }

    fn light_band(&mut self, c: Vec2, half: Vec2, y: f32, h: f32, color: Surface) {
        for side in 0..4 {
            let f = Face::of(c, half, side);
            self.solids.push(f.block([-f.half, f.half], [0.02, 0.09], [y - h, y + h], color, Role::Decor));
        }
    }

    /// Setbacks of the towers: a lit edge on some storeys, lit corners on others.
    fn crowns(&mut self) {
        for (b, stages) in self.tower_stages.clone() {
            let mut r = self.rng(b as i64, 0, 81);
            let c = self.buildings[b].center();
            let color = *r.pick(&NEON);
            let (bands, corners) = (r.chance(0.6), r.chance(0.35));
            let mut floor = self.buildings[b].roof;
            for (half, top) in stages {
                if bands {
                    self.light_band(c, Vec2::splat(half), top - 0.34, 0.05, color);
                }
                if corners {
                    for side in 0..4 {
                        let f = Face::of(c, Vec2::splat(half), side);
                        self.solids.push(f.block([f.half - 0.04, f.half + 0.05], [-0.04, 0.05], [floor + 0.3, top - 0.45], color, Role::Decor));
                    }
                }
                floor = top;
            }
        }
    }

    /// A sagging line in short straight pieces.
    fn hang(&mut self, a: Vec3, b: Vec3, drop: f32, radius: f32, pieces: usize) {
        let at = |k: usize| {
            let t = k as f32 / pieces as f32;
            a.lerp(b, t) - Vec3::Y * drop * sag(t)
        };
        for k in 0..pieces {
            self.cable(at(k), at(k + 1), radius, Surface::Metal);
        }
    }

    /// Bulbs on a wire between poles along one side of a roof.
    fn string_lights(&mut self, b: usize, bl: &Building, r: &mut Rng) {
        let half = (bl.max - bl.min) * 0.5;
        let quiet: Vec<usize> = (0..4).filter(|s| self.doors[b].iter().all(|d| d.0 != *s)).collect();
        if quiet.is_empty() {
            return;
        }
        let f = Face::of(bl.center(), half, *r.pick(&quiet));
        let (w, y) = (f.half - 0.7, bl.roof);
        let spans = ((w * 2.0 / 7.0).round() as usize).max(1);
        let pole = |k: usize| f.at(-w + w * 2.0 * k as f32 / spans as f32, -0.62, y + 3.1);
        for k in 0..=spans {
            let p = pole(k);
            self.solids.push(Solid::cylinder(p - Vec3::Y * 1.55, 0.035, 1.55, Surface::Metal, Role::Decor));
        }
        for k in 0..spans {
            let (a, b) = (pole(k), pole(k + 1));
            self.hang(a, b, 0.6, 0.009, 6);
            for j in 1..8 {
                let t = j as f32 / 8.0;
                let p = a.lerp(b, t) - Vec3::Y * (0.6 * sag(t) + 0.07);
                self.solids.push(Solid::block(p, Vec3::new(0.035, 0.05, 0.035), Surface::NeonAmber, Role::Decor));
            }
        }
    }

    /// Wires from house to house well below the roofs, some with a lantern.
    fn street_wires(&mut self) {
        let mut r = self.rng(0, 0, 82);
        let all = self.buildings.clone();
        for p in &all {
            for q in &all {
                for axis in 0..2 {
                    let gap = q.min[axis] - p.max[axis];
                    let (lo, hi) = (p.min[1 - axis].max(q.min[1 - axis]) + 2.0, p.max[1 - axis].min(q.max[1 - axis]) - 2.0);
                    if !(9.0..24.0).contains(&gap) || hi - lo < 4.0 || !r.chance(0.55) {
                        continue;
                    }
                    let y = p.roof.min(q.roof) - r.range(5.0, 11.0);
                    if y < 9.0 {
                        continue;
                    }
                    let at = |edge: f32, s: f32, y: f32| if axis == 0 { Vec3::new(edge, y, s) } else { Vec3::new(s, y, edge) };
                    let (pe, qe) = (p.max[axis], q.min[axis]);
                    let s = r.range(lo, hi);
                    let (i, j) = (at(pe, s, y), at(qe, (s + r.range(-1.5, 1.5)).clamp(lo, hi), y + r.range(-1.0, 1.0)));
                    let drop = gap * 0.055;
                    self.hang(i, j, drop, 0.022, 7);
                    if r.chance(0.5) {
                        let c = i.lerp(j, 0.5) - Vec3::Y * (drop + 0.30);
                        self.solids.push(Solid::cylinder(c + Vec3::Y * 0.17, 0.20, 0.03, Surface::Metal, Role::Decor));
                        self.solids.push(Solid::cylinder(c, 0.14, 0.14, Surface::NeonAmber, Role::Decor));
                    }
                }
            }
        }
    }

    /// Bands of light round the tops of some towers outside the play area.
    fn far_crowns(&mut self) {
        let mut r = self.rng(0, 0, 83);
        let far: Vec<Solid> = self
            .solids
            .iter()
            .filter(|s| s.role == Role::Decor && s.surface.is_facade() && s.half.y > 26.0 && s.center.x.abs().max(s.center.z.abs()) > HALF_EXTENT)
            .cloned()
            .collect();
        for s in far {
            if r.chance(0.5) {
                let color = *r.pick(&NEON);
                let c = Vec3::new(s.center.x, s.center.y + s.half.y - 1.6, s.center.z);
                self.solids.push(Solid::block(c, Vec3::new(s.half.x + 0.25, 0.32, s.half.z + 0.25), color, Role::Decor));
            }
        }
    }
}
