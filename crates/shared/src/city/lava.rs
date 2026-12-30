//! Dedicated procedural **Floor Is Lava** vertical-ascent parkour gauntlet (~650×650 m).
//!
//! V12 Complete Redesign:
//! - Scraps V11a's ladder-walking spiral! BOTH **Legacy** and **Reborn** are genuine,
//!   high-skill multi-route vertical parkour gauntlets from `y = 0` (`LAVA_SPAWN`) to the
//!   **285 m Apex Summit Tower** (`lava_summit = (0.0, 286.5, 0.0)`).
//! - **ZERO world bounce pads**, **ZERO landing mats**, and **at most ONE short 10 m
//!   connector truss/pipe (`3.5%` of total ascent — far below the `< 15%` cap!)**.
//! - **100% of Swing Bars** in Reborn Floor Is Lava are bolted solidly to real steel
//!   cantilever brackets rooted on solid rooftops (zero floating poles!).
//! - Legacy emphasizes breakable lobby glass, angled billboard wallrun alleys, crane booms,
//!   high-speed zipline, industrial updraft turbines, and flanking WCB chimneys.
//! - Reborn emphasizes sunlit breakable Glass Atria, Vera billboard wallrun canyons,
//!   anchored overhead Swing Bars, Mag-Rope zipline, turquoise pools, chevron boost walls,
//!   and wind-tunnel updraft turbines.

use super::{Building, City, Course, District, Fan, Kit, Level, Link, LinkKind, Spawn};
use crate::GameMode;
use crate::bot::{Leg, Waypoint};
use crate::rng::Rng;
use crate::world::{Door, DoorKind, Features, Role, Solid, Surface, SwingBar, Truss, WaterPool, Zipline};
use glam::{Quat, Vec2, Vec3};

