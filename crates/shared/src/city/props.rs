//! Roof furniture, facade trim and the distant skyline.

use super::r#gen::{Gen, Lane};
use super::pieces::Face;
use super::{Building, District, Fan, HALF_EXTENT};
use crate::rng::Rng;
use crate::world::{CLOTHS, Part, Role, Solid, Surface};
use glam::{Quat, Vec2, Vec3};
use std::f32::consts::{FRAC_PI_2, TAU};

/// How far trim stands out from what it is on: hardly, for nobody can feel it.
pub const COPING: f32 = 0.035;

struct Roof {
    min: Vec2,
    max: Vec2,
    y: f32,
    lanes: Vec<Lane>,
    placed: Vec<(Vec2, f32)>,
}

impl Roof {
    /// Find a free spot for something of radius `r`.
    fn spot(&mut self, rng: &mut Rng, r: f32) -> Option<Vec2> {
        let m = r + 0.9;
        let (lo, hi) = (self.min + m, self.max - m);
        if lo.x >= hi.x || lo.y >= hi.y {
            return None;
        }
        for _ in 0..14 {
            let p = Vec2::new(rng.range(lo.x, hi.x), rng.range(lo.y, hi.y));
            let clear = self.lanes.iter().all(|l| l.distance(p) > l.w + r)
                && self.placed.iter().all(|(q, s)| q.distance(p) > r + s + 0.9);
            if clear {
                self.placed.push((p, r));
                return Some(p);
            }
        }
        None
    }
}

impl Gen {
    pub fn furnish(&mut self) {
        for b in 0..self.buildings.len() {
            let bl = self.buildings[b].clone();
            let mut r = self.rng(b as i64, 0, 60);
            // Containers are bare: no kerbs, no plinths, no shops.
            let bare = self.looks[b].surface == Surface::Crates;
            self.edges(b, &bl, !bare);
            if !bare {
                self.facade_trim(b, &bl, &mut r);
            }
            let mut lanes = self.lanes[b].clone();
            if let Some(t) = bl.tower {
                // Keep a walkway right round the tower, plus the tower itself.
                let c = bl.center();
                let ring = t + 3.4;
                let k = [Vec2::new(-ring, -ring), Vec2::new(ring, -ring), Vec2::new(ring, ring), Vec2::new(-ring, ring)];
                for i in 0..4 {
                    lanes.push(Lane { a: c + k[i], b: c + k[(i + 1) % 4], w: 3.1 });
                }
                lanes.push(Lane { a: c, b: c, w: t * 1.45 });
            }
            let mut roof = Roof { min: bl.min, max: bl.max, y: bl.roof, lanes, placed: vec![] };
            let from = self.solids.len();
            let area = (bl.max - bl.min).element_product();
            let count = if bare { 2 } else { ((area / 95.0) as usize).clamp(2, 14) };
            for _ in 0..count {
                if bare || (bl.district == District::Construction && r.chance(0.6)) {
                    self.site_prop(&mut roof, bare, &mut r);
                } else {
                    self.prop(&mut roof, bl.district, &mut r);
                }
            }
            self.clutter_from(from);
            if bl.tower.is_none() {
                self.lane_rails(b, &bl, &roof, &mut r);
            }
            if !bare && bl.district != District::Construction {
                self.shopfront(&bl, &mut r);
            }
        }
    }

    /// Everything put up since then is clutter.
    pub fn clutter_from(&mut self, from: usize) {
        self.solids[from..].iter_mut().for_each(|s| s.part = Part::Clutter);
    }

    /// A coping round the roof with painted openings where lines cross it. It is there to be
    /// seen: what the feet and hands meet is the roof and the wall, and nothing on them.
    fn edges(&mut self, b: usize, bl: &Building, kerbs: bool) {
        let half = (bl.max - bl.min) * 0.5;
        let c = bl.center();
        for side in 0..4 {
            let f = Face::of(c, half, side);
            let along = |v: f32| {
                // World coordinate along the edge to local `s`.
                let base = if side % 2 == 0 { f.o.y } else { f.o.x };
                let t = if side % 2 == 0 { f.t.y } else { f.t.x };
                (v - base) * t
            };
            let mut cuts: Vec<(f32, f32)> = self.doors[b]
                .iter()
                .filter(|d| d.0 == side)
                .map(|d| (along(d.1) - d.2, along(d.1) + d.2))
                .collect();
            cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
            let mut s = -f.half;
            let mut spans = Vec::new();
            for (a, z) in &cuts {
                if *a > s + 0.3 {
                    spans.push((s, *a));
                }
                s = s.max(*z);
            }
            if s < f.half - 0.3 {
                spans.push((s, f.half));
            }
            for (a, z) in spans.into_iter().filter(|_| kerbs) {
                self.solids.push(f.block([a, z], [-0.42, COPING], [bl.roof - 0.24, bl.roof + COPING], Surface::White, Role::Decor));
            }
            let accent = match bl.district {
                District::Starter => Surface::RunnerOrange,
                District::Downtown => Surface::RunnerRed,
                District::Industrial => Surface::RunnerYellow,
                District::Spire | District::Midtown => Surface::RunnerCyan,
                District::Construction => Surface::RunnerOrange,
            };
            for (a, z) in cuts {
                let (a, z) = (a.max(-f.half + 0.05), z.min(f.half - 0.05));
                if z - a > 0.4 {
                    self.solids.push(f.block([a, z], [-0.7, 0.03], [bl.roof - 0.3, bl.roof + 0.012], accent, Role::Decor));
                }
            }
        }
    }

