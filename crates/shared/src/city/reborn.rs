//! Dense, vertical *PARKOUR Reborn* Beta **City of Vera** (`GameMode::Reborn`).
//!
//! 100% clean-room procedural architecture (~2.2 km playable core + 360° distant megalopolis
//! horizon rendered by `shore::build_reborn`):
//! - **Zero Empty Space:** Inner core (`±440 m`) uses a tight **`50 m` pitch** (`9–15 m` vertical
//!   skyscraper canyons); outer ring (`440..960 m`) uses a **`76 m` pitch** (`17–28 m` canyons).
//! - Every rooftop is dressed with purposeful parkourable life: crimson jump blocks, chevron
//!   boost walls, vault rails, slide gates, skylights, AC ducts, rooftop turquoise swimming pools
//!   (`WaterPool`, safe fall-damage cancels), spinning updraft fans (`Fan { updraft: true }`),
//!   lush green sky-garden trees, horizontal Swing Bars, steel trusses/yellow pipes, multi-level
//!   glass skybridges, and clean-room Vera Wallrun Billboards (`PRK TECH`, `SKYARC`, `REFLEX`,
//!   `VERA TRANSIT`, `HELIOS`, `POLARIS`, `AEROFLOW`, `FOUNDRY`).
//! - **6 Iconic Climbable Landmarks + Helios Apex Spire:**
//!   1. **Skyline Hub / Crystal Plaza** (`Starter`): terraced white/blue courtyard, pools, trees,
//!      breakable glass vestibule near spawn, radiating flow lines.
//!   2. **PRK Tech Tower** (Tier 1 — `94 m` summit): sunlit glass atrium lobby + exterior trusses.
//!   3. **Apollo & Crest Towers** (Tier 2 — `152 m` / `164 m` twin interconnected towers): glass
//!      skybridge + zipline transfer + climbable vertical shafts.
//!   4. **Fragment Sector** (`Midtown`): ultra-dense multi-layered billboard freerunning hub.
//!   5. **Polaris Spire** (Tier 3 — `234 m` summit): deep-cobalt & illuminated-cyan skyscraper.
//!   6. **The Foundry** (Tier 4 — `304 m` warm amber industrial mega-tower): massive enterable
//!      factory hall with soaring **Reactor Core**, **2 giant `4.2 m` spinning wind-tunnel fans**,
//!      crawl vents, **2 interactive red levers (`Lever`)** opening **2 armored `DoorKind::Blast`
//!      gates**, exposed trusses, and exterior stepped industrial climb.
//! - Plus **Helios Apex Spire** (`308 m`) at `(0, 0)` and 4 multi-level elevated Monorail lines
//!   (`12` lethal, roof-rideable articulated 3-car trains).

use super::{
    Building, City, Course, District, Fan, Interior, Kit, Lamp, Level, Link, LinkKind, MagTram,
    REBORN_HALF_EXTENT, Rarity, Rooms, Spawn, Stash, Tree,
};
use crate::GameMode;
use crate::bot::{Leg, Waypoint};
use crate::missions::{Kind as MissionKind, Mission, Rules as MissionRules, Task};
use crate::movement::yaw_of;
use crate::rng::Rng;
use crate::world::{
    Billboard, Door, DoorKind, Features, LandingMat, Lever, Pad, Part, Role, Solid, Surface,
    SwingBar, Truss, WaterPool, Zipline,
};
use glam::{Quat, Vec2, Vec3};

struct GlassGen {
    seed: u64,
    solids: Vec<Solid>,
    buildings: Vec<Building>,
    pads: Vec<Pad>,
    mats: Vec<LandingMat>,
    zips: Vec<Zipline>,
    anchors: Vec<Vec3>,
    doors: Vec<Door>,
    bars: Vec<SwingBar>,
    billboards: Vec<Billboard>,
    trusses: Vec<Truss>,
    trams: Vec<MagTram>,
    trees: Vec<Tree>,
    fans: Vec<Fan>,
    pools: Vec<WaterPool>,
    levers: Vec<Lever>,
    stashes: Vec<Stash>,
    links: Vec<Link>,
    courses: Vec<Course>,
    races: Vec<Course>,
    missions: Vec<Mission>,
    spawns: Vec<Spawn>,
    interiors: Vec<Interior>,
}

impl GlassGen {
    fn new(seed: u64) -> Self {
        Self {
            seed,
            solids: Vec::new(),
            buildings: Vec::new(),
            pads: Vec::new(),
            mats: Vec::new(),
            zips: Vec::new(),
            anchors: Vec::new(),
            doors: Vec::new(),
            bars: Vec::new(),
            billboards: Vec::new(),
            trusses: Vec::new(),
            trams: Vec::new(),
            trees: Vec::new(),
            fans: Vec::new(),
            pools: Vec::new(),
            levers: Vec::new(),
            stashes: Vec::new(),
            links: Vec::new(),
            courses: Vec::new(),
            races: Vec::new(),
            missions: Vec::new(),
            spawns: Vec::new(),
            interiors: Vec::new(),
        }
    }

