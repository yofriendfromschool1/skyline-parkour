//! Dedicated procedural **Floor Is Lava** vertical-ascent gauntlet map (~650×650 m).
//!
//! Completely separate from Free-Roam City: zero world bounce pads, dense tiered skyline
//! spiraling inward from street level (`y = 0`) all the way to the central **285 m Apex
//! Summit Tower** (`lava_summit = (0.0, 286.5, 0.0)`). Styled authentically for BOTH
//! **Legacy** (concrete/brick/steel trusses/rooftop updraft fans/billboards) and **Reborn**
//! (glass/white architectural towers/vertical climb pipes/glass skybridges/breakable panes).

use super::{Building, City, Course, District, Fan, Kit, Level, Link, LinkKind, Spawn};
use crate::GameMode;
use crate::bot::{Leg, Waypoint};
use crate::rng::Rng;
use crate::world::{Door, DoorKind, Features, Role, Solid, Surface, Truss};
use glam::{Quat, Vec2, Vec3};

/// Exact summit beacon dot position hovering cleanly above the Apex Summit Tower roof.
pub const LAVA_SUMMIT: Vec3 = Vec3::new(0.0, 286.5, 0.0);
/// Street-level start position facing north toward the rising gauntlet spiral.
pub const LAVA_SPAWN: Vec3 = Vec3::new(0.0, 0.05, 118.0);
/// Bowl half-extent (~650 × 650 m urban arena).
pub const LAVA_HALF: f32 = 325.0;
const APEX_HALF: f32 = 22.0;
const APEX_ROOF: f32 = 285.0;

struct Builder {
    seed: u64,
    mode: GameMode,
    r: Rng,
    solids: Vec<Solid>,
    buildings: Vec<Building>,
    trusses: Vec<Truss>,
    doors: Vec<Door>,
    fans: Vec<Fan>,
    links: Vec<Link>,
    /// Protected XZ footprints `(min, max)` so decorative/alternate towers never clip the primary route.
    keep_out: Vec<(Vec2, Vec2)>,
}

impl Builder {
    fn new(seed: u64, mode: GameMode) -> Self {
        Self {
            seed,
            mode,
            r: Rng::new(seed ^ 0x1A7A_6A07 ^ (mode as u64).wrapping_mul(0x9E37_79B9)),
            solids: Vec::new(),
            buildings: Vec::new(),
            trusses: Vec::new(),
            doors: Vec::new(),
            fans: Vec::new(),
            links: Vec::new(),
            keep_out: Vec::new(),
        }
    }

    fn pipe(&self) -> bool {
        self.mode == GameMode::Reborn
    }

    fn tower_surface(&mut self, tier: usize) -> (Surface, f32) {
        if self.mode == GameMode::Reborn {
            match tier % 3 {
                0 => (Surface::White, 0.96),
                1 => (Surface::FacadeGlass, 0.92),
                _ => (Surface::FacadePanel, 0.94),
            }
        } else {
            let s = match tier % 4 {
                0 => Surface::FacadeBrick,
                1 => Surface::FacadeConcrete,
                2 => Surface::FacadePanel,
                _ => Surface::FacadeGlass,
            };
            (s, self.r.range(0.68, 0.96))
        }
    }

    fn accent_surface(&self, tier: usize) -> Surface {
        if self.mode == GameMode::Reborn {
            match tier % 3 {
                0 => Surface::RunnerCyan,
                1 => Surface::NeonCyan,
                _ => Surface::RunnerRed,
            }
        } else {
            match tier % 3 {
                0 => Surface::RunnerOrange,
                1 => Surface::RunnerRed,
                _ => Surface::RunnerYellow,
            }
        }
    }

    fn protect(&mut self, min: Vec2, max: Vec2, pad: f32) {
        self.keep_out.push((min - Vec2::splat(pad), max + Vec2::splat(pad)));
    }

    fn overlaps_keep_out(&self, min: Vec2, max: Vec2) -> bool {
        self.keep_out.iter().any(|(a, b)| min.x < b.x && max.x > a.x && min.y < b.y && max.y > a.y)
    }