    fn facade_trim(&mut self, b: usize, bl: &Building, r: &mut Rng) {
        let look = self.looks[b];
        let half = (bl.max - bl.min) * 0.5;
        let c = bl.center();
        let y = |y0: f32, h: f32| (Vec3::new(c.x, y0, c.y), h);
        // Plinth and one or two string courses break up tall walls.
        let band = |g: &mut Gen, (p, h): (Vec3, f32), out: f32, s: Surface| {
            g.solids.push(Solid::block(p, Vec3::new(half.x + out, h, half.y + out), s, Role::Decor).tinted(look.tint));
        };
        band(self, y(2.1, 2.1), 0.05, Surface::Concrete);
        band(self, y(4.4, 0.14), 0.075, Surface::White);
        if look.surface != Surface::FacadeGlass {
            let mut h = 4.4 + 14.0;
            while h < bl.roof - 7.0 {
                band(self, y(h, 0.16), 0.06, Surface::White);
                h += 14.0;
            }
        }
        // Massive rooftop & facade billboards (clean procedural brands, climbable steel frame)
        // using an independent RNG so existing neon signage & prop streams remain identical.
        let mut br = self.rng(b as i64, 0, 67);
        if bl.roof > 15.0 && matches!(bl.district, District::Starter | District::Downtown | District::Midtown) && br.chance(0.55) {
            let f = Face::of(c, half, br.below(4));
            let bw = br.range(7.0, 14.0).min(f.half * 1.6);
            let bh = br.range(4.2, 7.2).min((bl.roof - 8.0).max(4.5));
            let s = br.range(-(f.half - bw * 0.5 - 0.8).max(0.0), (f.half - bw * 0.5 - 0.8).max(0.0));
            let top = bl.roof - br.range(1.6, 4.2);
            if top - bh > 6.5 {
                let plate = (br.below(8) as f32 + 0.5) / 8.0;
                // Climbable/wallrunnable dark steel frame (Role::Decor so wallrunners never snag!) + original procedural brand plate.
                self.solids.push(f.block([s - bw * 0.5 - 0.14, s + bw * 0.5 + 0.14], [0.0, 0.24], [top - bh - 0.14, top + 0.14], Surface::Metal, Role::Decor).tinted(0.18));
                self.solids.push(f.block([s - bw * 0.5, s + bw * 0.5], [0.24, 0.30], [top - bh, top], Surface::Plate, Role::Decor).tinted(plate));
            }
        }
        // Neon signage on some faces.
        if r.chance(0.4) {
            let f = Face::of(c, half, r.below(4));
            let s = r.range(-f.half + 2.0, f.half - 4.0);
            let neon = *r.pick(&[Surface::NeonPink, Surface::NeonCyan, Surface::NeonAmber]);
            let top = bl.roof - r.range(3.5, 7.0);
            if top > 14.0 {
                self.solids.push(f.block([s, s + 1.1], [0.0, 0.18], [top - 7.0, top], Surface::Metal, Role::Decor));
                self.solids.push(f.block([s + 0.15, s + 0.95], [0.18, 0.24], [top - 6.8, top - 0.2], neon, Role::Decor));
            }
        }
        if bl.district == District::Industrial || r.chance(0.35) {
            let f = Face::of(c, half, r.below(4));
            let s = r.range(-f.half + 1.0, f.half - 1.0);
            let top = bl.roof - 1.5;
            self.solids.push(Solid::cylinder(f.at(s, 0.28, top * 0.5), 0.22, top * 0.5, Surface::Duct, Role::Decor));
        }
    }