/// Exact summit beacon dot position hovering cleanly above the Apex Summit Tower roof.
pub const LAVA_SUMMIT: Vec3 = Vec3::new(0.0, 286.5, 0.0);
/// Street-level start position facing north toward the rising gauntlet.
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
    bars: Vec<SwingBar>,
    zips: Vec<Zipline>,
    doors: Vec<Door>,
    fans: Vec<Fan>,
    pools: Vec<WaterPool>,
    links: Vec<Link>,
    /// Protected XZ footprints `(min, max)` so decorative bowl towers never clip the gauntlet.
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
            bars: Vec::new(),
            zips: Vec::new(),
            doors: Vec::new(),
            fans: Vec::new(),
            pools: Vec::new(),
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
        let cap_surf = if self.mode == GameMode::Reborn { Surface::White } else { Surface::RoofDark };
        self.solids.push(
            Solid::from_min_max(
                Vec3::new(min.x - 0.15, roof - 0.35, min.y - 0.15),
                Vec3::new(max.x + 0.15, roof, max.y + 0.15),
                cap_surf,
                Role::Decor,
            ),
        );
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

    fn add_billboard(&mut self, center: Vec2, half: Vec2, roof: f32, side_hint: usize) {
        let side = side_hint % 4;
        let plate = ((self.seed as usize + side_hint * 3) % 8) as f32 / 8.0 + 0.0625;
        let bh = self.r.range(4.2, 7.0).min((roof - 8.0).max(4.5));
        let top = (roof - 2.4).max(bh + 4.0);
        let mid_y = top - bh * 0.5;
        let (bw, out, pos, rot) = match side {
            0 => ((half.x * 1.45).clamp(6.0, 14.0), 0.28, Vec3::new(center.x, mid_y, center.y + half.y + 0.16), Quat::IDENTITY),
            1 => ((half.x * 1.45).clamp(6.0, 14.0), 0.28, Vec3::new(center.x, mid_y, center.y - half.y - 0.16), Quat::from_rotation_y(std::f32::consts::PI)),
            2 => ((half.y * 1.45).clamp(6.0, 14.0), 0.28, Vec3::new(center.x + half.x + 0.16, mid_y, center.y), Quat::from_rotation_y(std::f32::consts::FRAC_PI_2)),
            _ => ((half.y * 1.45).clamp(6.0, 14.0), 0.28, Vec3::new(center.x - half.x - 0.16, mid_y, center.y), Quat::from_rotation_y(-std::f32::consts::FRAC_PI_2)),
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
        self.solids.push(Solid::from_min_max(Vec3::new(min_x - 0.08, y - 0.25, min_z - 0.08), Vec3::new(max_x + 0.08, y - 0.08, max_z + 0.08), rail_s, Role::Decor));
        self.protect(Vec2::new(min_x, min_z), Vec2::new(max_x, max_z), 2.5);
    }

    fn add_steel_strut(&mut self, a: Vec3, b: Vec3, radius: f32, tint: f32) {
        let d = b - a;
        let len = d.length();
        if len < 0.02 {
            return;
        }
        let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
        self.solids.push(Solid::cylinder((a + b) * 0.5, radius, len * 0.5, Surface::Metal, Role::Decor).rotated(rot).tinted(tint));
    }

    /// Physically anchored cantilevered steel Swing Bar (ZERO floating poles!).
    fn add_cantilever_swing_bar(
        &mut self,
        pos: Vec3,
        axis: Vec3,
        half_len: f32,
        anchor_dir: Vec3,
        edge_dist: f32,
        roof_y: f32,
    ) {
        let axis = Vec3::new(axis.x, 0.0, axis.z).normalize_or(Vec3::X);
        let anchor_dir = Vec3::new(anchor_dir.x, 0.0, anchor_dir.z).normalize_or(Vec3::Z);
        let leg_off = half_len + 0.18;
        let bar_ends = [pos - axis * leg_off, pos + axis * leg_off];
        let mounts = [
            Vec3::new(bar_ends[0].x, roof_y, bar_ends[0].z) + anchor_dir * edge_dist,
            Vec3::new(bar_ends[1].x, roof_y, bar_ends[1].z) + anchor_dir * edge_dist,
        ];
        self.bars.push(SwingBar { pos, axis, half_len, mounts });
        let rot = Quat::from_rotation_arc(Vec3::Y, axis);
        self.solids.push(Solid::cylinder(pos, 0.068, half_len, Surface::RunnerRed, Role::Decor).rotated(rot));
        for (end, base) in bar_ends.into_iter().zip(mounts) {
            let post_top = Vec3::new(base.x, end.y + 0.35, base.z);
            self.solids.push(Solid::block(base + Vec3::Y * 0.05, Vec3::new(0.24, 0.06, 0.24), Surface::Metal, Role::Decor).tinted(0.18));
            self.add_steel_strut(base - Vec3::Y * 0.40, post_top, 0.075, 0.22);
            let boom_tip = end + Vec3::Y * 0.35;
            self.add_steel_strut(post_top, boom_tip, 0.062, 0.22);
            let brace_base = Vec3::new(base.x, (roof_y + 0.45).min(end.y - 0.15), base.z);
            self.add_steel_strut(brace_base, post_top.lerp(boom_tip, 0.68), 0.045, 0.20);
            self.add_steel_strut(boom_tip, end, 0.048, 0.24);
            self.solids.push(Solid::block(end, Vec3::splat(0.12), Surface::Metal, Role::Decor).tinted(0.18));
        }
        let top_a = Vec3::new(mounts[0].x, pos.y + 0.35, mounts[0].z);
        let top_b = Vec3::new(mounts[1].x, pos.y + 0.35, mounts[1].z);
        self.add_steel_strut(top_a, top_b, 0.048, 0.20);
    }

    /// Solid vertical wallrun panel with angled billboard graphics across a canyon gap.
    fn add_wallrun_panel(&mut self, from: Vec3, to: Vec3, side: f32, y_bot: f32, y_top: f32) {
        let dir = Vec3::new(to.x - from.x, 0.0, to.z - from.z).normalize_or(Vec3::NEG_Z);
        let right = Vec3::new(-dir.z, 0.0, dir.x);
        let len = Vec2::new(to.x - from.x, to.z - from.z).length();
        let mid_xz = (from + to) * 0.5;
        let off = right * (side * 1.45);
        let h = (y_top - y_bot).max(4.0);
        let mid = Vec3::new(mid_xz.x + off.x, (y_bot + y_top) * 0.5, mid_xz.z + off.z);
        let rot = Quat::from_rotation_arc(Vec3::NEG_Z, dir);
        let surf = if self.mode == GameMode::Reborn { Surface::FacadeGlass } else { Surface::FacadeConcrete };
        let accent = if self.mode == GameMode::Reborn { Surface::RunnerCyan } else { Surface::RunnerOrange };
        self.solids.push(Solid::block(mid, Vec3::new(0.45, h * 0.5, len * 0.5 + 1.0), surf, Role::Route).rotated(rot));
        self.solids.push(Solid::block(mid - right * (side * 0.48), Vec3::new(0.05, 0.28, len * 0.48), accent, Role::Decor).rotated(rot));
        // Billboard art plate facing the runner on the run-wall!
        let plate = ((self.seed as usize + (mid.y as usize)) % 8) as f32 / 8.0 + 0.0625;
        self.solids.push(
            Solid::block(mid - right * (side * 0.50), Vec3::new(0.04, h * 0.34, len * 0.44), Surface::Plate, Role::Decor)
                .rotated(rot)
                .tinted(plate),
        );
    }

    /// Mechanical updraft turbine fan (clean cylinder rim, dark grate, cyan/yellow accent ring).
    fn add_updraft_fan(&mut self, at: Vec3, radius: f32) {
        let rim = radius + 0.28;
        let accent = if self.mode == GameMode::Reborn { Surface::RunnerCyan } else { Surface::RunnerYellow };
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.16, rim, 0.18, Surface::Metal, Role::Route).tinted(0.24));
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.28, radius * 0.96, 0.06, Surface::RoofDark, Role::Decor));
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.34, radius * 0.98, 0.02, Surface::Grate, Role::Decor));
        self.solids.push(Solid::cylinder(at + Vec3::Y * 0.30, rim + 0.04, 0.05, accent, Role::Decor));
        self.fans.push(Fan { pos: at + Vec3::Y * 0.35, radius, updraft: true });
    }

    /// High-speed cable zipline between two rooftop anchor pylons.
    fn add_zipline(&mut self, a: Vec3, b: Vec3) {
        self.zips.push(Zipline { a, b });
        let d = b - a;
        let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
        let line_s = if self.mode == GameMode::Reborn { Surface::NeonCyan } else { Surface::RunnerYellow };
        self.solids.push(Solid::cylinder((a + b) * 0.5, 0.04, d.length() * 0.5, line_s, Role::Decor).rotated(rot));
        for p in [a, b] {
            self.solids.push(Solid::cylinder(p - Vec3::Y * 1.4, 0.10, 1.4, Surface::Metal, Role::Decor).tinted(0.25));
            self.solids.push(Solid::block(p + Vec3::Y * 0.12, Vec3::splat(0.20), line_s, Role::Decor));
        }
    }

    /// Breakable glass door vestibule (Reborn Glass Atrium / Legacy lobby entrance).
    fn add_glass_pane(&mut self, base: Vec3, normal: Vec3) {
        let right = Vec3::new(normal.z, 0.0, -normal.x);
        let (hw, h) = (1.6, 2.9);
        let rot = Quat::from_rotation_y(f32::atan2(normal.x, normal.z));
        for s in [-1.0f32, 1.0] {
            self.solids.push(Solid::block(base + right * s * (hw + 0.16) + Vec3::Y * (h * 0.5), Vec3::new(0.16, h * 0.5 + 0.10, 0.18), Surface::Metal, Role::Prop).rotated(rot).tinted(0.22));
        }
        self.solids.push(Solid::block(base + Vec3::Y * (h + 0.12), Vec3::new(hw + 0.32, 0.12, 0.20), Surface::Metal, Role::Prop).rotated(rot).tinted(0.22));
        self.doors.push(Door { pos: base, normal, half_width: hw, height: h, kind: DoorKind::Pane });
    }

    fn add_rooftop_pool(&mut self, center: Vec2, half: Vec2, y: f32) {
        let min = Vec3::new(center.x - half.x, y - 0.18, center.y - half.y);
        let max = Vec3::new(center.x + half.x, y + 0.04, center.y + half.y);
        self.solids.push(Solid::from_min_max(min, max, Surface::Water, Role::Decor));
        self.pools.push(WaterPool { center: Vec3::new(center.x, y + 0.02, center.y), half, depth: 0.6 });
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

    fn add_crane_accent(&mut self, base: Vec3, dir: Vec3, len: f32) {
        let dir = Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_arc(Vec3::Z, dir);
        self.solids.push(Solid::block(base + Vec3::Y * 4.5, Vec3::new(0.45, 4.5, 0.45), Surface::RunnerYellow, Role::Decor).tinted(0.85));
        self.solids.push(Solid::block(base + dir * (len * 0.4) + Vec3::Y * 9.0, Vec3::new(0.55, 0.55, len * 0.6), Surface::RunnerYellow, Role::Decor).rotated(rot).tinted(0.85));
    }

    /// Low rooftop vault rail (`h = 0.95 m`, `Role::Prop`) for Speed-Vault / Monkey-Hop / Afterboost flow.
    fn add_vault_rail(&mut self, pos: Vec3, axis: Vec3, half_len: f32) {
        let axis = Vec3::new(axis.x, 0.0, axis.z).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_arc(Vec3::X, axis);
        let bar_s = if self.mode == GameMode::Reborn { Surface::RunnerRed } else { Surface::RunnerOrange };
        self.solids.push(Solid::block(pos + Vec3::Y * 0.48, Vec3::new(half_len, 0.48, 0.22), bar_s, Role::Prop).rotated(rot));
        self.solids.push(Solid::block(pos + Vec3::Y * 0.96, Vec3::new(half_len + 0.04, 0.05, 0.26), Surface::Metal, Role::Decor).rotated(rot).tinted(0.24));
    }

    /// Flanking Legacy twin-wall WCB / Double-WCB climbing chimney beside a surrounding tower.
    fn add_wcb_chimney(&mut self, center: Vec2, base_y: f32, height: f32) {
        for sx in [-1.45f32, 1.45] {
            self.solids.push(Solid::from_min_max(
                Vec3::new(center.x + sx - 0.35, base_y, center.y - 3.5),
                Vec3::new(center.x + sx + 0.35, base_y + height, center.y + 3.5),
                Surface::FacadeConcrete,
                Role::Building,
            ).tinted(0.82));
            let stripe_x = center.x + sx - sx.signum() * 0.37;
            self.solids.push(Solid::block(
                Vec3::new(stripe_x, base_y + height * 0.5, center.y),
                Vec3::new(0.03, height * 0.46, 0.45),
                Surface::RunnerOrange,
                Role::Decor,
            ));
        }
    }

    /// Reborn angled glowing chevron boost wall accent along a wallrun rooftop edge.
    fn add_chevron_wall(&mut self, pos: Vec3, normal: Vec3, half_len: f32, half_h: f32) {
        let normal = Vec3::new(normal.x, 0.0, normal.z).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_arc(Vec3::Z, normal);
        self.solids.push(Solid::block(pos, Vec3::new(half_len, half_h, 0.16), Surface::White, Role::Decor).rotated(rot));
        for k in -2..=2 {
            self.solids.push(
                Solid::block(pos + normal * 0.18 + rot * Vec3::new(k as f32 * 1.1, 0.0, 0.0), Vec3::new(0.18, half_h * 0.72, 0.03), Surface::NeonCyan, Role::Decor)
                    .rotated(rot * Quat::from_rotation_z(0.55)),
            );
        }
    }
}