    fn rng(&self, a: i64, b: i64, salt: u64) -> Rng {
        let mut h = self.seed ^ salt.wrapping_mul(0x9E37_79B9_7F4A_7C15);
        h ^= (a as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h ^= (b as u64).wrapping_mul(0x94D0_49BB_1331_11EB);
        Rng::new(h)
    }

    fn box_mm(&mut self, lo: Vec3, hi: Vec3, surface: Surface, role: Role) -> usize {
        let idx = self.solids.len();
        self.solids.push(Solid::from_min_max(lo, hi, surface, role));
        idx
    }

    fn box_tinted(&mut self, lo: Vec3, hi: Vec3, surface: Surface, role: Role, tint: f32) -> usize {
        let idx = self.solids.len();
        self.solids.push(Solid::from_min_max(lo, hi, surface, role).tinted(tint));
        idx
    }

    fn register_building(
        &mut self,
        block: (i32, i32),
        district: District,
        min: Vec2,
        max: Vec2,
        roof: f32,
    ) -> usize {
        let idx = self.buildings.len();
        self.buildings.push(Building { block, district, min, max, roof, tower: None });
        idx
    }

    /// Lean, sculpted modernist tower tailored for dense *City of Vera* canyons.
    #[allow(clippy::too_many_arguments)]
    fn sculpted_tower(
        &mut self,
        block: (i32, i32),
        district: District,
        center: Vec2,
        half: Vec2,
        roof: f32,
        glass_heavy: bool,
        crown_h: f32,
        r: &mut Rng,
    ) -> usize {
        let lo = center - half;
        let hi = center + half;
        let plinth = (roof * 0.18).clamp(4.5, 8.5);
        // Primary architectural shaft (starts at ground for minimal solid count on dense grid).
        let shaft_surf = if glass_heavy { Surface::FacadeGlass } else { Surface::White };
        let shaft_tint = if glass_heavy { 0.12 + r.f() * 0.24 } else { 0.94 };
        self.box_tinted(
            Vec3::new(lo.x, 0.0, lo.y),
            Vec3::new(hi.x, plinth, hi.y),
            Surface::White,
            Role::Building,
            0.96,
        );
        self.box_tinted(
            Vec3::new(lo.x, plinth - 0.1, lo.y),
            Vec3::new(hi.x, roof - 0.48, hi.y),
            shaft_surf,
            Role::Building,
            shaft_tint,
        );
        // Crisp white roof deck coping.
        self.box_tinted(
            Vec3::new(lo.x - 0.16, roof - 0.48, lo.y - 0.16),
            Vec3::new(hi.x + 0.16, roof, hi.y + 0.16),
            Surface::White,
            Role::Building,
            0.98,
        );

        // Cobalt or amber accent crown band on select towers for strong Vera skyline color.
        if district == District::Construction && crown_h < 1.0 && half.min_element() > 11.0 && r.chance(0.50) {
            self.box_tinted(
                Vec3::new(lo.x - 0.14, roof - 1.9, lo.y - 0.14),
                Vec3::new(hi.x + 0.14, roof - 1.45, hi.y + 0.14),
                Surface::NeonAmber,
                Role::Decor,
                0.85,
            );
            if r.chance(0.35) {
                let mast = Vec3::new(center.x + half.x * 0.42, roof, center.y - half.y * 0.42);
                self.solids.push(
                    Solid::cylinder(mast + Vec3::Y * 4.0, 0.24, 4.0, Surface::White, Role::Prop).tinted(0.98),
                );
                self.fans.push(Fan { pos: mast + Vec3::Y * 8.2, radius: r.range(2.4, 3.3), updraft: false });
            }
        } else if district == District::Downtown && crown_h < 1.0 && r.chance(0.35) {
            self.box_mm(
                Vec3::new(lo.x - 0.12, roof - 1.4, lo.y - 0.12),
                Vec3::new(hi.x + 0.12, roof - 1.05, hi.y + 0.12),
                Surface::NeonCyan,
                Role::Decor,
            );
        }

        // Optional sculpted setback crown + asymmetric fin.
        if crown_h > 6.0 && half.min_element() > 10.5 {
            let ch = half * r.range(0.50, 0.66);
            let off = Vec2::new(r.range(-0.16, 0.16), r.range(-0.16, 0.16)) * half;
            let cc = center + off;
            let top = roof + crown_h;
            let c_surf = if glass_heavy { Surface::White } else { Surface::FacadeGlass };
            let c_tint = if glass_heavy { 0.96 } else { 0.16 + r.f() * 0.18 };
            self.box_tinted(
                Vec3::new(cc.x - ch.x, roof - 0.2, cc.y - ch.y),
                Vec3::new(cc.x + ch.x, top - 0.48, cc.y + ch.y),
                c_surf,
                Role::Building,
                c_tint,
            );
            self.box_tinted(
                Vec3::new(cc.x - ch.x - 0.18, top - 0.48, cc.y - ch.y - 0.18),
                Vec3::new(cc.x + ch.x + 0.18, top, cc.y + ch.y + 0.18),
                Surface::White,
                Role::Building,
                0.98,
            );
            self.box_tinted(
                Vec3::new(cc.x + ch.x - 0.55, roof, cc.y - ch.y + 1.2),
                Vec3::new(cc.x + ch.x + 0.35, top + crown_h * 0.22, cc.y + ch.y - 1.2),
                Surface::White,
                Role::Decor,
                0.98,
            );
        }

        self.register_building(block, district, lo, hi, roof)
    }

    /// Deep-cobalt & illuminated-cyan skyscraper tower builder for Polaris Spire.
    #[allow(clippy::too_many_arguments)]
    fn cobalt_spire_tier(
        &mut self,
        block: (i32, i32),
        district: District,
        center: Vec2,
        half: Vec2,
        base_y: f32,
        top_y: f32,
    ) -> usize {
        let lo = center - half;
        let hi = center + half;
        self.box_tinted(
            Vec3::new(lo.x, base_y - 0.2, lo.y),
            Vec3::new(hi.x, top_y - 0.48, hi.y),
            Surface::FacadeGlass,
            Role::Building,
            0.06,
        );
        self.box_tinted(
            Vec3::new(lo.x - 0.20, top_y - 0.48, lo.y - 0.20),
            Vec3::new(hi.x + 0.20, top_y, hi.y + 0.20),
            Surface::White,
            Role::Building,
            0.98,
        );
        for sx in [-1.0f32, 1.0] {
            for sz in [-1.0f32, 1.0] {
                self.box_mm(
                    Vec3::new(center.x + sx * half.x - 0.24, base_y, center.y + sz * half.y - 0.24),
                    Vec3::new(center.x + sx * half.x + 0.24, top_y, center.y + sz * half.y + 0.24),
                    Surface::NeonCyan,
                    Role::Decor,
                );
            }
        }
        self.register_building(block, district, lo, hi, top_y)
    }

    /// Minimalist sunlit sky-garden planter on a white roof terrace.
    fn sky_garden(&mut self, center: Vec2, half: Vec2, y: f32, with_tree: bool) {
        let lo = center - half;
        let hi = center + half;
        self.box_tinted(
            Vec3::new(lo.x, y, lo.y),
            Vec3::new(hi.x, y + 0.48, hi.y),
            Surface::Marble,
            Role::Prop,
            0.08,
        );
        self.box_mm(
            Vec3::new(lo.x + 0.30, y + 0.44, lo.y + 0.30),
            Vec3::new(hi.x - 0.30, y + 0.56, hi.y - 0.30),
            Surface::Grass,
            Role::Decor,
        );
        if with_tree {
            self.solids.push(
                Solid::cylinder(Vec3::new(center.x, y + 1.85, center.y), 0.11, 1.35, Surface::Wood, Role::Prop)
                    .tinted(0.35),
            );
            self.trees.push(Tree { pos: Vec3::new(center.x, y + 0.54, center.y), size: 0.94 });
        }
    }

    /// Architectural turquoise rooftop swimming pool — cancels all fall damage on landing!
    fn rooftop_pool(&mut self, center: Vec2, half: Vec2, roof_y: f32) {
        let lo = center - half;
        let hi = center + half;
        let rim = 0.46;
        // White marble coping basin rims.
        for (x0, x1, z0, z1) in [
            (lo.x - rim, hi.x + rim, lo.y - rim, lo.y),
            (lo.x - rim, hi.x + rim, hi.y, hi.y + rim),
            (lo.x - rim, lo.x, lo.y, hi.y),
            (hi.x, hi.x + rim, lo.y, hi.y),
        ] {
            self.box_tinted(
                Vec3::new(x0, roof_y, z0),
                Vec3::new(x1, roof_y + 0.42, z1),
                Surface::White,
                Role::Prop,
                0.98,
            );
        }
        // Bright turquoise reflective water surface (`tint = 0.85` -> rendered in raster + RT/PT!).
        self.box_tinted(
            Vec3::new(lo.x, roof_y + 0.02, lo.y),
            Vec3::new(hi.x, roof_y + 0.36, hi.y),
            Surface::Water,
            Role::Decor,
            0.85,
        );
        self.pools.push(WaterPool {
            center: Vec3::new(center.x, roof_y + 0.34, center.y),
            half,
            depth: 1.6,
        });
    }

    /// Rooftop updraft fan housing + vertical lift column (`Fan { updraft: true }`).
    fn updraft_fan(&mut self, center_xz: Vec2, base_y: f32, radius: f32) {
        let p = Vec3::new(center_xz.x, base_y, center_xz.y);
        self.solids.push(
            Solid::cylinder(p + Vec3::Y * 0.32, radius + 0.25, 0.32, Surface::Metal, Role::Prop).tinted(0.24),
        );
        self.solids.push(
            Solid::block(p + Vec3::Y * 0.62, Vec3::new(radius + 0.32, 0.08, radius + 0.32), Surface::RunnerRed, Role::Decor),
        );
        self.fans.push(Fan { pos: p + Vec3::Y * 0.65, radius, updraft: true });
    }

    /// Crimson/orange/cyan **Chevron Boost Wall** for Reborn wallruns & Boings.
    fn chevron_boost_wall(&mut self, pos: Vec3, normal: Vec3, half_w: f32, half_h: f32) {
        let n = Vec3::new(normal.x, 0.0, normal.z).normalize_or(Vec3::X);
        let along = Vec3::new(-n.z, 0.0, n.x);
        let rot = Quat::from_rotation_y(f32::atan2(-along.z, along.x));
        self.solids.push(
            Solid::block(pos - n * 0.16, Vec3::new(half_w, half_h, 0.16), Surface::White, Role::Route)
                .rotated(rot)
                .tinted(0.98),
        );
        self.solids.push(
            Solid::block(pos + n * 0.02 + Vec3::Y * (half_h - 0.18), Vec3::new(half_w, 0.12, 0.04), Surface::RunnerRed, Role::Decor)
                .rotated(rot),
        );
        self.solids.push(
            Solid::block(pos + n * 0.02, Vec3::new(half_w - 0.25, 0.26, 0.03), Surface::RunnerOrange, Role::Decor)
                .rotated(rot),
        );
        self.solids.push(
            Solid::block(pos + n * 0.02 - Vec3::Y * (half_h - 0.22), Vec3::new(half_w - 0.1, 0.10, 0.04), Surface::RunnerCyan, Role::Decor)
                .rotated(rot),
        );
    }

    /// Crisp clean-room **City of Vera** Wallrun Billboard using the 4×4 sign atlas (`brand` in `8..16`).
    fn vera_billboard(&mut self, pos: Vec3, normal: Vec3, half_w: f32, half_h: f32, brand: usize) {
        let n = Vec3::new(normal.x, 0.0, normal.z).normalize_or(Vec3::X);
        self.billboards.push(Billboard { pos, normal: n, half_width: half_w, half_height: half_h });
        let along = Vec3::new(-n.z, 0.0, n.x);
        let rot = Quat::from_rotation_y(f32::atan2(-along.z, along.x));
        let b_idx = brand % 16;
        let tint = (b_idx as f32 + 0.5) / 16.0;
        self.solids.push(
            Solid::block(pos - n * 0.16, Vec3::new(half_w, half_h, 0.16), Surface::Sign, Role::Route)
                .rotated(rot)
                .tinted(tint),
        );
        self.solids.push(
            Solid::block(pos + n * 0.02 + Vec3::Y * (half_h - 0.16), Vec3::new(half_w, 0.10, 0.05), Surface::RunnerRed, Role::Decor)
                .rotated(rot),
        );
    }

    /// Pack a flat rooftop with purposeful parkourable life (compact 2–4 solids per roof!).
    fn dress_rooftop(&mut self, center: Vec2, half: Vec2, roof: f32, r: &mut Rng) {
        if roof > 125.0 || half.min_element() < 12.0 {
            return;
        }
        // Always include a subtle stepped mechanical penthouse or skylight terrace.
        let pick = r.below(6);
        match pick {
            0 if self.pools.len() < 46 => {
                self.rooftop_pool(center, Vec2::new(5.8, 4.0).min(half * 0.46), roof);
            }
            1 if self.fans.len() < 56 => {
                self.updraft_fan(center + Vec2::new(r.range(-3.0, 3.0), r.range(-3.0, 3.0)), roof, 2.0);
            }
            2 => {
                self.sky_garden(center + Vec2::new(r.range(-2.5, 2.5), r.range(-2.5, 2.5)), Vec2::new(4.8, 3.4), roof, true);
            }
            3 => {
                // Bright skylight + turquoise corner pool + crimson jump block.
                self.box_mm(
                    Vec3::new(center.x - 4.5, roof, center.y - 3.0),
                    Vec3::new(center.x + 4.5, roof + 0.55, center.y + 3.0),
                    Surface::Skylight,
                    Role::Prop,
                );
                self.runner_jump_board(Vec3::new(center.x, roof, center.y + half.y * 0.62), Vec3::NEG_Z);
            }
            4 => {
                // Industrial AC duct + crimson vault rail.
                self.box_mm(
                    Vec3::new(center.x - 3.2, roof, center.y - 2.4),
                    Vec3::new(center.x + 3.2, roof + 1.8, center.y + 2.4),
                    Surface::Duct,
                    Role::Prop,
                );
                self.vault_rail(Vec3::new(center.x, roof, center.y + half.y * 0.48), Vec3::X, 2.6);
            }
            _ => {
                // Crimson chevron boost block + corner tree planter.
                self.chevron_boost_wall(
                    Vec3::new(center.x, roof + 1.8, center.y - 2.0),
                    Vec3::Z,
                    3.6,
                    1.8,
                );
                if r.chance(0.65) {
                    self.sky_garden(center + Vec2::new(half.x * 0.42, half.y * 0.42), Vec2::new(2.8, 2.4), roof, true);
                }
            }
        }
        // Secondary parkour detail along opposite rim.
        if r.chance(0.48) {
            self.box_tinted(
                Vec3::new(center.x - half.x * 0.62, roof, center.y - half.y * 0.62),
                Vec3::new(center.x - half.x * 0.62 + 2.6, roof + 1.05, center.y - half.y * 0.62 + 2.6),
                Surface::RunnerRed,
                Role::Prop,
                0.9,
            );
        }
    }

    /// Vivid crimson Runner's Vision rooftop jump board (flat takeoff strip, non-blocking sides).
    fn runner_jump_board(&mut self, at: Vec3, dir: Vec3) {
        let fwd = Vec3::new(dir.x, 0.0, dir.z).normalize_or(Vec3::NEG_Z);
        let right = Vec3::new(-fwd.z, 0.0, fwd.x);
        let rot = Quat::from_rotation_y(yaw_of(fwd));
        self.solids.push(
            Solid::block(at + Vec3::Y * 0.03, Vec3::new(1.8, 0.03, 0.85), Surface::RunnerRed, Role::Decor)
                .rotated(rot),
        );
        for s in [-1.65f32, 1.65] {
            self.solids.push(
                Solid::block(at + right * s + Vec3::Y * 0.24, Vec3::new(0.10, 0.24, 0.70), Surface::RunnerRed, Role::Decor)
                    .rotated(rot),
            );
        }
    }

    /// Crimson vault rail obstacle (0.95 m high — Speed Vault & Slide Vault).
    fn vault_rail(&mut self, at: Vec3, along: Vec3, half_len: f32) {
        let dir = Vec3::new(along.x, 0.0, along.z).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_y(f32::atan2(-dir.z, dir.x));
        self.solids.push(
            Solid::block(at + Vec3::Y * 0.46, Vec3::new(half_len, 0.46, 0.22), Surface::White, Role::Prop)
                .rotated(rot),
        );
        self.solids.push(
            Solid::block(at + Vec3::Y * 0.95, Vec3::new(half_len + 0.02, 0.06, 0.26), Surface::RunnerRed, Role::Route)
                .rotated(rot),
        );
    }

    /// Low glass slide barrier (1.18 m clearance to slide under).
    fn slide_gate(&mut self, at: Vec3, across: Vec3, half_w: f32) {
        let dir = Vec3::new(across.x, 0.0, across.z).normalize_or(Vec3::X);
        let rot = Quat::from_rotation_y(f32::atan2(-dir.z, dir.x));
        for s in [-half_w, half_w] {
            self.solids.push(
                Solid::block(at + dir * s + Vec3::Y * 1.4, Vec3::new(0.16, 1.4, 0.24), Surface::White, Role::Prop)
                    .rotated(rot),
            );
        }
        self.solids.push(
            Solid::block(at + Vec3::Y * 1.95, Vec3::new(half_w, 0.72, 0.14), Surface::Pane, Role::Prop)
                .rotated(rot),
        );
        self.solids.push(
            Solid::block(at + Vec3::Y * 1.24, Vec3::new(half_w, 0.07, 0.20), Surface::RunnerRed, Role::Decor)
                .rotated(rot),
        );
    }

    /// Clean glass skybridge connecting two platforms smoothly.
    fn glass_skybridge(&mut self, a: Vec3, b: Vec3, half_w: f32) {
        let d = b - a;
        let len = d.length();
        if len < 1.0 {
            return;
        }
        let mid = (a + b) * 0.5;
        let flat_d = Vec3::new(d.x, 0.0, d.z);
        let horiz = flat_d.length().max(0.01);
        let yaw = f32::atan2(-flat_d.z, flat_d.x);
        let pitch = d.y.atan2(horiz);
        let rot = Quat::from_rotation_y(yaw) * Quat::from_rotation_z(pitch);
        let side = rot * Vec3::Z;
        self.solids.push(
            Solid::block(mid - Vec3::Y * 0.16, Vec3::new(len * 0.5 + 0.4, 0.16, half_w), Surface::Marble, Role::Route)
                .rotated(rot)
                .tinted(0.06),
        );
        for s in [-1.0f32, 1.0] {
            self.solids.push(
                Solid::block(mid + side * s * (half_w + 0.04) + Vec3::Y * 0.62, Vec3::new(len * 0.5, 0.62, 0.04), Surface::Pane, Role::Prop)
                    .rotated(rot),
            );
            self.solids.push(
                Solid::block(mid + side * s * (half_w + 0.05) + Vec3::Y * 1.26, Vec3::new(len * 0.5, 0.04, 0.07), Surface::White, Role::Decor)
                    .rotated(rot),
            );
        }
    }

    /// Steel strut connecting two 3D points cleanly (`Role::Decor` so runners never snag).
    fn add_steel_strut(&mut self, a: Vec3, b: Vec3, radius: f32, tint: f32) {
        let d = b - a;
        let len = d.length();
        if len < 0.02 {
            return;
        }
        let rot = Quat::from_rotation_arc(Vec3::Y, d / len);
        self.solids.push(
            Solid::cylinder((a + b) * 0.5, radius, len * 0.5, Surface::Metal, Role::Decor)
                .rotated(rot)
                .tinted(tint),
        );
    }

    /// Rooftop cantilevered steel gantry Swing Bar bolted solidly into an adjacent roof deck.
    /// Zero floating bars: twin vertical posts penetrate `0.4 m` into the roof with bolted
    /// baseplates, outrigger booms, and 45° diagonal gusset struts clear of the swing lane.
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
        // Crimson horizontal swing bar cylinder.
        self.solids.push(
            Solid::cylinder(pos, 0.068, half_len, Surface::RunnerRed, Role::Decor).rotated(rot),
        );
        for (end, base) in bar_ends.into_iter().zip(mounts) {
            let post_top = Vec3::new(base.x, end.y + 0.35, base.z);
            let post_bot = base - Vec3::Y * 0.40;
            // Bolted dark-steel baseplate flush on the roof deck.
            self.solids.push(
                Solid::block(base + Vec3::Y * 0.05, Vec3::new(0.24, 0.06, 0.24), Surface::Metal, Role::Decor)
                    .tinted(0.18),
            );
            // Vertical steel anchor post rooted into the roof slab.
            self.add_steel_strut(post_bot, post_top, 0.075, 0.22);
            // Overhead horizontal outrigger boom carrying the bar end.
            let boom_tip = end + Vec3::Y * 0.35;
            self.add_steel_strut(post_top, boom_tip, 0.062, 0.22);
            // Diagonal 45° gusset brace for unmistakable cantilevered strength.
            let brace_base = Vec3::new(base.x, (roof_y + 0.45).min(end.y - 0.15), base.z);
            let brace_tip = post_top.lerp(boom_tip, 0.68);
            self.add_steel_strut(brace_base, brace_tip, 0.045, 0.20);
            // Vertical hanger + clamp collar holding the crimson bar end.
            self.add_steel_strut(boom_tip, end, 0.048, 0.24);
            self.solids.push(
                Solid::block(end, Vec3::splat(0.12), Surface::Metal, Role::Decor).tinted(0.18),
            );
        }
        // Subtle overhead steel tie beam linking the two post tops for crisp silhouette.
        let top_a = Vec3::new(mounts[0].x, pos.y + 0.35, mounts[0].z);
        let top_b = Vec3::new(mounts[1].x, pos.y + 0.35, mounts[1].z);
        self.add_steel_strut(top_a, top_b, 0.048, 0.20);
    }

    /// Overhead steel bridge-arch Swing Bar spanning between TWO rooftops with bolted piers on both sides.
    fn add_bridge_arch_swing_bar(
        &mut self,
        pos: Vec3,
        axis: Vec3,
        half_len: f32,
        span_dir: Vec3,
        half_span: f32,
        roof_y: f32,
    ) {
        let axis = Vec3::new(axis.x, 0.0, axis.z).normalize_or(Vec3::Z);
        let span_dir = Vec3::new(span_dir.x, 0.0, span_dir.z).normalize_or(Vec3::X);
        let leg_off = half_len + 0.18;
        let girder_y = pos.y + 1.35;
        let mounts = [
            Vec3::new(pos.x, roof_y, pos.z) - span_dir * half_span,
            Vec3::new(pos.x, roof_y, pos.z) + span_dir * half_span,
        ];
        self.bars.push(SwingBar { pos, axis, half_len, mounts });
        let rot = Quat::from_rotation_arc(Vec3::Y, axis);
        self.solids.push(
            Solid::cylinder(pos, 0.072, half_len, Surface::RunnerRed, Role::Decor).rotated(rot),
        );
        // Twin steel truss girders spanning roof-to-roof above the swing lane.
        for s in [-1.0f32, 1.0] {
            let side = axis * (s * leg_off);
            let pier_a = mounts[0] + side;
            let pier_b = mounts[1] + side;
            let top_a = Vec3::new(pier_a.x, girder_y, pier_a.z);
            let top_b = Vec3::new(pier_b.x, girder_y, pier_b.z);
            let end = pos + side;
            for p in [pier_a, pier_b] {
                self.solids.push(
                    Solid::block(p + Vec3::Y * 0.06, Vec3::new(0.28, 0.07, 0.28), Surface::Metal, Role::Decor)
                        .tinted(0.18),
                );
                self.add_steel_strut(p - Vec3::Y * 0.40, Vec3::new(p.x, girder_y, p.z), 0.085, 0.22);
            }
            // Main overhead span girder + diagonal bracing struts.
            self.add_steel_strut(top_a, top_b, 0.075, 0.22);
            self.add_steel_strut(pier_a + Vec3::Y * 0.55, top_a.lerp(top_b, 0.16), 0.048, 0.20);
            self.add_steel_strut(pier_b + Vec3::Y * 0.55, top_b.lerp(top_a, 0.16), 0.048, 0.20);
            // Vertical hanger + clamp collar down to the crimson swing bar end.
            self.add_steel_strut(Vec3::new(end.x, girder_y, end.z), end, 0.052, 0.24);
            self.solids.push(
                Solid::block(end, Vec3::splat(0.13), Surface::Metal, Role::Decor).tinted(0.18),
            );
        }
        // Overhead cross ties at both ends and center, plus bolted base sill beams on both roofs.
        for t in [-half_span, 0.0, half_span] {
            let c = Vec3::new(pos.x, girder_y, pos.z) + span_dir * t;
            self.add_steel_strut(c - axis * leg_off, c + axis * leg_off, 0.052, 0.20);
        }
        for m in mounts {
            self.add_steel_strut(m - axis * leg_off + Vec3::Y * 0.06, m + axis * leg_off + Vec3::Y * 0.06, 0.065, 0.18);
        }
    }