    /// Red vault rails across some run-ups.
    fn lane_rails(&mut self, b: usize, bl: &Building, roof: &Roof, r: &mut Rng) {
        let spots: Vec<(Vec2, Vec2)> = self.rail_spots.iter().filter(|s| s.0 == b).map(|s| (s.1, s.2)).collect();
        for (edge, d) in spots {
            if !r.chance(0.32) {
                continue;
            }
            let p = edge + d * 5.4;
            // Leave crossing lines alone; a rail only makes sense square-on.
            let busy = self.lanes[b].iter().any(|o| {
                let along = (o.b - o.a).normalize_or_zero().dot(d).abs() > 0.99;
                let ours = along && Lane { w: 0.0, ..*o }.distance(p) < 0.1;
                !ours && o.distance(p) < o.w + 1.9
            }) || roof.placed.iter().any(|(q, s)| q.distance(p) < s + 2.0);
            if busy {
                continue;
            }
            let half = if d.x.abs() > 0.5 { Vec3::new(0.12, 0.45, 1.7) } else { Vec3::new(1.7, 0.45, 0.12) };
            self.solids.push(Solid::block(Vec3::new(p.x, bl.roof + 0.45, p.y), half, Surface::RunnerRed, Role::Prop));
        }
    }

    /// What lies about on building sites, and on top of containers.
    fn site_prop(&mut self, roof: &mut Roof, yard: bool, r: &mut Rng) {
        let y = roof.y;
        let turn = r.chance(0.5);
        let ext = |a: f32, h: f32, b: f32| if turn { Vec3::new(b, h, a) } else { Vec3::new(a, h, b) };
        let cloth = |k: usize| (k as f32 + 0.5) / CLOTHS as f32;
        let kind = if yard { [3, 3, 1][r.below(3)] } else { r.below(6) };
        let Some(p) = roof.spot(r, [2.3, 1.5, 2.6, 3.6, 1.6, 2.0][kind]) else { return };
        let at = |a: f32, h: f32, b: f32| Vec3::new(p.x, y + h, p.y) + ext(a, 0.0, b);
        match kind {
            0 => {
                // Girders on blocks, each an H lying on its side.
                for (row, n) in [(0, 3), (1, 2)] {
                    for k in 0..n {
                        let b = (k as f32 - (n - 1) as f32 * 0.5) * 0.62;
                        let h = 0.36 + row as f32 * 0.48;
                        for e in [-0.18, 0.18] {
                            self.solids.push(Solid::block(at(0.0, h, b + e), ext(2.1, 0.20, 0.022), Surface::RunnerOrange, Role::Decor));
                        }
                        self.solids.push(Solid::block(at(0.0, h, b), ext(2.1, 0.022, 0.17), Surface::RunnerOrange, Role::Decor));
                    }
                }
                self.solids.push(Solid::block(at(0.0, 0.52, 0.0), ext(2.1, 0.52, 0.92), Surface::RunnerOrange, Role::Hidden));
                for a in [-1.4, 1.4] {
                    self.solids.push(Solid::block(at(a, 0.07, 0.0), ext(0.09, 0.07, 1.05), Surface::Cloth, Role::Decor).tinted(cloth(6)));
                }
            }
            1 => {
                // Pallets with sacks, strapped.
                self.solids.push(Solid::block(at(0.0, 0.07, 0.0), ext(0.62, 0.07, 0.52), Surface::Cloth, Role::Decor).tinted(cloth(6)));
                self.solids.push(Solid::block(at(0.0, 0.50, 0.0), ext(0.58, 0.36, 0.48), Surface::Cloth, Role::Prop).tinted(cloth(1)));
                for a in [-0.3, 0.3] {
                    self.solids.push(Solid::block(at(a, 0.50, 0.0), ext(0.03, 0.368, 0.488), Surface::Metal, Role::Decor));
                }
            }
            2 => {
                // Pipes in a rack.
                let lie = if turn { Quat::from_rotation_x(FRAC_PI_2) } else { Quat::from_rotation_z(FRAC_PI_2) };
                for (k, (b, h)) in [(-0.62, 0.30), (0.0, 0.30), (0.62, 0.30), (-0.31, 0.83), (0.31, 0.83)].into_iter().enumerate() {
                    self.solids.push(Solid::cylinder(at(0.0, h, b), 0.29, 2.3 - 0.06 * k as f32, Surface::Duct, Role::Decor).rotated(lie));
                }
                self.solids.push(Solid::block(at(0.0, 0.54, 0.0), ext(2.25, 0.54, 0.86), Surface::Duct, Role::Hidden));
                for (a, b) in [(-1.6, -1.0), (1.6, -1.0), (-1.6, 1.0), (1.6, 1.0)] {
                    self.solids.push(Solid::block(at(a, 0.6, b), ext(0.05, 0.6, 0.05), Surface::RunnerYellow, Role::Decor));
                }
            }
            3 => {
                // One more container, to climb over.
                self.solids.push(Solid::block(at(0.0, 1.295, 0.0), ext(3.03, 1.295, 1.22), Surface::Cloth, Role::Prop).tinted(cloth([3, 4, 5, 7, 2][r.below(5)])));
                for a in -9..=9 {
                    self.solids.push(Solid::block(at(a as f32 * 0.31, 1.295, 0.0), ext(0.045, 1.15, 1.25), Surface::Cloth, Role::Decor).tinted(cloth(5)));
                }
                for (a, b) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    self.solids.push(Solid::block(at(a * 2.98, 1.30, b * 1.17), ext(0.075, 1.31, 0.075), Surface::Metal, Role::Decor));
                }
            }
            4 => {
                // A generator on skids, humming.
                self.solids.push(Solid::block(at(0.0, 0.62, 0.0), ext(1.15, 0.50, 0.55), Surface::RunnerYellow, Role::Prop));
                self.solids.push(Solid::block(at(0.0, 0.06, 0.0), ext(1.25, 0.06, 0.60), Surface::Metal, Role::Decor));
                for k in 0..5 {
                    self.solids.push(Solid::block(at(0.35, 0.35 + k as f32 * 0.13, 0.0), ext(0.55, 0.03, 0.565), Surface::Metal, Role::Decor));
                }
                self.solids.push(Solid::cylinder(at(-0.8, 1.35, 0.25), 0.06, 0.25, Surface::Metal, Role::Decor));
                self.solids.push(Solid::block(at(-0.7, 0.75, 0.56), ext(0.16, 0.12, 0.01), Surface::NeonGreen, Role::Decor));
            }
            _ => {
                // Lights on a mast, over whatever is worked on at night.
                self.solids.push(Solid::block(at(0.0, 0.35, 0.0), ext(0.75, 0.35, 0.5), Surface::RunnerOrange, Role::Prop));
                self.solids.push(Solid::cylinder(at(0.0, 2.3, 0.0), 0.05, 1.7, Surface::Metal, Role::Prop));
                for a in [-0.55, 0.55] {
                    self.solids.push(Solid::block(at(a, 4.0, 0.0), ext(0.42, 0.24, 0.08), Surface::Metal, Role::Decor));
                    self.solids.push(Solid::block(at(a, 4.0, 0.09), ext(0.36, 0.19, 0.012), Surface::Skylight, Role::Decor));
                }
            }
        }
    }

    fn prop(&mut self, roof: &mut Roof, district: District, r: &mut Rng) {
        let y = roof.y;
        // The first few picks are landmarks; the rest is clutter. Industrial
        // roofs have two kinds of their own.
        let kind = if roof.placed.len() < 2 && r.chance(0.55) {
            11 + r.below(4)
        } else {
            r.below(match district {
                District::Industrial => 11,
                _ => 9,
            })
        };
        let turn = r.chance(0.5);
        let ext = |a: f32, h: f32, b: f32| if turn { Vec3::new(b, h, a) } else { Vec3::new(a, h, b) };
        let push = |g: &mut Gen, p: Vec2, dy: f32, half: Vec3, s: Surface, role: Role| {
            g.solids.push(Solid::block(Vec3::new(p.x, y + dy, p.y), half, s, role));
        };
        match kind {
            0 | 1 => {
                // AC unit: vault height, with a fan on top.
                let Some(p) = roof.spot(r, 1.5) else { return };
                self.hvac(super::dressing::Spot { at: Vec3::new(p.x, y, p.y), turn });
            }
            2 => {
                // Vent cluster.
                let Some(p) = roof.spot(r, 1.1) else { return };
                for k in 0..3 {
                    let a = k as f32 * TAU / 3.0;
                    let h = 0.5 + 0.25 * k as f32;
                    let q = Vec3::new(p.x + a.cos() * 0.6, y + h, p.y + a.sin() * 0.6);
                    self.solids.push(Solid::cylinder(q, 0.22, h, Surface::Duct, Role::Prop));
                    self.solids.push(Solid::cylinder(q + Vec3::Y * h, 0.32, 0.06, Surface::Metal, Role::Decor));
                }
            }
            3 => {
                // Stairhead with a red door.
                let Some(p) = roof.spot(r, 2.8) else { return };
                push(self, p, 1.4, ext(2.0, 1.4, 1.5), Surface::Concrete, Role::Prop);
                push(self, p, 2.87, ext(2.2, 0.08, 1.7), Surface::White, Role::Prop);
                push(self, p + if turn { Vec2::new(1.5, 0.0) } else { Vec2::new(0.0, 1.5) }, 1.05, ext(0.5, 1.05, 0.03), Surface::RunnerRed, Role::Decor);
            }
            4 => {
                // Water tank on a base.
                let Some(p) = roof.spot(r, 2.0) else { return };
                self.tank(Vec3::new(p.x, y, p.y), r);
            }
            5 => {
                // Solar rack.
                let Some(p) = roof.spot(r, 2.1) else { return };
                push(self, p, 0.3, ext(1.7, 0.3, 0.5), Surface::Metal, Role::Prop);
                let tilt = if turn { Quat::from_rotation_z(0.35) } else { Quat::from_rotation_x(0.35) };
                self.solids.push(
                    Solid::block(Vec3::new(p.x, y + 0.72, p.y), ext(1.8, 0.04, 1.0), Surface::RoofDark, Role::Prop).rotated(tilt),
                );
            }
            6 => {
                // Planter.
                let Some(p) = roof.spot(r, 1.9) else { return };
                push(self, p, 0.3, ext(1.7, 0.3, 0.7), Surface::Concrete, Role::Prop);
                push(self, p, 0.66, ext(1.5, 0.1, 0.52), Surface::Grass, Role::Decor);
            }
            7 => {
                // Duct run: a long vault.
                let Some(p) = roof.spot(r, 3.1) else { return };
                push(self, p, 0.45, ext(2.9, 0.45, 0.45), Surface::Duct, Role::Prop);
                for k in [-1.0, 0.0, 1.0] {
                    let o = if turn { Vec2::new(0.0, k * 1.9) } else { Vec2::new(k * 1.9, 0.0) };
                    push(self, p + o, 0.45, ext(0.06, 0.49, 0.49), Surface::Metal, Role::Decor);
                }
            }
            8 if r.chance(0.5) => {
                let Some(p) = roof.spot(r, 1.2) else { return };
                self.dish(Vec3::new(p.x, y, p.y), r);
            }
            8 => {
                // Antenna.
                let Some(p) = roof.spot(r, 0.9) else { return };
                let h = r.range(2.5, 5.5);
                push(self, p, 0.15, Vec3::new(0.5, 0.15, 0.5), Surface::Concrete, Role::Prop);
                self.solids.push(Solid::cylinder(Vec3::new(p.x, y + h, p.y), 0.09, h, Surface::Metal, Role::Prop));
                for k in 0..3 {
                    push(self, p, h * (1.2 + 0.25 * k as f32), ext(0.7 - 0.15 * k as f32, 0.03, 0.03), Surface::Metal, Role::Decor);
                }
                self.solids.push(Solid::cylinder(Vec3::new(p.x, y + h * 2.0 + 0.08, p.y), 0.12, 0.09, Surface::Beacon, Role::Decor));
                for k in 0..3 {
                    // Guy wires.
                    let a = k as f32 / 3.0 * TAU + 0.5;
                    self.cable(Vec3::new(p.x, y + h * 1.5, p.y), Vec3::new(p.x + a.cos() * 0.9, y, p.y + a.sin() * 0.9), 0.010, Surface::Metal);
                }
            }
            9 => {
                // Silo pair.
                let Some(p) = roof.spot(r, 3.4) else { return };
                for s in [-1.0, 1.0] {
                    let o = if turn { Vec2::new(0.0, s * 1.65) } else { Vec2::new(s * 1.65, 0.0) };
                    let h = 3.0 + s * 0.5;
                    let c = Vec3::new(p.x + o.x, y + h, p.y + o.y);
                    self.solids.push(Solid::cylinder(c, 1.5, h, Surface::Metal, Role::Prop));
                    self.solids.push(Solid::cylinder(c + Vec3::Y * h, 1.56, 0.08, Surface::RunnerYellow, Role::Decor));
                }
            }
            11 => {
                // Mechanical penthouse: a climbable block with louvres, pipes and
                // a lift motor room on top.
                let Some(p) = roof.spot(r, 4.6) else { return };
                let h = ext(3.2, 1.55, 2.3);
                push(self, p, 1.55, h, Surface::Concrete, Role::Prop);
                push(self, p, 3.17, h + Vec3::new(0.14, -1.48, 0.14), Surface::White, Role::Prop);
                for side in [-1.0f32, 1.0] {
                    let face = if turn { Vec2::new(side * (h.x + 0.03), 0.0) } else { Vec2::new(0.0, side * (h.z + 0.03)) };
                    for k in 0..7 {
                        push(self, p + face, 0.75 + k as f32 * 0.22, ext(1.5, 0.05, 0.05), Surface::Metal, Role::Decor);
                    }
                    push(self, p + face, 1.4, ext(1.62, 0.86, 0.02), Surface::RoofDark, Role::Decor);
                }
                let q = p + if turn { Vec2::new(0.0, 1.3) } else { Vec2::new(1.3, 0.0) };
                push(self, q, 3.85, ext(1.1, 0.62, 1.2), Surface::Metal, Role::Prop);
                let f = p - if turn { Vec2::new(0.0, 1.5) } else { Vec2::new(1.5, 0.0) };
                self.solids.push(Solid::cylinder(Vec3::new(f.x, y + 3.50, f.y), 0.95, 0.26, Surface::Metal, Role::Prop));
                self.fans.push(Fan { pos: Vec3::new(f.x, y + 3.80, f.y), radius: 0.86, updraft: false });
            }
            12 => {
                // Skylight: a low glazed ridge, warm from inside after dark.
                let Some(p) = roof.spot(r, 3.4) else { return };
                push(self, p, 0.22, ext(2.7, 0.22, 1.35), Surface::White, Role::Prop);
                let tilt = |s: f32| if turn { Quat::from_rotation_z(-s * 0.42) } else { Quat::from_rotation_x(s * 0.42) };
                for side in [-1.0f32, 1.0] {
                    let o = if turn { Vec2::new(side * 0.62, 0.0) } else { Vec2::new(0.0, side * 0.62) };
                    self.solids.push(
                        Solid::block(Vec3::new(p.x + o.x, y + 0.70, p.y + o.y), ext(2.55, 0.035, 0.70), Surface::Skylight, Role::Prop).rotated(tilt(side)),
                    );
                    // Glazing bars over the panes, and a gutter along the foot.
                    for k in -4..=4 {
                        let along = k as f32 * 0.64;
                        let q = if turn { Vec3::new(o.x, 0.0, along) } else { Vec3::new(along, 0.0, o.y) };
                        self.solids.push(
                            Solid::block(Vec3::new(p.x, y + 0.72, p.y) + q, ext(0.028, 0.045, 0.71), Surface::Metal, Role::Decor).rotated(tilt(side)),
                        );
                    }
                    push(self, p + o * 2.05, 0.46, ext(2.66, 0.04, 0.05), Surface::Metal, Role::Decor);
                }
                push(self, p, 0.98, ext(2.6, 0.05, 0.06), Surface::Metal, Role::Decor);
            }
            13 => {
                // Cooling tower with a big slow fan.
                let Some(p) = roof.spot(r, 2.3) else { return };
                for (dx, dz) in [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)] {
                    push(self, p + Vec2::new(dx, dz) * 1.05, 0.25, Vec3::new(0.09, 0.25, 0.09), Surface::Metal, Role::Decor);
                }
                self.solids.push(Solid::cylinder(Vec3::new(p.x, y + 1.6, p.y), 1.5, 1.1, Surface::White, Role::Prop));
                for h in [0.75, 1.6, 2.45] {
                    self.solids.push(Solid::cylinder(Vec3::new(p.x, y + h, p.y), 1.55, 0.05, Surface::Metal, Role::Decor));
                }
                self.solids.push(Solid::cylinder(Vec3::new(p.x, y + 2.86, p.y), 1.1, 0.18, Surface::Metal, Role::Prop));
                self.solids.push(Solid::cylinder(Vec3::new(p.x, y + 3.03, p.y), 1.0, 0.02, Surface::RoofDark, Role::Decor));
                self.fans.push(Fan { pos: Vec3::new(p.x, y + 3.08, p.y), radius: 0.98, updraft: false });
            }
            14 => {
                // Billboard on a steel frame, lit from below.
                let Some(p) = roof.spot(r, 4.2) else { return };
                let brand = (r.below(8) as f32 + 0.5) / 8.0;
                push(self, p, 3.9, ext(3.8, 1.9, 0.13), Surface::Sign, Role::Prop);
                self.solids.last_mut().expect("just added").tint = brand;
                for s in [-2.6, 0.0, 2.6] {
                    let o = if turn { Vec2::new(0.0, s) } else { Vec2::new(s, 0.0) };
                    push(self, p + o, 1.0, Vec3::new(0.10, 1.0, 0.10), Surface::Metal, Role::Prop);
                    let back = if turn { Vec2::new(0.8, 0.0) } else { Vec2::new(0.0, 0.8) };
                    let (a, b) = (p + o + back, p + o);
                    self.cable(Vec3::new(a.x, y, a.y), Vec3::new(b.x, y + 2.6, b.y), 0.05, Surface::Metal);
                }
                push(self, p, 1.95, ext(3.8, 0.05, 0.34), Surface::Metal, Role::Decor);
                // Frame, braces behind, and lamps on arms along the top.
                for h in [2.0, 5.8] {
                    push(self, p, h, ext(3.92, 0.07, 0.17), Surface::Metal, Role::Decor);
                }
                for s in [-3.86, 3.86] {
                    let o = if turn { Vec2::new(0.0, s) } else { Vec2::new(s, 0.0) };
                    push(self, p + o, 3.9, ext(0.07, 1.96, 0.17), Surface::Metal, Role::Decor);
                }
                let at = |s: f32, d: f32, h: f32| if turn { Vec3::new(p.x + d, y + h, p.y + s) } else { Vec3::new(p.x + s, y + h, p.y + d) };
                for s in [-2.6, 0.0] {
                    self.cable(at(s, 0.24, 2.1), at(s + 2.6, 0.24, 5.7), 0.035, Surface::Metal);
                    self.cable(at(s + 2.6, 0.24, 2.1), at(s, 0.24, 5.7), 0.035, Surface::Metal);
                }
                for s in [-2.5, 0.0, 2.5] {
                    self.cable(at(s, 0.0, 5.85), at(s, -0.95, 6.15), 0.028, Surface::Metal);
                    push(self, Vec2::new(at(s, -0.98, 0.0).x, at(s, -0.98, 0.0).z), 6.12, ext(0.26, 0.05, 0.10), Surface::Metal, Role::Decor);
                    push(self, Vec2::new(at(s, -0.98, 0.0).x, at(s, -0.98, 0.0).z), 6.06, ext(0.22, 0.015, 0.07), Surface::NeonAmber, Role::Decor);
                }
            }
            _ => {
                // Big raised pipe: slide under or climb over.
                let Some(p) = roof.spot(r, 4.4) else { return };
                let q = if turn { Quat::from_rotation_x(FRAC_PI_2) } else { Quat::from_rotation_z(FRAC_PI_2) };
                self.solids.push(Solid::cylinder(Vec3::new(p.x, y + 1.75, p.y), 0.6, 4.0, Surface::Duct, Role::Prop).rotated(q));
                for s in [-1.0, 1.0] {
                    let o = if turn { Vec2::new(0.0, s * 3.6) } else { Vec2::new(s * 3.6, 0.0) };
                    push(self, p + o, 0.6, ext(0.15, 0.6, 0.5), Surface::Concrete, Role::Prop);
                }
            }
        }
    }

    /// Street level: lit shop windows under awnings, seen from far above.
    fn shopfront(&mut self, bl: &Building, r: &mut Rng) {
        // Charcoal and navy downtown, green and wine among the brick houses.
        let own: &[usize] = match bl.district {
            District::Starter => &[2, 4, 1, 0],
            District::Downtown | District::Spire => &[0, 3, 5],
            District::Midtown => &[0, 4, 3],
            District::Industrial | District::Construction => &[0, 5],
        };
        let house = own[(bl.min.x * 7.0 + bl.min.y * 13.0).abs() as usize % own.len()];
        let (c, half) = (bl.center(), (bl.max - bl.min) * 0.5);
        for side in 0..4 {
            let f = Face::of(c, half, side);
            let mut s = -f.half + 1.2;
            while s < f.half - 4.0 {
                let w = r.range(2.6, 4.6).min(f.half - 1.0 - s);
                if r.chance(0.72) {
                    // Frame and glass, down to the pavement; every one a shop of its own.
                    let own_ = (bl.min.x * 3.7 + bl.min.y * 5.3 + s * 11.9 + side as f32 * 7.7).sin() * 4375.85;
                    self.solids.push(f.block([s, s + w], [0.09, 0.26], [0.12, 3.12], Surface::Shop, Role::Decor).tinted(own_ - own_.floor()));
                    // One cloth for a whole house, now and then a paler one.
                    let cloth = if r.below(5) == 0 { 1 } else { house };
                    self.solids.push(f.block([s - 0.1, s + w + 0.1], [0.1, 1.25], [3.25, 3.37], Surface::Cloth, Role::Decor).tinted(cloth as f32 / CLOTHS as f32 + 0.01));
                    if r.chance(0.35) {
                        // Signs of a district are lit alike, but for a few.
                        let own = match bl.district {
                            District::Downtown | District::Spire => Surface::NeonCyan,
                            _ => Surface::NeonAmber,
                        };
                        let neon = [own, own, Surface::NeonPink][r.below(3)];
                        self.solids.push(f.block([s + 0.2, s + w - 0.2], [0.2, 0.26], [3.5, 3.72], neon, Role::Decor));
                    }
                }
                s += w + r.range(0.5, 1.4);
            }
        }
        // Vertical ribs give plain towers some relief without getting in anyone's way.
        if bl.district != District::Starter {
            for side in 0..4 {
                let f = Face::of(c, half, side);
                for s in [-f.half + 0.12, f.half - 0.12] {
                    self.solids.push(f.block([s - 0.14, s + 0.14], [0.0, 0.10], [4.6, bl.roof - 0.3], Surface::White, Role::Decor));
                }
            }
        }
    }

    /// Non-colliding towers outside the play area, so the skyline never ends.
    pub fn backdrop(&mut self) {
        let mut r = self.rng(0, 0, 70);
        let mut ring = HALF_EXTENT + 45.0;
        while ring < 1500.0 {
            let n = (TAU * ring / 62.0) as usize;
            for k in 0..n {
                let a = (k as f32 + r.range(-0.3, 0.3)) / n as f32 * TAU;
                // Square-ish rings hug the city edge.
                let (s, c) = a.sin_cos();
                let sq = 1.0 / c.abs().max(s.abs());
                let p = Vec2::new(c, s) * ring * (0.45 + 0.55 * sq);
                // Not where one plays, nor in the sea.
                if p.x < super::QUAY + 40.0 || p.x.abs() < HALF_EXTENT + 25.0 && p.y.abs() < HALF_EXTENT + 25.0 {
                    continue;
                }
                let h = 18.0 + r.f().powi(3) * 120.0 + (ring - 940.0) * 0.03;
                let half = Vec3::new(r.range(12.0, 22.0), h * 0.5, r.range(12.0, 22.0));
                let s = *r.pick(&[Surface::FacadeConcrete, Surface::FacadeGlass, Surface::FacadePanel]);
                self.solids.push(Solid::block(Vec3::new(p.x, h * 0.5, p.y), half, s, Role::Decor).tinted(r.f()));
            }
            ring += 70.0;
        }
    }

    /// Place industrial climbable steel lattice Trusses along building sides, rooftop
    /// penthouses, construction scaffolding, crane masts, and shafts (strictly non-blocking).
    pub fn place_trusses(&mut self) {
        let sp = self
            .spawns
            .iter()
            .find(|s| s.district == District::Starter)
            .map(|s| Vec2::new(s.pos.x, s.pos.z))
            .unwrap_or(Vec2::ZERO);

        let mut order: Vec<usize> = (0..self.buildings.len()).collect();
        order.sort_by(|&a, &b| {
            let da = self.buildings[a].center().distance(sp);
            let db = self.buildings[b].center().distance(sp);
            da.total_cmp(&db)
        });

        let mut added = 0usize;
        let mut r = self.rng(9, 1, 909);
        for (idx, b) in order.into_iter().enumerate() {
            if added >= 60 {
                break;
            }
            let bl = self.buildings[b].clone();
            let dist_sp = bl.center().distance(sp);
            let take = idx < 4
                || (dist_sp < 120.0 && bl.district == District::Starter && added < 10)
                || (matches!(bl.district, District::Construction | District::Industrial) && r.chance(0.28))
                || (matches!(bl.district, District::Downtown | District::Midtown) && bl.roof >= 18.0 && r.chance(0.14));
            if !take || bl.roof < 10.0 {
                continue;
            }
            let c = bl.center();
            let half = (bl.max - bl.min) * 0.5;
            if half.min_element() < 4.5 {
                continue;
            }
            let side = if idx < 4 {
                let to_sp = sp - c;
                if to_sp.x.abs() > to_sp.y.abs() {
                    if to_sp.x >= 0.0 { 0 } else { 2 }
                } else if to_sp.y >= 0.0 {
                    1
                } else {
                    3
                }
            } else {
                r.below(4)
            };
            let (normal, out, width) = match side {
                0 => (Vec3::X, Vec2::new(half.x + 0.04, 0.0), half.y),
                1 => (Vec3::Z, Vec2::new(0.0, half.y + 0.04), half.x),
                2 => (Vec3::NEG_X, Vec2::new(-half.x - 0.04, 0.0), half.y),
                _ => (Vec3::NEG_Z, Vec2::new(0.0, -half.y - 0.04), half.x),
            };
            let side_shift = if width > 5.0 && idx >= 4 { r.range(-width * 0.35, width * 0.35) } else { 0.0 };
            let tangent = Vec2::new(-normal.z, normal.x);
            let base_xz = c + out + tangent * side_shift;
            let base_y = if idx < 4 { 0.0 } else { (bl.roof - r.range(12.0, 28.0)).max(0.0) };
            let height = (bl.roof - base_y).max(8.0);
            let candidate = Vec3::new(base_xz.x, base_y, base_xz.y);
            let blocks_route = |p: Vec3| {
                let d_xz = Vec2::new(p.x - candidate.x, p.z - candidate.z).length();
                d_xz < 4.5 && p.y >= base_y - 2.0 && p.y <= base_y + height + 2.5
            };
            let busy = self.links.iter().any(|l| l.path.iter().any(|w| blocks_route(w.pos)))
                || self.pads.iter().any(|p| blocks_route(p.pos))
                || self.mats.iter().any(|m| blocks_route(m.pos))
                || self.zips.iter().any(|z| blocks_route(z.a) || blocks_route(z.b));
            if busy {
                continue;
            }
            self.trusses.push(crate::world::Truss {
                base: candidate,
                height,
                normal,
                half_width: 0.52,
                pipe: false,
            });
            added += 1;
        }
    }
}