    fn add_tower(&mut self, center: Vec2, half: Vec2, roof: f32, tier: usize, decorate_billboard: bool) -> usize {
        let min = center - half;
        let max = center + half;
        let (surface, tint) = self.tower_surface(tier);
        let accent = self.accent_surface(tier);
        let idx = self.buildings.len();
        self.solids.push(
            Solid::from_min_max(Vec3::new(min.x, 0.0, min.y), Vec3::new(max.x, roof, max.y), surface, Role::Building).tinted(tint),
        );
        // Clean flat roof slab cap so visuals read crisply from above and below.
        let cap_surf = if self.mode == GameMode::Reborn { Surface::White } else { Surface::RoofDark };
        self.solids.push(
            Solid::from_min_max(
                Vec3::new(min.x - 0.15, roof - 0.35, min.y - 0.15),
                Vec3::new(max.x + 0.15, roof, max.y + 0.15),
                cap_surf,
                Role::Decor,
            ),
        );
        // Architectural cornice accent stripe around roofline (Decor so runners never snag).
        self.solids.push(
            Solid::from_min_max(
                Vec3::new(min.x - 0.22, roof - 0.95, min.y - 0.22),
                Vec3::new(max.x + 0.22, roof - 0.55, max.y + 0.22),
                accent,
                Role::Decor,
            ),
        );
        if decorate_billboard && roof >= 26.0 && half.min_element() >= 8.0 {
            self.add_billboard(center, half, roof, tier);
        }
        self.buildings.push(Building {
            block: (0, 0),
            district: District::Spire,
            min,
            max,
            roof,
            tower: None,
        });
        idx
    }