    /// Wall-bracketed cantilevered Swing Bar bolted flush into a vertical building facade.
    #[allow(dead_code)]
    fn add_wall_bracket_swing_bar(
        &mut self,
        pos: Vec3,
        axis: Vec3,
        half_len: f32,
        wall_dir: Vec3,
        wall_dist: f32,
    ) {
        let axis = Vec3::new(axis.x, 0.0, axis.z).normalize_or(Vec3::X);
        let wall_dir = Vec3::new(wall_dir.x, 0.0, wall_dir.z).normalize_or(Vec3::Z);
        let leg_off = half_len + 0.18;
        let bar_ends = [pos - axis * leg_off, pos + axis * leg_off];
        let mounts = [bar_ends[0] + wall_dir * wall_dist, bar_ends[1] + wall_dir * wall_dist];
        self.bars.push(SwingBar { pos, axis, half_len, mounts });
        let rot = Quat::from_rotation_arc(Vec3::Y, axis);
        self.solids.push(
            Solid::cylinder(pos, 0.068, half_len, Surface::RunnerRed, Role::Decor).rotated(rot),
        );
        for (end, plate) in bar_ends.into_iter().zip(mounts) {
            self.solids.push(
                Solid::block(plate, Vec3::new(0.24, 0.42, 0.10), Surface::Metal, Role::Decor)
                    .rotated(Quat::from_rotation_arc(Vec3::Z, -wall_dir))
                    .tinted(0.18),
            );
            self.add_steel_strut(plate, end, 0.058, 0.22);
            self.add_steel_strut(plate - Vec3::Y * 0.85, plate.lerp(end, 0.72), 0.044, 0.20);
            self.solids.push(
                Solid::block(end, Vec3::splat(0.12), Surface::Metal, Role::Decor).tinted(0.18),
            );
        }
    }

    /// Electric cyan Mag-Rope zipline with sleek white anchor pylons.
    fn add_zipline(&mut self, a: Vec3, b: Vec3) {
        self.zips.push(Zipline { a, b });
        let d = b - a;
        let rot = Quat::from_rotation_arc(Vec3::Y, d.normalize_or(Vec3::Y));
        self.solids.push(
            Solid::cylinder((a + b) * 0.5, 0.035, d.length() * 0.5, Surface::NeonCyan, Role::Decor)
                .rotated(rot),
        );
        for p in [a, b] {
            self.solids.push(Solid::cylinder(p - Vec3::Y * 1.5, 0.10, 1.5, Surface::White, Role::Decor));
            self.solids.push(Solid::block(p + Vec3::Y * 0.12, Vec3::splat(0.22), Surface::NeonCyan, Role::Decor));
        }
    }

    fn add_truss(&mut self, base: Vec3, height: f32, normal: Vec3, half_width: f32, pipe: bool) {
        self.trusses.push(Truss { base, height, normal, half_width, pipe });
    }

    /// Signature climbable multi-tier Tall Skyscraper with exterior steel lattice Trusses / yellow pipes.
    #[allow(clippy::too_many_arguments)]
    fn build_climb_tower(
        &mut self,
        name: &'static str,
        blurb: &'static str,
        level: Level,
        district: District,
        center: Vec2,
        half: Vec2,
        roof: f32,
        glass_heavy: bool,
        brand: usize,
        cobalt: bool,
        salt: u64,
    ) -> (usize, usize) {
        let mut r = self.rng(center.x as i64, center.y as i64, salt);
        let mid_roof = (roof * 0.48).round();
        let top_half = (half * 0.72).max(Vec2::splat(8.0));
        let (b0, b1) = if cobalt {
            let b0 = self.cobalt_spire_tier((0, 0), district, center, half, 0.0, mid_roof);
            let b1 = self.cobalt_spire_tier((0, 0), district, center, top_half, mid_roof, roof);
            (b0, b1)
        } else {
            let b0 = self.sculpted_tower((0, 0), district, center, half, mid_roof, glass_heavy, 0.0, &mut r);
            let b1 = self.sculpted_tower((0, 0), district, center, top_half, roof, !glass_heavy, 0.0, &mut r);
            (b0, b1)
        };
        // Landmark rooftop sky-garden + Vera billboard on flank.
        self.sky_garden(center, (top_half * 0.42).min(Vec2::splat(4.0)), roof, true);
        self.vera_billboard(
            Vec3::new(center.x + half.x + 0.3, (mid_roof * 0.62).max(12.0), center.y),
            Vec3::X,
            (half.y * 0.68).min(8.5),
            3.8,
            brand,
        );
        // Safe turquoise terrace pool on mid roof flank (clear of south truss!).
        if half.x >= 16.0 && self.pools.len() < 40 {
            self.rooftop_pool(Vec2::new(center.x - half.x * 0.55, center.y - half.y * 0.55), Vec2::new(3.2, 2.4), mid_roof);
        }

        // South face truss climbing ground (0.20) -> mid_roof terrace -> upper setback -> summit roof!
        let south_low = Vec3::new(center.x, 0.20, center.y + half.y + 0.05);
        self.add_truss(south_low, mid_roof - 0.20 + 0.15, Vec3::Z, 0.62, false);
        let south_hi = Vec3::new(center.x, mid_roof, center.y + top_half.y + 0.05);
        self.add_truss(south_hi, roof - mid_roof + 0.15, Vec3::Z, 0.56, true);

        let path = vec![
            Waypoint::new(Vec3::new(center.x, 0.20, center.y + half.y + 4.0), Leg::Run),
            Waypoint::new(Vec3::new(center.x, 0.20, center.y + half.y + 0.85), Leg::Run),
            Waypoint::new(Vec3::new(center.x, mid_roof, center.y + top_half.y + 1.8), Leg::Truss),
            Waypoint::new(Vec3::new(center.x, mid_roof, center.y + top_half.y + 0.85), Leg::Run),
            Waypoint::new(Vec3::new(center.x, roof, center.y + top_half.y - 2.6), Leg::Truss),
        ];
        let gates = vec![
            Vec3::new(center.x, 0.20, center.y + half.y + 3.2),
            Vec3::new(center.x, mid_roof, center.y + top_half.y + 1.8),
            Vec3::new(center.x, roof, center.y + top_half.y - 2.6),
        ];
        self.add_link(LinkKind::Climb, b0, b1, path.clone());
        self.add_course(name, blurb, level, Kit::None, district, gates, path);
        (b0, b1)
    }

