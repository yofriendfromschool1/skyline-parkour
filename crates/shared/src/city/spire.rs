//! The two hand-designed set pieces: the central megatower and the floating
//! wallrun alley downtown.

use super::r#gen::Gen;
use super::pieces::{BALCONY, Face, Piece};
use super::{Building, District, Kit, Level, Link, LinkKind};
use crate::bot::{Leg, Waypoint};
use crate::world::{Role, Solid, Surface};
use glam::{Vec2, Vec3};

/// Half size and roof height of each stage of the megatower.
pub const TIERS: [(f32, f32); 5] = [(50.0, 44.0), (37.0, 82.0), (27.0, 122.0), (18.5, 162.0), (11.5, 200.0)];
pub const CROWN: f32 = 226.0;

impl Gen {
    /// Satellites around the base; they plug into the normal connection pass.
    pub fn spire_buildings(&mut self) {
        for gx in -2i32..=2 {
            for gz in -2i32..=2 {
                if gx.abs() < 2 && gz.abs() < 2 {
                    continue;
                }
                let mut r = self.rng(gx as i64 + 50, gz as i64 + 50, 77);
                let c = Vec2::new(gx as f32, gz as f32) * 36.0;
                let half = Vec2::new(r.range(14.4, 15.4), r.range(14.4, 15.4));
                let roof = 34.0 + (r.below(5) as f32) * 1.3;
                let mid = super::BLOCKS / 2;
                let block = (if gx < 0 { mid - 1 } else { mid }, if gz < 0 { mid - 1 } else { mid });
                self.building(block, District::Spire, c - half, c + half, roof, Surface::FacadePanel, r.f());
            }
        }
        let (h, top) = TIERS[0];
        let mid = super::BLOCKS / 2;
        self.spire = self.building((mid - 1, mid - 1), District::Spire, Vec2::splat(-h), Vec2::splat(h), top, Surface::FacadeGlass, 0.9);
        self.buildings[self.spire].tower = Some(TIERS[1].0);
    }