    /// Clean procedural facade billboard (`Role::Decor` so wallrunners never snag).
    fn add_billboard(&mut self, center: Vec2, half: Vec2, roof: f32, side_hint: usize) {
        let side = side_hint % 4;
        let plate = ((self.seed as usize + side_hint * 3) % 8) as f32 / 8.0 + 0.0625;
        let bh = self.r.range(4.2, 7.0).min((roof - 8.0).max(4.5));
        let top = (roof - 2.4).max(bh + 4.0);
        let mid_y = top - bh * 0.5;
        let (bw, out, pos, rot) = match side {
            0 => (
                (half.x * 1.45).clamp(6.0, 14.0),
                0.28,
                Vec3::new(center.x, mid_y, center.y + half.y + 0.16),
                Quat::IDENTITY,
            ),
            1 => (
                (half.x * 1.45).clamp(6.0, 14.0),
                0.28,
                Vec3::new(center.x, mid_y, center.y - half.y - 0.16),
                Quat::from_rotation_y(std::f32::consts::PI),
            ),
            2 => (
                (half.y * 1.45).clamp(6.0, 14.0),
                0.28,
                Vec3::new(center.x + half.x + 0.16, mid_y, center.y),
                Quat::from_rotation_y(std::f32::consts::FRAC_PI_2),
            ),
            _ => (
                (half.y * 1.45).clamp(6.0, 14.0),
                0.28,
                Vec3::new(center.x - half.x - 0.16, mid_y, center.y),
                Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2),
            ),
        };
        let frame_s = if self.mode == GameMode::Reborn { Surface::White } else { Surface::Metal };
        self.solids.push(Solid::block(pos, Vec3::new(bw * 0.5 + 0.18, bh * 0.5 + 0.18, out * 0.5), frame_s, Role::Decor).rotated(rot).tinted(0.22));
        let plate_off = rot * Vec3::new(0.0, 0.0, out * 0.5 + 0.04);
        self.solids.push(Solid::block(pos + plate_off, Vec3::new(bw * 0.5, bh * 0.5, 0.04), Surface::Plate, Role::Decor).rotated(rot).tinted(plate));
    }

    fn add_deck(&mut self, a: Vec3, b: Vec3, width: f32) {
        let min_x = a.x.min(b.x) - width * 0.5;
        let max_x = a.x.max(b.x) + width * 0.5;
        let min_z = a.z.min(b.z) - width * 0.5;
        let max_z = a.z.max(b.z) + width * 0.5;
        let y = a.y;
        let deck_s = if self.mode == GameMode::Reborn { Surface::White } else { Surface::Metal };
        let rail_s = if self.mode == GameMode::Reborn { Surface::RunnerCyan } else { Surface::RunnerOrange };
        self.solids.push(Solid::from_min_max(Vec3::new(min_x, y - 0.45, min_z), Vec3::new(max_x, y, max_z), deck_s, Role::Route));
        // Thin visual edge trim (Decor) so paths read effortlessly against the skyline & lava glow.
        self.solids.push(Solid::from_min_max(Vec3::new(min_x - 0.08, y - 0.25, min_z - 0.08), Vec3::new(max_x + 0.08, y - 0.08, max_z + 0.08), rail_s, Role::Decor));
        self.protect(Vec2::new(min_x, min_z), Vec2::new(max_x, max_z), 2.8);
    }

    /// Add a cardinal-aligned skybridge (single segment or clean L-turn with corner platform).
    fn add_cardinal_bridge(&mut self, from: Vec3, to: Vec3, path: &mut Vec<Waypoint>, width: f32) {
        let dx = (to.x - from.x).abs();
        let dz = (to.z - from.z).abs();
        if dx <= 0.6 || dz <= 0.6 {
            self.add_deck(from, to, width);
        } else {
            // Clean L-turn deck: go along whichever axis moves outward from the tower face first.
            let corner = Vec3::new(to.x, from.y, from.z);
            self.add_deck(from, corner, width);
            self.add_deck(corner, to, width);
            path.push(Waypoint::new(corner, Leg::Run));
        }
    }

    fn add_truss_climb(&mut self, base: Vec3, normal: Vec3, top_y: f32, path: &mut Vec<Waypoint>) {
        let height = (top_y - base.y + 0.15).max(3.0);
        self.trusses.push(Truss {
            base,
            height,
            normal,
            half_width: if self.pipe() { 0.28 } else { 0.48 },
            pipe: self.pipe(),
        });
        let approach = base + normal * 1.1;
        let topout = Vec3::new(base.x, top_y, base.z) - normal * 1.85;
        path.push(Waypoint::new(approach, Leg::Run));
        path.push(Waypoint::new(topout, Leg::Truss));
    }

    /// Legacy mechanical updraft fan (strictly off the primary bot route!).
    fn add_updraft_fan(&mut self, at: Vec3, radius: f32) {
        let rim = radius + 0.28;
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.42, rim, 0.42, Surface::Metal, Role::Prop).tinted(0.24));
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.78, radius * 0.96, 0.08, Surface::RoofDark, Role::Decor));
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.90, radius * 0.98, 0.02, Surface::Grate, Role::Decor));
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.85, rim + 0.04, 0.05, Surface::RunnerYellow, Role::Decor).tinted(0.75));
        self.fans.push(Fan { pos: at + Vec3::Y * 0.92, radius, updraft: true });
    }

    /// Reborn breakable glass shortcut vestibule on an alternate rooftop.
    fn add_glass_pane(&mut self, base: Vec3, normal: Vec3) {
        let right = Vec3::new(normal.z, 0.0, -normal.x);
        let (hw, h) = (1.35, 2.75);
        let rot = Quat::from_rotation_y(f32::atan2(normal.x, normal.z));
        for s in [-1.0f32, 1.0] {
            self.solids.push(Solid::block(base + right * s * (hw + 0.14) + Vec3::Y * (h * 0.5), Vec3::new(0.14, h * 0.5 + 0.08, 0.16), Surface::Metal, Role::Prop).rotated(rot).tinted(0.22));
        }
        self.solids.push(Solid::block(base + Vec3::Y * (h + 0.12), Vec3::new(hw + 0.28, 0.12, 0.18), Surface::Metal, Role::Prop).rotated(rot).tinted(0.22));
        self.doors.push(Door { pos: base, normal, half_width: hw, height: h, kind: DoorKind::Pane });
    }
}