    /// Open-plan Corporate Glass Lobby & Sunlit White Marble Atrium Building.
    fn glass_atrium_building(
        &mut self,
        block: (i32, i32),
        district: District,
        center: Vec2,
        half: Vec2,
        base_y: f32,
        roof: f32,
    ) -> usize {
        let base_y = base_y.max(0.48);
        let lo = center - half;
        let hi = center + half;
        let k = self.interiors.len() as u16;
        let b_idx = self.register_building(block, district, lo, hi, roof);
        let hull = self.solids.len();
        self.solids.push(Solid {
            part: Part::Hull(k),
            ..Solid::from_min_max(Vec3::new(lo.x, base_y, lo.y), Vec3::new(hi.x, roof, hi.y), Surface::FacadeGlass, Role::Hidden)
        });

        let wall_t = 0.35;
        let mid_y = base_y + 6.4;
        let mut lamps = Vec::new();
        let mut entries = Vec::new();
        let mut panes = Vec::new();

        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(lo.x, 0.16, lo.y), Vec3::new(hi.x, base_y, hi.y), Surface::Marble, Role::Building).tinted(0.68)
        });
        if roof - base_y > 11.0 {
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(lo.x + wall_t, mid_y - 0.32, lo.y + wall_t), Vec3::new(hi.x - wall_t, mid_y, center.y - 1.5), Surface::Marble, Role::Building).tinted(0.40)
            });
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(lo.x + 1.0, mid_y, center.y - 1.56), Vec3::new(hi.x - 1.0, mid_y + 1.05, center.y - 1.48), Surface::Pane, Role::Prop)
            });
        }
        let sky_half = (half * 0.42).min(Vec2::splat(6.5));
        for (x0, x1, z0, z1) in [
            (lo.x, hi.x, lo.y, center.y - sky_half.y),
            (lo.x, hi.x, center.y + sky_half.y, hi.y),
            (lo.x, center.x - sky_half.x, center.y - sky_half.y, center.y + sky_half.y),
            (center.x + sky_half.x, hi.x, center.y - sky_half.y, center.y + sky_half.y),
        ] {
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(x0, roof - 0.45, z0), Vec3::new(x1, roof, z1), Surface::White, Role::Building).tinted(0.98)
            });
        }
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(center.x - sky_half.x, roof - 0.16, center.y - sky_half.y), Vec3::new(center.x + sky_half.x, roof, center.y + sky_half.y), Surface::Pane, Role::Building)
        });

        let p_w = 2.6;
        for sx in [-1.0f32, 1.0] {
            for sz in [-1.0f32, 1.0] {
                let cx = if sx < 0.0 { lo.x + p_w * 0.5 } else { hi.x - p_w * 0.5 };
                let cz = if sz < 0.0 { lo.y + p_w * 0.5 } else { hi.y - p_w * 0.5 };
                self.solids.push(Solid {
                    part: Part::Shell(k),
                    ..Solid::from_min_max(Vec3::new(cx - p_w * 0.5, base_y, cz - p_w * 0.5), Vec3::new(cx + p_w * 0.5, roof, cz + p_w * 0.5), Surface::White, Role::Building).tinted(0.98)
                });
            }
        }
        // Horizontal white mid-level fascia band framing the glass atrium pavilion.
        let ft = 0.35;
        for (x0, x1, z0, z1) in [
            (lo.x - 0.10, hi.x + 0.10, lo.y - 0.10, lo.y + ft),
            (lo.x - 0.10, hi.x + 0.10, hi.y - ft, hi.y + 0.10),
            (lo.x - 0.10, lo.x + ft, lo.y + ft, hi.y - ft),
            (hi.x - ft, hi.x + 0.10, lo.y + ft, hi.y - ft),
        ] {
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(x0, mid_y - 0.35, z0), Vec3::new(x1, mid_y + 0.35, z1), Surface::White, Role::Decor).tinted(0.98)
            });
        }

        let door_hw = 1.45;
        let door_h = 2.85;
        for (side_z, normal_z) in [(hi.y - wall_t * 0.5, 1.0f32), (lo.y + wall_t * 0.5, -1.0f32)] {
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(lo.x + p_w, base_y, side_z - 0.06), Vec3::new(center.x - door_hw, roof - 0.45, side_z + 0.06), Surface::Pane, Role::Building)
            });
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(center.x + door_hw, base_y, side_z - 0.06), Vec3::new(hi.x - p_w, roof - 0.45, side_z + 0.06), Surface::Pane, Role::Building)
            });
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(center.x - door_hw, base_y + door_h, side_z - 0.06), Vec3::new(center.x + door_hw, roof - 0.45, side_z + 0.06), Surface::Pane, Role::Building)
            });
            let st_z0 = side_z + normal_z * 0.05;
            let st_z1 = side_z + normal_z * 1.15;
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(center.x - door_hw - 0.8, 0.20, st_z0.min(st_z1)), Vec3::new(center.x + door_hw + 0.8, base_y * 0.65 + 0.07, st_z0.max(st_z1)), Surface::Sidewalk, Role::Route).tinted(0.90)
            });
            entries.push(self.doors.len());
            self.doors.push(Door {
                pos: Vec3::new(center.x, base_y, side_z),
                normal: Vec3::new(0.0, 0.0, normal_z),
                half_width: door_hw,
                height: door_h,
                kind: DoorKind::Slide,
            });
        }

        for (side_x, normal_x) in [(hi.x - wall_t * 0.5, 1.0f32), (lo.x + wall_t * 0.5, -1.0f32)] {
            if roof - base_y > 11.0 && normal_x > 0.0 {
                let pz = center.y - half.y * 0.5;
                self.solids.push(Solid {
                    part: Part::Shell(k),
                    ..Solid::from_min_max(Vec3::new(side_x - 0.06, base_y, lo.y + p_w), Vec3::new(side_x + 0.06, mid_y, hi.y - p_w), Surface::Pane, Role::Building)
                });
                self.solids.push(Solid {
                    part: Part::Shell(k),
                    ..Solid::from_min_max(Vec3::new(side_x - 0.06, mid_y, pz + 1.35), Vec3::new(side_x + 0.06, roof - 0.45, hi.y - p_w), Surface::Pane, Role::Building)
                });
                self.solids.push(Solid {
                    part: Part::Shell(k),
                    ..Solid::from_min_max(Vec3::new(side_x - 0.06, mid_y, lo.y + p_w), Vec3::new(side_x + 0.06, roof - 0.45, pz - 1.35), Surface::Pane, Role::Building)
                });
                self.solids.push(Solid {
                    part: Part::Shell(k),
                    ..Solid::from_min_max(Vec3::new(side_x - 0.06, mid_y + 2.8, pz - 1.35), Vec3::new(side_x + 0.06, roof - 0.45, pz + 1.35), Surface::Pane, Role::Building)
                });
                panes.push(self.doors.len());
                self.doors.push(Door {
                    pos: Vec3::new(side_x, mid_y, pz),
                    normal: Vec3::X,
                    half_width: 1.35,
                    height: 2.8,
                    kind: DoorKind::Pane,
                });
            } else {
                self.solids.push(Solid {
                    part: Part::Shell(k),
                    ..Solid::from_min_max(Vec3::new(side_x - 0.06, base_y, lo.y + p_w), Vec3::new(side_x + 0.06, roof - 0.45, hi.y - p_w), Surface::Pane, Role::Building)
                });
            }
        }

        if roof - base_y > 11.0 {
            let p0 = Vec3::new(center.x - 4.5, base_y, center.y + 3.5);
            let p1 = Vec3::new(center.x - 4.5, mid_y, center.y - 3.5);
            let d = p1 - p0;
            let len = d.length();
            let rot = Quat::from_rotation_x(-d.y.atan2((p1.z - p0.z).abs()));
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::block((p0 + p1) * 0.5 - Vec3::Y * 0.16, Vec3::new(1.5, 0.16, len * 0.5 + 0.2), Surface::Marble, Role::Route).rotated(rot).tinted(0.66)
            });
        }

        for (gx, gz) in [(-0.45f32, -0.45f32), (0.45, 0.45)] {
            let lx = center.x + half.x * gx;
            let lz = center.y + half.y * gz;
            let ly = base_y + 5.6;
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(lx - 1.6, ly, lz - 0.18), Vec3::new(lx + 1.6, ly + 0.08, lz + 0.18), Surface::Lamp, Role::Decor).tinted(0.65)
            });
            lamps.push(Lamp { pos: Vec3::new(lx, ly - 0.2, lz), cool: 0.65, reach: 14.0 });
        }

        let mut floors = vec![(base_y, Rooms::Lobby)];
        if roof - base_y > 11.0 {
            floors.push((mid_y, Rooms::Arcade));
        }
        self.interiors.push(Interior {
            building: b_idx,
            hull,
            min: Vec3::new(lo.x, base_y, lo.y),
            max: Vec3::new(hi.x, roof, hi.y),
            floors,
            lamps,
            entries,
            panes,
            shaft: center,
            atrium: Some((center - sky_half, center + sky_half)),
            routes: Vec::new(),
            joined: None,
        });
        b_idx
    }

    /// Signature Landmark #6: **The Foundry** (Tier 4 — `304 m` warm amber industrial mega-tower).
    /// Massive enterable interior factory hall featuring:
    /// - Glowing vertical **Reactor Core** chamber surrounded by elevated steel catwalks
    /// - **2 giant `4.2 m` spinning wind-tunnel updraft fans**
    /// - **Industrial crawl vents** (`Surface::Duct`, `1.18 m` clearance)
    /// - **2 interactive red `Lever`s** opening **2 armored `DoorKind::Blast` gates**
    /// - Warm amber/orange industrial lighting + `FOUNDRY` billboards + exterior climbable mega-tower.
    fn build_foundry(&mut self) {
        let center = Vec2::new(-145.0, -455.0);
        let half = Vec2::new(36.0, 36.0);
        let lo = center - half;
        let hi = center + half;
        let base_y = 0.48f32;
        let hall_roof = 34.0f32;
        let k = self.interiors.len() as u16;
        let b_hall = self.register_building((-3, -9), District::Construction, lo, hi, hall_roof);
        let hull = self.solids.len();
        self.solids.push(Solid {
            part: Part::Hull(k),
            ..Solid::from_min_max(Vec3::new(lo.x, base_y, lo.y), Vec3::new(hi.x, hall_roof, hi.y), Surface::FacadeFrame, Role::Hidden)
        });

        let mut lamps = Vec::new();
        let mut entries = Vec::new();

        // Industrial matte steel-concrete floor, walls & ceiling (clean warm amber bounce, zero dark-metal RT speckle!).
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(lo.x, 0.14, lo.y), Vec3::new(hi.x, base_y, hi.y), Surface::Concrete, Role::Building).tinted(0.55)
        });
        // Ceiling slab split to leave two wide daylight skylight bays over the West & East 4.2 m wind-tunnel fans!
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(lo.x + 6.5, hall_roof - 0.8, lo.y), Vec3::new(hi.x - 6.5, hall_roof, hi.y), Surface::Concrete, Role::Building).tinted(0.50)
        });
        for (x0, x1) in [(lo.x, lo.x + 2.0), (hi.x - 2.0, hi.x)] {
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(x0, hall_roof - 0.8, lo.y), Vec3::new(x1, hall_roof, hi.y), Surface::Concrete, Role::Building).tinted(0.50)
            });
        }
        for (x0, x1) in [(lo.x + 2.0, lo.x + 6.5), (hi.x - 6.5, hi.x - 2.0)] {
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(x0, hall_roof - 0.25, lo.y + 4.0), Vec3::new(x1, hall_roof, hi.y - 4.0), Surface::Pane, Role::Building)
            });
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(x0, hall_roof - 0.8, lo.y), Vec3::new(x1, hall_roof, lo.y + 4.0), Surface::Concrete, Role::Building).tinted(0.50)
            });
            self.solids.push(Solid {
                part: Part::Shell(k),
                ..Solid::from_min_max(Vec3::new(x0, hall_roof - 0.8, hi.y - 4.0), Vec3::new(x1, hall_roof, hi.y), Surface::Concrete, Role::Building).tinted(0.50)
            });
        }

        // West & East thick architectural industrial concrete/steel walls.
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(lo.x, base_y, lo.y), Vec3::new(lo.x + 1.4, hall_roof - 0.8, hi.y), Surface::Concrete, Role::Building).tinted(0.58)
        });
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(hi.x - 1.4, base_y, lo.y), Vec3::new(hi.x, hall_roof - 0.8, hi.y), Surface::Concrete, Role::Building).tinted(0.58)
        });

        // South wall with huge open 16 m × 10 m entrance portal (`x = center.x ± 8.0`).
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(lo.x, base_y, hi.y - 1.4), Vec3::new(center.x - 8.0, hall_roof - 0.8, hi.y), Surface::Concrete, Role::Building).tinted(0.58)
        });
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(center.x + 8.0, base_y, hi.y - 1.4), Vec3::new(hi.x, hall_roof - 0.8, hi.y), Surface::Concrete, Role::Building).tinted(0.58)
        });
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(center.x - 8.0, base_y + 10.0, hi.y - 1.4), Vec3::new(center.x + 8.0, hall_roof - 0.8, hi.y), Surface::Concrete, Role::Building).tinted(0.58)
        });
        // Warm amber portal lintel marking Foundry entry from across the city.
        self.box_mm(
            Vec3::new(center.x - 9.0, base_y + 10.0, hi.y - 0.1),
            Vec3::new(center.x + 9.0, base_y + 10.9, hi.y + 0.5),
            Surface::NeonAmber,
            Role::Decor,
        );
        // Smooth entry threshold ramp.
        self.box_tinted(
            Vec3::new(center.x - 8.0, 0.18, hi.y),
            Vec3::new(center.x + 8.0, base_y * 0.65 + 0.08, hi.y + 1.4),
            Surface::Metal,
            Role::Route,
            0.48,
        );

        // North wall housing 2 stacked armored `DoorKind::Blast` gates (`x = center.x ± 2.6`).
        let door_hw = 2.6f32;
        let door_h = 3.6f32;
        let north_z = lo.y + 0.8;
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(lo.x, base_y, lo.y), Vec3::new(center.x - door_hw, hall_roof - 0.8, lo.y + 1.4), Surface::Concrete, Role::Building).tinted(0.58)
        });
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(center.x + door_hw, base_y, lo.y), Vec3::new(hi.x, hall_roof - 0.8, lo.y + 1.4), Surface::Concrete, Role::Building).tinted(0.58)
        });
        // Center piers between Blast Door 0 (`y=0.48..4.08`) and Blast Door 1 (`y=12.0..15.6`).
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(center.x - door_hw, base_y + door_h, lo.y), Vec3::new(center.x + door_hw, 12.0, lo.y + 1.4), Surface::Concrete, Role::Building).tinted(0.58)
        });
        self.solids.push(Solid {
            part: Part::Shell(k),
            ..Solid::from_min_max(Vec3::new(center.x - door_hw, 12.0 + door_h, lo.y), Vec3::new(center.x + door_hw, hall_roof - 0.8, lo.y + 1.4), Surface::Concrete, Role::Building).tinted(0.58)
        });

        let door0 = self.doors.len();
        self.doors.push(Door {
            pos: Vec3::new(center.x, base_y, north_z),
            normal: Vec3::Z,
            half_width: door_hw,
            height: door_h,
            kind: DoorKind::Blast,
        });
        entries.push(door0);
        let door1 = self.doors.len();
        self.doors.push(Door {
            pos: Vec3::new(center.x, 12.0, north_z),
            normal: Vec3::Z,
            half_width: door_hw,
            height: door_h,
            kind: DoorKind::Blast,
        });
        entries.push(door1);

        // Amber warning stripes flanking both Blast Doors.
        for by in [base_y, 12.0] {
            for sx in [-1.0f32, 1.0] {
                self.solids.push(Solid {
                    part: Part::Inside(k),
                    ..Solid::from_min_max(
                        Vec3::new(center.x + sx * (door_hw + 0.15) - 0.12, by, north_z + 0.6),
                        Vec3::new(center.x + sx * (door_hw + 0.15) + 0.12, by + door_h, north_z + 0.8),
                        Surface::NeonAmber,
                        Role::Decor,
                    )
                });
            }
        }

        // Soaring glowing amber **Reactor Core** chamber at the heart of the hall!
        self.solids.push(Solid {
            part: Part::Inside(k),
            ..Solid::cylinder(Vec3::new(center.x, hall_roof * 0.5, center.y), 2.35, hall_roof * 0.48, Surface::NeonAmber, Role::Building)
        });
        for ry in [5.5f32, 12.0, 18.5, 25.0, 31.0] {
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::cylinder(Vec3::new(center.x, ry, center.y), 3.65, 0.55, Surface::Concrete, Role::Decor).tinted(0.45)
            });
        }
        // Reactor containment pillars framing the chamber.
        for (px, pz) in [(-4.8f32, -4.8f32), (4.8, -4.8), (-4.8, 4.8), (4.8, 4.8)] {
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(
                    Vec3::new(center.x + px - 0.55, base_y, center.y + pz - 0.55),
                    Vec3::new(center.x + px + 0.55, hall_roof - 0.8, center.y + pz + 0.55),
                    Surface::Concrete,
                    Role::Building,
                ).tinted(0.48)
            });
        }

        // **2 Giant Spinning Wind-Tunnel Updraft Fans (`radius = 4.2 m`)** inside armored shrouds!
        for fx in [center.x - 17.5, center.x + 17.5] {
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::cylinder(Vec3::new(fx, base_y + 0.35, center.y), 4.65, 0.35, Surface::Concrete, Role::Prop).tinted(0.50)
            });
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::cylinder(Vec3::new(fx, base_y + 0.72, center.y), 4.35, 0.10, Surface::NeonAmber, Role::Decor)
            });
            self.fans.push(Fan { pos: Vec3::new(fx, base_y + 1.15, center.y), radius: 4.2, updraft: true });
        }

        // Elevated industrial steel catwalk decks (`y = 12.0` & `y = 22.0`).
        for cy in [12.0f32, 22.0] {
            // North catwalk spanning across Blast Door 1.
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(lo.x + 1.4, cy - 0.35, lo.y + 1.4), Vec3::new(hi.x - 1.4, cy, lo.y + 10.5), Surface::Concrete, Role::Building).tinted(0.56)
            });
            // West & East catwalk overlooks flanking the Reactor Core.
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(lo.x + 1.4, cy - 0.35, lo.y + 10.5), Vec3::new(lo.x + 9.0, cy, hi.y - 1.4), Surface::Concrete, Role::Building).tinted(0.56)
            });
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(hi.x - 9.0, cy - 0.35, lo.y + 10.5), Vec3::new(hi.x - 1.4, cy, hi.y - 1.4), Surface::Concrete, Role::Building).tinted(0.56)
            });
            // Warm amber catwalk fascia strips for unmistakable industrial silhouette.
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(lo.x + 9.0, cy - 0.25, lo.y + 10.3), Vec3::new(hi.x - 9.0, cy + 0.08, lo.y + 10.6), Surface::NeonAmber, Role::Decor)
            });
        }

        // Industrial crawl vents (`Surface::Duct`, `1.18 m` clearance under duct roof!).
        for side_x in [lo.x + 5.2, hi.x - 5.2] {
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(side_x - 1.6, 12.0 + 1.18, center.y - 6.0), Vec3::new(side_x + 1.6, 12.0 + 2.3, center.y + 6.0), Surface::Duct, Role::Prop)
            });
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(side_x - 1.75, 12.0, center.y - 6.0), Vec3::new(side_x - 1.55, 12.0 + 2.3, center.y + 6.0), Surface::Duct, Role::Prop)
            });
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(side_x + 1.55, 12.0, center.y - 6.0), Vec3::new(side_x + 1.75, 12.0 + 2.3, center.y + 6.0), Surface::Duct, Role::Prop)
            });
        }

        // **2 Interactive Red Levers (`Lever`)** opening the 2 armored Foundry Blast Doors!
        // Lever 0 stands right in the main hall facing the player entering South portal.
        self.levers.push(Lever {
            pos: Vec3::new(center.x + 9.2, base_y, center.y + 17.5),
            normal: Vec3::NEG_X,
            door: door0,
        });
        // Lever 1 stands on the `y = 12.0` North catwalk right beside Blast Door 1.
        self.levers.push(Lever {
            pos: Vec3::new(center.x + 6.2, 12.0, lo.y + 6.5),
            normal: Vec3::Z,
            door: door1,
        });

        // Elevated glass atrium skylight strip on Foundry ceiling for crisp architectural bounce light.
        self.solids.push(Solid {
            part: Part::Inside(k),
            ..Solid::from_min_max(Vec3::new(center.x - 24.0, hall_roof - 0.9, center.y - 16.0), Vec3::new(center.x + 24.0, hall_roof - 0.72, center.y - 11.0), Surface::Lamp, Role::Decor).tinted(0.18)
        });
        self.solids.push(Solid {
            part: Part::Inside(k),
            ..Solid::from_min_max(Vec3::new(center.x - 24.0, hall_roof - 0.9, center.y + 11.0), Vec3::new(center.x + 24.0, hall_roof - 0.72, center.y + 16.0), Surface::Lamp, Role::Decor).tinted(0.18)
        });
        // Warm amber industrial ceiling lamps & wall sconces (`cool = 0.12`).
        for (gx, gz) in [(-18.0f32, -18.0f32), (18.0, -18.0), (-18.0, 18.0), (18.0, 18.0), (0.0, 22.0), (0.0, -22.0)] {
            let lx = center.x + gx;
            let lz = center.y + gz;
            let ly = 10.6;
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(lx - 2.6, ly, lz - 0.28), Vec3::new(lx + 2.6, ly + 0.14, lz + 0.28), Surface::Lamp, Role::Decor).tinted(0.15)
            });
            lamps.push(Lamp { pos: Vec3::new(lx, ly - 0.3, lz), cool: 0.12, reach: 28.0 });
        }
        for (lx, ly, lz) in [(center.x, 18.0, center.y + 8.0), (center.x, 18.0, center.y - 8.0), (center.x + 12.0, 28.0, center.y), (center.x - 12.0, 28.0, center.y)] {
            self.solids.push(Solid {
                part: Part::Inside(k),
                ..Solid::from_min_max(Vec3::new(lx - 2.2, ly, lz - 0.26), Vec3::new(lx + 2.2, ly + 0.14, lz + 0.26), Surface::Lamp, Role::Decor).tinted(0.15)
            });
            lamps.push(Lamp { pos: Vec3::new(lx, ly - 0.3, lz), cool: 0.12, reach: 30.0 });
        }

        // Massive `FOUNDRY` billboards on the industrial facade.
        self.vera_billboard(Vec3::new(center.x - 18.0, 22.0, hi.y + 0.35), Vec3::Z, 10.5, 4.4, 15);
        self.vera_billboard(Vec3::new(center.x + 18.0, 22.0, hi.y + 0.35), Vec3::Z, 10.5, 4.4, 15);

        self.interiors.push(Interior {
            building: b_hall,
            hull,
            min: Vec3::new(lo.x, base_y, lo.y),
            max: Vec3::new(hi.x, hall_roof, hi.y),
            floors: vec![(base_y, Rooms::Lobby), (12.0, Rooms::Arcade)],
            lamps,
            entries,
            panes: Vec::new(),
            shaft: center,
            atrium: None,
            routes: Vec::new(),
            joined: None,
        });

        // Stacked dark-steel & warm-amber industrial mega-tower tiers rising from `34 m` to `304 m`!
        let specs: [(f32, f32, f32); 5] = [
            (28.0, 34.0, 92.0),
            (22.5, 92.0, 152.0),
            (17.5, 152.0, 212.0),
            (13.0, 212.0, 262.0),
            (9.5, 262.0, 304.0),
        ];
        let mut prev_b = b_hall;
        for (i, (h, y0, y1)) in specs.into_iter().enumerate() {
            self.box_tinted(
                Vec3::new(center.x - h, y0 - 0.2, center.y - h),
                Vec3::new(center.x + h, y1 - 0.5, center.y + h),
                if i % 2 == 0 { Surface::FacadeFrame } else { Surface::Metal },
                Role::Building,
                0.24,
            );
            self.box_tinted(
                Vec3::new(center.x - h - 0.24, y1 - 0.5, center.y - h - 0.24),
                Vec3::new(center.x + h + 0.24, y1, center.y + h + 0.24),
                Surface::Metal,
                Role::Building,
                0.32,
            );
            // Warm amber corner girders!
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    self.box_mm(
                        Vec3::new(center.x + sx * h - 0.30, y0, center.y + sz * h - 0.30),
                        Vec3::new(center.x + sx * h + 0.30, y1, center.y + sz * h + 0.30),
                        Surface::NeonAmber,
                        Role::Decor,
                    );
                }
            }
            let b_tier = self.register_building((-3, -9), District::Construction, center - Vec2::splat(h), center + Vec2::splat(h), y1);
            if i == 0 {
                // Exterior ground -> hall_roof (`34 m`) truss on East face (clear of South portal & North blast door).
                let e_low = Vec3::new(hi.x + 0.05, 0.20, center.y);
                self.add_truss(e_low, hall_roof - 0.20 + 0.15, Vec3::X, 0.65, false);
                let e_hi = Vec3::new(center.x + h + 0.05, hall_roof, center.y);
                self.add_truss(e_hi, y1 - hall_roof + 0.15, Vec3::X, 0.62, true);
            } else {
                let e_hi = Vec3::new(center.x + h + 0.05, y0, center.y);
                self.add_truss(e_hi, y1 - y0 + 0.15, Vec3::X, 0.60, i % 2 == 1);
            }
            prev_b = b_tier;
        }
        // Soaring glowing amber Reactor Exhaust Vent Stack above `304 m` summit (`322 m`).
        self.solids.push(Solid::cylinder(Vec3::new(center.x, 313.0, center.y), 3.4, 9.0, Surface::Metal, Role::Decor).tinted(0.22));
        self.solids.push(Solid::cylinder(Vec3::new(center.x, 322.2, center.y), 3.6, 0.6, Surface::NeonAmber, Role::Decor));

        // Bot-verified **The Foundry Ascent** vertical truss climb (`0.20 -> 304 m`)!
        let foundry_path = vec![
            Waypoint::new(Vec3::new(hi.x + 4.0, 0.20, center.y), Leg::Run),
            Waypoint::new(Vec3::new(hi.x + 0.85, 0.20, center.y), Leg::Run),
            Waypoint::new(Vec3::new(center.x + 28.0 + 1.8, 34.0, center.y), Leg::Truss),
            Waypoint::new(Vec3::new(center.x + 28.0 + 0.85, 34.0, center.y), Leg::Run),
            Waypoint::new(Vec3::new(center.x + 22.5 + 1.8, 92.0, center.y), Leg::Truss),
            Waypoint::new(Vec3::new(center.x + 22.5 + 0.85, 92.0, center.y), Leg::Run),
            Waypoint::new(Vec3::new(center.x + 17.5 + 1.8, 152.0, center.y), Leg::Truss),
            Waypoint::new(Vec3::new(center.x + 17.5 + 0.85, 152.0, center.y), Leg::Run),
            Waypoint::new(Vec3::new(center.x + 13.0 + 1.8, 212.0, center.y), Leg::Truss),
            Waypoint::new(Vec3::new(center.x + 13.0 + 0.85, 212.0, center.y), Leg::Run),
            Waypoint::new(Vec3::new(center.x + 9.5 + 1.8, 262.0, center.y), Leg::Truss),
            Waypoint::new(Vec3::new(center.x + 9.5 + 0.85, 262.0, center.y), Leg::Run),
            Waypoint::new(Vec3::new(center.x + 5.8, 304.0, center.y), Leg::Truss),
        ];
        let foundry_gates = vec![
            Vec3::new(hi.x + 3.2, 0.20, center.y),
            Vec3::new(center.x + 30.0, 34.0, center.y),
            Vec3::new(center.x + 20.0, 152.0, center.y),
            Vec3::new(center.x + 5.8, 304.0, center.y),
        ];
        self.add_link(LinkKind::Climb, b_hall, prev_b, foundry_path.clone());
        self.add_course(
            "The Foundry Ascent",
            "Tier 4 Master: Enter the amber Reactor Core hall, pull red levers, ride wind fans & climb to 304 m",
            Level::Master,
            Kit::None,
            District::Construction,
            foundry_gates,
            foundry_path,
        );
    }

    /// Sleek elevated glass Monorail Station platform flanking a guideway.
    fn monorail_station(&mut self, center: Vec3, along_x: bool) {
        let half = if along_x { Vec3::new(22.0, 0.35, 4.2) } else { Vec3::new(4.2, 0.35, 22.0) };
        let side = if along_x { Vec3::Z } else { Vec3::X };
        let platform = center + side * 6.4 + Vec3::Y * 2.55;
        self.solids.push(Solid::block(platform, half, Surface::Marble, Role::Route).tinted(0.68));
        self.solids.push(
            Solid::block(platform + Vec3::Y * 3.8, Vec3::new(half.x * 0.85, 0.16, half.z * 0.85), Surface::White, Role::Decor)
                .tinted(0.98),
        );
        self.solids.push(
            Solid::block(platform + side * (half.z - 0.15) + Vec3::Y * 1.9, Vec3::new(if along_x { half.x * 0.85 } else { 0.06 }, 1.9, if along_x { 0.06 } else { half.z * 0.85 }), Surface::Pane, Role::Prop),
        );
        let warn_h = if along_x { Vec3::new(half.x, 0.04, 0.25) } else { Vec3::new(0.25, 0.04, half.z) };
        self.solids.push(
            Solid::block(platform - side * (half.z - 0.3) + Vec3::Y * 0.37, warn_h, Surface::RunnerRed, Role::Decor),
        );
    }

    /// 4 multi-level elevated Monorail viaducts spanning `-1040..+1040` with 12 lethal, roof-rideable
    /// articulated 3-car trains slicing between packed Vera glass canyons.
    fn build_monorail(&mut self) {
        let lines: [(Vec3, Vec3, f32); 4] = [
            (Vec3::new(-1040.0, 34.0, 215.0), Vec3::new(1040.0, 34.0, 215.0), 34.0),
            (Vec3::new(-1040.0, 44.0, -250.0), Vec3::new(1040.0, 44.0, -250.0), 38.0),
            (Vec3::new(-250.0, 38.0, -1040.0), Vec3::new(-250.0, 38.0, 1040.0), 36.0),
            (Vec3::new(250.0, 48.0, -1040.0), Vec3::new(250.0, 48.0, 1040.0), 40.0),
        ];
        for (idx, (a, b, speed)) in lines.into_iter().enumerate() {
            let d = b - a;
            let len = d.length();
            let dir = d / len;
            let along_x = dir.x.abs() > 0.5;
            let mid = (a + b) * 0.5;
            let half = if along_x { Vec3::new(len * 0.5, 0.55, 2.3) } else { Vec3::new(2.3, 0.55, len * 0.5) };
            self.solids.push(Solid::block(mid - Vec3::Y * 0.55, half, Surface::White, Role::Route).tinted(0.96));
            let side = if along_x { Vec3::Z } else { Vec3::X };
            let rail_h = if along_x { Vec3::new(len * 0.5, 0.08, 0.14) } else { Vec3::new(0.14, 0.08, len * 0.5) };
            for s in [-1.85f32, 1.85] {
                self.solids.push(Solid::block(mid + side * s + Vec3::Y * 0.05, rail_h, Surface::NeonCyan, Role::Decor));
            }
            let piers = (len / 130.0) as i32;
            for k in 0..=piers {
                let p = a.lerp(b, k as f32 / piers as f32);
                self.box_tinted(
                    Vec3::new(p.x - 1.15, 0.0, p.z - 1.15),
                    Vec3::new(p.x + 1.15, p.y - 1.0, p.z + 1.15),
                    Surface::White,
                    Role::Building,
                    0.96,
                );
            }
            for frac in [0.34f32, 0.66] {
                self.monorail_station(a.lerp(b, frac), along_x);
            }
            for t in 0..3 {
                self.trams.push(MagTram {
                    a: a + Vec3::Y * 0.25,
                    b: b + Vec3::Y * 0.25,
                    speed,
                    phase: (t as f32 / 3.0 + idx as f32 * 0.17).fract(),
                });
            }
        }
    }

    /// Soaring 308 m+ **Helios Apex Spire** at `(0, 0)` with tight terraced apron (`±64 m`),
    /// safe turquoise reflecting pools (`WaterPool`), and zero dead barren plaza!
    fn build_apex_spire(&mut self) -> Vec<usize> {
        let mut tiers = Vec::new();
        self.box_tinted(Vec3::new(-68.0, -0.4, -68.0), Vec3::new(68.0, 0.35, 68.0), Surface::Marble, Role::Ground, 0.68);
        // Tight turquoise reflecting pools flanking the Spire base (safe fall-damage zones!).
        self.rooftop_pool(Vec2::new(-54.0, 0.0), Vec2::new(7.5, 22.0), 0.35);
        self.rooftop_pool(Vec2::new(54.0, 0.0), Vec2::new(7.5, 22.0), 0.35);
        for (tx, tz) in [(-54.0f32, 34.0f32), (54.0, 34.0), (-54.0, -34.0), (54.0, -34.0)] {
            self.sky_garden(Vec2::new(tx, tz), Vec2::new(5.5, 5.5), 0.35, true);
        }
        let specs: [(f32, f32, bool); 7] = [
            (44.0, 30.0, false),
            (36.0, 64.0, true),
            (29.0, 104.0, false),
            (23.0, 148.0, true),
            (17.5, 196.0, false),
            (12.5, 250.0, true),
            (8.5, 308.0, false),
        ];
        let mut prev_y = 0.0f32;
        for (i, (h, top, glass)) in specs.into_iter().enumerate() {
            let surf = if glass { Surface::FacadeGlass } else { Surface::White };
            self.box_tinted(
                Vec3::new(-h, prev_y - 0.2, -h),
                Vec3::new(h, top - 0.5, h),
                surf,
                Role::Building,
                if glass { 0.14 } else { 0.98 },
            );
            self.box_tinted(
                Vec3::new(-h - 0.26, top - 0.5, -h - 0.26),
                Vec3::new(h + 0.26, top, h + 0.26),
                Surface::White,
                Role::Building,
                0.98,
            );
            for sx in [-1.0f32, 1.0] {
                for sz in [-1.0f32, 1.0] {
                    self.box_tinted(
                        Vec3::new(sx * h - 0.28, prev_y, sz * h - 0.28),
                        Vec3::new(sx * h + 0.28, top, sz * h + 0.28),
                        if i % 2 == 1 { Surface::NeonAmber } else { Surface::Metal },
                        Role::Decor,
                        0.75,
                    );
                }
            }
            tiers.push(self.register_building((0, 0), District::Spire, Vec2::splat(-h), Vec2::splat(h), top));
            prev_y = top;
        }
        self.sky_garden(Vec2::ZERO, Vec2::splat(3.5), 308.0, true);
        self.solids.push(Solid::cylinder(Vec3::new(0.0, 321.5, 0.0), 0.36, 13.5, Surface::White, Role::Decor));
        self.solids.push(Solid::cylinder(Vec3::new(0.0, 336.0, 0.0), 0.16, 1.5, Surface::NeonAmber, Role::Decor));
        tiers
    }

    /// Build all core bot-verified courses plus the 6 iconic *City of Vera* landmarks.
    fn build_hero_routes(&mut self, apex_tiers: &[usize]) {
        // --- 1. SKYLINE HUB / CRYSTAL PLAZA (Starter) ---
        let z0 = self.sculpted_tower((8, 12), District::Starter, Vec2::new(-32.0, 340.0), Vec2::new(14.0, 14.0), 22.0, false, 0.0, &mut self.rng(1, 1, 701));
        let z1 = self.sculpted_tower((9, 12), District::Starter, Vec2::new(4.0, 340.0), Vec2::new(14.0, 14.0), 22.0, true, 0.0, &mut self.rng(1, 2, 701));
        let z2 = self.sculpted_tower((9, 12), District::Starter, Vec2::new(40.0, 340.0), Vec2::new(14.0, 14.0), 23.0, false, 0.0, &mut self.rng(1, 3, 701));
        let z3 = self.sculpted_tower((9, 11), District::Starter, Vec2::new(40.0, 304.0), Vec2::new(14.0, 14.0), 23.0, true, 0.0, &mut self.rng(1, 4, 701));
        let z4 = self.sculpted_tower((8, 11), District::Starter, Vec2::new(4.0, 304.0), Vec2::new(14.0, 14.0), 24.0, false, 0.0, &mut self.rng(1, 5, 701));
        // Courtyard lush gardens, turquoise rooftop pools, jump boards, Vera billboards!
        self.sky_garden(Vec2::new(-32.0, 349.0), Vec2::new(5.2, 3.0), 22.0, true);
        self.rooftop_pool(Vec2::new(4.0, 349.5), Vec2::new(5.4, 2.8), 22.0);
        self.rooftop_pool(Vec2::new(4.0, 294.5), Vec2::new(5.4, 2.8), 24.0);
        self.sky_garden(Vec2::new(40.0, 349.0), Vec2::new(5.0, 3.0), 23.0, true);
        self.updraft_fan(Vec2::new(-32.0, 329.5), 22.0, 1.85);
        self.runner_jump_board(Vec3::new(-18.6, 22.0, 340.0), Vec3::X);
        self.vault_rail(Vec3::new(4.0, 22.0, 340.0), Vec3::Z, 3.5);
        self.runner_jump_board(Vec3::new(17.4, 22.0, 340.0), Vec3::X);
        self.glass_skybridge(Vec3::new(40.0, 23.0, 326.0), Vec3::new(40.0, 23.0, 318.0), 2.4);
        self.runner_jump_board(Vec3::new(26.6, 23.0, 304.0), Vec3::NEG_X);
        self.add_cantilever_swing_bar(Vec3::new(-14.0, 26.5, 304.0), Vec3::Z, 2.8, Vec3::X, 4.8, 24.0);
        self.vera_billboard(Vec3::new(-14.0, 25.0, 325.0), Vec3::Z, 6.2, 2.6, 8);
        self.vera_billboard(Vec3::new(40.0, 18.0, 354.3), Vec3::Z, 7.2, 3.2, 9);
        self.add_truss(Vec3::new(-32.0, 0.2, 354.15), 22.2, Vec3::Z, 0.56, false);

        let zephyr_path = vec![
            Waypoint::new(Vec3::new(-40.0, 22.0, 340.0), Leg::Run),
            Waypoint::new(Vec3::new(-20.0, 22.0, 340.0), Leg::Run),
            Waypoint::new(Vec3::new(-6.0, 22.0, 340.0), Leg::Jump),
            Waypoint::new(Vec3::new(16.0, 22.0, 340.0), Leg::Run),
            Waypoint::new(Vec3::new(30.0, 23.0, 340.0), Leg::Jump),
            Waypoint::new(Vec3::new(40.0, 23.0, 340.0), Leg::Run),
            Waypoint::new(Vec3::new(40.0, 23.0, 304.0), Leg::Run),
            Waypoint::new(Vec3::new(28.0, 23.0, 304.0), Leg::Run),
            Waypoint::new(Vec3::new(12.0, 24.0, 304.0), Leg::Jump),
            Waypoint::new(Vec3::new(2.0, 24.0, 304.0), Leg::Run),
        ];
        let zephyr_gates = vec![
            Vec3::new(-30.0, 22.0, 340.0),
            Vec3::new(10.0, 22.0, 340.0),
            Vec3::new(40.0, 23.0, 340.0),
            Vec3::new(40.0, 23.0, 304.0),
            Vec3::new(2.0, 24.0, 304.0),
        ];
        self.add_link(LinkKind::Jump, z0, z1, zephyr_path[1..=2].to_vec());
        self.add_link(LinkKind::Jump, z1, z2, zephyr_path[3..=4].to_vec());
        self.add_link(LinkKind::Bridge, z2, z3, zephyr_path[5..=6].to_vec());
        self.add_link(LinkKind::Jump, z3, z4, zephyr_path[7..=8].to_vec());
        self.add_course("Skyline Heights Flow", "Crystal Plaza: terraced white roofs, turquoise pools, Vera billboards & glass skybridge", Level::Novice, Kit::None, District::Starter, zephyr_gates, zephyr_path);

        // Flanking Crystal Plaza terrace pavilion (east of Glass Atrium Rush, zero empty space at z=240).
        let _cp_east = self.sculpted_tower((9, 10), District::Starter, Vec2::new(26.0, 248.0), Vec2::new(16.0, 14.0), 26.0, true, 0.0, &mut self.rng(2, 9, 702));
        // Compact white-and-glass terrace pavilions hugging the Helios Apex Spire corners (clear of all 4 cardinal trusses!).
        for (i, (sx, sz)) in [(-1.0f32, -1.0f32), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)].into_iter().enumerate() {
            let pc = Vec2::new(sx * 72.0, sz * 72.0);
            self.sculpted_tower((sx as i32, sz as i32), District::Spire, pc, Vec2::new(13.0, 13.0), 20.0 + (i as f32) * 4.0, i % 2 == 0, 0.0, &mut self.rng(sx as i64, sz as i64, 712));
        }
        // Pack low-to-mid canyon towers snug against the North edge of the `z = 215` monorail viaduct (z = 185, clear of gz=3 at <=169 and rail at 201.5!).
        for x in [-200.0f32, -150.0, -100.0, -50.0, 0.0, 50.0, 100.0, 150.0, 200.0] {
            let mut r = self.rng(x as i64, 185, 715);
            let h = Vec2::new(18.0, 14.5);
            let roof = r.range(24.0, 48.0);
            self.sculpted_tower((x as i32 / 50, 4), District::Downtown, Vec2::new(x, 185.0), h, roof, r.chance(0.55), 0.0, &mut r);
            if r.chance(0.45) {
                self.dress_rooftop(Vec2::new(x, 185.0), h, roof, &mut r);
            }
        }
        // --- 2. GLASS ATRIUM RUSH (Novice — Starter) ---
        let a_in = self.glass_atrium_building((8, 11), District::Starter, Vec2::new(-32.0, 286.0), Vec2::new(14.0, 14.0), 0.48, 22.0);
        let a_out = self.sculpted_tower((8, 10), District::Starter, Vec2::new(-32.0, 248.0), Vec2::new(14.0, 14.0), 18.0, true, 0.0, &mut self.rng(2, 1, 702));
        let _a_south = self.glass_atrium_building((8, 12), District::Starter, Vec2::new(-32.0, 378.0), Vec2::new(14.0, 13.0), 0.48, 22.0);
        self.glass_skybridge(Vec3::new(-32.0, 22.0, 326.0), Vec3::new(-32.0, 22.0, 300.0), 2.8);
        self.glass_skybridge(Vec3::new(-32.0, 0.48, 272.0), Vec3::new(-32.0, 0.48, 262.0), 2.8);
        self.add_truss(Vec3::new(-32.0, 0.20, 262.05), 18.15, Vec3::Z, 0.62, false);
        let atrium_path = vec![
            Waypoint::new(Vec3::new(-32.0, 0.48, 305.0), Leg::Run),
            Waypoint::new(Vec3::new(-32.0, 0.48, 286.0), Leg::Run),
            Waypoint::new(Vec3::new(-32.0, 0.48, 266.0), Leg::Run),
            Waypoint::new(Vec3::new(-32.0, 0.48, 262.85), Leg::Run),
            Waypoint::new(Vec3::new(-32.0, 18.0, 254.0), Leg::Truss),
            Waypoint::new(Vec3::new(-32.0, 18.0, 244.0), Leg::Run),
        ];
        let atrium_gates = vec![
            Vec3::new(-32.0, 0.48, 302.0),
            Vec3::new(-32.0, 0.48, 286.0),
            Vec3::new(-32.0, 0.48, 266.0),
            Vec3::new(-32.0, 18.0, 244.0),
        ];
        self.add_link(LinkKind::Climb, a_in, a_out, atrium_path[2..=4].to_vec());
        self.add_course("Glass Atrium Rush", "Run through sunlit terrazzo atrium doors and climb the steel Truss onto the transit deck", Level::Novice, Kit::None, District::Starter, atrium_gates, atrium_path);

        // --- 3. TRUSS TOWER CLIMB (Novice — Omni Transit Hub) ---
        let tr0 = self.sculpted_tower((-4, 5), District::Industrial, Vec2::new(-440.0, 460.0), Vec2::new(14.0, 14.0), 16.0, false, 0.0, &mut self.rng(3, 9, 703));
        let tr1 = self.sculpted_tower((-4, 4), District::Industrial, Vec2::new(-440.0, 424.0), Vec2::new(14.0, 14.0), 28.0, true, 0.0, &mut self.rng(3, 10, 703));
        let tr2 = self.sculpted_tower((-4, 4), District::Industrial, Vec2::new(-440.0, 388.0), Vec2::new(14.0, 14.0), 40.0, false, 0.0, &mut self.rng(3, 11, 703));
        self.add_truss(Vec3::new(-440.0, 16.0, 438.05), 12.1, Vec3::Z, 0.62, false);
        self.add_truss(Vec3::new(-440.0, 28.0, 402.05), 12.1, Vec3::Z, 0.56, true);
        self.glass_skybridge(Vec3::new(-440.0, 16.0, 446.0), Vec3::new(-440.0, 16.0, 438.2), 2.5);
        self.glass_skybridge(Vec3::new(-440.0, 28.0, 410.0), Vec3::new(-440.0, 28.0, 402.2), 2.5);
        self.vera_billboard(Vec3::new(-425.7, 22.0, 424.0), Vec3::X, 8.0, 3.4, 11);
        let truss_path = vec![
            Waypoint::new(Vec3::new(-440.0, 16.0, 456.0), Leg::Run),
            Waypoint::new(Vec3::new(-440.0, 16.0, 440.0), Leg::Run),
            Waypoint::new(Vec3::new(-440.0, 28.0, 436.0), Leg::Truss),
            Waypoint::new(Vec3::new(-440.0, 28.0, 404.0), Leg::Run),
            Waypoint::new(Vec3::new(-440.0, 40.0, 400.0), Leg::Truss),
            Waypoint::new(Vec3::new(-440.0, 40.0, 382.0), Leg::Run),
        ];
        let truss_gates = vec![
            Vec3::new(-440.0, 16.0, 450.0),
            Vec3::new(-440.0, 28.0, 432.0),
            Vec3::new(-440.0, 40.0, 396.0),
            Vec3::new(-440.0, 40.0, 382.0),
        ];
        self.add_link(LinkKind::Climb, tr0, tr1, truss_path[1..=2].to_vec());
        self.add_link(LinkKind::Climb, tr1, tr2, truss_path[3..=4].to_vec());
        self.add_course("Truss Tower Climb", "Ascend industrial steel lattice trusses and yellow vertical pipes above Omni Transit Hub", Level::Novice, Kit::None, District::Industrial, truss_gates, truss_path);

        // --- 4. SWING CANYON (Intermediate — Glass Spire Core) ---
        let s0 = self.sculpted_tower((11, 9), District::Downtown, Vec2::new(305.0, 40.0), Vec2::new(15.0, 14.0), 48.0, true, 0.0, &mut self.rng(3, 1, 703));
        let s1 = self.sculpted_tower((11, 8), District::Downtown, Vec2::new(305.0, -4.0), Vec2::new(15.0, 14.0), 48.0, false, 0.0, &mut self.rng(3, 2, 703));
        let s2 = self.sculpted_tower((11, 8), District::Downtown, Vec2::new(305.0, -48.0), Vec2::new(15.0, 14.0), 48.0, true, 0.0, &mut self.rng(3, 3, 703));
        let s3 = self.sculpted_tower((11, 7), District::Downtown, Vec2::new(305.0, -92.0), Vec2::new(15.0, 14.0), 48.0, false, 0.0, &mut self.rng(3, 4, 703));
        for z_bar in [18.0f32, -26.0, -70.0] {
            self.runner_jump_board(Vec3::new(305.0, 48.0, z_bar + 8.6), Vec3::NEG_Z);
            self.add_cantilever_swing_bar(Vec3::new(305.0, 51.0, z_bar + 3.0), Vec3::X, 3.4, Vec3::Z, 5.8, 48.0);
        }
        self.vera_billboard(Vec3::new(289.7, 36.0, -4.0), Vec3::NEG_X, 9.0, 3.8, 13);
        let swing_path = vec![
            Waypoint::new(Vec3::new(305.0, 48.0, 48.0), Leg::Run),
            Waypoint::new(Vec3::new(305.0, 48.0, 28.0), Leg::Run),
            Waypoint::new(Vec3::new(305.0, 48.0, 6.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(305.0, 48.0, -16.0), Leg::Run),
            Waypoint::new(Vec3::new(305.0, 48.0, -38.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(305.0, 48.0, -60.0), Leg::Run),
            Waypoint::new(Vec3::new(305.0, 48.0, -82.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(305.0, 48.0, -98.0), Leg::Run),
        ];
        let swing_gates = vec![
            Vec3::new(305.0, 48.0, 38.0),
            Vec3::new(305.0, 48.0, -4.0),
            Vec3::new(305.0, 48.0, -48.0),
            Vec3::new(305.0, 48.0, -98.0),
        ];
        self.add_link(LinkKind::Jump, s0, s1, swing_path[1..=2].to_vec());
        self.add_link(LinkKind::Jump, s1, s2, swing_path[3..=4].to_vec());
        self.add_link(LinkKind::Jump, s2, s3, swing_path[5..=6].to_vec());
        self.add_course("Swing Canyon", "Chain crimson horizontal Swing Bars across gleaming cerulean glass tower canyons", Level::Intermediate, Kit::None, District::Downtown, swing_gates, swing_path);

        // --- 5. FRAGMENT SECTOR / BILLBOARD CANYON RUN (Intermediate — Midtown) ---
        let p0 = self.sculpted_tower((14, 9), District::Midtown, Vec2::new(560.0, 60.0), Vec2::new(14.0, 14.0), 36.0, false, 0.0, &mut self.rng(4, 1, 704));
        let p1 = self.sculpted_tower((14, 9), District::Midtown, Vec2::new(560.0, 20.0), Vec2::new(14.0, 14.0), 36.0, true, 0.0, &mut self.rng(4, 2, 704));
        let p2 = self.sculpted_tower((14, 8), District::Midtown, Vec2::new(560.0, -20.0), Vec2::new(14.0, 14.0), 36.0, false, 0.0, &mut self.rng(4, 3, 704));
        let p3 = self.sculpted_tower((14, 8), District::Midtown, Vec2::new(560.0, -60.0), Vec2::new(14.0, 14.0), 36.0, true, 0.0, &mut self.rng(4, 4, 704));
        self.vera_billboard(Vec3::new(561.7, 38.2, 40.0), Vec3::NEG_X, 9.5, 2.8, 10);
        self.vera_billboard(Vec3::new(558.3, 38.2, 0.0), Vec3::X, 9.5, 2.8, 14);
        self.vera_billboard(Vec3::new(561.7, 38.2, -40.0), Vec3::NEG_X, 9.5, 2.8, 8);
        self.slide_gate(Vec3::new(560.0, 36.0, 20.0), Vec3::X, 4.0);
        self.vault_rail(Vec3::new(560.0, 36.0, -20.0), Vec3::X, 4.0);
        // Fragment Sector density: flanking pool, chevron wall & updraft fans.
        self.rooftop_pool(Vec2::new(569.5, 60.0), Vec2::new(3.2, 4.5), 36.0);
        self.updraft_fan(Vec2::new(551.5, -60.0), 36.0, 1.85);
        self.chevron_boost_wall(Vec3::new(551.0, 38.0, 20.0), Vec3::X, 4.5, 2.0);
        let prism_path = vec![
            Waypoint::new(Vec3::new(560.0, 36.0, 68.0), Leg::Run),
            Waypoint::new(Vec3::new(560.95, 36.0, 48.0), Leg::Run),
            Waypoint::new(Vec3::new(560.75, 36.0, 30.0), Leg::Wallrun(1.0)),
            Waypoint::new(Vec3::new(560.0, 36.0, 16.5), Leg::Slide),
            Waypoint::new(Vec3::new(559.05, 36.0, 8.0), Leg::Run),
            Waypoint::new(Vec3::new(559.25, 36.0, -10.0), Leg::Wallrun(-1.0)),
            Waypoint::new(Vec3::new(560.95, 36.0, -32.0), Leg::Run),
            Waypoint::new(Vec3::new(560.75, 36.0, -50.0), Leg::Wallrun(1.0)),
            Waypoint::new(Vec3::new(560.0, 36.0, -66.0), Leg::Run),
        ];
        let prism_gates = vec![
            Vec3::new(560.0, 36.0, 56.0),
            Vec3::new(560.0, 36.0, 20.0),
            Vec3::new(560.0, 36.0, -20.0),
            Vec3::new(560.0, 36.0, -66.0),
        ];
        self.add_link(LinkKind::Wallrun, p0, p1, prism_path[1..=2].to_vec());
        self.add_link(LinkKind::Wallrun, p1, p2, prism_path[4..=5].to_vec());
        self.add_link(LinkKind::Wallrun, p2, p3, prism_path[6..=7].to_vec());
        self.add_course("Billboard Canyon Run", "Fragment Sector: wallrun Vera billboards, chevron boost walls & slide gates", Level::Intermediate, Kit::None, District::Midtown, prism_gates, prism_path);

        // --- 6. OMNI TRANSIT LINE (Advanced — Omni Transit Hub) ---
        let t0 = self.sculpted_tower((5, 8), District::Industrial, Vec2::new(-320.0, -40.0), Vec2::new(15.0, 15.0), 46.0, false, 0.0, &mut self.rng(5, 1, 705));
        let t1 = self.sculpted_tower((5, 7), District::Industrial, Vec2::new(-320.0, -140.0), Vec2::new(15.0, 15.0), 34.0, true, 0.0, &mut self.rng(5, 2, 705));
        let t2 = self.sculpted_tower((5, 6), District::Industrial, Vec2::new(-320.0, -184.0), Vec2::new(15.0, 15.0), 34.0, false, 0.0, &mut self.rng(5, 3, 705));
        let t3 = self.sculpted_tower((5, 5), District::Construction, Vec2::new(-320.0, -240.0), Vec2::new(16.0, 16.0), 50.0, true, 0.0, &mut self.rng(5, 4, 705));
        self.add_zipline(Vec3::new(-320.0, 49.1, -56.0), Vec3::new(-320.0, 37.1, -128.0));
        self.add_cantilever_swing_bar(Vec3::new(-320.0, 37.0, -159.0), Vec3::X, 3.4, Vec3::Z, 4.8, 34.0);
        self.glass_skybridge(Vec3::new(-320.0, 34.0, -198.0), Vec3::new(-320.0, 34.0, -224.0), 2.5);
        self.add_truss(Vec3::new(-320.0, 34.0, -223.95), 16.15, Vec3::Z, 0.56, true);
        let transit_path = vec![
            Waypoint::new(Vec3::new(-320.0, 46.0, -32.0), Leg::Run),
            Waypoint::new(Vec3::new(-320.0, 46.0, -56.0), Leg::Zip),
            Waypoint::new(Vec3::new(-320.0, 34.0, -134.0), Leg::Land),
            Waypoint::new(Vec3::new(-320.0, 34.0, -152.0), Leg::Run),
            Waypoint::new(Vec3::new(-320.0, 34.0, -174.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(-320.0, 34.0, -223.15), Leg::Run),
            Waypoint::new(Vec3::new(-320.0, 50.0, -230.0), Leg::Truss),
            Waypoint::new(Vec3::new(-320.0, 50.0, -248.0), Leg::Run),
        ];
        let transit_gates = vec![
            Vec3::new(-320.0, 46.0, -40.0),
            Vec3::new(-320.0, 34.0, -138.0),
            Vec3::new(-320.0, 34.0, -184.0),
            Vec3::new(-320.0, 50.0, -248.0),
        ];
        self.add_link(LinkKind::Zipline, t0, t1, transit_path[0..=2].to_vec());
        self.add_link(LinkKind::Jump, t1, t2, transit_path[3..=4].to_vec());
        self.add_link(LinkKind::Climb, t2, t3, transit_path[5..=6].to_vec());
        self.add_course("Omni Transit Line", "Ride Mag-Rope ziplines, swing canyon bars and climb vertical pipes above Omni Transit Hub", Level::Advanced, Kit::None, District::Industrial, transit_gates, transit_path);

        // --- 7. HELIOS RESEARCH RUN (Advanced — Helios Research) ---
        let h0 = self.sculpted_tower((2, -5), District::Construction, Vec2::new(80.0, -520.0), Vec2::new(16.0, 15.0), 42.0, false, 0.0, &mut self.rng(7, 1, 707));
        let h1 = self.sculpted_tower((3, -5), District::Construction, Vec2::new(126.0, -520.0), Vec2::new(16.0, 15.0), 42.0, true, 0.0, &mut self.rng(7, 2, 707));
        let h2 = self.sculpted_tower((4, -5), District::Construction, Vec2::new(178.0, -520.0), Vec2::new(16.0, 15.0), 58.0, false, 0.0, &mut self.rng(7, 3, 707));
        let h3 = self.sculpted_tower((5, -5), District::Construction, Vec2::new(236.0, -520.0), Vec2::new(16.0, 15.0), 58.0, true, 0.0, &mut self.rng(7, 4, 707));
        self.glass_skybridge(Vec3::new(96.0, 42.0, -520.0), Vec3::new(110.0, 42.0, -520.0), 2.4);
        self.glass_skybridge(Vec3::new(142.0, 42.0, -520.0), Vec3::new(162.0, 42.0, -520.0), 2.4);
        self.add_truss(Vec3::new(161.95, 42.0, -520.0), 16.15, Vec3::NEG_X, 0.62, false);
        self.add_bridge_arch_swing_bar(Vec3::new(207.0, 61.0, -520.0), Vec3::Z, 3.4, Vec3::X, 14.0, 58.0);
        self.runner_jump_board(Vec3::new(193.0, 58.0, -520.0), Vec3::X);
        let helios_path = vec![
            Waypoint::new(Vec3::new(72.0, 42.0, -520.0), Leg::Run),
            Waypoint::new(Vec3::new(120.0, 42.0, -520.0), Leg::Run),
            Waypoint::new(Vec3::new(161.15, 42.0, -520.0), Leg::Run),
            Waypoint::new(Vec3::new(168.0, 58.0, -520.0), Leg::Truss),
            Waypoint::new(Vec3::new(190.0, 58.0, -520.0), Leg::Run),
            Waypoint::new(Vec3::new(224.0, 58.0, -520.0), Leg::SwingBar),
            Waypoint::new(Vec3::new(244.0, 58.0, -520.0), Leg::Run),
        ];
        let helios_gates = vec![
            Vec3::new(84.0, 42.0, -520.0),
            Vec3::new(126.0, 42.0, -520.0),
            Vec3::new(178.0, 58.0, -520.0),
            Vec3::new(244.0, 58.0, -520.0),
        ];
        self.add_link(LinkKind::Bridge, h0, h1, helios_path[0..=1].to_vec());
        self.add_link(LinkKind::Climb, h1, h2, helios_path[2..=3].to_vec());
        self.add_link(LinkKind::Jump, h2, h3, helios_path[4..=5].to_vec());
        self.add_course("Helios Research Run", "Cross amber-trimmed Helios towers via skybridges, steel trusses and canyon bars", Level::Advanced, Kit::None, District::Construction, helios_gates, helios_path);

        // --- 8. HELIOS APEX ASCENT (Master — 308 m) ---
        let mut apex_path = vec![Waypoint::new(Vec3::new(0.0, 0.35, 62.0), Leg::Run)];
        let mut apex_gates = vec![Vec3::new(0.0, 0.35, 56.0)];
        let tiers: [(Vec3, Vec3, Vec3); 7] = [
            (Vec3::new(0.0, 0.35, 44.05), Vec3::new(0.0, 30.0, 39.5), Vec3::Z),
            (Vec3::new(36.05, 30.0, 0.0), Vec3::new(32.0, 64.0, 0.0), Vec3::X),
            (Vec3::new(0.0, 64.0, -29.05), Vec3::new(0.0, 104.0, -25.0), Vec3::NEG_Z),
            (Vec3::new(-23.05, 104.0, 0.0), Vec3::new(-19.0, 148.0, 0.0), Vec3::NEG_X),
            (Vec3::new(0.0, 148.0, 17.55), Vec3::new(0.0, 196.0, 13.8), Vec3::Z),
            (Vec3::new(12.55, 196.0, 0.0), Vec3::new(9.0, 250.0, 0.0), Vec3::X),
            (Vec3::new(0.0, 250.0, -8.55), Vec3::new(0.0, 308.0, -5.0), Vec3::NEG_Z),
        ];
        for (i, (base, to, normal)) in tiers.into_iter().enumerate() {
            let rise = to.y - base.y;
            self.add_truss(base, rise + 0.15, normal, 0.60, i % 2 == 1);
            if i > 0 {
                let prev = tiers[i - 1].1;
                let corner = Vec3::new(
                    if prev.x.abs() > 1.0 { prev.x } else { base.x },
                    prev.y,
                    if prev.z.abs() > 1.0 { prev.z } else { base.z },
                );
                apex_path.push(Waypoint::new(corner, Leg::Run));
            }
            let approach = base + normal * 0.85;
            apex_path.push(Waypoint::new(approach, Leg::Run));
            apex_path.push(Waypoint::new(to, Leg::Truss));
            apex_gates.push(to);
            if i + 1 < apex_tiers.len() {
                self.add_link(LinkKind::Climb, apex_tiers[i], apex_tiers[i + 1], vec![Waypoint::new(approach, Leg::Run), Waypoint::new(to, Leg::Truss)]);
            }
        }
        apex_path.push(Waypoint::new(Vec3::new(0.0, 308.0, 4.8), Leg::Run));
        apex_gates.push(Vec3::new(0.0, 308.0, 4.8));
        self.add_course("Helios Apex Ascent", "Scale the 308 m Helios Apex Spire using industrial trusses and yellow vertical pipes", Level::Master, Kit::None, District::Spire, apex_gates, apex_path);

        // --- 6 Signature *City of Vera* Landmarks (Tiers 1–4) ---
        // Tier 1: PRK Tech Tower (94 m) + Cascade Terrace Tower (84 m).
        self.build_climb_tower("PRK Tech Tower", "Tier 1 Novice: 94 m sunlit white/blue corporate glass landmark", Level::Novice, District::Starter, Vec2::new(135.0, 345.0), Vec2::new(18.0, 18.0), 94.0, true, 8, false, 901);
        self.build_climb_tower("Cascade Terrace Tower", "Tier 1 Novice: 84 m stepped terrace climb", Level::Novice, District::Starter, Vec2::new(-155.0, 345.0), Vec2::new(18.0, 18.0), 84.0, false, 14, false, 902);
        // Tier 2: Twin interconnected Apollo (152 m) & Crest (164 m) Towers + Omni Transit Spire (148 m).
        self.build_climb_tower("Apollo Tower Ascent", "Tier 2 Intermediate: 152 m twin glass high-rise linked to Crest Tower", Level::Intermediate, District::Midtown, Vec2::new(395.0, 325.0), Vec2::new(19.0, 19.0), 152.0, true, 9, false, 903);
        self.build_climb_tower("Crest Tower Crossing", "Tier 2 Intermediate: 164 m twin tower linked by high skybridge & zipline", Level::Intermediate, District::Midtown, Vec2::new(395.0, 235.0), Vec2::new(19.0, 19.0), 164.0, false, 10, false, 908);
        // Offset skybridge & zipline to West flank (x = 384.0) so Crest Tower's South truss (x = 395.0) stays 100% clear!
        self.glass_skybridge(Vec3::new(384.0, 73.0, 306.0), Vec3::new(384.0, 79.0, 254.0), 2.4);
        self.add_zipline(Vec3::new(384.0, 166.5, 254.0), Vec3::new(384.0, 154.5, 306.0));
        self.build_climb_tower("Omni Transit Spire", "Tier 2 Intermediate: 148 m transit hub vertical ascent", Level::Intermediate, District::Industrial, Vec2::new(-410.0, -355.0), Vec2::new(20.0, 20.0), 148.0, false, 11, false, 904);
        // Tier 3: Polaris Spire (234 m cobalt/cyan!) + Aegis Vault Tower (196 m).
        self.build_climb_tower("Polaris Spire Ascent", "Tier 3 Advanced: 234 m deep-cobalt & illuminated-cyan skyscraper", Level::Advanced, District::Downtown, Vec2::new(165.0, 115.0), Vec2::new(20.0, 20.0), 234.0, true, 13, true, 906);
        self.build_climb_tower("Aegis Vault Tower", "Tier 3 Advanced: 196 m high-altitude steel climb", Level::Advanced, District::Downtown, Vec2::new(380.0, -345.0), Vec2::new(20.0, 20.0), 196.0, true, 12, false, 905);
        // Tier 4: The Foundry (304 m warm amber industrial mega-tower with enterable Reactor Core interior!).
        self.build_foundry();

        // Races & Missions.
        for (c, name) in self.courses.iter().take(2).zip(["Skyline Grand Prix", "Vera Canyon Sprint"]) {
            self.races.push(Course { name, ..c.clone() });
        }
        let m1_path = self.courses[0].path.clone();
        self.missions.push(Mission {
            name: "Vera Runner Delivery",
            blurb: "Carry data across Crystal Plaza terraces without breaking stride",
            kind: MissionKind::Courier,
            level: Level::Novice,
            district: District::Starter,
            rules: MissionRules::default(),
            start: m1_path[0].pos,
            start_yaw: self.courses[0].start_yaw,
            tasks: vec![Task::Reach(m1_path.last().unwrap().pos, "Deliver data packet")],
            path: m1_path,
        });
        let m2_path = self.courses[3].path.clone();
        self.missions.push(Mission {
            name: "Canyon Momentum",
            blurb: "Chain horizontal Swing Bars through Glass Spire Core",
            kind: MissionKind::Flow,
            level: Level::Intermediate,
            district: District::Downtown,
            rules: MissionRules::default(),
            start: m2_path[0].pos,
            start_yaw: self.courses[3].start_yaw,
            tasks: vec![Task::Chain(4)],
            path: m2_path,
        });
        let m3_path = self.courses[6].path.clone();
        self.missions.push(Mission {
            name: "Apex Courier",
            blurb: "Run the Helios Research sky-line before the transfer window closes",
            kind: MissionKind::Courier,
            level: Level::Advanced,
            district: District::Construction,
            rules: MissionRules::default(),
            start: m3_path[0].pos,
            start_yaw: self.courses[6].start_yaw,
            tasks: vec![Task::Reach(m3_path.last().unwrap().pos, "Upload telemetry")],
            path: m3_path,
        });
    }

    fn add_link(&mut self, kind: LinkKind, from: usize, to: usize, path: Vec<Waypoint>) {
        self.links.push(Link { kind, from, to, path });
    }

    #[allow(clippy::too_many_arguments)]
    fn add_course(
        &mut self,
        name: &'static str,
        blurb: &'static str,
        level: Level,
        kit: Kit,
        district: District,
        gates: Vec<Vec3>,
        path: Vec<Waypoint>,
    ) {
        let start_yaw = yaw_of(gates[0] - path[0].pos);
        if !self.spawns.iter().any(|s| s.district == district) {
            self.spawns.push(Spawn { pos: path[0].pos + Vec3::Y * 0.12, yaw: start_yaw, district });
        }
        self.courses.push(Course { name, blurb, level, kit, district, gates, start_yaw, path });
    }

    /// Populate the dense, wall-to-wall **City of Vera**:
    /// - Inner core (`±440 m`): **`50 m` pitch**, `hw/hd = 17.5..20.5 m` -> narrow `9–15 m` vertical alleys!
    /// - Outer ring (`440..960 m`): **`76 m` pitch**, `hw/hd = 24..29.5 m` -> tight `17–28 m` canyons!
    fn populate_skyline(&mut self) {
        let deck = REBORN_HALF_EXTENT + 20.0;
        self.box_tinted(Vec3::new(-deck, -2.0, -deck), Vec3::new(deck, 0.20, deck), Surface::Sidewalk, Role::Ground, 0.86);
        self.box_tinted(Vec3::new(-deck - 1.5, 0.2, -deck), Vec3::new(-deck + 1.2, 1.35, deck), Surface::White, Role::Prop, 0.98);

        let tower_zones: [(Vec2, f32); 8] = [
            (Vec2::new(135.0, 345.0), 24.0),   // PRK Tech Tower
            (Vec2::new(-155.0, 345.0), 24.0),  // Cascade Terrace
            (Vec2::new(395.0, 325.0), 25.0),   // Apollo Tower
            (Vec2::new(395.0, 235.0), 25.0),   // Crest Tower
            (Vec2::new(-410.0, -355.0), 26.0), // Omni Transit Spire
            (Vec2::new(165.0, 115.0), 25.0),   // Polaris Spire
            (Vec2::new(380.0, -345.0), 26.0),  // Aegis Vault
            (Vec2::new(-145.0, -455.0), 42.0), // The Foundry
        ];
        let aabb_reserved = |lo: Vec2, hi: Vec2| -> bool {
            let zones: [(Vec2, Vec2); 8] = [
                (Vec2::new(-64.0, -64.0), Vec2::new(64.0, 64.0)),     // Helios Apex Spire tight apron
                (Vec2::new(-50.0, 232.0), Vec2::new(56.0, 396.0)),    // Crystal Plaza & Atrium Rush
                (Vec2::new(-460.0, 370.0), Vec2::new(-420.0, 478.0)), // Truss Tower Climb
                (Vec2::new(286.0, -110.0), Vec2::new(324.0, 58.0)),   // Swing Canyon
                (Vec2::new(542.0, -80.0), Vec2::new(580.0, 80.0)),    // Fragment Sector
                (Vec2::new(-340.0, -260.0), Vec2::new(-300.0, -20.0)),// Omni Transit Line
                (Vec2::new(62.0, -542.0), Vec2::new(258.0, -498.0)),  // Helios Research Run
                (Vec2::new(-1120.0, -1120.0), Vec2::new(-1030.0, 1120.0)),
            ];
            let hits_zone = zones.iter().any(|(zlo, zhi)| hi.x > zlo.x - 1.5 && lo.x < zhi.x + 1.5 && hi.y > zlo.y - 1.5 && lo.y < zhi.y + 1.5);
            let hits_tower = tower_zones.iter().any(|(c, r)| {
                let cx = c.x.clamp(lo.x, hi.x);
                let cz = c.y.clamp(lo.y, hi.y);
                Vec2::new(cx, cz).distance(*c) < *r + 2.0
            });
            let hits_rail = (lo.y < 228.5 && hi.y > 201.5)
                || (lo.y < -236.5 && hi.y > -263.5)
                || (lo.x < -236.5 && hi.x > -263.5)
                || (lo.x < 263.5 && hi.x > 236.5);
            hits_zone || hits_tower || hits_rail
        };

        let district_of = |p: Vec2| -> District {
            if p.x.abs() < 90.0 && p.y.abs() < 90.0 {
                District::Spire
            } else if p.y > 220.0 && p.x.abs() < 420.0 {
                District::Starter
            } else if p.x > 260.0 && p.y < 180.0 && p.y > -360.0 {
                District::Midtown
            } else if p.y < -360.0 {
                District::Construction
            } else if p.x < -140.0 {
                District::Industrial
            } else {
                District::Downtown
            }
        };

        let mut atrium_count = 0usize;
        // 1. Tight Inner Core (`±440 m`): **`50 m` pitch**, `9–15 m` vertical alleys!
        for gx in -8..=8 {
            for gz in -8..=8 {
                let mut r = self.rng(gx as i64, gz as i64, 888);
                let pos = Vec2::new(gx as f32 * 50.0 + r.range(-1.5, 1.5), gz as f32 * 50.0 + r.range(-1.5, 1.5));
                if pos.abs().max_element() > 430.0 {
                    continue;
                }
                let half = Vec2::new(r.range(17.5, 20.2), r.range(17.5, 20.2));
                if aabb_reserved(pos - half, pos + half) {
                    continue;
                }
                let dist = district_of(pos);
                let roof = match dist {
                    District::Starter => r.range(20.0, 42.0),
                    District::Downtown => r.range(52.0, 145.0),
                    District::Midtown => r.range(36.0, 96.0),
                    District::Construction => r.range(34.0, 110.0),
                    District::Industrial => r.range(26.0, 62.0),
                    District::Spire => continue,
                };
                if atrium_count < 36 && roof <= 46.0 && r.chance(0.42) {
                    let ah = half.min(Vec2::splat(16.0));
                    self.glass_atrium_building((gx, gz), dist, pos, ah, 0.48, roof.min(32.0));
                    self.dress_rooftop(pos, ah, roof.min(32.0), &mut r);
                    atrium_count += 1;
                    continue;
                }
                let glass_heavy = r.chance(match dist { District::Downtown => 0.68, District::Midtown => 0.56, _ => 0.40 });
                let crown = if roof > 48.0 && r.chance(0.32) { r.range(14.0, 38.0) } else { 0.0 };
                self.sculpted_tower((gx, gz), dist, pos, half, roof, glass_heavy, crown, &mut r);
                if crown < 1.0 {
                    self.dress_rooftop(pos, half, roof, &mut r);
                }
                if self.billboards.len() < 64 && r.chance(0.45) {
                    let (out, offset) = match r.below(4) {
                        0 => (Vec3::Z, Vec3::new(0.0, (roof * 0.52).clamp(12.0, 32.0), half.y + 0.3)),
                        1 => (Vec3::NEG_Z, Vec3::new(0.0, (roof * 0.52).clamp(12.0, 32.0), -half.y - 0.3)),
                        2 => (Vec3::X, Vec3::new(half.x + 0.3, (roof * 0.52).clamp(12.0, 32.0), 0.0)),
                        _ => (Vec3::NEG_X, Vec3::new(-half.x - 0.3, (roof * 0.52).clamp(12.0, 32.0), 0.0)),
                    };
                    self.vera_billboard(Vec3::new(pos.x, 0.0, pos.y) + offset, out, 6.8, 3.0, 8 + r.below(8));
                }
                if self.trusses.len() < 90 && roof <= 85.0 && r.chance(0.22) {
                    self.add_truss(Vec3::new(pos.x, 0.2, pos.y + half.y + 0.05), (roof + 0.1).min(52.0), Vec3::Z, 0.54, r.chance(0.4));
                }
                if self.bars.len() < 28 && crown < 1.0 && half.y >= 4.2 && roof <= 72.0 && r.chance(0.18) {
                    self.add_cantilever_swing_bar(Vec3::new(pos.x + half.x + 3.0, roof + 2.6, pos.y), Vec3::Z, 3.0, Vec3::NEG_X, 4.0, roof);
                }
                if self.trees.len() < 160 && r.chance(0.32) {
                    let t_size = r.range(0.9, 1.3);
                    let t_pos = Vec3::new(pos.x - half.x - 2.6, 0.20, pos.y + r.range(-5.0, 5.0));
                    self.solids.push(Solid::cylinder(t_pos + Vec3::Y * (1.35 * t_size), 0.095 * t_size, 1.35 * t_size, Surface::Wood, Role::Prop).tinted(0.35));
                    self.trees.push(Tree { pos: t_pos, size: t_size });
                }
                if r.chance(0.16) {
                    self.anchors.push(Vec3::new(pos.x + half.x + 5.0, roof + 7.5, pos.y));
                }
            }
        }

        // 2. Dense Outer Ring (`440..960 m`): **`76 m` pitch**, `17–28 m` canyons!
        for gx in -13..=13 {
            for gz in -13..=13 {
                let mut r = self.rng(gx as i64, gz as i64, 999);
                let pos = Vec2::new(gx as f32 * 76.0 + r.range(-3.0, 3.0), gz as f32 * 76.0 + r.range(-3.0, 3.0));
                if pos.abs().max_element() <= 435.0 || pos.abs().max_element() > REBORN_HALF_EXTENT - 75.0 {
                    continue;
                }
                let half = Vec2::new(r.range(24.0, 29.0), r.range(24.0, 29.0));
                if aabb_reserved(pos - half, pos + half) {
                    continue;
                }
                let dist = district_of(pos);
                let roof = match dist {
                    District::Starter => r.range(22.0, 44.0),
                    District::Downtown => r.range(58.0, 178.0),
                    District::Midtown => r.range(38.0, 112.0),
                    District::Construction => r.range(38.0, 130.0),
                    District::Industrial => r.range(26.0, 74.0),
                    District::Spire => continue,
                };
                if atrium_count < 68 && roof <= 50.0 && r.chance(0.45) {
                    let ah = half.min(Vec2::splat(16.5));
                    self.glass_atrium_building((gx, gz), dist, pos, ah, 0.48, roof.min(34.0));
                    atrium_count += 1;
                    continue;
                }
                let glass_heavy = r.chance(match dist { District::Downtown => 0.65, District::Midtown => 0.55, _ => 0.38 });
                let crown = if roof > 58.0 && r.chance(0.32) { r.range(16.0, 42.0) } else { 0.0 };
                self.sculpted_tower((gx, gz), dist, pos, half, roof, glass_heavy, crown, &mut r);
                if crown < 1.0 && r.chance(0.55) {
                    self.dress_rooftop(pos, half, roof, &mut r);
                }
                if self.trees.len() < 240 && r.chance(0.38) {
                    let t_size = r.range(0.95, 1.38);
                    let t_pos = Vec3::new(pos.x + half.x + 3.0, 0.20, pos.y + r.range(-6.0, 6.0));
                    self.solids.push(Solid::cylinder(t_pos + Vec3::Y * (1.35 * t_size), 0.095 * t_size, 1.35 * t_size, Surface::Wood, Role::Prop).tinted(0.35));
                    self.trees.push(Tree { pos: t_pos, size: t_size });
                }
                if self.stashes.len() < 40 && r.chance(0.08) {
                    let rarity = if roof > 90.0 { Rarity::Epic } else if roof > 48.0 { Rarity::Rare } else { Rarity::Common };
                    self.stashes.push(Stash { pos: Vec3::new(pos.x, roof, pos.y), rarity });
                }
                if matches!(dist, District::Downtown | District::Midtown | District::Construction) && r.chance(0.18) {
                    let y = r.range(32.0, 62.0).min(roof - 2.0);
                    if y > 22.0 {
                        self.glass_skybridge(Vec3::new(pos.x + half.x, y, pos.y), Vec3::new(pos.x + half.x + 20.0, y, pos.y), 2.0);
                    }
                }
            }
        }
    }

    /// Clean asphalt boulevard strips strictly clipped against all building footprints.
    fn build_boulevards(&mut self) {
        let deck = REBORN_HALF_EXTENT + 20.0;
        let footprints: Vec<(Vec2, Vec2)> = self.buildings.iter().map(|b| (b.min, b.max)).collect();
        let clips = |x0: f32, z0: f32, x1: f32, z1: f32| -> bool {
            footprints.iter().any(|(lo, hi)| x1 > lo.x - 0.8 && x0 < hi.x + 0.8 && z1 > lo.y - 0.8 && z0 < hi.y + 0.8)
        };
        let step = 12.0f32;
        for k in -2..=2 {
            let coord = k as f32 * 400.0;
            if coord.abs() < 10.0 {
                continue;
            }
            let mut s = -deck;
            while s < deck {
                let s1 = (s + step).min(deck);
                if !clips(s, coord - 6.0, s1, coord + 6.0) {
                    self.box_tinted(Vec3::new(s, 0.19, coord - 6.0), Vec3::new(s1, 0.215, coord + 6.0), Surface::Asphalt, Role::Decor, 0.38);
                }
                if !clips(coord - 6.0, s, coord + 6.0, s1) {
                    self.box_tinted(Vec3::new(coord - 6.0, 0.19, s), Vec3::new(coord + 6.0, 0.215, s1), Surface::Asphalt, Role::Decor, 0.38);
                }
                s = s1;
            }
        }
    }
}

pub fn generate(seed: u64) -> City {
    let mut g = GlassGen::new(seed);
    let apex_tiers = g.build_apex_spire();
    g.build_monorail();
    g.build_hero_routes(&apex_tiers);
    g.populate_skyline();
    g.build_boulevards();
    g.courses.sort_by_key(|c| c.level);
    g.spawns.sort_by_key(|s| District::ALL.iter().position(|d| *d == s.district));

    let features = Features::new(g.pads, g.mats, g.zips)
        .with_anchors(g.anchors)
        .with_doors(g.doors)
        .with_bars(g.bars)
        .with_billboards(g.billboards)
        .with_trusses(g.trusses)
        .with_fans(g.fans.clone())
        .with_pools(g.pools)
        .with_levers(g.levers);

    let mut city = City {
        seed,
        mode: GameMode::Reborn,
        is_lava_map: false,
        lava_summit: None,
        fans: g.fans,
        trams: g.trams,
        trees: g.trees,
        stashes: g.stashes,
        solids: g.solids,
        features,
        buildings: g.buildings,
        links: g.links,
        courses: g.courses,
        races: g.races,
        missions: g.missions,
        stages: Vec::new(),
        spawns: g.spawns,
        interiors: g.interiors,
    };
    let starter = city.spawn(District::Starter);
    let check_world = city.world();
    super::place_starter_glass(&mut city.solids, &mut city.features.doors, starter, &city.courses, &city.links, &check_world);
    city
}