    pub fn spire_tower(&mut self) {
        let mut path = Vec::new();
        for w in TIERS.windows(2) {
            let ((_, y0), (half, y1)) = (w[0], w[1]);
            self.solids.push(
                Solid::from_min_max(
                    Vec3::new(-half, y0 - 0.5, -half),
                    Vec3::new(half, y1, half),
                    Surface::FacadeGlass,
                    Role::Building,
                )
                .tinted(0.9),
            );
            // White corner fins and a lit band under each terrace.
            for (sx, sz) in [(-1.0, -1.0), (-1.0, 1.0), (1.0, -1.0), (1.0, 1.0)] {
                self.solids.push(Solid::block(
                    Vec3::new(sx * half, (y0 + y1) * 0.5, sz * half),
                    Vec3::new(0.5, (y1 - y0) * 0.5 + 0.35, 0.5),
                    Surface::White,
                    Role::Building,
                ));
            }
            self.solids.push(Solid::block(
                Vec3::new(0.0, y1 - 0.9, 0.0),
                Vec3::new(half + 0.06, 0.18, half + 0.06),
                Surface::NeonCyan,
                Role::Decor,
            ));
        }
        use Piece::*;
        let plans: [(usize, f32, &[Piece]); 4] = [
            (1, -30.0, &[Scaffold, Wallrun, Chimney, Pad]),
            (0, -22.0, &[Chimney, Scaffold, Turn, Scaffold]),
            (3, -14.0, &[Scaffold, Chimney, Chimney]),
            (2, -9.0, &[Scaffold, Turn, Scaffold, Turn, Pad]),
        ];
        for (k, (side, s0, seq)) in plans.into_iter().enumerate() {
            let (half, y1) = TIERS[k + 1];
            let f = Face::of(Vec2::ZERO, Vec2::splat(half), side);
            let part = self.face_climb(f, s0, TIERS[k].1, y1, seq);
            // Walk round the terrace to where the climb starts.
            if let Some(last) = path.last().map(|w: &Waypoint| w.pos) {
                let gap = TIERS[k].0 - half;
                self.around(&mut path, last, part[0].pos, half + gap * 0.62);
            }
            self.spire_climbs.push((k, part.clone()));
            path.extend(part);
        }

        // Crown: a slim core with platforms winding round it.
        let y0 = TIERS[4].1;
        let core = 2.6;
        self.solids.push(Solid::from_min_max(
            Vec3::new(-core, y0 - 0.5, -core),
            Vec3::new(core, CROWN - 0.4, core),
            Surface::White,
            Role::Building,
        ));
        let last = path.last().unwrap().pos;
        let steps = 8;
        let rise = (CROWN - y0) / (steps + 1) as f32;
        let ring = core + 1.5;
        let corner = |k: usize| {
            let (x, z) = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)][k % 4];
            Vec3::new(x * ring, 0.0, z * ring)
        };
        let start = corner(0) + Vec3::new(-3.4, y0, 0.0);
        self.around(&mut path, last, start, 6.8);
        path.push(Waypoint::new(start, Leg::Run));
        for k in 0..steps {
            let top = y0 + rise * (k + 1) as f32;
            let c = corner(k) + Vec3::Y * (top - 0.15);
            self.solids.push(Solid::block(c, Vec3::new(1.5, 0.15, 1.5), Surface::RunnerRed, Role::Route));
            path.push(Waypoint::new(c + Vec3::Y * 0.15, Leg::Ledge));
        }
        // Crown deck: a ring with a gap above the last platforms.
        let deck = |x0: f32, x1: f32, z0: f32, z1: f32| {
            Solid::from_min_max(Vec3::new(x0, CROWN - 0.4, z0), Vec3::new(x1, CROWN, z1), Surface::White, Role::Route)
        };
        self.solids.push(deck(-core, core, -core, core));
        self.solids.push(deck(-7.5, core, -7.5, -core));
        path.push(Waypoint::new(Vec3::new(-1.0, CROWN, -4.4), Leg::Ledge));
        path.push(Waypoint::new(Vec3::new(0.0, CROWN, -1.6), Leg::Run));
        // Beacon mast.
        self.solids.push(Solid::cylinder(Vec3::new(0.6, CROWN + 9.0, 0.6), 0.35, 9.0, Surface::White, Role::Prop));
        self.solids.push(Solid::cylinder(Vec3::new(0.6, CROWN + 18.6, 0.6), 0.9, 0.7, Surface::Beacon, Role::Decor));
        for k in 0..3 {
            self.solids.push(Solid::cylinder(Vec3::new(0.6, CROWN + 6.0 + k as f32 * 4.0, 0.6), 1.2 - k as f32 * 0.25, 0.09, Surface::NeonCyan, Role::Decor));
        }

        let base = path[0].pos;
        let gates = {
            let mut g = vec![Vec3::new(base.x, base.y, base.z)];
            for (_, climb) in &self.spire_climbs {
                let mid = climb[climb.len() / 2].pos;
                g.push(mid);
                g.push(climb.last().unwrap().pos);
            }
            g.push(path.last().unwrap().pos);
            g
        };
        // Back the start off a little so the first gate is a running start.
        let begin = base + Vec3::new(0.0, 0.0, 4.5);
        let mut full = vec![Waypoint::new(begin, Leg::Run)];
        full.extend(path);
        self.course("Spire Ascent", "Every technique, 180 metres straight up", Level::Master, Kit::None, District::Spire, gates, full);
    }

    /// Waypoints round a square ring of half size `r` from `a` to `b`.
    pub fn around(&self, path: &mut Vec<Waypoint>, a: Vec3, b: Vec3, r: f32) {
        self.around_at(path, Vec2::ZERO, a, b, r);
    }

    pub fn around_at(&self, path: &mut Vec<Waypoint>, c: Vec2, a: Vec3, b: Vec3, r: f32) {
        let side = |p: Vec3| {
            let d = Vec2::new(p.x, p.z) - c;
            if d.x.abs() > d.y.abs() { if d.x > 0.0 { 0 } else { 2 } } else if d.y > 0.0 { 1 } else { 3 }
        };
        // Corner k sits between side k and side k+1.
        let corner = |k: i32| {
            let (x, z) = [(1.0, 1.0), (-1.0, 1.0), (-1.0, -1.0), (1.0, -1.0)][k.rem_euclid(4) as usize];
            Vec3::new(c.x + x * r, a.y, c.y + z * r)
        };
        let (sa, sb) = (side(a), side(b));
        // Step off the wall onto the ring first.
        let snap = |p: Vec3, s: i32| {
            let mut q = Vec3::new(p.x, a.y, p.z);
            match s {
                0 => q.x = c.x + r,
                1 => q.z = c.y + r,
                2 => q.x = c.x - r,
                _ => q.z = c.y - r,
            }
            q
        };
        path.push(Waypoint::new(snap(a, sa), Leg::Run));
        let fwd = (sb - sa).rem_euclid(4);
        if fwd <= 2 {
            for k in 0..fwd {
                path.push(Waypoint::new(corner(sa + k), Leg::Run));
            }
        } else {
            path.push(Waypoint::new(corner(sa - 1), Leg::Run));
        }
        path.push(Waypoint::new(snap(b, sb), Leg::Run));
    }

    /// A 210 m trench hung over a downtown avenue: wallrun corridors, a vault, a
    /// slide, a chimney and a launch pad.
    pub fn alley(&mut self) {
        let o = Vec2::new(112.0, -300.0);
        let f = Face { o, n: Vec2::Y, t: Vec2::X, half: 105.0 };
        let y = 66.0;
        const W: f32 = 2.6;
        self.reserved.push((Vec2::new(100.0, -309.0), Vec2::new(345.0, -291.0)));
        let mut path = Vec::new();
        let mut gates = Vec::new();
        let deck = |g: &mut Gen, a: f32, b: f32, y: f32| {
            g.solids.push(f.block([a, b], [-W - 0.6, W + 0.6], [y - 0.5, y], Surface::White, Role::Route));
            for d in [-W - 0.62, W + 0.5] {
                g.solids.push(f.block([a, b], [d, d + 0.12], [y - 0.52, y + 0.03], Surface::RunnerRed, Role::Decor));
            }
            let mid = (a + b) * 0.5;
            g.solids.push(f.block([mid - 1.4, mid + 1.4], [-0.45, 0.45], [0.0, y - 0.5], Surface::Concrete, Role::Building));
        };
        let wall = |g: &mut Gen, a: f32, b: f32, side: f32, y: f32, c: Surface| {
            let d = if side > 0.0 { [W, W + 0.5] } else { [-W - 0.5, -W] };
            g.solids.push(f.block([a, b], d, [y - 5.0, y + 7.0], Surface::Concrete, Role::Route));
            let face = if side > 0.0 { [W - 0.03, W] } else { [-W, -W + 0.03] };
            g.solids.push(f.block([a + 0.3, b - 0.3], face, [y + 1.0, y + 1.3], c, Role::Decor));
            g.solids.push(f.block([a + 0.3, b - 0.3], face, [y + 5.8, y + 5.95], Surface::NeonCyan, Role::Decor));
        };
        let wp = |s: f32, d: f32, y: f32, l: Leg| Waypoint::new(f.at(s, d, y), l);

        deck(self, -2.0, 14.0, y);
        path.push(wp(1.0, 0.0, y, Leg::Run));
        gates.push(f.at(3.5, 0.0, y));
        // 1: single wall on the right.
        wall(self, 13.0, 31.0, 1.0, y, Surface::RunnerRed);
        path.push(wp(10.0, 1.5, y, Leg::Run));
        path.push(wp(33.0, 0.4, y, Leg::Wallrun(1.0)));
        deck(self, 30.0, 41.0, y);
        gates.push(f.at(34.0, 0.0, y));
        // 2: corridor, needs at least one kick across.
        for side in [-1.0, 1.0] {
            wall(self, 40.0, 68.0, side, y, Surface::RunnerCyan);
        }
        path.push(wp(38.5, 0.6, y, Leg::Run));
        path.push(wp(71.0, 0.0, y, Leg::Corridor(1.0)));
        deck(self, 67.5, 84.0, y);
        gates.push(f.at(79.0, 0.0, y));
        // 3: vault rail into a long jump.
        self.solids.push(f.block([75.0, 75.4], [-W, W], [y, y + 0.95], Surface::RunnerOrange, Role::Route));
        path.push(wp(80.0, 0.0, y, Leg::Run));
        path.push(wp(95.0, 0.0, y, Leg::LongJump));
        deck(self, 92.5, 112.0, y);
        // 4: slide under a duct.
        self.solids.push(f.block([101.0, 103.0], [-W - 0.4, W + 0.4], [y + 1.12, y + 3.6], Surface::Duct, Role::Route));
        self.solids.push(f.block([100.96, 101.0], [-W - 0.4, W + 0.4], [y + 1.12, y + 1.4], Surface::RunnerYellow, Role::Decor));
        path.push(wp(104.5, 0.0, y, Leg::Slide));
        gates.push(f.at(106.5, 0.0, y));
        // 5: second corridor, slightly longer.
        for side in [-1.0, 1.0] {
            wall(self, 111.0, 141.0, side, y, Surface::RunnerRed);
        }
        path.push(wp(109.5, -0.6, y, Leg::Run));
        path.push(wp(143.5, 0.0, y, Leg::Corridor(-1.0)));
        deck(self, 140.0, 154.5, y);
        gates.push(f.at(146.5, 0.0, y));
        // 6: chimney.
        let top = y + 12.0;
        self.solids.push(f.block([150.0, 150.6], [-W, W], [y + 2.4, top + 1.6], Surface::Concrete, Role::Route));
        self.solids.push(f.block([153.9, 162.0], [-W, W], [y - 0.5, top], Surface::Concrete, Role::Route));
        for d in [-1.0, 1.0] {
            self.solids.push(f.block([150.59, 150.63], [d - 0.12, d + 0.12], [y + 2.6, top + 1.4], Surface::RunnerRed, Role::Decor));
            self.solids.push(f.block([153.87, 153.91], [d - 0.12, d + 0.12], [y + 0.4, top - 0.1], Surface::RunnerRed, Role::Decor));
        }
        path.push(wp(147.0, 0.0, y, Leg::Run));
        path.push(wp(155.6, 0.0, top, Leg::Chimney));
        gates.push(f.at(156.5, 0.0, top));
        // 7: steel catwalk + vertical lattice Truss ladder to the last stretch (zero bounce pads!).
        let last = top + 8.0;
        deck(self, 159.0, 171.2, top);
        self.trusses.push(crate::world::Truss {
            base: f.at(170.95, 0.0, top),
            height: 8.15,
            normal: Vec3::new(-f.t.x, 0.0, -f.t.y),
            half_width: 0.56,
            pipe: false,
        });
        path.push(wp(170.2, 0.0, top, Leg::Run));
        path.push(wp(174.0, 0.0, last, Leg::Truss));
        deck(self, 171.0, 186.0, last);
        // 8: wall on the left, then the finish deck.
        wall(self, 185.0, 203.0, -1.0, last, Surface::RunnerCyan);
        path.push(wp(182.0, -1.5, last, Leg::Run));
        path.push(wp(206.0, -0.4, last, Leg::Wallrun(-1.0)));
        deck(self, 202.0, 218.0, last);
        path.push(wp(211.0, 0.0, last, Leg::Run));
        gates.push(f.at(211.0, 0.0, last));

        self.course("Downtown Wallrun Alley", "Chain wallruns through the hanging trench", Level::Advanced, Kit::None, District::Downtown, gates, path);
        // Ways out: cables from the finish deck are added with the long lines.
        self.high_points.push((f.at(215.5, 0.0, last), usize::MAX));
    }

    /// A tower face whose strip `s` x `0..depth` is not crossed by any lane.
    fn free_face(&self, b: usize, c: Vec2, half: f32, first: usize, s: [f32; 2], depth: f32) -> Option<(Face, usize, f32)> {
        let v = |p: Vec3| Vec2::new(p.x, p.z);
        // Every face in both directions, centred first, then shifted along it.
        (0..24).find_map(|n| {
            let shift = [0.0, 3.4, -3.4][n / 8];
            let n = n % 8;
            let side = (first + n / 2) % 4;
            let f = Face::of(c, Vec2::splat(half), side);
            let f = if n % 2 == 1 { f.flip() } else { f };
            let clear = self.lanes[b].iter().all(|l| {
                (0..=10).all(|k| {
                    let q = l.a.lerp(l.b, k as f32 / 10.0) - v(f.at(0.0, 0.0, 0.0));
                    let (qs, qd) = (q.dot(f.t) - shift, q.dot(f.n));
                    qs < s[0] - l.w || qs > s[1] + l.w || qd < -0.5 || qd > depth + l.w
                })
            });
            clear.then_some((f, side, shift))
        })
    }

    /// Climbs up the setbacks of an ordinary downtown tower.
    pub fn tower_climbs(&mut self, b: usize, stages: &[(f32, f32)]) {
        let Building { district, .. } = self.buildings[b];
        debug_assert_eq!(district, District::Downtown);
        let c = self.buildings[b].center();
        let mut floor = self.buildings[b].roof;
        let mut r = self.rng(b as i64, 3, 91);
        let mut side = r.below(4);
        for (k, &(half, top)) in stages.iter().enumerate() {
            let rise = top - floor;
            let mut shaft = false;
            let mut shift = 0.0;
            let mut f = Face::of(c, Vec2::splat(half), side);
            if r.chance(0.5) {
                f = f.flip();
            }
            // Terrace-level pieces go where no incoming line lands; upper stages
            // have the ledge to themselves.
            if k == 0 {
                let want = r.chance(0.7);
                if let Some(face) = want.then(|| self.free_face(b, c, half, side, [-6.8, 4.6], 4.2)).flatten() {
                    (f, side, shift) = face;
                    shaft = true;
                } else if let Some(face) = self.free_face(b, c, half, side, [-4.0, 3.2], 1.7) {
                    (f, side, shift) = face;
                }
            }
            let (kind, path) = if shaft {
                let (s, mut p) = self.chimney(f, shift - 5.5, floor, rise, 4.0, false);
                p.push(Waypoint::new(f.at(s, -1.2, top), Leg::Run));
                // Later props keep off the shaft's floor too.
                let v = |p: Vec3| Vec2::new(p.x, p.z);
                self.lanes[b].push(super::r#gen::Lane { a: v(f.at(shift - 6.5, 2.0, 0.0)), b: v(f.at(shift + 4.4, 2.0, 0.0)), w: 2.6 });
                (LinkKind::Chimney, p)
            } else {
                let (_, p) = self.scaffold(f, shift - (half - 0.8).min(5.8), floor, rise, 0.0, 1.6);
                (LinkKind::Scaffold, p)
            };
            self.links.push(Link { kind, from: b, to: b, path });
            floor = top;
            side += 1 + r.below(2);
        }
        let _ = BALCONY;
    }

    /// 7 distinct named exterior-climbable Legacy Tall Skyscrapers (Tiers 1–4, 78 m to 286 m!)
    /// placed cleanly along the outer skyline rim so zero existing blocks/links are disturbed.
    pub fn legacy_tall_towers(&mut self) {
        type TowerSpec = (&'static str, &'static str, Level, District, Vec2, f32, f32, Surface);
        let specs: [TowerSpec; 7] = [
            ("Harbor Watch Tower", "Tier 1 Novice: 78 m exterior steel truss climb", Level::Novice, District::Industrial, Vec2::new(-560.0, 955.0), 17.0, 78.0, Surface::FacadeConcrete),
            ("Mercer Loft Tower", "Tier 1 Novice: 88 m brick-and-steel facade climb", Level::Novice, District::Starter, Vec2::new(180.0, 955.0), 17.0, 88.0, Surface::FacadeBrick),
            ("Midtown Exchange Tower", "Tier 2 Intermediate: 136 m commercial tower climb", Level::Intermediate, District::Midtown, Vec2::new(955.0, 260.0), 19.0, 136.0, Surface::FacadePanel),
            ("Steelworks Crane Tower", "Tier 2 Intermediate: 152 m industrial truss climb", Level::Intermediate, District::Industrial, Vec2::new(-180.0, -955.0), 19.0, 152.0, Surface::FacadeConcrete),
            ("Citadel North Tower", "Tier 3 Advanced: 198 m high-altitude exterior climb", Level::Advanced, District::Downtown, Vec2::new(260.0, -955.0), 20.0, 198.0, Surface::FacadeGlass),
            ("Vanguard Glass Tower", "Tier 3 Advanced: 224 m glass curtain-wall ascent", Level::Advanced, District::Downtown, Vec2::new(955.0, -260.0), 20.0, 224.0, Surface::FacadeGlass),
            ("Apex East Megatower", "Tier 4 Master: 286 m extreme exterior truss gauntlet", Level::Master, District::Spire, Vec2::new(955.0, 0.0), 28.0, 286.0, Surface::FacadeGlass),
        ];
        for (name, blurb, level, district, c, h, roof, surf) in specs {
            // Solid plaza base apron so spawn is supported cleanly above sea level.
            let pad = h + 14.0;
            self.solids.push(Solid::from_min_max(Vec3::new(c.x - pad, -1.0, c.y - pad), Vec3::new(c.x + pad, 0.20, c.y + pad), Surface::Sidewalk, Role::Ground));
            // Multi-tier sculptural skyscraper: every climb stage <= 38 m with wide resting terraces!
            let stages = ((roof / 38.0).ceil() as usize).max(2);
            let step = ((h - 7.5) / stages as f32).max(1.8);
            let mut prev_y = 0.20f32;
            let mut path = vec![Waypoint::new(Vec3::new(c.x, 0.20, c.y + h + 4.0), Leg::Run)];
            let mut gates = vec![Vec3::new(c.x, 0.20, c.y + h + 3.2)];
            for s in 0..stages {
                let frac = (s + 1) as f32 / stages as f32;
                let top = if s + 1 == stages { roof } else { (roof * frac).round() };
                let sh = (h - s as f32 * step).max(7.5);
                let y0 = if s == 0 { 0.0 } else { prev_y - 0.1 };
                self.solids.push(Solid::from_min_max(Vec3::new(c.x - sh, y0, c.y - sh), Vec3::new(c.x + sh, top, c.y + sh), surf, Role::Building));
                self.solids.push(Solid::from_min_max(Vec3::new(c.x - sh - 0.2, top - 0.38, c.y - sh - 0.2), Vec3::new(c.x + sh + 0.2, top, c.y + sh + 0.2), Surface::Concrete, Role::Decor));
                let tx = c.x + if s % 2 == 0 { -3.5 } else { 3.5 };
                self.trusses.push(crate::world::Truss {
                    base: Vec3::new(tx, prev_y, c.y + sh + 0.05),
                    height: top - prev_y + 0.15,
                    normal: Vec3::Z,
                    half_width: 0.60,
                    pipe: s % 2 == 1,
                });
                let land_z = if s + 1 < stages {
                    let next_sh = (h - (s + 1) as f32 * step).max(7.5);
                    (sh + next_sh) * 0.5
                } else {
                    sh - 2.6
                };
                path.push(Waypoint::new(Vec3::new(tx, prev_y, c.y + sh + 0.85), Leg::Run));
                path.push(Waypoint::new(Vec3::new(tx, top, c.y + land_z), Leg::Truss));
                gates.push(Vec3::new(tx, top, c.y + land_z));
                prev_y = top;
            }
            let start_yaw = crate::movement::yaw_of(gates[0] - path[0].pos);
            self.courses.push(super::Course { name, blurb, level, kit: super::Kit::None, district, gates, start_yaw, path });
        }
    }
}