/// Generate the dedicated Floor Is Lava gauntlet map for `mode` (`Legacy` or `Reborn`).
pub fn generate(seed: u64, mode: GameMode) -> City {
    let mut b = Builder::new(seed, mode);

    // 1. Street floor (y = 0) & enclosing urban canyon perimeter rim walls (~650×650 m).
    b.solids.push(Solid::from_min_max(
        Vec3::new(-LAVA_HALF - 10.0, -6.0, -LAVA_HALF - 10.0),
        Vec3::new(LAVA_HALF + 10.0, 0.0, LAVA_HALF + 10.0),
        if mode == GameMode::Reborn { Surface::White } else { Surface::Asphalt },
        Role::Ground,
    ));
    let rim_s = if mode == GameMode::Reborn { Surface::FacadeGlass } else { Surface::FacadeConcrete };
    for (min, max) in [
        (Vec3::new(-LAVA_HALF - 12.0, 0.0, -LAVA_HALF - 12.0), Vec3::new(LAVA_HALF + 12.0, 48.0, -LAVA_HALF)),
        (Vec3::new(-LAVA_HALF - 12.0, 0.0, LAVA_HALF), Vec3::new(LAVA_HALF + 12.0, 48.0, LAVA_HALF + 12.0)),
        (Vec3::new(-LAVA_HALF - 12.0, 0.0, -LAVA_HALF), Vec3::new(-LAVA_HALF, 48.0, LAVA_HALF)),
        (Vec3::new(LAVA_HALF, 0.0, -LAVA_HALF), Vec3::new(LAVA_HALF + 12.0, 48.0, LAVA_HALF)),
    ] {
        b.solids.push(Solid::from_min_max(min, max, rim_s, Role::Building).tinted(0.55));
    }

    // Protect street spawn plaza around (0, 118).
    b.protect(Vec2::new(-16.0, 108.0), Vec2::new(16.0, 134.0), 4.0);

    // 2. Central 285 m Apex Summit Tower at (0, 0).
    let apex_idx = b.add_tower(Vec2::ZERO, Vec2::splat(APEX_HALF), APEX_ROOF, 0, true);
    b.protect(Vec2::splat(-APEX_HALF), Vec2::splat(APEX_HALF), 6.5);
    // Clean architectural summit beacon plinth rim (flat walkable pad right at (0, 285, 0)!).
    let crown_s = if mode == GameMode::Reborn { Surface::RunnerCyan } else { Surface::RunnerOrange };
    b.solids.push(Solid::cylinder(Vec3::new(0.0, APEX_ROOF + 0.02, 0.0), 5.0, 0.04, crown_s, Role::Decor));
    b.solids.push(Solid::cylinder(Vec3::new(0.0, APEX_ROOF + 0.05, 0.0), 3.6, 0.04, Surface::White, Role::Decor));
    for (dx, dz) in [(-6.5, -6.5), (6.5, -6.5), (-6.5, 6.5), (6.5, 6.5)] {
        b.solids.push(Solid::block(Vec3::new(dx, APEX_ROOF + 2.6, dz), Vec3::new(0.35, 2.6, 0.35), Surface::Metal, Role::Decor).tinted(0.35));
    }

    // 3. Guaranteed continuous street-to-summit spiral towers (11 outer stages → Apex Tower wrap).
    // Each entry: `(center, half, roof, entry_side)` where entry_side is 0=+Z, 1=-Z, 2=+X, 3=-X.
    // Every tower strictly avoids overlapping any prior tower or bridge, spiraling CCW inward.
    struct Stage {
        c: Vec2,
        h: Vec2,
        roof: f32,
        /// `(truss_base_offset_from_center, normal)`
        entry: (Vec2, Vec3),
        /// Exit point on this tower's roof edge toward next tower.
        exit: Vec2,
    }
    let stages = [
        // T0: directly north of spawn (0, 118)
        Stage { c: Vec2::new(0.0, 92.0), h: Vec2::new(11.0, 9.0), roof: 18.0, entry: (Vec2::new(0.0, 9.0), Vec3::Z), exit: Vec2::new(11.0, 92.0) },
        // T1: east
        Stage { c: Vec2::new(38.0, 92.0), h: Vec2::new(9.0, 9.0), roof: 36.0, entry: (Vec2::new(-9.0, 0.0), Vec3::NEG_X), exit: Vec2::new(47.0, 92.0) },
        // T2: northeast
        Stage { c: Vec2::new(68.0, 48.0), h: Vec2::new(9.0, 9.0), roof: 56.0, entry: (Vec2::new(0.0, 9.0), Vec3::Z), exit: Vec2::new(68.0, 39.0) },
        // T3: east-central
        Stage { c: Vec2::new(68.0, -4.0), h: Vec2::new(9.0, 9.0), roof: 78.0, entry: (Vec2::new(0.0, 9.0), Vec3::Z), exit: Vec2::new(68.0, -13.0) },
        // T4: north-east
        Stage { c: Vec2::new(42.0, -56.0), h: Vec2::new(9.0, 9.0), roof: 100.0, entry: (Vec2::new(9.0, 0.0), Vec3::X), exit: Vec2::new(33.0, -56.0) },
        // T5: north-west
        Stage { c: Vec2::new(-18.0, -64.0), h: Vec2::new(9.0, 9.0), roof: 122.0, entry: (Vec2::new(9.0, 0.0), Vec3::X), exit: Vec2::new(-27.0, -64.0) },
        // T6: west
        Stage { c: Vec2::new(-64.0, -18.0), h: Vec2::new(9.0, 9.0), roof: 146.0, entry: (Vec2::new(0.0, -9.0), Vec3::NEG_Z), exit: Vec2::new(-64.0, -9.0) },
        // T7: south-west
        Stage { c: Vec2::new(-56.0, 36.0), h: Vec2::new(9.0, 9.0), roof: 170.0, entry: (Vec2::new(0.0, -9.0), Vec3::NEG_Z), exit: Vec2::new(-47.0, 36.0) },
        // T8: inner south
        Stage { c: Vec2::new(-4.0, 56.0), h: Vec2::new(9.0, 8.0), roof: 194.0, entry: (Vec2::new(-9.0, 0.0), Vec3::NEG_X), exit: Vec2::new(5.0, 56.0) },
        // T9: inner east
        Stage { c: Vec2::new(44.0, 36.0), h: Vec2::new(8.0, 8.0), roof: 218.0, entry: (Vec2::new(0.0, 8.0), Vec3::Z), exit: Vec2::new(44.0, 28.0) },
    ];

    let mut path = vec![Waypoint::new(LAVA_SPAWN, Leg::Run)];
    let mut gates = vec![LAVA_SPAWN + Vec3::Y * 1.2];
    let mut stage_ids = Vec::with_capacity(stages.len());
    let mut prev_y = 0.0f32;
    let mut prev_exit = Vec3::new(LAVA_SPAWN.x, 0.0, LAVA_SPAWN.z);

    for (k, st) in stages.iter().enumerate() {
        let tid = b.add_tower(st.c, st.h, st.roof, k + 1, k >= 1);
        b.protect(st.c - st.h, st.c + st.h, 5.0);
        stage_ids.push(tid);

        let entry_xz = st.c + st.entry.0;
        let truss_base = Vec3::new(entry_xz.x, prev_y, entry_xz.y);
        let approach = truss_base + st.entry.1 * 1.1;

        if k > 0 {
            b.add_cardinal_bridge(prev_exit, approach, &mut path, 5.0);
        }
        b.add_truss_climb(truss_base, st.entry.1, st.roof, &mut path);
        // Run across the flat rooftop to the exit side.
        let center_wp = Vec3::new(st.c.x, st.roof, st.c.y);
        path.push(Waypoint::new(center_wp, Leg::Run));
        gates.push(center_wp + Vec3::Y * 1.2);
        let exit_wp = Vec3::new(st.exit.x, st.roof, st.exit.y);
        path.push(Waypoint::new(exit_wp, Leg::Run));

        if k > 0 {
            b.links.push(Link { kind: LinkKind::Climb, from: stage_ids[k - 1], to: tid, path: vec![] });
        }
        prev_y = st.roof;
        prev_exit = exit_wp;
    }

    // 4. Final stepped skyscraper wrap-around ascent up the central 285 m Apex Summit Tower
    //    (218 -> 240 -> 262 -> 285 m). Solid stepped terraces guarantee flush top-outs!
    let t_a_min = Vec2::new(APEX_HALF, -10.0);
    let t_a_max = Vec2::new(APEX_HALF + 8.0, 10.0);
    let t_b_min = Vec2::new(8.0, -30.0);
    let t_b_max = Vec2::new(APEX_HALF + 8.0, -10.0);
    let t_c_min = Vec2::new(-APEX_HALF - 8.0, -30.0);
    let t_c_max = Vec2::new(-6.0, -APEX_HALF);

    let ta_surf = if mode == GameMode::Reborn { Surface::FacadeGlass } else { Surface::FacadeConcrete };
    let tb_surf = if mode == GameMode::Reborn { Surface::White } else { Surface::FacadePanel };
    let tc_surf = if mode == GameMode::Reborn { Surface::FacadeGlass } else { Surface::FacadeBrick };
    let trim_s = if mode == GameMode::Reborn { Surface::RunnerCyan } else { Surface::RunnerOrange };

    for (min, max, top, surf) in [
        (t_a_min, t_a_max, 218.0f32, ta_surf),
        (t_b_min, t_b_max, 240.0, tb_surf),
        (t_c_min, t_c_max, 262.0, tc_surf),
    ] {
        b.solids.push(Solid::from_min_max(Vec3::new(min.x, 0.0, min.y), Vec3::new(max.x, top, max.y), surf, Role::Building).tinted(0.90));
        b.solids.push(Solid::from_min_max(Vec3::new(min.x - 0.15, top - 0.75, min.y - 0.15), Vec3::new(max.x + 0.15, top - 0.35, max.y + 0.15), trim_s, Role::Decor));
        b.protect(min, max, 5.0);
    }

    // Bridge from T9 (44, 218, 28) straight onto Terrace A roof center (26, 218, 0).
    let ta_entry = Vec3::new(APEX_HALF + 8.0, prev_y, 0.0);
    b.add_cardinal_bridge(prev_exit, ta_entry, &mut path, 5.0);
    path.push(Waypoint::new(Vec3::new(26.0, 218.0, 0.0), Leg::Run));

    // Truss A (218 -> 240 m) flush on Terrace B South face (z = -10.0, normal = +Z).
    b.add_truss_climb(Vec3::new(26.0, 218.0, -10.0), Vec3::Z, 240.0, &mut path);
    // Run across Terrace B roof to West edge (8.0, 240.0, -26.0)
    path.push(Waypoint::new(Vec3::new(26.0, 240.0, -26.0), Leg::Run));
    path.push(Waypoint::new(Vec3::new(8.0, 240.0, -26.0), Leg::Run));

    // Bridge at y = 240 from Terrace B (8, -26) straight West to Terrace C East face (-6, -26).
    b.add_deck(Vec3::new(8.0, 240.0, -26.0), Vec3::new(-4.0, 240.0, -26.0), 5.0);
    // Truss B (240 -> 262 m) flush on Terrace C East face (x = -6.0, normal = +X).
    b.add_truss_climb(Vec3::new(-6.0, 240.0, -26.0), Vec3::X, 262.0, &mut path);
    // Run across Terrace C roof to North face of Apex Tower (-14.0, 262.0, -23.1).
    path.push(Waypoint::new(Vec3::new(-14.0, 262.0, -26.0), Leg::Run));

    // Truss C (262 -> 285 m) flush on Apex Tower North face (z = -22.0, normal = -Z).
    b.add_truss_climb(Vec3::new(-14.0, 262.0, -APEX_HALF), Vec3::NEG_Z, APEX_ROOF, &mut path);

    // Final sprint straight to the Summit Dot at (0, 285, 0)!
    let summit_floor = Vec3::new(0.0, APEX_ROOF, 0.0);
    path.push(Waypoint::new(summit_floor, Leg::Run));
    gates.push(LAVA_SUMMIT);
    b.links.push(Link { kind: LinkKind::Climb, from: *stage_ids.last().unwrap_or(&apex_idx), to: apex_idx, path: vec![] });

    // 5. Dense surrounding urban bowl towers (3 concentric rings) for skyline drama & alternate climbs!
    let ring_specs: [(f32, f32, f32, f32, usize); 3] = [
        (132.0, 156.0, 18.0, 52.0, 14),
        (182.0, 218.0, 48.0, 118.0, 14),
        (242.0, 285.0, 96.0, 212.0, 12),
    ];
    for (ring_i, (r_min, r_max, h_min, h_max, count)) in ring_specs.into_iter().enumerate() {
        for k in 0..count {
            let angle = (k as f32 / count as f32) * std::f32::consts::TAU + b.r.range(-0.12, 0.12);
            let dist = b.r.range(r_min, r_max);
            let center = Vec2::new(angle.cos() * dist, angle.sin() * dist);
            let half = Vec2::new(b.r.range(10.0, 18.0), b.r.range(10.0, 18.0));
            let min = center - half;
            let max = center + half;
            if min.x.abs() > LAVA_HALF - 18.0 || max.x.abs() > LAVA_HALF - 18.0 || min.y.abs() > LAVA_HALF - 18.0 || max.y.abs() > LAVA_HALF - 18.0 {
                continue;
            }
            if b.overlaps_keep_out(min, max) {
                continue;
            }
            let roof = b.r.range(h_min, h_max);
            let show_billboard = b.r.chance(0.55);
            let tid = b.add_tower(center, half, roof, ring_i * 3 + k + 2, show_billboard);
            b.protect(min, max, 5.0);
            // Alternate climbable truss/pipe facing the central Apex Tower.
            let to_center = -center.normalize_or(Vec2::Y);
            let (t_base, t_norm) = if to_center.x.abs() >= to_center.y.abs() {
                let s = to_center.x.signum();
                (Vec3::new(center.x + s * half.x, 0.0, center.y), Vec3::new(s, 0.0, 0.0))
            } else {
                let s = to_center.y.signum();
                (Vec3::new(center.x, 0.0, center.y + s * half.y), Vec3::new(0.0, 0.0, s))
            };
            b.trusses.push(Truss {
                base: t_base,
                height: roof + 0.15,
                normal: t_norm,
                half_width: if b.pipe() { 0.28 } else { 0.48 },
                pipe: b.pipe(),
            });
            // Mode-specific alternate rooftop features (strictly on surrounding towers, clear of primary route!).
            if mode == GameMode::Legacy && b.r.chance(0.45) {
                let rad = b.r.range(1.8, 2.5);
                b.add_updraft_fan(Vec3::new(center.x, roof, center.y), rad);
            } else if mode == GameMode::Reborn && b.r.chance(0.35) && k < 6 {
                b.add_glass_pane(Vec3::new(center.x, roof, center.y), t_norm);
            }
            let _ = tid;
        }
    }

    // Populate spawns for all 6 District variants so `city.spawn(d)` never panics.
    let spawns = District::ALL
        .iter()
        .enumerate()
        .map(|(i, &district)| Spawn {
            pos: LAVA_SPAWN + Vec3::new((i as f32 - 2.5) * 2.2, 0.0, (i % 2) as f32 * 2.0),
            yaw: 0.0,
            district,
        })
        .collect();

    let course = Course {
        name: "Lava Gauntlet Summit",
        blurb: "Outrun the rising molten magma from street level to the 285m Apex Tower!",
        level: Level::Master,
        kit: Kit::None,
        district: District::Spire,
        gates,
        start_yaw: 0.0,
        path,
    };

    let fans_clone = b.fans.clone();
    let features = Features::new(Vec::new(), Vec::new(), Vec::new())
        .with_doors(b.doors)
        .with_trusses(b.trusses)
        .with_fans(b.fans);

    City {
        seed,
        mode,
        is_lava_map: true,
        lava_summit: Some(LAVA_SUMMIT),
        fans: fans_clone,
        trams: Vec::new(),
        trees: Vec::new(),
        stashes: Vec::new(),
        solids: b.solids,
        features,
        buildings: b.buildings,
        links: b.links,
        courses: vec![course],
        races: Vec::new(),
        missions: Vec::new(),
        stages: Vec::new(),
        spawns,
        interiors: Vec::new(),
    }
}