/// Generate the redesigned high-skill parkour **Floor Is Lava** gauntlet for `mode`.
pub fn generate(seed: u64, mode: GameMode) -> City {
    let mut b = Builder::new(seed, mode);
    let reborn = mode == GameMode::Reborn;

    // 1. Street floor (y = 0) & enclosing urban bowl perimeter walls.
    b.solids.push(Solid::from_min_max(
        Vec3::new(-LAVA_HALF - 10.0, -6.0, -LAVA_HALF - 10.0),
        Vec3::new(LAVA_HALF + 10.0, 0.0, LAVA_HALF + 10.0),
        if reborn { Surface::White } else { Surface::Asphalt },
        Role::Ground,
    ));
    let rim_s = if reborn { Surface::FacadeGlass } else { Surface::FacadeConcrete };
    for (min, max) in [
        (Vec3::new(-LAVA_HALF - 12.0, 0.0, -LAVA_HALF - 12.0), Vec3::new(LAVA_HALF + 12.0, 48.0, -LAVA_HALF)),
        (Vec3::new(-LAVA_HALF - 12.0, 0.0, LAVA_HALF), Vec3::new(LAVA_HALF + 12.0, 48.0, LAVA_HALF + 12.0)),
        (Vec3::new(-LAVA_HALF - 12.0, 0.0, -LAVA_HALF), Vec3::new(-LAVA_HALF, 48.0, LAVA_HALF)),
        (Vec3::new(LAVA_HALF, 0.0, -LAVA_HALF), Vec3::new(LAVA_HALF + 12.0, 48.0, LAVA_HALF)),
    ] {
        b.solids.push(Solid::from_min_max(min, max, rim_s, Role::Building).tinted(0.55));
    }
    b.protect(Vec2::new(-18.0, 86.0), Vec2::new(18.0, 134.0), 4.0);

    // 2. Central 285 m Apex Summit Tower at (0, 0).
    let apex_idx = b.add_tower(Vec2::ZERO, Vec2::splat(APEX_HALF), APEX_ROOF, 0, true);
    b.protect(Vec2::splat(-APEX_HALF), Vec2::splat(APEX_HALF), 9.0);
    let crown_s = if reborn { Surface::RunnerCyan } else { Surface::RunnerOrange };
    b.solids.push(Solid::cylinder(Vec3::new(0.0, APEX_ROOF + 0.02, 0.0), 5.0, 0.04, crown_s, Role::Decor));
    b.solids.push(Solid::cylinder(Vec3::new(0.0, APEX_ROOF + 0.05, 0.0), 3.6, 0.04, Surface::White, Role::Decor));
    for (dx, dz) in [(-6.5, -6.5), (6.5, -6.5), (-6.5, 6.5), (6.5, 6.5)] {
        b.solids.push(Solid::block(Vec3::new(dx, APEX_ROOF + 2.6, dz), Vec3::new(0.35, 2.6, 0.35), Surface::Metal, Role::Decor).tinted(0.35));
    }

    // 3. Street breakable glass entrance frame (Legacy lobby / Reborn Glass Atrium).
    b.add_glass_pane(Vec3::new(0.0, 0.0, 108.0), Vec3::Z);

    // 4. Primary multi-stage parkour spiral (0 -> 285 m, ONE 10 m truss/pipe = 3.5%!).
    let t0 = b.add_tower(Vec2::new(0.0, 76.5), Vec2::new(12.0, 12.0), 30.0, 1, true);
    let t1 = b.add_tower(Vec2::new(38.0, 76.5), Vec2::new(12.0, 12.0), 62.0, 2, true);
    let t2 = b.add_tower(Vec2::new(38.0, 38.5), Vec2::new(12.0, 12.0), 62.0, 3, true);
    let t3 = b.add_tower(Vec2::new(38.0, 0.0), Vec2::new(12.0, 12.0), 94.0, 4, true);
    let t4 = b.add_tower(Vec2::new(38.0, -38.0), Vec2::new(12.0, 12.0), 94.0, 5, true);
    let t5 = b.add_tower(Vec2::new(0.0, -38.0), Vec2::new(12.0, 12.0), 126.0, 6, true);
    let t6 = b.add_tower(Vec2::new(-48.0, -38.0), Vec2::new(12.0, 12.0), 114.0, 7, true);
    let t7 = b.add_tower(Vec2::new(-48.0, 0.0), Vec2::new(12.0, 12.0), 148.0, 8, true);
    let t8 = b.add_tower(Vec2::new(-48.0, 38.0), Vec2::new(12.0, 12.0), 148.0, 9, true);
    let t9 = b.add_tower(Vec2::new(-10.0, 41.0), Vec2::new(12.0, 9.0), 182.0, 10, true);
    for (c, h) in [
        (Vec2::new(0.0, 76.5), Vec2::new(12.0, 12.0)),
        (Vec2::new(38.0, 76.5), Vec2::new(12.0, 12.0)),
        (Vec2::new(38.0, 38.5), Vec2::new(12.0, 12.0)),
        (Vec2::new(38.0, 0.0), Vec2::new(12.0, 12.0)),
        (Vec2::new(38.0, -38.0), Vec2::new(12.0, 12.0)),
        (Vec2::new(0.0, -38.0), Vec2::new(12.0, 12.0)),
        (Vec2::new(-48.0, -38.0), Vec2::new(12.0, 12.0)),
        (Vec2::new(-48.0, 0.0), Vec2::new(12.0, 12.0)),
        (Vec2::new(-48.0, 38.0), Vec2::new(12.0, 12.0)),
        (Vec2::new(-10.0, 41.0), Vec2::new(12.0, 9.0)),
    ] {
        b.protect(c - h, c + h, 5.5);
    }

    // Mode-distinct architectural accents along the gauntlet.
    if reborn {
        b.add_rooftop_pool(Vec2::new(-6.0, 81.0), Vec2::new(3.2, 3.8), 30.0);
        b.add_rooftop_pool(Vec2::new(43.5, -42.5), Vec2::new(3.2, 3.2), 94.0);
        b.add_glass_pane(Vec3::new(38.0, 94.0, -38.0), Vec3::Z);
        // Sunlit Glass Atrium lobby framing pillars flanking street breakable glass.
        for sx in [-2.6f32, 2.6] {
            b.solids.push(Solid::block(Vec3::new(sx, 2.0, 108.0), Vec3::new(0.32, 2.0, 0.36), Surface::White, Role::Prop));
        }
        b.solids.push(Solid::block(Vec3::new(0.0, 4.05, 108.0), Vec3::new(3.1, 0.25, 0.85), Surface::White, Role::Decor));
        b.add_chevron_wall(Vec3::new(46.0, 96.2, -38.0), Vec3::NEG_X, 3.6, 1.8);
    } else {
        b.add_crane_accent(Vec3::new(46.0, 62.0, 46.0), Vec3::NEG_Z, 18.0);
        b.add_crane_accent(Vec3::new(-56.0, 148.0, 8.0), Vec3::Z, 18.0);
        // Flanking WCB / Double-WCB twin-wall climbing chimneys for high-skill express players!
        b.add_wcb_chimney(Vec2::new(56.0, 76.5), 0.0, 62.0);
        b.add_wcb_chimney(Vec2::new(-66.0, 0.0), 0.0, 148.0);
    }
    // Rooftop Vault Rails along flat stretches (bots vault cleanly via `p.vault_soon`).
    b.add_vault_rail(Vec3::new(0.0, 30.0, 78.8), Vec3::X, 2.8);
    b.add_vault_rail(Vec3::new(38.0, 62.0, 41.2), Vec3::X, 2.8);
    b.add_vault_rail(Vec3::new(38.0, 94.0, -34.2), Vec3::X, 2.8);
    b.add_vault_rail(Vec3::new(-48.0, 148.0, -3.5), Vec3::X, 2.8);

    let mut path = vec![Waypoint::new(LAVA_SPAWN, Leg::Run)];
    let mut gates = vec![LAVA_SPAWN + Vec3::Y * 1.2];

    // Stage 0: Street -> Breakable Glass -> Turbine #1 -> T0 (y = 30)
    let f1 = Vec3::new(0.0, 0.0, 92.6);
    b.add_updraft_fan(f1, 3.6);
    path.push(Waypoint::new(Vec3::new(0.0, 0.0, 108.0), Leg::Run));
    path.push(Waypoint::new(f1, Leg::Run));
    path.push(Waypoint::new(Vec3::new(0.0, 30.0, 83.0), Leg::Updraft));
    path.push(Waypoint::new(Vec3::new(0.0, 30.0, 76.5), Leg::Run));
    gates.push(Vec3::new(0.0, 31.2, 76.5));

    // Stage 1: T0 east deck -> Turbine #2 -> T1 (y = 62)
    b.add_deck(Vec3::new(12.0, 30.0, 76.5), Vec3::new(22.0, 30.0, 76.5), 7.6);
    let f2 = Vec3::new(21.9, 30.0, 76.5);
    b.add_updraft_fan(f2, 3.6);
    path.push(Waypoint::new(f2, Leg::Run));
    path.push(Waypoint::new(Vec3::new(30.5, 62.0, 76.5), Leg::Updraft));
    path.push(Waypoint::new(Vec3::new(38.0, 62.0, 76.5), Leg::Run));
    gates.push(Vec3::new(38.0, 63.2, 76.5));
    b.links.push(Link { kind: LinkKind::Jump, from: t0, to: t1, path: vec![] });

    // Stage 2: T1 -> T2 (y = 62, 14 m canyon: Billboard Wallrun OR Anchored Swing Bar!)
    path.push(Waypoint::new(Vec3::new(38.0, 62.0, 64.8), Leg::Run));
    if reborn {
        b.add_cantilever_swing_bar(Vec3::new(38.0, 65.0, 59.5), Vec3::X, 3.4, Vec3::Z, 5.8, 62.0);
        path.push(Waypoint::new(Vec3::new(38.0, 62.0, 44.0), Leg::SwingBar));
        b.links.push(Link { kind: LinkKind::Jump, from: t1, to: t2, path: vec![] });
    } else {
        b.add_wallrun_panel(Vec3::new(38.0, 62.0, 64.5), Vec3::new(38.0, 62.0, 50.5), 1.0, 58.0, 69.0);
        path.push(Waypoint::new(Vec3::new(38.0, 62.0, 46.5), Leg::Wallrun(1.0)));
        b.links.push(Link { kind: LinkKind::Wallrun, from: t1, to: t2, path: vec![] });
    }
    path.push(Waypoint::new(Vec3::new(38.0, 62.0, 38.5), Leg::Run));
    gates.push(Vec3::new(38.0, 63.2, 38.5));

    // Stage 3: T2 north deck -> Turbine #3 -> T3 (y = 94)
    b.add_deck(Vec3::new(38.0, 62.0, 26.5), Vec3::new(38.0, 62.0, 16.0), 7.6);
    let f3 = Vec3::new(38.0, 62.0, 16.1);
    b.add_updraft_fan(f3, 3.6);
    path.push(Waypoint::new(f3, Leg::Run));
    path.push(Waypoint::new(Vec3::new(38.0, 94.0, 7.0), Leg::Updraft));
    path.push(Waypoint::new(Vec3::new(38.0, 94.0, 0.0), Leg::Run));
    gates.push(Vec3::new(38.0, 95.2, 0.0));
    b.links.push(Link { kind: LinkKind::Jump, from: t2, to: t3, path: vec![] });

    // Stage 4: T3 -> T4 (y = 94, 14 m canyon: Angled Billboard Wallrun in BOTH modes!)
    path.push(Waypoint::new(Vec3::new(38.0, 94.0, -11.7), Leg::Run));
    let wr_side = if reborn { 1.0 } else { -1.0 };
    b.add_wallrun_panel(Vec3::new(38.0, 94.0, -12.0), Vec3::new(38.0, 94.0, -26.0), wr_side, 90.0, 101.0);
    path.push(Waypoint::new(Vec3::new(38.0, 94.0, -30.5), Leg::Wallrun(wr_side)));
    path.push(Waypoint::new(Vec3::new(38.0, 94.0, -38.0), Leg::Run));
    gates.push(Vec3::new(38.0, 95.2, -38.0));
    b.links.push(Link { kind: LinkKind::Wallrun, from: t3, to: t4, path: vec![] });

    // Stage 5: T4 west deck -> Turbine #4 -> T5 (y = 126)
    b.add_deck(Vec3::new(26.0, 94.0, -38.0), Vec3::new(16.0, 94.0, -38.0), 7.6);
    let f4 = Vec3::new(16.1, 94.0, -38.0);
    b.add_updraft_fan(f4, 3.6);
    path.push(Waypoint::new(f4, Leg::Run));
    path.push(Waypoint::new(Vec3::new(7.0, 126.0, -38.0), Leg::Updraft));
    path.push(Waypoint::new(Vec3::new(0.0, 126.0, -38.0), Leg::Run));
    gates.push(Vec3::new(0.0, 127.2, -38.0));
    b.links.push(Link { kind: LinkKind::Jump, from: t4, to: t5, path: vec![] });

    // Stage 6: T5 -> T6 (24 m high-speed Zipline, 126 -> 114 m!)
    b.add_zipline(Vec3::new(-11.0, 128.9, -38.0), Vec3::new(-38.0, 116.9, -38.0));
    path.push(Waypoint::new(Vec3::new(-10.5, 126.0, -38.0), Leg::Run));
    path.push(Waypoint::new(Vec3::new(-15.0, 126.0, -38.0), Leg::Zip));
    path.push(Waypoint::new(Vec3::new(-42.0, 114.0, -38.0), Leg::Land));
    path.push(Waypoint::new(Vec3::new(-48.0, 114.0, -38.0), Leg::Run));
    gates.push(Vec3::new(-48.0, 115.2, -38.0));
    b.links.push(Link { kind: LinkKind::Zipline, from: t5, to: t6, path: vec![] });

    // Stage 7: T6 south deck -> Turbine #5 -> T7 (y = 148)
    b.add_deck(Vec3::new(-48.0, 114.0, -26.0), Vec3::new(-48.0, 114.0, -16.0), 7.6);
    let f5 = Vec3::new(-48.0, 114.0, -16.1);
    b.add_updraft_fan(f5, 3.6);
    path.push(Waypoint::new(f5, Leg::Run));
    path.push(Waypoint::new(Vec3::new(-48.0, 148.0, -7.0), Leg::Updraft));
    path.push(Waypoint::new(Vec3::new(-48.0, 148.0, 0.0), Leg::Run));
    gates.push(Vec3::new(-48.0, 149.2, 0.0));
    b.links.push(Link { kind: LinkKind::Jump, from: t6, to: t7, path: vec![] });

    // Stage 8: T7 -> T8 (y = 148, 14 m canyon: Wallrun Alley OR Anchored Swing Bar #2!)
    path.push(Waypoint::new(Vec3::new(-48.0, 148.0, 11.7), Leg::Run));
    if reborn {
        b.add_cantilever_swing_bar(Vec3::new(-48.0, 151.0, 17.0), Vec3::X, 3.4, Vec3::NEG_Z, 5.8, 148.0);
        path.push(Waypoint::new(Vec3::new(-48.0, 148.0, 32.0), Leg::SwingBar));
        b.links.push(Link { kind: LinkKind::Jump, from: t7, to: t8, path: vec![] });
    } else {
        b.add_wallrun_panel(Vec3::new(-48.0, 148.0, 12.0), Vec3::new(-48.0, 148.0, 26.0), -1.0, 144.0, 155.0);
        path.push(Waypoint::new(Vec3::new(-48.0, 148.0, 30.5), Leg::Wallrun(-1.0)));
        b.links.push(Link { kind: LinkKind::Wallrun, from: t7, to: t8, path: vec![] });
    }
    path.push(Vec3::new(-48.0, 148.0, 38.0).into());
    gates.push(Vec3::new(-48.0, 149.2, 38.0));

    // Stage 9: T8 east deck -> Turbine #6 -> T9 (y = 182)
    b.add_deck(Vec3::new(-36.0, 148.0, 41.0), Vec3::new(-26.0, 148.0, 41.0), 7.6);
    let f6 = Vec3::new(-26.1, 148.0, 41.0);
    b.add_updraft_fan(f6, 3.6);
    path.push(Waypoint::new(f6, Leg::Run));
    path.push(Waypoint::new(Vec3::new(-17.0, 182.0, 41.0), Leg::Updraft));
    path.push(Waypoint::new(Vec3::new(-10.0, 182.0, 41.0), Leg::Run));
    gates.push(Vec3::new(-10.0, 183.2, 41.0));
    b.links.push(Link { kind: LinkKind::Jump, from: t8, to: t9, path: vec![] });

    // 5. Final Apex Summit Ascent (182 -> 192 via SINGLE 10 m truss/pipe = 3.5%!, then 3 turbines -> 285 m!)
    let ta_surf = if reborn { Surface::FacadeGlass } else { Surface::FacadeConcrete };
    let tb_surf = if reborn { Surface::White } else { Surface::FacadePanel };
    let tc_surf = if reborn { Surface::FacadeGlass } else { Surface::FacadeBrick };
    let trim_s = if reborn { Surface::RunnerCyan } else { Surface::RunnerOrange };
    for (min, max, top, surf) in [
        (Vec2::new(-18.0, 22.0), Vec2::new(-2.0, 30.0), 192.0f32, ta_surf),
        (Vec2::new(6.0, 22.0), Vec2::new(22.0, 30.0), 224.0, tb_surf),
        (Vec2::new(22.0, -8.0), Vec2::new(30.0, 12.0), 256.0, tc_surf),
    ] {
        b.solids.push(Solid::from_min_max(Vec3::new(min.x, 0.0, min.y), Vec3::new(max.x, top, max.y), surf, Role::Building).tinted(0.92));
        b.solids.push(Solid::from_min_max(Vec3::new(min.x - 0.15, top - 0.75, min.y - 0.15), Vec3::new(max.x + 0.15, top - 0.35, max.y + 0.15), trim_s, Role::Decor));
        b.protect(min, max, 3.0);
    }

    // Single short 10 m truss/pipe connector on Terrace A south face (z = 30.0, 182 -> 192 m = 3.51%!).
    b.add_truss_climb(Vec3::new(-10.0, 182.0, 30.0), Vec3::Z, 192.0, &mut path);
    // Turbine #7 (192 -> 224 m) between Terrace A (-2) and Terrace B (+6).
    let f7 = Vec3::new(2.0, 192.0, 26.0);
    b.add_updraft_fan(f7, 3.6);
    path.push(Waypoint::new(Vec3::new(-10.0, 192.0, 26.0), Leg::Run));
    path.push(Waypoint::new(f7, Leg::Run));
    path.push(Waypoint::new(Vec3::new(11.0, 224.0, 26.0), Leg::Updraft));
    path.push(Waypoint::new(Vec3::new(18.0, 224.0, 26.0), Leg::Run));

    // Turbine #8 (224 -> 256 m) north from Terrace B (z = 22) onto Terrace C (z = 12).
    b.add_deck(Vec3::new(26.0, 224.0, 22.0), Vec3::new(26.0, 224.0, 15.8), 7.6);
    let f8 = Vec3::new(26.0, 224.0, 16.0);
    b.add_updraft_fan(f8, 3.6);
    path.push(Waypoint::new(Vec3::new(26.0, 224.0, 26.0), Leg::Run));
    path.push(Waypoint::new(f8, Leg::Run));
    path.push(Waypoint::new(Vec3::new(26.0, 256.0, 7.0), Leg::Updraft));
    // Turbine #9 (256 -> 285 m) directly beside Apex east edge (x = 22.0) -> Summit Dot!
    let f9 = Vec3::new(26.0, 256.0, -3.0);
    b.add_updraft_fan(f9, 3.6);
    path.push(Waypoint::new(f9, Leg::Run));
    path.push(Waypoint::new(Vec3::new(17.0, APEX_ROOF, -3.0), Leg::Updraft));
    path.push(Waypoint::new(Vec3::new(0.0, APEX_ROOF, 0.0), Leg::Run));
    gates.push(LAVA_SUMMIT);
    b.links.push(Link { kind: LinkKind::Climb, from: t9, to: apex_idx, path: vec![] });

    // 6. Dense surrounding urban bowl towers (3 concentric rings) with alternate parkour props!
    let ring_specs: [(f32, f32, f32, f32, usize); 3] = [
        (132.0, 156.0, 22.0, 58.0, 14),
        (182.0, 218.0, 52.0, 128.0, 14),
        (242.0, 285.0, 102.0, 218.0, 12),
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
            let show_bb = b.r.chance(0.6);
            b.add_tower(center, half, roof, ring_i * 3 + k + 2, show_bb);
            b.protect(min, max, 5.0);
            if reborn {
                if k % 3 == 0 {
                    b.add_rooftop_pool(center, Vec2::new(3.2, 3.2), roof);
                }
                if k % 4 == 1 && half.y >= 4.2 {
                    b.add_cantilever_swing_bar(Vec3::new(center.x + half.x + 2.8, roof + 2.6, center.y), Vec3::Z, 2.8, Vec3::NEG_X, 3.6, roof);
                }
                if b.r.chance(0.35) && k < 6 {
                    b.add_glass_pane(Vec3::new(center.x, roof, center.y), Vec3::Z);
                }
            } else if b.r.chance(0.50) {
                let fan_r = b.r.range(2.2, 3.0);
                b.add_updraft_fan(Vec3::new(center.x, roof, center.y), fan_r);
            }
        }
    }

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
        name: if reborn { "Vera Spire Ascent" } else { "Lava Parkour Summit" },
        blurb: if reborn {
            "Outrun molten magma via Vera billboards, anchored Swing Bars, glass atria & wind turbines!"
        } else {
            "Outrun molten magma via billboard wallruns, ziplines, breakable lobbies & updraft turbines!"
        },
        level: Level::Master,
        kit: Kit::None,
        district: District::Spire,
        gates,
        start_yaw: 0.0,
        path,
    };

    let fans_clone = b.fans.clone();
    let features = Features::new(Vec::new(), Vec::new(), b.zips)
        .with_doors(b.doors)
        .with_trusses(b.trusses)
        .with_bars(b.bars)
        .with_fans(b.fans)
        .with_pools(b.pools);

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

impl From<Vec3> for Waypoint {
    fn from(pos: Vec3) -> Self {
        Self::new(pos, Leg::Run)
    }
}
